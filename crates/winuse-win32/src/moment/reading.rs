//! What a line of text tells about the date or the time in it: which part is the year, the month
//! and so on, and what it leaves open.

use super::Part;
use crate::locale::{is_loose, DayWords};

/// What was found out about a field besides what it shows.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Known {
    pub month_is_first: Option<bool>,
    /// Its hours go to 24, so 6:05 is in the morning.
    pub counts_to_24: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Reading {
    /// The parts that can be changed, in their order.
    pub parts: Vec<Part>,
    pub doubt: Option<Doubt>,
    /// Right before the time stands a word that nobody knows.
    pub has_word_before_time: bool,
}

/// What a line leaves open. The numbers are places in [`Reading::parts`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Doubt {
    /// Each of the two can be the month and the day. This is how they usually are.
    Order { month: usize, day: usize },
    /// The hour at this place can be one before noon and one after it.
    Half(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sort {
    /// A number of a date.
    Number,
    /// A number that says what it is, as in 5日.
    Told(Part),
    Time,
    /// The month as a word, or as in 3月.
    Month(u32),
    /// Whether it is the half of the day before noon.
    Half(bool),
    Weekday,
    /// Some other word.
    Word,
}

/// A number or a word in a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Piece {
    pub at: usize,
    pub sort: Sort,
    /// That of the month, when it is a word.
    pub number: u32,
    pub digits: usize,
}

impl Piece {
    /// Whether it is a part of the field that can be changed.
    pub fn changes(&self) -> bool {
        !matches!(self.sort, Sort::Weekday | Sort::Word)
    }

    pub fn is_time(&self) -> bool {
        use Part::{Hour, Minute, Second};
        matches!(self.sort, Sort::Time | Sort::Told(Hour | Minute | Second))
    }
}

/// The pieces that can be changed, in their order.
pub(super) fn changing_in(shown: &str, words: &DayWords) -> Vec<Piece> {
    let mut pieces = pieces_of(shown, words);
    pieces.retain(Piece::changes);
    pieces
}

/// Read a line. `None` when it is not the whole of a date or a time.
pub(super) fn read(shown: &str, words: &DayWords, known: Known) -> Option<Reading> {
    let all = pieces_of(shown, words);
    let pieces: Vec<&Piece> = all.iter().filter(|piece| piece.changes()).collect();
    let mut clock = [Part::Hour, Part::Minute, Part::Second].into_iter();
    let mut parts = Vec::new();
    for piece in &pieces {
        parts.push(match piece.sort {
            Sort::Time => Some(clock.next()?),
            Sort::Told(part) => Some(part),
            Sort::Month(_) => Some(Part::Month),
            Sort::Half(_) => Some(Part::Half),
            Sort::Number if piece.digits == 4 => Some(Part::Year),
            Sort::Number | Sort::Weekday | Sort::Word => None,
        });
    }
    let has = |parts: &[Option<Part>], part| parts.contains(&Some(part));
    let open: Vec<usize> = (0..parts.len()).filter(|&at| parts[at].is_none()).collect();
    let mut doubt = None;
    match (has(&parts, Part::Month), has(&parts, Part::Day), &open[..]) {
        (_, _, []) => {}
        (true, false, &[day]) => parts[day] = Some(Part::Day),
        // A word that nobody knows could be the name of the month.
        (false, _, &[month]) if !all.iter().any(|it| it.sort == Sort::Word) => {
            parts[month] = Some(Part::Month);
        }
        (false, false, &[one, other]) => {
            let is_day = |at: usize| pieces[at].number > 12;
            let year = parts.iter().position(|part| *part == Some(Part::Year));
            let month_is_first = match (is_day(one), is_day(other)) {
                (true, true) => return None,
                (true, false) => Some(false),
                (false, true) => Some(true),
                (false, false) => known.month_is_first,
            };
            let usually = !words.day_first || year < Some(one);
            let (month, day) = match month_is_first.unwrap_or(usually) {
                true => (one, other),
                false => (other, one),
            };
            if month_is_first.is_none() {
                doubt = Some(Doubt::Order { month, day });
            }
            (parts[month], parts[day]) = (Some(Part::Month), Some(Part::Day));
        }
        _ => return None,
    }
    let parts = parts.into_iter().collect::<Option<Vec<Part>>>()?;
    if !is_whole(&parts)
        || pieces
            .iter()
            .zip(&parts)
            .any(|(it, part)| !it.can_be(*part))
    {
        return None;
    }
    let hour = parts.iter().position(|part| *part == Part::Hour);
    if let (Some(hour), false) = (hour, known.counts_to_24) {
        // This comes first: when it stays open, nothing else has been touched, and a limit of the
        // date could change the half that nobody sees.
        let tells = parts.contains(&Part::Half) || !(1..=12).contains(&pieces[hour].number);
        doubt = if tells {
            doubt
        } else {
            Some(Doubt::Half(hour))
        };
    }
    let time = all.iter().position(Piece::is_time);
    let before = time.and_then(|time| time.checked_sub(1));
    Some(Reading {
        parts,
        doubt,
        has_word_before_time: before.is_some_and(|before| all[before].sort == Sort::Word),
    })
}

