use std::cell::Cell;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::rc::Rc;

use calamine::{open_workbook_auto, Data, Reader};
use quick_xml::escape::resolve_xml_entity;
use quick_xml::events::{BytesRef, Event};
use quick_xml::Reader as XmlReader;
use rust_xlsxwriter::{Format, Workbook};
use serde::{Deserialize, Serialize};
use winuse_common::{WinUseError, WinUseResult};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

// ---------------------------------------------------------------------------------------
// Limits of the document readers.
//
// The release build aborts the whole process on a panic and on a failed allocation, so a
// document that makes a parser allocate without bound, or run into a bug, would end the
// server together with its tray icon and emergency-stop hotkey. A file handed to these
// readers can come from anywhere (a download, a mail attachment), so every reader checks
// what it can before and while it parses, and answers a violation with an ordinary error.
// ---------------------------------------------------------------------------------------

/// Largest Word or spreadsheet file that is opened. Both readers keep the unpacked content in
/// memory, several times the size of the (compressed) file.
pub const MAX_OFFICE_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Largest PDF that is opened. The PDF reader loads the whole file and its object table.
pub const MAX_PDF_FILE_BYTES: u64 = 256 * 1024 * 1024;
/// Largest single CSV record (a row, with everything inside its quoted fields). A CSV file
/// is read row by row and may be of any size; one endless row is what would exhaust memory.
pub const MAX_CSV_RECORD_BYTES: u64 = 16 * 1024 * 1024;
/// Most entries a zip-based document (docx, xlsx, xlsm, xlsb, ods) may have.
const MAX_ZIP_ENTRIES: usize = 10_000;
/// Largest declared uncompressed size of one zip entry, and of all entries together.
const MAX_ZIP_ENTRY_BYTES: u64 = 256 * 1024 * 1024;
const MAX_ZIP_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
/// Most bytes of `word/document.xml` that are decompressed, whatever its header declares.
const MAX_DOCX_XML_BYTES: u64 = 64 * 1024 * 1024;
/// Deepest element nesting accepted in `word/document.xml` (Word itself stays far below).
const MAX_XML_DEPTH: usize = 256;
/// Most cells (rows x columns of the used area) of one sheet that are loaded. The reader
/// builds a dense table of that area: two cells at opposite corners of a sheet would
/// otherwise ask for memory for every cell in between.
const MAX_SHEET_CELLS: u64 = 5_000_000;
/// Most decompressed content of one PDF page that is turned into text.
const MAX_PDF_PAGE_CONTENT_BYTES: usize = 32 * 1024 * 1024;

/// Refuse a path that is not a regular file of at most `limit` bytes. Returns the size.
fn ensure_document_size(path: &Path, limit: u64) -> WinUseResult<u64> {
    let meta = fs::metadata(path)?;
    if !meta.is_file() {
        return Err(WinUseError::InvalidParams(format!(
            "'{}' is not a file",
            path.display()
        )));
    }
    if meta.len() > limit {
        return Err(WinUseError::InvalidParams(format!(
            "'{}' is {} bytes; this reader accepts files of at most {} bytes",
            path.display(),
            meta.len(),
            limit
        )));
    }
    Ok(meta.len())
}

/// Check the directory of a zip container before anything in it is decompressed: number of
/// entries, and the uncompressed sizes the entries declare.
fn ensure_zip_container_is_sane<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
) -> WinUseResult<()> {
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(WinUseError::InvalidParams(format!(
            "the document has {} zip entries; at most {} are accepted",
            archive.len(),
            MAX_ZIP_ENTRIES
        )));
    }
    let mut total: u64 = 0;
    for idx in 0..archive.len() {
        let size = archive
            .by_index_raw(idx)
            .map_err(|e| WinUseError::InvalidParams(format!("invalid zip entry: {e}")))?
            .size();
        total = total.saturating_add(size);
        if size > MAX_ZIP_ENTRY_BYTES || total > MAX_ZIP_TOTAL_BYTES {
            return Err(WinUseError::InvalidParams(format!(
                "the document unpacks to more than the document readers accept (one part at most {MAX_ZIP_ENTRY_BYTES} bytes, all parts at most {MAX_ZIP_TOTAL_BYTES} bytes)"
            )));
        }
    }
    Ok(())
}

/// The used area of a sheet, from the positions of its cells: (rows, columns), or `None` for
/// a sheet without cells.
#[derive(Default)]
struct SheetBounds {
    min: Option<(u32, u32)>,
    max: (u32, u32),
}

impl SheetBounds {
    fn add(&mut self, (row, col): (u32, u32)) {
        let min = self.min.get_or_insert((row, col));
        min.0 = min.0.min(row);
        min.1 = min.1.min(col);
        self.max.0 = self.max.0.max(row);
        self.max.1 = self.max.1.max(col);
    }

    fn cells(&self) -> u64 {
        match self.min {
            None => 0,
            Some(min) => (u64::from(self.max.0 - min.0) + 1) * (u64::from(self.max.1 - min.1) + 1),
        }
    }

    fn ensure_loadable(&self, sheet: &str) -> WinUseResult<()> {
        let cells = self.cells();
        if cells > MAX_SHEET_CELLS {
            return Err(WinUseError::InvalidParams(format!(
                "sheet '{sheet}' spans {cells} cells (its used area, including empty cells in between); at most {MAX_SHEET_CELLS} are loaded"
            )));
        }
        Ok(())
    }
}

