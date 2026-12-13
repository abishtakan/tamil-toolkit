//! Morphology suffix matching on normalized written units.

use std::borrow::Cow;

use tamil_core::LetterQuantity;
use tamil_punarchi::fast_tamil::is_tamil_mark_char;
#[cfg(test)]
use tamil_punarchi::fast_tamil::{fast_unit_mei_nfc, MEI_BY_IDX, VOWELS_BY_IDX};

pub(crate) use tamil_punarchi::fast_tamil::{
    fast_classify_quantity_nfc, fast_classify_ugaram_nfc, fast_classify_ugaram_units,
    fast_compose_uyirmei_nfc, fast_contains_joiner, fast_is_independent_uyir_nfc,
    fast_is_kuril_nfc, fast_is_mei_nfc, fast_is_native_mei, fast_is_nedil_nfc,
    fast_is_thanikkuril_otru_nfc, fast_last_unit_nfc, fast_normalize_nfc, fast_split_uyirmei_nfc,
    fast_unit_vowel_nfc, FastLetters,
};

#[inline]
pub(crate) fn fast_is_tamil_token_nfc(nfc: &str) -> bool {
    FastLetters::new(nfc).all(|unit| fast_classify_quantity_nfc(unit) != LetterQuantity::Other)
}

#[inline]
pub(crate) fn fast_is_thanikkuril_otru_pair(u0: &str, u1: &str) -> bool {
    fast_is_kuril_nfc(u0) && fast_is_mei_nfc(u1) && fast_is_native_mei(u1)
}

/// Zero-allocation Sutra 205 *Thanikkuril Otru* check on NFC strings.
/// Check if splitting `nfc` at `prefix_len` avoids breaking an atomic cluster (`க்ஷ`, `ஸ்ரீ`, `ஶ்ரீ`).
#[inline]
pub(crate) fn is_clean_unit_boundary_nfc(nfc: &str, prefix_len: usize) -> bool {
    let prefix = &nfc[..prefix_len];
    let suffix = &nfc[prefix_len..];
    if let Some(first_s) = suffix.chars().next() {
        if is_tamil_mark_char(first_s) {
            return false;
        }
    }
    if (prefix.ends_with("\u{0B95}\u{0BCD}") && suffix.starts_with("\u{0BB7}"))
        || ((prefix.ends_with("\u{0BB8}\u{0BCD}") || prefix.ends_with("\u{0BB6}\u{0BCD}"))
            && suffix.starts_with("\u{0BB0}\u{0BC0}"))
        || ((prefix.ends_with("\u{0BB8}") || prefix.ends_with("\u{0BB6}"))
            && suffix.starts_with("\u{0BCD}\u{0BB0}\u{0BC0}"))
        || (prefix.ends_with("\u{0B95}") && suffix.starts_with("\u{0BCD}\u{0BB7}"))
    {
        return false;
    }
    true
}

/// Precomputed suffix pattern for fast byte-suffix rejection and zero-allocation unfused stripping.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SuffixSpec {
    pub(crate) form: &'static str,
    pub(crate) is_vowel_initial: bool,
    pub(crate) first_uyir: &'static str,
    pub(crate) tail: &'static str,
}

impl SuffixSpec {
    pub(crate) fn from_static(form: &'static str) -> Option<Self> {
        let first = FastLetters::new(form).next()?;
        let is_vowel_initial = fast_is_independent_uyir_nfc(first);
        let tail = if is_vowel_initial {
            &form[first.len()..]
        } else {
            form
        };
        Some(Self {
            form,
            is_vowel_initial,
            first_uyir: first,
            tail,
        })
    }

    #[inline]
    pub(crate) fn strip<'a>(&self, surface: &'a str) -> Option<Cow<'a, str>> {
        if !surface.ends_with(self.tail) {
            return None;
        }
        if let Some(prefix) = surface
            .strip_suffix(self.form)
            .filter(|prefix| !prefix.is_empty())
        {
            if is_clean_unit_boundary_nfc(surface, prefix.len()) {
                return Some(Cow::Borrowed(prefix));
            }
        }
        if !self.is_vowel_initial {
            return None;
        }
        let head = &surface[..surface.len() - self.tail.len()];
        let fused = fast_last_unit_nfc(head)?;
        let (mei, uyir) = fast_split_uyirmei_nfc(fused)?;
        if uyir != self.first_uyir {
            return None;
        }
        let mut out = String::with_capacity(head.len() - fused.len() + mei.len());
        out.push_str(&head[..head.len() - fused.len()]);
        out.push_str(mei);
        Some(Cow::Owned(out))
    }
}

/// Dynamic NFC suffix stripper matching `stem::strip_suffix` without UAX#29 scans.
#[inline]
pub(crate) fn fast_strip_suffix_nfc<'a>(surface: &'a str, suffix: &str) -> Option<Cow<'a, str>> {
    if let Some(prefix) = surface
        .strip_suffix(suffix)
        .filter(|prefix| !prefix.is_empty())
    {
        if is_clean_unit_boundary_nfc(surface, prefix.len()) {
            return Some(Cow::Borrowed(prefix));
        }
    }
    let first = FastLetters::new(suffix).next()?;
    if !fast_is_independent_uyir_nfc(first) {
        return None;
    }
    let head = surface.strip_suffix(&suffix[first.len()..])?;
    let fused = fast_last_unit_nfc(head)?;
    let (mei, uyir) = fast_split_uyirmei_nfc(fused)?;
    if uyir != first {
        return None;
    }
    let mut out = String::with_capacity(head.len() - fused.len() + mei.len());
    out.push_str(&head[..head.len() - fused.len()]);
    out.push_str(mei);
    Some(Cow::Owned(out))
}

