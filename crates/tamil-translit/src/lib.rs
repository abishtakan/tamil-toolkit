//! Bidirectional Tamil orthographic romanization (ISO 15919, Madras Lexicon, ITRANS,
//! Harvard-Kyoto) and deterministic offline input (Tamil99, Anjal phonetic,
//! Suratha Bamini, rule-based Phonetic/Tanglish v1). ISO 15919 and ITRANS round-trip any
//! Tamil letter sequence; the other two merge some adjacent letters.
//! See `docs/specs/translit-v0.1.md` for the normative contract.
#![forbid(unsafe_code)]

use tamil_core::normalize_nfc;

pub(crate) struct VowelEntry {
    pub(crate) independent: char,
    pub(crate) dependent: Option<char>,
    pub(crate) iso_15919: &'static str,
    pub(crate) madras_lexicon: &'static str,
    pub(crate) itrans: &'static str,
    pub(crate) harvard_kyoto: &'static str,
    pub(crate) phonetic: &'static str,
}

pub(crate) struct ConsonantEntry {
    pub(crate) tamil: char,
    pub(crate) iso_15919: &'static str,
    pub(crate) madras_lexicon: &'static str,
    pub(crate) itrans: &'static str,
    pub(crate) harvard_kyoto: &'static str,
    pub(crate) phonetic: &'static str,
}

mod tables {
    use super::{ConsonantEntry, VowelEntry};
    include!(concat!(env!("OUT_DIR"), "/translit_tables.rs"));
}

pub use tables::PROFILE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Iso15919,
    MadrasLexicon,
    Itrans,
    HarvardKyoto,
    Tamil99,
    AnjalPhonetic,
    SurathaBamini,
    PhoneticV1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    ToTamil,
    ToLatin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchemeInfo {
    pub id: &'static str,
    pub category: &'static str,
    pub bidirectional: bool,
}

pub const SCHEMES: &[SchemeInfo] = &[
    SchemeInfo {
        id: "iso-15919",
        category: "scholarly",
        bidirectional: true,
    },
    SchemeInfo {
        id: "madras-lexicon",
        category: "scholarly",
        bidirectional: true,
    },
    SchemeInfo {
        id: "itrans",
        category: "scholarly",
        bidirectional: true,
    },
    SchemeInfo {
        id: "harvard-kyoto",
        category: "scholarly",
        bidirectional: true,
    },
    SchemeInfo {
        id: "tamil99",
        category: "keyboard",
        bidirectional: false,
    },
    SchemeInfo {
        id: "anjal-phonetic",
        category: "phonetic",
        bidirectional: false,
    },
    SchemeInfo {
        id: "suratha-bamini",
        category: "keyboard",
        bidirectional: false,
    },
    SchemeInfo {
        id: "phonetic-v1",
        category: "phonetic",
        bidirectional: true,
    },
];

impl Scheme {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "iso-15919" => Ok(Self::Iso15919),
            "madras-lexicon" => Ok(Self::MadrasLexicon),
            "itrans" => Ok(Self::Itrans),
            "harvard-kyoto" => Ok(Self::HarvardKyoto),
            "tamil99" => Ok(Self::Tamil99),
            "anjal-phonetic" => Ok(Self::AnjalPhonetic),
            "suratha-bamini" => Ok(Self::SurathaBamini),
            "phonetic-v1" => Ok(Self::PhoneticV1),
            _ => Err("unsupported transliteration scheme".into()),
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Iso15919 => "iso-15919",
            Self::MadrasLexicon => "madras-lexicon",
            Self::Itrans => "itrans",
            Self::HarvardKyoto => "harvard-kyoto",
            Self::Tamil99 => "tamil99",
            Self::AnjalPhonetic => "anjal-phonetic",
            Self::SurathaBamini => "suratha-bamini",
            Self::PhoneticV1 => "phonetic-v1",
        }
    }

    fn vowel_token(self, v: &VowelEntry) -> &'static str {
        match self {
            Self::Iso15919 => v.iso_15919,
            Self::MadrasLexicon => v.madras_lexicon,
            Self::Itrans => v.itrans,
            Self::HarvardKyoto => v.harvard_kyoto,
            Self::PhoneticV1 => v.phonetic,
            _ => "",
        }
    }

    fn consonant_token(self, c: &ConsonantEntry) -> &'static str {
        match self {
            Self::Iso15919 => c.iso_15919,
            Self::MadrasLexicon => c.madras_lexicon,
            Self::Itrans => c.itrans,
            Self::HarvardKyoto => c.harvard_kyoto,
            Self::PhoneticV1 => c.phonetic,
            _ => "",
        }
    }

    fn aytham_token(self) -> &'static str {
        match self {
            Self::Iso15919 => tables::AYTHAM_ISO,
            Self::MadrasLexicon => tables::AYTHAM_MTL,
            Self::Itrans => tables::AYTHAM_ITRANS,
            Self::HarvardKyoto => tables::AYTHAM_HK,
            Self::PhoneticV1 => tables::AYTHAM_PHONETIC,
            _ => "",
        }
    }

    /// The scheme's own mark for keeping two adjacent letters from reading as one.
    fn separator(self) -> Option<char> {
        match self {
            Self::Iso15919 => Some(tables::SEPARATOR_ISO),
            Self::Itrans => Some(tables::SEPARATOR_ITRANS),
            _ => None,
        }
    }

    /// Whether `next` written straight after `prev` would read as part of the same letter.
    fn merges(self, prev: LatinUnit, next: LatinUnit) -> bool {
        let extends = |token: &str, start: &str, rest: &str| {
            token
                .strip_prefix(start)
                .is_some_and(|tail| !tail.is_empty() && rest.starts_with(tail))
        };
        match (prev, next) {
            (LatinUnit::Consonant(_), LatinUnit::Vowel(_)) => true,
            (LatinUnit::Vowel(_), LatinUnit::Consonant(_)) => false,
            (LatinUnit::Vowel(a), LatinUnit::Vowel(b)) => tables::VOWELS
                .iter()
                .any(|v| extends(self.vowel_token(v), a, b)),
            (LatinUnit::Consonant(a), LatinUnit::Consonant(b)) => tables::CONSONANTS
                .iter()
                .any(|c| extends(self.consonant_token(c), a, b)),
        }
    }
}

