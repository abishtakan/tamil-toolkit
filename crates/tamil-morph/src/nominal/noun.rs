//! Plural and stem-conditioned singular oblique noun recovery (`senthamizh-v1`).

use std::collections::BTreeMap;

use tamil_core::{compose_uyirmei, is_kuril, is_nedil, Letters};
use tamil_lexicon::LexiconStore;
use tamil_punarchi::phonology::{is_native_mei, unit_vowel};
use tamil_punarchi::tables::in_closed_class;
use tamil_punarchi::{classify_ugaram, is_thanikkuril_otru, UgaramClass};

use super::units::{
    allows_dative_kku, is_valid_nominal_final, join_units, peel_suffix_units, push_rule,
    segment_from_span, span_of_units, split_uyirmei_or_conjunct, UnitNode, UnitSpan,
};
use super::{
    build_nominal_candidate, chariyai_in_allows_case, peel_chariyai_in_units, NominalCandidate,
    OuterSlice,
};
use crate::lexicon_bridge::{lookup_headword, HeadwordMatch, LexiconBudget};
use crate::tables;
use crate::{CaseTag, MorphemeSegment, MorphemeSlot, NumberTag, PosTag, StemSource};

const U: &str = "\u{0B89}";
const A: &str = "\u{0B85}";
const M: &str = "\u{0BAE}\u{0BCD}";
const NG: &str = "\u{0B99}\u{0BCD}";
const TT: &str = "\u{0B9F}\u{0BCD}";
const RR: &str = "\u{0BB1}\u{0BCD}";
const Y_MEI: &str = "\u{0BAF}\u{0BCD}";
const V_MEI: &str = "\u{0BB5}\u{0BCD}";
const L_MEI: &str = "\u{0BB2}\u{0BCD}";
const LL_MEI: &str = "\u{0BB3}\u{0BCD}";
const IN: &str = "\u{0B87}\u{0BA9}\u{0BCD}";
const KAL: &str = "\u{0B95}\u{0BB3}\u{0BCD}";
const ATTU: &str = "\u{0B85}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BC1}";
const TTU: &str = "\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}";
const RRU: &str = "\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}";

pub(super) struct LexiconCache<'a> {
    pub lexicon: Option<&'a dyn LexiconStore>,
    pub budget: &'a mut LexiconBudget,
    pub cache: BTreeMap<String, HeadwordMatch>,
    pub truncated: bool,
}

impl<'a> LexiconCache<'a> {
    pub fn new(lexicon: Option<&'a dyn LexiconStore>, budget: &'a mut LexiconBudget) -> Self {
        Self {
            lexicon,
            budget,
            cache: BTreeMap::new(),
            truncated: false,
        }
    }

    pub fn lookup_noun(&mut self, lemma: &str) -> Option<&HeadwordMatch> {
        self.lexicon?;
        if !self.cache.contains_key(lemma) {
            let hit = lookup_headword(lemma, Some(PosTag::Noun), self.lexicon, self.budget);
            if hit.truncated || self.budget.is_truncated() {
                self.truncated = true;
            }
            self.cache.insert(lemma.to_owned(), hit);
        }
        self.cache.get(lemma)
    }

    pub fn is_attested_noun(&mut self, lemma: &str) -> bool {
        self.lookup_noun(lemma).is_some_and(|hit| hit.attested)
    }
}

pub(super) fn collect_noun_candidates(
    nfc_surface: &str,
    slice: &OuterSlice<'_>,
    lex_cache: &mut LexiconCache<'_>,
    out: &mut Vec<NominalCandidate>,
) {
    // Path 1: Plural noun recovery (never preceded by singular `-அத்து-` or singular oblique).
    // An oblique-governing postposition admits a plural host only after an allowed genitive case.
    let plural_allowed = match slice.postposition.as_ref() {
        Some(p) if p.governs_case == "oblique" => slice
            .case
            .as_ref()
            .is_some_and(|c| c.case_tag == CaseTag::Genitive && c.allowed_after_plural),
        _ => slice.case.as_ref().is_none_or(|c| c.allowed_after_plural),
    };
    let (matched_bare_plural, matched_chariyai_plural) = if plural_allowed {
        collect_plural_nouns(nfc_surface, slice, lex_cache, out)
    } else {
        (false, false)
    };

    // Path 2: Singular noun recovery (bare/clitic-hosted or oblique + case/postposition).
    collect_singular_nouns(
        nfc_surface,
        slice,
        matched_bare_plural,
        matched_chariyai_plural,
        lex_cache,
        out,
    );
}

struct PluralMatch {
    lemma: String,
    suffix: &'static str,
    gloss: &'static str,
    pakuti_span: UnitSpan,
    plural_span: UnitSpan,
    rules: Vec<String>,
    exact_construction: bool,
}

