//! Invert the compiled nominal case, plural, and oblique rules.

use std::sync::OnceLock;

use tamil_lexicon::LexiconStore;
use tamil_punarchi::phonology::LEGAL_EETRU_MEI;
use tamil_punarchi::tables::in_closed_class;
use tamil_punarchi::UgaramClass;

use super::{Evidence, Reading};
use crate::clitic::{SearchBudget, GRANTHA_MEI};
use crate::fast_tamil::{
    fast_classify_ugaram_nfc, fast_compose_uyirmei_nfc, fast_is_independent_uyir_nfc,
    fast_is_kuril_nfc, fast_is_nedil_nfc, fast_is_thanikkuril_otru_nfc, fast_last_unit_nfc,
    fast_strip_suffix_nfc, fast_unit_vowel_nfc, is_clean_unit_boundary_nfc, FastLetters,
    SuffixSpec,
};
use crate::lexicon_bridge::{lookup_headword, LexiconBudget};
use crate::tables::{self, RuleRow, RuleValue};
use crate::{PosTag, StemSource, MAX_INVERSE_PROPOSALS};

const U: &str = "\u{0B89}";
const M: &str = "\u{0BAE}\u{0BCD}";
const NG: &str = "\u{0B99}\u{0BCD}";
const TT: &str = "\u{0B9F}\u{0BCD}";
const RR: &str = "\u{0BB1}\u{0BCD}";
const L_MEI: &str = "\u{0BB2}\u{0BCD}";
const LL_MEI: &str = "\u{0BB3}\u{0BCD}";
const V_MEI: &str = "\u{0BB5}\u{0BCD}";
const T_MEI: &str = "\u{0BA4}\u{0BCD}";
const TU: &str = "\u{0BA4}\u{0BC1}";
const AN_CHARIYAI: &str = "\u{0B85}\u{0BA9}\u{0BCD}";
const ARRU_CHARIYAI: &str = "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}";
const A: &str = "\u{0B85}";
const AI: &str = "\u{0B90}";
const MIN_PRODUCTIVE_ALTERNATION: u8 = 18;

struct CaseEntry {
    case_name: &'static str,
    form: &'static str,
    spec: SuffixSpec,
    suffixes: Vec<&'static str>,
    strength: u8,
    analysis_only: bool,
    weak: bool,
    allowed_after_plural: bool,
    requires_singular_oblique: bool,
    chariyai_applicable: bool,
    chariyai_spec: Option<SuffixSpec>,
    dative_kku: bool,
    skip_noun: bool,
}

struct PluralEntry {
    suffix: &'static str,
    spec: SuffixSpec,
    stem_match: &'static str,
}

struct ObliqueEntry {
    id: &'static str,
    pattern: &'static str,
    exceptions: Vec<&'static str>,
}

struct NominalIndex {
    cases: Vec<CaseEntry>,
    plurals: Vec<PluralEntry>,
    default_plural_suffix: Option<&'static str>,
    chariyai_in_form: Option<&'static str>,
    obliques: Vec<ObliqueEntry>,
    pronoun_stems: Vec<&'static str>,
}

static NOMINAL_INDEX: OnceLock<NominalIndex> = OnceLock::new();