/// Replace an exact trailing written unit in an NFC string without full-string iteration.
#[inline]
pub(crate) fn fast_replace_trailing_unit_nfc(s: &str, from: &str, to: &str) -> Option<String> {
    let prefix = s.strip_suffix(from)?;
    if prefix.is_empty() || !is_clean_unit_boundary_nfc(s, prefix.len()) {
        return None;
    }
    let mut out = String::with_capacity(prefix.len() + to.len());
    out.push_str(prefix);
    out.push_str(to);
    Some(out)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use tamil_core::{classify_quantity, compose_uyirmei, split_uyirmei, Letters};
    use tamil_norm::normalize_nfc;
    use tamil_punarchi::phonology::{unit_mei, unit_vowel};
    use tamil_punarchi::{classify_ugaram, is_thanikkuril_otru};

    use super::*;

    #[test]
    fn fast_uyirmei_roundtrip_matches_tamil_core_exactly() {
        for mei in MEI_BY_IDX {
            for uyir in VOWELS_BY_IDX {
                let expected = compose_uyirmei(mei, uyir).unwrap();
                let actual = fast_compose_uyirmei_nfc(mei, uyir).unwrap();
                assert_eq!(actual, expected);
                let parts_ref = split_uyirmei(actual).unwrap();
                let (f_mei, f_uyir) = fast_split_uyirmei_nfc(actual).unwrap();
                assert_eq!(f_mei, parts_ref.mei);
                assert_eq!(f_uyir, parts_ref.uyir);
                assert_eq!(
                    fast_classify_quantity_nfc(actual),
                    classify_quantity(actual)
                );
                assert_eq!(fast_unit_vowel_nfc(actual), unit_vowel(actual).as_deref());
                assert_eq!(fast_unit_mei_nfc(actual), unit_mei(actual).as_deref());
            }
            assert_eq!(fast_classify_quantity_nfc(mei), classify_quantity(mei));
            assert_eq!(fast_unit_mei_nfc(mei), unit_mei(mei).as_deref());
            assert!(fast_split_uyirmei_nfc(mei).is_none());
        }
        for uyir in VOWELS_BY_IDX {
            assert_eq!(fast_classify_quantity_nfc(uyir), classify_quantity(uyir));
            assert_eq!(fast_unit_vowel_nfc(uyir), unit_vowel(uyir).as_deref());
            assert_eq!(fast_unit_mei_nfc(uyir), unit_mei(uyir).as_deref());
            assert!(fast_split_uyirmei_nfc(uyir).is_none());
        }
        for special in [
            "\u{0B83}",
            "\u{0BB8}\u{0BCD}\u{0BB0}\u{0BC0}",
            "\u{0BB6}\u{0BCD}\u{0BB0}\u{0BC0}",
        ] {
            assert_eq!(
                fast_classify_quantity_nfc(special),
                classify_quantity(special)
            );
            assert_eq!(fast_unit_vowel_nfc(special), unit_vowel(special).as_deref());
        }
    }

    #[test]
    fn last_unit_respects_unicode_prepend_before_tamil() {
        for word in ["\u{0600}\u{0B95}", "\u{0600}\u{0B95}\u{0BBF}"] {
            assert_eq!(fast_last_unit_nfc(word), Letters::new(word).last());
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1024))]

        #[test]
        fn fast_primitives_match_reference_on_arbitrary_unicode_and_tamil(
            s in "[அஆஇஈஉஊஎஏஐஒஓஔகஙசஜஞடணதநபமயரலவழளறனஶஷஸஹ\u{0BBE}\u{0BBF}\u{0BC0}\u{0BC1}\u{0BC2}\u{0BC6}\u{0BC7}\u{0BC8}\u{0BCA}\u{0BCB}\u{0BCC}\u{0BCD}\u{0B83}a ]{0,24}"
        ) {
            let ref_nfc = normalize_nfc(&s);
            let fast_nfc = fast_normalize_nfc(&s);
            prop_assert_eq!(fast_nfc.as_ref(), ref_nfc.as_str());

            let ref_letters: Vec<&str> = Letters::new(&ref_nfc).collect();
            let fast_letters: Vec<&str> = FastLetters::new(&ref_nfc).collect();
            prop_assert_eq!(&fast_letters, &ref_letters);

            prop_assert_eq!(fast_last_unit_nfc(&ref_nfc), ref_letters.last().copied());
            prop_assert_eq!(fast_classify_ugaram_nfc(&ref_nfc), classify_ugaram(&ref_nfc));
            prop_assert_eq!(fast_is_thanikkuril_otru_nfc(&ref_nfc), is_thanikkuril_otru(&ref_nfc));

            let ref_tamil = ref_letters.iter().all(|u| classify_quantity(u) != LetterQuantity::Other);
            prop_assert_eq!(fast_is_tamil_token_nfc(&ref_nfc), ref_tamil);
        }
    }
}