fn recover_plural_matches(
    p_units: &[UnitNode],
    lex_cache: &mut LexiconCache<'_>,
) -> Vec<PluralMatch> {
    let p_text = join_units(p_units);
    let mut matched_irregular_lemmas = Vec::new();
    let mut matched_suppletive_stem = false;
    let mut matches = Vec::new();

    // 1a. Irregular and attested `-ள் -> -ட்` / `-ல் -> -ற்` plurals (`IRREGULAR_PLURAL`).
    for row in tables::IRREGULAR_PLURAL.iter().copied() {
        let Some(lemma) = row.text("lemma") else {
            continue;
        };
        if tables::pronoun(lemma).is_some() {
            continue;
        }
        if row.text("plural_surface") != Some(p_text.as_str()) {
            continue;
        }
        let Some((stem_units, plural_span)) = peel_suffix_units(p_units, KAL) else {
            continue;
        };
        let Some(pakuti_span) = span_of_units(&stem_units) else {
            continue;
        };
        let stem_text = join_units(&stem_units);
        let gloss = if stem_text == lemma {
            "root"
        } else if stem_text.ends_with("\u{0BB0}\u{0BCD}") {
            "plural_human_stem"
        } else if stem_text.ends_with(TT) {
            "stem_ll_to_t"
        } else if stem_text.ends_with(RR) {
            "stem_l_to_r"
        } else {
            "suppletive_plural_stem"
        };
        let mut rules = Vec::new();
        if stem_text == lemma {
            push_rule(&mut rules, "nannool_227_la_lla_iyalbu");
        } else if row
            .text("source_ref")
            .is_some_and(|src| src.contains("227"))
        {
            push_rule(&mut rules, "nannool_227_la_lla_stop_mutation");
        } else {
            matched_suppletive_stem = true;
        }
        matched_irregular_lemmas.push((lemma.to_owned(), KAL));
        matches.push(PluralMatch {
            lemma: lemma.to_owned(),
            suffix: KAL,
            gloss,
            pakuti_span,
            plural_span,
            rules,
            exact_construction: true,
        });
    }

    // 1b. Productive `PLURAL_RULE` rules.
    for rule in tables::PLURAL_RULE.iter().copied() {
        let Some(suffix) = rule.text("suffix") else {
            continue;
        };
        let Some((base_units, plural_span)) = peel_suffix_units(p_units, suffix) else {
            continue;
        };
        let Some(pakuti_span) = span_of_units(&base_units) else {
            continue;
        };
        let base_text = join_units(&base_units);
        let base_last = base_units.last().map(|u| u.text.as_str()).unwrap_or("");
        let last_vowel = unit_vowel(base_last);

        let recovered: Option<(String, &'static str, Option<&'static str>, bool)> =
            match rule.text("stem_match") {
                Some("m_to_ng") => base_text.strip_suffix(NG).map(|prefix| {
                    (
                        format!("{prefix}{M}"),
                        "stem_m_to_ng",
                        Some("nannool_219_magara_nasal_assimilation"),
                        false,
                    )
                }),
                Some("l_to_r") => base_text.strip_suffix(RR).map(|prefix| {
                    (
                        format!("{prefix}{L_MEI}"),
                        "stem_l_to_r",
                        Some("nannool_227_la_lla_stop_mutation"),
                        true,
                    )
                }),
                Some("ll_to_t") => base_text.strip_suffix(TT).map(|prefix| {
                    (
                        format!("{prefix}{LL_MEI}"),
                        "stem_ll_to_t",
                        Some("nannool_227_la_lla_stop_mutation"),
                        true,
                    )
                }),
                Some("long_final_vowel") if last_vowel.as_deref().is_some_and(is_nedil) => {
                    Some((base_text.clone(), "root", None, false))
                }
                Some("short_u_two_short_syllables")
                    if last_vowel.as_deref() == Some(U)
                        && base_units.len() == 2
                        && base_units.iter().all(|u| is_kuril(&u.text)) =>
                {
                    Some((base_text.clone(), "root", None, false))
                }
                Some("default")
                    if !base_text.ends_with("\u{0B95}\u{0BCD}")
                        && is_valid_nominal_final(base_last) =>
                {
                    Some((base_text.clone(), "root", None, false))
                }
                _ => None,
            };

        let Some((lemma, gloss, rule_id, requires_pack)) = recovered else {
            continue;
        };
        if matched_irregular_lemmas
            .iter()
            .any(|(irr_lemma, irr_suf)| irr_lemma == &lemma && *irr_suf == suffix)
        {
            continue;
        }
        if matched_suppletive_stem && !lex_cache.is_attested_noun(&lemma) {
            continue;
        }
        if is_pronoun_or_oblique(&lemma) && !lex_cache.is_attested_noun(&lemma) {
            continue;
        }
        if requires_pack && !lex_cache.is_attested_noun(&lemma) {
            continue;
        }
        if Letters::new(&lemma).count() == 1
            && tables::protected_root(&lemma).is_none()
            && !lex_cache.is_attested_noun(&lemma)
        {
            continue;
        }
        let mut rules = Vec::new();
        if let Some(r) = rule_id {
            push_rule(&mut rules, r);
        }
        matches.push(PluralMatch {
            lemma,
            suffix,
            gloss,
            pakuti_span,
            plural_span,
            rules,
            exact_construction: !requires_pack,
        });
    }

    matches
}

