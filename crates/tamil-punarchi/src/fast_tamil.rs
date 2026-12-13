//! Fast, allocation-free Tamil NFC scalar and grapheme-unit primitives.
//!
//! Strictly equivalent to `tamil_core` and `tamil_norm` on NFC Tamil inputs,
//! falling back to the reference implementations whenever non-Tamil, NFD,
//! joiner, or tailored ligature clusters appear.

#![allow(dead_code)]

use std::borrow::Cow;

use tamil_core::{LetterQuantity, Letters};
use tamil_norm::normalize_nfc;

use crate::phonology::UgaramClass;

const PULLI: char = '\u{0BCD}';
const AYTHAM: char = '\u{0B83}';

pub const VOWELS_BY_IDX: [&str; 12] = [
    "\u{0B85}", // அ
    "\u{0B86}", // ஆ
    "\u{0B87}", // இ
    "\u{0B88}", // ஈ
    "\u{0B89}", // உ
    "\u{0B8A}", // ஊ
    "\u{0B8E}", // எ
    "\u{0B8F}", // ஏ
    "\u{0B90}", // ஐ
    "\u{0B92}", // ஒ
    "\u{0B93}", // ஓ
    "\u{0B94}", // ஔ
];

pub const MEI_BY_IDX: [&str; 24] = [
    "\u{0B95}\u{0BCD}",                 // க்
    "\u{0B99}\u{0BCD}",                 // ங்
    "\u{0B9A}\u{0BCD}",                 // ச்
    "\u{0B9E}\u{0BCD}",                 // ஞ்
    "\u{0B9F}\u{0BCD}",                 // ட்
    "\u{0BA3}\u{0BCD}",                 // ண்
    "\u{0BA4}\u{0BCD}",                 // த்
    "\u{0BA8}\u{0BCD}",                 // ந்
    "\u{0BAA}\u{0BCD}",                 // ப்
    "\u{0BAE}\u{0BCD}",                 // ம்
    "\u{0BAF}\u{0BCD}",                 // ய்
    "\u{0BB0}\u{0BCD}",                 // ர்
    "\u{0BB2}\u{0BCD}",                 // ல
    "\u{0BB5}\u{0BCD}",                 // வ்
    "\u{0BB4}\u{0BCD}",                 // ழ்
    "\u{0BB3}\u{0BCD}",                 // ள்
    "\u{0BB1}\u{0BCD}",                 // ற்
    "\u{0BA9}\u{0BCD}",                 // ன்
    "\u{0B9C}\u{0BCD}",                 // ஜ்
    "\u{0BB6}\u{0BCD}",                 // ஶ்
    "\u{0BB7}\u{0BCD}",                 // ஷ்
    "\u{0BB8}\u{0BCD}",                 // ஸ்
    "\u{0BB9}\u{0BCD}",                 // ஹ்
    "\u{0B95}\u{0BCD}\u{0BB7}\u{0BCD}", // க்ஷ்
];

