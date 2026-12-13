//! Explicit three-tier verb-class and optional `LexiconStore` evidence bridge.
//!
//! Resolution precedence (`FR-007`):
//! 1. Tier 1 (`CuratedVerbTable`): reviewed Apache-2.0 paradigms in `lexicon/morph-verbs.toml`,
//!    preserving both paradigms for dual-class verbs (`தீர்`, `சேர்`, `பிரி`, `மடி`).
//! 2. Tier 2 (`LexiconVerified`): exact NFC `LexiconStore::lookup_compact` with
//!    `QueryScope { folded: false, .. }`, POS filtering, canonical `entry.headword`
//!    preference over variant hits within the matching POS, and coarse Graul `1..=7`
//!    family collection (`sub_class: None`, `madras_class: None`).
//! 3. Tier 3 (`RuleInferred`): ordered `[[phonological_fallback]]` rules from
//!    `lexicon/morph-verbs.toml` with honest `RuleInferred` provenance.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use tamil_lexicon::{LexiconStore, QueryScope};

use crate::fast_tamil::{
    fast_classify_ugaram_units, fast_contains_joiner, fast_is_kuril_nfc, fast_is_tamil_token_nfc,
    fast_normalize_nfc, fast_split_uyirmei_nfc, fast_unit_vowel_nfc, FastLetters,
};
use crate::tables;
use crate::{
    PosTag, StemSource, VerbClassInfo, VerbSubClass, MAX_LEXICON_LOOKUPS, MAX_MORPH_INPUT_BYTES,
};

/// Bounded counter tracking `LexiconStore::lookup_compact` calls within one operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexiconBudget {
    max_lookups: usize,
    used: usize,
    truncated: bool,
}

impl LexiconBudget {
    /// Creates a new lookup budget capped at `max_lookups`.
    pub fn new(max_lookups: usize) -> Self {
        Self {
            max_lookups: max_lookups.min(MAX_LEXICON_LOOKUPS),
            used: 0,
            truncated: false,
        }
    }

    /// Number of lookups consumed so far.
    pub fn used(&self) -> usize {
        self.used
    }

    /// Remaining lookups allowed under this budget.
    pub fn remaining(&self) -> usize {
        self.max_lookups.saturating_sub(self.used)
    }

    /// Whether any lookup was skipped because the budget ran out.
    pub fn is_truncated(&self) -> bool {
        self.truncated
    }

    fn try_consume(&mut self) -> bool {
        if self.used < self.max_lookups {
            self.used += 1;
            true
        } else {
            self.truncated = true;
            false
        }
    }
}

impl Default for LexiconBudget {
    fn default() -> Self {
        Self::new(MAX_LEXICON_LOOKUPS)
    }
}

/// Result of an exact NFC `LexiconStore` headword/POS query (`folded = false`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadwordMatch {
    pub query: String,
    pub attested: bool,
    pub canonical_match: bool,
    pub exact_pos_match: bool,
    pub matched_headword: Option<String>,
    pub pos_tags: Vec<PosTag>,
    pub coarse_verb_classes: Vec<VerbClassInfo>,
    pub had_error: bool,
    pub truncated: bool,
}

impl HeadwordMatch {
    fn unattested(query: String, had_error: bool, truncated: bool) -> Self {
        Self {
            query,
            attested: false,
            canonical_match: false,
            exact_pos_match: false,
            matched_headword: None,
            pos_tags: Vec::new(),
            coarse_verb_classes: Vec::new(),
            had_error,
            truncated,
        }
    }
}

/// Three-tier verb-class resolution result with separate stem and class provenance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerbClassResolution {
    pub lemma: String,
    pub stem_source: StemSource,
    pub verb_class_source: StemSource,
    pub classes: Vec<VerbClassInfo>,
    pub lexicon_attested: bool,
    /// True when the queried lemma itself is a verb headword in the pack.
    pub canonical_match: bool,
    /// The pack headword that supplied evidence, including a variant's target.
    pub matched_headword: Option<String>,
    pub had_error: bool,
    pub truncated: bool,
}