fn collect_plural_nouns(
    nfc_surface: &str,
    slice: &OuterSlice<'_>,
    lex_cache: &mut LexiconCache<'_>,
    out: &mut Vec<NominalCandidate>,
) -> (bool, bool) {
    let mut matched_bare_plural = false;
    let mut matched_chariyai_plural = false;
    let mut branches: Vec<(Vec<UnitNode>, Option<MorphemeSegment>, Vec<String>)> =
        vec![(slice.stem_units.clone(), None, Vec::new())];
    if let Some(c) = slice.case.as_ref() {
        if chariyai_in_allows_case(c) {
            if let Some((rem, seg, in_rules)) =
                peel_chariyai_in_units(nfc_surface, &slice.stem_units, c.id)
            {
                branches.push((rem, Some(seg), in_rules));
            }
        }
    }

    for (p_units, chariyai_in_seg, in_rules) in branches {
        for m in recover_plural_matches(&p_units, lex_cache) {
            if chariyai_in_seg.is_none() {
                matched_bare_plural = true;
            } else {
                matched_chariyai_plural = true;
            }
            let mut segments = vec![
                segment_from_span(
                    MorphemeSlot::Pakuti,
                    m.lemma.clone(),
                    nfc_surface,
                    m.gloss,
                    m.pakuti_span,
                ),
                segment_from_span(
                    MorphemeSlot::Plural,
                    m.suffix,
                    nfc_surface,
                    "plural",
                    m.plural_span,
                ),
            ];
            if let Some(in_seg) = chariyai_in_seg.clone() {
                segments.push(in_seg);
            }
            let mut rules = m.rules;
            for r in &in_rules {
                push_rule(&mut rules, r);
            }
            push_noun_candidate(
                nfc_surface,
                slice,
                m.lemma,
                NumberTag::Plural,
                segments,
                rules,
                m.exact_construction,
                lex_cache,
                out,
            );
        }
    }
    (matched_bare_plural, matched_chariyai_plural)
}

