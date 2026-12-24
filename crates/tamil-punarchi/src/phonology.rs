//! Prerequisite Nannool Ezhuttiyal phonology & phonotactics (Sutras 93-94, 102-108, 205).
//!
//! Built directly over `tamil_core::Letters`, `split_uyirmei`, `compose_uyirmei`,
//! and `classify_quantity` without duplicating Tamil orthographic primitives.

use crate::fast_tamil::{
    fast_classify_quantity_nfc, fast_classify_ugaram_nfc, fast_contains_joiner,
    fast_first_unit_nfc, fast_is_independent_uyir_nfc, fast_is_native_mei,
    fast_is_thanikkuril_otru_nfc, fast_last_unit_nfc, fast_normalize_nfc, fast_split_uyirmei_nfc,
    fast_unit_mei_nfc, fast_unit_vowel_nfc,
};
use crate::tables;
use tamil_core::{classify_quantity, split_uyirmei, LetterQuantity};

const ZWNJ_CODE: u32 = 0x200C;
const ZWJ_CODE: u32 = 0x200D;

pub const ALL_VOWELS: &[&str] = &["அ", "ஆ", "இ", "ஈ", "உ", "ஊ", "எ", "ஏ", "ஐ", "ஒ", "ஓ", "ஔ"];

pub const VALLINAM_MEI: &[&str] = &["க்", "ச்", "ட்", "த்", "ப்", "ற்"];
pub const MELLINAM_MEI: &[&str] = &["ங்", "ஞ்", "ண்", "ந்", "ம்", "ன்"];
pub const IDAIYINAM_MEI: &[&str] = &["ய்", "ர்", "ல்", "வ்", "ழ்", "ள்"];
pub const IDAIYINAM_KURRIYAL_MEI: &[&str] = &["ய்", "ர்", "ல்", "ழ்", "ள்"];

pub const NATIVE_MEI: &[&str] = &[
    "க்", "ங்", "ச்", "ஞ்", "ட்", "ண்", "த்", "ந்", "ப்", "ம்", "ய்", "ர்", "ல்", "வ்", "ழ்", "ள்", "ற்", "ன்",
];

/// Sutra 107: 11 pure consonants permitted at word-end (`ஞணநம னயரல வழள`).
pub const LEGAL_EETRU_MEI: &[&str] = &["ஞ்", "ண்", "ந்", "ம்", "ன்", "ய்", "ர்", "ல்", "வ்", "ழ்", "ள்"];

/// Sutra 102 + 106.2: 6 word-initial consonants combining with all 12 vowels.
const UNRESTRICTED_MUTHAL_MEI: &[&str] = &["க்", "ச்", "த்", "ந்", "ப்", "ம்"];

/// Sutra 103: 8 vowels allowed with initial `வ`.
const VA_MUTHAL_VOWELS: &[&str] = &["அ", "ஆ", "இ", "ஈ", "எ", "ஏ", "ஐ", "ஔ"];

/// Sutra 104: 6 vowels allowed with initial `ய`.
const YA_MUTHAL_VOWELS: &[&str] = &["அ", "ஆ", "உ", "ஊ", "ஓ", "ஔ"];

/// Sutra 105: 4 vowels allowed with initial `ஞ`.
const NJA_MUTHAL_VOWELS: &[&str] = &["அ", "ஆ", "எ", "ஒ"];

/// Sutra 106: clitics licensing bound `ஙனம்` (short/long demonstratives and interrogative `யா/எ`).
pub use crate::tables::NGANAM_TRIGGERS;

/// Six Kurriyalugaram classes vs Mutriyalugaram vs NonU (Nannool Sutra 94).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UgaramClass {
    NedilThodar,
    AythathThodar,
    UyirThodar,
    Vanthodar,
    Menthodar,
    Idaithodar,
    Mutriyalugaram,
    NonU,
}

impl UgaramClass {
    /// Returns true if the word ends in a half-mora *Kurriyalugaram* (any of the 6 classes).
    #[inline]
    pub fn is_kurriyalugaram(self) -> bool {
        matches!(
            self,
            Self::NedilThodar
                | Self::AythathThodar
                | Self::UyirThodar
                | Self::Vanthodar
                | Self::Menthodar
                | Self::Idaithodar
        )
    }
}

/// Return true if a scalar is ZWJ or ZWNJ.
#[inline]
pub fn is_joiner(ch: char) -> bool {
    matches!(ch as u32, ZWNJ_CODE | ZWJ_CODE)
}

/// Return true if a string slice contains ZWJ or ZWNJ.
#[inline]
pub fn contains_joiner(s: &str) -> bool {
    fast_contains_joiner(s)
}

