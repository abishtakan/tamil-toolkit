//! Crate-internal nominal morphological candidate producer (`senthamizh-v1`).
//!
//! Covers closed-class TN/SL pronouns, plural and stem-conditioned singular oblique
//! nouns, *Nannūl* *Chariyai* increments, all 8 *Vetrumai* cases, bound postpositions,
//! Grantha loanwords, and clitic-hosted nominals with exact NFC byte and written-unit spans.
//!
//! # Seam for `T020` (`analyze.rs`)
//! Call [`analyze_nominal_candidates`] with a normalized NFC single-token `&str`,
//! optional `&dyn LexiconStore`, a shared `&mut LexiconBudget`, and [`NominalSearchOptions`].
//! Returns bounded, deduplicated, deterministically ordered `(MorphAnalysis, AnalysisEvidence)`
//! pairs plus `truncated: bool` without invoking public `morph_analyze` or verbal rules.

mod noun;
mod pronoun;
pub(crate) mod units;

use tamil_core::{audit_tamil_text_light, Letters};
use tamil_lexicon::LexiconStore;
use tamil_punarchi::tables::{CASE_SUFFIXES, CHARIYAIS};

use crate::clitic::{
    peel_clitics_for_hosts_with_budget, CliticCandidate, CliticHost, HostMask, PeeledClitic,
    SearchBudget,
};
use crate::lexicon_bridge::LexiconBudget;
use crate::tables::{self, RuleRow};
use crate::{
    AnalysisEvidence, CaseTag, GrammaticalFeatures, MorphAnalysis, MorphemeSegment, MorphemeSlot,
    NumberTag, PosTag, StemSource, HARD_MAX_ANALYSES, MAX_CHART_STATES, MAX_CLITIC_LAYERS,
    MAX_INVERSE_PROPOSALS, MAX_MORPH_INPUT_BYTES,
};

use noun::{collect_noun_candidates, LexiconCache};
use pronoun::collect_pronoun_candidates;
use units::{
    collect_units, host_units_from_clitic, is_pure_tamil_token, join_units, peel_coalesced_ninru,
    peel_suffix_units, peel_valimigal_sandhi, push_rule, segment_from_span, UnitNode, UnitSpan,
};

const CHARIYAI_IN: &str = "\u{0B87}\u{0BA9}\u{0BCD}";
const CHARIYAI_IR: &str = "\u{0B87}\u{0BB1}\u{0BCD}";
const ININRU: &str = "\u{0B87}\u{0BA9}\u{0BBF}\u{0BA9}\u{0BCD}\u{0BB1}\u{0BC1}";
const IRUNTU: &str = "\u{0B87}\u{0BB0}\u{0BC1}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}";

/// Per-call bounded search limits for nominal candidate generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NominalSearchOptions {
    pub max_proposals: usize,
    pub max_states: usize,
    pub max_clitics: usize,
}

impl Default for NominalSearchOptions {
    fn default() -> Self {
        Self {
            max_proposals: MAX_INVERSE_PROPOSALS,
            max_states: MAX_CHART_STATES,
            max_clitics: MAX_CLITIC_LAYERS,
        }
    }
}

/// One complete nominal analysis paired with its non-serialized ranking evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NominalCandidate {
    pub analysis: MorphAnalysis,
    pub evidence: AnalysisEvidence,
}

/// Bounded nominal candidate output consumed by the `T020` chart coordinator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NominalCandidatesResult {
    pub candidates: Vec<NominalCandidate>,
    pub truncated: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct CaseMatch {
    pub id: &'static str,
    pub case_number: u8,
    pub case_tag: CaseTag,
    pub form: &'static str,
    pub analysis_only: bool,
    pub allowed_after_plural: bool,
    pub requires_singular_oblique: bool,
    pub segments: Vec<MorphemeSegment>,
    pub rules: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct PostpositionMatch {
    pub form: &'static str,
    pub governs_case: &'static str,
    pub segments: Vec<MorphemeSegment>,
    pub rules: Vec<String>,
}

pub(crate) struct OuterSlice<'a> {
    pub stem_units: Vec<UnitNode>,
    pub stem_text: String,
    pub case_host_text: String,
    pub clitic_candidate: &'a CliticCandidate,
    pub postposition: Option<PostpositionMatch>,
    pub case: Option<CaseMatch>,
}

/// Produce bounded, deduplicated, deterministically ranked nominal candidates for an NFC token.
///
/// The caller supplies a normalized NFC token (empty/whitespace, oversized, non-Tamil, and
/// joiner-containing inputs return an empty candidate set with `truncated = false`), an optional
/// `LexiconStore`, a shared `&mut LexiconBudget`, and per-call search limits.
#[cfg(test)]
pub(crate) fn analyze_nominal_candidates(
    nfc_surface: &str,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    options: NominalSearchOptions,
) -> NominalCandidatesResult {
    let mut search_budget = SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS);
    analyze_nominal_candidates_with_budget(
        nfc_surface,
        lexicon,
        budget,
        &mut search_budget,
        options,
    )
}

