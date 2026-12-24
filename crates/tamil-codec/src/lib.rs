//! Explicit legacy Tamil encoding conversion profiles and automatic codec detection.
//! See the codec specifications for coverage, ambiguity, and non-reversibility.
//! Supports automatic encoding detection (`detect_encoding` and `detect_and_decode`, with `_cids`
//! and `_text` variants)
//! across 7 legacy encodings (Bamini, TSCII, TAB, TAM, Anjal, LT-TM, Vanavil) and native UTF-8.
#![forbid(unsafe_code)]

use tamil_core::normalize_nfc;

#[derive(Clone, Copy)]
pub(crate) enum Terminal {
    Text(&'static str),
    Ambiguous,
    Bytes(&'static [u8]),
    Cids(&'static [u16]),
}
pub(crate) struct Node {
    pub(crate) edges: &'static [(u8, usize)],
    pub(crate) terminal: Option<Terminal>,
}
pub(crate) struct CidNode {
    pub(crate) edges: &'static [(u16, usize)],
    pub(crate) terminal: Option<&'static str>,
}
pub(crate) mod tables {
    use super::{Node, Terminal};
    include!(concat!(env!("OUT_DIR"), "/bamini_tables.rs"));
}
pub(crate) mod tscii_tables {
    use super::{Node, Terminal};
    include!(concat!(env!("OUT_DIR"), "/tscii_tables.rs"));
}
pub(crate) mod tab_tables {
    use super::{Node, Terminal};
    include!(concat!(env!("OUT_DIR"), "/tab_tables.rs"));
}
pub(crate) mod tam_tables {
    use super::{Node, Terminal};
    include!(concat!(env!("OUT_DIR"), "/tam_tables.rs"));
}
pub(crate) mod anjal_tables {
    use super::{Node, Terminal};
    include!(concat!(env!("OUT_DIR"), "/anjal_tables.rs"));
}
pub(crate) mod lt_tm_tables {
    use super::{CidNode, Node, Terminal};
    include!(concat!(env!("OUT_DIR"), "/lt_tm_tables.rs"));
}
pub(crate) mod vanavil_tables {
    use super::{CidNode, Node, Terminal};
    include!(concat!(env!("OUT_DIR"), "/vanavil_tables.rs"));
}
pub(crate) mod senthamil_tables {
    use super::{CidNode, Node, Terminal};
    include!(concat!(env!("OUT_DIR"), "/senthamil_tables.rs"));
}
pub(crate) mod shree_tam_tables {
    use super::{CidNode, Node, Terminal};
    include!(concat!(env!("OUT_DIR"), "/shree_tam_tables.rs"));
}
pub(crate) mod softview_tables {
    use super::{CidNode, Node, Terminal};
    include!(concat!(env!("OUT_DIR"), "/softview_tables.rs"));
}
pub(crate) mod tbo_tables {
    use super::{CidNode, Node, Terminal};
    include!(concat!(env!("OUT_DIR"), "/tbo_tables.rs"));
}
pub mod braille;
pub use anjal_tables::PROFILE as ANJAL_PROFILE;
pub use braille::{braille_to_unicode, unicode_to_braille, BRAILLE_PROFILE};
pub use lt_tm_tables::PROFILE as LT_TM_PROFILE;
pub use senthamil_tables::PROFILE as SENTHAMIL_PROFILE;
pub use shree_tam_tables::PROFILE as SHREE_TAM_PROFILE;
pub use softview_tables::PROFILE as SOFTVIEW_PROFILE;
pub use tab_tables::PROFILE as TAB_PROFILE;
pub use tables::PROFILE;
pub use tam_tables::PROFILE as TAM_PROFILE;
pub use tbo_tables::PROFILE as TBO_PROFILE;
pub use tscii_tables::PROFILE as TSCII_PROFILE;
pub use vanavil_tables::PROFILE as VANAVIL_PROFILE;
pub const ROUNDTRIP_ERROR: &str = "Bamini encoding is not reversible for this input";

pub mod detection;
pub use detection::{DetectionResult, DetectionStatus, EncodingCandidate, MAX_SAMPLE_BYTES};

/// Automatically detects the legacy Tamil encoding of a byte slice.
pub fn detect_encoding(input: &[u8]) -> DetectionResult {
    detection::bytes::detect_8bit_encoding(input)
}

/// Automatically detects 16-bit font CID code units (LT-TM and Vanavil Avvaiyar).
pub fn detect_encoding_cids(codes: &[u16]) -> DetectionResult {
    detection::cids::detect_cid_encoding(codes)
}

/// Automatically detects the encoding of a string: Unicode Tamil, Bamini, legacy bytes
/// read as Latin-1 (every scalar at most U+00FF), or CIDs stored one per scalar.
pub fn detect_encoding_text(text: &str) -> DetectionResult {
    detection::text::detect_text_encoding(text)
}

/// The detected profile name, or the reason there is none.
fn detected_profile(result: &DetectionResult) -> Result<&str, String> {
    match (result.status, result.encoding.as_deref()) {
        (DetectionStatus::Detected, Some(encoding)) => Ok(encoding),
        (DetectionStatus::Detected, None) => Err("missing detected encoding profile".into()),
        (DetectionStatus::Uncertain, _) => Err(format!(
            "uncertain encoding: {}",
            result.reason.as_deref().unwrap_or("low confidence")
        )),
    }
}

fn decode_detected_bytes(encoding: &str, input: &[u8]) -> Result<String, String> {
    match encoding {
        "utf-8" => std::str::from_utf8(input)
            .map(normalize_nfc)
            .map_err(|e| format!("invalid UTF-8: {e}")),
        "bamini-v1" => {
            let text = std::str::from_utf8(input)
                .map_err(|e| format!("invalid UTF-8/ASCII for Bamini: {e}"))?;
            bamini_to_unicode(text, ErrorPolicy::Strict)
        }
        "tscii-1.7-v1" => tscii_bytes_to_unicode(input),
        "tab-v1" => tab_bytes_to_unicode(input),
        "tam-v1" => tam_bytes_to_unicode(input),
        "anjal-v1" => anjal_bytes_to_unicode(input),
        other => Err(format!(
            "unsupported decoding for detected profile: {other}"
        )),
    }
}

fn decode_detected_cids(encoding: &str, codes: &[u16]) -> Result<String, String> {
    match encoding {
        "lt-tm-cid-v1" => lt_tm_codes_to_unicode(codes, ErrorPolicy::Strict),
        "vanavil-avvaiyar-cid-v1" => vanavil_codes_to_unicode(codes, ErrorPolicy::Strict),
        other => Err(format!(
            "unsupported decoding for detected profile: {other}"
        )),
    }
}

/// Automatically detects the encoding and decodes to NFC Unicode.
///
/// Returns `Ok(String)` when detected with high confidence.
/// Returns `Err(String)` if detection status is uncertain.
pub fn detect_and_decode(input: &[u8]) -> Result<String, String> {
    decode_detected_bytes(detected_profile(&detect_encoding(input))?, input)
}

/// [`detect_and_decode`] for 16-bit font CID code units (LT-TM and Vanavil Avvaiyar).
pub fn detect_and_decode_cids(codes: &[u16]) -> Result<String, String> {
    decode_detected_cids(detected_profile(&detect_encoding_cids(codes))?, codes)
}

/// [`detect_and_decode`] for a string; see [`detect_encoding_text`] for what it may hold.
pub fn detect_and_decode_text(text: &str) -> Result<String, String> {
    let result = detect_encoding_text(text);
    let encoding = detected_profile(&result)?;
    if encoding.contains("-cid-") {
        let codes: Vec<u16> = text.encode_utf16().collect();
        return decode_detected_cids(encoding, &codes);
    }
    match detection::text::byte_values(text) {
        Some(bytes) => decode_detected_bytes(encoding, &bytes),
        None => decode_detected_bytes(encoding, text.as_bytes()),
    }
}

/// Strict fails at the first unsupported/ambiguous scalar. Preserve retains it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorPolicy {
    Strict,
    Preserve,
}
impl ErrorPolicy {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "strict" => Ok(Self::Strict),
            "preserve" => Ok(Self::Preserve),
            _ => Err("unsupported codec error policy".into()),
        }
    }
}

