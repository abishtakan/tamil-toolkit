//! Detection for strings, which can carry Unicode Tamil, Bamini keystrokes, legacy bytes
//! read as Latin-1, or font CIDs stored one per scalar.
#![forbid(unsafe_code)]

use super::{
    bytes::detect_8bit_encoding, cids::detect_cid_encoding, DetectionResult, DetectionStatus,
    EncodingCandidate,
};

/// The bytes a string stands for when every scalar is a byte value (U+0000..U+00FF).
///
/// This is how a program that read legacy bytes as Latin-1 holds them. The string's own
/// UTF-8 bytes are something else and must never reach an 8-bit decoder.
pub(crate) fn byte_values(text: &str) -> Option<Vec<u8>> {
    text.chars().map(|c| u8::try_from(c).ok()).collect()
}

/// Detects the encoding of a string across Unicode, 8-bit, and CID profiles.
pub fn detect_text_encoding(text: &str) -> DetectionResult {
    if text.is_empty() {
        return DetectionResult::uncertain("empty input", Vec::new());
    }
    if text.chars().filter(|c| !c.is_whitespace()).count() < 4 {
        return DetectionResult::uncertain("insufficient input length", Vec::new());
    }

    let bytes = match byte_values(text) {
        Some(bytes) => detect_8bit_encoding(&bytes),
        None => detect_8bit_encoding(text.as_bytes()),
    };
    // Every CID profile keeps ASCII letters for Tamil glyphs too, but none writes Tamil
    // without a code above it.
    let cids = if text.is_ascii() {
        ["lt-tm-cid-v1", "vanavil-avvaiyar-cid-v1"]
            .map(|encoding| EncodingCandidate {
                encoding: encoding.into(),
                confidence: 0.0,
            })
            .to_vec()
    } else {
        detect_cid_encoding(&text.encode_utf16().collect::<Vec<u16>>()).candidates
    };

    let mut candidates = bytes.candidates;
    candidates.extend(cids);
    let mut result = DetectionResult::from_scored_candidates(candidates);
    if result.status == DetectionStatus::Uncertain && result.confidence == 0.0 {
        result.reason = bytes.reason.or(result.reason);
    }
    result
}