impl Piece {
    fn can_be(&self, part: Part) -> bool {
        match part {
            Part::Year => self.digits == 4,
            Part::Month => (1..=12).contains(&self.number),
            Part::Day => (1..=31).contains(&self.number),
            Part::Hour => self.number < 24,
            Part::Minute | Part::Second => self.number < 60,
            Part::Half => true,
        }
    }
}

/// Whether these are all parts of a date, of a month, of a time or of both.
fn is_whole(parts: &[Part]) -> bool {
    use Part::{Day, Half, Hour, Minute, Month, Second, Year};
    let mut sorted = parts.to_vec();
    sorted.sort_unstable();
    let (date, time) = sorted.split_at(sorted.partition_point(|part| *part <= Day));
    let is_date = matches!(date, [] | [Year, Month] | [Year, Month, Day]);
    let is_time = matches!(
        time,
        [] | [Hour, Minute]
            | [Hour, Minute, Second]
            | [Hour, Minute, Half]
            | [Hour, Minute, Second, Half]
    );
    !parts.is_empty() && is_date && is_time
}

/// What a word can mean. What it does mean is known only from what stands around it.
#[derive(Debug, Clone, Copy, Default)]
struct Meaning {
    length: usize,
    half: Option<bool>,
    month: Option<u32>,
    is_weekday: bool,
}

pub(super) fn pieces_of(line: &str, words: &DayWords) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut meanings: Vec<Meaning> = Vec::new();
    let (mut at, mut after_colon) = (0, false);
    while let Some(first) = line[at..].chars().next() {
        let rest = &line[at..];
        let mut piece = Piece {
            at,
            sort: Sort::Word,
            number: 0,
            digits: 0,
        };
        let mut meaning = Meaning::default();
        if digit(first).is_some() {
            let digits = rest.chars().map_while(|sign| Some((sign, digit(sign)?)));
            for (sign, digit) in digits {
                piece.number = piece.number.saturating_mul(10).saturating_add(digit);
                piece.digits += 1;
                meaning.length += sign.len_utf8();
            }
            let behind = &rest[meaning.length..];
            let sign = behind.chars().next();
            piece.sort = match sign.and_then(part_of) {
                Some(Part::Month) => Sort::Month(piece.number),
                Some(part) => Sort::Told(part),
                None if after_colon || behind.trim_start().starts_with(is_colon) => Sort::Time,
                None => Sort::Number,
            };
            if sign.and_then(part_of).is_some() {
                meaning.length += sign.map_or(0, char::len_utf8);
            }
        } else if is_letter(first) && !is_between_date_and_time(line, at) {
            meaning = meaning_at(line, at, words);
        }
        after_colon = is_colon(first) || after_colon && first.is_whitespace();
        at += meaning.length.max(first.len_utf8());
        if meaning.length > 0 {
            pieces.push(piece);
            meanings.push(meaning);
        }
    }
    tell_the_words_apart(&mut pieces, &meanings);
    pieces
}