/// Return true if `unit` is a standalone independent Tamil vowel (12 vowels).
#[inline]
pub fn is_independent_uyir(unit: &str) -> bool {
    fast_is_independent_uyir_nfc(unit)
}

/// Return true if `mei` is one of the 18 native Tamil pure consonants.
#[inline]
pub fn is_native_mei(mei: &str) -> bool {
    fast_is_native_mei(mei)
}

/// Return true if `mei` is one of the 6 Vallinam pure consonants (`க், ச், ட், த், ப், ற்`).
#[inline]
pub fn is_vallinam_mei(mei: &str) -> bool {
    VALLINAM_MEI.contains(&mei)
}

/// Return true if `mei` is one of the 6 Mellinam pure consonants (`ங், ஞ், ண், ந், ம், ன்`).
#[inline]
pub fn is_mellinam_mei(mei: &str) -> bool {
    MELLINAM_MEI.contains(&mei)
}

/// Return true if `mei` is one of the 6 Idaiyinam pure consonants (`ய், ர், ல், வ், ழ், ள்`).
#[inline]
pub fn is_idaiyinam_mei(mei: &str) -> bool {
    IDAIYINAM_MEI.contains(&mei)
}

/// Extract the final vowel of a written unit (standalone vowel, Uyirmei's vowel, or conjunct ligature tail like `ஸ்ரீ`/`க்ஷ`).
pub fn unit_vowel(unit: &str) -> Option<String> {
    if let Some(v) = fast_unit_vowel_nfc(unit) {
        return Some(v.to_owned());
    }
    if !unit.ends_with('\u{0BCD}') {
        if let Some((_, tail)) = unit.rsplit_once('\u{0BCD}') {
            if !tail.is_empty() {
                return split_uyirmei(tail).ok().map(|parts| parts.uyir);
            }
        }
    }
    None
}

/// Extract the base pure consonant (`Mei` with pulli) of a pure consonant or Uyirmei unit.
pub fn unit_mei(unit: &str) -> Option<String> {
    fast_unit_mei_nfc(unit).map(str::to_owned)
}

/// Return true if `unit` is a Vallinam-initial Uyirmei (`க/ச/த/ப`-series; also `ட/ற`).
pub fn is_vallinam_initial_unit(unit: &str) -> bool {
    fast_split_uyirmei_nfc(unit).is_some_and(|(mei, _)| matches!(mei, "க்" | "ச்" | "த்" | "ப்"))
}

/// Return the homorganic Mellinam nasal for a Vallinam stop Mei (`க்->ங்`, `ச்->ஞ்`, `ட்->ண்`, `த்->ந்`, `ப்->ம்`, `ற்->ன்`).
pub fn homorganic_nasal(vallinam_mei: &str) -> Option<&'static str> {
    match vallinam_mei {
        "க்" => Some("ங்"),
        "ச்" => Some("ஞ்"),
        "ட்" => Some("ண்"),
        "த்" => Some("ந்"),
        "ப்" => Some("ம்"),
        "ற்" => Some("ன்"),
        _ => None,
    }
}

/// Exact Nannool Sutra 94 decision tree classifying final `உ` into 6 *Kurriyalugaram* classes vs *Mutriyalugaram* vs `NonU`.
pub fn classify_ugaram(word: &str) -> UgaramClass {
    let nfc = fast_normalize_nfc(word);
    fast_classify_ugaram_nfc(nfc.as_ref())
}

/// Sutra 93: Returns true if `(first, second)` forms a *Kurriyaligaram* context
/// (either `first` is *Kurriyalugaram* before `ய`-initial `second`, or `second == "மியா"`).
pub fn is_kurriyaligaram_context(first: &str, second: &str) -> bool {
    let second_nfc = fast_normalize_nfc(second);
    let second_ref = second_nfc.as_ref();
    if tables::in_closed_class("kurriyaligaram_particle", second_ref) {
        return true;
    }
    if !classify_ugaram(first).is_kurriyalugaram() {
        return false;
    }
    let Some(first_unit) = fast_first_unit_nfc(second_ref) else {
        return false;
    };
    fast_split_uyirmei_nfc(first_unit).is_some_and(|(mei, _)| mei == "ய்")
}

/// Sutras 102-106: Classical native Tamil word-initial (*Mozhi-muthal*) phonotactic validator.
///
/// `left_context` supplies the preceding word when checking Sutra 106 bound `ஙனம்`.
pub fn is_valid_mozhi_muthal(word: &str, left_context: Option<&str>) -> bool {
    let nfc = fast_normalize_nfc(word);
    is_valid_mozhi_muthal_nfc_inner(nfc.as_ref(), left_context, false)
}

