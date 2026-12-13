//! Written-unit alignment, boundary fusion, and suffix-peeling primitives for nominal analysis.

use tamil_core::{classify_quantity, split_uyirmei, LetterQuantity, Letters};
use tamil_punarchi::classify_ugaram;
use tamil_punarchi::phonology::{
    contains_joiner, is_independent_uyir, unit_vowel, LEGAL_EETRU_MEI, VALLINAM_MEI,
};

use crate::clitic::CliticCandidate;
use crate::{MorphemeSegment, MorphemeSlot};

const GRANTHA_MEI: &[&str] = &[
    "\u{0B9C}\u{0BCD}", // ஜ்
    "\u{0BB6}\u{0BCD}", // ஶ்
    "\u{0BB7}\u{0BCD}", // ஷ்
    "\u{0BB8}\u{0BCD}", // ஸ்
    "\u{0BB9}\u{0BCD}", // ஹ்
];

/// One written unit in the active prefix being peeled from right to left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UnitNode {
    pub text: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub orig_unit: usize,
    pub fused_right: bool,
}

/// Half-open byte and written-unit span over the normalized NFC input surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UnitSpan {
    pub start_byte: usize,
    pub end_byte: usize,
    pub start_unit: usize,
    pub end_unit: usize,
    pub fused_left: bool,
    pub fused_right: bool,
}

/// Collect tailored written units with exact byte and unit offsets.
pub(crate) fn collect_units(nfc: &str) -> Vec<UnitNode> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    for (idx, text) in Letters::new(nfc).enumerate() {
        let len = text.len();
        out.push(UnitNode {
            text: text.to_owned(),
            start_byte: offset,
            end_byte: offset + len,
            orig_unit: idx,
            fused_right: false,
        });
        offset += len;
    }
    out
}

pub(crate) fn join_units(units: &[UnitNode]) -> String {
    let mut out = String::new();
    for unit in units {
        out.push_str(&unit.text);
    }
    out
}

/// Returns true when the token contains only Tamil/Grantha units without whitespace or joiners.
pub(crate) fn is_pure_tamil_token(nfc: &str, units: &[UnitNode]) -> bool {
    if nfc.is_empty() || contains_joiner(nfc) || nfc.chars().any(char::is_whitespace) {
        return false;
    }
    units
        .iter()
        .all(|u| classify_quantity(&u.text) != LetterQuantity::Other)
}

/// Reconstruct `UnitNode`s for a `CliticCandidate`'s host aligned to `orig_units`.
pub(crate) fn host_units_from_clitic(
    orig_units: &[UnitNode],
    candidate: &CliticCandidate,
) -> Option<Vec<UnitNode>> {
    if candidate.clitics.is_empty() {
        return Some(orig_units.to_vec());
    }
    if candidate.host_end_unit == 0 || candidate.host_end_unit > orig_units.len() {
        return None;
    }
    let host_letters: Vec<&str> = Letters::new(&candidate.host).collect();
    if host_letters.len() != candidate.host_end_unit {
        return None;
    }
    let last_idx = host_letters.len() - 1;
    let mut out = orig_units[..last_idx].to_vec();
    let last_orig = &orig_units[last_idx];
    out.push(UnitNode {
        text: host_letters[last_idx].to_owned(),
        start_byte: last_orig.start_byte,
        end_byte: last_orig.end_byte,
        orig_unit: last_orig.orig_unit,
        fused_right: candidate.host_fused_right,
    });
    Some(out)
}

/// Split a native or conjunct Grantha uyirmei unit into `(mei, uyir)`.
pub(crate) fn split_uyirmei_or_conjunct(unit: &str) -> Option<(String, String)> {
    if let Ok(parts) = split_uyirmei(unit) {
        return Some((parts.mei, parts.uyir));
    }
    if !unit.ends_with('\u{0BCD}') {
        if let Some((head, tail)) = unit.rsplit_once('\u{0BCD}') {
            if !tail.is_empty() {
                if let Ok(parts) = split_uyirmei(tail) {
                    return Some((format!("{head}\u{0BCD}{}", parts.mei), parts.uyir));
                }
            }
        }
    }
    None
}

pub(crate) fn has_vowel_bearing_unit(units: &[UnitNode]) -> bool {
    units.iter().any(|u| {
        !matches!(
            classify_quantity(&u.text),
            LetterQuantity::Mei | LetterQuantity::Other
        )
    })
}

pub(super) fn is_valid_nominal_final(unit: &str) -> bool {
    unit_vowel(unit).is_some() || LEGAL_EETRU_MEI.contains(&unit) || GRANTHA_MEI.contains(&unit)
}