pub(crate) fn longest_match(
    input: &[u8],
    nodes: &[Node],
    maximum: usize,
) -> Option<(usize, Terminal)> {
    let mut current = 0;
    let mut found = None;
    for (index, byte) in input.iter().take(maximum).enumerate() {
        let node = &nodes[current];
        let edge = match node.edges.binary_search_by_key(byte, |&(key, _)| key) {
            Ok(edge) => edge,
            Err(_) => break,
        };
        current = node.edges[edge].1;
        if let Some(terminal) = nodes[current].terminal {
            found = Some((index + 1, terminal));
        }
    }
    found
}

fn decode_legacy_bytes(bytes: &[u8], nodes: &[Node], name: &str) -> Result<String, String> {
    let mut position = 0;
    let mut output = String::with_capacity(bytes.len());
    while position < bytes.len() {
        let byte = bytes[position];
        match longest_match(&bytes[position..], nodes, 3) {
            Some((length, Terminal::Text(value))) => {
                output.push_str(value);
                position += length;
            }
            Some((_, Terminal::Ambiguous)) => {
                return Err(format!(
                    "ambiguous {name} byte at offset {position}: 0x{byte:02X}"
                ));
            }
            Some((_, Terminal::Bytes(_))) => unreachable!("decoder trie contains only text"),
            Some((_, Terminal::Cids(_))) => unreachable!("byte decoder trie contains only text"),
            None if byte < 0x80 => {
                output.push(char::from(byte));
                position += 1;
            }
            None => {
                return Err(format!(
                    "unsupported {name} byte at offset {position}: 0x{byte:02X}"
                ))
            }
        }
    }
    Ok(normalize_nfc(&output))
}