/// Some words are the short name of a month and of a day of the week, as "mar" in Spanish. And
/// what says the half of the day beside a time is another word elsewhere: "am 5. März".
fn tell_the_words_apart(pieces: &mut [Piece], meanings: &[Meaning]) {
    let is_time = |at: Option<usize>| at.and_then(|at| pieces.get(at)).is_some_and(Piece::is_time);
    let halves: Vec<Option<bool>> = (0..pieces.len())
        .map(|at| {
            meanings[at]
                .half
                .filter(|_| is_time(at.checked_sub(1)) || is_time(Some(at + 1)))
        })
        .collect();
    let has_sign = pieces.iter().any(|it| matches!(it.sort, Sort::Month(_)));
    let open = pieces
        .iter()
        .filter(|it| it.sort == Sort::Number && it.digits < 3)
        .count();
    let names: Vec<usize> = (0..pieces.len())
        .filter(|&at| !has_sign && halves[at].is_none() && meanings[at].month.is_some())
        .collect();
    let (weekdays, sure): (Vec<usize>, Vec<usize>) =
        names.into_iter().partition(|&at| meanings[at].is_weekday);
    let month = match (&sure[..], &weekdays[..]) {
        (&[month], _) => Some(month),
        // Two numbers are the day and the month already.
        ([], &[month]) if open < 2 => Some(month),
        // The day of the week stands at one of the ends.
        ([], &[0, month]) | ([], &[month, _]) if open < 2 => Some(month),
        _ => None,
    };
    for (at, piece) in pieces.iter_mut().enumerate() {
        if let Some(half) = halves[at] {
            piece.sort = Sort::Half(half);
        } else if let Some(number) = meanings[at].month.filter(|_| month == Some(at)) {
            (piece.sort, piece.number) = (Sort::Month(number), number);
        } else if meanings[at].is_weekday {
            piece.sort = Sort::Weekday;
        }
    }
}

/// The word that begins at a place. One that nobody knows goes on until a known one begins.
fn meaning_at(line: &str, at: usize, words: &DayWords) -> Meaning {
    let known = known_at(line, at, words);
    if known.length > 0 {
        return known;
    }
    let letters = line[at..].char_indices().skip(1);
    let end = letters
        .take_while(|(_, sign)| is_letter(*sign))
        .find(|(length, _)| known_at(line, at + length, words).length > 0)
        .map(|(length, _)| length);
    let whole = || line[at..].find(|sign| !is_letter(sign));
    Meaning {
        length: end.or_else(whole).unwrap_or(line.len() - at),
        ..Meaning::default()
    }
}

/// The longest known word at a place, with all that it can mean.
fn known_at(line: &str, at: usize, words: &DayWords) -> Meaning {
    let none = Meaning::default();
    let halves = words.halves.iter().map(|(word, half)| {
        let half = Some(*half);
        (word, Meaning { half, ..none })
    });
    let months = words.months.iter().map(|(word, month)| {
        let month = Some(*month);
        (word, Meaning { month, ..none })
    });
    let weekdays = words.weekdays.iter().map(|word| {
        let is_weekday = true;
        (word, Meaning { is_weekday, ..none })
    });
    let before = line[..at].chars().next_back();
    let mut found = none;
    for (word, meaning) in halves.chain(months).chain(weekdays) {
        let length = length_at(&line[at..], before, word).unwrap_or(0);
        if length > found.length {
            found = Meaning { length, ..meaning };
        } else if length == found.length && length > 0 {
            found.half = found.half.or(meaning.half);
            found.month = found.month.or(meaning.month);
            found.is_weekday |= meaning.is_weekday;
        }
    }
    found
}