/// A romanized token next to a letter boundary: a vowel, or a consonant with no vowel.
#[derive(Clone, Copy)]
enum LatinUnit {
    Vowel(&'static str),
    Consonant(&'static str),
}

impl Direction {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "to_tamil" => Ok(Self::ToTamil),
            "to_latin" => Ok(Self::ToLatin),
            _ => Err("unsupported transliteration direction".into()),
        }
    }
}

pub const DEFAULT_SUGGEST_LIMIT: usize = 5;
pub const MAX_SUGGEST_LIMIT: usize = 10;

/// Transliterate text between Tamil Unicode and a scholarly/keyboard/phonetic scheme.
pub fn transliterate(text: &str, scheme: Scheme, direction: Direction) -> Result<String, String> {
    match direction {
        Direction::ToLatin => match scheme {
            Scheme::Iso15919
            | Scheme::MadrasLexicon
            | Scheme::Itrans
            | Scheme::HarvardKyoto
            | Scheme::PhoneticV1 => Ok(tamil_to_latin(text, scheme)),
            Scheme::Tamil99 | Scheme::AnjalPhonetic | Scheme::SurathaBamini => {
                Err("reverse transliteration is not supported for keyboard layout".into())
            }
        },
        Direction::ToTamil => match scheme {
            Scheme::Iso15919 | Scheme::MadrasLexicon | Scheme::Itrans | Scheme::HarvardKyoto => {
                Ok(scholarly_latin_to_tamil(text, scheme))
            }
            Scheme::Tamil99 => Ok(tamil99_to_tamil(text)),
            Scheme::AnjalPhonetic => Ok(phonetic_scheme_to_tamil(text, &ANJAL_TABLE)),
            Scheme::SurathaBamini => Ok(suratha_bamini_to_tamil(text)),
            Scheme::PhoneticV1 => Ok(phonetic_scheme_to_tamil(text, &PHONETIC_V1_TABLE)),
        },
    }
}

/// Generate primary Tamil transliteration plus phonotactically valid Mayangoli alternatives.
pub fn transliterate_suggest(
    text: &str,
    scheme: Scheme,
    limit: usize,
) -> Result<Vec<String>, String> {
    if limit == 0 {
        return Err("expected a positive integer limit".into());
    }
    let max_items = limit.min(MAX_SUGGEST_LIMIT);
    let primary = transliterate(text, scheme, Direction::ToTamil)?;
    if primary.trim().is_empty() {
        return Ok(Vec::new());
    }
    if matches!(scheme, Scheme::PhoneticV1 | Scheme::AnjalPhonetic)
        || text.chars().any(|c| ('\u{0B80}'..='\u{0BFF}').contains(&c))
    {
        Ok(mayangoli_variants(&primary, max_items))
    } else {
        Ok(vec![primary])
    }
}

fn find_vowel_by_ind(ch: char) -> Option<&'static VowelEntry> {
    tables::VOWELS.iter().find(|v| v.independent == ch)
}

fn find_vowel_by_dep(ch: char) -> Option<&'static VowelEntry> {
    tables::VOWELS.iter().find(|v| v.dependent == Some(ch))
}

fn find_consonant(ch: char) -> Option<&'static ConsonantEntry> {
    tables::CONSONANTS.iter().find(|c| c.tamil == ch)
}

/// Separate `next` from the previous letter when the two would read as one.
///
/// Literal separators already between them would be taken for that mark, so they need one
/// more in front as well.
fn separate(out: &mut String, prev: Option<(LatinUnit, usize)>, next: LatinUnit, scheme: Scheme) {
    if let (Some(separator), Some((prev, end))) = (scheme.separator(), prev) {
        if scheme.merges(prev, next) && out[end..].chars().all(|c| c == separator) {
            out.push(separator);
        }
    }
}

fn tamil_to_latin(text: &str, scheme: Scheme) -> String {
    let normalized = normalize_nfc(text);
    let chars: Vec<char> = normalized.chars().collect();
    let mut out = String::with_capacity(normalized.len());
    let mut i = 0;
    let mut at_word_start = true;
    // The last romanized letter's final unit and where it ends in `out`.
    let mut prev: Option<(LatinUnit, usize)> = None;
    while i < chars.len() {
        let ch = chars[i];
        if let Some(cons) = find_consonant(ch) {
            let token = if scheme == Scheme::PhoneticV1
                && ch == '\u{0BA8}'
                && (at_word_start
                    || (chars.get(i + 1) == Some(&tables::PULLI)
                        && chars.get(i + 2) == Some(&'\u{0BA4}')))
            {
                "n"
            } else {
                scheme.consonant_token(cons)
            };
            separate(&mut out, prev, LatinUnit::Consonant(token), scheme);
            out.push_str(token);
            i += 1;
            at_word_start = false;
            let next = chars.get(i).copied();
            let unit = if next == Some(tables::PULLI) {
                i += 1;
                LatinUnit::Consonant(token)
            } else if let Some(v) = next.and_then(find_vowel_by_dep) {
                i += 1;
                LatinUnit::Vowel(scheme.vowel_token(v))
            } else {
                LatinUnit::Vowel("a")
            };
            if let LatinUnit::Vowel(vowel) = unit {
                out.push_str(vowel);
            }
            prev = Some((unit, out.len()));
        } else if let Some(v) = find_vowel_by_ind(ch) {
            let unit = LatinUnit::Vowel(scheme.vowel_token(v));
            separate(&mut out, prev, unit, scheme);
            out.push_str(scheme.vowel_token(v));
            prev = Some((unit, out.len()));
            i += 1;
            at_word_start = false;
        } else if ch == tables::AYTHAM {
            out.push_str(scheme.aytham_token());
            prev = None;
            i += 1;
            at_word_start = false;
        } else {
            out.push(ch);
            i += 1;
            at_word_start = !ch.is_alphabetic();
        }
    }
    out
}