const UYIRMEI_TABLE: [[&str; 12]; 24] = [
    [
        "க", "கா", "கி", "கீ", "கு", "கூ", "கெ", "கே", "கை", "கொ", "கோ", "கௌ",
    ],
    [
        "ங", "ஙா", "ஙி", "ஙீ", "ஙு", "ஙூ", "ஙெ", "ஙே", "ஙை", "ஙொ", "ஙோ", "ஙௌ",
    ],
    [
        "ச", "சா", "சி", "சீ", "சு", "சூ", "செ", "சே", "சை", "சொ", "சோ", "சௌ",
    ],
    [
        "ஞ", "ஞா", "ஞி", "ஞீ", "ஞு", "ஞூ", "ஞெ", "ஞே", "ஞை", "ஞொ", "ஞோ", "ஞௌ",
    ],
    [
        "ட", "டா", "டி", "டீ", "டு", "டூ", "டெ", "டே", "டை", "டொ", "டோ", "டௌ",
    ],
    [
        "ண", "ணா", "ணி", "ணீ", "ணு", "ணூ", "ணெ", "ணே", "ணை", "ணொ", "ணோ", "ணௌ",
    ],
    [
        "த", "தா", "தி", "தீ", "து", "தூ", "தெ", "தே", "தை", "தொ", "தோ", "தௌ",
    ],
    [
        "ந", "நா", "நி", "நீ", "நு", "நூ", "நெ", "நே", "நை", "நொ", "நோ", "நௌ",
    ],
    [
        "ப", "பா", "பி", "பீ", "பு", "பூ", "பெ", "பே", "பை", "பொ", "போ", "பௌ",
    ],
    [
        "ம", "மா", "மி", "மீ", "மு", "மூ", "மெ", "மே", "மை", "மொ", "மோ", "மௌ",
    ],
    [
        "ய", "யா", "யி", "யீ", "யு", "யூ", "யெ", "யே", "யை", "யொ", "யோ", "யௌ",
    ],
    [
        "ர", "ரா", "ரி", "ரீ", "ரு", "ரூ", "ரெ", "ரே", "ரை", "ரொ", "ரோ", "ரௌ",
    ],
    [
        "ல", "லா", "லி", "லீ", "லு", "லூ", "லெ", "லே", "லை", "லொ", "லோ", "லௌ",
    ],
    [
        "வ", "வா", "வி", "வீ", "வு", "வூ", "வெ", "வே", "வை", "வொ", "வோ", "வௌ",
    ],
    [
        "ழ", "ழா", "ழி", "ழீ", "ழு", "ழூ", "ழெ", "ழே", "ழை", "ழொ", "ழோ", "ழௌ",
    ],
    [
        "ள", "ளா", "ளி", "ளீ", "ளு", "ளூ", "ளெ", "ளே", "ளை", "ளொ", "ளோ", "ளௌ",
    ],
    [
        "ற", "றா", "றி", "றீ", "று", "றூ", "றெ", "றே", "றை", "றொ", "றோ", "றௌ",
    ],
    [
        "ன", "னா", "னி", "னீ", "னு", "னூ", "னெ", "னே", "னை", "னொ", "னோ", "னௌ",
    ],
    [
        "ஜ", "ஜா", "ஜி", "ஜீ", "ஜு", "ஜூ", "ஜெ", "ஜே", "ஜை", "ஜொ", "ஜோ", "ஜௌ",
    ],
    [
        "ஶ", "ஶா", "ஶி", "ஶீ", "ஶு", "ஶூ", "ஶெ", "ஶே", "ஶை", "ஶொ", "ஶோ", "ஶௌ",
    ],
    [
        "ஷ", "ஷா", "ஷி", "ஷீ", "ஷு", "ஷூ", "ஷெ", "ஷே", "ஷை", "ஷொ", "ஷோ", "ஷௌ",
    ],
    [
        "ஸ", "ஸா", "ஸி", "ஸீ", "ஸு", "ஸூ", "ஸெ", "ஸே", "ஸை", "ஸொ", "ஸோ", "ஸௌ",
    ],
    [
        "ஹ", "ஹா", "ஹி", "ஹீ", "ஹு", "ஹூ", "ஹெ", "ஹே", "ஹை", "ஹொ", "ஹோ", "ஹௌ",
    ],
    [
        "க்ஷ",
        "க்ஷா",
        "க்ஷி",
        "க்ஷீ",
        "க்ஷு",
        "க்ஷூ",
        "க்ஷெ",
        "க்ஷே",
        "க்ஷை",
        "க்ஷொ",
        "க்ஷோ",
        "க்ஷௌ",
    ],
];