/// Produce bounded, deduplicated, deterministically ranked nominal candidates while sharing
/// chart-state and inverse-proposal budgets with the `T020`/`T024` chart coordinator.
pub(crate) fn analyze_nominal_candidates_with_budget(
    nfc_surface: &str,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    search_budget: &mut SearchBudget,
    options: NominalSearchOptions,
) -> NominalCandidatesResult {
    if nfc_surface.is_empty()
        || nfc_surface.len() > MAX_MORPH_INPUT_BYTES
        || !audit_tamil_text_light(nfc_surface).is_nfc
    {
        return NominalCandidatesResult {
            candidates: Vec::new(),
            truncated: false,
        };
    }

    let orig_units = collect_units(nfc_surface);
    if !is_pure_tamil_token(nfc_surface, &orig_units) {
        return NominalCandidatesResult {
            candidates: Vec::new(),
            truncated: false,
        };
    }

    let max_proposals = options.max_proposals.clamp(1, MAX_INVERSE_PROPOSALS);
    let max_states = options.max_states.clamp(1, MAX_CHART_STATES);
    let max_clitics = options.max_clitics.min(MAX_CLITIC_LAYERS);

    let nominal_hosts =
        HostMask::from_host(CliticHost::Pronoun).union(HostMask::from_host(CliticHost::Noun));
    let Ok(nominal_peel) = peel_clitics_for_hosts_with_budget(
        nfc_surface,
        nominal_hosts,
        max_clitics,
        HARD_MAX_ANALYSES,
        search_budget,
    ) else {
        return NominalCandidatesResult {
            candidates: Vec::new(),
            truncated: false,
        };
    };

    let mut truncated =
        nominal_peel.truncated || budget.is_truncated() || search_budget.is_truncated();

    let mut raw_candidates = Vec::new();
    let mut lex_cache = LexiconCache::new(lexicon, budget);
    let mut states_visited = 0usize;

    'outer: for entry in &nominal_peel.candidates {
        let Some(host_units) = host_units_from_clitic(&orig_units, &entry.candidate) else {
            continue;
        };
        let allow_pronoun = entry.hosts.contains(CliticHost::Pronoun);
        let allow_noun = entry.hosts.contains(CliticHost::Noun);
        let is_reportative = entry.candidate.clitics.iter().any(|c| c.id == "clitic_aam");
        let slices = peel_outer_slices(nfc_surface, &host_units, &entry.candidate);
        let entry_start = raw_candidates.len();
        for slice in &slices {
            if states_visited >= max_states || raw_candidates.len() >= max_proposals * 4 {
                truncated = true;
                break 'outer;
            }
            if !search_budget.try_visit_state() {
                truncated = true;
                break 'outer;
            }
            states_visited += 1;

            // An address form is not a host for the sentence-final reportative.
            if is_reportative
                && slice
                    .case
                    .as_ref()
                    .is_some_and(|case| case.case_tag == CaseTag::Vocative)
            {
                continue;
            }

            if allow_pronoun {
                let before_pronoun = raw_candidates.len();
                collect_pronoun_candidates(nfc_surface, slice, &mut raw_candidates);
                let produced = raw_candidates.len().saturating_sub(before_pronoun);
                let mut accepted = 0usize;
                for _ in 0..produced {
                    if search_budget.try_propose() {
                        accepted += 1;
                    } else {
                        raw_candidates.truncate(before_pronoun + accepted);
                        truncated = true;
                        break 'outer;
                    }
                }
            }
            if allow_noun {
                let before_noun = raw_candidates.len();
                collect_noun_candidates(nfc_surface, slice, &mut lex_cache, &mut raw_candidates);
                let produced = raw_candidates.len().saturating_sub(before_noun);
                let mut accepted = 0usize;
                for _ in 0..produced {
                    if search_budget.try_propose() {
                        accepted += 1;
                    } else {
                        raw_candidates.truncate(before_noun + accepted);
                        truncated = true;
                        break 'outer;
                    }
                }
            }
        }
        // `த்`/`க்` doubles before a clitic after the accusative, never after a bare noun.
        let doubled_clitic = entry
            .candidate
            .clitics
            .first()
            .is_some_and(PeeledClitic::has_valimigal);
        if allow_noun && !doubled_clitic {
            let unmarked = noun::unmarked_ai_noun(
                nfc_surface,
                &slices[0],
                &raw_candidates[entry_start..],
                &mut lex_cache,
            );
            if let Some(unmarked) = unmarked {
                if !search_budget.try_propose() {
                    truncated = true;
                    break 'outer;
                }
                raw_candidates.push(unmarked);
            }
        }
    }

    let has_closed_class_pronoun = raw_candidates.iter().any(|cand| {
        cand.analysis.pos == PosTag::Pronoun && cand.analysis.stem_source == StemSource::ClosedClass
    });
    if has_closed_class_pronoun {
        raw_candidates.retain(|cand| {
            cand.analysis.pos != PosTag::Noun
                || cand.analysis.stem_source == StemSource::LexiconVerified
        });
    }

    if lex_cache.truncated {
        truncated = true;
    }

    // Deduplicate by grammatical identity, retaining strongest evidence / minimal segments.
    raw_candidates.sort_by(|a, b| {
        a.analysis.compare_identity(&b.analysis).then_with(|| {
            a.evidence
                .compare_duplicate(&a.analysis, b.evidence, &b.analysis)
        })
    });
    let mut deduped: Vec<NominalCandidate> = Vec::with_capacity(raw_candidates.len());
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

    NominalCandidatesResult {
        candidates: deduped,
        truncated,
    }
}

pub(crate) fn peel_outer_slices<'a>(
    nfc_surface: &str,
    host_units: &[UnitNode],
    clitic_candidate: &'a CliticCandidate,
) -> Vec<OuterSlice<'a>> {
    let mut slices = Vec::new();

    let host_text = join_units(host_units);

    // Option A: No bound postposition.
    slices.push(OuterSlice {
        stem_units: host_units.to_vec(),
        stem_text: host_text.clone(),
        case_host_text: host_text.clone(),
        clitic_candidate,
        postposition: None,
        case: None,
    });

    for pass_analysis_only in [false, true] {
        for case_row in tables::CASE_ALLOMORPH.iter().copied() {
            if case_row.flag("analysis_only").unwrap_or(false) != pass_analysis_only {
                continue;
            }
            if let Some((rem_units, case_match)) = peel_case_row(nfc_surface, host_units, case_row)
            {
                slices.push(OuterSlice {
                    stem_text: join_units(&rem_units),
                    stem_units: rem_units,
                    case_host_text: host_text.clone(),
                    clitic_candidate,
                    postposition: None,
                    case: Some(case_match),
                });
            }
        }
    }

    // Option B: One bound postposition.
    for post_row in tables::POSTPOSITION.iter().copied() {
        let Some(post_form) = post_row.text("form") else {
            continue;
        };
        let Some(governs_case) = post_row.text("governs_case") else {
            continue;
        };
        let gloss = postposition_gloss(post_row);

        let mut post_peels: Vec<(Vec<UnitNode>, PostpositionMatch)> = Vec::new();
        if let Some((rem, span)) = peel_suffix_units(host_units, post_form) {
            let mut rules = Vec::new();
            if span.fused_left {
                push_rule(&mut rules, "nannool_204_udalmel_uyir");
            }
            let post_seg = segment_from_span(
                MorphemeSlot::Postposition,
                post_form,
                nfc_surface,
                gloss.clone(),
                span,
            );
            post_peels.push((
                rem.clone(),
                PostpositionMatch {
                    form: post_form,
                    governs_case,
                    segments: vec![post_seg],
                    rules,
                },
            ));

            // Optional *valimigal* sandhi (`ப்`/`த்`/`க்`/`ச்`) before consonant-initial postposition.
            if let Some(first_unit) = Letters::new(post_form).next() {
                if let Some((before_sandhi, s_span, s_form, s_rule)) =
                    peel_valimigal_sandhi(&rem, first_unit)
                {
                    let sandhi_seg = segment_from_span(
                        MorphemeSlot::Sandhi,
                        s_form,
                        nfc_surface,
                        "valimigal",
                        s_span,
                    );
                    let post_seg = segment_from_span(
                        MorphemeSlot::Postposition,
                        post_form,
                        nfc_surface,
                        gloss.clone(),
                        span,
                    );
                    post_peels.push((
                        before_sandhi,
                        PostpositionMatch {
                            form: post_form,
                            governs_case,
                            segments: vec![sandhi_seg, post_seg],
                            rules: vec![s_rule.to_owned()],
                        },
                    ));
                }
            }
        }

        for (units_before_post, post_match) in post_peels {
            let before_post_text = join_units(&units_before_post);
            match governs_case {
                "nominative" => {
                    slices.push(OuterSlice {
                        stem_text: before_post_text.clone(),
                        stem_units: units_before_post,
                        case_host_text: before_post_text,
                        clitic_candidate,
                        postposition: Some(post_match),
                        case: None,
                    });
                }
                "oblique" => {
                    if post_form != "\u{0B89}\u{0B9F}\u{0BA9}\u{0BCD}" {
                        slices.push(OuterSlice {
                            stem_text: before_post_text.clone(),
                            stem_units: units_before_post.clone(),
                            case_host_text: before_post_text.clone(),
                            clitic_candidate,
                            postposition: Some(post_match.clone()),
                            case: None,
                        });
                    }
                    for case_row in tables::CASE_ALLOMORPH.iter().copied().filter(|r| {
                        r.text("case") == Some("genitive")
                            && r.text("derived_postposition").is_none()
                    }) {
                        if let Some((rem, case_match)) =
                            peel_case_row(nfc_surface, &units_before_post, case_row)
                        {
                            slices.push(OuterSlice {
                                stem_text: join_units(&rem),
                                stem_units: rem,
                                case_host_text: before_post_text.clone(),
                                clitic_candidate,
                                postposition: Some(post_match.clone()),
                                case: Some(case_match),
                            });
                        }
                    }
                }
                target_case => {
                    for case_row in tables::CASE_ALLOMORPH.iter().copied().filter(|r| {
                        r.text("case") == Some(target_case)
                            && r.text("derived_postposition").is_none()
                    }) {
                        // Do not re-emit Case 7 locative for compound ablatives `இலிருந்து`/`இடமிருந்து`.
                        if post_form == IRUNTU
                            && matches!(case_row.text("id"), Some("case_7_il" | "case_7_idam"))
                        {
                            continue;
                        }
                        if let Some((rem, case_match)) =
                            peel_case_row(nfc_surface, &units_before_post, case_row)
                        {
                            slices.push(OuterSlice {
                                stem_text: join_units(&rem),
                                stem_units: rem,
                                case_host_text: before_post_text.clone(),
                                clitic_candidate,
                                postposition: Some(post_match.clone()),
                                case: Some(case_match),
                            });
                        }
                    }
                }
            }
        }
    }

    slices
}