/// Walk the cells of a sheet of an `.xlsx` / `.xlsm` / `.xlsb` workbook without building
/// the table, and refuse the sheet if its used area is too large to load.
fn ensure_sheet_is_loadable(
    wb: &mut calamine::Sheets<std::io::BufReader<File>>,
    sheet: &str,
) -> WinUseResult<()> {
    let mut bounds = SheetBounds::default();
    let bad = |e: String| WinUseError::InvalidParams(format!("sheet '{sheet}' error: {e}"));
    match wb {
        calamine::Sheets::Xlsx(xlsx) => {
            // A name that is not a worksheet is reported by the read that follows.
            let Ok(mut cells) = xlsx.worksheet_cells_reader(sheet) else {
                return Ok(());
            };
            while let Some(cell) = cells.next_cell().map_err(|e| bad(e.to_string()))? {
                bounds.add(cell.get_position());
            }
        }
        calamine::Sheets::Xlsb(xlsb) => {
            let Ok(mut cells) = xlsb.worksheet_cells_reader(sheet) else {
                return Ok(());
            };
            while let Some(cell) = cells.next_cell().map_err(|e| bad(e.to_string()))? {
                bounds.add(cell.get_position());
            }
        }
        // `.xls` and `.ods` are parsed completely when the workbook is opened; their size is
        // bounded by the file-size limit and by the reader's own cell limit.
        _ => {}
    }
    bounds.ensure_loadable(sheet)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExcelReadResult {
    pub path: String,
    pub sheets: Vec<String>,
    pub active_sheet: String,
    pub total_rows: usize,
    pub total_cols: usize,
    pub rows: Vec<Vec<String>>,
    pub truncated: bool,
}

/// Read `.xlsx` / `.xls` / `.xlsm` / `.ods` natively without Microsoft Excel installed.
pub fn doc_excel_read(
    path: &Path,
    sheet_name: Option<&str>,
    max_rows: usize,
    filter_contains: Option<&str>,
) -> WinUseResult<ExcelReadResult> {
    ensure_document_size(path, MAX_OFFICE_FILE_BYTES)?;
    // The zip-based formats: look at the container before the workbook reader unpacks it.
    // (A file that is not a zip archive is left to the reader, which reports it.)
    let is_zip_format = path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "xlsx" | "xlsm" | "xlsb" | "xlam" | "ods"
        )
    });
    if is_zip_format {
        if let Ok(mut archive) = ZipArchive::new(File::open(path)?) {
            ensure_zip_container_is_sane(&mut archive)?;
        }
    }
    let mut wb = open_workbook_auto(path)
        .map_err(|e| WinUseError::Internal(format!("failed opening spreadsheet: {e}")))?;
    let sheets = wb.sheet_names().to_vec();
    let Some(first_sheet) = sheets.first() else {
        return Err(WinUseError::Internal("workbook contains no sheets".into()));
    };
    let active_sheet = sheet_name
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| first_sheet.clone());

    ensure_sheet_is_loadable(&mut wb, &active_sheet)?;
    let range = wb
        .worksheet_range(&active_sheet)
        .map_err(|e| WinUseError::InvalidParams(format!("sheet '{active_sheet}' error: {e}")))?;
    let (total_rows, total_cols) = range.get_size();
    let cap = max_rows.clamp(1, 1000);
    let filter_l = filter_contains.map(|s| s.to_ascii_lowercase());

    let mut rows = Vec::new();
    let mut truncated = false;
    for (idx, row) in range.rows().enumerate() {
        let cells: Vec<String> = row.iter().map(cell_to_string).collect();
        if let Some(ref f) = filter_l {
            if idx > 0 && !cells.iter().any(|c| c.to_ascii_lowercase().contains(f)) {
                continue;
            }
        }
        if rows.len() >= cap {
            truncated = true;
            break;
        }
        rows.push(cells);
    }

    Ok(ExcelReadResult {
        path: path.to_string_lossy().into_owned(),
        sheets,
        active_sheet,
        total_rows,
        total_cols,
        rows,
        truncated,
    })
}

/// Write a clean `.xlsx` workbook with bold headers natively in Rust.
pub fn doc_excel_write(
    path: &Path,
    sheet_name: &str,
    headers: &[String],
    rows: &[Vec<String>],
) -> WinUseResult<usize> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    if !sheet_name.trim().is_empty() {
        let _ = ws.set_name(sheet_name.trim());
    }
    let bold = Format::new().set_bold();

    let mut row_idx = 0u32;
    if !headers.is_empty() {
        for (col_idx, h) in headers.iter().enumerate() {
            ws.write_string_with_format(row_idx, col_idx as u16, h, &bold)
                .map_err(|e| WinUseError::Internal(format!("xlsx write header failed: {e}")))?;
        }
        row_idx += 1;
    }

    for row in rows {
        for (col_idx, cell) in row.iter().enumerate() {
            if let Ok(num) = cell.trim().parse::<f64>() {
                ws.write_number(row_idx, col_idx as u16, num)
                    .map_err(|e| WinUseError::Internal(format!("xlsx write number failed: {e}")))?;
            } else {
                ws.write_string(row_idx, col_idx as u16, cell)
                    .map_err(|e| WinUseError::Internal(format!("xlsx write cell failed: {e}")))?;
            }
        }
        row_idx += 1;
    }
    ws.autofit();
    wb.save(path)
        .map_err(|e| WinUseError::Internal(format!("xlsx save failed: {e}")))?;
    Ok(rows.len())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WordReadResult {
    pub path: String,
    pub paragraph_count: usize,
    pub text: String,
    pub truncated: bool,
}