#[inline]
const fn consonant_base_idx(ch: char) -> Option<usize> {
    match ch {
        '\u{0B95}' => Some(0),  // க
        '\u{0B99}' => Some(1),  // ங
        '\u{0B9A}' => Some(2),  // ச
        '\u{0B9E}' => Some(3),  // ஞ
        '\u{0B9F}' => Some(4),  // ட
        '\u{0BA3}' => Some(5),  // ண
        '\u{0BA4}' => Some(6),  // த
        '\u{0BA8}' => Some(7),  // ந
        '\u{0BAA}' => Some(8),  // ப
        '\u{0BAE}' => Some(9),  // ம
        '\u{0BAF}' => Some(10), // ய
        '\u{0BB0}' => Some(11), // ர
        '\u{0BB2}' => Some(12), // ல
        '\u{0BB5}' => Some(13), // வ
        '\u{0BB4}' => Some(14), // ழ
        '\u{0BB3}' => Some(15), // ள
        '\u{0BB1}' => Some(16), // ற
        '\u{0BA9}' => Some(17), // ன
        '\u{0B9C}' => Some(18), // ஜ
        '\u{0BB6}' => Some(19), // ஶ
        '\u{0BB7}' => Some(20), // ஷ
        '\u{0BB8}' => Some(21), // ஸ
        '\u{0BB9}' => Some(22), // ஹ
        _ => None,
    }
}

#[inline]
const fn vowel_sign_idx(ch: char) -> Option<usize> {
    match ch {
        '\u{0BBE}' => Some(1),  // ா
        '\u{0BBF}' => Some(2),  // ி
        '\u{0BC0}' => Some(3),  // ீ
        '\u{0BC1}' => Some(4),  // ு
        '\u{0BC2}' => Some(5),  // ூ
        '\u{0BC6}' => Some(6),  // ெ
        '\u{0BC7}' => Some(7),  // ே
        '\u{0BC8}' => Some(8),  // ை
        '\u{0BCA}' => Some(9),  // ொ
        '\u{0BCB}' => Some(10), // ோ
        '\u{0BCC}' => Some(11), // ௌ
        _ => None,
    }
}

#[inline]
const fn independent_uyir_idx(ch: char) -> Option<usize> {
    match ch {
        '\u{0B85}' => Some(0),  // அ
        '\u{0B86}' => Some(1),  // ஆ
        '\u{0B87}' => Some(2),  // இ
        '\u{0B88}' => Some(3),  // ஈ
        '\u{0B89}' => Some(4),  // உ
        '\u{0B8A}' => Some(5),  // ஊ
        '\u{0B8E}' => Some(6),  // எ
        '\u{0B8F}' => Some(7),  // ஏ
        '\u{0B90}' => Some(8),  // ஐ
        '\u{0B92}' => Some(9),  // ஒ
        '\u{0B93}' => Some(10), // ஓ
        '\u{0B94}' => Some(11), // ஔ
        _ => None,
    }
}

#[inline]
const fn is_short_vowel_idx(idx: usize) -> bool {
    matches!(idx, 0 | 2 | 4 | 6 | 9)
}

#[inline]
const fn is_tamil_base_char(ch: char) -> bool {
    ch == AYTHAM || independent_uyir_idx(ch).is_some() || consonant_base_idx(ch).is_some()
}

#[inline]
pub const fn is_tamil_mark_char(ch: char) -> bool {
    matches!(ch, '\u{0B82}' | '\u{0BBE}'..='\u{0BCD}' | '\u{0BD7}')
}

#[inline]
const fn is_decomposable_pair(prev: char, cur: char) -> bool {
    matches!(
        (prev, cur),
        ('\u{0BC6}', '\u{0BBE}' | '\u{0BD7}') | ('\u{0BC7}', '\u{0BBE}') | ('\u{0B92}', '\u{0BD7}')
    )
}

#[inline]
pub fn fast_normalize_nfc(s: &str) -> Cow<'_, str> {
    let mut prev = '\0';
    for ch in s.chars() {
        if ch.is_ascii() {
            prev = ch;
            continue;
        }
        if !('\u{0B82}'..='\u{0BD7}').contains(&ch) || is_decomposable_pair(prev, ch) {
            return Cow::Owned(normalize_nfc(s));
        }
        prev = ch;
    }
    Cow::Borrowed(s)
}

#[inline]
pub fn fast_contains_joiner(s: &str) -> bool {
    s.as_bytes().contains(&0xE2) && s.chars().any(|c| matches!(c as u32, 0x200C | 0x200D))
}

pub struct FastLetters<'a> {
    remaining: &'a str,
}

impl<'a> FastLetters<'a> {
    #[inline]
    pub fn new(text: &'a str) -> Self {
        Self { remaining: text }
    }
}