/// How much of a text a word at its beginning takes, which was written as
/// [`folded`](crate::locale::folded) does it. `None` when another word stands there.
fn length_at(text: &str, before: Option<char>, word: &str) -> Option<usize> {
    // Chinese and Japanese put no spaces between words.
    let ends_at = |sign: char, next: Option<char>| {
        ('\u{4e00}'..='\u{9fff}').contains(&sign) || !next.is_some_and(is_letter)
    };
    if !ends_at(word.chars().next()?, before) {
        return None;
    }
    let mut wanted = word.chars().peekable();
    for (at, sign) in text.char_indices() {
        if is_loose(sign) && at > 0 {
            continue;
        }
        if !sign.to_lowercase().all(|sign| wanted.next() == Some(sign)) {
            return None;
        }
        if wanted.peek().is_none() {
            let end = at + sign.len_utf8();
            return ends_at(sign, text[end..].chars().next()).then_some(end);
        }
    }
    None
}

/// The T in 2026-12-24T18:05.
fn is_between_date_and_time(line: &str, at: usize) -> bool {
    let is_digit = |sign: Option<char>| sign.is_some_and(|sign| digit(sign).is_some());
    let behind = line[at..].strip_prefix('T');
    is_digit(line[..at].chars().next_back()) && is_digit(behind.and_then(|it| it.chars().next()))
}

fn is_colon(sign: char) -> bool {
    matches!(sign, ':' | '：')
}

/// What a sign behind a number says about it, in Chinese, Japanese and Korean.
fn part_of(sign: char) -> Option<Part> {
    Some(match sign {
        '年' | '년' => Part::Year,
        '月' | '월' => Part::Month,
        '日' | '일' => Part::Day,
        '時' | '时' | '시' => Part::Hour,
        '分' | '분' => Part::Minute,
        '秒' | '초' => Part::Second,
        _ => return None,
    })
}

/// Many countries have digits of their own.
fn digit(sign: char) -> Option<u32> {
    const ZEROS: [char; 9] = ['0', '٠', '۰', '०', '০', '๐', '༠', '၀', '０'];
    let value = |zero: &char| u32::from(sign).checked_sub(u32::from(*zero));
    ZEROS.iter().filter_map(value).find(|value| *value < 10)
}

/// Whether a sign is a part of a word. In many scripts words also have signs that are no letters.
fn is_letter(sign: char) -> bool {
    let is_between_words = matches!(
        u32::from(sign),
        0..=0x7F | 0xA0..=0xBF | 0x60C | 0x61B | 0x964 | 0x965 | 0x1360..=0x1368
            | 0x2000..=0x206F | 0x2E00..=0x2E7F | 0x3000..=0x303F | 0xFF00..=0xFF20
    );
    sign.is_alphabetic() || !is_between_words && !sign.is_whitespace() && digit(sign).is_none()
}

#[cfg(test)]
mod tests {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::{BOOL, LPARAM, SYSTEMTIME};
    use windows::Win32::Globalization::{
        EnumSystemLocalesEx, GetDateFormatEx, GetLocaleInfoEx, GetTimeFormatEx,
        ENUM_DATE_FORMATS_FLAGS, LOCALE_ALL, LOCALE_SLONGDATE, LOCALE_SSHORTDATE,
        TIME_FORMAT_FLAGS,
    };

    use super::*;
    use Part::{Day, Half, Hour, Minute, Month, Second, Year};

    fn in_english(shown: &str) -> Option<Reading> {
        read(shown, &DayWords::of(Some("en-US")), Known::default())
    }