/// Shared stem-final phonology gate for direct `-க்கு` (`case_4_kku`):
/// accepts licensed non-Kurriyalugaram vowels (excluding `அ`, `எ`, `ஒ`) or `ய்`/`ர்`/`ழ்`.
pub(super) fn allows_dative_kku(units: &[UnitNode], stem_text: &str) -> bool {
    let Some(last) = units.last() else {
        return false;
    };
    let v_ok = unit_vowel(&last.text).is_some_and(|v| {
        matches!(
            v.as_str(),
            "\u{0B86}"
                | "\u{0B87}"
                | "\u{0B88}"
                | "\u{0B89}"
                | "\u{0B8A}"
                | "\u{0B8F}"
                | "\u{0B90}"
                | "\u{0B93}"
                | "\u{0B94}"
        )
    });
    let c_ok = matches!(
        last.text.as_str(),
        "\u{0BAF}\u{0BCD}" | "\u{0BB0}\u{0BCD}" | "\u{0BB4}\u{0BCD}"
    );
    (v_ok || c_ok) && !classify_ugaram(stem_text).is_kurriyalugaram()
}

/// Compute the span covering `units[0..units.len()]`.
pub(crate) fn span_of_units(units: &[UnitNode]) -> Option<UnitSpan> {
    let first = units.first()?;
    let last = units.last()?;
    Some(UnitSpan {
        start_byte: first.start_byte,
        end_byte: last.end_byte,
        start_unit: first.orig_unit,
        end_unit: last.orig_unit + 1,
        fused_left: false,
        fused_right: last.fused_right,
    })
}

/// Peel `suffix` from the right edge of `units`, handling direct boundaries,
/// `nannool_204_udalmel_uyir` vowel fusion onto a preceding `mei`, and `உ`-elision
/// on a `உ`-final suffix when fused with an outer vowel-initial morpheme.
pub(crate) fn peel_suffix_units(
    units: &[UnitNode],
    suffix: &str,
) -> Option<(Vec<UnitNode>, UnitSpan)> {
    let s_units: Vec<&str> = Letters::new(suffix).collect();
    let m = s_units.len();
    if m == 0 {
        return None;
    }

    // Check whether `suffix` ends in `-உ` and `units` ends in its elided `mei` (`fused_right == true`).
    let elided_final_mei = if units.last().is_some_and(|u| u.fused_right) {
        split_uyirmei_or_conjunct(s_units[m - 1])
            .filter(|(_, uyir)| uyir == "\u{0B89}")
            .map(|(mei, _)| mei)
    } else {
        None
    };

    let matches_suffix_slice = |slice: &[UnitNode]| -> bool {
        if slice.len() != m {
            return false;
        }
        if slice[..m - 1].iter().any(|u| u.fused_right) {
            return false;
        }
        let head_ok = slice[..m - 1]
            .iter()
            .zip(s_units[..m - 1].iter())
            .all(|(u, expected)| u.text == *expected);
        if !head_ok {
            return false;
        }
        let last_u = &slice[m - 1];
        if last_u.text == s_units[m - 1] {
            return true;
        }
        elided_final_mei
            .as_deref()
            .is_some_and(|mei| last_u.fused_right && last_u.text == mei)
    };

    // Direct (non-fused left) suffix match.
    if units.len() > m {
        let split_idx = units.len() - m;
        if matches_suffix_slice(&units[split_idx..]) {
            let prefix = &units[..split_idx];
            if has_vowel_bearing_unit(prefix) {
                let first_s = &units[split_idx];
                let last_s = &units[units.len() - 1];
                return Some((
                    prefix.to_vec(),
                    UnitSpan {
                        start_byte: first_s.start_byte,
                        end_byte: last_s.end_byte,
                        start_unit: first_s.orig_unit,
                        end_unit: last_s.orig_unit + 1,
                        fused_left: false,
                        fused_right: last_s.fused_right,
                    },
                ));
            }
        }
    }

    // Vowel-initial fusion onto a preceding mei (`nannool_204_udalmel_uyir`).
    let first_uyir = s_units[0];
    if !is_independent_uyir(first_uyir) {
        return None;
    }
    let tail = &s_units[1..];
    if units.len() < tail.len() + 2 {
        return None;
    }
    let joint_idx = units.len() - 1 - tail.len();
    if units[joint_idx].fused_right
        || (!tail.is_empty()
            && units[joint_idx + 1..units.len() - 1]
                .iter()
                .any(|u| u.fused_right))
    {
        return None;
    }
    let tail_matches = if tail.is_empty() {
        true
    } else {
        let t_len = tail.len();
        let tail_slice = &units[joint_idx + 1..];
        let head_ok = tail_slice[..t_len - 1]
            .iter()
            .zip(tail[..t_len - 1].iter())
            .all(|(u, expected)| u.text == *expected);
        let last_u = &tail_slice[t_len - 1];
        head_ok
            && (last_u.text == tail[t_len - 1]
                || elided_final_mei
                    .as_deref()
                    .is_some_and(|mei| last_u.fused_right && last_u.text == mei))
    };
    if !tail_matches {
        return None;
    }

    let joint = &units[joint_idx];
    let (mei, uyir) = split_uyirmei_or_conjunct(&joint.text)?;
    if uyir != first_uyir {
        return None;
    }

    let mut remaining = units[..joint_idx].to_vec();
    remaining.push(UnitNode {
        text: mei,
        start_byte: joint.start_byte,
        end_byte: joint.end_byte,
        orig_unit: joint.orig_unit,
        fused_right: true,
    });
    if !has_vowel_bearing_unit(&remaining) {
        return None;
    }
    let last_s = &units[units.len() - 1];
    Some((
        remaining,
        UnitSpan {
            start_byte: joint.start_byte,
            end_byte: last_s.end_byte,
            start_unit: joint.orig_unit,
            end_unit: last_s.orig_unit + 1,
            fused_left: true,
            fused_right: last_s.fused_right,
        },
    ))
}