fn collect_singular_nouns(
    nfc_surface: &str,
    slice: &OuterSlice<'_>,
    matched_bare_plural: bool,
    matched_chariyai_plural: bool,
    lex_cache: &mut LexiconCache<'_>,
    out: &mut Vec<NominalCandidate>,
) {
    // Subcase A: Bare or clitic-only singular nominative (no case, no postposition).
    if slice.case.is_none() && slice.postposition.is_none() {
        let lemma = &slice.stem_text;
        let attested = lex_cache.is_attested_noun(lemma);
        let protected_noun = !slice.clitic_candidate.clitics.is_empty()
            && tables::protected_root(lemma).is_some_and(|r| r.text("pos") == Some("noun"));
        if !attested && !protected_noun {
            return;
        }
        if tables::pronoun(lemma).is_some() && !attested {
            return;
        }
        let Some(pakuti_span) = span_of_units(&slice.stem_units) else {
            return;
        };
        let pakuti = segment_from_span(
            MorphemeSlot::Pakuti,
            lemma.clone(),
            nfc_surface,
            "root",
            pakuti_span,
        );
        push_noun_candidate(
            nfc_surface,
            slice,
            lemma.clone(),
            NumberTag::Singular,
            vec![pakuti],
            Vec::new(),
            true,
            lex_cache,
            out,
        );
        return;
    }

    // Subcase B: Case and/or postposition present.
    if let Some(c) = slice.case.as_ref() {
        if c.id == "case_4_akku" {
            return;
        }
        if c.id == "case_4_kku" && !allows_dative_kku(&slice.stem_units, &slice.stem_text) {
            return;
        }
    }

    struct SingularBranch {
        units: Vec<UnitNode>,
        chariyai_in: Option<MorphemeSegment>,
        in_rules: Vec<String>,
        has_chariyai_in: bool,
    }
    let mut branches = vec![SingularBranch {
        units: slice.stem_units.clone(),
        chariyai_in: None,
        in_rules: Vec::new(),
        has_chariyai_in: false,
    }];
    if let Some(c) = slice.case.as_ref() {
        if chariyai_in_allows_case(c) {
            if let Some((rem, seg, in_rules)) =
                peel_chariyai_in_units(nfc_surface, &slice.stem_units, c.id)
            {
                branches.push(SingularBranch {
                    units: rem,
                    chariyai_in: Some(seg),
                    in_rules,
                    has_chariyai_in: true,
                });
            }
        }
    }

    let mut matched_chariyai_in_oblique = false;
    // Evaluate `chariyai_in` branch first when present so `direct` knows whether `இன்` was a chariyai.
    branches.reverse();

    for SingularBranch {
        units: raw_units,
        chariyai_in: chariyai_in_seg,
        in_rules,
        has_chariyai_in,
    } in branches
    {
        let vowel_boundary = raw_units.last().is_some_and(|u| u.fused_right);
        let post_governs_nominative = slice
            .postposition
            .as_ref()
            .is_some_and(|p| p.governs_case == "nominative");
        let post_governs_oblique_without_case = slice.case.is_none()
            && slice
                .postposition
                .as_ref()
                .is_some_and(|p| p.governs_case == "oblique");
        let allows_oblique = has_chariyai_in
            || (!post_governs_nominative
                && slice
                    .case
                    .as_ref()
                    .is_none_or(|c| c.requires_singular_oblique));
        let is_kku = slice.case.as_ref().is_some_and(|c| c.id == "case_4_kku");
        let is_bare_ku =
            !has_chariyai_in && slice.case.as_ref().is_some_and(|c| c.id == "case_4_ku");
        let is_weak_ao_case = !has_chariyai_in
            && slice.case.as_ref().is_some_and(|c| {
                matches!(
                    c.id,
                    "case_3_aan" | "case_6_a" | "case_6_aatu" | "case_8_aay"
                )
            });
        let is_vocative_ee = slice.case.as_ref().is_some_and(|c| c.id == "case_8_ee");

        // A nominative-governing vowel-initial postposition (`அற்ற`, `இல்லாத`) takes the same
        // vowel sandhi as a case suffix, but no `அத்து`/`ட்டு`/`ற்று` increment.
        let allows_vowel_sandhi = allows_oblique || post_governs_nominative;
        let mut matched_am_to_attu = false;
        let mut matched_strong_oblique = false;
        let mut matched_glide = false;

        if allows_oblique && !is_kku {
            // 1. `-அம் -> -அத்து`
            if let Some((lemma, pakuti_units, atti_span)) = restore_am_to_attu(&raw_units) {
                matched_am_to_attu = true;
                matched_strong_oblique = true;
                if has_chariyai_in {
                    matched_chariyai_in_oblique = true;
                }
                emit_singular_with_oblique(
                    nfc_surface,
                    slice,
                    lemma,
                    &pakuti_units,
                    Some((MorphemeSlot::Chariyai, ATTU, "am_to_attu", atti_span)),
                    chariyai_in_seg.clone(),
                    vec!["nannool_244_chariyai_attu".to_owned()],
                    &in_rules,
                    lex_cache,
                    out,
                );
            }

            // 2. `-டு -> -ட்டு`
            if !is_weak_ao_case {
                if let Some((lemma, pakuti_units, ttu_span)) =
                    restore_doubled_u(&raw_units, TT, "obl_tu_to_ttu")
                {
                    matched_strong_oblique = true;
                    if has_chariyai_in {
                        matched_chariyai_in_oblique = true;
                    }
                    emit_singular_with_oblique(
                        nfc_surface,
                        slice,
                        lemma,
                        &pakuti_units,
                        Some((MorphemeSlot::Oblique, TTU, "tu_to_ttu", ttu_span)),
                        chariyai_in_seg.clone(),
                        vec!["nannool_183_du_ru_gemination".to_owned()],
                        &in_rules,
                        lex_cache,
                        out,
                    );
                }
            }

            // 3. `-று -> -ற்று`
            if !is_weak_ao_case {
                if let Some((lemma, pakuti_units, rru_span)) =
                    restore_doubled_u(&raw_units, RR, "obl_ru_to_rru")
                {
                    matched_strong_oblique = true;
                    if has_chariyai_in {
                        matched_chariyai_in_oblique = true;
                    }
                    emit_singular_with_oblique(
                        nfc_surface,
                        slice,
                        lemma,
                        &pakuti_units,
                        Some((MorphemeSlot::Oblique, RRU, "ru_to_rru", rru_span)),
                        chariyai_in_seg.clone(),
                        vec!["nannool_183_du_ru_gemination".to_owned()],
                        &in_rules,
                        lex_cache,
                        out,
                    );
                }
            }
        }

        if (allows_vowel_sandhi || is_vocative_ee) && !is_kku {
            // 4. *Thanikkuril Otru*
            if vowel_boundary && raw_units.len() >= 3 {
                let last = &raw_units[raw_units.len() - 1];
                let prev = &raw_units[raw_units.len() - 2];
                if last.text == prev.text {
                    let mut pakuti_units = raw_units[..raw_units.len() - 1].to_vec();
                    if let Some(u) = pakuti_units.last_mut() {
                        u.fused_right = false;
                    }
                    let lemma = join_units(&pakuti_units);
                    let known = !is_vocative_ee
                        || lex_cache.is_attested_noun(&lemma)
                        || tables::protected_root(&lemma)
                            .is_some_and(|row| row.text("pos") == Some("noun"));
                    if is_thanikkuril_otru(&lemma) && known {
                        let s_span = UnitSpan {
                            start_byte: last.start_byte,
                            end_byte: last.end_byte,
                            start_unit: last.orig_unit,
                            end_unit: last.orig_unit + 1,
                            fused_left: false,
                            fused_right: true,
                        };
                        emit_singular_with_oblique(
                            nfc_surface,
                            slice,
                            lemma,
                            &pakuti_units,
                            Some((MorphemeSlot::Sandhi, &last.text, "thanikkuril_otru", s_span)),
                            chariyai_in_seg.clone(),
                            vec!["nannool_205_thanikkuril_otru".to_owned()],
                            &in_rules,
                            lex_cache,
                            out,
                        );
                    }
                }
            }
        }

        if (allows_vowel_sandhi || is_vocative_ee) && !is_kku {
            // 5. *Udambadumei* `ய்` / `வ்` glides
            if vowel_boundary && raw_units.len() >= 2 {
                let last = &raw_units[raw_units.len() - 1];
                let prev = &raw_units[raw_units.len() - 2];
                let prev_vowel = unit_vowel(&prev.text);
                let glide_info = match (last.text.as_str(), prev_vowel.as_deref()) {
                    (Y_MEI, Some("\u{0B87}" | "\u{0B88}" | "\u{0B90}")) => {
                        Some((Y_MEI, "udambadumei_y", "nannool_162_udambadumei_y", true))
                    }
                    (Y_MEI, Some("\u{0B8F}")) => {
                        Some((Y_MEI, "udambadumei_y", "nannool_162_udambadumei_y", false))
                    }
                    (V_MEI, Some(v)) if !matches!(v, "\u{0B87}" | "\u{0B88}" | "\u{0B90}") => {
                        Some((V_MEI, "udambadumei_v", "nannool_162_udambadumei_v", true))
                    }
                    _ => None,
                };
                if let Some((mei, gloss, rule, suppresses_direct)) = glide_info {
                    let mut pakuti_units = raw_units[..raw_units.len() - 1].to_vec();
                    if let Some(u) = pakuti_units.last_mut() {
                        u.fused_right = false;
                    }
                    let lemma = join_units(&pakuti_units);
                    let vu_lemma = (mei == V_MEI)
                        .then(|| {
                            compose_uyirmei(V_MEI, U)
                                .ok()
                                .map(|vu| format!("{lemma}{vu}"))
                        })
                        .flatten();
                    let short_known = lex_cache.is_attested_noun(&lemma)
                        || tables::protected_root(&lemma).is_some();
                    let suppress_bogus_short = !short_known
                        && (is_vocative_ee
                            || vu_lemma.as_deref().is_some_and(|vu| {
                                in_closed_class("mutriyalugaram_elision_stems", vu)
                                    || lex_cache.is_attested_noun(vu)
                            }));
                    if !suppress_bogus_short {
                        if suppresses_direct {
                            matched_glide = true;
                        }
                        let s_span = UnitSpan {
                            start_byte: last.start_byte,
                            end_byte: last.end_byte,
                            start_unit: last.orig_unit,
                            end_unit: last.orig_unit + 1,
                            fused_left: false,
                            fused_right: true,
                        };
                        emit_singular_with_oblique(
                            nfc_surface,
                            slice,
                            lemma,
                            &pakuti_units,
                            Some((MorphemeSlot::Sandhi, mei, gloss, s_span)),
                            chariyai_in_seg.clone(),
                            vec![rule.to_owned()],
                            &in_rules,
                            lex_cache,
                            out,
                        );
                    }
                }
            }
        }

        if (allows_vowel_sandhi || is_vocative_ee) && !is_kku {
            // 6. *Kurriyalugaram* / *Mutriyalugaram* `உ` restoration
            if vowel_boundary && raw_units.len() >= 2 {
                let last = &raw_units[raw_units.len() - 1];
                if is_native_mei(&last.text) {
                    if let Ok(u_unit) = compose_uyirmei(&last.text, U) {
                        let prefix = join_units(&raw_units[..raw_units.len() - 1]);
                        let lemma = format!("{prefix}{u_unit}");
                        let is_kurriyal = classify_ugaram(&lemma).is_kurriyalugaram();
                        let is_mutriyal = in_closed_class("mutriyalugaram_elision_stems", &lemma);
                        let excluded = tables::OBLIQUE_RULE
                            .iter()
                            .find(|r| r.text("id") == Some("obl_kurriyalugaram_drop"))
                            .is_some_and(|r| r.texts("exceptions").any(|ex| ex == lemma));
                        let attested_kurriyal = lex_cache.is_attested_noun(&lemma);
                        let lookalike_blocked = matched_strong_oblique
                            && tables::protected_root(&lemma).is_none()
                            && !attested_kurriyal;
                        if (is_kurriyal || is_mutriyal)
                            && !excluded
                            && !lookalike_blocked
                            && (!is_weak_ao_case || attested_kurriyal)
                        {
                            let rule = if is_kurriyal {
                                "nannool_164_kurriyalugaram_elision"
                            } else {
                                "nannool_164_mutriyalugaram_elision"
                            };
                            emit_singular_with_oblique(
                                nfc_surface,
                                slice,
                                lemma,
                                &raw_units,
                                None,
                                chariyai_in_seg.clone(),
                                vec![rule.to_owned()],
                                &in_rules,
                                lex_cache,
                                out,
                            );
                        }
                    }
                }
            }
        }

        // 7. Direct stem (no oblique alternation).
        if !post_governs_oblique_without_case || !needs_oblique_increment(&raw_units) {
            if let Some(last) = raw_units.last() {
                let ends_doubled_mei = raw_units.len() >= 2
                    && is_native_mei(&last.text)
                    && raw_units[raw_units.len() - 2].text == last.text;
                if is_valid_nominal_final(&last.text) && !ends_doubled_mei {
                    let lemma = join_units(&raw_units);
                    let attested = lex_cache.is_attested_noun(&lemma);
                    let glide_blocked =
                        matched_glide && tables::protected_root(&lemma).is_none() && !attested;
                    let v_mei_blocked = last.text == V_MEI && !attested;
                    // Nannul 205: `கல்லை`, never `கலை`, is the accusative of `கல்`.
                    let undoubled_otru = vowel_boundary && is_thanikkuril_otru(&lemma);
                    // `மரங்கள்` and `மரங்களின்` before `மேல்` are plural and genitive hosts.
                    let inflected_host = post_governs_oblique_without_case
                        && !attested
                        && (peel_suffix_units(&raw_units, IN).is_some()
                            || !recover_plural_matches(&raw_units, lex_cache).is_empty());
                    let plural_or_in_lookalike = ((!has_chariyai_in
                        && matched_chariyai_in_oblique)
                        || matched_bare_plural
                        || matched_chariyai_plural)
                        && !attested;
                    let kku_glide_v_lookalike = is_kku
                        && !attested
                        && raw_units.len() >= 2
                        && compose_uyirmei(V_MEI, U)
                            .ok()
                            .is_some_and(|vu| last.text == vu)
                        && {
                            let prefix = &raw_units[..raw_units.len() - 1];
                            let glide_v_licensed = prefix
                                .last()
                                .and_then(|u| unit_vowel(&u.text))
                                .is_some_and(|v| {
                                    !matches!(v.as_str(), "\u{0B87}" | "\u{0B88}" | "\u{0B90}")
                                });
                            let short_lemma = join_units(prefix);
                            glide_v_licensed
                                && (lex_cache.is_attested_noun(&short_lemma)
                                    || tables::protected_root(&short_lemma)
                                        .is_some_and(|r| r.text("pos") == Some("noun")))
                        };
                    // `மகனுக்கு` is `மகன்` + `உக்கு`; `க்கு` follows vowel, ய, ர and ழ stems.
                    let kku_ukku_lookalike = is_kku
                        && !attested
                        && split_uyirmei_or_conjunct(&last.text).is_some_and(|(mei, uyir)| {
                            uyir == U && mei != V_MEI && is_valid_nominal_final(&mei)
                        });
                    let weak_case_blocked = (is_bare_ku
                        || (is_weak_ao_case && !has_chariyai_in && !matched_am_to_attu)
                        || (is_vocative_ee
                            && !attested
                            && tables::protected_root(&lemma)
                                .is_none_or(|r| r.text("pos") != Some("noun"))))
                        && !attested;
                    if !glide_blocked
                        && !v_mei_blocked
                        && !undoubled_otru
                        && !inflected_host
                        && !plural_or_in_lookalike
                        && !kku_glide_v_lookalike
                        && !kku_ukku_lookalike
                        && !weak_case_blocked
                    {
                        let mut rules = Vec::new();
                        if is_kku {
                            let rule = if matches!(
                                last.text.as_str(),
                                "\u{0BAF}\u{0BCD}" | "\u{0BB0}\u{0BCD}" | "\u{0BB4}\u{0BCD}"
                            ) {
                                "nannool_224_ya_ra_zha_valimigal"
                            } else {
                                "nannool_165_valimigal"
                            };
                            push_rule(&mut rules, rule);
                        }
                        emit_singular_with_oblique(
                            nfc_surface,
                            slice,
                            lemma,
                            &raw_units,
                            None,
                            chariyai_in_seg,
                            rules,
                            &in_rules,
                            lex_cache,
                            out,
                        );
                    }
                }
            }
        }
    }
}

