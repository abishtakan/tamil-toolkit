use tamil_norm::normalize_nfc;
use unicode_segmentation::UnicodeSegmentation;

use crate::syllable::hyphenation_points;
use crate::types::{HyphenationConfig, WrapResult};

const SOFT_HYPHEN: char = '\u{00AD}';

/// Checks if a character is within the Unicode Tamil block.
pub fn is_tamil_char(c: char) -> bool {
    matches!(c, '\u{0B80}'..='\u{0BFF}')
}

/// Token in a text stream: either a contiguous run of Tamil letters, or non-Tamil delimiters.
#[derive(Debug, PartialEq, Eq)]
pub enum TextToken<'a> {
    TamilWord(&'a str),
    NonTamil(&'a str),
}

/// Tokenizes text into contiguous Tamil word runs and non-Tamil runs.
///
/// Note: Soft hyphens inside a Tamil word are included in the word token to allow idempotency.
pub fn tokenize_words(text: &str) -> Vec<TextToken<'_>> {
    let mut tokens = Vec::new();
    let mut current_start = 0;
    let mut in_tamil = false;

    let chars_indices: Vec<(usize, char)> = text.char_indices().collect();
    let len = text.len();

    let mut i = 0;
    while i < chars_indices.len() {
        let (byte_idx, c) = chars_indices[i];
        let is_tamil = is_tamil_char(c) || (in_tamil && c == SOFT_HYPHEN);

        if i == 0 {
            in_tamil = is_tamil;
            current_start = byte_idx;
        } else if is_tamil != in_tamil {
            // State change: flush current token
            let slice = &text[current_start..byte_idx];
            if in_tamil {
                tokens.push(TextToken::TamilWord(slice));
            } else {
                tokens.push(TextToken::NonTamil(slice));
            }
            current_start = byte_idx;
            in_tamil = is_tamil;
        }
        i += 1;
    }

    if current_start < len {
        let slice = &text[current_start..len];
        if in_tamil {
            tokens.push(TextToken::TamilWord(slice));
        } else {
            tokens.push(TextToken::NonTamil(slice));
        }
    }

    tokens
}

/// Links and addresses must stay exactly as typed: a hyphen would change where they lead.
fn is_link(chunk: &str) -> bool {
    chunk.contains("://") || chunk.contains("www.") || chunk.contains('@')
}

/// Returns a Tamil word in NFC, soft hyphens included, with the byte offset of every computed
/// break point where the author has not already placed a soft hyphen.
fn word_breaks(word: &str, cfg: &HyphenationConfig) -> Result<(String, Vec<usize>), String> {
    let text = normalize_nfc(word);
    let bare: String = text.chars().filter(|&c| c != SOFT_HYPHEN).collect();
    let points = hyphenation_points(&bare, Some(cfg))?;
    if normalize_nfc(&bare) != bare {
        // A soft hyphen holds the halves of a vowel sign apart. The points describe the joined
        // letter, so none of them can be placed in this text.
        return Ok((text, Vec::new()));
    }

    let mut points = points.iter().map(|point| point.byte_offset).peekable();
    let mut breaks = Vec::new();
    let mut bare_offset = 0;
    for (offset, c) in text.char_indices() {
        let is_point = points.next_if_eq(&bare_offset).is_some();
        if c != SOFT_HYPHEN {
            if is_point {
                breaks.push(offset);
            }
            bare_offset += c.len_utf8();
        }
    }
    Ok((text, breaks))
}

/// Hyphenates arbitrary text, scanning for Tamil word tokens and injecting delimiters.
///
/// Soft hyphens already in the text stay where they are, and no delimiter is added next to one,
/// so hyphenating with the default delimiter twice changes nothing. Links and email addresses are
/// left alone.
pub fn hyphenate_text(text: &str, config: Option<&HyphenationConfig>) -> Result<String, String> {
    let default_cfg = HyphenationConfig::default();
    let cfg = config.unwrap_or(&default_cfg);

    let mut out = String::with_capacity(text.len() + 16);
    for chunk in text.split_inclusive(char::is_whitespace) {
        if is_link(chunk) {
            out.push_str(chunk);
            continue;
        }
        for token in tokenize_words(chunk) {
            match token {
                TextToken::NonTamil(s) => out.push_str(s),
                TextToken::TamilWord(word) => {
                    let (word, breaks) = word_breaks(word, cfg)?;
                    let mut start = 0;
                    for end in breaks {
                        out.push_str(&word[start..end]);
                        out.push_str(&cfg.delimiter);
                        start = end;
                    }
                    out.push_str(&word[start..]);
                }
            }
        }
    }

    Ok(out)
}