fn match_longest_vowel(tail: &str, scheme: Scheme) -> Option<(usize, &'static VowelEntry)> {
    let mut best: Option<(usize, &'static VowelEntry)> = None;
    for v in tables::VOWELS {
        let tok = scheme.vowel_token(v);
        if !tok.is_empty() && tail.starts_with(tok) && best.is_none_or(|(len, _)| tok.len() > len) {
            best = Some((tok.len(), v));
        }
    }
    best
}

fn match_longest_consonant(tail: &str, scheme: Scheme) -> Option<(usize, &'static ConsonantEntry)> {
    let mut best: Option<(usize, &'static ConsonantEntry)> = None;
    for c in tables::CONSONANTS {
        let tok = scheme.consonant_token(c);
        if !tok.is_empty() && tail.starts_with(tok) && best.is_none_or(|(len, _)| tok.len() > len) {
            best = Some((tok.len(), c));
        }
    }
    best
}

/// The vowel or consonant token that starts `tail`.
fn leading_unit(tail: &str, scheme: Scheme) -> Option<LatinUnit> {
    let vowel = match_longest_vowel(tail, scheme);
    match match_longest_consonant(tail, scheme) {
        Some((len, cons)) if vowel.is_none_or(|(vowel_len, _)| len >= vowel_len) => {
            Some(LatinUnit::Consonant(scheme.consonant_token(cons)))
        }
        _ => vowel.map(|(_, v)| LatinUnit::Vowel(scheme.vowel_token(v))),
    }
}

fn scholarly_latin_to_tamil(text: &str, scheme: Scheme) -> String {
    let normalized = normalize_nfc(text);
    let mut out = String::with_capacity(normalized.len() * 2);
    let mut i = 0;
    let bytes = normalized.as_bytes();
    // The unit that ends exactly at `i`, if any.
    let mut prev: Option<LatinUnit> = None;
    while i < bytes.len() {
        let tail = &normalized[i..];
        if let (Some(separator), Some(unit)) = (scheme.separator(), prev.take()) {
            let rest = tail.trim_start_matches(separator);
            if rest.len() < tail.len() {
                let mut literal = &tail[..tail.len() - rest.len()];
                if leading_unit(rest, scheme).is_some_and(|next| scheme.merges(unit, next)) {
                    literal = &literal[separator.len_utf8()..];
                }
                out.push_str(literal);
                i += tail.len() - rest.len();
                continue;
            }
        }
        let ay_tok = scheme.aytham_token();
        let cons_match = match_longest_consonant(tail, scheme);
        let vowel_match = match_longest_vowel(tail, scheme);

        // Choose longest match among consonant, vowel, and aytham.
        let best_cons_len = cons_match.map_or(0, |(l, _)| l);
        let best_vowel_len = vowel_match.map_or(0, |(l, _)| l);
        let best_ay_len = if !ay_tok.is_empty() && tail.starts_with(ay_tok) {
            ay_tok.len()
        } else {
            0
        };

        if best_cons_len > 0 && best_cons_len >= best_vowel_len && best_cons_len >= best_ay_len {
            let (clen, cons) = cons_match.unwrap();
            out.push(cons.tamil);
            i += clen;
            if let Some((vlen, v)) = match_longest_vowel(&normalized[i..], scheme) {
                if let Some(dep) = v.dependent {
                    out.push(dep);
                }
                i += vlen;
                prev = Some(LatinUnit::Vowel(scheme.vowel_token(v)));
            } else {
                out.push(tables::PULLI);
                prev = Some(LatinUnit::Consonant(scheme.consonant_token(cons)));
            }
        } else if best_vowel_len > 0 && best_vowel_len >= best_ay_len {
            let (vlen, v) = vowel_match.unwrap();
            out.push(v.independent);
            i += vlen;
            prev = Some(LatinUnit::Vowel(scheme.vowel_token(v)));
        } else if best_ay_len > 0 {
            out.push(tables::AYTHAM);
            i += best_ay_len;
        } else {
            let ch = tail.chars().next().expect("non-empty tail");
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    normalize_nfc(&out)
}

fn tamil99_to_tamil(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    // The consonant symbol just typed, and whether the next stroke may add its pulli
    // automatically. Rules 5 and 7 rest that feature for one stroke after each use.
    let mut prev_cons: Option<(&str, bool)> = None;
    for ch in text.chars() {
        if let Some(&(_, cons)) = tables::T99_CONSONANTS.iter().find(|&&(k, _)| k == ch) {
            let auto_pulli = prev_cons.is_some_and(|(prev, ready)| {
                ready && (prev == cons || tables::T99_HOMORGANIC.contains(&(prev, cons)))
            });
            if auto_pulli {
                out.push(tables::PULLI);
            }
            out.push_str(cons);
            prev_cons = Some((cons, !auto_pulli));
            continue;
        }
        let after_cons = prev_cons.take().is_some();
        if ch == tables::T99_PULLI_KEY {
            out.push(tables::PULLI);
        } else if ch == tables::T99_AYTHAM_KEY {
            out.push(tables::AYTHAM);
        } else if let Some(&(_, special)) = tables::T99_SPECIAL.iter().find(|&&(k, _)| k == ch) {
            out.push_str(special);
        } else if let Some(&(_, ind, dep)) = tables::T99_VOWELS.iter().find(|&&(k, _, _)| k == ch) {
            // Rule 6: 'a' after a consonant symbol only delinks it, so it adds no sign.
            if after_cons {
                out.extend(dep);
            } else {
                out.push(ind);
            }
        } else {
            out.push(ch);
        }
    }
    normalize_nfc(&out)
}

fn suratha_bamini_to_tamil(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let fixed_at = |index: usize| {
        tables::SB_FIXED
            .iter()
            .find(|(keys, _)| chars[index.min(chars.len())..].starts_with(keys))
    };
    // 'h' is the AA sign unless a fixed pair makes it RA.
    let aa_at =
        |index: usize| chars.get(index) == Some(&tables::SB_POST_AA) && fixed_at(index).is_none();
    // 's' is the AU length mark unless it carries a sign of its own, which makes it LLA.
    let au_at = |index: usize| {
        chars.get(index) == Some(&tables::SB_POST_AU)
            && !matches!(
                chars.get(index + 1),
                Some(
                    &tables::SB_PULLI_KEY
                        | &tables::SB_POST_AA
                        | &tables::SB_POST_I
                        | &tables::SB_POST_II
                )
            )
    };
    let mut out = String::with_capacity(text.len() * 2);
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        // Handle pre-base visual vowel modifiers: n (ெ), N (ே), i (ை)
        if ch == tables::SB_PRE_E || ch == tables::SB_PRE_EE || ch == tables::SB_PRE_AI {
            if let Some(&next) = chars.get(i + 1) {
                if let Some(&(_, cons)) = tables::SB_CONSONANTS.iter().find(|&&(k, _)| k == next) {
                    out.push(cons);
                    i += 2;
                    if ch == tables::SB_PRE_E {
                        if chars.get(i) == Some(&tables::SB_POST_AA) {
                            out.push('\u{0BCA}');
                            i += 1;
                        } else if au_at(i) {
                            out.push('\u{0BCC}');
                            i += 1;
                        } else {
                            out.push('\u{0BC6}');
                        }
                    } else if ch == tables::SB_PRE_EE {
                        if chars.get(i) == Some(&tables::SB_POST_AA) {
                            out.push('\u{0BCB}');
                            i += 1;
                        } else {
                            out.push('\u{0BC7}');
                        }
                    } else {
                        out.push('\u{0BC8}');
                    }
                    continue;
                }
            }
        }
        if let Some(&(keys, tamil)) = fixed_at(i) {
            out.push_str(tamil);
            i += keys.len();
            continue;
        }
        if let Some(&(_, cons)) = tables::SB_CONSONANTS.iter().find(|&&(k, _)| k == ch) {
            out.push(cons);
            i += 1;
            if let Some(&post) = chars.get(i) {
                if post == tables::SB_PULLI_KEY {
                    out.push(tables::PULLI);
                    i += 1;
                } else if aa_at(i) {
                    out.push('\u{0BBE}');
                    i += 1;
                } else if post == tables::SB_POST_I {
                    out.push('\u{0BBF}');
                    i += 1;
                } else if post == tables::SB_POST_II {
                    out.push('\u{0BC0}');
                    i += 1;
                }
            }
            continue;
        }
        if let Some(&(_, pre_u)) = tables::SB_PRECOMPOSED_U.iter().find(|&&(k, _)| k == ch) {
            out.push_str(pre_u);
            i += 1;
            if chars
                .get(i)
                .is_some_and(|k| tables::SB_UU_SUFFIXES.contains(k))
                && fixed_at(i).is_none()
            {
                out.pop();
                out.push('\u{0BC2}');
                i += 1;
            }
            continue;
        }
        if let Some(&(_, v)) = tables::SB_VOWELS.iter().find(|&&(k, _)| k == ch) {
            i += 1;
            if v == '\u{0B92}' && au_at(i) {
                out.push('\u{0B94}');
                i += 1;
            } else {
                out.push(v);
            }
            continue;
        }
        out.push(ch);
        i += 1;
    }
    normalize_nfc(&out)
}

struct PhoneticTable {
    sri_tokens: &'static [&'static str],
    aytham_keys: &'static [char],
    initial_n: &'static str,
    medial_n: &'static str,
    contextual_clusters: &'static [(&'static str, &'static str)],
    vowels: &'static [(&'static str, char, Option<char>)],
    consonants: &'static [(&'static str, &'static str)],
}