/// Pair an unsupported `-ஐ` accusative with the citation noun that has the same spelling.
///
/// `வேலை` ('work') and `வேல்` + `ஐ` are written alike, so without other evidence the unchanged
/// word is the preferred reading. An elided `உ` (`நண்டை`) counts as evidence for the case form.
pub(super) fn unmarked_ai_noun(
    nfc_surface: &str,
    slice: &OuterSlice<'_>,
    found: &[NominalCandidate],
    lex_cache: &mut LexiconCache<'_>,
) -> Option<NominalCandidate> {
    // `சென்னை` has the shape of `கல்லை`, so doubling supports only a listed root.
    let unsupported = |cand: &NominalCandidate| {
        let lemma = &cand.analysis.lemma;
        cand.analysis.stem_source == StemSource::RuleInferred
            && (!cand.evidence.exact_construction
                || (is_thanikkuril_otru(lemma) && tables::protected_root(lemma).is_none()))
    };
    let bare_accusative = |cand: &NominalCandidate| {
        cand.analysis.features.case == Some(CaseTag::Accusative)
            && cand.analysis.lemma.ends_with('\u{0BCD}')
            && cand
                .analysis
                .segments
                .iter()
                .all(|segment| segment.slot != MorphemeSlot::Chariyai)
    };
    if !found.iter().any(bare_accusative) || !found.iter().all(unsupported) {
        return None;
    }
    let pakuti = segment_from_span(
        MorphemeSlot::Pakuti,
        slice.stem_text.clone(),
        nfc_surface,
        "root",
        span_of_units(&slice.stem_units)?,
    );
    let mut out = Vec::new();
    push_noun_candidate(
        nfc_surface,
        slice,
        slice.stem_text.clone(),
        NumberTag::Singular,
        vec![pakuti],
        Vec::new(),
        true,
        lex_cache,
        &mut out,
    );
    out.pop()
}