fn nominal_index() -> &'static NominalIndex {
    NOMINAL_INDEX.get_or_init(|| {
        let chariyai_in = tamil_punarchi::tables::CHARIYAIS
            .iter()
            .find(|row| row.id == "chariyai_in");
        let chariyai_in_form = chariyai_in.map(|row| row.form);
        let chariyai_spec_in = chariyai_in_form.and_then(SuffixSpec::from_static);
        let chariyai_spec_ir = SuffixSpec::from_static("\u{0B87}\u{0BB1}\u{0BCD}");

        let mut cases = Vec::with_capacity(tables::CASE_ALLOMORPH.len());
        for case in tables::CASE_ALLOMORPH.iter().copied() {
            let Some(form) = case.text("form") else {
                continue;
            };
            let Some(spec) = SuffixSpec::from_static(form) else {
                continue;
            };
            let id = case.text("id").unwrap_or("");
            let case_name = case.text("case").unwrap_or("");
            let suffixes = compute_case_suffixes(case, form);
            let analysis_only = case.flag("analysis_only") == Some(true);
            let weak = analysis_only || form == A || id == "case_4_ku";
            let strength = (form.len() as u8).min(24);
            let chariyai_applicable = chariyai_in.is_some_and(|inc| {
                form != inc.form
                    && inc.case_filter.iter().any(|filter| {
                        filter
                            .strip_prefix("case_")
                            .and_then(|number| number.parse().ok())
                            == case.number("case_number")
                    })
            });
            let chariyai_spec = if chariyai_applicable {
                if id == "case_4_ku" {
                    chariyai_spec_ir
                } else {
                    chariyai_spec_in
                }
            } else {
                None
            };
            cases.push(CaseEntry {
                case_name,
                form,
                spec,
                suffixes,
                strength,
                analysis_only,
                weak,
                allowed_after_plural: case.flag("allowed_after_plural") == Some(true),
                requires_singular_oblique: case.flag("requires_singular_oblique") == Some(true),
                chariyai_applicable,
                chariyai_spec,
                dative_kku: id == "case_4_kku",
                skip_noun: id == "case_4_akku",
            });
        }

        let mut plurals = Vec::with_capacity(tables::PLURAL_RULE.len());
        let mut default_plural_suffix = None;
        for rule in tables::PLURAL_RULE.iter().copied() {
            let Some(suffix) = rule.text("suffix") else {
                continue;
            };
            let Some(spec) = SuffixSpec::from_static(suffix) else {
                continue;
            };
            let stem_match = rule.text("stem_match").unwrap_or("");
            if stem_match == "default" && default_plural_suffix.is_none() {
                default_plural_suffix = Some(suffix);
            }
            plurals.push(PluralEntry {
                suffix,
                spec,
                stem_match,
            });
        }

        let mut obliques = Vec::new();
        for rule in tables::OBLIQUE_RULE.iter().copied() {
            if rule.text("applies_to_number") != Some("singular") {
                continue;
            }
            let Some(pattern) = rule.text("pattern") else {
                continue;
            };
            obliques.push(ObliqueEntry {
                id: rule.text("id").unwrap_or(""),
                pattern,
                exceptions: rule.texts("exceptions").collect(),
            });
        }

        let mut pronoun_stems = Vec::new();
        for row in tables::PRONOUN.iter().copied() {
            if let Some(lemma) = row.text("lemma") {
                pronoun_stems.push(lemma);
            }
            pronoun_stems.extend(row.texts("oblique_stems"));
            pronoun_stems.extend(row.texts("analysis_only_obliques"));
        }
        pronoun_stems.sort_unstable();
        pronoun_stems.dedup();

        NominalIndex {
            cases,
            plurals,
            default_plural_suffix,
            chariyai_in_form,
            obliques,
            pronoun_stems,
        }
    })
}

/// The case that a stripped ending marks, including the inner ending of a compound form.
pub(super) fn case_of(form: &str) -> Option<&'static str> {
    nominal_index()
        .cases
        .iter()
        .find(|case| case.suffixes.contains(&form))
        .map(|case| case.case_name)
}