    #[test]
    fn a_line_tells_the_order_of_its_parts_by_what_it_shows() {
        for (shown, parts) in [
            ("2026/03/15", vec![Year, Month, Day]),
            ("2026/15/03", vec![Year, Day, Month]),
            ("3/15/2026", vec![Month, Day, Year]),
            ("15.03.2026", vec![Day, Month, Year]),
            ("2026年3月5日 星期四", vec![Year, Month, Day]),
            ("2026년 3월 5일 목요일", vec![Year, Month, Day]),
            ("Friday, March 5, 2026", vec![Month, Day, Year]),
            ("5 March 2026", vec![Day, Month, Year]),
            ("5 Mar 2026", vec![Day, Month, Year]),
            ("5. 3月 2026", vec![Day, Month, Year]),
            ("2026年3月", vec![Year, Month]),
            ("March 2026", vec![Month, Year]),
            ("03/2028", vec![Month, Year]),
            ("18:15:30", vec![Hour, Minute, Second]),
            ("10:15 PM", vec![Hour, Minute, Half]),
            ("午後10時15分", vec![Half, Hour, Minute]),
            ("2026-03-15 00:15", vec![Year, Month, Day, Hour, Minute]),
            ("2026-03-15T18:15", vec![Year, Month, Day, Hour, Minute]),
            ("۱۵/۰۳/۲۰۲۶", vec![Day, Month, Year]),
        ] {
            let reading = in_english(shown).unwrap_or_else(|| panic!("{shown}"));
            assert_eq!((reading.parts, reading.doubt), (parts, None), "{shown}");
        }
        for shown in [
            "",
            "never",
            "26/03/15",
            "3 2026 5 7",
            "7",
            "2026",
            "5. March",
            "13/14/2026",
            "24/2026",
            "5 brumaire 2026",
            "10.15",
            "10:75",
            "March April 2026",
        ] {
            assert_eq!(in_english(shown), None, "{shown}");
        }
    }

    #[test]
    fn a_line_can_leave_open_which_number_is_the_day() {
        let words = DayWords::of(Some("en-US"));
        let at = |month, day| Some(Doubt::Order { month, day });
        for (shown, doubt) in [
            ("5/3/2026", at(0, 1)),
            ("2026-03-05", at(1, 2)),
            ("Thursday 3/5/2026", at(0, 1)),
        ] {
            assert_eq!(in_english(shown).unwrap().doubt, doubt, "{shown}");
        }
        let british = DayWords::of(Some("en-GB"));
        let reading = read("5/3/2026", &british, Known::default()).unwrap();
        assert_eq!(reading.doubt, at(1, 0));
        for (is_first, parts) in [(true, [Month, Day, Year]), (false, [Day, Month, Year])] {
            let known = Known {
                month_is_first: Some(is_first),
                ..Known::default()
            };
            let reading = read("5/3/2026", &words, known).unwrap();
            assert_eq!((&reading.parts[..], reading.doubt), (&parts[..], None));
        }
    }

    #[test]
    fn a_line_can_leave_open_which_half_of_the_day_it_means() {
        let doubt = |shown: &str| in_english(shown).unwrap().doubt;
        let half = |at| Some(Doubt::Half(at));
        for shown in ["10:15", "12:15 Uhr", "tarde 10:15"] {
            assert_eq!(doubt(shown), half(0), "{shown}");
        }
        assert_eq!(doubt("15 March 2026 10:15"), half(3));
        for shown in [
            "00:15",
            "13:15",
            "18:15 Uhr",
            "um 18:15",
            "10:15 am",
            "12:15 PM",
        ] {
            assert_eq!(doubt(shown), None, "{shown}");
        }
        for (shown, has_word) in [
            ("tarde 10:15", true),
            ("5/3/2026 um 18:15", true),
            ("10:15 Uhr", false),
            ("AM 10:15", false),
            ("5 March 2026 10:15", false),
            ("2026-03-05T10:15", false),
        ] {
            assert_eq!(
                in_english(shown).unwrap().has_word_before_time,
                has_word,
                "{shown}"
            );
        }
        // The month and the day come after it.
        assert_eq!(doubt("3/5/2026 10:15"), half(3));
        let order = Some(Doubt::Order { month: 0, day: 1 });
        assert_eq!(doubt("3/5/2026 13:15"), order);
    }

