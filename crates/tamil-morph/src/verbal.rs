//! Crate-internal construction-specific 6-part *Pagu-padham* verbal analyzer
//! (`senthamizh-v1`).
//!
//! Covers simple finite tenses, periphrastic negatives (`வில்லை`, `மாட்டு`), neuter
//! negative `-ஆது`, non-finite forms, participial nouns (with outer nominal case/plural/
//! postposition/clitic delegation), imperatives, optatives, modal `-லாம்`, defective
//! literary verbs, and complement-licensed auxiliary chains (`<= 2` non-final links).

mod chains;
mod constructions;

use std::collections::{BTreeMap, BTreeSet};

use tamil_core::audit_tamil_text_light;
use tamil_lexicon::LexiconStore;

use crate::clitic::{
    peel_clitics_for_hosts_with_budget, CliticCandidate, CliticHost, HostMask, SearchBudget,
};
use crate::lexicon_bridge::{LexiconBudget, VerbClassResolution};
use crate::nominal::append_clitics_to_segments;
use crate::nominal::units::{
    collect_units, host_units_from_clitic, is_pure_tamil_token, push_rule, UnitNode,
};
use crate::stem::verb::verb_index;
use crate::{
    AnalysisEvidence, GrammaticalFeatures, MoodTag, MorphAnalysis, MorphemeSlot, PngTag, Polarity,
    PosTag, StemSource, VerbalConstruction, HARD_MAX_ANALYSES, MAX_CHART_STATES, MAX_CLITIC_LAYERS,
    MAX_INVERSE_PROPOSALS, MAX_MORPH_INPUT_BYTES,
};

use chains::{collect_auxiliary_chains, extract_aux_lemmas};
use constructions::{
    collect_bare_imperative, collect_constructions, collect_defective, collect_participial_nouns,
    ConstructionMatch, StemRole, VerbalHostMask,
};

/// Per-call bounded search limits for verbal candidate generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VerbalSearchOptions {
    pub max_proposals: usize,
    pub max_states: usize,
    pub max_clitics: usize,
}

impl Default for VerbalSearchOptions {
    fn default() -> Self {
        Self {
            max_proposals: MAX_INVERSE_PROPOSALS,
            max_states: MAX_CHART_STATES,
            max_clitics: MAX_CLITIC_LAYERS,
        }
    }
}

/// One complete verbal analysis paired with its non-serialized ranking evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VerbalCandidate {
    pub analysis: MorphAnalysis,
    pub evidence: AnalysisEvidence,
}

/// Bounded verbal candidate output consumed by the `T024` chart coordinator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VerbalCandidatesResult {
    pub candidates: Vec<VerbalCandidate>,
    pub truncated: bool,
}

/// Produce bounded, deduplicated, deterministically ranked verbal candidates for an NFC token.
#[cfg(test)]
pub(crate) fn analyze_verbal_candidates(
    nfc_surface: &str,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    options: VerbalSearchOptions,
) -> VerbalCandidatesResult {
    let mut search_budget = SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS);
    analyze_verbal_candidates_with_budget(nfc_surface, lexicon, budget, &mut search_budget, options)
}