/// True when the citation form takes `அத்து`, `ட்டு` or `ற்று` before an oblique postposition.
fn needs_oblique_increment(units: &[UnitNode]) -> bool {
    let Some(last) = units.last() else {
        return false;
    };
    let lemma = join_units(units);
    let pattern = match last.text.as_str() {
        M if units.len() >= 3 && unit_vowel(&units[units.len() - 2].text).as_deref() == Some(A) => {
            "am_to_attu"
        }
        "\u{0B9F}\u{0BC1}" => "tu_to_ttu",
        "\u{0BB1}\u{0BC1}" => "ru_to_rru",
        _ => return false,
    };
    (pattern == "am_to_attu"
        || matches!(
            classify_ugaram(&lemma),
            UgaramClass::NedilThodar | UgaramClass::UyirThodar
        ))
        && !tables::OBLIQUE_RULE
            .iter()
            .filter(|rule| rule.text("pattern") == Some(pattern))
            .any(|rule| rule.texts("exceptions").any(|exception| exception == lemma))
}

#[allow(clippy::too_many_arguments)]
fn emit_singular_with_oblique(
    nfc_surface: &str,
    slice: &OuterSlice<'_>,
    lemma: String,
    pakuti_units: &[UnitNode],
    oblique_seg: Option<(MorphemeSlot, &str, &str, UnitSpan)>,
    chariyai_in_seg: Option<MorphemeSegment>,
    mut rules: Vec<String>,
    in_rules: &[String],
    lex_cache: &mut LexiconCache<'_>,
    out: &mut Vec<NominalCandidate>,
) {
    let attested = lex_cache.is_attested_noun(&lemma);
    if is_pronoun_or_oblique(&lemma) && !attested {
        return;
    }
    if Letters::new(&lemma).count() == 1 && tables::protected_root(&lemma).is_none() && !attested {
        return;
    }
    let Some(pakuti_span) = span_of_units(pakuti_units) else {
        return;
    };
    let mut segments = vec![segment_from_span(
        MorphemeSlot::Pakuti,
        lemma.clone(),
        nfc_surface,
        "root",
        pakuti_span,
    )];
    let has_oblique = oblique_seg.is_some();
    if let Some((slot, underlying, gloss, span)) = oblique_seg {
        segments.push(segment_from_span(
            slot,
            underlying,
            nfc_surface,
            gloss,
            span,
        ));
    }
    if let Some(in_seg) = chariyai_in_seg {
        segments.push(in_seg);
    }
    for r in in_rules {
        push_rule(&mut rules, r);
    }
    push_noun_candidate(
        nfc_surface,
        slice,
        lemma,
        NumberTag::Singular,
        segments,
        rules,
        has_oblique,
        lex_cache,
        out,
    );
}

