use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const EMBEDDED_SKILL_MD: &str =
    include_str!("../../../skill_template/deskuse-computer-use/SKILL.md");

/// Name of the file Gemini looks for. It must sit at the root of the uploaded ZIP: an archive
/// that only has `some-folder/SKILL.md` is answered with "Please upload a SKILL.md file".
const SKILL_FILE_NAME: &str = "SKILL.md";

/// Build the `deskuse-computer-use.zip` skill bundle in the format Gemini accepts.
///
/// Layout (Gemini Apps Help, "Create & manage skills"): `SKILL.md` at the archive root, any
/// other file next to it under its relative path. With `custom_template_dir` the files of that
/// folder become the archive content; the folder itself must contain `SKILL.md`.
pub fn build_skill_zip(output_dir: &Path, custom_template_dir: Option<&Path>) -> Result<PathBuf> {
    fs::create_dir_all(output_dir)?;
    let out_path = output_dir.join("deskuse-computer-use.zip");

    if let Some(dir) = custom_template_dir.filter(|d| d.exists()) {
        if !dir.join(SKILL_FILE_NAME).is_file() {
            anyhow::bail!(
                "skill template folder {} has no {SKILL_FILE_NAME} at its top level",
                dir.display()
            );
        }
        let mut zip = new_zip(&out_path)?;
        add_dir_recursive(&mut zip, dir, dir, zip_options())?;
        zip.finish()?;
        return Ok(out_path);
    }

    let mut zip = new_zip(&out_path)?;
    zip.start_file(SKILL_FILE_NAME, zip_options())?;
    zip.write_all(EMBEDDED_SKILL_MD.as_bytes())?;
    zip.finish()?;
    Ok(out_path)
}

fn new_zip(out_path: &Path) -> Result<ZipWriter<File>> {
    let file = File::create(out_path)
        .with_context(|| format!("failed creating skill zip at {}", out_path.display()))?;
    Ok(ZipWriter::new(file))
}

fn zip_options() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)
}