impl<'a> Iterator for FastLetters<'a> {
    type Item = &'a str;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining.is_empty() {
            return None;
        }
        let mut chars = self.remaining.chars();
        let c1 = chars.next()?;
        if is_tamil_base_char(c1)
            && !((c1 == '\u{0B95}' && self.remaining.starts_with("\u{0B95}\u{0BCD}\u{0BB7}"))
                || (c1 == '\u{0BB8}'
                    && self
                        .remaining
                        .starts_with("\u{0BB8}\u{0BCD}\u{0BB0}\u{0BC0}"))
                || (c1 == '\u{0BB6}'
                    && self
                        .remaining
                        .starts_with("\u{0BB6}\u{0BCD}\u{0BB0}\u{0BC0}")))
        {
            let c1_len = c1.len_utf8();
            match chars.next() {
                None => {
                    let unit = self.remaining;
                    self.remaining = "";
                    return Some(unit);
                }
                Some(c2) if c2.is_ascii() || is_tamil_base_char(c2) => {
                    let (unit, rest) = self.remaining.split_at(c1_len);
                    self.remaining = rest;
                    return Some(unit);
                }
                Some(c2) if is_tamil_mark_char(c2) => {
                    let end = c1_len + c2.len_utf8();
                    match chars.next() {
                        None => {
                            let unit = self.remaining;
                            self.remaining = "";
                            return Some(unit);
                        }
                        Some(c3) if c3.is_ascii() || is_tamil_base_char(c3) => {
                            let (unit, rest) = self.remaining.split_at(end);
                            self.remaining = rest;
                            return Some(unit);
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        let unit = Letters::new(self.remaining).next()?;
        self.remaining = &self.remaining[unit.len()..];
        Some(unit)
    }
}

#[inline]
pub fn fast_split_uyirmei_nfc(unit: &str) -> Option<(&'static str, &'static str)> {
    if let Some(rest) = unit.strip_prefix("\u{0B95}\u{0BCD}\u{0BB7}") {
        if rest.is_empty() {
            return Some((MEI_BY_IDX[23], VOWELS_BY_IDX[0]));
        }
        let mut chars = rest.chars();
        let sign = chars.next()?;
        if chars.next().is_some() {
            return None;
        }
        let v_idx = vowel_sign_idx(sign)?;
        return Some((MEI_BY_IDX[23], VOWELS_BY_IDX[v_idx]));
    }
    let mut chars = unit.chars();
    let base = chars.next()?;
    let c_idx = consonant_base_idx(base)?;
    match chars.next() {
        None => Some((MEI_BY_IDX[c_idx], VOWELS_BY_IDX[0])),
        Some(sign) => {
            if chars.next().is_some() {
                return None;
            }
            let v_idx = vowel_sign_idx(sign)?;
            Some((MEI_BY_IDX[c_idx], VOWELS_BY_IDX[v_idx]))
        }
    }
}

#[inline]
pub fn fast_compose_uyirmei_nfc(mei: &str, uyir: &str) -> Option<&'static str> {
    let u_idx = {
        let mut chars = uyir.chars();
        let ch = chars.next()?;
        if chars.next().is_some() {
            return None;
        }
        independent_uyir_idx(ch)?
    };
    let c_idx = if mei == "\u{0B95}\u{0BCD}\u{0BB7}\u{0BCD}" {
        23
    } else {
        let mut chars = mei.chars();
        let base = chars.next()?;
        if chars.next() != Some(PULLI) || chars.next().is_some() {
            return None;
        }
        consonant_base_idx(base)?
    };
    Some(UYIRMEI_TABLE[c_idx][u_idx])
}

#[inline]
pub fn fast_classify_quantity_nfc(unit: &str) -> LetterQuantity {
    if unit == "\u{0B83}" {
        return LetterQuantity::Aytham;
    }
    if unit == "\u{0B95}\u{0BCD}\u{0BB7}" {
        return LetterQuantity::Kuril;
    }
    if unit == "\u{0B95}\u{0BCD}\u{0BB7}\u{0BCD}" {
        return LetterQuantity::Mei;
    }
    if unit == "\u{0BB8}\u{0BCD}\u{0BB0}\u{0BC0}" || unit == "\u{0BB6}\u{0BCD}\u{0BB0}\u{0BC0}" {
        return LetterQuantity::Nedil;
    }
    if let Some(rest) = unit.strip_prefix("\u{0B95}\u{0BCD}\u{0BB7}") {
        let mut chars = rest.chars();
        if let (Some(sign), None) = (chars.next(), chars.next()) {
            if let Some(v_idx) = vowel_sign_idx(sign) {
                return if is_short_vowel_idx(v_idx) {
                    LetterQuantity::Kuril
                } else {
                    LetterQuantity::Nedil
                };
            }
        }
        return LetterQuantity::Other;
    }
    let mut chars = unit.chars();
    let Some(first) = chars.next() else {
        return LetterQuantity::Other;
    };
    match chars.next() {
        None => {
            if let Some(v_idx) = independent_uyir_idx(first) {
                return if is_short_vowel_idx(v_idx) {
                    LetterQuantity::Kuril
                } else {
                    LetterQuantity::Nedil
                };
            }
            if consonant_base_idx(first).is_some() {
                return LetterQuantity::Kuril;
            }
            LetterQuantity::Other
        }
        Some(second) => {
            if chars.next().is_some() || consonant_base_idx(first).is_none() {
                return LetterQuantity::Other;
            }
            if second == PULLI {
                return LetterQuantity::Mei;
            }
            if let Some(v_idx) = vowel_sign_idx(second) {
                return if is_short_vowel_idx(v_idx) {
                    LetterQuantity::Kuril
                } else {
                    LetterQuantity::Nedil
                };
            }
            LetterQuantity::Other
        }
    }
}

#[inline]
pub fn fast_is_kuril_nfc(unit: &str) -> bool {
    fast_classify_quantity_nfc(unit) == LetterQuantity::Kuril
}

#[inline]
pub fn fast_is_nedil_nfc(unit: &str) -> bool {
    fast_classify_quantity_nfc(unit) == LetterQuantity::Nedil
}

#[inline]
pub fn fast_is_mei_nfc(unit: &str) -> bool {
    fast_classify_quantity_nfc(unit) == LetterQuantity::Mei
}

#[inline]
pub fn fast_is_independent_uyir_nfc(unit: &str) -> bool {
    let mut chars = unit.chars();
    let Some(ch) = chars.next() else {
        return false;
    };
    chars.next().is_none() && independent_uyir_idx(ch).is_some()
}

#[inline]
pub fn fast_is_native_mei(mei: &str) -> bool {
    matches!(
        mei,
        "\u{0B95}\u{0BCD}"
            | "\u{0B99}\u{0BCD}"
            | "\u{0B9A}\u{0BCD}"
            | "\u{0B9E}\u{0BCD}"
            | "\u{0B9F}\u{0BCD}"
            | "\u{0BA3}\u{0BCD}"
            | "\u{0BA4}\u{0BCD}"
            | "\u{0BA8}\u{0BCD}"
            | "\u{0BAA}\u{0BCD}"
            | "\u{0BAE}\u{0BCD}"
            | "\u{0BAF}\u{0BCD}"
            | "\u{0BB0}\u{0BCD}"
            | "\u{0BB2}\u{0BCD}"
            | "\u{0BB5}\u{0BCD}"
            | "\u{0BB4}\u{0BCD}"
            | "\u{0BB3}\u{0BCD}"
            | "\u{0BB1}\u{0BCD}"
            | "\u{0BA9}\u{0BCD}"
    )
}

#[inline]
pub(crate) fn fast_is_vallinam_mei(mei: &str) -> bool {
    matches!(
        mei,
        "\u{0B95}\u{0BCD}"
            | "\u{0B9A}\u{0BCD}"
            | "\u{0B9F}\u{0BCD}"
            | "\u{0BA4}\u{0BCD}"
            | "\u{0BAA}\u{0BCD}"
            | "\u{0BB1}\u{0BCD}"
    )
}

#[inline]
pub(crate) fn fast_is_mellinam_mei(mei: &str) -> bool {
    matches!(
        mei,
        "\u{0B99}\u{0BCD}"
            | "\u{0B9E}\u{0BCD}"
            | "\u{0BA3}\u{0BCD}"
            | "\u{0BA8}\u{0BCD}"
            | "\u{0BAE}\u{0BCD}"
            | "\u{0BA9}\u{0BCD}"
    )
}

#[inline]
pub(crate) fn fast_is_idaiyinam_kurriyal_mei(mei: &str) -> bool {
    matches!(
        mei,
        "\u{0BAF}\u{0BCD}"
            | "\u{0BB0}\u{0BCD}"
            | "\u{0BB2}\u{0BCD}"
            | "\u{0BB4}\u{0BCD}"
            | "\u{0BB3}\u{0BCD}"
    )
}

#[inline]
pub fn fast_unit_vowel_nfc(unit: &str) -> Option<&'static str> {
    if unit == "\u{0BB8}\u{0BCD}\u{0BB0}\u{0BC0}" || unit == "\u{0BB6}\u{0BCD}\u{0BB0}\u{0BC0}" {
        return Some(VOWELS_BY_IDX[3]);
    }
    let mut chars = unit.chars();
    let first = chars.next()?;
    if chars.next().is_none() {
        if let Some(v_idx) = independent_uyir_idx(first) {
            return Some(VOWELS_BY_IDX[v_idx]);
        }
        if consonant_base_idx(first).is_some() {
            return Some(VOWELS_BY_IDX[0]);
        }
        return None;
    }
    if let Some((_, uyir)) = fast_split_uyirmei_nfc(unit) {
        return Some(uyir);
    }
    None
}

#[inline]
pub fn fast_unit_mei_nfc(unit: &str) -> Option<&'static str> {
    if unit.len() == 6 && unit.ends_with(PULLI) {
        let ch = unit.chars().next()?;
        let idx = consonant_base_idx(ch)?;
        if idx < 18 {
            return Some(MEI_BY_IDX[idx]);
        }
        return None;
    }
    let (mei, _) = fast_split_uyirmei_nfc(unit)?;
    fast_is_native_mei(mei).then_some(mei)
}