/// Decode the bounded TSCII byte profile to NFC Unicode.
pub fn tscii_bytes_to_unicode(bytes: &[u8]) -> Result<String, String> {
    decode_legacy_bytes(bytes, tscii_tables::NODES, "TSCII")
}

/// Decode the bounded TAB byte profile to NFC Unicode.
pub fn tab_bytes_to_unicode(bytes: &[u8]) -> Result<String, String> {
    decode_legacy_bytes(bytes, tab_tables::NODES, "TAB")
}

/// Decode the monolingual TAM byte profile to NFC Unicode.
pub fn tam_bytes_to_unicode(bytes: &[u8]) -> Result<String, String> {
    decode_legacy_bytes(bytes, tam_tables::NODES, "TAM")
}

/// Decode the bounded Anjal byte profile to NFC Unicode.
pub fn anjal_bytes_to_unicode(bytes: &[u8]) -> Result<String, String> {
    decode_legacy_bytes(bytes, anjal_tables::NODES, "ANJAL")
}

fn encode_legacy_bytes(
    text: &str,
    nodes: &[Node],
    maximum: usize,
    name: &str,
    decode: fn(&[u8]) -> Result<String, String>,
) -> Result<Vec<u8>, String> {
    let normalized = normalize_nfc(text);
    let mut position = 0;
    let mut output = Vec::with_capacity(normalized.len());
    while position < normalized.len() {
        let tail = &normalized[position..];
        if let Some((length, Terminal::Bytes(value))) =
            longest_match(tail.as_bytes(), nodes, maximum)
        {
            output.extend_from_slice(value);
            position += length;
        } else {
            let scalar = tail
                .chars()
                .next()
                .expect("non-empty normalized UTF-8 tail");
            if !scalar.is_ascii()
                || decode(&[scalar as u8]).ok().as_deref() != Some(scalar.to_string().as_str())
            {
                return Err(format!(
                    "unsupported Unicode scalar for {name} at NFC byte {position}: U+{:04X}",
                    u32::from(scalar)
                ));
            }
            output.push(scalar as u8);
            position += 1;
        }
    }
    match decode(&output) {
        Ok(decoded) if decoded == normalized => Ok(output),
        _ => Err(format!("{name} encoding is not reversible for this input")),
    }
}

/// Encode Unicode to the bounded TSCII profile with a round-trip guarantee.
pub fn unicode_to_tscii_bytes(text: &str) -> Result<Vec<u8>, String> {
    encode_legacy_bytes(
        text,
        tscii_tables::ENCODE_NODES,
        tscii_tables::MAX_UNICODE_KEY_BYTES,
        "TSCII",
        tscii_bytes_to_unicode,
    )
}

/// Encode Unicode to the bounded TAB profile with a round-trip guarantee.
pub fn unicode_to_tab_bytes(text: &str) -> Result<Vec<u8>, String> {
    encode_legacy_bytes(
        text,
        tab_tables::ENCODE_NODES,
        tab_tables::MAX_UNICODE_KEY_BYTES,
        "TAB",
        tab_bytes_to_unicode,
    )
}

/// Encode Unicode to the monolingual TAM profile with a round-trip guarantee.
pub fn unicode_to_tam_bytes(text: &str) -> Result<Vec<u8>, String> {
    encode_legacy_bytes(
        text,
        tam_tables::ENCODE_NODES,
        tam_tables::MAX_UNICODE_KEY_BYTES,
        "TAM",
        tam_bytes_to_unicode,
    )
}

/// Encode Unicode to the bounded Anjal profile with a round-trip guarantee.
pub fn unicode_to_anjal_bytes(text: &str) -> Result<Vec<u8>, String> {
    encode_legacy_bytes(
        text,
        anjal_tables::ENCODE_NODES,
        anjal_tables::MAX_UNICODE_KEY_BYTES,
        "ANJAL",
        anjal_bytes_to_unicode,
    )
}

/// The next Bamini key. Some keys end in a byte that can also begin the next syllable: `nts` is
/// VAU, but in `ntsp` the `s` is LLA carrying the sign `p`. When the rest cannot be read without
/// that last byte and can with it, the byte is left for the next key.
fn bamini_match(input: &[u8]) -> Option<(usize, Terminal)> {
    let key = |tail| longest_match(tail, tables::NODES, tables::MAX_KEY_BYTES);
    let found = key(input)?;
    let shorter = found.0 - 1;
    if key(&input[found.0..]).is_none()
        && key(&input[shorter..]).is_some_and(|(length, _)| length > 1)
    {
        return key(&input[..shorter]).or(Some(found));
    }
    Some(found)
}

