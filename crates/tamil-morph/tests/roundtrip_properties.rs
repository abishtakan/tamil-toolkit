mod support;

use proptest::prelude::*;
use tamil_core::normalize_nfc;
use tamil_morph::{
    morph_stem, MorphError, MorphProfile, PosTag, StemSource, MAX_MORPH_INPUT_BYTES,
};

/// The same immutable expectations are exercised by every Cargo feature-matrix invocation.
/// This guards against accidental feature-dependent stemming without attempting to toggle
/// Cargo features inside one process.
#[test]
fn stem_fixtures_are_feature_configuration_invariant() {
    let cases = [
        ("மரம்", "மரம்", PosTag::Unknown, StemSource::Passthrough),
        ("மரத்தில்", "மரம்", PosTag::Noun, StemSource::RuleInferred),
        ("வந்தாலும்", "வா", PosTag::Verb, StemSource::CuratedVerbTable),
    ];
    for (surface, lemma, pos, source) in cases {
        let result = morph_stem(surface, MorphProfile::default(), None)
            .unwrap_or_else(|error| panic!("{surface}: {error}"));
        assert_eq!(
            (&*result.lemma, result.pos, result.stem_source),
            (lemma, pos, source),
            "{surface}"
        );
    }
}

#[test]
fn joiners_and_protected_short_roots_are_preserved() {
    for word in [
        "கை",
        "தீ",
        "பூ",
        "மை",
        "நீ",
        "கல்",
        "பல்",
        "மண்",
        "பொன்",
        "உள்",
        "வா",
        "தா",
        "போ",
        "காடு",
        "கூடு",
        "படு",
    ] {
        let result = morph_stem(word, MorphProfile::default(), None).unwrap();
        assert_eq!(result.lemma, word, "protected root {word}");
    }
    let rows = support::load_morph_vectors().expect("load escaped joiner fixtures");
    for id in [
        "morph_stem_safety_zwj_internal_passthrough",
        "morph_stem_safety_zwnj_internal_passthrough",
        "morph_safety_zwj_passthrough",
        "morph_stem_safety_zwnj_trailing_passthrough",
    ] {
        let fixture = rows.iter().find(|row| row["id"] == id).expect(id);
        let word = fixture["input"]["word"]
            .as_str()
            .expect("joiner input word");
        let result = morph_stem(word, MorphProfile::default(), None).unwrap();
        assert_eq!(result.surface, word);
        assert_eq!(result.lemma, word);
        assert!(!result.changed);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    #[test]
    fn arbitrary_unicode_is_bounded_deterministic_and_never_panics(
        chars in proptest::collection::vec(any::<char>(), 0..=300),
    ) {
        let word: String = chars.into_iter().collect();
        let first = morph_stem(&word, MorphProfile::default(), None);
        if word.len() > MAX_MORPH_INPUT_BYTES {
            prop_assert_eq!(first, Err(MorphError::InputTooLong { bytes: word.len(), max_bytes: MAX_MORPH_INPUT_BYTES }));
        } else {
            prop_assert_eq!(&first, &morph_stem(&word, MorphProfile::default(), None));
            let result = first.unwrap();
            if word.chars().any(|scalar| matches!(scalar as u32, 0x200C | 0x200D)) {
                prop_assert_eq!(&result.surface, &word);
                prop_assert_eq!(&result.lemma, &word);
            } else {
                prop_assert_eq!(&result.surface, &normalize_nfc(&word));
            }
            prop_assert_eq!(result.changed, result.lemma != result.surface);
        }
    }

    #[test]
    fn byte_boundary_adversaries_are_cleanly_limited(
        scalar in any::<char>(),
        count in 0usize..=260,
    ) {
        let word: String = std::iter::repeat_n(scalar, count).collect();
        let result = morph_stem(&word, MorphProfile::default(), None);
        if word.len() > MAX_MORPH_INPUT_BYTES {
            prop_assert!(matches!(result, Err(MorphError::InputTooLong { .. })), "unexpected result: {:?}", result);
        } else {
            prop_assert!(result.is_ok());
        }
    }
}

#[cfg(feature = "analyze")]
mod generation_roundtrips {
    use super::support;
    use serde::Deserialize;
    use tamil_core::normalize_nfc;
    use tamil_lexicon::{LexiconStore, PackRegistry};
    use tamil_morph::{
        morph_analyze, morph_stem, AnalyzeOptions, GenerateRequest, GrammaticalFeatures,
        MorphProfile, PosTag, VerbalConstruction,
    };

    #[derive(Deserialize)]
    struct Input {
        lemma: String,
        pos: PosTag,
        #[serde(default)]
        verb_class: Option<String>,
        #[serde(default)]
        features: GrammaticalFeatures,
        #[serde(default = "default_lexicon")]
        use_lexicon: bool,
    }

    fn default_lexicon() -> bool {
        true
    }

    struct Case {
        id: String,
        request: GenerateRequest,
        use_lexicon: bool,
        surface: String,
    }

    fn reviewed_domain() -> (Vec<Case>, PackRegistry) {
        let rows = support::load_morph_vectors().unwrap();
        let cases: Vec<_> = rows
            .into_iter()
            .filter(|r| r["op"] == "morph_generate" && r["expected"].is_object())
            .map(|row| {
                let input: Input = serde_json::from_value(row["input"].clone()).unwrap();
                let request = GenerateRequest {
                    lemma: input.lemma,
                    pos: input.pos,
                    verb_class: input
                        .verb_class
                        .as_deref()
                        .map(str::parse)
                        .transpose()
                        .unwrap(),
                    features: input.features,
                    profile: MorphProfile::default(),
                };
                Case {
                    id: row["id"].as_str().unwrap().to_owned(),
                    request,
                    use_lexicon: input.use_lexicon,
                    surface: row["expected"]["surface"].as_str().unwrap().to_owned(),
                }
            })
            .collect();
        assert!(cases.len() >= 40);
        for pos in [PosTag::Noun, PosTag::Pronoun, PosTag::Verb] {
            assert!(cases.iter().any(|case| case.request.pos == pos));
        }
        let mut entries = support::synthetic_noun_entries();
        entries.extend(support::synthetic_verb_entries());
        let pack = support::synthetic_v2_registry("morph_roundtrip_fixture", entries).unwrap();
        (cases, pack)
    }

    fn compatible_features(wanted: &GrammaticalFeatures, actual: &GrammaticalFeatures) -> bool {
        wanted
            .construction
            .is_none_or(|value| actual.construction == Some(value))
            && wanted
                .number
                .is_none_or(|value| actual.number == Some(value))
            && wanted
                .case_number
                .is_none_or(|value| actual.case_number == Some(value))
            && wanted.case.is_none_or(|value| actual.case == Some(value))
            && wanted.tense.is_none_or(|value| actual.tense == Some(value))
            && wanted
                .polarity
                .is_none_or(|value| actual.polarity == Some(value))
            && wanted.mood.is_none_or(|value| actual.mood == Some(value))
            && wanted.png.is_none_or(|value| actual.png == Some(value))
            && wanted
                .nominalizer
                .as_ref()
                .is_none_or(|value| actual.nominalizer.as_ref() == Some(value))
            && wanted.auxiliaries == actual.auxiliaries
            && wanted.clitics == actual.clitics
            && (wanted.postpositions.is_empty() || wanted.postpositions == actual.postpositions)
    }

    fn check_roundtrip(
        case: &Case,
        surface: &str,
        store: Option<&dyn LexiconStore>,
    ) -> Result<(), String> {
        let wanted = &case.request;
        let lemma = normalize_nfc(&wanted.lemma);
        let analyzed = morph_analyze(
            surface,
            &AnalyzeOptions {
                max_analyses: 5,
                ..Default::default()
            },
            store,
        )
        .map_err(|error| error.to_string())?;
        if !analyzed.analyses.iter().any(|analysis| {
            analysis.lemma == lemma
                && analysis.pos == wanted.pos
                && wanted.verb_class.is_none_or(|class| {
                    analysis.features.verb_class.and_then(|info| info.sub_class) == Some(class)
                })
                && compatible_features(&wanted.features, &analysis.features)
        }) {
            return Err(format!(
                "{}: {surface}: no compatible reading in top 5 ({:?})",
                case.id,
                analyzed
                    .analyses
                    .iter()
                    .map(|a| (&a.lemma, a.pos, &a.features))
                    .collect::<Vec<_>>()
            ));
        }
        // Stem round trips require a unique citation reading from the standalone selector.
        // The accusative plus focus-clitic form also permits a competing suffix parse.
        if wanted.features.construction != Some(VerbalConstruction::ParticipialNoun)
            && wanted.features.postpositions.is_empty()
            && case.id != "morph_generate_noun_puttakattaittaan_sg_acc_clitic"
        {
            let stemmed =
                morph_stem(surface, wanted.profile, store).map_err(|error| error.to_string())?;
            if stemmed.lemma != lemma {
                return Err(format!(
                    "{}: {surface}: expected stem {lemma}, got {}",
                    case.id, stemmed.lemma
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn reviewed_expected_forms_are_in_the_roundtrip_domain() {
        let (cases, pack) = reviewed_domain();
        let failures: Vec<_> = cases
            .iter()
            .filter_map(|case| {
                check_roundtrip(
                    case,
                    &case.surface,
                    case.use_lexicon.then_some(&pack as &dyn LexiconStore),
                )
                .err()
            })
            .collect();
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[cfg(feature = "generate")]
    #[test]
    fn reviewed_generation_fixtures_roundtrip_over_10000_samples() {
        use proptest::{
            prop_assert_eq,
            test_runner::{Config, TestCaseError, TestRunner},
        };
        let (cases, pack) = reviewed_domain();
        let mut runner = TestRunner::new(Config::with_cases(10_000));
        runner
            .run(&(0..cases.len()), |index| {
                let case = &cases[index];
                let mounted = case.use_lexicon.then_some(&pack as &dyn LexiconStore);
                let generated = tamil_morph::morph_generate(&case.request, mounted)
                    .map_err(|error| TestCaseError::fail(format!("{}: {error}", case.id)))?;
                prop_assert_eq!(&generated.surface, &case.surface, "{}", case.id);
                check_roundtrip(case, &generated.surface, mounted).map_err(TestCaseError::fail)
            })
            .unwrap();
    }
}