fn peel_case_row(
    nfc_surface: &str,
    units: &[UnitNode],
    row: RuleRow,
) -> Option<(Vec<UnitNode>, CaseMatch)> {
    let id = row.text("id")?;
    let form = row.text("form")?;
    let case_number = row.number("case_number")?;
    let case_str = row.text("case")?;
    let case_tag = parse_case_tag(case_str)?;
    let analysis_only = row.flag("analysis_only").unwrap_or(false);
    let allowed_after_plural = row.flag("allowed_after_plural").unwrap_or(false);
    let requires_singular_oblique = row.flag("requires_singular_oblique").unwrap_or(false);

    // Cross-check classical punarchi case table when referenced.
    if let Some(ref_num) = row.number("punarchi_case_ref") {
        if !CASE_SUFFIXES
            .iter()
            .any(|info| info.form == form && info.case_number == ref_num)
        {
            return None;
        }
    }

    if let Some(derived_post) = row.text("derived_postposition") {
        let form_units = collect_units(form);
        let (units_before_post, post_span) = if form == ININRU {
            peel_coalesced_ninru(units)?
        } else {
            peel_suffix_units(units, derived_post)?
        };
        let (inner_case_units, _) = if form == ININRU {
            peel_coalesced_ninru(&form_units)?
        } else {
            peel_suffix_units(&form_units, derived_post)?
        };
        let inner_case_form = join_units(&inner_case_units);
        let (rem_units, case_span) = peel_suffix_units(&units_before_post, &inner_case_form)?;
        let case_gloss = if inner_case_form == "\u{0B87}\u{0B9F}\u{0BAE}\u{0BCD}" {
            "locative_animate"
        } else if inner_case_form == "\u{0B87}\u{0BB2}\u{0BCD}" {
            "locative"
        } else {
            case_str
        };
        let post_gloss = tables::POSTPOSITION
            .iter()
            .find(|p| p.text("form") == Some(derived_post))
            .map(|row| postposition_gloss(*row))
            .unwrap_or_else(|| "from".to_owned());
        let mut rules = Vec::new();
        if case_span.fused_left || post_span.fused_left {
            push_rule(&mut rules, "nannool_204_udalmel_uyir");
        }
        return Some((
            rem_units,
            CaseMatch {
                id,
                case_number,
                case_tag,
                form,
                analysis_only,
                allowed_after_plural,
                requires_singular_oblique,
                segments: vec![
                    segment_from_span(
                        MorphemeSlot::Case,
                        inner_case_form,
                        nfc_surface,
                        case_gloss,
                        case_span,
                    ),
                    segment_from_span(
                        MorphemeSlot::Postposition,
                        derived_post,
                        nfc_surface,
                        post_gloss,
                        post_span,
                    ),
                ],
                rules,
            },
        ));
    }

    let (rem_units, case_span) = peel_suffix_units(units, form)?;
    let case_gloss = if form == "\u{0B87}\u{0B9F}\u{0BAE}\u{0BCD}" {
        "locative_animate"
    } else {
        case_str
    };
    let mut rules = Vec::new();
    if case_span.fused_left {
        push_rule(&mut rules, "nannool_204_udalmel_uyir");
    }
    Some((
        rem_units,
        CaseMatch {
            id,
            case_number,
            case_tag,
            form,
            analysis_only,
            allowed_after_plural,
            requires_singular_oblique,
            segments: vec![segment_from_span(
                MorphemeSlot::Case,
                form,
                nfc_surface,
                case_gloss,
                case_span,
            )],
            rules,
        },
    ))
}

pub(crate) fn chariyai_in_allows_case(case_match: &CaseMatch) -> bool {
    let Some(chariyai) = CHARIYAIS.iter().find(|row| row.id == "chariyai_in") else {
        return false;
    };
    if case_match.form == chariyai.form
        || case_match.id == "case_6_in"
        || case_match.id == "case_5_in"
    {
        return false;
    }
    chariyai.case_filter.iter().any(|filter| {
        filter
            .strip_prefix("case_")
            .and_then(|num| num.parse::<u8>().ok())
            == Some(case_match.case_number)
    })
}