/// Convert explicitly selected Bamini text. Allocates and normalizes output to NFC.
/// Latin/English text shares the encoding's character codes and is not detected.
pub fn bamini_to_unicode(text: &str, errors: ErrorPolicy) -> Result<String, String> {
    let mut position = 0;
    let mut output = String::with_capacity(text.len());
    while position < text.len() {
        let tail = &text[position..];
        match bamini_match(tail.as_bytes()) {
            Some((length, Terminal::Text(value))) => {
                output.push_str(value);
                position += length;
            }
            Some((length, Terminal::Ambiguous)) => {
                if errors == ErrorPolicy::Strict {
                    // Build-time validation restricts ambiguous keys to one ASCII byte.
                    return Err(format!(
                        "ambiguous Bamini sequence at byte {position}: U+{:04X}",
                        u32::from(tail.as_bytes()[0])
                    ));
                }
                output.push_str(&tail[..length]);
                position += length;
            }
            Some((_, Terminal::Bytes(_))) => unreachable!("Bamini trie contains only text"),
            Some((_, Terminal::Cids(_))) => unreachable!("Bamini trie contains no CID mappings"),
            None => {
                let scalar = tail.chars().next().expect("non-empty UTF-8 tail");
                if errors == ErrorPolicy::Strict && !tables::PASSTHROUGH.contains(scalar) {
                    return Err(format!(
                        "unsupported Bamini scalar at byte {position}: U+{:04X}",
                        u32::from(scalar)
                    ));
                }
                output.push(scalar);
                position += scalar.len_utf8();
            }
        }
    }
    Ok(normalize_nfc(&output))
}

pub(crate) fn longest_cid_match(
    codes: &[u16],
    nodes: &[CidNode],
    maximum: usize,
) -> Option<(usize, &'static str)> {
    let mut current = 0;
    let mut found = None;
    for (index, code) in codes.iter().take(maximum).enumerate() {
        let node = &nodes[current];
        let edge = match node.edges.binary_search_by_key(code, |&(key, _)| key) {
            Ok(edge) => edge,
            Err(_) => break,
        };
        current = node.edges[edge].1;
        if let Some(value) = nodes[current].terminal {
            found = Some((index + 1, value));
        }
    }
    found
}

pub(crate) fn cid_fallback(code: u16) -> bool {
    let Some(scalar) = char::from_u32(u32::from(code)) else {
        return false;
    };
    scalar.is_ascii_digit()
        || scalar.is_ascii_punctuation()
        || matches!(code, 0x0009..=0x000d | 0x0020)
}

fn decode_cid_codes(
    codes: &[u16],
    errors: ErrorPolicy,
    nodes: &[CidNode],
    maximum: usize,
    name: &str,
) -> Result<String, String> {
    let mut output = String::with_capacity(codes.len());
    let mut position = 0;
    while position < codes.len() {
        if let Some((length, value)) = longest_cid_match(&codes[position..], nodes, maximum) {
            output.push_str(value);
            position += length;
            continue;
        }

        let code = codes[position];
        let scalar = char::from_u32(u32::from(code)).ok_or_else(|| {
            format!("invalid {name} code unit at offset {position}: 0x{code:04X}")
        })?;
        if errors == ErrorPolicy::Strict && !cid_fallback(code) {
            return Err(format!(
                "unsupported {name} code at offset {position}: U+{code:04X}"
            ));
        }
        output.push(scalar);
        position += 1;
    }
    Ok(normalize_nfc(&output))
}

fn decode_cid_text(
    text: &str,
    errors: ErrorPolicy,
    name: &str,
    decode: fn(&[u16], ErrorPolicy) -> Result<String, String>,
) -> Result<String, String> {
    let mut codes = Vec::with_capacity(text.chars().count());
    for (position, scalar) in text.chars().enumerate() {
        let value = u32::from(scalar);
        let code = u16::try_from(value).map_err(|_| {
            format!("{name} text contains non-BMP scalar at character {position}: U+{value:04X}")
        })?;
        codes.push(code);
    }
    decode(&codes, errors)
}