    #[test]
    fn the_half_of_the_day_is_known_in_the_language_of_the_program() {
        let halves = |shown: &str, language: &str| {
            let words = DayWords::of(Some(language));
            let half = |piece: &Piece| match piece.sort {
                Sort::Half(is_before_noon) => Some(is_before_noon),
                _ => None,
            };
            let halves: Vec<bool> = pieces_of(shown, &words).iter().filter_map(half).collect();
            halves
        };
        for (before, after, language) in [
            ("10:15 a. m.", "10:15 p. m.", "es-MX"),
            ("10:15 a.\u{a0}m.", "10:15 p.\u{202f}m.", "es-CO"),
            ("오전 10:15", "오후 10:15", "ko-KR"),
            ("午前 10:15", "午後10:15", "ja-JP"),
            ("2026/3/5 上午10:15", "2026年3月5日下午10:15", "zh-CN"),
            ("de. 10:15", "10:15 du.", "hu-HU"),
            ("10:15 ق.ظ", "10:15 ب.ظ.", "fa-IR"),
            ("10:15 ص", "10:15 م", "ar-EG"),
            ("10:15 π.μ.", "10:15 μ.μ.", "el-CY"),
            ("10:15 पूर्वाह्न", "10:15 अपराह्न", "ne-NP"),
            ("10:15 A", "10:15 p", "en-US"),
            ("10:15:30 AM", "10:15:30 pm", "de-DE"),
        ] {
            // On a PC in this language, and on one in another.
            for language in [language, "de-DE"] {
                assert_eq!(halves(before, language), [true], "{before} {language}");
                assert_eq!(halves(after, language), [false], "{after} {language}");
            }
        }
        // Only beside a time: these are "on the fifth" and "the fifth of March".
        assert!(halves("am 5.3.2026", "de-DE").is_empty());
        assert!(halves("5 de marzo de 2026 18:15", "es-MX").is_empty());
        assert!(halves("10:15 午", "ja-JP").is_empty(), "both begin with it");
    }

    #[test]
    fn a_name_can_be_that_of_a_month_and_of_a_day_of_the_week() {
        let mut words = DayWords::of(Some("en-US"));
        words.weekdays.insert("mar".into());
        let parts = |shown: &str| read(shown, &words, Known::default()).map(|it| it.parts);
        assert_eq!(parts("mar 5 mar 2026"), Some(vec![Day, Month, Year]));
        assert_eq!(parts("5 mar 2026"), Some(vec![Day, Month, Year]));
        assert_eq!(parts("5 mar 2026 mar"), Some(vec![Day, Month, Year]));
        assert_eq!(parts("mar 5 may 2026"), Some(vec![Day, Month, Year]));
        assert_eq!(parts("mar 15/3/2026"), Some(vec![Day, Month, Year]));
    }

    /// What the parts of a picture are, as "dd/MM/yyyy h:mm tt".
    fn parts_of_a_picture(picture: &str) -> Vec<Part> {
        let mut parts: Vec<Part> = Vec::new();
        let (mut last, mut length, mut in_quotes) = (' ', 0, false);
        for sign in picture.chars().chain([' ']) {
            if sign == last && !in_quotes {
                length += 1;
                continue;
            }
            match last {
                'y' => parts.push(Year),
                'M' => parts.push(Month),
                'd' if length < 3 => parts.push(Day),
                'h' | 'H' => parts.push(Hour),
                'm' => parts.push(Minute),
                's' => parts.push(Second),
                't' => parts.push(Half),
                _ => {}
            }
            if sign == '\'' {
                in_quotes = !in_quotes;
            }
            (last, length) = (if in_quotes { ' ' } else { sign }, 1);
        }
        parts
    }