/// Splits a whitespace-delimited word into the pieces a line may end after: computed break points
/// and the author's own soft hyphens, which stay at the end of their piece.
fn line_pieces(word: &str, cfg: &HyphenationConfig) -> Result<Vec<String>, String> {
    if is_link(word) {
        return Ok(vec![word.to_string()]);
    }
    let mut pieces = vec![String::new()];
    for token in tokenize_words(word) {
        match token {
            TextToken::NonTamil(s) => pieces.last_mut().expect("never empty").push_str(s),
            TextToken::TamilWord(tamil) => {
                let (tamil, mut breaks) = word_breaks(tamil, cfg)?;
                breaks.extend(
                    tamil
                        .match_indices(SOFT_HYPHEN)
                        .map(|(offset, hyphen)| offset + hyphen.len())
                        .filter(|&end| !tamil[end..].starts_with(SOFT_HYPHEN) && end < tamil.len()),
                );
                breaks.sort_unstable();
                let mut start = 0;
                for end in breaks {
                    pieces
                        .last_mut()
                        .expect("never empty")
                        .push_str(&tamil[start..end]);
                    pieces.push(String::new());
                    start = end;
                }
                pieces
                    .last_mut()
                    .expect("never empty")
                    .push_str(&tamil[start..]);
            }
        }
    }
    Ok(pieces)
}

fn width(text: &str) -> usize {
    text.graphemes(true).count()
}

/// Wraps Tamil and mixed-script text to a specified maximum width (in grapheme clusters).
///
/// A line is longer than `max_width` only when its last word has no break that fits.
pub fn wrap_text(
    text: &str,
    max_width: usize,
    config: Option<&HyphenationConfig>,
) -> Result<WrapResult, String> {
    if max_width < 2 {
        return Err("max_width must be at least 2".to_string());
    }

    let default_cfg = HyphenationConfig {
        delimiter: "-".to_string(),
        ..HyphenationConfig::default()
    };
    let cfg = config.unwrap_or(&default_cfg);
    // The mark shown where a word is broken; a soft hyphen already there is not repeated.
    let mark_after = |piece: &str| {
        if piece.ends_with(cfg.delimiter.as_str()) {
            ""
        } else {
            cfg.delimiter.as_str()
        }
    };

    let mut lines = Vec::new();
    let mut broken_words_count = 0;

    let mut line = String::new();
    let mut line_width = 0;

    // Process whitespace-separated chunks while preserving paragraph breaks
    for paragraph in text.lines() {
        if paragraph.trim().is_empty() {
            lines.push(String::new());
            continue;
        }

        for word in paragraph.split_whitespace() {
            let word_width = width(word);
            let space = usize::from(!line.is_empty());
            if line_width + space + word_width <= max_width {
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
                line_width += space + word_width;
                continue;
            }

            let pieces = line_pieces(word, cfg)?;
            let widths: Vec<usize> = pieces.iter().map(|piece| width(piece)).collect();
            let mut rest_width: usize = widths.iter().sum();
            let mut start = 0;
            loop {
                let space = usize::from(!line.is_empty());
                let room = max_width.saturating_sub(line_width + space);

                // The furthest break, short of the end of the word, that leaves room for the mark.
                let mut end = start;
                if rest_width > room {
                    let mut used = 0;
                    for next in start..pieces.len() - 1 {
                        used += widths[next];
                        if used > room {
                            break;
                        }
                        if used + width(mark_after(&pieces[next])) <= room {
                            end = next + 1;
                        }
                    }
                    if end == start && !line.is_empty() {
                        // Nothing fits beside the previous word; try again on a line of its own.
                        lines.push(std::mem::take(&mut line));
                        line_width = 0;
                        continue;
                    }
                }

                if !line.is_empty() {
                    line.push(' ');
                }
                if end == start {
                    // The rest fits, or has no break that does.
                    if start == 0 {
                        line.push_str(word);
                    } else {
                        line.push_str(&pieces[start..].concat());
                    }
                    line_width += space + rest_width;
                    break;
                }
                line.push_str(&pieces[start..end].concat());
                line.push_str(mark_after(&pieces[end - 1]));
                lines.push(std::mem::take(&mut line));
                line_width = 0;
                rest_width -= widths[start..end].iter().sum::<usize>();
                start = end;
            }
            broken_words_count += usize::from(start > 0);
        }

        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
            line_width = 0;
        }
    }

    Ok(WrapResult {
        lines,
        broken_words_count,
    })
}