#[inline]
pub(crate) fn fast_first_unit_nfc(nfc: &str) -> Option<&str> {
    FastLetters::new(nfc).next()
}

#[inline]
pub fn fast_last_unit_nfc(nfc: &str) -> Option<&str> {
    if nfc.is_empty() {
        return None;
    }
    let last_ch = nfc.chars().next_back()?;
    let b = nfc.len();
    if is_tamil_base_char(last_ch) {
        let start = b - last_ch.len_utf8();
        if has_ordinary_prefix(&nfc[..start]) && !nfc.ends_with("\u{0B95}\u{0BCD}\u{0BB7}") {
            return Some(&nfc[start..]);
        }
    } else if is_tamil_mark_char(last_ch) {
        let mark_len = last_ch.len_utf8();
        if b > mark_len {
            let before_mark = &nfc[..b - mark_len];
            if let Some(prev_ch) = before_mark.chars().next_back() {
                let start = before_mark.len() - prev_ch.len_utf8();
                if is_tamil_base_char(prev_ch)
                    && has_ordinary_prefix(&nfc[..start])
                    && !before_mark.ends_with("\u{0B95}\u{0BCD}\u{0BB7}")
                    && !nfc.ends_with("\u{0BB8}\u{0BCD}\u{0BB0}\u{0BC0}")
                    && !nfc.ends_with("\u{0BB6}\u{0BCD}\u{0BB0}\u{0BC0}")
                {
                    return Some(&nfc[start..]);
                }
            }
        }
    }
    FastLetters::new(nfc).last()
}