/// Maps a lexicon pack POS string onto `PosTag`.
pub fn map_lexicon_pos(raw: &str) -> Option<PosTag> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "NOUN" | "PROPN" | "N" => Some(PosTag::Noun),
        "VERB" | "V" => Some(PosTag::Verb),
        "PRON" | "PRONOUN" => Some(PosTag::Pronoun),
        "ADJ" | "ADJECTIVE" => Some(PosTag::Adjective),
        "ADV" | "ADVERB" => Some(PosTag::Adverb),
        "NUM" | "NUMERAL" | "NUMBER" => Some(PosTag::Numeral),
        "ADP" | "POSTPOSITION" | "ADPOSITION" => Some(PosTag::Postposition),
        "PART" | "PARTICLE" => Some(PosTag::Particle),
        "CONJ" | "CONJUNCTION" => Some(PosTag::Conjunction),
        "INTJ" | "INTERJECTION" => Some(PosTag::Interjection),
        _ => None,
    }
}

/// Returns true when an entry's POS string matches `target` (`PosTag::Unknown` acts as wildcard).
pub fn pos_matches(entry_pos: Option<&str>, target: PosTag) -> bool {
    if target == PosTag::Unknown {
        return true;
    }
    entry_pos
        .and_then(map_lexicon_pos)
        .is_some_and(|mapped| mapped == target)
}

/// Parses coarse Graul class families (`1..=7`) from a pack `verb_class` field without
/// inventing a finer subclass or Madras class.
pub fn parse_coarse_verb_classes(raw: &str) -> Vec<VerbClassInfo> {
    let mut families = BTreeSet::new();
    for token in raw.split([',', ';', '/']) {
        let trimmed = token.trim();
        if let Ok(num) = trimmed.parse::<u8>() {
            if (1..=7).contains(&num) {
                families.insert(num);
            }
        }
    }
    families
        .into_iter()
        .map(|graul_class| VerbClassInfo {
            graul_class,
            sub_class: None,
            madras_class: None,
            irregular: false,
        })
        .collect()
}

fn is_valid_tamil_lookup_token(nfc: &str) -> bool {
    if nfc.trim().is_empty()
        || nfc.len() > MAX_MORPH_INPUT_BYTES
        || fast_contains_joiner(nfc)
        || nfc.chars().any(char::is_whitespace)
    {
        return false;
    }
    fast_is_tamil_token_nfc(nfc)
}

/// Looks up `candidate` in an optional `LexiconStore` using exact NFC (`folded = false`).
///
/// Filters to `target_pos` first when supplied, then prefers canonical `entry.headword == candidate`
/// hits over variant/alias hits within that POS, and collects all distinct coarse verb families.
pub fn lookup_headword(
    candidate: &str,
    target_pos: Option<PosTag>,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
) -> HeadwordMatch {
    if candidate.len() > MAX_MORPH_INPUT_BYTES {
        return HeadwordMatch::unattested(candidate.to_owned(), false, false);
    }
    let nfc_cow = fast_normalize_nfc(candidate);
    let nfc: &str = nfc_cow.as_ref();
    if !is_valid_tamil_lookup_token(nfc) {
        return HeadwordMatch::unattested(nfc_cow.into_owned(), false, false);
    }

    let Some(store) = lexicon else {
        return HeadwordMatch::unattested(nfc_cow.into_owned(), false, false);
    };

    if !budget.try_consume() {
        return HeadwordMatch::unattested(nfc_cow.into_owned(), false, true);
    }

    let scope = QueryScope {
        folded: false,
        ..QueryScope::default()
    };

    let Ok(result) = store.lookup_compact(nfc, &scope) else {
        return HeadwordMatch::unattested(nfc_cow.into_owned(), true, false);
    };

    let target_pos = target_pos.filter(|pos| *pos != PosTag::Unknown);
    let pos_filtered = result
        .entries
        .iter()
        .filter(|entry| target_pos.is_none_or(|pos| pos_matches(entry.entry.pos.as_deref(), pos)));
    let Some(matched_headword) = pos_filtered
        .clone()
        .map(|entry| entry.entry.headword.as_str())
        .min_by_key(|&headword| (headword != nfc, headword))
    else {
        return HeadwordMatch::unattested(nfc_cow.into_owned(), false, false);
    };
    let canonical_match = matched_headword == nfc;

    let mut pos_set = BTreeSet::new();
    let mut coarse_families = BTreeSet::new();
    for ae in pos_filtered.filter(|entry| entry.entry.headword == matched_headword) {
        if let Some(mapped) = ae.entry.pos.as_deref().and_then(map_lexicon_pos) {
            pos_set.insert(mapped);
        }
        if let Some(raw_vc) = ae
            .entry
            .verb_class
            .as_deref()
            .filter(|_| pos_matches(ae.entry.pos.as_deref(), PosTag::Verb))
        {
            for info in parse_coarse_verb_classes(raw_vc) {
                coarse_families.insert(info.graul_class);
            }
        }
    }

    let coarse_verb_classes = coarse_families
        .into_iter()
        .map(|graul_class| VerbClassInfo {
            graul_class,
            sub_class: None,
            madras_class: None,
            irregular: false,
        })
        .collect();

    HeadwordMatch {
        query: nfc_cow.into_owned(),
        attested: true,
        canonical_match,
        exact_pos_match: target_pos.is_some(),
        matched_headword: Some(matched_headword.to_owned()),
        pos_tags: pos_set.into_iter().collect(),
        coarse_verb_classes,
        had_error: false,
        truncated: false,
    }
}

