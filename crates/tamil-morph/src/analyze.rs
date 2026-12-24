//! Bounded chart coordinator, deduplicator, and total-ranking entry point (`senthamizh-v1`).
//!
//! Coordinates nominal and verbal candidate producers under shared
//! chart-state, inverse-proposal, clitic-layer, lexicon-lookup, and output-size budgets.

use tamil_core::{classify_quantity, LetterQuantity, Letters};
use tamil_lexicon::LexiconStore;
use tamil_norm::normalize_nfc;
use tamil_punarchi::phonology::contains_joiner;
use tamil_punarchi::tables::in_closed_class;

use crate::clitic::SearchBudget;
use crate::lexicon_bridge::{lookup_headword, LexiconBudget};
use crate::nominal::{analyze_nominal_candidates_with_budget, NominalSearchOptions};
use crate::verbal::{analyze_verbal_candidates_with_budget, VerbalSearchOptions};
use crate::{
    AnalysisEvidence, AnalyzeOptions, AnalyzeResult, CaseTag, GrammaticalFeatures, MoodTag,
    MorphAnalysis, MorphError, MorphemeSegment, MorphemeSlot, PosTag, StemSource,
    VerbalConstruction, HARD_MAX_ANALYSES, MAX_CHART_STATES, MAX_CLITIC_LAYERS,
    MAX_INVERSE_PROPOSALS, MAX_MORPH_INPUT_BYTES,
};

/// Analyze a single literary Tamil word into ranked morphological readings.
///
/// Rejects raw inputs larger than [`MAX_MORPH_INPUT_BYTES`] before NFC normalization,
/// returns an empty list on blank inputs, preserves `ZWJ`/`ZWNJ` verbatim as a single
/// passthrough reading, and returns a single passthrough reading for non-Tamil tokens.
pub fn morph_analyze(
    surface: &str,
    options: &AnalyzeOptions,
    lexicon: Option<&dyn LexiconStore>,
) -> Result<AnalyzeResult, MorphError> {
    let mut lexicon_budget = LexiconBudget::default();
    let mut search_budget = SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS);
    analyze_with_budgets(
        surface,
        options,
        lexicon,
        &mut lexicon_budget,
        &mut search_budget,
        MAX_CLITIC_LAYERS,
    )
}