const ANJAL_TABLE: PhoneticTable = PhoneticTable {
    sri_tokens: tables::ANJAL_SRI_TOKENS,
    aytham_keys: tables::ANJAL_AYTHAM_KEYS,
    initial_n: tables::ANJAL_INITIAL_N,
    medial_n: tables::ANJAL_MEDIAL_N,
    contextual_clusters: tables::ANJAL_CONTEXTUAL_CLUSTERS,
    vowels: tables::ANJAL_VOWELS,
    consonants: tables::ANJAL_CONSONANTS,
};

const PHONETIC_V1_TABLE: PhoneticTable = PhoneticTable {
    sri_tokens: tables::PHONETIC_V1_SRI_TOKENS,
    aytham_keys: tables::PHONETIC_V1_AYTHAM_KEYS,
    initial_n: tables::PHONETIC_V1_INITIAL_N,
    medial_n: tables::PHONETIC_V1_MEDIAL_N,
    contextual_clusters: tables::PHONETIC_V1_CONTEXTUAL_CLUSTERS,
    vowels: tables::PHONETIC_V1_VOWELS,
    consonants: tables::PHONETIC_V1_CONSONANTS,
};

/// Rule-based deterministic Anjal / Phonetic v1 Roman-to-Tamil input.
fn phonetic_scheme_to_tamil(text: &str, cfg: &PhoneticTable) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    let mut i = 0;
    let bytes = text.as_bytes();
    let mut at_word_start = true;
    while i < bytes.len() {
        let tail = &text[i..];
        if let Some(&tok) = cfg.sri_tokens.iter().find(|&&tok| tail.starts_with(tok)) {
            out.push_str(tables::SRI);
            i += tok.len();
            at_word_start = false;
            continue;
        }
        if let Some(&k) = cfg.aytham_keys.iter().find(|&&k| tail.starts_with(k)) {
            out.push(tables::AYTHAM);
            i += k.len_utf8();
            at_word_start = false;
            continue;
        }
        // Contextual clusters (e.g. medial ng/nj followed by a vowel -> ங்க/ஞ்ச)
        let contextual_match =
            if !at_word_start && !tail.starts_with("ngg") && !tail.starts_with("njj") {
                cfg.contextual_clusters
                    .iter()
                    .find(|&&(pat, _)| {
                        tail.starts_with(pat)
                            && cfg
                                .vowels
                                .iter()
                                .any(|&(vpat, _, _)| tail[pat.len()..].starts_with(vpat))
                    })
                    .map(|&(pat, tam)| (pat.len(), tam))
            } else {
                None
            };

        let matched_cons: Option<(usize, &str)> = if contextual_match.is_some() {
            contextual_match
        } else if let Some(&(pat, tam)) = cfg.consonants.iter().find(|&&(p, _)| tail.starts_with(p))
        {
            Some((pat.len(), tam))
        } else if tail.starts_with('n') {
            Some((
                1,
                if at_word_start {
                    cfg.initial_n
                } else {
                    cfg.medial_n
                },
            ))
        } else {
            None
        };

        if let Some((clen, tam)) = matched_cons {
            out.push_str(tam);
            i += clen;
            at_word_start = false;
            if let Some(&(vpat, _, dep)) = cfg
                .vowels
                .iter()
                .find(|&&(p, _, _)| text[i..].starts_with(p))
            {
                if let Some(sign) = dep {
                    out.push(sign);
                }
                i += vpat.len();
            } else {
                out.push(tables::PULLI);
            }
            continue;
        }
        if let Some(&(vpat, ind, _)) = cfg.vowels.iter().find(|&&(p, _, _)| tail.starts_with(p)) {
            out.push(ind);
            i += vpat.len();
            at_word_start = false;
            continue;
        }
        let ch = tail.chars().next().expect("non-empty tail");
        out.push(ch);
        i += ch.len_utf8();
        at_word_start = !ch.is_alphabetic();
    }
    normalize_nfc(&out)
}