/// Produce bounded, deduplicated, deterministically ranked verbal candidates while sharing
/// chart-state, inverse-proposal, and lexicon budgets with the chart coordinator.
pub(crate) fn analyze_verbal_candidates_with_budget(
    nfc_surface: &str,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    search_budget: &mut SearchBudget,
    options: VerbalSearchOptions,
) -> VerbalCandidatesResult {
    if nfc_surface.is_empty()
        || nfc_surface.len() > MAX_MORPH_INPUT_BYTES
        || !audit_tamil_text_light(nfc_surface).is_nfc
    {
        return VerbalCandidatesResult {
            candidates: Vec::new(),
            truncated: false,
        };
    }

    let orig_units = collect_units(nfc_surface);
    if !is_pure_tamil_token(nfc_surface, &orig_units) {
        return VerbalCandidatesResult {
            candidates: Vec::new(),
            truncated: false,
        };
    }

    let max_proposals = options.max_proposals.clamp(1, MAX_INVERSE_PROPOSALS);
    let max_states = options.max_states.clamp(1, MAX_CHART_STATES);
    let max_clitics = options.max_clitics.min(MAX_CLITIC_LAYERS);

    let verbal_hosts = HostMask::from_host(CliticHost::VerbFinite)
        .union(HostMask::from_host(CliticHost::VerbConditional))
        .union(HostMask::from_host(CliticHost::VerbNonfinite))
        .union(HostMask::from_host(CliticHost::ParticipialNoun));
    let Ok(peel) = peel_clitics_for_hosts_with_budget(
        nfc_surface,
        verbal_hosts,
        max_clitics,
        HARD_MAX_ANALYSES,
        search_budget,
    ) else {
        return VerbalCandidatesResult {
            candidates: Vec::new(),
            truncated: false,
        };
    };

    let mut truncated = peel.truncated || budget.is_truncated() || search_budget.is_truncated();

    let index = verb_index();
    let mut cache: BTreeMap<String, VerbClassResolution> = BTreeMap::new();
    let whole_defective_lemmas: BTreeSet<&'static str> = index
        .defective
        .get(nfc_surface)
        .map(|entries| entries.iter().map(|e| e.lemma).collect())
        .unwrap_or_default();
    let mut raw_candidates: Vec<VerbalCandidate> = Vec::new();
    let mut states_visited = 0usize;

    'outer: for entry in &peel.candidates {
        let Some(host_units) = host_units_from_clitic(&orig_units, &entry.candidate) else {
            continue;
        };
        if states_visited >= max_states || raw_candidates.len() >= max_proposals * 4 {
            truncated = true;
            break 'outer;
        }
        if !search_budget.try_visit_state() {
            truncated = true;
            break 'outer;
        }
        states_visited += 1;

        let host_mask = VerbalHostMask {
            finite: entry.hosts.contains(CliticHost::VerbFinite),
            conditional: entry.hosts.contains(CliticHost::VerbConditional),
            nonfinite: entry.hosts.contains(CliticHost::VerbNonfinite),
        };

        let mut aux_states_exhausted = false;
        if host_mask.finite || host_mask.conditional || host_mask.nonfinite {
            let before = raw_candidates.len();
            aux_states_exhausted = collect_verb_host_candidates(
                nfc_surface,
                &host_units,
                &entry.candidate,
                host_mask,
                &whole_defective_lemmas,
                index,
                lexicon,
                budget,
                search_budget,
                &mut states_visited,
                max_states,
                &mut cache,
                &mut raw_candidates,
            );
            let produced = raw_candidates.len().saturating_sub(before);
            let mut accepted = 0usize;
            for _ in 0..produced {
                if search_budget.try_propose() {
                    accepted += 1;
                } else {
                    raw_candidates.truncate(before + accepted);
                    truncated = true;
                    break 'outer;
                }
            }
        }

        if aux_states_exhausted {
            truncated = true;
            break 'outer;
        }

        if entry.hosts.contains(CliticHost::ParticipialNoun) {
            let before = raw_candidates.len();
            let pn_res = collect_participial_nouns(
                nfc_surface,
                &host_units,
                &entry.candidate,
                index,
                lexicon,
                budget,
                search_budget,
                &mut states_visited,
                max_states,
                before,
                max_proposals,
                &mut cache,
            );
            if pn_res.truncated {
                truncated = true;
            }
            for (analysis, evidence) in pn_res.candidates {
                raw_candidates.push(VerbalCandidate { analysis, evidence });
            }
            let produced = raw_candidates.len().saturating_sub(before);
            let mut accepted = 0usize;
            for _ in 0..produced {
                if search_budget.try_propose() {
                    accepted += 1;
                } else {
                    raw_candidates.truncate(before + accepted);
                    truncated = true;
                    break 'outer;
                }
            }
            if pn_res.states_exhausted || pn_res.truncated {
                truncated = true;
                break 'outer;
            }
        }
    }

    if budget.is_truncated() || search_budget.is_truncated() {
        truncated = true;
    }

    // Prefer attested/curated verbal paradigms over speculative `rule_inferred` stems.
    if raw_candidates
        .iter()
        .any(|c| c.analysis.stem_source != StemSource::RuleInferred)
    {
        raw_candidates.retain(|c| c.analysis.stem_source != StemSource::RuleInferred);
    }

    // Suppress classical 3pl neuter `-அ` (`analysis_only`) when affirmative `Peyarecham` `-அ` matches.
    let peyarecham_keys: BTreeSet<(
        String,
        Option<crate::TenseTag>,
        Option<crate::VerbClassInfo>,
    )> = raw_candidates
        .iter()
        .filter(|c| {
            c.analysis.features.construction == Some(VerbalConstruction::NonFinite)
                && c.analysis.features.mood == Some(MoodTag::Peyarecham)
                && c.analysis.features.polarity == Some(Polarity::Affirmative)
        })
        .map(|c| {
            (
                c.analysis.lemma.clone(),
                c.analysis.features.tense,
                c.analysis.features.verb_class,
            )
        })
        .collect();
    if !peyarecham_keys.is_empty() {
        raw_candidates.retain(|c| {
            !(c.evidence.analysis_only
                && c.analysis.features.construction == Some(VerbalConstruction::SimpleFinite)
                && c.analysis.features.png == Some(PngTag::ThirdPlNeut)
                && peyarecham_keys.contains(&(
                    c.analysis.lemma.clone(),
                    c.analysis.features.tense,
                    c.analysis.features.verb_class,
                )))
        });
    }

    // Suppress `clitic_ee` kurriyalugaram readings (`-ஆது + ஏ`) when bare negative imperative (`-ஆதே`) matches.
    let bare_neg_imp_lemmas: BTreeSet<String> = raw_candidates
        .iter()
        .filter(|c| {
            c.analysis.features.construction == Some(VerbalConstruction::Imperative)
                && c.analysis.features.polarity == Some(Polarity::Negative)
                && c.analysis.features.clitics.is_empty()
        })
        .map(|c| c.analysis.lemma.clone())
        .collect();
    if !bare_neg_imp_lemmas.is_empty() {
        raw_candidates.retain(|c| {
            !(c.analysis.features.polarity == Some(Polarity::Negative)
                && matches!(
                    c.analysis.features.construction,
                    Some(VerbalConstruction::NeuterNegativeAatu | VerbalConstruction::NonFinite)
                )
                && c.analysis.features.clitics.as_slice() == ["\u{0B8F}"]
                && c.analysis
                    .punarchi_rules
                    .iter()
                    .any(|r| r == "nannool_164_kurriyalugaram_elision")
                && bare_neg_imp_lemmas.contains(&c.analysis.lemma))
        });
    }

    // Deduplicate by grammatical identity, retaining strongest evidence / minimal segments.
    raw_candidates.sort_by(|a, b| {
        a.analysis.compare_identity(&b.analysis).then_with(|| {
            a.evidence
                .compare_duplicate(&a.analysis, b.evidence, &b.analysis)
        })
    });
    let mut deduped: Vec<VerbalCandidate> = Vec::with_capacity(raw_candidates.len());
    for cand in raw_candidates {
        if deduped
            .last()
            .is_some_and(|prev| prev.analysis.compare_identity(&cand.analysis).is_eq())
        {
            continue;
        }
        deduped.push(cand);
    }

    deduped.sort_by(|a, b| a.evidence.compare(&a.analysis, b.evidence, &b.analysis));
    if deduped.len() > max_proposals {
        deduped.truncate(max_proposals);
        truncated = true;
    }

    VerbalCandidatesResult {
        candidates: deduped,
        truncated,
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_verb_host_candidates(
    nfc_surface: &str,
    host_units: &[UnitNode],
    clitic_cand: &CliticCandidate,
    mask: VerbalHostMask,
    whole_defective_lemmas: &BTreeSet<&'static str>,
    index: &'static crate::stem::verb::VerbIndex,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    search_budget: &mut SearchBudget,
    states_visited: &mut usize,
    max_states: usize,
    cache: &mut BTreeMap<String, VerbClassResolution>,
    out: &mut Vec<VerbalCandidate>,
) -> bool {
    let (defective_matches, defective_lemmas) =
        collect_defective(nfc_surface, host_units, mask, index, lexicon, budget, cache);
    let defective_set: BTreeSet<&str> = defective_lemmas.into_iter().collect();

    for m in defective_matches {
        out.push(finalize_verb_match(nfc_surface, m, clitic_cand));
    }

    let mut regular_and_chain: Vec<ConstructionMatch> = Vec::new();
    if mask.finite && clitic_cand.clitics.is_empty() {
        regular_and_chain.extend(collect_bare_imperative(
            nfc_surface,
            host_units,
            lexicon,
            budget,
            cache,
        ));
    }
    regular_and_chain.extend(collect_constructions(
        nfc_surface,
        host_units,
        mask,
        StemRole::MainVerb,
        index,
        lexicon,
        budget,
        cache,
    ));
    let aux_res = collect_auxiliary_chains(
        nfc_surface,
        host_units,
        mask,
        clitic_cand.clitics.is_empty(),
        index,
        lexicon,
        budget,
        search_budget,
        states_visited,
        max_states,
        cache,
    );
    regular_and_chain.extend(aux_res.matches);

    for m in regular_and_chain {
        // Prefer declared defective cell over regular alternatives for the same lemma & exact host cell.
        if defective_set.contains(m.lemma.as_str())
            || (!clitic_cand.clitics.is_empty()
                && whole_defective_lemmas.contains(m.lemma.as_str()))
        {
            continue;
        }
        out.push(finalize_verb_match(nfc_surface, m, clitic_cand));
    }

    aux_res.states_exhausted
}

fn finalize_verb_match(
    nfc_surface: &str,
    m: ConstructionMatch,
    clitic_cand: &CliticCandidate,
) -> VerbalCandidate {
    let auxiliaries = extract_aux_lemmas(&m);
    let mut segments = m.segments;
    let mut rules = m.rules;
    let (clitics, clitic_ao) =
        append_clitics_to_segments(nfc_surface, clitic_cand, &mut segments, &mut rules);
    order_verbal_rules(
        &mut rules,
        m.construction == VerbalConstruction::AuxiliaryChain,
    );

    let affix_layers = segments
        .iter()
        .filter(|seg| !matches!(seg.slot, MorphemeSlot::Pakuti | MorphemeSlot::Sandhi))
        .count();

    let features = GrammaticalFeatures {
        construction: Some(m.construction),
        verb_class: Some(m.verb_class),
        verb_class_source: Some(m.verb_class_source),
        tense: m.tense,
        polarity: Some(m.polarity),
        mood: Some(m.mood),
        png: m.png,
        auxiliaries,
        clitics,
        ..GrammaticalFeatures::default()
    };

    let evidence = AnalysisEvidence {
        exact_pos_match: m.stem_source == StemSource::LexiconVerified,
        analysis_only: m.analysis_only || clitic_ao,
        exact_construction: m.exact_construction,
        affix_layers,
    };

    VerbalCandidate {
        analysis: MorphAnalysis {
            lemma: m.lemma,
            pos: PosTag::Verb,
            stem_source: m.stem_source,
            features,
            segments,
            punarchi_rules: rules,
        },
        evidence,
    }
}

pub(crate) fn order_verbal_rules(rules: &mut Vec<String>, is_chain: bool) {
    fn rank(rule: &str, is_chain: bool) -> u8 {
        match rule {
            "nannool_164_kurriyalugaram_elision" => 0,
            "nannool_164_mutriyalugaram_elision" => 1,
            "nannool_205_thanikkuril_otru" => 2,
            "nannool_162_udambadumei_v" => 3,
            "nannool_162_udambadumei_y" => 4,
            "nannool_165_valimigal" | "nannool_224_ya_ra_zha_valimigal" => 5,
            "nannool_204_udalmel_uyir" => {
                if is_chain {
                    7
                } else {
                    6
                }
            }
            "nannool_227_la_lla_nasal_mutation" | "nannool_227_la_lla_stop_mutation" => {
                if is_chain {
                    6
                } else {
                    7
                }
            }
            _ => 8,
        }
    }
    let mut deduped: Vec<String> = Vec::with_capacity(rules.len());
    for r in rules.drain(..) {
        push_rule(&mut deduped, &r);
    }
    deduped.sort_by_key(|r| rank(r, is_chain));
    *rules = deduped;
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::Value;
    use tamil_lexicon::{
        build_compact_pack, CompactEntry, CompactPackInput, PackRegistry, PackTier,
    };
    use tamil_norm::normalize_nfc;
    use tamil_punarchi::phonology::contains_joiner;

    use crate::{AnalyzeResult, CaseTag, MorphProfile};

    const T011_VERB_IDS: &[&str] = &[
        "morph_clitic_vandaalum_analyze",
        "morph_clitic_vandaanaam_analyze",
        "morph_clitic_padikkalaamaa_analyze",
        "morph_clitic_sl_vandeeroo_analyze",
        "morph_tier1_padittaarkal_analyze",
        "morph_tier1_seitaan_analyze",
        "morph_tier2_coarse_class3_pack",
        "morph_tier2_coarse_class6_pack",
        "morph_tier3_rule_inferred_minukkinaan",
        "morph_tier1_dual_theer_intr",
        "morph_tier1_dual_theer_tr",
        "morph_tier2_dual_theer_tr_pack",
        "morph_tier1_dual_ser_intr",
        "morph_tier1_dual_ser_tr",
        "morph_tier1_dual_ser_ambig_stem",
    ];

    fn synthetic_verb_and_noun_registry() -> PackRegistry {
        let verb_entries = [("மினுக்கு", "3"), ("ஒதுங்கு", "3"), ("சலி", "6"), ("தீர்", "2")]
            .into_iter()
            .enumerate()
            .map(|(index, (headword, verb_class))| CompactEntry {
                entry_id: format!("t023_verb_{index}"),
                headword: headword.to_owned(),
                pos: Some("VERB".to_owned()),
                verb_class: Some(verb_class.to_owned()),
                source_id: "tamil-morph-test-fixture".to_owned(),
                ..CompactEntry::default()
            });
        let noun_entries = [
            "மரம்",
            "ராஜா",
            "கை",
            "பூ",
            "கல்",
            "கூடு",
            "கக்கூசு",
            "தொறவல்",
            "கதிரை",
            "குசினி",
            "கந்தோர்",
        ]
        .into_iter()
        .enumerate()
        .map(|(index, headword)| CompactEntry {
            entry_id: format!("t023_noun_{index}"),
            headword: headword.to_owned(),
            pos: Some("NOUN".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        });
        let input = CompactPackInput {
            pack_id: "morph_analyze_t023_verbs".to_owned(),
            pack_tier: PackTier::VerifiedOpen,
            rights_status: "test-fixture".to_owned(),
            license: "Apache-2.0".to_owned(),
            dataset_version: "test-fixture-1".to_owned(),
            description: "Synthetic verbal unit test fixture".to_owned(),
            source_ids: vec!["tamil-morph-test-fixture".to_owned()],
            attribution_notice: "Synthetic test fixture".to_owned(),
            entries: verb_entries.chain(noun_entries).collect(),
            relations: Vec::new(),
            build_folded_index: false,
        };
        let bytes = build_compact_pack(&input).unwrap();
        let mut reg = PackRegistry::new();
        reg.load_pack_bytes(bytes).unwrap();
        reg
    }

    fn is_verb_row(row: &Value) -> bool {
        row["op"] == "morph_analyze"
            && row["id"].as_str().is_some_and(|id| {
                T011_VERB_IDS.contains(&id)
                    || (id.starts_with("morph_analyze_verb_")
                        && row["tags"]
                            .as_array()
                            .is_some_and(|tags| tags.iter().any(|tag| tag == "verb")))
            })
    }

    #[test]
    fn verbal_candidates_match_all_155_golden_rows() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/golden/morph_v01.jsonl");
        let raw = std::fs::read_to_string(&path).unwrap();
        let rows: Vec<Value> = raw
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(is_verb_row)
            .collect();
        assert_eq!(rows.len(), 155);

        let registry = synthetic_verb_and_noun_registry();
        let mut mismatches = Vec::new();

        for row in &rows {
            let id = row["id"].as_str().unwrap();
            let input = &row["input"];
            let word = input["word"].as_str().unwrap();
            let use_lexicon = input
                .get("use_lexicon")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let max_analyses = input
                .get("max_analyses")
                .and_then(Value::as_u64)
                .map_or(crate::DEFAULT_MAX_ANALYSES, |n| {
                    (n as usize).clamp(1, HARD_MAX_ANALYSES)
                });
            let store = use_lexicon.then_some(&registry as &dyn LexiconStore);

            let nfc = if contains_joiner(word) {
                word.to_owned()
            } else {
                normalize_nfc(word)
            };
            let mut lex_budget = LexiconBudget::default();
            let mut search_budget = SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS);
            let res = analyze_verbal_candidates_with_budget(
                &nfc,
                store,
                &mut lex_budget,
                &mut search_budget,
                VerbalSearchOptions::default(),
            );
            let mut analyses: Vec<MorphAnalysis> =
                res.candidates.into_iter().map(|c| c.analysis).collect();
            let mut truncated = res.truncated;
            if analyses.len() > max_analyses {
                analyses.truncate(max_analyses);
                truncated = true;
            }
            let actual = AnalyzeResult {
                profile: MorphProfile::SenthamizhV1,
                surface: nfc,
                truncated,
                analyses,
            };
            let expected: AnalyzeResult = serde_json::from_value(row["expected"].clone()).unwrap();
            if actual != expected {
                mismatches.push(format!(
                    "{id} ({word}):\n  actual:   {}\n  expected: {}",
                    serde_json::to_string(&actual).unwrap(),
                    serde_json::to_string(&expected).unwrap()
                ));
            }
        }

        assert!(
            mismatches.is_empty(),
            "verbal golden mismatches ({} of 155):\n{}",
            mismatches.len(),
            mismatches.join("\n")
        );
    }

    #[test]
    fn verbal_guards_and_budget_limits() {
        let mut lex_budget = LexiconBudget::default();
        let res =
            analyze_verbal_candidates("", None, &mut lex_budget, VerbalSearchOptions::default());
        assert!(res.candidates.is_empty());
        assert!(!res.truncated);

        let mut tight_budget = SearchBudget::new(1, MAX_INVERSE_PROPOSALS);
        let limited = analyze_verbal_candidates_with_budget(
            "படித்துக்கொண்டிருக்கிறான்",
            None,
            &mut lex_budget,
            &mut tight_budget,
            VerbalSearchOptions::default(),
        );
        assert!(limited.truncated);
    }

    #[test]
    fn participial_noun_cases_plurals_and_alignment() {
        use tamil_core::Letters;
        let check_align = |surface: &str, segs: &[crate::MorphemeSegment]| {
            let mut offsets = vec![0];
            offsets.extend(Letters::new(surface).scan(0, |off, l| {
                *off += l.len();
                Some(*off)
            }));
            let mut prev: Option<&crate::MorphemeSegment> = None;
            for (idx, seg) in segs.iter().enumerate() {
                assert_eq!(
                    offsets.get(seg.start_unit).copied(),
                    Some(seg.start_byte),
                    "{surface} seg {idx}"
                );
                assert_eq!(
                    offsets.get(seg.end_unit).copied(),
                    Some(seg.end_byte),
                    "{surface} seg {idx}"
                );
                assert_eq!(
                    surface.get(seg.start_byte..seg.end_byte),
                    Some(seg.surface.as_str()),
                    "{surface} seg {idx}"
                );
                if let Some(p) = prev {
                    assert_eq!(p.fused_right, seg.fused_left, "{surface} seg {idx}");
                    assert_eq!(
                        seg.start_unit + usize::from(p.fused_right),
                        p.end_unit,
                        "{surface} seg {idx}"
                    );
                    assert!(
                        !(seg.fused_left && seg.fused_right && seg.start_unit + 1 == seg.end_unit),
                        "{surface} seg {idx} triple fusion"
                    );
                } else {
                    assert_eq!(seg.start_unit, 0, "{surface} seg 0");
                    assert!(!seg.fused_left, "{surface} seg 0");
                }
                prev = Some(seg);
            }
            let last = prev.unwrap();
            assert!(
                !last.fused_right && last.end_unit == offsets.len() - 1,
                "{surface} end"
            );
        };

        let mut lex_budget = LexiconBudget::default();
        for (word, expected_case, expected_nom) in [
            ("படித்ததனை", CaseTag::Accusative, "அது"),
            ("படித்ததற்கு", CaseTag::Dative, "அது"),
            ("படித்தவற்றை", CaseTag::Accusative, "அவை"),
            ("படித்தவைகள்", CaseTag::Nominative, "அவை"),
            ("படித்தவர்களிடம்", CaseTag::Locative, "அவர்கள்"),
            ("படித்தவளுடைய", CaseTag::Genitive, "அவள்"),
        ] {
            let res = analyze_verbal_candidates(
                word,
                None,
                &mut lex_budget,
                VerbalSearchOptions::default(),
            );
            assert!(!res.candidates.is_empty(), "{word}: expected candidate");
            let found = res.candidates.iter().find(|c| {
                c.analysis.features.construction == Some(VerbalConstruction::ParticipialNoun)
                    && c.analysis.features.case == Some(expected_case)
                    && c.analysis.features.nominalizer.as_deref() == Some(expected_nom)
            });
            assert!(
                found.is_some(),
                "{word}: missing expected PN reading in {res:?}"
            );
            for c in &res.candidates {
                check_align(word, &c.analysis.segments);
            }
        }
    }

    struct CountingLexicon<'a> {
        inner: &'a PackRegistry,
        queries: std::sync::Mutex<Vec<String>>,
    }

    impl<'a> CountingLexicon<'a> {
        fn new(inner: &'a PackRegistry) -> Self {
            Self {
                inner,
                queries: std::sync::Mutex::new(Vec::new()),
            }
        }

        fn queries(&self) -> Vec<String> {
            self.queries.lock().unwrap().clone()
        }
    }

    impl LexiconStore for CountingLexicon<'_> {
        fn list_packs(&self) -> Vec<tamil_lexicon::CompactPackSummary> {
            self.inner.list_packs()
        }

        fn search_english(
            &self,
            query: &str,
            options: &tamil_lexicon::PrefixSearchOptions,
        ) -> Result<tamil_lexicon::PrefixSearchResult, String> {
            self.inner.search_english(query, options)
        }

        fn contains_word(&self, word: &str, scope: &tamil_lexicon::QueryScope) -> bool {
            self.inner.contains_word(word, scope)
        }

        fn lookup_compact(
            &self,
            word: &str,
            scope: &tamil_lexicon::QueryScope,
        ) -> Result<tamil_lexicon::CompactLookupResult, String> {
            self.queries.lock().unwrap().push(word.to_owned());
            self.inner.lookup_compact(word, scope)
        }

        fn prefix_search(
            &self,
            prefix: &str,
            options: &tamil_lexicon::PrefixSearchOptions,
        ) -> Result<tamil_lexicon::PrefixSearchResult, String> {
            self.inner.prefix_search(prefix, options)
        }

        fn lookup_relations(
            &self,
            word: &str,
            scope: &tamil_lexicon::QueryScope,
        ) -> Result<tamil_lexicon::RelationsResult, String> {
            self.inner.lookup_relations(word, scope)
        }

        fn fuzzy_search(
            &self,
            word: &str,
            max_distance: u32,
            options: &tamil_lexicon::PrefixSearchOptions,
        ) -> Result<tamil_lexicon::FuzzySearchResult, String> {
            self.inner.fuzzy_search(word, max_distance, options)
        }

        fn longest_prefix_matches(
            &self,
            word: &str,
            scope: &tamil_lexicon::QueryScope,
        ) -> Result<Vec<String>, String> {
            self.inner.longest_prefix_matches(word, scope)
        }
    }

    #[test]
    fn participial_noun_state_cap_prevents_slice_expansion_and_lookup_bypass() {
        let registry = synthetic_verb_and_noun_registry();

        // 1. Baseline: Tier 2 verb `சலி` ("சலித்தவர்களுக்கு") resolves via lexicon on outer dative slice.
        let full_store = CountingLexicon::new(&registry);
        let mut full_lex = LexiconBudget::default();
        let mut full_search = SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS);
        let full_res = analyze_verbal_candidates_with_budget(
            "சலித்தவர்களுக்கு",
            Some(&full_store),
            &mut full_lex,
            &mut full_search,
            VerbalSearchOptions::default(),
        );
        assert!(full_store.queries().iter().any(|q| q == "சலி"));
        assert!(
            full_res.candidates.iter().any(|c| {
                c.analysis.lemma == "சலி"
                    && c.analysis.stem_source == StemSource::LexiconVerified
                    && c.analysis.features.construction == Some(VerbalConstruction::ParticipialNoun)
                    && c.analysis.features.case == Some(CaseTag::Dative)
            }),
            "expected Tier 2 participial noun reading in {full_res:?}"
        );

        // 2. State cap = 2 (1 clitic peel + 1 outer entry): 0 states left for aux/PN -> no PN expansion, no `சலி` lookup.
        let capped2_store = CountingLexicon::new(&registry);
        let mut capped2_lex = LexiconBudget::default();
        let mut capped2_search = SearchBudget::new(2, MAX_INVERSE_PROPOSALS);
        let capped2_res = analyze_verbal_candidates_with_budget(
            "சலித்தவர்களுக்கு",
            Some(&capped2_store),
            &mut capped2_lex,
            &mut capped2_search,
            VerbalSearchOptions::default(),
        );
        assert!(capped2_res.truncated);
        assert!(capped2_search.is_truncated());
        assert_eq!(capped2_search.states_used(), 2);
        assert!(!capped2_store.queries().iter().any(|q| q == "சலி"));
        assert!(capped2_res.candidates.is_empty());

        // 3. State cap = 4 (1 clitic + 1 outer + 1 aux split + 1 bare PN slice 0): dative slice 1 is not expanded.
        let capped4_store = CountingLexicon::new(&registry);
        let mut capped4_lex = LexiconBudget::default();
        let mut capped4_search = SearchBudget::new(4, MAX_INVERSE_PROPOSALS);
        let capped4_res = analyze_verbal_candidates_with_budget(
            "சலித்தவர்களுக்கு",
            Some(&capped4_store),
            &mut capped4_lex,
            &mut capped4_search,
            VerbalSearchOptions::default(),
        );
        assert!(capped4_res.truncated);
        assert!(capped4_search.is_truncated());
        assert_eq!(capped4_search.states_used(), 4);
        assert!(!capped4_store.queries().iter().any(|q| q == "சலி"));
        assert!(!capped4_res
            .candidates
            .iter()
            .any(|c| c.analysis.features.case == Some(CaseTag::Dative)));

        // 4. Local VerbalSearchOptions::max_states = 1 stops PN expansion without poisoning shared SearchBudget.
        let local_store = CountingLexicon::new(&registry);
        let mut local_lex = LexiconBudget::default();
        let mut shared_search = SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS);
        let local_res = analyze_verbal_candidates_with_budget(
            "சலித்தவர்களுக்கு",
            Some(&local_store),
            &mut local_lex,
            &mut shared_search,
            VerbalSearchOptions {
                max_states: 1,
                ..VerbalSearchOptions::default()
            },
        );
        assert!(local_res.truncated);
        assert!(!shared_search.is_truncated());
        assert!(!local_store.queries().iter().any(|q| q == "சலி"));
        assert!(local_res.candidates.is_empty());

        // 5. Prior auxiliary/host state exhaustion ("சலிப்பவர்களுக்கு" splits on `ப` then `வ`) aborts before PN slices/lookups.
        let aux_store = CountingLexicon::new(&registry);
        let mut aux_lex = LexiconBudget::default();
        let mut aux_search = SearchBudget::new(3, MAX_INVERSE_PROPOSALS);
        let aux_res = analyze_verbal_candidates_with_budget(
            "சலிப்பவர்களுக்கு",
            Some(&aux_store),
            &mut aux_lex,
            &mut aux_search,
            VerbalSearchOptions::default(),
        );
        assert!(aux_res.truncated);
        assert!(aux_search.is_truncated());
        assert_eq!(aux_search.states_used(), 3);
        assert!(!aux_store.queries().iter().any(|q| q == "சலி"));
        assert!(aux_res.candidates.is_empty());
    }

    #[test]
    fn clitic_layer_cap_preserves_in_budget_verbal_and_participial_readings() {
        let mut lex_budget = LexiconBudget::default();

        // 1. Direct clitic layer cap in verbal peel (`படிக்காதே` + `ஆம்`, hitting cap on inner `ஏ`).
        let mut search1 = SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS);
        let res1 = analyze_verbal_candidates_with_budget(
            "படிக்காதேயாம்",
            None,
            &mut lex_budget,
            &mut search1,
            VerbalSearchOptions {
                max_clitics: 1,
                ..VerbalSearchOptions::default()
            },
        );
        assert!(res1.truncated);
        assert!(search1.is_truncated());
        assert!(
            res1.candidates.iter().any(|c| {
                c.analysis.lemma == "படி"
                    && c.analysis.features.construction == Some(VerbalConstruction::Imperative)
                    && c.analysis.features.polarity == Some(Polarity::Negative)
                    && c.analysis.features.clitics.as_slice() == ["ஆம்"]
            }),
            "expected legal 1-clitic reading to survive clitic-layer cap in {res1:?}"
        );

        // 2. Shared SearchBudget already marked truncated by a prior clitic layer cap must still
        // yield legal in-budget participial-noun readings when states remain.
        let mut search2 = SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS);
        let pre_peel = peel_clitics_for_hosts_with_budget(
            "வீட்டிலுமா",
            HostMask::from_host(CliticHost::Noun),
            1,
            HARD_MAX_ANALYSES,
            &mut search2,
        )
        .unwrap();
        assert!(pre_peel.truncated);
        assert!(search2.is_truncated());

        let res2 = analyze_verbal_candidates_with_budget(
            "படித்ததனை",
            None,
            &mut lex_budget,
            &mut search2,
            VerbalSearchOptions::default(),
        );
        assert!(res2.truncated);
        assert!(
            res2.candidates.iter().any(|c| {
                c.analysis.lemma == "படி"
                    && c.analysis.features.construction == Some(VerbalConstruction::ParticipialNoun)
                    && c.analysis.features.case == Some(CaseTag::Accusative)
                    && c.analysis.features.nominalizer.as_deref() == Some("அது")
            }),
            "expected legal in-budget PN reading to survive clitic-layer truncation in {res2:?}"
        );
    }

    fn verify_alignment(nfc_surface: &str, segments: &[crate::MorphemeSegment]) {
        assert!(!segments.is_empty());
        let units = collect_units(nfc_surface);
        let mut prev_start_unit = 0usize;
        for (idx, seg) in segments.iter().enumerate() {
            assert!(seg.start_byte < seg.end_byte, "{nfc_surface}: {seg:?}");
            assert!(seg.end_byte <= nfc_surface.len(), "{nfc_surface}: {seg:?}");
            assert!(seg.start_unit < seg.end_unit, "{nfc_surface}: {seg:?}");
            assert!(seg.end_unit <= units.len(), "{nfc_surface}: {seg:?}");
            assert_eq!(
                seg.surface,
                &nfc_surface[seg.start_byte..seg.end_byte],
                "{nfc_surface}: surface mismatch on {seg:?}"
            );
            assert_eq!(seg.start_byte, units[seg.start_unit].start_byte);
            assert_eq!(seg.end_byte, units[seg.end_unit - 1].end_byte);
            assert!(seg.start_unit >= prev_start_unit);
            if idx == 0 {
                assert!(!seg.fused_left);
                assert_eq!(seg.start_unit, 0);
            } else {
                let prev = &segments[idx - 1];
                assert_eq!(seg.fused_left, prev.fused_right);
                if seg.fused_left {
                    assert_eq!(seg.start_unit, prev.end_unit - 1);
                } else {
                    assert_eq!(seg.start_unit, prev.end_unit);
                }
            }
            if idx + 1 == segments.len() {
                assert!(!seg.fused_right);
                assert_eq!(seg.end_unit, units.len());
            }
            prev_start_unit = seg.start_unit;
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(10_000))]

        #[test]
        fn verbal_candidates_respect_alignment_budgets_and_unicode_guards(
            units in proptest::collection::vec(
                prop_oneof![
                    8 => proptest::sample::select(vec![
                        "ப", "டி", "வா", "வ", "செ", "ய்", "சொ", "ல்", "கொ", "டு", "போ", "தா", "ன்", "ம்"
                    ]).prop_map(str::to_owned),
                    1 => any::<char>().prop_map(|scalar| scalar.to_string()),
                ],
                0..8,
            ),
            ending in proptest::sample::select(vec![
                "",
                "கிறான்",
                "ந்தான்",
                "ப்பான்",
                "வில்லை",
                "மாட்டான்",
                "ஆது",
                "தவர்",
                "தவர்களுக்கு",
                "கொண்டிருக்கிறான்",
                "வேண்டாம்",
                "லும்",
            ]),
            max_proposals in 1..=MAX_INVERSE_PROPOSALS,
        ) {
            let raw = format!("{}{ending}", units.concat());
            let word = normalize_nfc(&raw);
            let options = VerbalSearchOptions {
                max_proposals,
                ..Default::default()
            };
            let run = || {
                let mut lex_budget = LexiconBudget::default();
                let mut search_budget = SearchBudget::new(options.max_states, options.max_proposals);
                let res = analyze_verbal_candidates_with_budget(
                    &word,
                    None,
                    &mut lex_budget,
                    &mut search_budget,
                    options,
                );
                (res, search_budget.proposals_used())
            };
            let (result, proposals_used) = run();
            let (repeat, _) = run();
            prop_assert_eq!(&result, &repeat);
            prop_assert!(result.candidates.len() <= max_proposals);
            prop_assert!(proposals_used <= max_proposals);
            if word.trim().is_empty()
                || word.len() > MAX_MORPH_INPUT_BYTES
                || contains_joiner(&word)
            {
                prop_assert!(result.candidates.is_empty());
            }
            for candidate in &result.candidates {
                prop_assert_eq!(candidate.analysis.pos, PosTag::Verb);
                prop_assert!(candidate.analysis.features.construction.is_some());
                verify_alignment(&word, &candidate.analysis.segments);
            }
        }
    }

    #[test]
    fn audited_verbal_grammar_and_regression_fixes_hold() {
        use crate::TenseTag;

        let run = |surface: &str| {
            analyze_verbal_candidates(
                surface,
                None,
                &mut LexiconBudget::default(),
                VerbalSearchOptions::default(),
            )
        };

        // #8: Optative `-அட்டும்` Case B (`வரட்டும்`, `தரட்டும்`, `சொல்லட்டும்`, `செய்யட்டும்`).
        for (surface, lemma) in [
            ("வரட்டும்", "வா"),
            ("தரட்டும்", "தா"),
            ("சொல்லட்டும்", "சொல்"),
            ("செய்யட்டும்", "செய்"),
        ] {
            let res = run(surface);
            assert!(
                res.candidates.iter().any(|c| {
                    c.analysis.lemma == lemma
                        && c.analysis.features.construction == Some(VerbalConstruction::Optative)
                        && c.analysis.features.mood == Some(MoodTag::Optative)
                }),
                "{surface}: missing Optative reading for {lemma}"
            );
        }

        // #9: Bare `அது` participial nouns with vowel-initial clitics (`செய்வதும்`, `படித்ததே`).
        for (surface, lemma, tense, clitic) in [
            ("செய்வதும்", "செய்", TenseTag::Future, "உம்"),
            ("படித்ததே", "படி", TenseTag::Past, "ஏ"),
        ] {
            let res = run(surface);
            assert!(
                res.candidates.iter().any(|c| {
                    c.analysis.lemma == lemma
                        && c.analysis.features.construction
                            == Some(VerbalConstruction::ParticipialNoun)
                        && c.analysis.features.tense == Some(tense)
                        && c.analysis.features.nominalizer.as_deref() == Some("அது")
                        && c.analysis.features.clitics == vec![clitic]
                }),
                "{surface}: missing ParticipialNoun+clitic reading for {lemma}"
            );
        }

        // #10: Imperative plural `-ங்கள்` rejected on regular verbs (`*செய்யங்கள்`, `*படியங்கள்`).
        for bad_imp in ["செய்யங்கள்", "படியங்கள்"] {
            let res = run(bad_imp);
            assert!(
                !res.candidates.iter().any(|c| {
                    c.analysis.features.construction == Some(VerbalConstruction::Imperative)
                        && c.analysis.features.png == Some(PngTag::SecondPl)
                }),
                "{bad_imp}: should reject invalid -ங்கள் imperative plural"
            );
        }

        // #11: `extract_aux_lemmas` excludes negated/modal markers (`இல்லை`, `மாட்டு`, `லாம்`).
        for (surface, construction) in [
            ("படிக்கவில்லை", VerbalConstruction::PeriphrasticNegativeVillai),
            ("படிக்கமாட்டான்", VerbalConstruction::PeriphrasticNegativeMaattu),
            ("படிக்கலாம்", VerbalConstruction::ModalAaku),
        ] {
            let res = run(surface);
            assert!(res.candidates.iter().any(|c| {
                c.analysis.features.construction == Some(construction)
                    && c.analysis.features.auxiliaries.is_empty()
            }));
            for c in &res.candidates {
                assert!(
                    !c.analysis
                        .features
                        .auxiliaries
                        .iter()
                        .any(|a| matches!(a.as_str(), "இல்லை" | "மாட்டு" | "லாம்")),
                    "{surface}: auxiliaries leaked non-verb marker: {:?}",
                    c.analysis.features.auxiliaries
                );
            }
        }

        // #12a: Class 5b/5c future `-உம்` excludes weak `-உம்` (`*கல்லும்`, `*கேளும்`) while allowing `கற்கும்`, `கேட்கும்`.
        for (weak_bad, lemma) in [("கல்லும்", "கல்"), ("கேளும்", "கேள்")]
        {
            let res = run(weak_bad);
            assert!(
                !res.candidates.iter().any(|c| {
                    c.analysis.lemma == lemma
                        && c.analysis.features.construction
                            == Some(VerbalConstruction::SimpleFinite)
                        && c.analysis.features.tense == Some(TenseTag::Future)
                }),
                "{weak_bad}: should not accept weak future -உம் for {lemma}"
            );
        }
        for (strong_ok, lemma) in [("கற்கும்", "கல்"), ("கேட்கும்", "கேள்")]
        {
            let res = run(strong_ok);
            assert!(
                res.candidates.iter().any(|c| {
                    c.analysis.lemma == lemma
                        && c.analysis.features.construction
                            == Some(VerbalConstruction::SimpleFinite)
                        && c.analysis.features.tense == Some(TenseTag::Future)
                }),
                "{strong_ok}: missing future -உம் reading for {lemma}"
            );
        }

        // #12b: Class 4 AvP `பட்டு` recovers with `டு` underlying.
        let pattu = run("பட்டு");
        assert!(pattu.candidates.iter().any(|c| {
            c.analysis.lemma == "படு"
                && c.analysis.features.mood == Some(MoodTag::Vinaiyecham)
                && c.analysis
                    .segments
                    .iter()
                    .any(|s| s.slot == MorphemeSlot::Vikuti && s.underlying == "டு")
        }));

        // #12c: All 10 irregular verbal nouns + `-கை`/`-அல்`.
        for (surface, lemma) in [
            ("வருதல்", "வா"),
            ("தருதல்", "தா"),
            ("போதல்", "போ"),
            ("ஆகுதல்", "ஆகு"),
            ("சொல்லுதல்", "சொல்"),
            ("காணுதல்", "காண்"),
            ("நிற்றல்", "நில்"),
            ("சாதல்", "சா"),
            ("வேதல்", "வே"),
            ("நொதல்", "நொ"),
            ("வருகை", "வா"),
            ("வரல்", "வா"),
            ("சொல்லல்", "சொல்"),
        ] {
            let res = run(surface);
            assert!(
                res.candidates.iter().any(|c| {
                    c.analysis.lemma == lemma
                        && c.analysis.features.construction == Some(VerbalConstruction::NonFinite)
                        && c.analysis.features.mood == Some(MoodTag::VerbalNoun)
                }),
                "{surface}: missing VerbalNoun reading for {lemma}"
            );
        }

        // #12d: Auxiliary chain bare 2sg imperative (`சொல்லிப்பார்`, `வந்துவிடு`, `படித்துக்கொள்`).
        for (surface, main_lemma, aux_lemma) in [
            ("சொல்லிப்பார்", "சொல்", "பார்"),
            ("வந்துவிடு", "வா", "விடு"),
            ("படித்துக்கொள்", "படி", "கொள்"),
        ] {
            let res = run(surface);
            assert!(
                res.candidates.iter().any(|c| {
                    c.analysis.lemma == main_lemma
                        && c.analysis.features.construction
                            == Some(VerbalConstruction::AuxiliaryChain)
                        && c.analysis.features.mood == Some(MoodTag::Imperative)
                        && c.analysis.features.png == Some(PngTag::SecondSg)
                        && c.analysis.features.auxiliaries == vec![aux_lemma]
                }),
                "{surface}: missing bare 2sg imperative AuxiliaryChain ({main_lemma} + {aux_lemma})"
            );
        }

        // #12e: Class 5b/5c negative stems & `-கை`.
        for (surface, lemma, construction, mood) in [
            (
                "கற்காது",
                "கல்",
                VerbalConstruction::NeuterNegativeAatu,
                Some(MoodTag::Finite),
            ),
            (
                "கற்காத",
                "கல்",
                VerbalConstruction::NonFinite,
                Some(MoodTag::Peyarecham),
            ),
            (
                "கேட்காது",
                "கேள்",
                VerbalConstruction::NeuterNegativeAatu,
                Some(MoodTag::Finite),
            ),
            (
                "கேட்காத",
                "கேள்",
                VerbalConstruction::NonFinite,
                Some(MoodTag::Peyarecham),
            ),
            (
                "கேட்காமல்",
                "கேள்",
                VerbalConstruction::NonFinite,
                Some(MoodTag::Vinaiyecham),
            ),
            (
                "கேட்கை",
                "கேள்",
                VerbalConstruction::NonFinite,
                Some(MoodTag::VerbalNoun),
            ),
        ] {
            let res = run(surface);
            assert!(
                res.candidates.iter().any(|c| {
                    c.analysis.lemma == lemma
                        && c.analysis.features.construction == Some(construction)
                        && c.analysis.features.mood == mood
                }),
                "{surface}: missing Class 5b/5c reading for {lemma}"
            );
        }
        for (bad_neg, lemma) in [("கேளாது", "கேள்"), ("கல்லாது", "கல்")]
        {
            let res = run(bad_neg);
            assert!(
                !res.candidates.iter().any(|c| c.analysis.lemma == lemma
                    && c.analysis.features.construction
                        == Some(VerbalConstruction::NeuterNegativeAatu)),
                "{bad_neg}: should reject invalid weak negative stem for {lemma}"
            );
        }

        // #12g: `-அன` restricted to `கின்று`; `அருளிற்று`; `ஆகாது` rule; determinism on repeated calls.
        let p_ana_ok = run("படிக்கின்றன");
        assert!(p_ana_ok.candidates.iter().any(|c| {
            c.analysis.lemma == "படி"
                && c.analysis.features.tense == Some(TenseTag::Present)
                && c.analysis.features.png == Some(PngTag::ThirdPlNeut)
        }));
        let p_ana_bad = run("படிக்கிறன");
        assert!(!p_ana_bad.candidates.iter().any(|c| {
            c.analysis.lemma == "படி"
                && c.analysis.features.tense == Some(TenseTag::Present)
                && c.analysis.features.png == Some(PngTag::ThirdPlNeut)
        }));

        let arulirru = run("அருளிற்று");
        assert!(arulirru.candidates.iter().any(|c| {
            c.analysis.lemma == "அருள்"
                && c.analysis.features.tense == Some(TenseTag::Past)
                && c.analysis.features.png == Some(PngTag::ThirdSgNeut)
        }));

        let aakaatu = run("ஆகாது");
        assert!(aakaatu.candidates.iter().any(|c| {
            c.analysis.lemma == "ஆகு"
                && c.analysis.features.construction == Some(VerbalConstruction::NeuterNegativeAatu)
                && c.analysis
                    .punarchi_rules
                    .iter()
                    .any(|r| r == "nannool_164_kurriyalugaram_elision")
        }));
    }
}