/// Peel `நின்று` in the coalesced literary ablative `இனின்று` (`இன் + நின்று -> இனின்று`),
/// leaving `ன்` (`fused_right: true`) at the shared `னி` unit.
pub(super) fn peel_coalesced_ninru(units: &[UnitNode]) -> Option<(Vec<UnitNode>, UnitSpan)> {
    // Expects trailing units: `..., நி, ன், று` where `நி` is coalesced from `ன் + நி`.
    if units.len() < 4 {
        return None;
    }
    let n = units.len();
    let last = &units[n - 1];
    let last_ok = last.text == "\u{0BB1}\u{0BC1}" // று
        || (last.fused_right && last.text == "\u{0BB1}\u{0BCD}"); // ற்
    if units[n - 3].text != "\u{0BA9}\u{0BBF}" // னி
        || units[n - 2].text != "\u{0BA9}\u{0BCD}" // ன்
        || !last_ok
        || units[n - 3].fused_right
        || units[n - 2].fused_right
    {
        return None;
    }
    let joint = &units[n - 3];
    let last_s = &units[n - 1];
    let mut remaining = units[..n - 3].to_vec();
    remaining.push(UnitNode {
        text: "\u{0BA9}\u{0BCD}".to_owned(), // ன்
        start_byte: joint.start_byte,
        end_byte: joint.end_byte,
        orig_unit: joint.orig_unit,
        fused_right: true,
    });
    Some((
        remaining,
        UnitSpan {
            start_byte: joint.start_byte,
            end_byte: last_s.end_byte,
            start_unit: joint.orig_unit,
            end_unit: last_s.orig_unit + 1,
            fused_left: true,
            fused_right: last_s.fused_right,
        },
    ))
}

/// Peel documented *valimigal* sandhi (`க்`/`ச்`/`த்`/`ப்`) preceding a consonant-initial morpheme.
pub(crate) fn peel_valimigal_sandhi(
    units: &[UnitNode],
    next_first_unit: &str,
) -> Option<(Vec<UnitNode>, UnitSpan, &'static str, &'static str)> {
    if units.len() < 2 {
        return None;
    }
    let (next_mei, _) = split_uyirmei_or_conjunct(next_first_unit)?;
    let sandhi_node = &units[units.len() - 1];
    if sandhi_node.fused_right {
        return None;
    }
    let &sandhi_form = VALLINAM_MEI
        .iter()
        .find(|&&mei| mei == next_mei && mei == sandhi_node.text)?;
    let prefix = &units[..units.len() - 1];
    let stem_last = prefix.last()?;
    let triggers_valimigal = unit_vowel(&stem_last.text).is_some()
        || matches!(
            stem_last.text.as_str(),
            "\u{0BAF}\u{0BCD}" | "\u{0BB0}\u{0BCD}" | "\u{0BB4}\u{0BCD}"
        );
    if !triggers_valimigal || !has_vowel_bearing_unit(prefix) {
        return None;
    }
    let rule_id = if matches!(
        stem_last.text.as_str(),
        "\u{0BAF}\u{0BCD}" | "\u{0BB0}\u{0BCD}" | "\u{0BB4}\u{0BCD}"
    ) {
        "nannool_224_ya_ra_zha_valimigal"
    } else {
        "nannool_165_valimigal"
    };
    Some((
        prefix.to_vec(),
        UnitSpan {
            start_byte: sandhi_node.start_byte,
            end_byte: sandhi_node.end_byte,
            start_unit: sandhi_node.orig_unit,
            end_unit: sandhi_node.orig_unit + 1,
            fused_left: false,
            fused_right: false,
        },
        sandhi_form,
        rule_id,
    ))
}

pub(crate) fn segment_from_span(
    slot: MorphemeSlot,
    underlying: impl Into<String>,
    nfc_surface: &str,
    gloss: impl Into<String>,
    span: UnitSpan,
) -> MorphemeSegment {
    MorphemeSegment {
        slot,
        underlying: underlying.into(),
        surface: nfc_surface[span.start_byte..span.end_byte].to_owned(),
        gloss: gloss.into(),
        start_byte: span.start_byte,
        end_byte: span.end_byte,
        start_unit: span.start_unit,
        end_unit: span.end_unit,
        fused_left: span.fused_left,
        fused_right: span.fused_right,
    }
}

pub(crate) fn push_rule(rules: &mut Vec<String>, rule_id: &str) {
    if !rules.iter().any(|existing| existing == rule_id) {
        rules.push(rule_id.to_owned());
    }
}