fn is_tamil_word_char(ch: char) -> bool {
    matches!(ch, '\u{0B82}'..='\u{0BCD}' | '\u{0BD7}') || ch.is_alphabetic()
}

enum MayangoliSegment {
    Fixed(String),
    Variable(&'static [&'static str]),
}

fn push_fixed_str(segments: &mut Vec<MayangoliSegment>, text: &str) {
    if let Some(MayangoliSegment::Fixed(existing)) = segments.last_mut() {
        existing.push_str(text);
    } else {
        segments.push(MayangoliSegment::Fixed(text.to_owned()));
    }
}

fn push_fixed_char(segments: &mut Vec<MayangoliSegment>, ch: char) {
    if let Some(MayangoliSegment::Fixed(existing)) = segments.last_mut() {
        existing.push(ch);
    } else {
        segments.push(MayangoliSegment::Fixed(ch.to_string()));
    }
}

fn render_segments(segments: &[MayangoliSegment], choices: &[usize]) -> String {
    let mut rendered = String::new();
    for (idx, seg) in segments.iter().enumerate() {
        match seg {
            MayangoliSegment::Fixed(text) => rendered.push_str(text),
            MayangoliSegment::Variable(opts) => rendered.push_str(opts[choices[idx]]),
        }
    }
    normalize_nfc(&rendered)
}

fn push_unique_candidate(out: &mut Vec<String>, candidate: String, limit: usize) {
    if out.len() < limit && !out.contains(&candidate) {
        out.push(candidate);
    }
}

fn emit_sub_combinations(
    segments: &[MayangoliSegment],
    active_vars: &[usize],
    pos: usize,
    subs_left: usize,
    choices: &mut [usize],
    out: &mut Vec<String>,
    limit: usize,
) {
    if out.len() >= limit {
        return;
    }
    if subs_left == 0 {
        push_unique_candidate(out, render_segments(segments, choices), limit);
        return;
    }
    if pos + subs_left > active_vars.len() {
        return;
    }
    let seg_idx = active_vars[pos];
    if let MayangoliSegment::Variable(opts) = segments[seg_idx] {
        for choice in 1..opts.len() {
            choices[seg_idx] = choice;
            emit_sub_combinations(
                segments,
                active_vars,
                pos + 1,
                subs_left - 1,
                choices,
                out,
                limit,
            );
            if out.len() >= limit {
                choices[seg_idx] = 0;
                return;
            }
        }
        choices[seg_idx] = 0;
    }
    emit_sub_combinations(
        segments,
        active_vars,
        pos + 1,
        subs_left,
        choices,
        out,
        limit,
    );
}