pub(super) fn pronouns(surface: &str) -> Vec<Reading> {
    let idx = nominal_index();
    let mut matches = Vec::new();
    if surface.ends_with("\u{0BA9}\u{0BCD}")
        && fast_strip_suffix_nfc(surface, AN_CHARIYAI).is_some()
    {
        for row in tables::PRONOUN.iter().copied() {
            let Some(lemma) = row.text("lemma") else {
                continue;
            };
            if is_neuter_u_demonstrative(lemma) && overrides(row, "genitive", surface) == Some(true)
            {
                matches.push(Reading {
                    lemma: lemma.to_owned(),
                    pos: PosTag::Pronoun,
                    source: StemSource::ClosedClass,
                    suffixes: vec![AN_CHARIYAI],
                    evidence: Evidence::Paradigm,
                    specificity: 5 + (AN_CHARIYAI.len() as u8) + 48,
                    analysis_only: false,
                    unproven: false,
                });
            }
        }
    }
    for case in &idx.cases {
        let Some(raw) = case.spec.strip(surface) else {
            continue;
        };
        let increment = strip_chariyai(idx, raw.as_ref(), case);
        let mut hosts: Vec<(&str, Option<&'static str>)> = vec![(raw.as_ref(), None)];
        if let Some((ref base, form)) = increment {
            if case.requires_singular_oblique || case.dative_kku {
                hosts.push((base.as_str(), Some(form)));
            }
        }
        for (raw_host, chariyai) in hosts {
            let mut suffixes = case.suffixes.clone();
            suffixes.extend(chariyai);
            let boundary_suffix = chariyai.unwrap_or(case.form);
            let mut boundaries = boundary_alternatives(
                idx,
                raw_host,
                boundary_suffix,
                case.requires_singular_oblique,
                !matches!(case.case_name, "dative" | "genitive"),
            );
            if chariyai.is_none() && case.requires_singular_oblique && case.spec.is_vowel_initial {
                if let Some(prefix) = raw_host.strip_suffix(T_MEI) {
                    if !prefix.is_empty() && is_clean_unit_boundary_nfc(raw_host, prefix.len()) {
                        let candidate = format!("{prefix}{TU}");
                        if is_neuter_u_demonstrative(&candidate) {
                            boundaries.push((candidate, 20));
                        }
                    }
                }
            }
            for row in tables::PRONOUN.iter().copied() {
                let Some(lemma) = row.text("lemma") else {
                    continue;
                };
                let classical = |oblique: &str| {
                    row.texts("analysis_only_obliques")
                        .any(|value| value == oblique)
                };
                if case.dative_kku && !allows_pronoun_dative_kku(raw_host) {
                    continue;
                }
                let override_match =
                    chariyai.is_none() && overrides(row, case.case_name, surface) == Some(true);
                let priority = obliques(row)
                    .filter(|oblique| {
                        if chariyai.is_some() {
                            fast_strip_suffix_nfc(oblique, ARRU_CHARIYAI).is_some()
                                && boundaries.iter().any(|(base, _)| base == oblique)
                        } else if is_neuter_u_demonstrative(lemma) {
                            boundaries.iter().any(|(base, _)| base == oblique)
                                || (chariyai.is_none()
                                    && case.requires_singular_oblique
                                    && case.spec.is_vowel_initial
                                    && boundaries.iter().any(|(base, _)| base == lemma))
                        } else {
                            boundaries.iter().any(|(base, _)| base == oblique)
                        }
                    })
                    .map(|oblique| {
                        let base_prio = if classical(oblique) { 0 } else { 5 };
                        base_prio + if chariyai.is_some() { 12 } else { 0 }
                    })
                    .max()
                    .or_else(|| {
                        (chariyai.is_none()
                            && case.requires_singular_oblique
                            && case.spec.is_vowel_initial
                            && is_neuter_u_demonstrative(lemma)
                            && boundaries.iter().any(|(base, _)| base == lemma))
                        .then_some(5)
                    });
                if override_match || priority.is_some() {
                    matches.push(Reading {
                        lemma: lemma.to_owned(),
                        pos: PosTag::Pronoun,
                        source: StemSource::ClosedClass,
                        suffixes: suffixes.clone(),
                        evidence: Evidence::Paradigm,
                        specificity: priority.unwrap_or_default()
                            + (case.form.len() as u8)
                            + if override_match { 48 } else { 30 },
                        analysis_only: case.analysis_only
                            || (!override_match
                                && priority == Some(if chariyai.is_some() { 12 } else { 0 })),
                        unproven: false,
                    });
                }
            }
        }
    }
    matches
}

fn is_neuter_u_demonstrative(lemma: &str) -> bool {
    in_closed_class("demonstrative_u_stems", lemma)
        || in_closed_class("mutriyalugaram_elision_stems", lemma)
        || tables::pronoun(lemma).is_some_and(|r| {
            r.text("number") == Some("singular")
                && r.text("gender") == Some("neuter")
                && lemma.ends_with(TU)
        })
}

fn allows_pronoun_dative_kku(stem: &str) -> bool {
    if ["\u{0BAF}\u{0BCD}", "\u{0BB0}\u{0BCD}", "\u{0BB4}\u{0BCD}"]
        .iter()
        .any(|mei| stem.ends_with(mei))
    {
        return true;
    }
    let Some(last_v) = fast_last_unit_nfc(stem).and_then(fast_unit_vowel_nfc) else {
        return false;
    };
    matches!(
        last_v,
        "\u{0B86}"
            | "\u{0B87}"
            | "\u{0B88}"
            | "\u{0B89}"
            | "\u{0B8A}"
            | "\u{0B8F}"
            | "\u{0B90}"
            | "\u{0B93}"
            | "\u{0B94}"
    ) && !fast_classify_ugaram_nfc(stem).is_kurriyalugaram()
}

fn obliques(row: RuleRow) -> impl Iterator<Item = &'static str> {
    row.texts("oblique_stems")
        .chain(row.texts("analysis_only_obliques"))
}

