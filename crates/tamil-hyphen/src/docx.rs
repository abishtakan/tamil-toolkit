use std::fs::{self, File, OpenOptions};
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::text::{hyphenate_text, is_tamil_char, tokenize_words, TextToken};
use crate::types::{DocxError, DocxStats, HyphenationConfig};

const SOFT_HYPHEN: char = '\u{00AD}';

/// Largest uncompressed size accepted for one archive entry. A small file can claim, or unpack to,
/// far more than the machine can hold.
const MAX_ENTRY_BYTES: u64 = 256 * 1024 * 1024;
/// Largest uncompressed size accepted for a whole archive.
const MAX_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;

/// Checks if a ZIP entry name represents a WordprocessingML part containing text prose.
pub fn is_prose_xml_part(name: &str) -> bool {
    let lower = name.to_lowercase();
    if lower == "word/document.xml"
        || lower == "word/footnotes.xml"
        || lower == "word/endnotes.xml"
        || lower == "word/comments.xml"
    {
        return true;
    }

    if (lower.starts_with("word/header") || lower.starts_with("word/footer"))
        && lower.ends_with(".xml")
    {
        return true;
    }

    false
}

/// Hyphenates text runs inside `<w:t>` and `<m:t>` XML elements while preserving all
/// XML formatting, attributes, non-text tags, and non-Tamil content verbatim.
pub fn process_xml_text(
    xml: &str,
    config: Option<&HyphenationConfig>,
    stats: &mut DocxStats,
) -> Result<String, String> {
    let mut out = String::with_capacity(xml.len() + 256);
    let mut cursor = 0;
    let bytes = xml.as_bytes();
    let len = bytes.len();
    // Past these there is no closing tag left to look for.
    let last_wt_close = xml.rfind("</w:t>");
    let last_mt_close = xml.rfind("</m:t>");

    while cursor < len {
        // Count paragraphs (<w:p> or <w:p ...)
        if bytes[cursor..].starts_with(b"<w:p") {
            let after_wp = cursor + 4;
            if after_wp < len {
                let next_b = bytes[after_wp];
                if next_b == b'>' || next_b.is_ascii_whitespace() {
                    stats.paragraphs_processed += 1;
                }
            }
        }

        // Search for text run tag start: <w:t or <m:t
        let is_wt = bytes[cursor..].starts_with(b"<w:t");
        let is_mt = bytes[cursor..].starts_with(b"<m:t");

        let last_close = if is_wt { last_wt_close } else { last_mt_close };
        if (is_wt || is_mt) && last_close.is_some_and(|close| cursor < close) {
            let tag_name = if is_wt { "w:t" } else { "m:t" };
            let tag_len = tag_name.len() + 1; // 4
            let after_tag = cursor + tag_len;

            if after_tag < len {
                let next_b = bytes[after_tag];
                // Must be followed by space, tab, newline, '>', or '/' (self-closing)
                if next_b == b'>' || next_b == b'/' || next_b.is_ascii_whitespace() {
                    // Find the end of this opening tag '>'
                    if let Some(open_tag_end_rel) = xml[cursor..].find('>') {
                        let open_tag_end = cursor + open_tag_end_rel;
                        let open_tag_str = &xml[cursor..=open_tag_end];

                        // Check if self-closing: e.g. <w:t/>
                        if open_tag_str.ends_with("/>") {
                            out.push_str(open_tag_str);
                            cursor = open_tag_end + 1;
                            continue;
                        }

                        // Find the matching closing tag </w:t> or </m:t>
                        let close_tag = format!("</{tag_name}>");
                        if let Some(close_tag_rel) = xml[open_tag_end + 1..].find(&close_tag) {
                            let text_start = open_tag_end + 1;
                            let text_end = open_tag_end + 1 + close_tag_rel;
                            let inner_text = &xml[text_start..text_end];

                            // Hyphenate the inner text if it contains Tamil
                            let mut has_tamil = false;
                            for c in inner_text.chars() {
                                if is_tamil_char(c) {
                                    has_tamil = true;
                                    break;
                                }
                            }

                            out.push_str(open_tag_str);

                            if has_tamil {
                                // Count pre-existing soft hyphens
                                let pre_soft_count =
                                    inner_text.chars().filter(|&c| c == SOFT_HYPHEN).count();

                                // Count Tamil words
                                for token in tokenize_words(inner_text) {
                                    if let TextToken::TamilWord(_) = token {
                                        stats.words_hyphenated += 1;
                                    }
                                }

                                let hyphenated = hyphenate_text(inner_text, config)?;
                                let post_soft_count =
                                    hyphenated.chars().filter(|&c| c == SOFT_HYPHEN).count();

                                if post_soft_count > pre_soft_count {
                                    stats.soft_hyphens_inserted += post_soft_count - pre_soft_count;
                                }

                                out.push_str(&hyphenated);
                            } else {
                                out.push_str(inner_text);
                            }

                            out.push_str(&close_tag);
                            cursor = text_end + close_tag.len();
                            continue;
                        }
                    }
                }
            }
        }

        // Regular character pass-through
        if let Some(ch) = xml[cursor..].chars().next() {
            out.push(ch);
            cursor += ch.len_utf8();
        } else {
            break;
        }
    }

    Ok(out)
}

/// Hyphenates an in-memory `.docx` archive byte buffer and returns the updated archive and statistics.
///
/// An archive with an entry over 256 MiB uncompressed, or over 1 GiB in total, is an error.
pub fn process_docx_bytes(
    data: &[u8],
    config: Option<&HyphenationConfig>,
) -> Result<(Vec<u8>, DocxStats), DocxError> {
    process_within(data, config, MAX_ENTRY_BYTES, MAX_TOTAL_BYTES)
}