/// One piece of `<w:t>` text between two tags. The XML reader reports plain text and each
/// `&name;` / `&#number;` reference as separate events; the pieces are joined here and reach
/// the paragraph only if all of them could be resolved. Text with an unknown entity, an invalid
/// character reference or a stray `&` is dropped as a whole, never passed on half-decoded.
#[derive(Default)]
struct PendingText {
    text: String,
    unresolved: bool,
}

impl PendingText {
    fn push_text(&mut self, text: &str) {
        // Well-formed text never contains `&`: it only shows up for a dangling ampersand.
        if text.contains('&') {
            self.unresolved = true;
        } else {
            self.text.push_str(text);
        }
    }

    fn push_reference(&mut self, reference: &BytesRef) {
        if reference.is_char_ref() {
            match reference.resolve_char_ref() {
                Ok(Some(ch)) => self.text.push(ch),
                _ => self.unresolved = true,
            }
        } else {
            match resolve_xml_entity(reference) {
                Some(resolved) => self.text.push_str(resolved),
                None => self.unresolved = true,
            }
        }
    }

    fn flush_into(&mut self, paragraph: &mut String) {
        if !self.unresolved {
            paragraph.push_str(&self.text);
        }
        self.text.clear();
        self.unresolved = false;
    }
}

/// Extract paragraphs cleanly from `.docx` via pure-Rust ZIP + XML streaming (50x faster than COM Word).
pub fn doc_word_read(path: &Path, max_chars: usize) -> WinUseResult<WordReadResult> {
    ensure_document_size(path, MAX_OFFICE_FILE_BYTES)?;
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| WinUseError::InvalidParams(format!("invalid docx zip: {e}")))?;
    ensure_zip_container_is_sane(&mut archive)?;
    let doc_xml = archive
        .by_name("word/document.xml")
        .map_err(|e| WinUseError::InvalidParams(format!("missing word/document.xml: {e}")))?;
    let too_large = || {
        WinUseError::InvalidParams(format!(
            "word/document.xml is larger than {MAX_DOCX_XML_BYTES} bytes when unpacked"
        ))
    };
    if doc_xml.size() > MAX_DOCX_XML_BYTES {
        return Err(too_large());
    }
    // The declared size is only a claim: stop reading at the limit whatever it says.
    let mut xml_str = String::new();
    doc_xml
        .take(MAX_DOCX_XML_BYTES + 1)
        .read_to_string(&mut xml_str)?;
    if xml_str.len() as u64 > MAX_DOCX_XML_BYTES {
        return Err(too_large());
    }

    let mut reader = XmlReader::from_str(&xml_str);
    reader.config_mut().trim_text(false);
    // A stray `&` in text must not make the whole document unreadable: the reader hands it
    // over as text and `PendingText` drops just that piece, as the reader always did.
    reader.config_mut().allow_dangling_amp = true;

    let mut paragraphs: Vec<String> = Vec::new();
    let mut cur_para = String::new();
    let mut in_text = false;
    let mut pending = PendingText::default();
    let mut depth = 0usize;

    loop {
        let event = reader
            .read_event()
            .map_err(|e| WinUseError::Internal(format!("docx xml parse error: {e}")))?;
        // Text and entity/character references between two tags form one piece of text;
        // every other event ends that piece.
        match &event {
            Event::Text(text) => {
                if in_text {
                    pending.push_text(text);
                }
                continue;
            }
            Event::GeneralRef(reference) => {
                if in_text {
                    pending.push_reference(reference);
                }
                continue;
            }
            _ => pending.flush_into(&mut cur_para),
        }
        match &event {
            Event::Start(_) => {
                depth += 1;
                if depth > MAX_XML_DEPTH {
                    return Err(WinUseError::InvalidParams(format!(
                        "word/document.xml nests elements deeper than {MAX_XML_DEPTH} levels"
                    )));
                }
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
        match event {
            Event::Start(ref e) => match e.local_name().as_ref() {
                "t" => in_text = true,
                "tab" => cur_para.push('\t'),
                "br" => cur_para.push('\n'),
                _ => {}
            },
            Event::Empty(ref e) => match e.local_name().as_ref() {
                "tab" => cur_para.push('\t'),
                "br" => cur_para.push('\n'),
                _ => {}
            },
            Event::End(ref e) => match e.local_name().as_ref() {
                "t" => in_text = false,
                "p" => {
                    let trimmed = cur_para.trim();
                    if !trimmed.is_empty() {
                        paragraphs.push(trimmed.to_string());
                    }
                    cur_para.clear();
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }

    let full = paragraphs.join("\n");
    let cap = max_chars.clamp(512, 200_000);
    let truncated = full.chars().count() > cap;
    let text: String = full.chars().take(cap).collect();

    Ok(WordReadResult {
        path: path.to_string_lossy().into_owned(),
        paragraph_count: paragraphs.len(),
        text,
        truncated,
    })
}

/// Generate a valid OpenXML `.docx` document purely in Rust.
pub fn doc_word_write(
    path: &Path,
    title: Option<&str>,
    paragraphs: &[String],
) -> WinUseResult<usize> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let file = File::create(path)?;
    let mut zip = ZipWriter::new(file);
    let opt = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zip.start_file("[Content_Types].xml", opt)
        .map_err(|e| WinUseError::Internal(e.to_string()))?;
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#,
    )?;

    zip.start_file("_rels/.rels", opt)
        .map_err(|e| WinUseError::Internal(e.to_string()))?;
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#,
    )?;

    let mut body = String::new();
    if let Some(t) = title {
        if !t.trim().is_empty() {
            body.push_str(&format!(
                r#"<w:p><w:r><w:rPr><w:b/><w:sz w:val="32"/></w:rPr><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#,
                xml_escape(t)
            ));
        }
    }
    for p in paragraphs {
        body.push_str(&format!(
            r#"<w:p><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#,
            xml_escape(p)
        ));
    }

    let document_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>{body}<w:sectPr/></w:body>
</w:document>"#
    );
    zip.start_file("word/document.xml", opt)
        .map_err(|e| WinUseError::Internal(e.to_string()))?;
    zip.write_all(document_xml.as_bytes())?;
    zip.finish()
        .map_err(|e| WinUseError::Internal(e.to_string()))?;
    Ok(paragraphs.len())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfReadResult {
    pub path: String,
    pub total_pages: usize,
    pub extracted_pages: Vec<u32>,
    pub text: String,
    pub truncated: bool,
}

/// Extract text and page structure from PDF files natively via `lopdf`.
pub fn doc_pdf_read(
    path: &Path,
    start_page: u32,
    end_page: Option<u32>,
    max_chars: usize,
) -> WinUseResult<PdfReadResult> {
    ensure_document_size(path, MAX_PDF_FILE_BYTES)?;
    let doc = lopdf::Document::load(path)
        .map_err(|e| WinUseError::InvalidParams(format!("failed loading PDF: {e}")))?;
    let pages = doc.get_pages();
    let total_pages = pages.len();
    let last_page = u32::try_from(total_pages).unwrap_or(u32::MAX);
    let s = start_page.max(1);
    let e = end_page.unwrap_or(last_page).min(last_page);

    // Page by page, and no further than the caller's character limit needs: the text of a
    // long document is not built up in full just to be cut down again. Each page's content
    // stream is decompressed up to a fixed size only.
    let cap = max_chars.clamp(512, 200_000);
    let mut raw_text = String::new();
    let mut extracted_pages: Vec<u32> = Vec::new();
    let mut chars = 0usize;
    let mut truncated = false;
    for page in s..=e {
        if chars > cap {
            truncated = true;
            break;
        }
        let page_text = doc
            .extract_text_with_limit(&[page], MAX_PDF_PAGE_CONTENT_BYTES)
            .map_err(|err| WinUseError::Internal(format!("PDF text extraction error: {err}")))?;
        chars += page_text.chars().count();
        raw_text.push_str(&page_text);
        extracted_pages.push(page);
    }
    let truncated = truncated || chars > cap;
    let text: String = raw_text.chars().take(cap).collect();

    Ok(PdfReadResult {
        path: path.to_string_lossy().into_owned(),
        total_pages,
        extracted_pages,
        text,
        truncated,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CsvQueryResult {
    pub path: String,
    pub headers: Vec<String>,
    pub total_matched: usize,
    pub rows: Vec<Vec<String>>,
    pub truncated: bool,
}

/// Parse & filter CSV files natively.
pub fn doc_csv_query(
    path: &Path,
    filter_column: Option<&str>,
    filter_contains: Option<&str>,
    limit: usize,
) -> WinUseResult<CsvQueryResult> {
    let file = File::open(path)
        .map_err(|e| WinUseError::InvalidParams(format!("CSV open failed: {e}")))?;
    // Bytes read since the last complete record, shared with the reader below so that it
    // can refuse to go on inside a record that has no end.
    let since_record = Rc::new(Cell::new(0u64));
    let mut rdr = csv::ReaderBuilder::new()
        .flexible(true)
        .from_reader(RecordLimitedReader {
            inner: file,
            since_record: Rc::clone(&since_record),
        });
    let headers: Vec<String> = rdr
        .headers()
        .map_err(|e| WinUseError::Internal(format!("CSV header error: {e}")))?
        .iter()
        .map(|s| s.to_string())
        .collect();

    let col_idx = filter_column.and_then(|fc| {
        headers
            .iter()
            .position(|h| h.eq_ignore_ascii_case(fc.trim()))
    });
    let needle = filter_contains.map(|s| s.to_ascii_lowercase());
    let cap = limit.clamp(1, 1000);

    let mut rows = Vec::new();
    let mut total_matched = 0usize;
    let mut truncated = false;

    since_record.set(0);
    for rec in rdr.records() {
        since_record.set(0);
        let rec = match rec {
            Ok(rec) => rec,
            // The file cannot be read any further (or a record exceeded the size limit):
            // an error, and never a silent retry of the same failing read.
            Err(e) if e.is_io_error() => {
                return Err(WinUseError::InvalidParams(format!("CSV read failed: {e}")));
            }
            // A malformed row (for example invalid UTF-8) is skipped, as before.
            Err(_) => continue,
        };
        let cells: Vec<String> = rec.iter().map(|s| s.to_string()).collect();
        let matched = match (&needle, col_idx) {
            (Some(n), Some(ci)) => cells
                .get(ci)
                .is_some_and(|v| v.to_ascii_lowercase().contains(n)),
            (Some(n), None) => cells.iter().any(|v| v.to_ascii_lowercase().contains(n)),
            (None, _) => true,
        };
        if !matched {
            continue;
        }
        total_matched += 1;
        if rows.len() < cap {
            rows.push(cells);
        } else {
            truncated = true;
        }
    }

    Ok(CsvQueryResult {
        path: path.to_string_lossy().into_owned(),
        headers,
        total_matched,
        rows,
        truncated,
    })
}

/// Passes a file through to the CSV parser and stops when one record has consumed more than
/// [`MAX_CSV_RECORD_BYTES`] (the caller resets the counter after every record).
struct RecordLimitedReader<R> {
    inner: R,
    since_record: Rc<Cell<u64>>,
}

impl<R: Read> Read for RecordLimitedReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.since_record.get() > MAX_CSV_RECORD_BYTES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("a CSV record is larger than {MAX_CSV_RECORD_BYTES} bytes"),
            ));
        }
        let n = self.inner.read(buf)?;
        self.since_record
            .set(self.since_record.get().saturating_add(n as u64));
        Ok(n)
    }
}

