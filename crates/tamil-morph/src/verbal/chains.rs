//! Complement-licensed auxiliary chain recovery (`<= 2` non-final links) for `verbal`.
//!
//! Reads the acyclic `AUXILIARY` DAG and `allowed_following_aux` / `licensed_complement`
//! constraints from `crate::stem::verb::VerbIndex`.

use std::collections::BTreeMap;

use tamil_core::Letters;
use tamil_lexicon::LexiconStore;
use tamil_punarchi::phonology::{is_independent_uyir, unit_vowel};

use crate::clitic::SearchBudget;
use crate::lexicon_bridge::{LexiconBudget, VerbClassResolution};
use crate::nominal::units::{
    join_units, peel_valimigal_sandhi, push_rule, segment_from_span, span_of_units,
    split_uyirmei_or_conjunct, UnitNode, UnitSpan,
};
use crate::stem::verb::{cached_resolve, AuxEntry, ComplementKind, VerbIndex};
use crate::types::{MoodTag, PngTag, Polarity, VerbClassInfo};
use crate::{MorphemeSegment, MorphemeSlot, VerbalConstruction};

use super::constructions::{
    build_root_seg, collect_constructions, match_avp_units, match_infinitive_units,
    verify_stem_candidate, ConstructionMatch, StemCandidate, StemRole, VerbalHostMask,
};

const Y_MEI: &str = "\u{0BAF}\u{0BCD}";
const V_MEI: &str = "\u{0BB5}\u{0BCD}";

/// Candidate split of `units` into `(complement_before_aux, optional_sandhi_seg, optional_sandhi_rule, aux_units, aux_fused_left)`.
struct AuxBoundarySplit {
    comp_units: Vec<UnitNode>,
    sandhi_seg: Option<MorphemeSegment>,
    sandhi_rule: Option<&'static str>,
    aux_units: Vec<UnitNode>,
    aux_fused_left: bool,
}

/// Output of bounded auxiliary chain recovery.
pub(crate) struct AuxChainResult {
    pub matches: Vec<ConstructionMatch>,
    pub states_exhausted: bool,
}