fn process_within(
    data: &[u8],
    config: Option<&HyphenationConfig>,
    max_entry: u64,
    max_total: u64,
) -> Result<(Vec<u8>, DocxStats), DocxError> {
    let reader = Cursor::new(data);
    let mut archive = ZipArchive::new(reader)?;

    let out_buffer = Vec::with_capacity(data.len() + 2048);
    let out_cursor = Cursor::new(out_buffer);
    let mut writer = ZipWriter::new(out_cursor);

    let mut stats = DocxStats::default();
    let mut remaining = max_total;

    for i in 0..archive.len() {
        let mut file = archive.by_index(i)?;
        let name = file.name().to_string();

        let options = SimpleFileOptions::default()
            .compression_method(file.compression())
            .unix_permissions(file.unix_mode().unwrap_or(0o644));

        // The size in the header is only a claim, so the bytes read are what count.
        let limit = max_entry.min(remaining);
        let mut content = Vec::new();
        if file.size() <= limit {
            file.by_ref().take(limit + 1).read_to_end(&mut content)?;
        }
        if file.size() > limit || content.len() as u64 > limit {
            return Err(DocxError::InvalidArchive(format!(
                "'{name}' is too large: at most {max_entry} bytes per entry and {max_total} in \
                 total are accepted uncompressed"
            )));
        }
        remaining -= content.len() as u64;

        if is_prose_xml_part(&name) {
            let xml_str = String::from_utf8(content).map_err(|e| DocxError::XmlError {
                part: name.clone(),
                error: format!("UTF-8 decode error: {e}"),
            })?;

            let updated_xml = process_xml_text(&xml_str, config, &mut stats).map_err(|e| {
                DocxError::XmlError {
                    part: name.clone(),
                    error: e,
                }
            })?;

            if updated_xml != xml_str {
                stats.parts_updated += 1;
            }

            writer.start_file(&name, options)?;
            writer.write_all(updated_xml.as_bytes())?;
        } else {
            // Passthrough non-prose parts byte-for-byte
            writer.start_file(&name, options)?;
            writer.write_all(&content)?;
        }
    }

    let finished_cursor = writer.finish()?;
    Ok((finished_cursor.into_inner(), stats))
}

/// Writes `data` to a new file beside `target` and then renames it into place, so `target` is
/// always either the old file or the complete new one.
fn replace_file(target: &Path, data: &[u8]) -> io::Result<()> {
    let permissions = match fs::metadata(target) {
        // Renaming would get round a read-only file.
        Ok(existing) if existing.permissions().readonly() => {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("Output file is read-only: {}", target.display()),
            ))
        }
        Ok(existing) => Some(existing.permissions()),
        Err(_) => None,
    };

    let (temp_path, mut temp) = create_beside(target)?;
    let written = (|| {
        temp.write_all(data)?;
        temp.sync_all()?;
        drop(temp);
        if let Some(permissions) = permissions {
            fs::set_permissions(&temp_path, permissions)?;
        }
        fs::rename(&temp_path, target)
    })();
    if written.is_err() {
        // The write error is the one worth reporting.
        let _ = fs::remove_file(&temp_path);
    }
    written
}

/// Creates a file next to `target` under a name nothing else is using.
fn create_beside(target: &Path) -> io::Result<(PathBuf, File)> {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let mut attempt = 0u32;
    loop {
        let path = target.with_file_name(format!(".{name}.{}-{attempt}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && attempt < 1000 => attempt += 1,
            Err(e) => return Err(e),
        }
    }
}

/// Reads a `.docx` file from `input`, hyphenates all Tamil prose runs, and writes to `output`.
///
/// `output` may be `input` itself. An existing output is replaced only once the new file is complete.
pub fn process_docx_file<P: AsRef<Path>, Q: AsRef<Path>>(
    input: P,
    output: Q,
    config: Option<&HyphenationConfig>,
) -> Result<DocxStats, DocxError> {
    let input_path = input.as_ref();
    let output_path = output.as_ref();

    if !input_path.exists() {
        return Err(DocxError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("Input file not found: {}", input_path.display()),
        )));
    }

    let input_bytes = fs::read(input_path)?;
    let (output_bytes, stats) = process_docx_bytes(&input_bytes, config)?;

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            fs::create_dir_all(parent)?;
        }
    }
    // Follow a symbolic link to the file it names instead of replacing the link.
    let target = fs::canonicalize(output_path).unwrap_or_else(|_| output_path.to_path_buf());
    replace_file(&target, &output_bytes)?;

    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(entries: &[(&str, usize)]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, size) in entries {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(&vec![b' '; *size]).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn uncompressed_sizes_are_capped() {
        let data = archive(&[("word/document.xml", 600), ("word/media/a.png", 600)]);
        assert!(process_within(&data, None, 600, 1200).is_ok());

        let entry = process_within(&data, None, 599, 1200).unwrap_err();
        assert!(entry
            .to_string()
            .contains("'word/document.xml' is too large"));
        let total = process_within(&data, None, 600, 1199).unwrap_err();
        assert!(total
            .to_string()
            .contains("'word/media/a.png' is too large"));
    }

    /// The header claims 5 bytes; the entry unpacks to 5,000.
    #[test]
    fn an_understated_size_does_not_pass_the_cap() {
        let mut data = archive(&[("word/document.xml", 5000)]);
        let central = data.windows(4).position(|b| b == b"PK\x01\x02").unwrap();
        data[central + 24..central + 28].copy_from_slice(&5u32.to_le_bytes());
        let error = process_within(&data, None, 600, 1200).unwrap_err();
        assert!(error.to_string().contains("is too large"), "{error}");
    }
}