fn overrides(row: RuleRow, case_name: &str, surface: &str) -> Option<bool> {
    let RuleValue::Table(overrides) = row.field("case_overrides")? else {
        return None;
    };
    overrides.iter().find_map(|(key, value)| match value {
        RuleValue::Text(form) if *key == case_name => Some(*form == surface),
        _ => None,
    })
}

pub(super) fn nouns(
    surface: &str,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    search_budget: &mut SearchBudget,
) -> Vec<Reading> {
    let idx = nominal_index();
    let mut proposals = Vec::new();
    for (lemma, suffix, strength, requires_pack) in plurals(idx, surface) {
        propose(
            &mut proposals,
            lemma,
            vec![suffix],
            strength,
            Evidence::Productive,
            requires_pack,
            Support::default(),
        );
    }
    for case in &idx.cases {
        if case.skip_noun {
            continue;
        }
        let Some(raw) = case.spec.strip(surface) else {
            continue;
        };
        let increment = strip_chariyai(idx, raw.as_ref(), case);
        let hosts = std::iter::once((raw.as_ref(), None)).chain(
            increment
                .as_ref()
                .map(|(base, form)| (base.as_str(), Some(*form))),
        );
        for (raw, chariyai) in hosts {
            let mut suffixes = case.suffixes.clone();
            suffixes.extend(chariyai);
            let boundary_suffix = chariyai.unwrap_or(case.form);
            for (base, rule_strength) in boundary_alternatives(
                idx,
                raw,
                boundary_suffix,
                case.requires_singular_oblique,
                true,
            ) {
                if case.allowed_after_plural {
                    for (lemma, suffix, plural_strength, plural_requires_pack) in
                        plurals(idx, &base)
                    {
                        let mut stripped = suffixes.clone();
                        stripped.push(suffix);
                        propose(
                            &mut proposals,
                            lemma,
                            stripped,
                            case.strength + plural_strength + 24,
                            Evidence::Productive,
                            plural_requires_pack || (case.weak && chariyai.is_none()),
                            Support {
                                analysis_only: case.analysis_only,
                                unproven: false,
                            },
                        );
                    }
                }
                if case.dative_kku && !allows_pronoun_dative_kku(&base) {
                    continue;
                }
                let productive = rule_strength >= MIN_PRODUCTIVE_ALTERNATION;
                // `சென்னை` and `எல்லை` have the shape of `கல்லை`, so doubling proves an
                // accusative only for a listed root.
                let unproven = case.form == AI
                    && chariyai.is_none()
                    && (!productive
                        || (fast_is_thanikkuril_otru_nfc(&base)
                            && tables::protected_root(&base).is_none()));
                propose(
                    &mut proposals,
                    base,
                    suffixes.clone(),
                    case.strength + rule_strength + if chariyai.is_some() { 12 } else { 0 },
                    if productive {
                        Evidence::Productive
                    } else {
                        Evidence::Tentative
                    },
                    case.weak && !(chariyai.is_some() && productive),
                    Support {
                        analysis_only: case.analysis_only,
                        unproven,
                    },
                );
            }
        }
    }
    proposals.sort_unstable_by(|a, b| {
        b.evidence
            .cmp(&a.evidence)
            .then_with(|| b.specificity.cmp(&a.specificity))
            .then_with(|| a.requires_pack.cmp(&b.requires_pack))
            .then_with(|| a.support.analysis_only.cmp(&b.support.analysis_only))
            .then_with(|| a.lemma.cmp(&b.lemma))
            .then_with(|| a.suffixes.cmp(&b.suffixes))
    });
    let mut matches = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut hits = std::collections::BTreeMap::new();
    for proposal in proposals {
        if !seen.insert((proposal.lemma.clone(), proposal.suffixes.clone())) {
            continue;
        }
        if seen.len() > MAX_INVERSE_PROPOSALS {
            search_budget.mark_truncated();
            break;
        }
        let attested = lexicon.is_some()
            && *hits.entry(proposal.lemma.clone()).or_insert_with(|| {
                lookup_headword(&proposal.lemma, Some(PosTag::Noun), lexicon, budget).attested
            });
        if attested || !proposal.requires_pack {
            matches.push(Reading {
                lemma: proposal.lemma,
                pos: PosTag::Noun,
                source: if attested {
                    StemSource::LexiconVerified
                } else {
                    StemSource::RuleInferred
                },
                suffixes: proposal.suffixes,
                evidence: proposal.evidence,
                specificity: proposal.specificity,
                analysis_only: proposal.support.analysis_only,
                unproven: proposal.support.unproven && !attested,
            });
        }
    }
    matches
}