fn encode_cid_codes(
    text: &str,
    nodes: &[Node],
    maximum: usize,
    name: &str,
    decode: fn(&[u16], ErrorPolicy) -> Result<String, String>,
) -> Result<Vec<u16>, String> {
    let normalized = normalize_nfc(text);
    let mut codes = Vec::with_capacity(normalized.len());
    let mut position = 0;
    while position < normalized.len() {
        let tail = &normalized[position..];
        if let Some((length, Terminal::Cids(value))) =
            longest_match(tail.as_bytes(), nodes, maximum)
        {
            codes.extend_from_slice(value);
            position += length;
            continue;
        }

        let scalar = tail
            .chars()
            .next()
            .expect("non-empty normalized UTF-8 tail");
        if !scalar.is_ascii_digit()
            && !scalar.is_ascii_punctuation()
            && !scalar.is_ascii_whitespace()
        {
            return Err(format!(
                "unsupported Unicode scalar for {name} at NFC byte {position}: U+{:04X}",
                u32::from(scalar)
            ));
        }
        codes.push(scalar as u16);
        position += scalar.len_utf8();
    }

    match decode(&codes, ErrorPolicy::Strict) {
        Ok(decoded) if decoded == normalized => Ok(codes),
        _ => Err(format!("{name} encoding is not reversible for this input")),
    }
}

/// Decode 16-bit LT-TM / IndoWord character codes to NFC Unicode.
///
/// This accepts font character codes, including PDF `/Identity-H` CIDs; it is
/// not an 8-bit file decoder and does not inspect or select PDF font runs.
pub fn lt_tm_codes_to_unicode(codes: &[u16], errors: ErrorPolicy) -> Result<String, String> {
    decode_cid_codes(
        codes,
        errors,
        lt_tm_tables::CID_NODES,
        lt_tm_tables::MAX_KEY_CIDS,
        "LT-TM",
    )
}

/// Decode legacy text whose BMP scalar values represent LT-TM code values.
/// Non-BMP values cannot be represented by the profile's 16-bit code units.
pub fn lt_tm_text_to_unicode(text: &str, errors: ErrorPolicy) -> Result<String, String> {
    decode_cid_text(text, errors, "LT-TM", lt_tm_codes_to_unicode)
}

/// Encode the supported LT-TM Unicode subset to 16-bit character codes.
///
/// Output is NFC-normalized and accepted only when strict decoding exactly
/// reproduces the normalized input.
pub fn unicode_to_lt_tm_codes(text: &str) -> Result<Vec<u16>, String> {
    encode_cid_codes(
        text,
        lt_tm_tables::ENCODE_NODES,
        lt_tm_tables::MAX_UNICODE_KEY_BYTES,
        "LT-TM",
        lt_tm_codes_to_unicode,
    )
}

/// Encode to a legacy string whose scalar values are LT-TM code values.
pub fn unicode_to_lt_tm_text(text: &str) -> Result<String, String> {
    unicode_to_lt_tm_codes(text).map(|codes| {
        codes
            .into_iter()
            .map(|code| char::from_u32(u32::from(code)).expect("validated LT-TM code point"))
            .collect()
    })
}

/// Decode 16-bit Vanavil (`Vanavil Avvaiyar`) character codes to NFC Unicode.
pub fn vanavil_codes_to_unicode(codes: &[u16], errors: ErrorPolicy) -> Result<String, String> {
    decode_cid_codes(
        codes,
        errors,
        vanavil_tables::CID_NODES,
        vanavil_tables::MAX_KEY_CIDS,
        "Vanavil",
    )
}

/// Decode legacy text whose BMP scalar values represent Vanavil code values.
pub fn vanavil_text_to_unicode(text: &str, errors: ErrorPolicy) -> Result<String, String> {
    decode_cid_text(text, errors, "Vanavil", vanavil_codes_to_unicode)
}

/// Encode the supported Vanavil Unicode subset to 16-bit character codes.
pub fn unicode_to_vanavil_codes(text: &str) -> Result<Vec<u16>, String> {
    encode_cid_codes(
        text,
        vanavil_tables::ENCODE_NODES,
        vanavil_tables::MAX_UNICODE_KEY_BYTES,
        "Vanavil",
        vanavil_codes_to_unicode,
    )
}

/// Encode to a legacy string whose scalar values are Vanavil code values.
pub fn unicode_to_vanavil_text(text: &str) -> Result<String, String> {
    unicode_to_vanavil_codes(text).map(|codes| {
        codes
            .into_iter()
            .map(|code| char::from_u32(u32::from(code)).expect("validated Vanavil code point"))
            .collect()
    })
}

/// Decode 16-bit Senthamil character codes to NFC Unicode.
pub fn senthamil_codes_to_unicode(codes: &[u16], errors: ErrorPolicy) -> Result<String, String> {
    decode_cid_codes(
        codes,
        errors,
        senthamil_tables::CID_NODES,
        senthamil_tables::MAX_KEY_CIDS,
        "Senthamil",
    )
}

/// Decode legacy text whose BMP scalar values represent Senthamil code values.
pub fn senthamil_text_to_unicode(text: &str, errors: ErrorPolicy) -> Result<String, String> {
    decode_cid_text(text, errors, "Senthamil", senthamil_codes_to_unicode)
}