fn mayangoli_variants(tamil_text: &str, limit: usize) -> Vec<String> {
    let normalized = normalize_nfc(tamil_text);
    let chars: Vec<char> = normalized.chars().collect();
    let mut segments: Vec<MayangoliSegment> = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        let at_word_start = i == 0 || !is_tamil_word_char(chars[i - 1]);

        if i + 2 < chars.len() && chars[i + 1] == tables::PULLI {
            let next = chars[i + 2];
            match (ch, next) {
                ('\u{0BA8}', '\u{0BA4}')
                | ('\u{0BA3}', '\u{0B9F}')
                | ('\u{0BA9}', '\u{0BB1}')
                | ('\u{0BB1}', '\u{0BB1}') => {
                    let cluster: String = chars[i..i + 3].iter().collect();
                    push_fixed_str(&mut segments, &cluster);
                    i += 3;
                    continue;
                }
                ('\u{0BA9}', '\u{0BA9}') if !at_word_start => {
                    segments.push(MayangoliSegment::Variable(&[
                        "\u{0BA9}\u{0BCD}\u{0BA9}",
                        "\u{0BA3}\u{0BCD}\u{0BA3}",
                    ]));
                    i += 3;
                    continue;
                }
                ('\u{0BA3}', '\u{0BA3}') if !at_word_start => {
                    segments.push(MayangoliSegment::Variable(&[
                        "\u{0BA3}\u{0BCD}\u{0BA3}",
                        "\u{0BA9}\u{0BCD}\u{0BA9}",
                    ]));
                    i += 3;
                    continue;
                }
                ('\u{0BB2}', '\u{0BB2}') if !at_word_start => {
                    segments.push(MayangoliSegment::Variable(&[
                        "\u{0BB2}\u{0BCD}\u{0BB2}",
                        "\u{0BB3}\u{0BCD}\u{0BB3}",
                    ]));
                    i += 3;
                    continue;
                }
                ('\u{0BB3}', '\u{0BB3}') if !at_word_start => {
                    segments.push(MayangoliSegment::Variable(&[
                        "\u{0BB3}\u{0BCD}\u{0BB3}",
                        "\u{0BB2}\u{0BCD}\u{0BB2}",
                    ]));
                    i += 3;
                    continue;
                }
                _ => {}
            }
        }

        if !at_word_start {
            match ch {
                '\u{0BA9}' => {
                    segments.push(MayangoliSegment::Variable(&["\u{0BA9}", "\u{0BA3}"]));
                    i += 1;
                    continue;
                }
                '\u{0BA3}' => {
                    segments.push(MayangoliSegment::Variable(&["\u{0BA3}", "\u{0BA9}"]));
                    i += 1;
                    continue;
                }
                '\u{0BB2}' => {
                    if chars.get(i + 1) == Some(&tables::PULLI) {
                        segments.push(MayangoliSegment::Variable(&[
                            "\u{0BB2}", "\u{0BB3}", "\u{0BB4}",
                        ]));
                    } else {
                        segments.push(MayangoliSegment::Variable(&[
                            "\u{0BB2}", "\u{0BB4}", "\u{0BB3}",
                        ]));
                    }
                    i += 1;
                    continue;
                }
                '\u{0BB4}' => {
                    segments.push(MayangoliSegment::Variable(&[
                        "\u{0BB4}", "\u{0BB2}", "\u{0BB3}",
                    ]));
                    i += 1;
                    continue;
                }
                '\u{0BB3}' => {
                    segments.push(MayangoliSegment::Variable(&[
                        "\u{0BB3}", "\u{0BB2}", "\u{0BB4}",
                    ]));
                    i += 1;
                    continue;
                }
                '\u{0BB0}' if chars.get(i + 1) != Some(&tables::PULLI) => {
                    segments.push(MayangoliSegment::Variable(&["\u{0BB0}", "\u{0BB1}"]));
                    i += 1;
                    continue;
                }
                '\u{0BB1}' if chars.get(i + 1) != Some(&tables::PULLI) => {
                    segments.push(MayangoliSegment::Variable(&["\u{0BB1}", "\u{0BB0}"]));
                    i += 1;
                    continue;
                }
                _ => {}
            }
        }

        push_fixed_char(&mut segments, ch);
        i += 1;
    }

    let var_indices: Vec<usize> = segments
        .iter()
        .enumerate()
        .filter_map(|(idx, seg)| matches!(seg, MayangoliSegment::Variable(_)).then_some(idx))
        .collect();

    let mut choices = vec![0usize; segments.len()];
    let mut out = Vec::with_capacity(limit);
    push_unique_candidate(&mut out, render_segments(&segments, &choices), limit);
    if var_indices.is_empty() || out.len() >= limit {
        return out;
    }

    let active_vars = &var_indices[..var_indices.len().min(4)];

    // Distance 1: breadth-first across choice tiers (first alt per slot, then second alt per slot)
    for choice_tier in 1..=2usize {
        for &seg_idx in active_vars {
            if let MayangoliSegment::Variable(opts) = segments[seg_idx] {
                if choice_tier < opts.len() {
                    choices[seg_idx] = choice_tier;
                    push_unique_candidate(&mut out, render_segments(&segments, &choices), limit);
                    choices[seg_idx] = 0;
                    if out.len() >= limit {
                        return out;
                    }
                }
            }
        }
    }

    // Distance >= 2: multi-slot combinations up to active slot count
    for dist in 2..=active_vars.len() {
        emit_sub_combinations(
            &segments,
            active_vars,
            0,
            dist,
            &mut choices,
            &mut out,
            limit,
        );
        if out.len() >= limit {
            break;
        }
    }

    out
}