#[allow(clippy::too_many_arguments)]
fn push_noun_candidate(
    nfc_surface: &str,
    slice: &OuterSlice<'_>,
    lemma: String,
    number: NumberTag,
    segments: Vec<MorphemeSegment>,
    rules: Vec<String>,
    exact_construction: bool,
    lex_cache: &mut LexiconCache<'_>,
    out: &mut Vec<NominalCandidate>,
) {
    let attested = lex_cache.is_attested_noun(&lemma);
    let stem_source = if attested {
        StemSource::LexiconVerified
    } else {
        StemSource::RuleInferred
    };
    let (case_number, case_tag, case_ao) = match slice.case.as_ref() {
        Some(c) => (c.case_number, c.case_tag, c.analysis_only),
        None => (1, crate::CaseTag::Nominative, false),
    };
    out.push(build_nominal_candidate(
        nfc_surface,
        lemma,
        PosTag::Noun,
        stem_source,
        number,
        case_number,
        case_tag,
        segments,
        rules,
        slice,
        case_ao,
        exact_construction,
    ));
}

fn is_pronoun_or_oblique(lemma: &str) -> bool {
    if tables::pronoun(lemma).is_some() {
        return true;
    }
    tables::PRONOUN.iter().any(|row| {
        row.texts("oblique_stems").any(|s| s == lemma)
            || row.texts("analysis_only_obliques").any(|s| s == lemma)
    })
}