/// Encode the supported Senthamil Unicode subset to 16-bit character codes.
pub fn unicode_to_senthamil_codes(text: &str) -> Result<Vec<u16>, String> {
    encode_cid_codes(
        text,
        senthamil_tables::ENCODE_NODES,
        senthamil_tables::MAX_UNICODE_KEY_BYTES,
        "Senthamil",
        senthamil_codes_to_unicode,
    )
}

/// Encode to a legacy string whose scalar values are Senthamil code values.
pub fn unicode_to_senthamil_text(text: &str) -> Result<String, String> {
    unicode_to_senthamil_codes(text).map(|codes| {
        codes
            .into_iter()
            .map(|code| char::from_u32(u32::from(code)).expect("validated Senthamil code point"))
            .collect()
    })
}

/// Decode 16-bit Shree-Tam character codes to NFC Unicode.
pub fn shree_tam_codes_to_unicode(codes: &[u16], errors: ErrorPolicy) -> Result<String, String> {
    decode_cid_codes(
        codes,
        errors,
        shree_tam_tables::CID_NODES,
        shree_tam_tables::MAX_KEY_CIDS,
        "Shree-Tam",
    )
}

/// Decode legacy text whose BMP scalar values represent Shree-Tam code values.
pub fn shree_tam_text_to_unicode(text: &str, errors: ErrorPolicy) -> Result<String, String> {
    decode_cid_text(text, errors, "Shree-Tam", shree_tam_codes_to_unicode)
}

/// Encode the supported Shree-Tam Unicode subset to 16-bit character codes.
pub fn unicode_to_shree_tam_codes(text: &str) -> Result<Vec<u16>, String> {
    encode_cid_codes(
        text,
        shree_tam_tables::ENCODE_NODES,
        shree_tam_tables::MAX_UNICODE_KEY_BYTES,
        "Shree-Tam",
        shree_tam_codes_to_unicode,
    )
}

/// Encode to a legacy string whose scalar values are Shree-Tam code values.
pub fn unicode_to_shree_tam_text(text: &str) -> Result<String, String> {
    unicode_to_shree_tam_codes(text).map(|codes| {
        codes
            .into_iter()
            .map(|code| char::from_u32(u32::from(code)).expect("validated Shree-Tam code point"))
            .collect()
    })
}

/// Decode 16-bit Softview (`Amudham`) character codes to NFC Unicode.
pub fn softview_codes_to_unicode(codes: &[u16], errors: ErrorPolicy) -> Result<String, String> {
    decode_cid_codes(
        codes,
        errors,
        softview_tables::CID_NODES,
        softview_tables::MAX_KEY_CIDS,
        "Softview",
    )
}

/// Decode legacy text whose BMP scalar values represent Softview code values.
pub fn softview_text_to_unicode(text: &str, errors: ErrorPolicy) -> Result<String, String> {
    decode_cid_text(text, errors, "Softview", softview_codes_to_unicode)
}

/// Encode the supported Softview Unicode subset to 16-bit character codes.
pub fn unicode_to_softview_codes(text: &str) -> Result<Vec<u16>, String> {
    encode_cid_codes(
        text,
        softview_tables::ENCODE_NODES,
        softview_tables::MAX_UNICODE_KEY_BYTES,
        "Softview",
        softview_codes_to_unicode,
    )
}

/// Encode to a legacy string whose scalar values are Softview code values.
pub fn unicode_to_softview_text(text: &str) -> Result<String, String> {
    unicode_to_softview_codes(text).map(|codes| {
        codes
            .into_iter()
            .map(|code| char::from_u32(u32::from(code)).expect("validated Softview code point"))
            .collect()
    })
}

/// Decode 16-bit TBO (`TBoomiS`) character codes to NFC Unicode.
pub fn tbo_codes_to_unicode(codes: &[u16], errors: ErrorPolicy) -> Result<String, String> {
    decode_cid_codes(
        codes,
        errors,
        tbo_tables::CID_NODES,
        tbo_tables::MAX_KEY_CIDS,
        "TBO",
    )
}

/// Decode legacy text whose BMP scalar values represent TBO code values.
pub fn tbo_text_to_unicode(text: &str, errors: ErrorPolicy) -> Result<String, String> {
    decode_cid_text(text, errors, "TBO", tbo_codes_to_unicode)
}

/// Encode the supported TBO Unicode subset to 16-bit character codes.
pub fn unicode_to_tbo_codes(text: &str) -> Result<Vec<u16>, String> {
    encode_cid_codes(
        text,
        tbo_tables::ENCODE_NODES,
        tbo_tables::MAX_UNICODE_KEY_BYTES,
        "TBO",
        tbo_codes_to_unicode,
    )
}