/// Resolves verb class paradigms for `lemma` using the 3-tier evidence policy:
/// Tier 1 (`CORE_VERB`) -> Tier 2 (`LexiconStore` coarse `1..=7`) -> Tier 3 (`PHONOLOGICAL_FALLBACK`).
/// The returned lemma stays the candidate being evaluated. Pack verification
/// through an alias identifies its headword separately.
pub fn resolve_verb_classes(
    lemma: &str,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
) -> VerbClassResolution {
    let nfc_cow = if lemma.len() <= MAX_MORPH_INPUT_BYTES {
        fast_normalize_nfc(lemma)
    } else {
        std::borrow::Cow::Borrowed(lemma)
    };
    let nfc: &str = nfc_cow.as_ref();
    if !is_valid_tamil_lookup_token(nfc) {
        return VerbClassResolution {
            lemma: nfc_cow.into_owned(),
            stem_source: StemSource::Passthrough,
            verb_class_source: StemSource::Passthrough,
            classes: Vec::new(),
            lexicon_attested: false,
            canonical_match: false,
            matched_headword: None,
            had_error: false,
            truncated: false,
        };
    }

    let curated: Vec<VerbClassInfo> = tables::curated_verbs(nfc)
        .filter_map(|row| row.verb_class())
        .collect();

    let lex = lookup_headword(nfc, Some(PosTag::Verb), lexicon, budget);

    if !curated.is_empty() {
        let stem_source = if lex.attested {
            StemSource::LexiconVerified
        } else {
            StemSource::CuratedVerbTable
        };
        return VerbClassResolution {
            lemma: nfc_cow.into_owned(),
            stem_source,
            verb_class_source: StemSource::CuratedVerbTable,
            classes: curated,
            lexicon_attested: lex.attested,
            canonical_match: lex.canonical_match,
            matched_headword: lex.matched_headword,
            had_error: lex.had_error,
            truncated: lex.truncated,
        };
    }

    if !lex.coarse_verb_classes.is_empty() {
        return VerbClassResolution {
            lemma: nfc_cow.into_owned(),
            stem_source: StemSource::LexiconVerified,
            verb_class_source: StemSource::LexiconVerified,
            classes: lex.coarse_verb_classes,
            lexicon_attested: true,
            canonical_match: lex.canonical_match,
            matched_headword: lex.matched_headword,
            had_error: lex.had_error,
            truncated: lex.truncated,
        };
    }

    let fallback = fallback_for_nfc(nfc);
    let stem_source = if lex.attested {
        StemSource::LexiconVerified
    } else if fallback.is_empty() {
        StemSource::Passthrough
    } else {
        StemSource::RuleInferred
    };
    let verb_class_source = if fallback.is_empty() {
        StemSource::Passthrough
    } else {
        StemSource::RuleInferred
    };

    VerbClassResolution {
        lemma: nfc_cow.into_owned(),
        stem_source,
        verb_class_source,
        classes: fallback,
        lexicon_attested: lex.attested,
        canonical_match: lex.canonical_match,
        matched_headword: lex.matched_headword,
        had_error: lex.had_error,
        truncated: lex.truncated,
    }
}