#[inline]
fn has_ordinary_prefix(prefix: &str) -> bool {
    // UAX #29 Prepend characters can join to the following Tamil base.
    // Let the reference iterator decide the boundary after other scripts.
    prefix.chars().next_back().is_none_or(|previous| {
        previous.is_ascii() || is_tamil_base_char(previous) || is_tamil_mark_char(previous)
    })
}

#[inline]
pub fn fast_classify_ugaram_units(units: &[&str]) -> UgaramClass {
    let count = units.len();
    let Some(&last) = units.last() else {
        return UgaramClass::NonU;
    };
    if last == "\u{0B89}" {
        return UgaramClass::Mutriyalugaram;
    }
    let Some((last_mei, last_uyir)) = fast_split_uyirmei_nfc(last) else {
        return UgaramClass::NonU;
    };
    if last_uyir != "\u{0B89}" {
        return UgaramClass::NonU;
    }
    if !fast_is_vallinam_mei(last_mei) {
        return UgaramClass::Mutriyalugaram;
    }
    if count < 2 {
        return UgaramClass::Mutriyalugaram;
    }
    let prev = units[count - 2];
    if count == 2 && fast_is_kuril_nfc(prev) {
        return UgaramClass::Mutriyalugaram;
    }
    if prev == "\u{0B83}" {
        return UgaramClass::AythathThodar;
    }
    if fast_is_mei_nfc(prev) {
        if fast_is_vallinam_mei(prev) {
            return UgaramClass::Vanthodar;
        }
        if fast_is_mellinam_mei(prev) {
            return UgaramClass::Menthodar;
        }
        if fast_is_idaiyinam_kurriyal_mei(prev) {
            return UgaramClass::Idaithodar;
        }
        return UgaramClass::Mutriyalugaram;
    }
    if count == 2 && fast_is_nedil_nfc(prev) {
        return UgaramClass::NedilThodar;
    }
    if count >= 3 && (fast_is_kuril_nfc(prev) || fast_is_nedil_nfc(prev)) {
        return UgaramClass::UyirThodar;
    }
    UgaramClass::Mutriyalugaram
}