pub(crate) fn peel_chariyai_in_units(
    nfc_surface: &str,
    units: &[UnitNode],
    case_id: &str,
) -> Option<(Vec<UnitNode>, MorphemeSegment, Vec<String>)> {
    let is_ku = case_id == "case_4_ku";
    let surface_form = if is_ku { CHARIYAI_IR } else { CHARIYAI_IN };
    let (rem_units, span) = peel_suffix_units(units, surface_form)?;
    let seg = segment_from_span(
        MorphemeSlot::Chariyai,
        CHARIYAI_IN,
        nfc_surface,
        "chariyai_in",
        span,
    );
    let mut rules = vec!["nannool_244_chariyai_in".to_owned()];
    if span.fused_left || span.fused_right {
        push_rule(&mut rules, "nannool_204_udalmel_uyir");
    }
    if is_ku {
        push_rule(&mut rules, "nannool_209_nna_na_vetrumai_stop");
    }
    Some((rem_units, seg, rules))
}

/// Appends outer `case`, `postposition`, and `clitics` segments/rules from an `OuterSlice`
/// and returns `(postpositions, clitics, has_postposition, clitic_analysis_only)`.
pub(crate) fn append_slice_and_clitics(
    nfc_surface: &str,
    slice: &OuterSlice<'_>,
    segments: &mut Vec<MorphemeSegment>,
    rules: &mut Vec<String>,
) -> (Vec<String>, Vec<String>, bool, bool) {
    let mut postpositions = Vec::new();
    let mut post_rules = Vec::new();
    let mut has_postposition = false;

    if let Some(case_match) = slice.case.as_ref() {
        for seg in &case_match.segments {
            if seg.slot == MorphemeSlot::Postposition {
                postpositions.push(seg.underlying.clone());
                has_postposition = true;
            }
            segments.push(seg.clone());
        }
        for r in &case_match.rules {
            push_rule(rules, r);
        }
    }

    if let Some(post_match) = slice.postposition.as_ref() {
        postpositions.push(post_match.form.to_owned());
        has_postposition = true;
        segments.extend(post_match.segments.iter().cloned());
        post_rules.extend(post_match.rules.iter().cloned());
    }

    // Order `nannool_204_udalmel_uyir` before `nannool_209_nna_na_vetrumai_stop` and `valimigal`.
    let has_209 = rules
        .iter()
        .position(|r| r == "nannool_209_nna_na_vetrumai_stop");
    if let Some(pos_209) = has_209 {
        let rule_209 = rules.remove(pos_209);
        rules.push(rule_209);
    }
    for r in post_rules {
        push_rule(rules, &r);
    }

    let (clitics, clitic_ao) =
        append_clitics_to_segments(nfc_surface, slice.clitic_candidate, segments, rules);

    // Order `nannool_204_udalmel_uyir` after `udambadumei_*` / `kurriyalugaram_*` / `chariyai_*`
    // and before `nannool_209_nna_na_vetrumai_stop` and `valimigal`.
    if let Some(pos_204) = rules.iter().position(|r| r == "nannool_204_udalmel_uyir") {
        let stop_idx = rules.iter().position(|r| {
            matches!(
                r.as_str(),
                "nannool_209_nna_na_vetrumai_stop"
                    | "nannool_165_valimigal"
                    | "nannool_224_ya_ra_zha_valimigal"
            )
        });
        let r204 = rules.remove(pos_204);
        match stop_idx {
            Some(idx) => {
                let target = if pos_204 < idx { idx - 1 } else { idx };
                rules.insert(target, r204);
            }
            None => rules.push(r204),
        }
    }

    (postpositions, clitics, has_postposition, clitic_ao)
}

/// Appends clitic (and optional leading sandhi) segments and rules from a `CliticCandidate`.
pub(crate) fn append_clitics_to_segments(
    nfc_surface: &str,
    clitic_candidate: &CliticCandidate,
    segments: &mut Vec<MorphemeSegment>,
    rules: &mut Vec<String>,
) -> (Vec<String>, bool) {
    let mut clitics = Vec::new();
    let mut clitic_ao = false;
    for clitic in &clitic_candidate.clitics {
        clitics.push(clitic.form.to_owned());
        if clitic.analysis_only {
            clitic_ao = true;
        }
        if let Some(sandhi) = &clitic.leading_sandhi {
            let sandhi_gloss = match sandhi.rule_id {
                "nannool_165_valimigal" | "nannool_224_ya_ra_zha_valimigal" => "valimigal",
                "nannool_205_thanikkuril_otru" => "thanikkuril_otru",
                "nannool_162_udambadumei_y" => "udambadumei_y",
                "nannool_162_udambadumei_v" => "udambadumei_v",
                _ => "sandhi",
            };
            segments.push(segment_from_span(
                MorphemeSlot::Sandhi,
                sandhi.form,
                nfc_surface,
                sandhi_gloss,
                UnitSpan {
                    start_byte: sandhi.start_byte,
                    end_byte: sandhi.end_byte,
                    start_unit: sandhi.start_unit,
                    end_unit: sandhi.end_unit,
                    fused_left: false,
                    fused_right: sandhi.fused_right,
                },
            ));
            push_rule(rules, sandhi.rule_id);
        } else if let Some(rule_id) = clitic.punarchi_rule {
            push_rule(rules, rule_id);
        }
        if clitic.fused_left {
            push_rule(rules, "nannool_204_udalmel_uyir");
        }
        segments.push(segment_from_span(
            MorphemeSlot::Clitic,
            clitic.form,
            nfc_surface,
            clitic.tag,
            UnitSpan {
                start_byte: clitic.start_byte,
                end_byte: clitic.end_byte,
                start_unit: clitic.start_unit,
                end_unit: clitic.end_unit,
                fused_left: clitic.fused_left,
                fused_right: clitic.fused_right,
            },
        ));
    }
    (clitics, clitic_ao)
}

