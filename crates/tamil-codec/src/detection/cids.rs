//! 16-bit CID font code units detection algorithms (LT-TM and Vanavil Avvaiyar).
#![forbid(unsafe_code)]

use super::{
    signatures::{tamil_orthographic_quality, whole_words, TamilEvidence, COMMON_TAMIL_WORDS},
    DetectionResult, EncodingCandidate, MAX_SAMPLE_BYTES, NO_TAMIL,
};
use crate::{lt_tm_codes_to_unicode, vanavil_codes_to_unicode, ErrorPolicy};
use std::cmp::Ordering;

/// Detects 16-bit CID font profiles from code units.
pub fn detect_cid_encoding(input: &[u16]) -> DetectionResult {
    let sample = whole_words(input, MAX_SAMPLE_BYTES, 0x0020);

    if sample.is_empty() {
        return DetectionResult::uncertain("empty input", Vec::new());
    }

    let non_whitespace = sample
        .iter()
        .filter(|&&c| !matches!(c, 0x0009..=0x000D | 0x0020))
        .count();
    if non_whitespace < 4 {
        return DetectionResult::uncertain("insufficient input length", Vec::new());
    }

    let lt_tm = lt_tm_codes_to_unicode(sample, ErrorPolicy::Strict).unwrap_or_default();
    let vanavil = vanavil_codes_to_unicode(sample, ErrorPolicy::Strict).unwrap_or_default();
    let lt_tm_evidence = TamilEvidence::of(&lt_tm);
    let vanavil_evidence = TamilEvidence::of(&vanavil);
    let (mut lt_tm_score, mut vanavil_score) =
        if lt_tm_evidence.is_tamil() || vanavil_evidence.is_tamil() {
            (
                tamil_orthographic_quality(&lt_tm),
                tamil_orthographic_quality(&vanavil),
            )
        } else {
            (0.0, 0.0)
        };

    if lt_tm_score > 0.60 && vanavil_score > 0.60 {
        // The tables differ only in short- and long-i syllables, and every differing code
        // is valid in both, so the wrong table shows up in the words it produces: clusters
        // Tamil does not have (த்ணி for த்தி) or syllables it hardly uses (மொழீ for மொழி).
        let common_words = |text: &str| {
            COMMON_TAMIL_WORDS
                .iter()
                .filter(|&&word| text.contains(word))
                .count()
        };
        let preference = lt_tm_evidence
            .compare(&vanavil_evidence)
            .then_with(|| common_words(&lt_tm).cmp(&common_words(&vanavil)));
        let loser = match preference {
            Ordering::Greater => Some(&mut vanavil_score),
            Ordering::Less => Some(&mut lt_tm_score),
            Ordering::Equal => None,
        };
        // At 0.65 or less it already trails a clean reading (0.90) by more than the
        // decision margin.
        if let Some(score) = loser.filter(|score| **score > 0.65) {
            *score *= 0.70;
        }
    }

    let candidates = vec![
        EncodingCandidate {
            encoding: "lt-tm-cid-v1".into(),
            confidence: lt_tm_score,
        },
        EncodingCandidate {
            encoding: "vanavil-avvaiyar-cid-v1".into(),
            confidence: vanavil_score,
        },
    ];

    let result = DetectionResult::from_scored_candidates(candidates);
    if result.status == crate::detection::DetectionStatus::Uncertain
        && result.reason == Some("low confidence".into())
        && result.confidence == 0.0
    {
        return DetectionResult::uncertain(NO_TAMIL, result.candidates);
    }
    result
}