/// Collects 1-link and 2-link auxiliary chain readings over `host_units`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn collect_auxiliary_chains(
    nfc_surface: &str,
    host_units: &[UnitNode],
    mask: VerbalHostMask,
    allow_bare_imperative: bool,
    index: &'static VerbIndex,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    search_budget: &mut SearchBudget,
    states_visited: &mut usize,
    max_states: usize,
    cache: &mut BTreeMap<String, VerbClassResolution>,
) -> AuxChainResult {
    let mut out = Vec::new();
    if host_units.len() < 3 {
        return AuxChainResult {
            matches: out,
            states_exhausted: false,
        };
    }

    for aux2 in &index.auxiliaries {
        let splits2 = find_aux_splits(nfc_surface, host_units, aux2);
        for split2 in splits2 {
            if *states_visited >= max_states || !search_budget.try_visit_state() {
                return AuxChainResult {
                    matches: out,
                    states_exhausted: true,
                };
            }
            *states_visited += 1;
            let aux2_role = StemRole::Auxiliary {
                lemma: aux2.lemma,
                sub_class: aux2.sub_class,
                irregular: aux2.irregular.is_some(),
                aspect_or_voice: aux2.aspect_or_voice,
                fused_left: split2.aux_fused_left,
            };
            let mut aux2_matches = collect_constructions(
                nfc_surface,
                &split2.aux_units,
                mask,
                aux2_role,
                index,
                lexicon,
                budget,
                cache,
            );
            if aux2_matches.is_empty()
                && allow_bare_imperative
                && mask.finite
                && join_units(&split2.aux_units) == aux2.lemma
            {
                if let Some(span) = span_of_units(&split2.aux_units) {
                    let aux2_res = cached_resolve(aux2.lemma, lexicon, budget, cache);
                    let vc = aux2_res
                        .classes
                        .into_iter()
                        .next()
                        .unwrap_or(VerbClassInfo {
                            graul_class: 0,
                            sub_class: aux2.sub_class,
                            madras_class: None,
                            irregular: aux2.irregular.is_some(),
                        });
                    aux2_matches.push(ConstructionMatch {
                        lemma: aux2_res.lemma,
                        stem_source: aux2_res.stem_source,
                        verb_class: vc,
                        verb_class_source: aux2_res.verb_class_source,
                        construction: VerbalConstruction::Imperative,
                        tense: None,
                        polarity: Polarity::Affirmative,
                        mood: MoodTag::Imperative,
                        png: Some(PngTag::SecondSg),
                        segments: vec![build_root_seg(
                            nfc_surface,
                            aux2_role,
                            aux2.lemma,
                            "root",
                            span,
                        )],
                        rules: Vec::new(),
                        analysis_only: false,
                        exact_construction: true,
                    });
                }
            }
            if aux2_matches.is_empty() {
                continue;
            }

            // 1-link chain: `main_verb (complement of aux2) + aux2`.
            let main_cands1 =
                match_complement(nfc_surface, &split2.comp_units, aux2.complement, index);
            for (main_cand, main_tail_segs, main_tail_rules) in main_cands1 {
                let Some(resolved) = verify_stem_candidate(&main_cand, lexicon, budget, cache)
                else {
                    continue;
                };
                for aux2_m in &aux2_matches {
                    if let Some(chain_match) = build_chain_match(
                        &resolved,
                        &main_cand,
                        &main_tail_segs,
                        &main_tail_rules,
                        split2.sandhi_seg.as_ref(),
                        split2.sandhi_rule,
                        None,
                        aux2_m,
                        split2.aux_fused_left,
                    ) {
                        out.push(chain_match);
                    }
                }
            }

            // 2-link chain: `main_verb (complement of aux1) + aux1 (complement of aux2) + aux2`.
            if split2.comp_units.len() < 3 {
                continue;
            }
            for aux1 in &index.auxiliaries {
                if !aux1.allowed_following.contains(&aux2.id) {
                    continue;
                }
                let splits1 = find_aux_splits(nfc_surface, &split2.comp_units, aux1);
                for split1 in splits1 {
                    if *states_visited >= max_states || !search_budget.try_visit_state() {
                        return AuxChainResult {
                            matches: out,
                            states_exhausted: true,
                        };
                    }
                    *states_visited += 1;
                    let aux1_role = StemRole::Auxiliary {
                        lemma: aux1.lemma,
                        sub_class: aux1.sub_class,
                        irregular: aux1.irregular.is_some(),
                        aspect_or_voice: aux1.aspect_or_voice,
                        fused_left: split1.aux_fused_left,
                    };
                    let aux1_cands = match_aux_complement(
                        nfc_surface,
                        &split1.aux_units,
                        aux2.complement,
                        aux1,
                        aux1_role,
                        index,
                    );
                    if aux1_cands.is_empty() {
                        continue;
                    }
                    let main_cands2 =
                        match_complement(nfc_surface, &split1.comp_units, aux1.complement, index);
                    for (main_cand, main_tail_segs, main_tail_rules) in main_cands2 {
                        let Some(resolved) =
                            verify_stem_candidate(&main_cand, lexicon, budget, cache)
                        else {
                            continue;
                        };
                        for (aux1_segs, aux1_rules, aux1_ao) in &aux1_cands {
                            for aux2_m in &aux2_matches {
                                if let Some(mut chain_match) = build_chain_match(
                                    &resolved,
                                    &main_cand,
                                    &main_tail_segs,
                                    &main_tail_rules,
                                    split1.sandhi_seg.as_ref(),
                                    split1.sandhi_rule,
                                    Some(MiddleAuxLink {
                                        segs: aux1_segs.as_slice(),
                                        rules: aux1_rules.as_slice(),
                                        analysis_only: *aux1_ao,
                                        sandhi: split2.sandhi_seg.as_ref(),
                                        sandhi_rule: split2.sandhi_rule,
                                    }),
                                    aux2_m,
                                    split2.aux_fused_left,
                                ) {
                                    // `build_chain_match` handles 1 or 2 links cleanly.
                                    chain_match.construction = VerbalConstruction::AuxiliaryChain;
                                    out.push(chain_match);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    AuxChainResult {
        matches: out,
        states_exhausted: false,
    }
}

/// Returns candidate boundaries inside `units` where `aux` can begin.
fn find_aux_splits(nfc_surface: &str, units: &[UnitNode], aux: &AuxEntry) -> Vec<AuxBoundarySplit> {
    let mut out = Vec::new();
    let Some(aux_first) = Letters::new(aux.lemma).next() else {
        return out;
    };
    let aux_is_vowel_initial = is_independent_uyir(aux_first);
    let aux_prefixes = aux_initial_units(aux);

    for split_idx in 1..units.len() {
        let node = &units[split_idx];

        // 1. Unfused auxiliary start (`node.text` matches an initial unit of `aux`).
        if aux_prefixes.contains(&node.text.as_str()) {
            let before = &units[..split_idx];
            let aux_units = units[split_idx..].to_vec();
            out.push(AuxBoundarySplit {
                comp_units: before.to_vec(),
                sandhi_seg: None,
                sandhi_rule: None,
                aux_units: aux_units.clone(),
                aux_fused_left: false,
            });
            if !aux_is_vowel_initial {
                if let Some((comp_after_sandhi, s_span, s_form, s_rule)) =
                    peel_valimigal_sandhi(before, aux_first)
                {
                    let sandhi_seg = segment_from_span(
                        MorphemeSlot::Sandhi,
                        s_form,
                        nfc_surface,
                        "valimigal",
                        s_span,
                    );
                    out.push(AuxBoundarySplit {
                        comp_units: comp_after_sandhi,
                        sandhi_seg: Some(sandhi_seg),
                        sandhi_rule: Some(s_rule),
                        aux_units,
                        aux_fused_left: false,
                    });
                }
            }
        }

        // 2. Vowel-initial auxiliary (`இரு`, `ஆகு`) fused onto preceding consonant at `split_idx`.
        if aux_is_vowel_initial {
            if let Some((mei, uyir)) = split_uyirmei_or_conjunct(&node.text) {
                if uyir == aux_first && !node.fused_right {
                    let mut aux_units = Vec::with_capacity(units.len() - split_idx);
                    aux_units.push(UnitNode {
                        text: uyir,
                        start_byte: node.start_byte,
                        end_byte: node.end_byte,
                        orig_unit: node.orig_unit,
                        fused_right: false,
                    });
                    aux_units.extend_from_slice(&units[split_idx + 1..]);

                    // Path 2a: direct consonant fusion (e.g. `கொண்டு + இரு -> கொண்டிரு`, `போய் + இரு -> போயிரு`).
                    let mut comp_direct = units[..split_idx].to_vec();
                    comp_direct.push(UnitNode {
                        text: mei.clone(),
                        start_byte: node.start_byte,
                        end_byte: node.end_byte,
                        orig_unit: node.orig_unit,
                        fused_right: true,
                    });
                    out.push(AuxBoundarySplit {
                        comp_units: comp_direct,
                        sandhi_seg: None,
                        sandhi_rule: Some("nannool_204_udalmel_uyir"),
                        aux_units: aux_units.clone(),
                        aux_fused_left: true,
                    });

                    // Path 2b: *Udambadumei* `ய்` / `வ்` glide (`எழுதி + ய் + இரு -> எழுதியிருக்கிறான்`).
                    if split_idx >= 1 {
                        if let Some(prev_v) = unit_vowel(&units[split_idx - 1].text) {
                            let glide = if mei == Y_MEI
                                && matches!(
                                    prev_v.as_str(),
                                    "\u{0B87}" | "\u{0B88}" | "\u{0B90}" | "\u{0B8F}"
                                ) {
                                Some((Y_MEI, "udambadumei_y", "nannool_162_udambadumei_y"))
                            } else if mei == V_MEI
                                && matches!(
                                    prev_v.as_str(),
                                    "\u{0B85}"
                                        | "\u{0B86}"
                                        | "\u{0B89}"
                                        | "\u{0B8A}"
                                        | "\u{0B8E}"
                                        | "\u{0B92}"
                                        | "\u{0B93}"
                                        | "\u{0B94}"
                                        | "\u{0B8F}"
                                )
                            {
                                Some((V_MEI, "udambadumei_v", "nannool_162_udambadumei_v"))
                            } else {
                                None
                            };
                            if let Some((g_form, g_gloss, g_rule)) = glide {
                                let s_span = UnitSpan {
                                    start_byte: node.start_byte,
                                    end_byte: node.end_byte,
                                    start_unit: node.orig_unit,
                                    end_unit: node.orig_unit + 1,
                                    fused_left: false,
                                    fused_right: true,
                                };
                                out.push(AuxBoundarySplit {
                                    comp_units: units[..split_idx].to_vec(),
                                    sandhi_seg: Some(segment_from_span(
                                        MorphemeSlot::Sandhi,
                                        g_form,
                                        nfc_surface,
                                        g_gloss,
                                        s_span,
                                    )),
                                    sandhi_rule: Some(g_rule),
                                    aux_units,
                                    aux_fused_left: true,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    out
}

/// Derive the valid initial written units of an auxiliary from its canonical lemma,
/// synthesized nonfinite forms, and licensed irregular principal parts.
fn aux_initial_units(aux: &AuxEntry) -> Vec<&str> {
    fn push_first<'a>(out: &mut Vec<&'a str>, form: &'a str) {
        if let Some(first) = Letters::new(form).next() {
            if !out.contains(&first) {
                out.push(first);
            }
        }
    }
    let mut out = Vec::with_capacity(4);
    push_first(&mut out, aux.lemma);
    push_first(&mut out, &aux.avp_surface);
    push_first(&mut out, &aux.infinitive_surface);
    if let Some(ir) = aux.irregular.as_ref() {
        for part in [
            ir.past_stem,
            ir.present_stem,
            ir.present_kintu_stem.as_str(),
            ir.future_stem,
            ir.future_neut_um.as_str(),
            ir.infinitive,
            ir.avp,
            ir.neg_stem,
            ir.imperative_pl,
            ir.neut_past_3sg.unwrap_or(""),
        ] {
            push_first(&mut out, part);
        }
    }
    out
}

fn match_complement(
    nfc_surface: &str,
    comp_units: &[UnitNode],
    kind: ComplementKind,
    index: &'static VerbIndex,
) -> Vec<(StemCandidate, Vec<MorphemeSegment>, Vec<String>)> {
    match kind {
        ComplementKind::Vinaiyecham => {
            match_avp_units(nfc_surface, comp_units, StemRole::MainVerb, index, true)
        }
        ComplementKind::Infinitive => {
            match_infinitive_units(nfc_surface, comp_units, StemRole::MainVerb, index, true)
        }
    }
}

fn match_aux_complement(
    nfc_surface: &str,
    aux1_units: &[UnitNode],
    kind: ComplementKind,
    aux1: &AuxEntry,
    aux1_role: StemRole,
    index: &'static VerbIndex,
) -> Vec<(Vec<MorphemeSegment>, Vec<String>, bool)> {
    let cands = match kind {
        ComplementKind::Vinaiyecham => {
            match_avp_units(nfc_surface, aux1_units, aux1_role, index, true)
        }
        ComplementKind::Infinitive => {
            match_infinitive_units(nfc_surface, aux1_units, aux1_role, index, true)
        }
    };
    let mut out = Vec::new();
    for (cand, tail_segs, tail_rules) in cands {
        if cand.lemma != aux1.lemma {
            continue;
        }
        let class_ok = if aux1.irregular.is_some() {
            cand.exact_irregular.is_some()
        } else {
            cand.required_class == aux1.sub_class
        };
        if !class_ok {
            continue;
        }
        let mut segs = vec![cand.pakuti_seg];
        segs.extend(cand.prefix_segs);
        segs.extend(tail_segs);
        let mut rules = cand.rules;
        for r in tail_rules {
            push_rule(&mut rules, &r);
        }
        out.push((segs, rules, cand.analysis_only));
    }
    out
}

struct MiddleAuxLink<'a> {
    segs: &'a [MorphemeSegment],
    rules: &'a [String],
    analysis_only: bool,
    sandhi: Option<&'a MorphemeSegment>,
    sandhi_rule: Option<&'static str>,
}

#[allow(clippy::too_many_arguments)]
fn build_chain_match(
    resolved: &super::constructions::VerifiedStem,
    main_cand: &StemCandidate,
    main_tail_segs: &[MorphemeSegment],
    main_tail_rules: &[String],
    sandhi_before_next: Option<&MorphemeSegment>,
    sandhi_rule_before_next: Option<&'static str>,
    middle_aux: Option<MiddleAuxLink<'_>>,
    aux2: &ConstructionMatch,
    aux2_fused_left: bool,
) -> Option<ConstructionMatch> {
    let mut segments = vec![main_cand.pakuti_seg.clone()];
    segments.extend(main_cand.prefix_segs.iter().cloned());
    segments.extend(main_tail_segs.iter().cloned());

    let mut rules = main_cand.rules.clone();
    for r in main_tail_rules {
        push_rule(&mut rules, r);
    }

    if let Some(s) = sandhi_before_next {
        segments.push(s.clone());
    }
    if let Some(r) = sandhi_rule_before_next {
        push_rule(&mut rules, r);
    }

    let mut analysis_only = main_cand.analysis_only || aux2.analysis_only;

    if let Some(mid) = middle_aux {
        segments.extend(mid.segs.iter().cloned());
        for r in mid.rules {
            push_rule(&mut rules, r);
        }
        if mid.analysis_only {
            analysis_only = true;
        }
        if let Some(s) = mid.sandhi {
            segments.push(s.clone());
        }
        if let Some(r) = mid.sandhi_rule {
            push_rule(&mut rules, r);
        }
    }

    // Add `aux2` segments (the first segment already has `fused_left: aux2_fused_left` from `StemRole::Auxiliary`,
    // and we ensure `nannool_204_udalmel_uyir` is recorded if `aux2_fused_left`).
    segments.extend(aux2.segments.iter().cloned());
    for r in &aux2.rules {
        push_rule(&mut rules, r);
    }
    if aux2_fused_left {
        push_rule(&mut rules, "nannool_204_udalmel_uyir");
    }

    finalize_chain_rules(&mut rules);

    Some(ConstructionMatch {
        lemma: resolved.lemma.clone(),
        stem_source: resolved.stem_source,
        verb_class: resolved.verb_class,
        verb_class_source: resolved.verb_class_source,
        construction: VerbalConstruction::AuxiliaryChain,
        tense: aux2.tense,
        polarity: aux2.polarity,
        mood: aux2.mood,
        png: aux2.png,
        segments,
        rules,
        analysis_only,
        exact_construction: true,
    })
}

/// Extract ordered `auxiliaries` lemmas directly from `MorphemeSlot::Auxiliary` segments
/// (excluding `periphrastic_negative_*` / `modal_aaku` which don't populate `features.auxiliaries`
/// because their `construction` is not `AuxiliaryChain`).
pub(crate) fn extract_aux_lemmas(m: &ConstructionMatch) -> Vec<String> {
    if m.construction != VerbalConstruction::AuxiliaryChain {
        return Vec::new();
    }
    m.segments
        .iter()
        .filter(|seg| {
            seg.slot == MorphemeSlot::Auxiliary
                && !matches!(
                    seg.underlying.as_str(),
                    "\u{0B87}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BC8}"
                        | "\u{0BAE}\u{0BBE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}"
                        | "\u{0BB2}\u{0BBE}\u{0BAE}\u{0BCD}"
                )
        })
        .map(|seg| seg.underlying.clone())
        .collect()
}

/// Canonical rule ordering for auxiliary chains:
/// `164_kurriyalugaram` -> `164_mutriyalugaram` -> `162`/`205` -> `165_valimigal` -> `227` -> `204_udalmel_uyir`.
fn finalize_chain_rules(rules: &mut Vec<String>) {
    fn rank(rule: &str) -> u8 {
        match rule {
            "nannool_164_kurriyalugaram_elision" => 0,
            "nannool_164_mutriyalugaram_elision" => 1,
            "nannool_162_udambadumei_y"
            | "nannool_162_udambadumei_v"
            | "nannool_205_thanikkuril_otru" => 2,
            "nannool_165_valimigal" | "nannool_224_ya_ra_zha_valimigal" => 3,
            "nannool_227_la_lla_nasal_mutation" | "nannool_227_la_lla_stop_mutation" => 4,
            "nannool_204_udalmel_uyir" => 5,
            _ => 6,
        }
    }
    rules.sort_by_key(|r| rank(r));
    rules.dedup();
}