/// Encode to a legacy string whose scalar values are TBO code values.
pub fn unicode_to_tbo_text(text: &str) -> Result<String, String> {
    unicode_to_tbo_codes(text).map(|codes| {
        codes
            .into_iter()
            .map(|code| char::from_u32(u32::from(code)).expect("validated TBO code point"))
            .collect()
    })
}

/// Canonical Unicode -> ASCII Bamini. Every accepted input round-trips to its NFC.
/// Unsupported scalars and key-boundary collisions fail without partial output.
pub fn unicode_to_bamini(text: &str) -> Result<String, String> {
    let normalized = normalize_nfc(text);
    let mut position = 0;
    let mut output = String::with_capacity(normalized.len());
    while position < normalized.len() {
        let tail = &normalized[position..];
        if let Some((length, Terminal::Text(value))) = longest_match(
            tail.as_bytes(),
            tables::ENCODE_NODES,
            tables::MAX_UNICODE_KEY_BYTES,
        ) {
            output.push_str(value);
            position += length;
        } else {
            let scalar = tail
                .chars()
                .next()
                .expect("non-empty normalized UTF-8 tail");
            if !tables::PASSTHROUGH.contains(scalar) {
                return Err(format!(
                    "unsupported Unicode scalar for Bamini at NFC byte {position}: U+{:04X}",
                    u32::from(scalar)
                ));
            }
            output.push(scalar);
            position += scalar.len_utf8();
        }
    }
    match bamini_to_unicode(&output, ErrorPolicy::Strict) {
        Ok(decoded) if decoded == normalized => Ok(output),
        _ => Err(ROUNDTRIP_ERROR.into()),
    }
}