/// Evaluates ordered `[[phonological_fallback]]` rules from `lexicon/morph-verbs.toml`.
pub fn fallback_verb_classes(lemma: &str) -> Vec<VerbClassInfo> {
    if lemma.len() > MAX_MORPH_INPUT_BYTES {
        return Vec::new();
    }
    let nfc_cow = fast_normalize_nfc(lemma);
    fallback_for_nfc(nfc_cow.as_ref())
}

struct CompiledFallbackRule {
    pattern: &'static str,
    classes: Vec<VerbClassInfo>,
}

static FALLBACK_RULES: OnceLock<Vec<CompiledFallbackRule>> = OnceLock::new();

fn compiled_fallback_rules() -> &'static [CompiledFallbackRule] {
    FALLBACK_RULES.get_or_init(|| {
        let mut rows = tables::PHONOLOGICAL_FALLBACK.to_vec();
        rows.sort_by_key(|row| row.number("priority").unwrap_or(u8::MAX));
        rows.into_iter()
            .filter_map(|row| {
                let pattern = row.text("pattern")?;
                let mut classes = Vec::new();
                for sub_name in row.texts("candidate_sub_classes") {
                    if let Ok(subclass) = sub_name.parse::<VerbSubClass>() {
                        if let Some(info) = tables::class_from_subclass(subclass) {
                            if !classes.contains(&info) {
                                classes.push(info);
                            }
                        }
                    }
                }
                Some(CompiledFallbackRule { pattern, classes })
            })
            .collect()
    })
}

fn fallback_for_nfc(nfc: &str) -> Vec<VerbClassInfo> {
    if !is_valid_tamil_lookup_token(nfc) {
        return Vec::new();
    }

    let units: Vec<&str> = FastLetters::new(nfc).collect();
    let Some(&last) = units.last() else {
        return Vec::new();
    };
    let ugaram = fast_classify_ugaram_units(&units);

    for rule in compiled_fallback_rules() {
        if matches_fallback_pattern(rule.pattern, &units, last, ugaram) {
            return rule.classes.clone();
        }
    }

    Vec::new()
}

fn matches_fallback_pattern(
    pattern: &str,
    units: &[&str],
    last: &str,
    ugaram: tamil_punarchi::UgaramClass,
) -> bool {
    use tamil_punarchi::UgaramClass;
    match pattern {
        "polysyllabic_or_long_kurriyalugaram_u" => ugaram.is_kurriyalugaram(),
        "short_cvcu_ku_tu_ru" => {
            ugaram == UgaramClass::Mutriyalugaram
                && units.len() == 2
                && fast_is_kuril_nfc(units[0])
                && fast_split_uyirmei_nfc(last)
                    .is_some_and(|(mei, uyir)| uyir == "\u{0B89}" && matches!(mei, "க்" | "ட்" | "ற்"))
        }
        "final_i_or_ai" => matches!(fast_unit_vowel_nfc(last), Some("இ" | "ஐ")),
        "final_a" => fast_unit_vowel_nfc(last) == Some("அ"),
        "final_ll_retroflex" => last == "ள்",
        "final_l_alveolar" => last == "ல்",
        "final_nn_retroflex" => last == "ண்",
        "final_n_alveolar" => last == "ன்",
        "final_y_r_zh" => matches!(last, "ய்" | "ர்" | "ழ்"),
        "default" => true,
        _ => false,
    }
}
