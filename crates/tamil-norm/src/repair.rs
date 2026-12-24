//! Orthographic text repair engine for corrupted and legacy Tamil inputs.
#![forbid(unsafe_code)]

use crate::types::{RepairDiagnostics, RepairOptions, RepairResult};

const PULLI: char = '\u{0BCD}';
const KOMBU_E: char = '\u{0BC6}';
const KOMBU_EE: char = '\u{0BC7}';
const KOMBU_AI: char = '\u{0BC8}';
const VOWEL_SIGN_AA: char = '\u{0BBE}';
const LENGTH_MARK: char = '\u{0BD7}';
const VOWEL_SIGN_O: char = '\u{0BCA}';
const VOWEL_SIGN_OO: char = '\u{0BCB}';
const VOWEL_SIGN_AU: char = '\u{0BCC}';
const SOFT_HYPHEN: char = '\u{00AD}';
const ZWJ_CODE: u32 = 0x200D;
const ZWNJ_CODE: u32 = 0x200C;
const KSHA: [char; 3] = ['\u{0B95}', PULLI, '\u{0BB7}'];
const TAMIL_LA: char = '\u{0BB3}';

fn is_consonant_scalar(c: char) -> bool {
    matches!(
        c,
        '\u{0B95}'
            | '\u{0B99}'
            | '\u{0B9A}'
            | '\u{0B9C}'
            | '\u{0B9E}'
            | '\u{0B9F}'
            | '\u{0BA3}'
            | '\u{0BA4}'
            | '\u{0BA8}'
            | '\u{0BA9}'
            | '\u{0BAA}'
            | '\u{0BAE}'
            | '\u{0BAF}'
            | '\u{0BB0}'
            | '\u{0BB1}'
            | '\u{0BB2}'
            | '\u{0BB3}'
            | '\u{0BB4}'
            | '\u{0BB5}'
            | '\u{0BB6}'
            | '\u{0BB7}'
            | '\u{0BB8}'
            | '\u{0BB9}'
    )
}

/// Scalar count of the consonant (atomic க்ஷ included) that starts `chars`, if any.
fn consonant_prefix_len(chars: &[char]) -> Option<usize> {
    if chars.starts_with(&KSHA) {
        Some(KSHA.len())
    } else {
        chars
            .first()
            .copied()
            .filter(|&c| is_consonant_scalar(c))
            .map(|_| 1)
    }
}

/// Controls with no text meaning: every one except tab and the UAX #14 mandatory
/// breaks LF, VT, FF, CR, and NEL, whose removal would join the text around them.
fn is_unprintable_control(c: char) -> bool {
    c.is_control() && !matches!(c, '\t'..='\r' | '\u{0085}')
}

fn is_dependent_vowel_or_pulli(c: char) -> bool {
    matches!(c, '\u{0B82}' | '\u{0BBE}'..='\u{0BCD}' | '\u{0BD7}')
}

/// Repair orthographic corruptions (duplicate pullis, visual kombus, soft-hyphens) in Tamil text.
pub fn repair_tamil_text(text: &str, options: &RepairOptions) -> RepairResult {
    // 1. Strip first, so a removed character cannot separate marks that need repair.
    let mut stripped_control_count = 0;
    let kept: String = text
        .chars()
        .filter(|&c| {
            let strip = (options.strip_soft_hyphens
                && (c == SOFT_HYPHEN || is_unprintable_control(c)))
                || (options.strip_joiners && matches!(u32::from(c), ZWJ_CODE | ZWNJ_CODE));
            stripped_control_count += usize::from(strip);
            !strip
        })
        .collect();
    let chars: Vec<char> = tamil_core::normalize_nfc(&kept).chars().collect();

    let mut out = String::with_capacity(kept.len());
    let mut duplicate_pulli_count = 0;
    let mut visual_kombu_count = 0;
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];

        // 2. Check duplicate pulli
        if options.collapse_duplicate_pulli && c == PULLI && out.ends_with(PULLI) {
            duplicate_pulli_count += 1;
            i += 1;
            continue;
        }

        // 3. Check visual left-kombu placed before consonant
        let prev_is_bare_consonant = out.chars().next_back().is_some_and(is_consonant_scalar);
        if options.reorder_visual_kombu
            && !prev_is_bare_consonant
            && (c == KOMBU_E || c == KOMBU_EE || c == KOMBU_AI)
        {
            if let Some(cons_len) = consonant_prefix_len(&chars[i + 1..]) {
                let after_cons_idx = i + 1 + cons_len;
                let base_cons = &chars[i + 1..after_cons_idx];
                let next_char = chars.get(after_cons_idx).copied();
                let la_followed_by_sign = next_char == Some(TAMIL_LA)
                    && chars
                        .get(after_cons_idx + 1)
                        .copied()
                        .is_some_and(is_dependent_vowel_or_pulli);

                if c == KOMBU_E && next_char == Some(VOWEL_SIGN_AA) {
                    // ெ + C + ா -> C + ொ
                    out.extend(base_cons);
                    out.push(VOWEL_SIGN_O);
                    visual_kombu_count += 1;
                    i = after_cons_idx + 1;
                    continue;
                } else if c == KOMBU_EE && next_char == Some(VOWEL_SIGN_AA) {
                    // ே + C + ா -> C + ோ
                    out.extend(base_cons);
                    out.push(VOWEL_SIGN_OO);
                    visual_kombu_count += 1;
                    i = after_cons_idx + 1;
                    continue;
                } else if c == KOMBU_E
                    && (next_char == Some(LENGTH_MARK)
                        || (next_char == Some(TAMIL_LA) && !la_followed_by_sign))
                {
                    // ெ + C + ௗ/ள -> C + ௌ
                    out.extend(base_cons);
                    out.push(VOWEL_SIGN_AU);
                    visual_kombu_count += 1;
                    i = after_cons_idx + 1;
                    continue;
                } else {
                    // Normal kombu + consonant swap: ெ/ே/ை + C -> C + ெ/ே/ை
                    out.extend(base_cons);
                    out.push(c);
                    visual_kombu_count += 1;
                    i = after_cons_idx;
                    continue;
                }
            }
        }

        out.push(c);
        i += 1;
    }

    // Apply NFC normalization to clean output
    let canonical = tamil_core::normalize_nfc(&out);
    let total_repairs = duplicate_pulli_count + visual_kombu_count + stripped_control_count;

    RepairResult {
        text: canonical,
        diagnostics: RepairDiagnostics {
            duplicate_pulli_count,
            visual_kombu_count,
            stripped_control_count,
            total_repairs,
        },
    }
}