    /// Every language of Windows writes some days and times in its own way. None of them may be
    /// read in the wrong way; most have to be read.
    #[test]
    fn no_language_of_windows_is_read_wrongly() {
        unsafe extern "system" fn add(name: PCWSTR, _: u32, all: LPARAM) -> BOOL {
            let all = &mut *(all.0 as *mut Vec<String>);
            all.push(name.to_string().unwrap());
            true.into()
        }
        let mut languages: Vec<String> = Vec::new();
        // SAFETY: the callback gets the list back, and runs only during the call.
        unsafe {
            let all = LPARAM(&raw mut languages as isize);
            EnumSystemLocalesEx(Some(add), LOCALE_ALL, all, None).unwrap();
        }
        let text = |buffer: &[u16], length: i32| {
            String::from_utf16_lossy(&buffer[..length.max(1) as usize - 1])
        };
        let (mut read_right, mut all) = (0, 0);
        for language in languages.iter().filter(|name| name.contains('-')) {
            let name = HSTRING::from(language);
            let words = DayWords::of(Some(language));
            let mut buffer = [0u16; 300];
            let mut picture = |which| {
                // SAFETY: fills in the buffer.
                let length = unsafe { GetLocaleInfoEx(&name, which, Some(&mut buffer)) };
                text(&buffer, length)
            };
            let dates = [picture(LOCALE_SSHORTDATE), picture(LOCALE_SLONGDATE)];
            for date in dates {
                for (month, day, hour) in [(3, 5, 10), (12, 24, 0), (11, 10, 22), (5, 3, 12)] {
                    let now = SYSTEMTIME {
                        wYear: 2026,
                        wMonth: month,
                        wDay: day,
                        wHour: hour,
                        wMinute: 15,
                        ..SYSTEMTIME::default()
                    };
                    let mut buffers = ([0u16; 300], [0u16; 300]);
                    // SAFETY: as above.
                    let lengths = unsafe {
                        let (date, time) = (HSTRING::from(&date), HSTRING::from("h:mm tt"));
                        let (first, second) = (&mut buffers.0, &mut buffers.1);
                        let flags = ENUM_DATE_FORMATS_FLAGS(0);
                        let none = PCWSTR::null();
                        (
                            GetDateFormatEx(&name, flags, Some(&now), &date, Some(first), none),
                            GetTimeFormatEx(
                                &name,
                                TIME_FORMAT_FLAGS(0),
                                Some(&now),
                                &time,
                                Some(second),
                            ),
                        )
                    };
                    let [shown, time] = [text(&buffers.0, lengths.0), text(&buffers.1, lengths.1)];
                    let shown = format!("{shown} {time}");
                    let mut expected = parts_of_a_picture(&date);
                    // Not every language has words for it.
                    let has_half = time.contains(|sign: char| is_letter(sign));
                    expected.extend([Hour, Minute]);
                    expected.extend(has_half.then_some(Half));
                    all += 1;
                    let Some(reading) = read(&shown, &words, Known::default()) else {
                        continue;
                    };
                    let is_right = match reading.doubt {
                        // Both ways are open, and one of them is right.
                        Some(Doubt::Order { month, day }) => {
                            let mut other = reading.parts.clone();
                            other.swap(month, day);
                            reading.parts == expected || other == expected
                        }
                        Some(Doubt::Half { .. }) => !has_half && reading.parts == expected,
                        None => reading.parts == expected,
                    };
                    assert!(is_right, "{language}: {shown:?} as {reading:?}");
                    let half =
                        pieces_of(&shown, &words)
                            .iter()
                            .find_map(|piece| match piece.sort {
                                Sort::Half(is_before_noon) => Some(is_before_noon),
                                _ => None,
                            });
                    assert_ne!(half, Some(hour >= 12), "{language}: {shown:?}");
                    read_right += 1;
                }
            }
        }
        // Left out are two digits for the year, other calendars, and names within other words.
        assert!(read_right * 10 > all * 9, "{read_right} of {all}");
    }
}