/// Runs the README examples as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn mayangoli_suggestions_respect_phonotactics() {
        assert_eq!(
            transliterate_suggest("vanakkam", Scheme::PhoneticV1, 5).unwrap(),
            vec!["வனக்கம்", "வணக்கம்"]
        );
        assert_eq!(
            transliterate_suggest("malai", Scheme::PhoneticV1, 5).unwrap(),
            vec!["மலை", "மழை", "மளை"]
        );
        assert_eq!(
            transliterate_suggest("manam", Scheme::PhoneticV1, 5).unwrap(),
            vec!["மனம்", "மணம்"]
        );
        assert_eq!(
            transliterate_suggest("karai", Scheme::PhoneticV1, 5).unwrap(),
            vec!["கரை", "கறை"]
        );
        assert_eq!(
            transliterate_suggest("palli", Scheme::PhoneticV1, 5).unwrap(),
            vec!["பல்லி", "பள்ளி"]
        );
        assert_eq!(
            transliterate_suggest("anna", Scheme::PhoneticV1, 5).unwrap(),
            vec!["அன்ன", "அண்ண"]
        );
        assert_eq!(
            transliterate_suggest("thamil", Scheme::PhoneticV1, 5).unwrap(),
            vec!["தமில்", "தமிள்", "தமிழ்"]
        );
        assert_eq!(
            transliterate_suggest("avargal", Scheme::PhoneticV1, 5).unwrap(),
            vec!["அவர்கல்", "அவர்கள்", "அவர்கழ்"]
        );
        assert_eq!(
            transliterate_suggest("nandri", Scheme::PhoneticV1, 5).unwrap(),
            vec!["நன்றி"]
        );
        assert_eq!(
            transliterate_suggest("avar", Scheme::PhoneticV1, 5).unwrap(),
            vec!["அவர்"]
        );
        assert!(transliterate_suggest("vanakkam", Scheme::PhoneticV1, 0).is_err());
    }

    fn typed(keys: &str, scheme: Scheme) -> String {
        transliterate(keys, scheme, Direction::ToTamil).unwrap()
    }

    #[test]
    fn suratha_bamini_types_every_layout_key() {
        for (keys, tamil) in [
            // Dedicated keys.
            ("$", "கூ"),
            ("%", "மூ"),
            ("&", "ரூ"),
            ("^", "டூ"),
            ("#", "சூ"),
            ("b", "டி"),
            ("B", "டீ"),
            ("=", "ஸ்ரீ"),
            ("/", "ஃ"),
            ("H", "ர்"),
            ("> @ |", ", ; '"),
            // A ு key takes any of three ூ keys.
            ("G+", "பூ"),
            ("J}", "தூ"),
            ("Sh", "ளூ"),
            ("Ntg;G+", "வேப்பூ"),
            // Grantha consonants have their own ு and ூ keys.
            ("[{ [_", "ஜு ஜூ"),
            ("`{ `_", "ஹு ஹூ"),
            // The ா glyph doubles as ர before pulli, ி, and ீ.
            ("mth;", "அவர்"),
            ("ghhp", "பாரி"),
            ("Fh;", "குர்"),
            // Unchanged: ordinary ா, ு, and literal text.
            ("mk;kh", "அம்மா"),
            ("F{ 1+1", "கு{ 1+1"),
        ] {
            assert_eq!(typed(keys, Scheme::SurathaBamini), tamil, "{keys:?}");
        }
    }

    #[test]
    fn suratha_bamini_reads_s_as_la_when_a_sign_follows() {
        for (keys, tamil) in [
            ("ntsp", "வெளி"),
            ("nts;sp", "வெள்ளி"),
            ("ntsPL", "வெளீடு"),
            ("nfsh", "கெளா"),
            ("nfs", "கௌ"),
            ("nfsuT", "கௌரவு"),
            ("xsp", "ஒளி"),
            ("xs;", "ஒள்"),
            ("xsit", "ஔவை"),
        ] {
            assert_eq!(typed(keys, Scheme::SurathaBamini), tamil, "{keys:?}");
        }
    }

    #[test]
    fn tamil99_ksha_behaves_as_a_consonant_symbol() {
        for (keys, tamil) in [
            ("jTs", "பக்ஷி"),
            ("Tq", "க்ஷா"),
            ("Ta", "க்ஷ"),
            ("Taq", "க்ஷஆ"),
            ("Tf", "க்ஷ்"),
            ("TT", "க்ஷ்க்ஷ"),
            ("TW", "க்ஷஷ"),
            ("Ys", "ஸ்ரீஇ"),
        ] {
            assert_eq!(typed(keys, Scheme::Tamil99), tamil, "{keys:?}");
        }
    }

    #[test]
    fn tamil99_automatic_pulli_rests_for_one_stroke() {
        for (keys, tamil) in [
            // Rule 5.
            ("hh", "க்க"),
            ("hhh", "க்கக"),
            ("hhhh", "க்கக்க"),
            // Rule 6.
            ("has", "கஇ"),
            ("hah", "கக"),
            ("hahh", "கக்க"),
            // Rule 7.
            ("bh", "ங்க"),
            (";ll", "ந்தத"),
            (";lll", "ந்தத்த"),
            (";al", "நத"),
            (";all", "நத்த"),
            // A vowel still joins the consonant after an automatic pulli.
            ("[bhhqnkf", "சங்ககாலம்"),
        ] {
            assert_eq!(typed(keys, Scheme::Tamil99), tamil, "{keys:?}");
        }
    }

    #[test]
    fn separators_keep_adjacent_letters_apart() {
        for (scheme, tamil, latin) in [
            (Scheme::Iso15919, "அஇஅதிமுக", "a:iatimuka"),
            (Scheme::Iso15919, "மஇகா", "ma:ik\u{101}"),
            (Scheme::Iso15919, "எம்எல்ஏ", "em:el:\u{113}"),
            (Scheme::Itrans, "அஇஅதிமுக", "a_iatimuka"),
            (Scheme::Itrans, "எம்எல்ஏ", "em_el_E"),
            (Scheme::Itrans, "கஈ", "ka_ii"),
            (Scheme::Itrans, "பிஇ", "pi_i"),
            (Scheme::Itrans, "இஸ்ஹாக்", "is_haak"),
            // A literal separator in such a place is itself separated.
            (Scheme::Iso15919, "பெயர்:அருண்", "peyar::aru\u{1E47}"),
            (Scheme::Itrans, "தமிழ்_அகராதி", "tamizh__akaraati"),
            // Anywhere else it is plain text.
            (Scheme::Iso15919, "மணி: 10:30", "ma\u{1E47}i: 10:30"),
            (Scheme::Itrans, "தமிழ்_மொழி", "tamizh_mozhi"),
            (Scheme::Itrans, "_இ_ ", "_i_ "),
        ] {
            assert_eq!(
                transliterate(tamil, scheme, Direction::ToLatin).unwrap(),
                latin
            );
            assert_eq!(typed(latin, scheme), tamil);
        }
    }

    #[test]
    fn schemes_without_a_sourced_separator_merge_adjacent_letters() {
        for scheme in [Scheme::MadrasLexicon, Scheme::HarvardKyoto] {
            assert_eq!(
                transliterate("மஇ", scheme, Direction::ToLatin).unwrap(),
                "mai"
            );
            assert_eq!(typed("mai", scheme), "மை");
            assert_eq!(typed("ma:i", scheme), "ம:இ");
        }
    }

    const SCHOLARLY: [Scheme; 4] = [
        Scheme::Iso15919,
        Scheme::MadrasLexicon,
        Scheme::Itrans,
        Scheme::HarvardKyoto,
    ];

    const ALL_SCHEMES: [Scheme; 8] = [
        Scheme::Iso15919,
        Scheme::MadrasLexicon,
        Scheme::Itrans,
        Scheme::HarvardKyoto,
        Scheme::Tamil99,
        Scheme::AnjalPhonetic,
        Scheme::SurathaBamini,
        Scheme::PhoneticV1,
    ];

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(10_000))]
        #[test]
        fn arbitrary_utf8_never_panics_across_all_schemes(text in ".{0,64}") {
            for scheme in ALL_SCHEMES {
                let _ = transliterate(&text, scheme, Direction::ToTamil);
                let _ = transliterate(&text, scheme, Direction::ToLatin);
            }
        }
        #[test]
        fn schemes_with_a_separator_roundtrip_any_letter_sequence(
            units in prop::collection::vec((0usize..29, 0usize..13), 0..24),
            itrans in any::<bool>(),
        ) {
            let scheme = if itrans { Scheme::Itrans } else { Scheme::Iso15919 };
            let mut tamil = String::new();
            for (unit, vowel) in units {
                match unit {
                    // Consonant with each vowel sign, the inherent vowel, or a pulli.
                    0..=22 => {
                        tamil.push(tables::CONSONANTS[unit].tamil);
                        match tables::VOWELS.get(vowel) {
                            Some(v) => tamil.extend(v.dependent),
                            None => tamil.push(tables::PULLI),
                        }
                    }
                    23..=25 => tamil.push(tables::VOWELS[vowel % 12].independent),
                    26 => tamil.push(tables::AYTHAM),
                    27 => tamil.push(if itrans { '_' } else { ':' }),
                    _ => tamil.push(' '),
                }
            }
            let latin = transliterate(&tamil, scheme, Direction::ToLatin).unwrap();
            let back = transliterate(&latin, scheme, Direction::ToTamil).unwrap();
            prop_assert_eq!(back, normalize_nfc(&tamil), "{}", latin);
        }
        #[test]
        fn scholarly_schemes_roundtrip_valid_tamil_words(
            parts in prop::collection::vec(0usize..58, 0..20),
            scheme_idx in 0usize..4,
        ) {
            let scheme = SCHOLARLY[scheme_idx];
            let mut tamil = String::new();
            let mut at_word_start = true;
            for p in parts {
                match p {
                    0..=11 if at_word_start => {
                        tamil.push(tables::VOWELS[p].independent);
                        at_word_start = false;
                    }
                    12 => {
                        tamil.push(tables::AYTHAM);
                        at_word_start = false;
                    }
                    13..=35 => {
                        tamil.push(tables::CONSONANTS[p - 13].tamil);
                        at_word_start = false;
                    }
                    36..=45 => {
                        tamil.push(tables::CONSONANTS[p - 36].tamil);
                        tamil.push(tables::PULLI);
                        at_word_start = false;
                    }
                    46..=56 => {
                        tamil.push(tables::CONSONANTS[(p - 46) % 23].tamil);
                        if let Some(dep) = tables::VOWELS[(p - 46) + 1].dependent {
                            tamil.push(dep);
                        }
                        at_word_start = false;
                    }
                    _ => {
                        tamil.push(' ');
                        at_word_start = true;
                    }
                }
            }
            let latin = transliterate(&tamil, scheme, Direction::ToLatin).unwrap();
            let back = transliterate(&latin, scheme, Direction::ToTamil).unwrap();
            prop_assert_eq!(back, normalize_nfc(&tamil));
        }
    }
}