pub(crate) fn analyze_with_budgets(
    surface: &str,
    options: &AnalyzeOptions,
    lexicon: Option<&dyn LexiconStore>,
    lexicon_budget: &mut LexiconBudget,
    search_budget: &mut SearchBudget,
    max_clitics: usize,
) -> Result<AnalyzeResult, MorphError> {
    if surface.len() > MAX_MORPH_INPUT_BYTES {
        return Err(MorphError::InputTooLong {
            bytes: surface.len(),
            max_bytes: MAX_MORPH_INPUT_BYTES,
        });
    }

    let has_joiner = contains_joiner(surface);
    let normalized = if has_joiner {
        surface.to_owned()
    } else {
        normalize_nfc(surface)
    };

    if normalized.len() > MAX_MORPH_INPUT_BYTES {
        return Err(MorphError::InputTooLong {
            bytes: normalized.len(),
            max_bytes: MAX_MORPH_INPUT_BYTES,
        });
    }

    if normalized.trim().is_empty() {
        return Ok(AnalyzeResult {
            profile: options.profile,
            surface: normalized,
            truncated: false,
            analyses: Vec::new(),
        });
    }

    if has_joiner || !is_pure_tamil_token(&normalized) {
        return Ok(AnalyzeResult {
            profile: options.profile,
            analyses: vec![whole_word_analysis(&normalized, "passthrough")],
            surface: normalized,
            truncated: false,
        });
    }

    let nominal = analyze_nominal_candidates_with_budget(
        &normalized,
        lexicon,
        lexicon_budget,
        search_budget,
        NominalSearchOptions {
            max_proposals: MAX_INVERSE_PROPOSALS,
            max_states: MAX_CHART_STATES,
            max_clitics: max_clitics.min(MAX_CLITIC_LAYERS),
        },
    );

    let mut candidates: Vec<(MorphAnalysis, AnalysisEvidence)> = nominal
        .candidates
        .into_iter()
        .map(|cand| (cand.analysis, cand.evidence))
        .collect();

    let verbal = analyze_verbal_candidates_with_budget(
        &normalized,
        lexicon,
        lexicon_budget,
        search_budget,
        VerbalSearchOptions {
            max_clitics,
            ..VerbalSearchOptions::default()
        },
    );
    candidates.extend(
        verbal
            .candidates
            .into_iter()
            .map(|c| (c.analysis, c.evidence)),
    );
    candidates.extend(other_headword(&normalized, lexicon, lexicon_budget));
    let mut truncated = nominal.truncated
        || verbal.truncated
        || lexicon_budget.is_truncated()
        || search_budget.is_truncated();

    filter_cross_pos_guesses(&mut candidates);
    let max_analyses = options.max_analyses.clamp(1, HARD_MAX_ANALYSES);
    let mut analyses = dedup_and_rank_candidates(&mut candidates);
    if analyses.len() > max_analyses {
        analyses.truncate(max_analyses);
        truncated = true;
    }

    Ok(AnalyzeResult {
        profile: options.profile,
        surface: normalized,
        truncated,
        analyses,
    })
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum CrossPosEvidence {
    Suffix,
    Inflection,
    Paradigm,
    /// A noun with a licensed clitic but no oblique, plural, or increment evidence.
    CaseCliticHost,
    InflectedCliticHost,
    BoundPostposition,
    Attested,
}

fn cross_pos_evidence(analysis: &MorphAnalysis, evidence: AnalysisEvidence) -> CrossPosEvidence {
    let features = &analysis.features;
    // A licensed cliticized infinitive can coincide with an independently
    // reconstructed case form. A known verb lemma cannot settle this boundary.
    if analysis.stem_source != StemSource::RuleInferred {
        return if features.mood == Some(MoodTag::Infinitive) && !features.clitics.is_empty() {
            CrossPosEvidence::Inflection
        } else {
            CrossPosEvidence::Attested
        };
    }
    if analysis.pos != PosTag::Verb {
        // The closed class of Nannul 164 names the noun itself (`கதவு`, `செலவு`).
        if analysis.pos == PosTag::Noun
            && in_closed_class("mutriyalugaram_elision_stems", &analysis.lemma)
            && !in_closed_class("demonstrative_u_stems", &analysis.lemma)
        {
            return CrossPosEvidence::Attested;
        }
        if !features.postpositions.is_empty() {
            return CrossPosEvidence::BoundPostposition;
        }
        let has_oblique = analysis.segments.iter().any(|segment| {
            matches!(
                segment.slot,
                MorphemeSlot::Oblique | MorphemeSlot::Chariyai | MorphemeSlot::Plural
            )
        });
        let has_clitic = !evidence.analysis_only && !features.clitics.is_empty();
        // `த்`/`க்` doubles before a clitic only after the accusative and the dative.
        let doubling = has_clitic
            && matches!(features.case, Some(CaseTag::Accusative | CaseTag::Dative))
            && analysis
                .segments
                .windows(2)
                .any(|pair| pair[0].gloss == "valimigal" && pair[1].slot == MorphemeSlot::Clitic);
        if doubling {
            return CrossPosEvidence::InflectedCliticHost;
        }
        if features.case_number.is_some_and(|case| case > 1) && has_oblique {
            return if has_clitic {
                CrossPosEvidence::InflectedCliticHost
            } else {
                CrossPosEvidence::Inflection
            };
        }
        if analysis.pos == PosTag::Noun && has_clitic {
            return CrossPosEvidence::CaseCliticHost;
        }
    } else if matches!(
        features.mood,
        Some(MoodTag::Finite | MoodTag::Conditional | MoodTag::NegativeConditional)
    ) || features.construction == Some(VerbalConstruction::ParticipialNoun)
    {
        return if features.clitics.is_empty() {
            CrossPosEvidence::Paradigm
        } else {
            CrossPosEvidence::InflectedCliticHost
        };
    }
    CrossPosEvidence::Suffix
}

// Drop a guess only when it is a bare suffix match or a classical ending against stronger
// evidence, or when the other part of speech has an attested, postposition-bound, or
// oblique-plus-clitic reading. Other inflected guesses stay and are ranked by that evidence.
fn filter_cross_pos_guesses(candidates: &mut Vec<(MorphAnalysis, AnalysisEvidence)>) {
    let mut nominal = None;
    let mut verbal = None;
    for (analysis, evidence) in candidates.iter() {
        let strongest = if analysis.pos == PosTag::Verb {
            &mut verbal
        } else {
            &mut nominal
        };
        *strongest = (*strongest).max(Some(cross_pos_evidence(analysis, *evidence)));
    }
    candidates.retain(|(analysis, evidence)| {
        if analysis.stem_source != StemSource::RuleInferred {
            return true;
        }
        let opposite = if analysis.pos == PosTag::Verb {
            nominal
        } else {
            verbal
        };
        let own = cross_pos_evidence(analysis, *evidence);
        Some(own) >= opposite
            || (own > CrossPosEvidence::Suffix
                && !evidence.analysis_only
                && opposite < Some(CrossPosEvidence::InflectedCliticHost))
    });
}

fn is_pure_tamil_token(nfc: &str) -> bool {
    !nfc.is_empty()
        && !contains_joiner(nfc)
        && !nfc.chars().any(char::is_whitespace)
        && Letters::new(nfc).all(|unit| classify_quantity(unit) != LetterQuantity::Other)
}

fn whole_word_analysis(surface: &str, gloss: &str) -> MorphAnalysis {
    MorphAnalysis {
        lemma: surface.to_owned(),
        pos: PosTag::Unknown,
        stem_source: StemSource::Passthrough,
        features: GrammaticalFeatures::default(),
        segments: vec![MorphemeSegment {
            slot: MorphemeSlot::Pakuti,
            underlying: surface.to_owned(),
            surface: surface.to_owned(),
            gloss: gloss.to_owned(),
            start_byte: 0,
            end_byte: surface.len(),
            start_unit: 0,
            end_unit: Letters::new(surface).count(),
            fused_left: false,
            fused_right: false,
        }],
        punarchi_rules: Vec::new(),
    }
}

/// Read an attested headword outside the noun, verb, and pronoun paradigms (`மிக`, `ஆனால்`).
///
/// A pack part of speech without a `PosTag` (such as `DET`) is reported as `Unknown`.
fn other_headword(
    surface: &str,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
) -> Vec<(MorphAnalysis, AnalysisEvidence)> {
    if lexicon.is_none() {
        return Vec::new();
    }
    let hit = lookup_headword(surface, None, lexicon, budget);
    if !hit.attested || !hit.canonical_match {
        return Vec::new();
    }
    let tags = if hit.pos_tags.is_empty() {
        vec![PosTag::Unknown]
    } else {
        hit.pos_tags
    };
    tags.into_iter()
        .filter(|pos| !matches!(pos, PosTag::Noun | PosTag::Verb | PosTag::Pronoun))
        .map(|pos| {
            let mut analysis = whole_word_analysis(surface, "root");
            analysis.pos = pos;
            analysis.stem_source = StemSource::LexiconVerified;
            let evidence = AnalysisEvidence {
                exact_pos_match: true,
                exact_construction: true,
                ..AnalysisEvidence::default()
            };
            (analysis, evidence)
        })
        .collect()
}

fn dedup_and_rank_candidates(
    candidates: &mut [(MorphAnalysis, AnalysisEvidence)],
) -> Vec<MorphAnalysis> {
    if candidates.is_empty() {
        return Vec::new();
    }

    candidates.sort_by(|(a, a_ev), (b, b_ev)| {
        a.compare_identity(b)
            .then_with(|| a_ev.compare_duplicate(a, *b_ev, b))
    });

    let mut deduped: Vec<(MorphAnalysis, AnalysisEvidence)> = Vec::with_capacity(candidates.len());
    for (analysis, evidence) in candidates.iter() {
        if deduped
            .last()
            .is_some_and(|(prev, _)| prev.compare_identity(analysis).is_eq())
        {
            continue;
        }
        deduped.push((analysis.clone(), *evidence));
    }

    deduped.sort_by(|(a, a_ev), (b, b_ev)| {
        a_ev.compare_source(a, *b_ev, b)
            .then_with(|| cross_pos_evidence(b, *b_ev).cmp(&cross_pos_evidence(a, *a_ev)))
            .then_with(|| a_ev.compare(a, *b_ev, b))
    });
    deduped.into_iter().map(|(analysis, _)| analysis).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tamil_lexicon::{
        build_compact_pack, CompactEntry, CompactPackInput, PackRegistry, PackTier,
    };

    #[test]
    fn nominal_suffix_guesses_do_not_displace_inferred_conditionals() {
        for (surface, lemma) in [("மினுக்கினாலும்", "மினுக்கு"), ("நடித்தாலும்", "நடி")]
        {
            let result = morph_analyze(surface, &AnalyzeOptions::default(), None).unwrap();
            assert!(
                result.analyses.iter().any(|analysis| {
                    analysis.lemma == lemma
                        && analysis.pos == PosTag::Verb
                        && analysis.stem_source == StemSource::RuleInferred
                        && analysis.features.mood == Some(MoodTag::Conditional)
                        && analysis.features.clitics == ["உம்"]
                }),
                "missing inferred conditional for {surface}: {:?}",
                result.analyses
            );
        }
    }

    fn maram_registry() -> PackRegistry {
        let input = CompactPackInput {
            pack_id: "analyze_unit_test_pack".to_owned(),
            pack_tier: PackTier::VerifiedOpen,
            rights_status: "test-fixture".to_owned(),
            license: "Apache-2.0".to_owned(),
            dataset_version: "test-fixture-1".to_owned(),
            description: "Analyze unit test synthetic pack".to_owned(),
            source_ids: vec!["tamil-morph-test-fixture".to_owned()],
            attribution_notice: "Synthetic test fixture".to_owned(),
            entries: vec![CompactEntry {
                entry_id: "analyze_unit_maram".to_owned(),
                headword: "மரம்".to_owned(),
                pos: Some("NOUN".to_owned()),
                source_id: "tamil-morph-test-fixture".to_owned(),
                ..CompactEntry::default()
            }],
            relations: Vec::new(),
            build_folded_index: false,
        };
        let bytes = build_compact_pack(&input).unwrap();
        let mut registry = PackRegistry::new();
        registry.load_pack_bytes(bytes).unwrap();
        registry
    }

    #[test]
    fn raw_byte_limit_checked_before_nfc_normalization() {
        // NFD `கொ` is 9 bytes per letter vs 6 bytes in NFC `கொ`.
        let nfd_ko = tamil_core::normalize_nfd("கொ");
        let over_raw = nfd_ko.repeat(29); // 261 raw bytes > 256, even though NFC is 174 bytes.
        assert!(over_raw.len() > MAX_MORPH_INPUT_BYTES);
        assert!(normalize_nfc(&over_raw).len() <= MAX_MORPH_INPUT_BYTES);

        let err = morph_analyze(&over_raw, &AnalyzeOptions::default(), None).unwrap_err();
        assert_eq!(
            err,
            MorphError::InputTooLong {
                bytes: over_raw.len(),
                max_bytes: MAX_MORPH_INPUT_BYTES,
            }
        );

        let at_limit = format!("{}a", "\u{0B85}".repeat(MAX_MORPH_INPUT_BYTES / 3));
        assert_eq!(at_limit.len(), MAX_MORPH_INPUT_BYTES);
        assert!(morph_analyze(&at_limit, &AnalyzeOptions::default(), None).is_ok());
    }

    #[test]
    fn blank_unsupported_and_joiner_passthrough_contracts() {
        for blank in ["", " ", "  \t\n "] {
            let res = morph_analyze(blank, &AnalyzeOptions::default(), None).unwrap();
            assert_eq!(res.surface, blank);
            assert!(!res.truncated);
            assert!(res.analyses.is_empty(), "blank input {blank:?}");
        }

        // Joiner (ZWJ and ZWNJ) must stay verbatim without NFC normalization.
        let zwj = char::from_u32(0x200D).unwrap();
        let zwnj = char::from_u32(0x200C).unwrap();
        let nfd_with_zwj = format!("{}{zwj}இல்", tamil_core::normalize_nfd("தோட்டம்"));
        let nfd_with_zwnj = format!("மரம்{zwnj}கள்");
        for joiner_input in [nfd_with_zwj.as_str(), nfd_with_zwnj.as_str()] {
            let res = morph_analyze(joiner_input, &AnalyzeOptions::default(), None).unwrap();
            assert_eq!(res.surface, joiner_input);
            assert!(!res.truncated);
            assert_eq!(res.analyses.len(), 1);
            let only = &res.analyses[0];
            assert_eq!(only.lemma, joiner_input);
            assert_eq!(only.pos, PosTag::Unknown);
            assert_eq!(only.stem_source, StemSource::Passthrough);
            assert_eq!(only.features, GrammaticalFeatures::default());
            assert_eq!(only.segments.len(), 1);
            assert_eq!(only.segments[0].surface, joiner_input);
            assert_eq!(only.segments[0].end_byte, joiner_input.len());
            assert_eq!(
                only.segments[0].end_unit,
                Letters::new(joiner_input).count()
            );
        }

        // Unsupported tokens (Latin, digits, punctuation, internal spaces) become Passthrough.
        for unsupported in ["hello", "123", "௧௨௩", "மரம்.", "மரம் கள்"]
        {
            let res = morph_analyze(unsupported, &AnalyzeOptions::default(), None).unwrap();
            assert_eq!(res.surface, normalize_nfc(unsupported));
            assert!(!res.truncated);
            assert_eq!(res.analyses.len(), 1);
            assert_eq!(res.analyses[0].pos, PosTag::Unknown);
            assert_eq!(res.analyses[0].stem_source, StemSource::Passthrough);
            assert_eq!(res.analyses[0].lemma, res.surface);
            assert_eq!(res.analyses[0].segments[0].end_byte, res.surface.len());
        }
    }

    #[test]
    fn enforces_output_clitic_layer_and_shared_work_budgets() {
        // 1. Output max_analyses cap and HARD_MAX_ANALYSES clamping.
        let one = morph_analyze(
            "மரங்களில்",
            &AnalyzeOptions {
                max_analyses: 1,
                ..AnalyzeOptions::default()
            },
            None,
        )
        .unwrap();
        assert!(one.truncated);
        assert_eq!(one.analyses.len(), 1);
        assert_eq!(one.analyses[0].features.case_number, Some(7));

        let clamped = morph_analyze(
            "மரங்களில்",
            &AnalyzeOptions {
                max_analyses: HARD_MAX_ANALYSES + 100,
                ..AnalyzeOptions::default()
            },
            None,
        )
        .unwrap();
        assert!(!clamped.truncated);
        assert_eq!(clamped.analyses.len(), 2);

        // 2. Clitic layer cap: 4 stacked clitics (`மட்டும்`+`தான்`+`ஏ`+`ஆம்`) exceed MAX_CLITIC_LAYERS=3.
        let four_clitics =
            morph_analyze("அதுமட்டும்தானேயாம்", &AnalyzeOptions::default(), None).unwrap();
        assert!(four_clitics.truncated);
        assert!(four_clitics
            .analyses
            .iter()
            .all(|a| a.features.clitics.len() <= MAX_CLITIC_LAYERS));

        let one_clitic_cap = analyze_with_budgets(
            "வீட்டிலுமா",
            &AnalyzeOptions::default(),
            None,
            &mut LexiconBudget::default(),
            &mut SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS),
            1,
        )
        .unwrap();
        assert!(one_clitic_cap.truncated);
        assert!(one_clitic_cap
            .analyses
            .iter()
            .all(|a| a.features.clitics.len() <= 1));

        // 3. Shared chart-state cap across clitic + nominal search.
        let mut tight_states = SearchBudget::new(1, MAX_INVERSE_PROPOSALS);
        let state_limited = analyze_with_budgets(
            "வீட்டிலுமா",
            &AnalyzeOptions::default(),
            None,
            &mut LexiconBudget::default(),
            &mut tight_states,
            MAX_CLITIC_LAYERS,
        )
        .unwrap();
        assert!(state_limited.truncated);
        assert!(tight_states.is_truncated());

        // 4. Shared inverse-proposal cap across clitic + nominal search.
        let mut tight_proposals = SearchBudget::new(MAX_CHART_STATES, 1);
        let proposal_limited = analyze_with_budgets(
            "மரங்களில்",
            &AnalyzeOptions::default(),
            None,
            &mut LexiconBudget::default(),
            &mut tight_proposals,
            MAX_CLITIC_LAYERS,
        )
        .unwrap();
        assert!(proposal_limited.truncated);
        assert!(proposal_limited.analyses.len() <= 1);
        assert!(tight_proposals.is_truncated());

        // 5. Shared lexicon lookup budget exhaustion surfaces truncation and degrades cleanly.
        let registry = maram_registry();
        let mut zero_lex = LexiconBudget::new(0);
        let lex_limited = analyze_with_budgets(
            "மரத்தை",
            &AnalyzeOptions::default(),
            Some(&registry),
            &mut zero_lex,
            &mut SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS),
            MAX_CLITIC_LAYERS,
        )
        .unwrap();
        assert!(lex_limited.truncated);
        assert_eq!(
            lex_limited.analyses[0].stem_source,
            StemSource::RuleInferred
        );
    }

    #[test]
    fn noun_clitic_survives_three_inverse_proposals() {
        let mut search_budget = SearchBudget::new(MAX_CHART_STATES, 3);
        let result = analyze_with_budgets(
            "வீட்டிலுமா",
            &AnalyzeOptions::default(),
            None,
            &mut LexiconBudget::default(),
            &mut search_budget,
            MAX_CLITIC_LAYERS,
        )
        .unwrap();

        assert!(result.truncated, "secondary readings should be truncated");
        let top = result.analyses.first().expect("top noun reading");
        assert_eq!(top.lemma, "வீடு");
        assert_eq!(top.pos, PosTag::Noun);
        assert_eq!(top.features.case_number, Some(7));
    }

    #[test]
    fn dedup_and_total_ranking_prefer_stronger_source_and_fewer_segments() {
        let make_seg = |surface: &str, start: usize, end: usize| MorphemeSegment {
            slot: MorphemeSlot::Pakuti,
            underlying: surface.to_owned(),
            surface: surface.to_owned(),
            gloss: "root".to_owned(),
            start_byte: start,
            end_byte: end,
            start_unit: start,
            end_unit: end,
            fused_left: false,
            fused_right: false,
        };

        let weak_dup = MorphAnalysis {
            lemma: "மரம்".to_owned(),
            pos: PosTag::Noun,
            stem_source: StemSource::RuleInferred,
            features: GrammaticalFeatures::default(),
            segments: vec![make_seg("ம", 0, 3), make_seg("ரம்", 3, 9)],
            punarchi_rules: Vec::new(),
        };
        let strong_dup = MorphAnalysis {
            lemma: "மரம்".to_owned(),
            pos: PosTag::Noun,
            stem_source: StemSource::LexiconVerified,
            features: GrammaticalFeatures::default(),
            segments: vec![make_seg("மரம்", 0, 9)],
            punarchi_rules: Vec::new(),
        };
        let closed_other = MorphAnalysis {
            lemma: "அது".to_owned(),
            pos: PosTag::Pronoun,
            stem_source: StemSource::ClosedClass,
            features: GrammaticalFeatures::default(),
            segments: vec![make_seg("அது", 0, 9)],
            punarchi_rules: Vec::new(),
        };

        let mut list = vec![
            (
                weak_dup,
                AnalysisEvidence {
                    exact_pos_match: false,
                    analysis_only: false,
                    exact_construction: true,
                    affix_layers: 0,
                },
            ),
            (
                closed_other,
                AnalysisEvidence {
                    exact_pos_match: false,
                    analysis_only: false,
                    exact_construction: true,
                    affix_layers: 0,
                },
            ),
            (
                strong_dup,
                AnalysisEvidence {
                    exact_pos_match: true,
                    analysis_only: false,
                    exact_construction: true,
                    affix_layers: 0,
                },
            ),
        ];

        let ranked = dedup_and_rank_candidates(&mut list);
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].lemma, "மரம்");
        assert_eq!(ranked[0].stem_source, StemSource::LexiconVerified);
        assert_eq!(ranked[0].segments.len(), 1);
        assert_eq!(ranked[1].lemma, "அது");
    }
}