fn is_pronoun_or_oblique(lemma: &str) -> bool {
    nominal_index().pronoun_stems.binary_search(&lemma).is_ok()
}

#[derive(Clone, Copy, Default)]
struct Support {
    analysis_only: bool,
    /// Many citation nouns end in `-ஐ`, so a plain `-ஐ` match proves nothing alone.
    unproven: bool,
}

struct Proposal {
    lemma: String,
    suffixes: Vec<&'static str>,
    specificity: u8,
    evidence: Evidence,
    requires_pack: bool,
    support: Support,
}

fn propose(
    proposals: &mut Vec<Proposal>,
    lemma: String,
    suffixes: Vec<&'static str>,
    specificity: u8,
    evidence: Evidence,
    weak: bool,
    support: Support,
) {
    let mut units = FastLetters::new(&lemma);
    let Some(first) = units.next() else { return };
    let last = units.last();
    let finish = last.unwrap_or(first);
    let valid_final = fast_unit_vowel_nfc(finish).is_some()
        || ((LEGAL_EETRU_MEI.contains(&finish) || GRANTHA_MEI.contains(&finish))
            && !lemma[..lemma.len() - finish.len()].ends_with(finish));
    // A final `வ்` is a glide unless a pack lists the word (the analyzer has the same limit).
    let requires_pack = weak
        || !valid_final
        || finish == V_MEI
        || is_pronoun_or_oblique(&lemma)
        || (last.is_none() && tables::protected_root(&lemma).is_none());
    proposals.push(Proposal {
        lemma,
        suffixes,
        specificity,
        evidence,
        requires_pack,
        support,
    });
}

fn strip_chariyai(
    idx: &NominalIndex,
    raw: &str,
    case: &CaseEntry,
) -> Option<(String, &'static str)> {
    if !case.chariyai_applicable {
        return None;
    }
    let inc_form = idx.chariyai_in_form?;
    let spec = case.chariyai_spec.as_ref()?;
    Some((spec.strip(raw)?.into_owned(), inc_form))
}