#[allow(clippy::too_many_arguments)]
fn build_nominal_candidate(
    nfc_surface: &str,
    lemma: String,
    pos: PosTag,
    stem_source: StemSource,
    number: NumberTag,
    case_number: u8,
    case_tag: CaseTag,
    mut segments: Vec<MorphemeSegment>,
    mut rules: Vec<String>,
    slice: &OuterSlice<'_>,
    analysis_only: bool,
    exact_construction: bool,
) -> NominalCandidate {
    let (postpositions, clitics, has_postposition, clitic_ao) =
        append_slice_and_clitics(nfc_surface, slice, &mut segments, &mut rules);

    let affix_layers = segments
        .iter()
        .filter(|seg| {
            matches!(
                seg.slot,
                MorphemeSlot::Plural
                    | MorphemeSlot::Oblique
                    | MorphemeSlot::Chariyai
                    | MorphemeSlot::Case
                    | MorphemeSlot::Postposition
                    | MorphemeSlot::Clitic
            )
        })
        .count();

    let features = GrammaticalFeatures {
        number: Some(number),
        case_number: Some(case_number),
        case: Some(case_tag),
        postpositions,
        clitics,
        ..GrammaticalFeatures::default()
    };

    let evidence = AnalysisEvidence {
        exact_pos_match: stem_source == StemSource::LexiconVerified,
        analysis_only: analysis_only || clitic_ao,
        exact_construction: exact_construction || has_postposition,
        affix_layers,
    };

    NominalCandidate {
        analysis: MorphAnalysis {
            lemma,
            pos,
            stem_source,
            features,
            segments,
            punarchi_rules: rules,
        },
        evidence,
    }
}

fn parse_case_tag(raw: &str) -> Option<CaseTag> {
    match raw {
        "accusative" => Some(CaseTag::Accusative),
        "instrumental" => Some(CaseTag::Instrumental),
        "sociative" => Some(CaseTag::Sociative),
        "dative" => Some(CaseTag::Dative),
        "ablative" => Some(CaseTag::Ablative),
        "genitive" => Some(CaseTag::Genitive),
        "locative" => Some(CaseTag::Locative),
        "vocative" => Some(CaseTag::Vocative),
        _ => None,
    }
}