/// Runs the README examples as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(10_000))]
        #[test]
        fn arbitrary_utf8_never_panics(text in ".{0,96}") {
            let _ = bamini_to_unicode(&text, ErrorPolicy::Strict);
            prop_assert!(bamini_to_unicode(&text, ErrorPolicy::Preserve).is_ok());
        }
        #[test]
        fn arbitrary_tscii_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..128)) {
            let _ = tscii_bytes_to_unicode(&bytes);
            let _ = tab_bytes_to_unicode(&bytes);
            let _ = tam_bytes_to_unicode(&bytes);
            let _ = anjal_bytes_to_unicode(&bytes);
        }
        #[test]
        fn arbitrary_lt_tm_codes_never_panic(codes in prop::collection::vec(any::<u16>(), 0..128)) {
            let _ = lt_tm_codes_to_unicode(&codes, ErrorPolicy::Strict);
            let _ = lt_tm_codes_to_unicode(&codes, ErrorPolicy::Preserve);
            let _ = vanavil_codes_to_unicode(&codes, ErrorPolicy::Strict);
            let _ = vanavil_codes_to_unicode(&codes, ErrorPolicy::Preserve);
        }
        #[test]
        fn arbitrary_tscii_encoding_roundtrips(text in ".{0,96}") {
            if let Ok(bytes) = unicode_to_tscii_bytes(&text) {
                prop_assert_eq!(tscii_bytes_to_unicode(&bytes).unwrap(), normalize_nfc(&text));
            }
            if let Ok(codes) = unicode_to_lt_tm_codes(&text) {
                prop_assert_eq!(lt_tm_codes_to_unicode(&codes, ErrorPolicy::Strict).unwrap(), normalize_nfc(&text));
            }
            if let Ok(codes) = unicode_to_vanavil_codes(&text) {
                prop_assert_eq!(vanavil_codes_to_unicode(&codes, ErrorPolicy::Strict).unwrap(), normalize_nfc(&text));
            }
            if let Ok(bytes) = unicode_to_tab_bytes(&text) {
                prop_assert_eq!(tab_bytes_to_unicode(&bytes).unwrap(), normalize_nfc(&text));
            }
            if let Ok(bytes) = unicode_to_tam_bytes(&text) {
                prop_assert_eq!(tam_bytes_to_unicode(&bytes).unwrap(), normalize_nfc(&text));
            }
            if let Ok(bytes) = unicode_to_anjal_bytes(&text) {
                prop_assert_eq!(anjal_bytes_to_unicode(&bytes).unwrap(), normalize_nfc(&text));
            }
        }
        #[test]
        fn preserve_output_is_nfc_and_keeps_joiners(text in ".{0,96}", zwj in any::<bool>()) {
            let joiner = char::from_u32(if zwj { 0x200d } else { 0x200c }).unwrap();
            let text = format!("{text}{joiner}f{joiner}h");
            let output = bamini_to_unicode(&text, ErrorPolicy::Preserve).unwrap();
            prop_assert_eq!(&output, &normalize_nfc(&output));
            for code in [0x200c, 0x200d] {
                prop_assert_eq!(text.chars().filter(|c| u32::from(*c) == code).count(), output.chars().filter(|c| u32::from(*c) == code).count());
            }
        }
        #[test]
        fn passthrough_text_stays_exact(indices in prop::collection::vec(0_usize..tables::PASSTHROUGH.len(), 0..128)) {
            let input: String = indices.iter().map(|&index| tables::PASSTHROUGH.as_bytes()[index] as char).collect();
            let strict = bamini_to_unicode(&input, ErrorPolicy::Strict).unwrap();
            prop_assert_eq!(strict.as_str(), input.as_str());
            prop_assert_eq!(bamini_to_unicode(&input, ErrorPolicy::Preserve).unwrap(), input);
        }
        #[test]
        fn arbitrary_utf8_encoding_never_panics(text in ".{0,96}") {
            if let Ok(encoded) = unicode_to_bamini(&text) {
                prop_assert!(encoded.is_ascii());
                prop_assert_eq!(bamini_to_unicode(&encoded, ErrorPolicy::Strict).unwrap(), normalize_nfc(&text));
            }
        }
        #[test]
        fn supported_lt_tm_sequences_roundtrip(text in prop::collection::vec(prop::sample::select(lt_tm_tables::ENCODABLE_TEXT.to_vec()), 0..32)) {
            let text = text.concat();
            let result = unicode_to_lt_tm_codes(&text);
            prop_assert_eq!(&result, &unicode_to_lt_tm_codes(&tamil_core::normalize_nfd(&text)));
            if let Ok(codes) = result {
                prop_assert_eq!(lt_tm_codes_to_unicode(&codes, ErrorPolicy::Strict).unwrap(), normalize_nfc(&text));
            }
        }
        #[test]
        fn supported_vanavil_sequences_roundtrip(text in prop::collection::vec(prop::sample::select(vanavil_tables::ENCODABLE_TEXT.to_vec()), 0..32)) {
            let text = text.concat();
            let result = unicode_to_vanavil_codes(&text);
            prop_assert_eq!(&result, &unicode_to_vanavil_codes(&tamil_core::normalize_nfd(&text)));
            if let Ok(codes) = result {
                prop_assert_eq!(vanavil_codes_to_unicode(&codes, ErrorPolicy::Strict).unwrap(), normalize_nfc(&text));
            }
        }
        #[test]
        fn supported_phase7_cid_sequences_roundtrip(
            s in prop::collection::vec(prop::sample::select(senthamil_tables::ENCODABLE_TEXT.to_vec()), 0..16),
            sh in prop::collection::vec(prop::sample::select(shree_tam_tables::ENCODABLE_TEXT.to_vec()), 0..16),
            sv in prop::collection::vec(prop::sample::select(softview_tables::ENCODABLE_TEXT.to_vec()), 0..16),
            tb in prop::collection::vec(prop::sample::select(tbo_tables::ENCODABLE_TEXT.to_vec()), 0..16),
        ) {
            let s = s.concat();
            if let Ok(codes) = unicode_to_senthamil_codes(&s) {
                prop_assert_eq!(senthamil_codes_to_unicode(&codes, ErrorPolicy::Strict).unwrap(), normalize_nfc(&s));
            }
            let sh = sh.concat();
            if let Ok(codes) = unicode_to_shree_tam_codes(&sh) {
                prop_assert_eq!(shree_tam_codes_to_unicode(&codes, ErrorPolicy::Strict).unwrap(), normalize_nfc(&sh));
            }
            let sv = sv.concat();
            if let Ok(codes) = unicode_to_softview_codes(&sv) {
                prop_assert_eq!(softview_codes_to_unicode(&codes, ErrorPolicy::Strict).unwrap(), normalize_nfc(&sv));
            }
            let tb = tb.concat();
            if let Ok(codes) = unicode_to_tbo_codes(&tb) {
                prop_assert_eq!(tbo_codes_to_unicode(&codes, ErrorPolicy::Strict).unwrap(), normalize_nfc(&tb));
            }
        }
        #[test]
        fn supported_sequences_roundtrip_or_report_collision(letters in prop::collection::vec(prop::sample::select(tables::ENCODABLE_TEXT.to_vec()), 0..32)) {
            let text = letters.concat();
            let result = unicode_to_bamini(&text);
            prop_assert_eq!(&result, &unicode_to_bamini(&tamil_core::normalize_nfd(&text)));
            match result {
                Ok(encoded) => {
                    prop_assert!(encoded.is_ascii());
                    prop_assert_eq!(bamini_to_unicode(&encoded, ErrorPolicy::Strict).unwrap(), normalize_nfc(&text));
                }
                Err(error) => prop_assert_eq!(error, ROUNDTRIP_ERROR),
            }
        }
    }
}