fn cell_to_string(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.clone(),
        Data::Float(f) => {
            if f.fract() == 0.0 {
                format!("{}", *f as i64)
            } else {
                format!("{f}")
            }
        }
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => b.to_string(),
        other => other.to_string(),
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excel_and_word_and_csv_roundtrip() {
        let dir = std::env::temp_dir().join(format!("winuse_docs_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        // Excel write + read
        let xlsx = dir.join("report.xlsx");
        doc_excel_write(
            &xlsx,
            "Sales",
            &["Item".into(), "Price".into()],
            &[
                vec!["Keyboard".into(), "299".into()],
                vec!["Mouse".into(), "149.5".into()],
            ],
        )
        .unwrap();
        let xread = doc_excel_read(&xlsx, Some("Sales"), 50, None).unwrap();
        assert_eq!(xread.total_rows, 3);
        assert_eq!(xread.rows[1][0], "Keyboard");
        assert_eq!(xread.rows[1][1], "299");

        // Word write + read
        let docx = dir.join("note.docx");
        doc_word_write(
            &docx,
            Some("Gemini WinUse RS"),
            &["第一段中文测试".into(), "Second paragraph".into()],
        )
        .unwrap();
        let wread = doc_word_read(&docx, 5000).unwrap();
        assert!(wread.text.contains("Gemini WinUse RS"));
        assert!(wread.text.contains("第一段中文测试"));

        // CSV query
        let csv_path = dir.join("data.csv");
        fs::write(&csv_path, "name,role\nAlice,Engineer\nBob,Designer\n").unwrap();
        let q = doc_csv_query(&csv_path, Some("role"), Some("eng"), 20).unwrap();
        assert_eq!(q.total_matched, 1);
        assert_eq!(q.rows[0][0], "Alice");

        let _ = fs::remove_dir_all(&dir);
    }

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("winuse_docs_{tag}_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Write a `.docx` whose `word/document.xml` is exactly `body_xml` wrapped in a document.
    fn write_raw_docx(path: &Path, body_xml: &str) {
        let file = File::create(path).unwrap();
        let mut zip = ZipWriter::new(file);
        let opt = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file("word/document.xml", opt).unwrap();
        zip.write_all(
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body_xml}</w:body></w:document>"#
            )
            .as_bytes(),
        )
        .unwrap();
        zip.finish().unwrap();
    }

    /// The text that reaches the model must not change with the XML/ZIP library version:
    /// predefined entities, numeric character references, tabs and line breaks are resolved,
    /// and a run with an unknown entity is dropped as a whole (it was never passed on half-read).
    #[test]
    fn word_reader_resolves_entities_tabs_and_breaks_identically_across_xml_versions() {
        let dir = temp_dir("entities");

        // 1. Round trip through our own writer: everything special is escaped and comes back.
        let docx = dir.join("special.docx");
        let paragraphs = vec![
            "Tom & Jerry <b> \"double\" 'single' > done".to_string(),
            "&amp; stays literal, 100% &#169; too".to_string(),
            "日本語と中文 — ünïcödé".to_string(),
        ];
        doc_word_write(&docx, Some("Title & <Co>"), &paragraphs).unwrap();
        let read = doc_word_read(&docx, 5000).unwrap();
        assert_eq!(read.paragraph_count, 4);
        assert_eq!(
            read.text,
            format!("Title & <Co>\n{}", paragraphs.join("\n"))
        );
        assert!(!read.truncated);

        // 2. A document written by another producer: entity and character references inside
        //    text, split runs, tabs, line breaks, text outside <w:t>, and an unknown entity.
        let raw = dir.join("raw.docx");
        write_raw_docx(
            &raw,
            concat!(
                r#"<w:p><w:r><w:t>A &amp; B &lt;c&gt; &quot;d&quot; &apos;e&apos; &#169; &#x4E2D;</w:t></w:r></w:p>"#,
                r#"<w:p><w:r><w:t xml:space="preserve">left </w:t></w:r><w:r><w:tab/><w:t>right</w:t><w:br/><w:t>next</w:t></w:r></w:p>"#,
                r#"<w:p><w:r><w:instrText>ignored &amp; outside t</w:instrText><w:t>kept</w:t></w:r></w:p>"#,
                r#"<w:p><w:r><w:t>bad &unknown; entity</w:t></w:r></w:p>"#,
                r#"<w:p><w:r><w:t>x&amp;</w:t><w:t>&lt;y</w:t></w:r></w:p>"#,
                r#"<w:p><w:r><w:t>   </w:t></w:r></w:p>"#,
                r#"<w:p><w:r><w:t>after</w:t></w:r></w:p>"#,
            ),
        );
        let read = doc_word_read(&raw, 5000).unwrap();
        assert_eq!(
            read.text,
            "A & B <c> \"d\" 'e' \u{a9} \u{4e2d}\nleft \tright\nnext\nkept\nx&<y\nafter"
        );
        assert_eq!(read.paragraph_count, 5);

        // 2b. Malformed or unusual text, with the output recorded from the previous XML
        //     library version (quick-xml 0.37): damaged text is dropped piece by piece, raw
        //     line ends are kept, CDATA is ignored, and broken tag nesting is an error.
        let cases: [(&str, Option<&str>); 9] = [
            (
                r#"<w:p><w:r><w:t>R&D dept</w:t></w:r></w:p><w:p><w:r><w:t>after</w:t></w:r></w:p>"#,
                Some("after"),
            ),
            (
                r#"<w:p><w:r><w:t>tail &</w:t></w:r></w:p><w:p><w:r><w:t>after</w:t></w:r></w:p>"#,
                Some("after"),
            ),
            (
                r#"<w:p><w:r><w:t>ok<!-- c -->&bad; more</w:t><w:t>next</w:t></w:r></w:p>"#,
                Some("oknext"),
            ),
            (
                r#"<w:p><w:r><w:t>a&#0;b</w:t><w:t>&#xD800;</w:t><w:t>&#x41;&#66;</w:t></w:r></w:p>"#,
                Some("AB"),
            ),
            (
                "<w:p><w:r><w:t>line1\r\nline2\rline3</w:t></w:r></w:p>",
                Some("line1\r\nline2\rline3"),
            ),
            (
                r#"<w:p><w:r><w:t><![CDATA[cdata & text]]>plain</w:t></w:r></w:p>"#,
                Some("plain"),
            ),
            (
                r#"<w:p><w:r><w:t>&nbsp;&copy;x</w:t><w:t>y</w:t></w:r></w:p>"#,
                Some("y"),
            ),
            (r#"<w:p><w:r><w:t>mismatch</w:x></w:r></w:p>"#, None),
            (r#"<w:p><w:r><w:t>unclosed"#, None),
        ];
        for (idx, (body, expected)) in cases.iter().enumerate() {
            let path = dir.join(format!("case_{idx}.docx"));
            write_raw_docx(&path, body);
            let got = doc_word_read(&path, 5000);
            match expected {
                Some(text) => assert_eq!(got.unwrap().text, *text, "case {idx}: {body}"),
                None => assert_eq!(got.unwrap_err().code(), "INTERNAL", "case {idx}"),
            }
        }

        // 3. Not a docx at all: a clean error, never a panic.
        let bogus = dir.join("bogus.docx");
        fs::write(&bogus, b"this is not a zip archive").unwrap();
        assert_eq!(
            doc_word_read(&bogus, 5000).unwrap_err().code(),
            "INVALID_PARAMS"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// Build a small valid PDF by hand (one Helvetica text line per page) so the test does not
    /// depend on the PDF library's own writer. `catalog_extra` is spliced into the Catalog.
    fn build_pdf(pages: &[&str], catalog_extra: &str) -> Vec<u8> {
        let mut objects: Vec<String> = Vec::new();
        let kids: Vec<String> = (0..pages.len())
            .map(|i| format!("{} 0 R", 4 + i * 2))
            .collect();
        objects.push(format!("<< /Type /Catalog /Pages 2 0 R {catalog_extra}>>"));
        objects.push(format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            pages.len()
        ));
        objects.push(
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
                .to_string(),
        );
        for (i, text) in pages.iter().enumerate() {
            let content = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
            objects.push(format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
                5 + i * 2
            ));
            objects.push(format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ));
        }

        let mut out: Vec<u8> = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::with_capacity(objects.len());
        for (i, body) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
        }
        let xref_pos = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
        out.extend_from_slice(b"0000000000 65535 f \n");
        for off in offsets {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        out
    }

    #[test]
    fn pdf_reader_extracts_text_and_honors_the_page_range() {
        let dir = temp_dir("pdf");
        let pdf = dir.join("three_pages.pdf");
        fs::write(
            &pdf,
            build_pdf(
                &["Hello WinUse PDF", "Second page 12345", "Third and last"],
                "",
            ),
        )
        .unwrap();

        let all = doc_pdf_read(&pdf, 1, None, 40_000).unwrap();
        assert_eq!(all.total_pages, 3);
        assert_eq!(all.extracted_pages, vec![1, 2, 3]);
        assert_eq!(
            all.text,
            "Hello WinUse PDF\nSecond page 12345\nThird and last\n"
        );
        assert!(!all.truncated);

        let second = doc_pdf_read(&pdf, 2, Some(2), 40_000).unwrap();
        assert_eq!(second.extracted_pages, vec![2]);
        assert_eq!(second.text, "Second page 12345\n");

        // `start_page` 0 means the first page, an end beyond the document is clamped,
        // and a start beyond the document yields no pages instead of an error.
        let clamped = doc_pdf_read(&pdf, 0, Some(99), 40_000).unwrap();
        assert_eq!(clamped.extracted_pages, vec![1, 2, 3]);
        let beyond = doc_pdf_read(&pdf, 7, None, 40_000).unwrap();
        assert!(beyond.extracted_pages.is_empty());
        assert_eq!(beyond.text, "");

        let bogus = dir.join("bogus.pdf");
        fs::write(&bogus, b"not a pdf").unwrap();
        assert_eq!(
            doc_pdf_read(&bogus, 1, None, 1000).unwrap_err().code(),
            "INVALID_PARAMS"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// RUSTSEC-2026-0187: a small PDF whose Catalog nests arrays thousands of levels deep made
    /// the PDF parser recurse until the stack overflowed, which aborts the whole server process
    /// (a stack overflow is not a panic and cannot be caught). Reading such a file through
    /// `doc_pdf_read` must end with an ordinary result.
    #[test]
    fn pdf_reader_survives_deeply_nested_objects() {
        let dir = temp_dir("pdf_nested");
        let depth = 12_000;
        let nested = format!("/X {}{} ", "[".repeat(depth), "]".repeat(depth));
        let pdf = dir.join("nested.pdf");
        fs::write(&pdf, build_pdf(&["Still readable"], &nested)).unwrap();

        // The parser now stops at its nesting limit: depending on the library version the
        // file is rejected or loads without the damaged Catalog. Both are fine; what matters
        // is that the call returns at all.
        match doc_pdf_read(&pdf, 1, None, 1000) {
            Ok(res) => assert!(res.total_pages <= 1),
            Err(e) => assert!(matches!(e.code(), "INVALID_PARAMS" | "INTERNAL")),
        }

        let _ = fs::remove_dir_all(&dir);
    }

    /// A zip with one deflated entry `name` made of `total` zero bytes, written in pieces so
    /// that the test never holds the content in memory.
    fn write_zip_with_big_entry(path: &Path, name: &str, total: u64) {
        let mut zip = ZipWriter::new(File::create(path).unwrap());
        let opt = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file(name, opt).unwrap();
        let chunk = vec![b' '; 1024 * 1024];
        let mut left = total;
        while left > 0 {
            let n = left.min(chunk.len() as u64) as usize;
            zip.write_all(&chunk[..n]).unwrap();
            left -= n as u64;
        }
        zip.finish().unwrap();
    }

    /// Overwrite the uncompressed-size fields of the (only) entry of a small zip file: in
    /// its local header and in the central directory. What the header claims and what the
    /// data unpacks to then differ, as in a file built to get past a size check.
    fn forge_declared_size(path: &Path, claimed: u32) {
        let mut bytes = fs::read(path).unwrap();
        let find = |bytes: &[u8], sig: &[u8; 4]| {
            bytes
                .windows(4)
                .position(|w| w == sig)
                .expect("zip signature")
        };
        let local = find(&bytes, b"PK\x03\x04");
        bytes[local + 22..local + 26].copy_from_slice(&claimed.to_le_bytes());
        let central = find(&bytes, b"PK\x01\x02");
        bytes[central + 24..central + 28].copy_from_slice(&claimed.to_le_bytes());
        fs::write(path, bytes).unwrap();
    }

    /// Security review S-14: the readers had no limits, and the release build aborts the
    /// whole process when an allocation fails. Each limit answers with an ordinary error.
    #[test]
    fn document_readers_refuse_oversized_and_overnested_input_with_an_error() {
        let dir = temp_dir("limits");
        let refused = |res: WinUseResult<WordReadResult>, what: &str| {
            let err = res.expect_err(what);
            assert_eq!(err.code(), "INVALID_PARAMS", "{what}: {err}");
            err.to_string()
        };

        // 1. A file larger than the reader accepts (created without writing its content).
        for name in ["huge.docx", "huge.xlsx"] {
            let path = dir.join(name);
            File::create(&path)
                .unwrap()
                .set_len(MAX_OFFICE_FILE_BYTES + 1)
                .unwrap();
            let err = if name.ends_with("docx") {
                doc_word_read(&path, 1000).unwrap_err()
            } else {
                doc_excel_read(&path, None, 10, None).unwrap_err()
            };
            assert_eq!(err.code(), "INVALID_PARAMS", "{name}: {err}");
            assert!(err.to_string().contains("at most"), "{err}");
            fs::remove_file(&path).unwrap();
        }
        assert_eq!(
            doc_word_read(&dir, 1000).unwrap_err().code(),
            "INVALID_PARAMS",
            "a folder is not a document"
        );

        // 2. word/document.xml that unpacks to more than the limit: by its own header...
        let big = dir.join("big.docx");
        write_zip_with_big_entry(&big, "word/document.xml", MAX_DOCX_XML_BYTES + 1);
        assert!(fs::metadata(&big).unwrap().len() < 1024 * 1024);
        assert!(refused(doc_word_read(&big, 1000), "declared size").contains("word/document.xml"));
        // ...and when the header claims a small size.
        forge_declared_size(&big, 100);
        let err = doc_word_read(&big, 1000).expect_err("forged size");
        assert!(matches!(err.code(), "INVALID_PARAMS" | "IO_ERROR"), "{err}");
        // A part that claims to unpack to more than any part may (nothing is unpacked to
        // find that out).
        let claims = dir.join("claims.docx");
        write_raw_docx(&claims, "<w:p><w:r><w:t>small</w:t></w:r></w:p>");
        assert_eq!(doc_word_read(&claims, 1000).unwrap().text, "small");
        forge_declared_size(&claims, 0xF000_0000);
        assert!(refused(doc_word_read(&claims, 1000), "claimed size").contains("unpacks to more"));

        // 3. Too many zip entries.
        let many = dir.join("many.docx");
        {
            let mut zip = ZipWriter::new(File::create(&many).unwrap());
            let opt = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            for i in 0..=MAX_ZIP_ENTRIES {
                zip.start_file(format!("x/{i}"), opt).unwrap();
            }
            zip.finish().unwrap();
        }
        assert!(refused(doc_word_read(&many, 1000), "entry count").contains("zip entries"));

        // 4. Elements nested deeper than any real document.
        let deep = dir.join("deep.docx");
        let depth = MAX_XML_DEPTH + 50;
        write_raw_docx(
            &deep,
            &format!("{}{}", "<w:x>".repeat(depth), "</w:x>".repeat(depth)),
        );
        assert!(refused(doc_word_read(&deep, 1000), "depth").contains("nests elements deeper"));
        // Nesting below the limit is read as before.
        let ok = dir.join("nested_ok.docx");
        write_raw_docx(
            &ok,
            &format!(
                "{}<w:p><w:r><w:t>inside</w:t></w:r></w:p>{}",
                "<w:x>".repeat(100),
                "</w:x>".repeat(100)
            ),
        );
        assert_eq!(doc_word_read(&ok, 1000).unwrap().text, "inside");

        let _ = fs::remove_dir_all(&dir);
    }

    /// Two cells at opposite corners of a sheet make its "used area" the whole sheet. The
    /// reader builds a dense table of that area: 17 billion cells for an `.xlsx` of a few
    /// kilobytes. The area is measured first, without building anything.
    #[test]
    fn spreadsheet_reader_refuses_a_sheet_whose_used_area_is_too_large() {
        let dir = temp_dir("sheet_area");
        let bomb = dir.join("corners.xlsx");
        let mut wb = Workbook::new();
        let ws = wb.add_worksheet();
        ws.write_string(0, 0, "top left").unwrap();
        ws.write_string(1_048_575, 16_383, "bottom right").unwrap();
        wb.save(&bomb).unwrap();
        assert!(fs::metadata(&bomb).unwrap().len() < 64 * 1024);

        let err = doc_excel_read(&bomb, None, 10, None).unwrap_err();
        assert_eq!(err.code(), "INVALID_PARAMS", "{err}");
        assert!(err.to_string().contains("spans 17179869184 cells"), "{err}");

        // A tall, narrow sheet above the limit as well; a sparse one below it still reads.
        let mut bounds = SheetBounds::default();
        assert_eq!(bounds.cells(), 0);
        bounds.add((10, 3));
        assert_eq!(bounds.cells(), 1);
        bounds.add((0, 7));
        assert_eq!(bounds.cells(), 11 * 5);
        assert!(bounds.ensure_loadable("s").is_ok());
        bounds.add((1_000_000, 7));
        assert!(bounds.ensure_loadable("s").is_err());

        let sparse = dir.join("sparse.xlsx");
        let mut wb = Workbook::new();
        let ws = wb.add_worksheet();
        ws.write_string(0, 0, "a").unwrap();
        ws.write_string(999, 9, "z").unwrap();
        wb.save(&sparse).unwrap();
        let read = doc_excel_read(&sparse, None, 5, None).unwrap();
        assert_eq!((read.total_rows, read.total_cols), (1000, 10));
        assert_eq!(read.rows[0][0], "a");
        assert!(read.truncated);

        let _ = fs::remove_dir_all(&dir);
    }

    /// The PDF reader extracts page by page and stops once the caller's character limit is
    /// reached, instead of building the text of every requested page first.
    #[test]
    fn pdf_reader_stops_extracting_once_the_character_limit_is_reached() {
        let dir = temp_dir("pdf_cap");
        let line = "x".repeat(150);
        let pages: Vec<&str> = std::iter::repeat_n(line.as_str(), 40).collect();
        let pdf = dir.join("forty_pages.pdf");
        fs::write(&pdf, build_pdf(&pages, "")).unwrap();

        // The smallest limit the reader applies is 512 characters: four pages are enough.
        let cut = doc_pdf_read(&pdf, 1, None, 1).unwrap();
        assert_eq!(cut.total_pages, 40);
        assert!(cut.truncated);
        assert_eq!(cut.text.chars().count(), 512);
        assert!(
            cut.extracted_pages.len() < 10,
            "extracted {:?}",
            cut.extracted_pages
        );
        assert_eq!(cut.extracted_pages[0], 1);
        // With room for everything, every page is extracted and nothing is cut.
        let all = doc_pdf_read(&pdf, 1, None, 200_000).unwrap();
        assert_eq!(all.extracted_pages.len(), 40);
        assert!(!all.truncated);

        let _ = fs::remove_dir_all(&dir);
    }

    /// A CSV file may be of any size (it is read row by row), but one row without an end
    /// would be collected in memory. Such a row ends the query with an error, and a read
    /// error is reported once instead of being retried forever.
    #[test]
    fn csv_reader_refuses_an_endless_record() {
        let dir = temp_dir("csv_record");
        let endless = dir.join("endless.csv");
        {
            let mut f = File::create(&endless).unwrap();
            f.write_all(b"name,note\nalice,ok\nbob,\"").unwrap();
            let chunk = vec![b'a'; 1024 * 1024];
            for _ in 0..(MAX_CSV_RECORD_BYTES / chunk.len() as u64 + 2) {
                f.write_all(&chunk).unwrap();
                f.write_all(b"\n").unwrap();
            }
        }
        let err = doc_csv_query(&endless, None, None, 10).unwrap_err();
        assert_eq!(err.code(), "INVALID_PARAMS", "{err}");
        assert!(err.to_string().contains("CSV record is larger"), "{err}");

        // Many ordinary rows are no problem, whatever the file size.
        let long = dir.join("long.csv");
        {
            let mut f = File::create(&long).unwrap();
            f.write_all(b"n,text\n").unwrap();
            let row = format!("1,{}\n", "y".repeat(200));
            for _ in 0..20_000 {
                f.write_all(row.as_bytes()).unwrap();
            }
        }
        let q = doc_csv_query(&long, None, None, 3).unwrap();
        assert_eq!(q.total_matched, 20_000);
        assert_eq!(q.rows.len(), 3);
        assert!(q.truncated);

        let _ = fs::remove_dir_all(&dir);
    }
}