fn postposition_gloss(row: RuleRow) -> String {
    let raw = row.text("gloss_en").unwrap_or("postposition");
    let before_slash = raw.split('/').next().unwrap_or(raw).trim();
    before_slash
        .replace(" (", "_")
        .replace(')', "")
        .replace(' ', "_")
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use tamil_core::Letters;
    use tamil_lexicon::{
        build_compact_pack, CompactEntry, CompactPackInput, PackRegistry, PackTier,
    };
    use tamil_punarchi::tables::rule_by_id;

    fn synthetic_noun_registry() -> PackRegistry {
        let entries = [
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
            "கதவு",
        ]
        .into_iter()
        .enumerate()
        .map(|(index, headword)| CompactEntry {
            entry_id: format!("nominal_unit_noun_{index}"),
            headword: headword.to_owned(),
            pos: Some("NOUN".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        })
        .collect();
        let input = CompactPackInput {
            pack_id: "nominal_unit_test_pack".to_owned(),
            pack_tier: PackTier::VerifiedOpen,
            rights_status: "test-fixture".to_owned(),
            license: "Apache-2.0".to_owned(),
            dataset_version: "test-fixture-1".to_owned(),
            description: "Nominal unit test synthetic pack".to_owned(),
            source_ids: vec!["tamil-morph-test-fixture".to_owned()],
            attribution_notice: "Synthetic test fixture".to_owned(),
            entries,
            relations: Vec::new(),
            build_folded_index: false,
        };
        let bytes = build_compact_pack(&input).unwrap();
        let mut registry = PackRegistry::new();
        registry.load_pack_bytes(bytes).unwrap();
        registry
    }

    fn verify_alignment(surface: &str, segments: &[MorphemeSegment]) {
        let mut offsets = vec![0];
        offsets.extend(Letters::new(surface).scan(0, |offset, letter| {
            *offset += letter.len();
            Some(*offset)
        }));
        let mut previous: Option<&MorphemeSegment> = None;
        for (idx, seg) in segments.iter().enumerate() {
            assert_eq!(
                offsets.get(seg.start_unit).copied(),
                Some(seg.start_byte),
                "segment {idx} start_byte mismatch on {surface}"
            );
            assert_eq!(
                offsets.get(seg.end_unit).copied(),
                Some(seg.end_byte),
                "segment {idx} end_byte mismatch on {surface}"
            );
            assert_eq!(
                surface.get(seg.start_byte..seg.end_byte),
                Some(seg.surface.as_str()),
                "segment {idx} surface slice mismatch on {surface}"
            );
            assert!(!seg.underlying.is_empty());
            assert!(!seg.gloss.is_empty());
            let (boundary, fused) = previous.map_or((0, false), |p| (p.end_unit, p.fused_right));
            assert_eq!(
                fused, seg.fused_left,
                "segment {idx} fused_left mismatch on {surface}"
            );
            assert_eq!(
                seg.start_unit.checked_add(usize::from(fused)),
                Some(boundary),
                "segment {idx} boundary mismatch on {surface}"
            );
            assert!(
                !(seg.fused_left && seg.fused_right && seg.end_unit == boundary),
                "segment {idx} shares one written unit across two boundaries on {surface}"
            );
            previous = Some(seg);
        }
        assert!(previous.is_some_and(|last| !last.fused_right && last.end_byte == surface.len()));
    }

    #[test]
    fn nominal_cases_obliques_plurals_pronouns_grantha_postpositions_and_clitics() {
        let registry = synthetic_noun_registry();
        let mut budget = LexiconBudget::default();

        // 1. Singular oblique `-அம் -> -அத்து` + stacked chariyai `இன்` + accusative.
        let res = analyze_nominal_candidates(
            "மரத்தினை",
            Some(&registry),
            &mut budget,
            NominalSearchOptions::default(),
        );
        assert!(!res.truncated);
        let top = &res.candidates[0].analysis;
        assert_eq!(top.lemma, "மரம்");
        assert_eq!(top.stem_source, StemSource::LexiconVerified);
        assert_eq!(top.features.case_number, Some(2));
        assert_eq!(top.features.case, Some(CaseTag::Accusative));
        assert_eq!(top.segments.len(), 4);
        verify_alignment("மரத்தினை", &top.segments);

        // 2. Plural `-கள்` (`மரங்களில்`): Case 7 locative ranks before analysis-only Case 5 ablative.
        let mut free_budget = LexiconBudget::default();
        let plural_loc = analyze_nominal_candidates(
            "மரங்களில்",
            None,
            &mut free_budget,
            NominalSearchOptions::default(),
        );
        assert_eq!(plural_loc.candidates.len(), 2);
        assert_eq!(
            plural_loc.candidates[0].analysis.features.number,
            Some(NumberTag::Plural)
        );
        assert_eq!(
            plural_loc.candidates[0].analysis.features.case_number,
            Some(7)
        );
        assert_eq!(
            plural_loc.candidates[1].analysis.features.case_number,
            Some(5)
        );
        assert!(!plural_loc.candidates[0].evidence.analysis_only);
        assert!(plural_loc.candidates[1].evidence.analysis_only);
        verify_alignment("மரங்களில்", &plural_loc.candidates[0].analysis.segments);

        // 3. `மக்களே`: clitic `-ஏ` (case 1) ties on affix layers and beats vocative (case 8).
        let makkalee = analyze_nominal_candidates(
            "மக்களே",
            None,
            &mut free_budget,
            NominalSearchOptions::default(),
        );
        assert_eq!(makkalee.candidates.len(), 2);
        assert_eq!(
            makkalee.candidates[0].analysis.features.case_number,
            Some(1)
        );
        assert_eq!(makkalee.candidates[0].analysis.features.clitics, vec!["ஏ"]);
        assert_eq!(
            makkalee.candidates[1].analysis.features.case_number,
            Some(8)
        );
        assert_eq!(
            makkalee.candidates[1].analysis.features.case,
            Some(CaseTag::Vocative)
        );

        // 4. Shared pronoun oblique `என்னை`: `நான்` ranks before classical `யான்`.
        let ennai = analyze_nominal_candidates(
            "என்னை",
            None,
            &mut free_budget,
            NominalSearchOptions::default(),
        );
        assert_eq!(ennai.candidates.len(), 2);
        assert_eq!(ennai.candidates[0].analysis.lemma, "நான்");
        assert_eq!(ennai.candidates[1].analysis.lemma, "யான்");
        assert!(!ennai.candidates[0].evidence.analysis_only);
        assert!(ennai.candidates[1].evidence.analysis_only);

        // 5. Classical `நின்னை` / `நும்மை` and SL `உமக்கு`.
        for (word, expected_lemma, expected_case) in [
            ("நின்னை", "நீ", CaseTag::Accusative),
            ("நும்மை", "நீர்", CaseTag::Accusative),
            ("உமக்கு", "நீர்", CaseTag::Dative),
            ("அவற்றை", "அவை", CaseTag::Accusative),
            ("எல்லாவற்றையும்", "எல்லாம்", CaseTag::Accusative),
            ("அதற்குப்பின்", "அது", CaseTag::Dative),
            ("அதைப்பற்றி", "அது", CaseTag::Accusative),
        ] {
            let r = analyze_nominal_candidates(
                word,
                None,
                &mut free_budget,
                NominalSearchOptions::default(),
            );
            assert!(!r.candidates.is_empty(), "{word}: expected candidate");
            assert_eq!(r.candidates[0].analysis.lemma, expected_lemma, "{word}");
            assert_eq!(
                r.candidates[0].analysis.features.case,
                Some(expected_case),
                "{word}"
            );
            verify_alignment(word, &r.candidates[0].analysis.segments);
            for rule in &r.candidates[0].analysis.punarchi_rules {
                assert!(rule_by_id(rule).is_some(), "{word}: unknown rule {rule}");
            }
        }

        // 6. Grantha loanwords + clitics + postposition chains.
        for (word, expected_lemma, use_lex) in [
            ("புஸ்தகத்தில்", "புஸ்தகம்", false),
            ("ராஜாவுக்கு", "ராஜா", true),
            ("பக்ஷிகள்", "பக்ஷி", false),
            ("ராஜாவுமா", "ராஜா", true),
            ("வீட்டிலிருந்தும்", "வீடு", false),
            ("ஊர்தோறும்", "ஊர்", false),
            ("கண்ணுமா", "கண்", false),
            ("பாட்டில்", "பாட்டு", false),
            ("காற்றில்", "காற்று", false),
            ("எழுத்தில்", "எழுத்து", false),
            ("மரங்களினை", "மரம்", true),
            ("மரங்களிற்கு", "மரம்", true),
            ("அதற்கு", "அது", false),
            ("அதனை", "அது", false),
            ("அதன்", "அது", false),
            ("யாருக்கு", "யார்", false),
            ("தான்", "தான்", false),
            ("தானும்", "தான்", false),
        ] {
            let lex = use_lex.then_some(&registry as &dyn LexiconStore);
            let mut b = LexiconBudget::default();
            let r = analyze_nominal_candidates(word, lex, &mut b, NominalSearchOptions::default());
            assert!(!r.candidates.is_empty(), "{word}");
            assert!(
                r.candidates
                    .iter()
                    .any(|c| c.analysis.lemma == expected_lemma),
                "{word}: expected {expected_lemma} in {:?}",
                r.candidates
            );
            verify_alignment(word, &r.candidates[0].analysis.segments);
            for rule in &r.candidates[0].analysis.punarchi_rules {
                assert!(rule_by_id(rule).is_some(), "{word}: unknown rule {rule}");
            }
        }

        // 7. Pack-backed bare root & lookup-cache reuse across Case 7 / Case 5 `இல்`.
        let mut cache_budget = LexiconBudget::default();
        let kuuttil = analyze_nominal_candidates(
            "கூட்டில்",
            Some(&registry),
            &mut cache_budget,
            NominalSearchOptions::default(),
        );
        assert_eq!(kuuttil.candidates.len(), 2);
        assert_eq!(kuuttil.candidates[0].analysis.features.case_number, Some(7));
        assert_eq!(kuuttil.candidates[1].analysis.features.case_number, Some(5));
        assert_eq!(
            cache_budget.used(),
            3,
            "should cache noun headword lookups across Case 7/5"
        );

        let bare_kai_free = analyze_nominal_candidates(
            "கை",
            None,
            &mut free_budget,
            NominalSearchOptions::default(),
        );
        assert!(bare_kai_free.candidates.is_empty());
        let bare_kai_lex = analyze_nominal_candidates(
            "கை",
            Some(&registry),
            &mut cache_budget,
            NominalSearchOptions::default(),
        );
        assert_eq!(bare_kai_lex.candidates.len(), 1);
        assert_eq!(
            bare_kai_lex.candidates[0].analysis.stem_source,
            StemSource::LexiconVerified
        );
    }

    #[test]
    fn nominal_dative_plural_increments_and_government() {
        let registry = synthetic_noun_registry();
        let read = |word, lexicon: Option<&dyn LexiconStore>| {
            analyze_nominal_candidates(
                word,
                lexicon,
                &mut LexiconBudget::default(),
                NominalSearchOptions::default(),
            )
            .candidates
        };
        // The compiled dative table licenses -க்கு after vowel-final stems.
        for (word, lemma) in [("அறிவுக்கு", "அறிவு"), ("பசுக்கு", "பசு")]
        {
            assert!(
                read(word, None).iter().any(|candidate| {
                    candidate.analysis.lemma == lemma
                        && candidate.analysis.features.case == Some(CaseTag::Dative)
                }),
                "{word}: missing dative reading for {lemma}"
            );
        }
        let door = read("கதவுக்கு", Some(&registry));
        assert_eq!(door[0].analysis.lemma, "கதவு");
        assert_eq!(door[0].analysis.stem_source, StemSource::LexiconVerified);

        // Nannool 244 allows the increment after a plural. A genitive can
        // govern the postposition declared as oblique in the nominal table.
        for (word, case, postposition) in [
            ("மரங்களினை", CaseTag::Accusative, None),
            ("மரங்களிற்கு", CaseTag::Dative, None),
            ("மரங்களின்மேல்", CaseTag::Genitive, Some("மேல்")),
            ("மரங்களின்கீழ்", CaseTag::Genitive, Some("கீழ்")),
        ] {
            let readings = read(word, None);
            assert!(
                readings.iter().any(|candidate| {
                    let a = &candidate.analysis;
                    a.lemma == "மரம்"
                        && a.features.number == Some(NumberTag::Plural)
                        && a.features.case == Some(case)
                        && a.features
                            .postpositions
                            .iter()
                            .map(String::as_str)
                            .eq(postposition)
                }),
                "{word}: missing plural {case:?} reading"
            );
            assert!(
                !readings.iter().any(|candidate| matches!(
                    candidate.analysis.lemma.as_str(),
                    "மரங்கள்" | "மரங்களின்"
                )),
                "{word}: singular lookalike"
            );
        }

        // The declared nominative host of வரை takes a citation pronoun.
        let nominative = read("நான்வரை", None);
        assert!(nominative.iter().any(|candidate| {
            let a = &candidate.analysis;
            a.lemma == "நான்"
                && a.pos == PosTag::Pronoun
                && a.features.case == Some(CaseTag::Nominative)
                && a.features.postpositions == ["வரை"]
        }));
        for (word, lemma, postposition) in [
            ("என்வரை", "நான்", "வரை"),
            ("மரத்துதோறும்", "மரம்", "தோறும்"),
            ("மரம்மேல்", "மரம்", "மேல்"),
        ] {
            assert!(
                !read(word, None).iter().any(|candidate| {
                    candidate.analysis.lemma == lemma
                        && candidate.analysis.features.postpositions == [postposition]
                }),
                "{word}: unlicensed postposition host"
            );
        }
    }

    #[test]
    fn nominal_respects_budget_and_non_tamil_boundaries() {
        let registry = synthetic_noun_registry();
        let mut zero_budget = LexiconBudget::new(0);
        let res = analyze_nominal_candidates(
            "மரத்தை",
            Some(&registry),
            &mut zero_budget,
            NominalSearchOptions::default(),
        );
        assert!(res.truncated);
        assert_eq!(
            res.candidates[0].analysis.stem_source,
            StemSource::RuleInferred
        );

        let mut limit_budget = LexiconBudget::default();
        let limited = analyze_nominal_candidates(
            "மரங்களில்",
            None,
            &mut limit_budget,
            NominalSearchOptions {
                max_proposals: 1,
                ..NominalSearchOptions::default()
            },
        );
        assert!(limited.truncated);
        assert_eq!(limited.candidates.len(), 1);
        assert_eq!(limited.candidates[0].analysis.features.case_number, Some(7));

        let zwj = char::from_u32(0x200D).unwrap();
        let with_zwj = format!("மரம்{zwj}களில்");
        let nfd = tamil_core::normalize_nfd("தோட்டத்தில்");
        for non_nominal in ["", "hello", "123", with_zwj.as_str(), nfd.as_str()] {
            // Note: NFD input is outside the NFC precondition and must safely yield empty without panics.
            let mut b = LexiconBudget::default();
            let r = analyze_nominal_candidates(
                non_nominal,
                None,
                &mut b,
                NominalSearchOptions::default(),
            );
            assert!(r.candidates.is_empty(), "{non_nominal:?}");
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(10_000))]

        #[test]
        fn nominal_candidates_respect_alignment_and_limits(
            units in proptest::collection::vec(
                prop_oneof![
                    8 => proptest::sample::select(vec!["க", "ம", "டி", "டு", "த்", "ள்", "வா", "ஸி"])
                        .prop_map(str::to_owned),
                    1 => any::<char>().prop_map(|scalar| scalar.to_string()),
                ],
                0..10,
            ),
            ending in proptest::sample::select(vec!["", "இல்", "த்தை", "ங்களுக்கு", "ங்களிலும்", "வுமா", "வரை"]),
            max_proposals in 1..=MAX_INVERSE_PROPOSALS,
        ) {
            let word = tamil_core::normalize_nfc(&format!("{}{ending}", units.concat()));
            let options = NominalSearchOptions { max_proposals, ..Default::default() };
            let analyze = || analyze_nominal_candidates(&word, None, &mut LexiconBudget::default(), options);
            let result = analyze();
            prop_assert_eq!(&result, &analyze());
            prop_assert!(result.candidates.len() <= max_proposals);
            for candidate in result.candidates {
                verify_alignment(&word, &candidate.analysis.segments);
            }
        }
    }

    #[test]
    fn shared_tight_proposal_budget_retains_noun_clitic_reading() {
        let mut search_budget = SearchBudget::new(MAX_CHART_STATES, 3);
        let res = analyze_nominal_candidates_with_budget(
            "வீட்டிலுமா",
            None,
            &mut LexiconBudget::default(),
            &mut search_budget,
            NominalSearchOptions::default(),
        );
        assert!(res.truncated);
        assert!(search_budget.is_truncated());
        assert_eq!(search_budget.proposals_used(), 3);
        assert_eq!(res.candidates.len(), 1);
        let only = &res.candidates[0].analysis;
        assert_eq!(only.lemma, "வீடு");
        assert_eq!(only.pos, PosTag::Noun);
        assert_eq!(only.features.case_number, Some(7));
        assert_eq!(only.features.clitics, vec!["உம்", "ஆ"]);
    }

    #[test]
    fn discarded_pronoun_does_not_suppress_accepted_noun_candidates() {
        // Unconstrained: accepted closed-class pronoun `அது` suppresses RuleInferred `அதுவா`.
        let full = analyze_nominal_candidates(
            "அதுவாவது",
            None,
            &mut LexiconBudget::default(),
            NominalSearchOptions::default(),
        );
        assert!(full
            .candidates
            .iter()
            .any(|c| c.analysis.pos == PosTag::Pronoun && c.analysis.lemma == "அது"));
        assert!(!full
            .candidates
            .iter()
            .any(|c| c.analysis.pos == PosTag::Noun
                && c.analysis.stem_source == StemSource::RuleInferred));

        // Tight budget (2 clitic peels + 1 RuleInferred noun = 3 proposals):
        // the subsequent pronoun proposal is discarded and must not delete `அதுவா`.
        let mut tight_budget = SearchBudget::new(MAX_CHART_STATES, 3);
        let tight = analyze_nominal_candidates_with_budget(
            "அதுவாவது",
            None,
            &mut LexiconBudget::default(),
            &mut tight_budget,
            NominalSearchOptions::default(),
        );
        assert!(tight.truncated);
        assert_eq!(tight_budget.proposals_used(), 3);
        assert!(!tight
            .candidates
            .iter()
            .any(|c| c.analysis.pos == PosTag::Pronoun));
        assert!(tight.candidates.iter().any(|c| {
            c.analysis.pos == PosTag::Noun
                && c.analysis.stem_source == StemSource::RuleInferred
                && c.analysis.lemma == "அதுவா"
        }));
    }

    #[test]
    fn test_helper_enforces_independent_state_proposal_and_clitic_limits() {
        // `max_states = 4` counts nominal slices independently of clitic-peel states.
        let bounded_states = analyze_nominal_candidates(
            "வீட்டிலுமா",
            None,
            &mut LexiconBudget::default(),
            NominalSearchOptions {
                max_states: 4,
                ..NominalSearchOptions::default()
            },
        );
        assert!(bounded_states.truncated);
        assert!(bounded_states
            .candidates
            .iter()
            .any(|c| c.analysis.lemma == "வீடு" && c.analysis.features.case_number == Some(7)));

        // Local NominalSearchOptions limits must not poison shared SearchBudget truncation
        // or charge a phantom state visit when stopping early.
        let mut shared = SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS);
        let local_capped = analyze_nominal_candidates_with_budget(
            "மரங்களில்",
            None,
            &mut LexiconBudget::default(),
            &mut shared,
            NominalSearchOptions {
                max_states: 1,
                ..NominalSearchOptions::default()
            },
        );
        assert!(local_capped.truncated);
        assert!(!shared.is_truncated());
        // 1 clitic state (`மரங்களில்`) + 1 nominal slice before hitting `max_states = 1`.
        assert_eq!(shared.states_used(), 2);
    }

    #[test]
    fn vocative_ablative_clitic_and_pronoun_case_guards_hold() {
        let voc_entries = ["சேய்", "பேய்", "தேவ்"]
            .into_iter()
            .enumerate()
            .map(|(index, headword)| CompactEntry {
                entry_id: format!("voc_unit_noun_{index}"),
                headword: headword.to_owned(),
                pos: Some("NOUN".to_owned()),
                source_id: "tamil-morph-test-fixture".to_owned(),
                ..CompactEntry::default()
            })
            .collect();
        let voc_bytes = build_compact_pack(&CompactPackInput {
            pack_id: "voc_unit_pack".to_owned(),
            pack_tier: PackTier::VerifiedOpen,
            rights_status: "test-fixture".to_owned(),
            license: "Apache-2.0".to_owned(),
            dataset_version: "test-fixture-1".to_owned(),
            description: "Vocative regression pack".to_owned(),
            source_ids: vec!["tamil-morph-test-fixture".to_owned()],
            attribution_notice: "Synthetic test fixture".to_owned(),
            entries: voc_entries,
            relations: Vec::new(),
            build_folded_index: false,
        })
        .unwrap();
        let mut voc_registry = PackRegistry::new();
        voc_registry.load_pack_bytes(voc_bytes).unwrap();

        // 1. Vocative direct stem (`சேயே`, `பேயே`, `தேவே` with lexicon) & pack-free Kurriyalugaram vocative (`நாடே`, `வீடே`, `உலகே`, `அரசே`).
        for (surface, expected_lemma, store) in [
            ("சேயே", "சேய்", Some(&voc_registry as &dyn LexiconStore)),
            ("பேயே", "பேய்", Some(&voc_registry as &dyn LexiconStore)),
            ("தேவே", "தேவ்", Some(&voc_registry as &dyn LexiconStore)),
            ("நாடே", "நாடு", None),
            ("வீடே", "வீடு", None),
            ("உலகே", "உலகு", None),
            ("அரசே", "அரசு", None),
        ] {
            let res = analyze_nominal_candidates(
                surface,
                store,
                &mut LexiconBudget::default(),
                NominalSearchOptions::default(),
            );
            assert!(
                res.candidates.iter().any(|c| {
                    c.analysis.lemma == expected_lemma
                        && c.analysis.pos == PosTag::Noun
                        && c.analysis.features.case == Some(CaseTag::Vocative)
                }),
                "{surface}: missing Vocative reading for {expected_lemma}: {:?}",
                res.candidates
                    .iter()
                    .map(|c| (&c.analysis.lemma, c.analysis.features.case))
                    .collect::<Vec<_>>()
            );
        }

        // 2. Cliticized literary ablative `-இனின்று`: `மரத்தினின்றும்`, `வீட்டினின்றே`.
        for (surface, expected_lemma, expected_clitic) in
            [("மரத்தினின்றும்", "மரம்", "உம்"), ("வீட்டினின்றே", "வீடு", "ஏ")]
        {
            let res = analyze_nominal_candidates(
                surface,
                None,
                &mut LexiconBudget::default(),
                NominalSearchOptions::default(),
            );
            assert!(
                res.candidates.iter().any(|c| {
                    c.analysis.lemma == expected_lemma
                        && c.analysis.features.case == Some(CaseTag::Ablative)
                        && c.analysis.features.clitics == vec![expected_clitic]
                }),
                "{surface}: missing Ablative+clitic reading for {expected_lemma}"
            );
        }

        // 3. Ungrammatical pronoun forms must not be accepted as ClosedClass pronouns.
        for bad in ["அதக்கு", "அதாய்", "அவன்க்கு", "அவள்க்கு", "அவர்கள்க்கு", "என்னக்கு"]
        {
            let res = analyze_nominal_candidates(
                bad,
                None,
                &mut LexiconBudget::default(),
                NominalSearchOptions::default(),
            );
            assert!(
                !res.candidates
                    .iter()
                    .any(|c| c.analysis.pos == PosTag::Pronoun),
                "{bad}: should not accept ClosedClass pronoun reading: {:?}",
                res.candidates
                    .iter()
                    .map(|c| (&c.analysis.lemma, c.analysis.pos, &c.analysis.features))
                    .collect::<Vec<_>>()
            );
        }
        // `அதே` must not parse as Case 8 Vocative pronoun.
        let atee = analyze_nominal_candidates(
            "அதே",
            None,
            &mut LexiconBudget::default(),
            NominalSearchOptions::default(),
        );
        assert!(
            !atee.candidates.iter().any(|c| {
                c.analysis.pos == PosTag::Pronoun
                    && c.analysis.features.case == Some(CaseTag::Vocative)
            }),
            "அதே should not emit Vocative pronoun"
        );
    }
}