#[inline]
pub fn fast_classify_ugaram_nfc(nfc: &str) -> UgaramClass {
    let mut prev2: Option<&str> = None;
    let mut prev1: Option<&str> = None;
    let mut count = 0usize;
    for u in FastLetters::new(nfc) {
        prev2 = prev1;
        prev1 = Some(u);
        count += 1;
    }
    let Some(last) = prev1 else {
        return UgaramClass::NonU;
    };
    if last == "\u{0B89}" {
        return UgaramClass::Mutriyalugaram;
    }
    let Some((last_mei, last_uyir)) = fast_split_uyirmei_nfc(last) else {
        return UgaramClass::NonU;
    };
    if last_uyir != "\u{0B89}" {
        return UgaramClass::NonU;
    }
    if !fast_is_vallinam_mei(last_mei) {
        return UgaramClass::Mutriyalugaram;
    }
    if count < 2 {
        return UgaramClass::Mutriyalugaram;
    }
    let prev = prev2.expect("count >= 2");
    if count == 2 && fast_is_kuril_nfc(prev) {
        return UgaramClass::Mutriyalugaram;
    }
    if prev == "\u{0B83}" {
        return UgaramClass::AythathThodar;
    }
    if fast_is_mei_nfc(prev) {
        if fast_is_vallinam_mei(prev) {
            return UgaramClass::Vanthodar;
        }
        if fast_is_mellinam_mei(prev) {
            return UgaramClass::Menthodar;
        }
        if fast_is_idaiyinam_kurriyal_mei(prev) {
            return UgaramClass::Idaithodar;
        }
        return UgaramClass::Mutriyalugaram;
    }
    if count == 2 && fast_is_nedil_nfc(prev) {
        return UgaramClass::NedilThodar;
    }
    if count >= 3 && (fast_is_kuril_nfc(prev) || fast_is_nedil_nfc(prev)) {
        return UgaramClass::UyirThodar;
    }
    UgaramClass::Mutriyalugaram
}

#[inline]
pub fn fast_is_thanikkuril_otru_nfc(nfc: &str) -> bool {
    let mut it = FastLetters::new(nfc);
    let (Some(u0), Some(u1), None) = (it.next(), it.next(), it.next()) else {
        return false;
    };
    fast_is_kuril_nfc(u0) && fast_is_mei_nfc(u1) && fast_is_native_mei(u1)
}
