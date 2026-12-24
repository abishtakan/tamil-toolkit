//! 8-bit legacy encoding detection algorithms and scoring.
#![forbid(unsafe_code)]

use super::{
    signatures::{
        bamini_signature_score, contains_tamil, english_word_density, tamil_orthographic_quality,
        whole_words, TamilEvidence,
    },
    DetectionResult, EncodingCandidate, MAX_SAMPLE_BYTES, NO_TAMIL,
};
use crate::{
    anjal_bytes_to_unicode, bamini_to_unicode, tab_bytes_to_unicode, tam_bytes_to_unicode,
    tscii_bytes_to_unicode, ErrorPolicy,
};

const BYTE_PROFILES: [&str; 6] = [
    "utf-8",
    "tscii-1.7-v1",
    "tab-v1",
    "tam-v1",
    "anjal-v1",
    "bamini-v1",
];

/// The sample as text when it holds valid multibyte UTF-8. An incomplete last character
/// comes from cutting the sample or from a partial read, and does not count against it.
fn multibyte_utf8(sample: &[u8]) -> Option<&str> {
    let text = match std::str::from_utf8(sample) {
        Ok(text) => text,
        Err(error) if error.error_len().is_none() => {
            std::str::from_utf8(&sample[..error.valid_up_to()]).ok()?
        }
        Err(_) => return None,
    };
    (!text.is_ascii()).then_some(text)
}

/// Orthographic quality of a legacy decoding, or zero unless it reads as Tamil words.
fn decoded_quality(decoded: Result<String, String>) -> f64 {
    match decoded {
        Ok(text) if TamilEvidence::of(&text).is_tamil() => tamil_orthographic_quality(&text),
        _ => 0.0,
    }
}

/// Detects 8-bit encodings (Bamini, TSCII, TAB, TAM, Anjal, and native UTF-8) from raw bytes.
pub fn detect_8bit_encoding(input: &[u8]) -> DetectionResult {
    let sample = whole_words(input, MAX_SAMPLE_BYTES, b' ');

    if sample.is_empty() {
        return DetectionResult::uncertain("empty input", Vec::new());
    }

    let non_whitespace = sample.iter().filter(|b| !b.is_ascii_whitespace()).count();
    if non_whitespace < 4 {
        return DetectionResult::uncertain("insufficient input length", Vec::new());
    }

    // 1. Multibyte text that is valid UTF-8 is UTF-8. Legacy byte runs almost never are,
    //    so the 8-bit profiles do not get to compete for it.
    if let Some(text) = multibyte_utf8(&input[..input.len().min(MAX_SAMPLE_BYTES)]) {
        let is_tamil = contains_tamil(text);
        let candidates = BYTE_PROFILES
            .iter()
            .map(|&encoding| EncodingCandidate {
                encoding: encoding.into(),
                confidence: f64::from(u8::from(is_tamil && encoding == "utf-8")),
            })
            .collect();
        return if is_tamil {
            DetectionResult::from_scored_candidates(candidates)
        } else {
            DetectionResult::uncertain(NO_TAMIL, candidates)
        };
    }

    let mut candidates = Vec::with_capacity(6);
    candidates.push(EncodingCandidate {
        encoding: "utf-8".into(),
        confidence: 0.0,
    });

    let high_bytes_count = sample.iter().filter(|&&b| b >= 0x80).count();

    // 2. Score high-byte standards if non-ASCII bytes exist
    if high_bytes_count > 0 {
        // TSCII 1.7
        let tscii_score = decoded_quality(tscii_bytes_to_unicode(sample));
        candidates.push(EncodingCandidate {
            encoding: "tscii-1.7-v1".into(),
            confidence: tscii_score,
        });

        // TAB
        let mut tab_score = decoded_quality(tab_bytes_to_unicode(sample));

        // TAM
        let mut tam_score = decoded_quality(tam_bytes_to_unicode(sample));

        // Disambiguate TAB (bilingual decomposed high-bytes) vs TAM (monolingual precomposed)
        if tab_score > 0.60 && tam_score > 0.60 {
            let has_tam_precomposed = sample
                .iter()
                .any(|&b| (0x41..=0x7E).contains(&b) || (0x80..=0x9F).contains(&b));
            let has_tab_decomposed_markers = sample
                .iter()
                .any(|&b| matches!(b, 0xA2 | 0xA3 | 0xA4 | 0xA6 | 0xA7 | 0xA8));
            if has_tab_decomposed_markers && !has_tam_precomposed {
                tam_score *= 0.70;
            } else if has_tam_precomposed {
                tab_score *= 0.70;
            }
        }

        candidates.push(EncodingCandidate {
            encoding: "tab-v1".into(),
            confidence: tab_score,
        });

        candidates.push(EncodingCandidate {
            encoding: "tam-v1".into(),
            confidence: tam_score,
        });

        // Anjal
        let anjal_score = decoded_quality(anjal_bytes_to_unicode(sample));
        candidates.push(EncodingCandidate {
            encoding: "anjal-v1".into(),
            confidence: anjal_score,
        });
    } else {
        candidates.push(EncodingCandidate {
            encoding: "tscii-1.7-v1".into(),
            confidence: 0.0,
        });
        candidates.push(EncodingCandidate {
            encoding: "tab-v1".into(),
            confidence: 0.0,
        });
        candidates.push(EncodingCandidate {
            encoding: "tam-v1".into(),
            confidence: 0.0,
        });
        candidates.push(EncodingCandidate {
            encoding: "anjal-v1".into(),
            confidence: 0.0,
        });
    }

    // 3. Score Bamini (typewriter layout on ASCII keys)
    let eng_density = english_word_density(sample);
    let bamini_sig = bamini_signature_score(sample);

    let bamini_conf = if eng_density >= 0.10 || bamini_sig < 0.04 {
        0.0
    } else if let Ok(s) = std::str::from_utf8(sample) {
        let quality = decoded_quality(bamini_to_unicode(s, ErrorPolicy::Strict));
        if quality >= 0.80 {
            ((quality * 0.7 + bamini_sig * 0.3) * (1.0 - eng_density * 2.0)).clamp(0.0, 1.0)
        } else {
            0.0
        }
    } else {
        0.0
    };

    candidates.push(EncodingCandidate {
        encoding: "bamini-v1".into(),
        confidence: bamini_conf,
    });

    let result = DetectionResult::from_scored_candidates(candidates);
    if result.status == crate::detection::DetectionStatus::Uncertain
        && result.reason == Some("low confidence".into())
        && (eng_density > 0.0 || high_bytes_count == 0 || result.confidence == 0.0)
    {
        return DetectionResult::uncertain(NO_TAMIL, result.candidates);
    }
    result
}