fn compute_case_suffixes(case: RuleRow, form: &'static str) -> Vec<&'static str> {
    if let Some(postposition) = case.text("derived_postposition") {
        if let Some(base) = fast_strip_suffix_nfc(form, postposition) {
            if let Some(inner) = tables::CASE_ALLOMORPH
                .iter()
                .filter_map(|row| row.text("form"))
                .find(|inner| *inner == base.as_ref())
            {
                return vec![postposition, inner];
            }
        }
    }
    vec![form]
}

fn plurals(idx: &NominalIndex, surface: &str) -> Vec<(String, &'static str, u8, bool)> {
    let mut matches = Vec::new();
    for rule in &idx.plurals {
        let Some(base) = rule.spec.strip(surface) else {
            continue;
        };
        let base_ref = base.as_ref();
        let last_vowel = || fast_last_unit_nfc(base_ref).and_then(fast_unit_vowel_nfc);
        let recovered = match rule.stem_match {
            "m_to_ng" => base_ref
                .strip_suffix(NG)
                .map(|prefix| (format!("{prefix}{M}"), 24, false)),
            "l_to_r" => base_ref
                .strip_suffix(RR)
                .map(|prefix| (format!("{prefix}{L_MEI}"), 24, true)),
            "ll_to_t" => base_ref
                .strip_suffix(TT)
                .map(|prefix| (format!("{prefix}{LL_MEI}"), 24, true)),
            "long_final_vowel" if last_vowel().is_some_and(fast_is_nedil_nfc) => {
                Some((base.into_owned(), 25, false))
            }
            "short_u_two_short_syllables" if last_vowel() == Some(U) => {
                let mut it = FastLetters::new(base_ref);
                let ok = match (it.next(), it.next(), it.next()) {
                    (Some(u0), Some(u1), None) => fast_is_kuril_nfc(u0) && fast_is_kuril_nfc(u1),
                    _ => false,
                };
                ok.then(|| (base.into_owned(), 25, false))
            }
            "default" => {
                let ends_in_geminate = base_ref.ends_with("\u{0B95}\u{0BCD}");
                (!ends_in_geminate).then(|| (base.into_owned(), 18, false))
            }
            _ => None,
        };
        if let Some((lemma, strength, requires_pack)) = recovered {
            matches.push((lemma, rule.suffix, strength, requires_pack));
        }
    }
    if let Some(suffix) = idx.default_plural_suffix {
        for row in tables::IRREGULAR_PLURAL
            .iter()
            .copied()
            .filter(|row| row.text("plural_surface") == Some(surface))
        {
            if let Some(lemma) = row
                .text("lemma")
                .filter(|lemma| tables::pronoun(lemma).is_none())
            {
                matches.push((lemma.to_owned(), suffix, 25, false));
            }
        }
    }
    matches
}

/// `doubles_otru` applies Nannul 205: a single short vowel plus consonant doubles before a
/// vowel (`கல்லை`), so `மலை` cannot be `மல்` + `ஐ`. Pronoun datives and genitives (`எனக்கு`,
/// `எனது`) attach to the undoubled stem.
fn boundary_alternatives(
    idx: &NominalIndex,
    raw: &str,
    suffix: &str,
    oblique: bool,
    doubles_otru: bool,
) -> Vec<(String, u8)> {
    if !oblique {
        return vec![(raw.to_owned(), 0)];
    }
    let vowel_suffix = FastLetters::new(suffix)
        .next()
        .is_some_and(fast_is_independent_uyir_nfc);
    let mut alternatives = Vec::new();
    if !(doubles_otru && vowel_suffix && fast_is_thanikkuril_otru_nfc(raw)) {
        alternatives.push((raw.to_owned(), 0));
    }
    let Some(final_unit) = fast_last_unit_nfc(raw) else {
        return alternatives;
    };
    let prefix = &raw[..raw.len() - final_unit.len()];
    for rule in &idx.obliques {
        let restored = match rule.pattern {
            "am_to_attu" => restore_m(raw),
            "tu_to_ttu" => restore_doubled_u(raw, TT),
            "ru_to_rru" => restore_doubled_u(raw, RR),
            "thanikkuril_otru"
                if vowel_suffix
                    && prefix.ends_with(final_unit)
                    && fast_is_thanikkuril_otru_nfc(prefix) =>
            {
                Some((prefix.to_owned(), 18))
            }
            "glide_y"
                if vowel_suffix && final_unit == "\u{0BAF}\u{0BCD}" && glide_y_host(prefix) =>
            {
                Some((prefix.to_owned(), 22))
            }
            "glide_v"
                if vowel_suffix
                    && final_unit == "\u{0BB5}\u{0BCD}"
                    && !matches!(
                        fast_last_unit_nfc(prefix).and_then(fast_unit_vowel_nfc),
                        Some("\u{0B87}" | "\u{0B88}" | "\u{0B90}")
                    )
                    && fast_last_unit_nfc(prefix)
                        .and_then(fast_unit_vowel_nfc)
                        .is_some() =>
            {
                Some((prefix.to_owned(), 22))
            }
            "kurriyalugaram_drop" if vowel_suffix && rule.id == "obl_kurriyalugaram_drop" => {
                with_short_u(prefix, final_unit).and_then(|lemma| {
                    // A listed elision stem (`கதவு`) outranks the glide reading `கத` + `வ்`.
                    if in_closed_class("mutriyalugaram_elision_stems", &lemma)
                        && !in_closed_class("demonstrative_u_stems", &lemma)
                    {
                        Some((lemma, 24))
                    } else {
                        fast_classify_ugaram_nfc(&lemma)
                            .is_kurriyalugaram()
                            .then_some((lemma, 5))
                    }
                })
            }
            _ => None,
        };
        if let Some((lemma, strength)) = restored {
            if !rule.exceptions.iter().any(|exception| *exception == lemma) {
                alternatives.push((lemma, strength));
            }
        }
    }
    alternatives
}

fn restore_m(raw: &str) -> Option<(String, u8)> {
    let stem = raw
        .strip_suffix("\u{0BA4}\u{0BCD}\u{0BA4}\u{0BCD}")
        .or_else(|| raw.strip_suffix("\u{0BA4}\u{0BCD}\u{0BA4}\u{0BC1}"))?;
    (FastLetters::new(stem).nth(1).is_some()
        && is_clean_unit_boundary_nfc(raw, stem.len())
        && fast_last_unit_nfc(stem).and_then(fast_unit_vowel_nfc) == Some(A))
    .then(|| (format!("{stem}{M}"), 22))
}

fn restore_doubled_u(raw: &str, mei: &str) -> Option<(String, u8)> {
    let u = fast_compose_uyirmei_nfc(mei, U)?;
    let first = raw.strip_suffix(mei).or_else(|| raw.strip_suffix(u))?;
    let prefix = first.strip_suffix(mei)?;
    let mut lemma = String::with_capacity(prefix.len() + u.len());
    lemma.push_str(prefix);
    lemma.push_str(u);
    matches!(
        fast_classify_ugaram_nfc(&lemma),
        UgaramClass::NedilThodar | UgaramClass::UyirThodar
    )
    .then_some((lemma, 22))
}

fn with_short_u(prefix: &str, mei: &str) -> Option<String> {
    let vowel = fast_compose_uyirmei_nfc(mei, U)?;
    let mut out = String::with_capacity(prefix.len() + vowel.len());
    out.push_str(prefix);
    out.push_str(vowel);
    Some(out)
}

fn glide_y_host(prefix: &str) -> bool {
    matches!(
        fast_last_unit_nfc(prefix).and_then(fast_unit_vowel_nfc),
        Some("\u{0B87}" | "\u{0B88}" | "\u{0B90}" | "\u{0B8F}")
    )
}