#[inline]
pub(crate) fn is_valid_mozhi_muthal_nfc(nfc_word: &str, left_nfc: Option<&str>) -> bool {
    is_valid_mozhi_muthal_nfc_inner(nfc_word, left_nfc, true)
}

#[inline]
fn is_valid_mozhi_muthal_nfc_inner(
    nfc_ref: &str,
    left_context: Option<&str>,
    left_is_nfc: bool,
) -> bool {
    let Some(first_unit) = fast_first_unit_nfc(nfc_ref) else {
        return false;
    };

    if fast_is_independent_uyir_nfc(first_unit) {
        return true;
    }
    let Some((mei, uyir)) = fast_split_uyirmei_nfc(first_unit) else {
        return false;
    };

    if UNRESTRICTED_MUTHAL_MEI.contains(&mei) {
        return true;
    }
    match mei {
        "வ்" => VA_MUTHAL_VOWELS.contains(&uyir),
        "ய்" => YA_MUTHAL_VOWELS.contains(&uyir),
        "ஞ்" => NJA_MUTHAL_VOWELS.contains(&uyir),
        "ங்" => {
            uyir == "அ"
                && tables::in_closed_class("bound_nganam_target", nfc_ref)
                && left_context.is_some_and(|left| {
                    if left_is_nfc {
                        NGANAM_TRIGGERS.contains(&left)
                    } else {
                        let left_nfc = fast_normalize_nfc(left);
                        NGANAM_TRIGGERS.contains(&left_nfc.as_ref())
                    }
                })
        }
        _ => false,
    }
}

/// Sutras 107-108: Classical native Tamil word-final (*Mozhi-eetru*) phonotactic validator.
pub fn is_valid_mozhi_eetru(word: &str) -> bool {
    let nfc = fast_normalize_nfc(word);
    is_valid_mozhi_eetru_nfc(nfc.as_ref())
}

#[inline]
pub(crate) fn is_valid_mozhi_eetru_nfc(nfc_ref: &str) -> bool {
    let Some(last_unit) = fast_last_unit_nfc(nfc_ref) else {
        return false;
    };

    if fast_is_independent_uyir_nfc(last_unit) {
        return true;
    }
    if fast_classify_quantity_nfc(last_unit) == LetterQuantity::Mei {
        return LEGAL_EETRU_MEI.contains(&last_unit);
    }
    let Some((mei, uyir)) = fast_split_uyirmei_nfc(last_unit) else {
        return false;
    };
    if !fast_is_native_mei(mei) {
        return false;
    }
    match uyir {
        "எ" => false,
        "ஒ" => tables::in_closed_class("mozhi_eetru_o_allowed", last_unit),
        "ஔ" => tables::in_closed_class("mozhi_eetru_au_allowed", last_unit),
        _ => true,
    }
}

/// Sutra 205: Returns true if `word` is a short-vowel monosyllable ending in a single native pure consonant (`தனிக்குறில் முன் ஒற்று`).
pub fn is_thanikkuril_otru(word: &str) -> bool {
    let nfc = fast_normalize_nfc(word);
    fast_is_thanikkuril_otru_nfc(nfc.as_ref())
}

/// Detect whether the join boundary between `first` and `second` has a non-Tamil scalar
/// or an explicit `ZWJ`/`ZWNJ` barrier (FR-008: verbatim *Iyalbu* passthrough).
pub fn has_boundary_barrier(first: &str, second: &str) -> bool {
    if first.chars().last().is_some_and(is_joiner) || second.chars().next().is_some_and(is_joiner) {
        return true;
    }

    let first_nfc = fast_normalize_nfc(first);
    let second_nfc = fast_normalize_nfc(second);

    let Some(last_unit) = fast_last_unit_nfc(first_nfc.as_ref()) else {
        return true;
    };
    let Some(first_unit) = fast_first_unit_nfc(second_nfc.as_ref()) else {
        return true;
    };

    if fast_contains_joiner(last_unit) || fast_contains_joiner(first_unit) {
        return true;
    }

    let q_last = fast_classify_quantity_nfc(last_unit);
    if q_last == LetterQuantity::Other && classify_quantity(last_unit) == LetterQuantity::Other {
        return true;
    }
    let q_first = fast_classify_quantity_nfc(first_unit);
    if q_first == LetterQuantity::Other && classify_quantity(first_unit) == LetterQuantity::Other {
        return true;
    }
    false
}