fn restore_am_to_attu(raw_units: &[UnitNode]) -> Option<(String, Vec<UnitNode>, UnitSpan)> {
    let n = raw_units.len();
    if n < 4 {
        return None;
    }
    let last = &raw_units[n - 1];
    let prev = &raw_units[n - 2];
    if prev.text != "\u{0BA4}\u{0BCD}" || prev.fused_right {
        return None;
    }
    let valid_end = if last.fused_right {
        last.text == "\u{0BA4}\u{0BCD}"
    } else {
        last.text == "\u{0BA4}\u{0BC1}"
    };
    if !valid_end {
        return None;
    }
    let prefix = &raw_units[..n - 2];
    let prefix_last = prefix.last()?;
    if unit_vowel(&prefix_last.text).as_deref() != Some(A) {
        return None;
    }
    let lemma = format!("{}{M}", join_units(prefix));
    let rule = tables::OBLIQUE_RULE
        .iter()
        .find(|r| r.text("id") == Some("obl_am_to_attu"))?;
    if rule.texts("exceptions").any(|ex| ex == lemma) {
        return None;
    }
    let span = UnitSpan {
        start_byte: prev.start_byte,
        end_byte: last.end_byte,
        start_unit: prev.orig_unit,
        end_unit: last.orig_unit + 1,
        fused_left: false,
        fused_right: last.fused_right,
    };
    Some((lemma, prefix.to_vec(), span))
}

fn restore_doubled_u(
    raw_units: &[UnitNode],
    mei: &str,
    rule_id: &str,
) -> Option<(String, Vec<UnitNode>, UnitSpan)> {
    let n = raw_units.len();
    if n < 3 {
        return None;
    }
    let u_unit = compose_uyirmei(mei, U).ok()?;
    let last = &raw_units[n - 1];
    let prev = &raw_units[n - 2];
    if prev.text != mei || prev.fused_right {
        return None;
    }
    let valid_end = if last.fused_right {
        last.text == mei
    } else {
        last.text == u_unit
    };
    if !valid_end {
        return None;
    }
    let prefix = &raw_units[..n - 2];
    if prefix.is_empty() {
        return None;
    }
    let lemma = format!("{}{u_unit}", join_units(prefix));
    if !matches!(
        classify_ugaram(&lemma),
        UgaramClass::NedilThodar | UgaramClass::UyirThodar
    ) {
        return None;
    }
    let rule = tables::OBLIQUE_RULE
        .iter()
        .find(|r| r.text("id") == Some(rule_id))?;
    if rule.texts("exceptions").any(|ex| ex == lemma) {
        return None;
    }
    let span = UnitSpan {
        start_byte: prev.start_byte,
        end_byte: last.end_byte,
        start_unit: prev.orig_unit,
        end_unit: last.orig_unit + 1,
        fused_left: false,
        fused_right: last.fused_right,
    };
    Some((lemma, prefix.to_vec(), span))
}