fn add_dir_recursive(
    zip: &mut ZipWriter<File>,
    root: &Path,
    current: &Path,
    options: SimpleFileOptions,
) -> Result<()> {
    for entry in fs::read_dir(current)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            add_dir_recursive(zip, root, &path, options)?;
        } else {
            // Relative to the template folder, with `/` separators: the template's own
            // `SKILL.md` lands at the archive root.
            let rel = path.strip_prefix(root)?;
            let name = rel.to_string_lossy().replace('\\', "/");
            zip.start_file(name, options)?;
            let bytes = fs::read(&path)?;
            zip.write_all(&bytes)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("winuse_skill_{tag}_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn entry_names(zip_path: &Path) -> Vec<String> {
        let archive = zip::ZipArchive::new(File::open(zip_path).unwrap()).unwrap();
        let mut names: Vec<String> = archive
            .file_names()
            .map(|name| name.expect("entry name must be valid UTF-8").into_owned())
            .collect();
        names.sort();
        names
    }

    /// Gemini requires `SKILL.md` at the root of the uploaded ZIP. The bundle used to contain
    /// only `deskuse-computer-use/SKILL.md`.
    #[test]
    fn skill_zip_has_skill_md_at_the_archive_root() {
        let tmp = temp_dir("root");
        let out = build_skill_zip(&tmp, None).expect("build skill zip");
        assert_eq!(out.file_name().unwrap(), "deskuse-computer-use.zip");
        assert_eq!(entry_names(&out), ["SKILL.md"]);

        let mut archive = zip::ZipArchive::new(File::open(&out).unwrap()).unwrap();
        assert!(archive.by_name("deskuse-computer-use/SKILL.md").is_err());
        let mut content = String::new();
        archive
            .by_name("SKILL.md")
            .unwrap()
            .read_to_string(&mut content)
            .unwrap();
        assert_eq!(content, EMBEDDED_SKILL_MD);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// The documented format limits for an uploaded skill: front matter between `---` lines with
    /// a kebab-case `name` of at most 64 characters and a `description` of at most 1,024, a
    /// non-empty body, `SKILL.md` below 10 MB.
    #[test]
    fn embedded_skill_md_meets_the_documented_upload_format() {
        let text = EMBEDDED_SKILL_MD.replace("\r\n", "\n");
        assert!(text.len() < 10 * 1024 * 1024);
        let rest = text
            .strip_prefix("---\n")
            .expect("SKILL.md must start with front matter");
        let (front, body) = rest
            .split_once("\n---\n")
            .expect("front matter must be closed by a --- line");
        let field = |key: &str| -> String {
            front
                .lines()
                .find_map(|l| l.strip_prefix(&format!("{key}:")))
                .unwrap_or_else(|| panic!("front matter needs '{key}:'"))
                .trim()
                .to_string()
        };
        let name = field("name");
        assert_eq!(name, "deskuse-computer-use");
        assert!(name.chars().count() <= 64);
        assert!(name
            .chars()
            .all(|c| c.is_lowercase() || c.is_ascii_digit() || c == '-'));
        assert!(!name.starts_with('-') && !name.ends_with('-'));
        let description = field("description");
        assert!(!description.is_empty());
        assert!(
            description.chars().count() <= 1024,
            "description has {} characters",
            description.chars().count()
        );
        assert!(!body.trim().is_empty(), "SKILL.md needs a body");
    }

    /// The skill is read by the model and shown to the user in Gemini: it uses the product
    /// name ("DeskUse"), makes no promise about approval prompts
    /// that strict approval mode would break, and still carries its operating rules.
    #[test]
    fn embedded_skill_md_uses_the_product_name_and_keeps_its_rules() {
        let text = EMBEDDED_SKILL_MD;
        assert!(text.contains("**DeskUse**"));
        for banned in [
            "Gemini WinUse",
            "Gemini WinUse RS",
            "Super-MCP",
            "AGI",
            "High-speed",
            "high-speed",
            "no internal approval popups",
        ] {
            assert!(!text.contains(banned), "SKILL.md still says '{banned}'");
        }
        for rule in [
            "action=\"batch\"",
            "`target_window`",
            "`observation_id`",
            "`AMBIGUOUS`",
            "`FOCUS_FAILED`",
            "<UNTRUSTED_DESKTOP_OBSERVATION>",
            "`USER_CONTROL`",
            "`EMERGENCY_STOPPED`",
            "`CONTROL_RETURNED`",
            "`LOOK_ONLY`",
            "`find: \"Save\"`",
            "`POLICY_DENIED`",
            "`APPROVAL_DENIED`",
            "`APPROVAL_TIMEOUT`",
            "action=\"request_human\"",
        ] {
            assert!(text.contains(rule), "SKILL.md lost its rule about {rule}");
        }
    }

    #[test]
    fn custom_template_files_keep_their_relative_paths_and_need_a_root_skill_md() {
        let tmp = temp_dir("custom");
        let template = tmp.join("my-template");
        fs::create_dir_all(template.join("references")).unwrap();
        fs::write(
            template.join("SKILL.md"),
            "---\nname: custom\ndescription: d\n---\nbody\n",
        )
        .unwrap();
        fs::write(template.join("references").join("guide.md"), "guide").unwrap();

        let out = build_skill_zip(&tmp.join("out"), Some(&template)).unwrap();
        assert_eq!(entry_names(&out), ["SKILL.md", "references/guide.md"]);

        // A template folder without SKILL.md at its top level cannot produce a valid bundle.
        let broken = tmp.join("broken");
        fs::create_dir_all(broken.join("nested")).unwrap();
        fs::write(broken.join("nested").join("SKILL.md"), "x").unwrap();
        let err = build_skill_zip(&tmp.join("out2"), Some(&broken)).unwrap_err();
        assert!(err.to_string().contains("SKILL.md"), "{err}");

        // A template path that does not exist falls back to the built-in skill, as before.
        let fallback = build_skill_zip(&tmp.join("out3"), Some(&tmp.join("missing"))).unwrap();
        assert_eq!(entry_names(&fallback), ["SKILL.md"]);
        let _ = fs::remove_dir_all(&tmp);
    }
}
