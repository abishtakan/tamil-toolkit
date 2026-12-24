mod support;

#[test]
fn generate_fixture_structure_is_checked_without_runtime_feature() {
    let rows = support::load_morph_vectors().expect("load morph vectors");
    let selected = rows
        .iter()
        .filter(|row| {
            row["op"] == "morph_generate"
                && row["id"]
                    .as_str()
                    .is_some_and(|id| id.starts_with("morph_generate_"))
                && row["tags"]
                    .as_array()
                    .is_some_and(|tags| tags.iter().any(|tag| tag == "generate"))
        })
        .collect::<Vec<_>>();
    assert_eq!(
        selected.len(),
        81,
        "all planned generate fixtures must be present"
    );
    for row in selected {
        let id = row["id"].as_str().expect("fixture id");
        assert!(row["input"].is_object(), "{id}: input must be an object");
        assert!(
            row["expected"].is_object() ^ row["expected_error"].is_string(),
            "{id}: exactly one typed expectation or error is required"
        );
        if let Some(expected) = row["expected"].as_object() {
            for field in ["profile", "surface", "alternatives", "segments"] {
                assert!(
                    expected.contains_key(field),
                    "{id}: missing expected.{field}"
                );
            }
            assert!(
                expected["surface"].is_string(),
                "{id}: surface must be a string"
            );
            assert!(
                expected["alternatives"].is_array(),
                "{id}: alternatives must be an array"
            );
            assert!(
                expected["segments"].is_array(),
                "{id}: segments must be an array"
            );
        }
    }
}

#[cfg(feature = "generate")]
mod runtime {
    use super::support;

    use serde::Deserialize;
    use tamil_core::{normalize_nfc, Letters};
    use tamil_lexicon::LexiconStore;
    use tamil_morph::{
        morph_generate, CaseTag, GenerateRequest, GenerateResult, GrammaticalFeatures, MoodTag,
        MorphError, MorphProfile, NumberTag, PngTag, Polarity, PosTag, TenseTag,
        VerbalConstruction, MAX_MORPH_INPUT_BYTES,
    };

    #[derive(Deserialize)]
    struct WireInput {
        lemma: String,
        pos: tamil_morph::PosTag,
        #[serde(default)]
        verb_class: Option<String>,
        #[serde(default)]
        features: tamil_morph::GrammaticalFeatures,
        #[serde(default)]
        profile: Option<String>,
        #[serde(default = "default_true")]
        use_lexicon: bool,
    }

    fn default_true() -> bool {
        true
    }

    fn wire_error(input: &WireInput) -> Option<MorphError> {
        input.profile.as_ref().and_then(|profile| {
            (profile != "senthamizh-v1").then(|| MorphError::UnknownProfile(profile.clone()))
        })
    }

    fn check_alignment(id: &str, result: &GenerateResult) -> Result<(), String> {
        if result.surface != normalize_nfc(&result.surface) {
            return Err(format!("{id}: result surface is not NFC"));
        }
        let mut offsets = vec![0];
        offsets.extend(Letters::new(&result.surface).scan(0, |offset, letter| {
            *offset += letter.len();
            Some(*offset)
        }));
        let mut previous: Option<&tamil_morph::MorphemeSegment> = None;
        if result.segments.is_empty()
            || result
                .segments
                .first()
                .is_some_and(|segment| segment.fused_left || segment.start_unit != 0)
            || result
                .segments
                .last()
                .is_some_and(|segment| segment.fused_right || segment.end_unit + 1 != offsets.len())
        {
            return Err(format!("{id}: segments must cover the complete surface"));
        }
        for segment in &result.segments {
            if offsets.get(segment.start_unit).copied() != Some(segment.start_byte)
                || offsets.get(segment.end_unit).copied() != Some(segment.end_byte)
                || result.surface.get(segment.start_byte..segment.end_byte)
                    != Some(segment.surface.as_str())
            {
                return Err(format!("{id}: invalid NFC written-unit span {segment:?}"));
            }
            let shared_units = usize::from(segment.fused_left) + usize::from(segment.fused_right);
            if segment.end_unit - segment.start_unit < shared_units {
                return Err(format!("{id}: zero-width or triple fusion: {segment:?}"));
            }
            if let Some(left) = previous {
                if left.fused_right != segment.fused_left
                    || segment.start_unit + usize::from(segment.fused_left) != left.end_unit
                {
                    return Err(format!(
                        "{id}: gap or invalid shared unit: {left:?}, {segment:?}"
                    ));
                }
            }
            previous = Some(segment);
        }
        let mut rules = std::collections::BTreeSet::new();
        for rule in &result.punarchi_rules {
            if tamil_punarchi::tables::rule_by_id(rule).is_none() || !rules.insert(rule) {
                return Err(format!("{id}: unknown or duplicate Punarchi rule {rule}"));
            }
        }
        let mut surfaces = std::collections::BTreeSet::new();
        surfaces.insert(result.surface.as_str());
        for alternate in &result.alternatives {
            if alternate != &normalize_nfc(alternate) || !surfaces.insert(alternate.as_str()) {
                return Err(format!(
                    "{id}: alternate surfaces must be NFC and deduplicated"
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn generate_golden_rows_match_typed_results_and_structural_contract() {
        let rows = support::load_morph_vectors().expect("load morph vectors");
        let mut pack_entries = support::synthetic_noun_entries();
        pack_entries.extend(support::synthetic_verb_entries());
        let registry = support::synthetic_v2_registry("morph_generate_fixture", pack_entries)
            .expect("build real synthetic v2 pack");
        let mut selected = 0;
        let mut failures = Vec::new();
        for row in rows.iter().filter(|row| {
            row["op"] == "morph_generate"
                && row["id"]
                    .as_str()
                    .is_some_and(|id| id.starts_with("morph_generate_"))
                && row["tags"]
                    .as_array()
                    .is_some_and(|tags| tags.iter().any(|tag| tag == "generate"))
        }) {
            selected += 1;
            let id = row["id"].as_str().expect("fixture id");
            let input: WireInput = serde_json::from_value(row["input"].clone())
                .unwrap_or_else(|error| panic!("{id}: malformed generate request: {error}"));
            let profile_error = wire_error(&input);
            let parsed_class = input
                .verb_class
                .as_deref()
                .map(str::parse::<tamil_morph::VerbSubClass>)
                .transpose();
            let request_error = parsed_class.as_ref().err().cloned();
            let request = GenerateRequest {
                lemma: input.lemma.clone(),
                pos: input.pos,
                verb_class: parsed_class.ok().flatten(),
                features: input.features.clone(),
                profile: tamil_morph::MorphProfile::default(),
            };
            let actual = profile_error.or(request_error).map_or_else(
                || {
                    morph_generate(
                        &request,
                        input.use_lexicon.then_some(&registry as &dyn LexiconStore),
                    )
                },
                Err,
            );
            if let Some(expected_error) = row["expected_error"].as_str() {
                if actual.as_ref().err().map(ToString::to_string).as_deref() != Some(expected_error)
                {
                    failures.push(format!(
                        "{id}: expected error {expected_error:?}, got {actual:?}"
                    ));
                }
                continue;
            }
            let expected: GenerateResult = match serde_json::from_value(row["expected"].clone()) {
                Ok(expected) => expected,
                Err(error) => {
                    failures.push(format!("{id}: invalid GenerateResult fixture: {error}"));
                    continue;
                }
            };
            match actual {
                Ok(actual) => {
                    if actual != expected {
                        failures.push(format!("{id}: expected {expected:?}, got {actual:?}"));
                    }
                    if let Err(error) = check_alignment(id, &actual) {
                        failures.push(error);
                    }
                }
                Err(error) => failures.push(format!("{id}: unexpected error {error}")),
            }
        }
        assert!(
            selected > 0,
            "no morph_generate_* rows tagged generate; planned suite remains unimplemented"
        );
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn demonstrative_and_oblique_postposition_forms() {
        for (lemma, pos, case, postposition, expected) in [
            (
                "அது",
                PosTag::Pronoun,
                Some(CaseTag::Instrumental),
                None,
                "அதனால்",
            ),
            ("அது", PosTag::Pronoun, Some(CaseTag::Dative), None, "அதற்கு"),
            (
                "அவை",
                PosTag::Pronoun,
                Some(CaseTag::Dative),
                None,
                "அவற்றுக்கு",
            ),
            ("மரம்", PosTag::Noun, None, Some("மேல்"), "மரத்துமேல்"),
            ("நான்", PosTag::Pronoun, None, Some("உடன்"), "என்னுடன்"),
            ("அவை", PosTag::Pronoun, None, Some("உடன்"), "அவற்றுடன்"),
        ] {
            let request = GenerateRequest {
                lemma: lemma.to_owned(),
                pos,
                verb_class: None,
                features: GrammaticalFeatures {
                    case,
                    postpositions: postposition.into_iter().map(str::to_owned).collect(),
                    ..Default::default()
                },
                profile: MorphProfile::default(),
            };
            assert_generated_surface(&request, expected);
        }
    }

    fn assert_generated_surface(request: &GenerateRequest, expected: &str) {
        let result =
            morph_generate(request, None).unwrap_or_else(|error| panic!("{expected}: {error}"));
        assert_eq!(result.surface, expected, "{request:?}");
        check_alignment(expected, &result).unwrap();
    }

    #[test]
    fn auxiliary_chains_apply_boundary_sandhi_and_validate_features() {
        for (lemma, auxiliaries, expected) in [
            ("படி", &["கொள்", "இரு"][..], "படித்துக்கொண்டிருக்கிறான்"),
            ("எழுது", &["இரு"][..], "எழுதியிருக்கிறான்"),
        ] {
            let mut request = GenerateRequest {
                lemma: lemma.to_owned(),
                pos: PosTag::Verb,
                verb_class: None,
                features: GrammaticalFeatures {
                    construction: Some(VerbalConstruction::AuxiliaryChain),
                    mood: Some(MoodTag::Finite),
                    tense: Some(TenseTag::Present),
                    png: Some(PngTag::ThirdSgMasc),
                    auxiliaries: auxiliaries.iter().map(|aux| (*aux).to_owned()).collect(),
                    ..Default::default()
                },
                profile: MorphProfile::default(),
            };
            assert_generated_surface(&request, expected);
            request.features.polarity = Some(Polarity::Negative);
            assert!(matches!(
                morph_generate(&request, None),
                Err(MorphError::IncompatibleFeatures(_))
            ));
            request.features.polarity = Some(Polarity::Affirmative);
            request.features.mood = Some(MoodTag::Infinitive);
            assert!(matches!(
                morph_generate(&request, None),
                Err(MorphError::IncompatibleFeatures(_))
            ));
        }
    }

    #[test]
    fn verb_generation_respects_principal_parts_and_paradigm_cells() {
        use MoodTag::{Finite, Peyarecham};
        use PngTag::{SecondPl, ThirdSgNeut};
        use TenseTag::{Future, Past};
        use VerbalConstruction::{
            Defective, Imperative, NeuterNegativeAatu, NonFinite, Optative, ParticipialNoun,
            PeriphrasticNegativeMaattu, SimpleFinite,
        };

        for (lemma, construction, mood, tense, png, nominalizer, case, expected) in [
            (
                "வா",
                NeuterNegativeAatu,
                None,
                None,
                None,
                None,
                None,
                "வராது",
            ),
            (
                "வா",
                SimpleFinite,
                None,
                Some(Future),
                Some(ThirdSgNeut),
                None,
                None,
                "வரும்",
            ),
            (
                "கல்",
                SimpleFinite,
                None,
                Some(Future),
                Some(ThirdSgNeut),
                None,
                None,
                "கற்கும்",
            ),
            (
                "வா",
                Imperative,
                None,
                None,
                Some(SecondPl),
                None,
                None,
                "வாருங்கள்",
            ),
            (
                "செய்",
                Imperative,
                None,
                None,
                Some(SecondPl),
                None,
                None,
                "செய்யுங்கள்",
            ),
            ("வா", Optative, None, None, None, None, None, "வருக"),
            (
                "படி",
                NonFinite,
                Some(Peyarecham),
                Some(Future),
                None,
                None,
                None,
                "படிக்கும்",
            ),
            (
                "அறி",
                ParticipialNoun,
                None,
                Some(Future),
                None,
                Some("அவர்"),
                None,
                "அறிபவர்",
            ),
            (
                "படி",
                ParticipialNoun,
                None,
                Some(Past),
                None,
                Some("அவை"),
                Some(CaseTag::Accusative),
                "படித்தவற்றை",
            ),
            (
                "படி",
                PeriphrasticNegativeMaattu,
                Some(Finite),
                Some(Future),
                Some(ThirdSgNeut),
                None,
                None,
                "படிக்கமாட்டாது",
            ),
            (
                "வேண்டு",
                Defective,
                Some(Peyarecham),
                Some(Past),
                None,
                None,
                None,
                "வேண்டிய",
            ),
        ] {
            let request = GenerateRequest {
                lemma: lemma.to_owned(),
                pos: PosTag::Verb,
                verb_class: None,
                features: GrammaticalFeatures {
                    construction: Some(construction),
                    mood,
                    tense,
                    png,
                    nominalizer: nominalizer.map(str::to_owned),
                    case,
                    ..Default::default()
                },
                profile: MorphProfile::default(),
            };
            assert_generated_surface(&request, expected);
        }
    }

    #[test]
    fn verb_generation_rejects_unlicensed_png_and_nominalizer_features() {
        let mut request = GenerateRequest {
            lemma: "படி".to_owned(),
            pos: PosTag::Verb,
            verb_class: None,
            features: GrammaticalFeatures {
                tense: Some(TenseTag::Future),
                png: Some(PngTag::ThirdPlNeut),
                ..Default::default()
            },
            profile: MorphProfile::default(),
        };
        for construction in [
            VerbalConstruction::SimpleFinite,
            VerbalConstruction::PeriphrasticNegativeMaattu,
        ] {
            request.features.construction = Some(construction);
            assert!(matches!(
                morph_generate(&request, None),
                Err(MorphError::IncompatibleFeatures(_))
            ));
        }
        request.features = GrammaticalFeatures {
            construction: Some(VerbalConstruction::ParticipialNoun),
            tense: Some(TenseTag::Past),
            nominalizer: Some("அவன்".to_owned()),
            number: Some(NumberTag::Plural),
            ..Default::default()
        };
        assert!(matches!(
            morph_generate(&request, None),
            Err(MorphError::IncompatibleFeatures(_))
        ));
        request.features.number = Some(NumberTag::Singular);
        request.features.postpositions = vec!["அவன்".to_owned()];
        assert!(matches!(
            morph_generate(&request, None),
            Err(MorphError::IncompatibleFeatures(_))
        ));
    }

    #[test]
    fn past_stem_nonfinite_forms_reject_present_and_future_tense() {
        use tamil_morph::{GrammaticalFeatures, MoodTag, PosTag, TenseTag, VerbalConstruction};

        let mut request = GenerateRequest {
            lemma: "படி".to_owned(),
            pos: PosTag::Verb,
            verb_class: None,
            features: GrammaticalFeatures {
                construction: Some(VerbalConstruction::NonFinite),
                ..Default::default()
            },
            profile: tamil_morph::MorphProfile::default(),
        };
        for mood in [MoodTag::Conditional, MoodTag::Vinaiyecham] {
            request.features.mood = Some(mood);
            request.features.tense = Some(TenseTag::Past);
            assert!(morph_generate(&request, None).is_ok(), "{mood:?}");
            for tense in [TenseTag::Present, TenseTag::Future] {
                request.features.tense = Some(tense);
                assert!(matches!(
                    morph_generate(&request, None),
                    Err(MorphError::IncompatibleFeatures(_))
                ));
            }
        }
    }

    #[test]
    fn generate_checks_the_raw_utf8_byte_limit() {
        let mut request = GenerateRequest {
            lemma: "\u{00E9}".repeat(MAX_MORPH_INPUT_BYTES / 2),
            pos: tamil_morph::PosTag::Noun,
            verb_class: None,
            features: tamil_morph::GrammaticalFeatures::default(),
            profile: tamil_morph::MorphProfile::default(),
        };
        assert!(matches!(
            morph_generate(&request, None),
            Err(MorphError::UnsupportedInflection(_))
        ));
        request.lemma.push('\u{00E9}');
        assert_eq!(
            morph_generate(&request, None),
            Err(MorphError::InputTooLong {
                bytes: MAX_MORPH_INPUT_BYTES + 2,
                max_bytes: MAX_MORPH_INPUT_BYTES,
            })
        );
        request.lemma = " ".repeat(MAX_MORPH_INPUT_BYTES + 1);
        assert_eq!(
            morph_generate(&request, None),
            Err(MorphError::InputTooLong {
                bytes: MAX_MORPH_INPUT_BYTES + 1,
                max_bytes: MAX_MORPH_INPUT_BYTES,
            })
        );
        request.lemma = "\u{0BE7}".to_owned();
        assert!(matches!(
            morph_generate(&request, None),
            Err(MorphError::UnsupportedInflection(_))
        ));
    }

    #[test]
    fn audited_forward_generation_fixes_and_validation_hold() {
        use tamil_lexicon::{CompactEntry, LexiconStore};
        #[cfg(feature = "analyze")]
        use tamil_morph::{morph_analyze, AnalyzeOptions};
        use tamil_morph::{
            CaseTag, GrammaticalFeatures, MoodTag, MorphProfile, MorphemeSlot, NumberTag, Polarity,
            PosTag, StemSource, TenseTag, VerbClassInfo, VerbSubClass, VerbalConstruction,
        };

        let gen_noun = |lemma: &str, num: NumberTag, case: CaseTag| -> String {
            let req = GenerateRequest {
                lemma: lemma.to_owned(),
                pos: PosTag::Noun,
                verb_class: None,
                features: GrammaticalFeatures {
                    number: Some(num),
                    case: Some(case),
                    ..Default::default()
                },
                profile: MorphProfile::SenthamizhV1,
            };
            morph_generate(&req, None)
                .unwrap_or_else(|e| panic!("{lemma} {num:?} {case:?}: {e}"))
                .surface
        };

        // #13: Independent-vowel nouns (`ஈ`, `ஆ`).
        assert_eq!(
            gen_noun("ஈ", NumberTag::Singular, CaseTag::Accusative),
            "ஈயை"
        );
        assert_eq!(gen_noun("ஈ", NumberTag::Singular, CaseTag::Dative), "ஈக்கு");
        assert_eq!(
            gen_noun("ஈ", NumberTag::Singular, CaseTag::Genitive),
            "ஈயினுடைய"
        );
        assert_eq!(
            gen_noun("ஈ", NumberTag::Plural, CaseTag::Nominative),
            "ஈக்கள்"
        );
        assert_eq!(
            gen_noun("ஆ", NumberTag::Singular, CaseTag::Accusative),
            "ஆவை"
        );
        assert_eq!(
            gen_noun("ஆ", NumberTag::Singular, CaseTag::Dative),
            "ஆவுக்கு"
        );
        assert_eq!(
            gen_noun("ஆ", NumberTag::Plural, CaseTag::Nominative),
            "ஆக்கள்"
        );

        // #20a: `requires_kkal_plural` handles multi-syllable long vowel and vowel-initial 2-unit `-உ`, without breaking `-ஐ`.
        assert_eq!(
            gen_noun("புறா", NumberTag::Plural, CaseTag::Nominative),
            "புறாக்கள்"
        );
        assert_eq!(
            gen_noun("நிலா", NumberTag::Plural, CaseTag::Nominative),
            "நிலாக்கள்"
        );
        assert_eq!(
            gen_noun("அணு", NumberTag::Plural, CaseTag::Nominative),
            "அணுக்கள்"
        );
        assert_eq!(
            gen_noun("எரு", NumberTag::Plural, CaseTag::Nominative),
            "எருக்கள்"
        );
        assert_eq!(
            gen_noun("உடு", NumberTag::Plural, CaseTag::Nominative),
            "உடுக்கள்"
        );
        assert_eq!(
            gen_noun("மலை", NumberTag::Plural, CaseTag::Nominative),
            "மலைகள்"
        );

        // #14: `என்ன` oblique cases (`எதனை`, `எதற்கு`, `எதனில்`, `எதனால்`, `எதனுடைய`, `எதனிலிருந்து`).
        #[cfg(feature = "analyze")]
        let ana_opts = AnalyzeOptions::default();
        for (case, expected) in [
            (CaseTag::Accusative, "எதனை"),
            (CaseTag::Dative, "எதற்கு"),
            (CaseTag::Locative, "எதனில்"),
            (CaseTag::Instrumental, "எதனால்"),
            (CaseTag::Genitive, "எதனுடைய"),
            (CaseTag::Ablative, "எதனிலிருந்து"),
        ] {
            let req = GenerateRequest {
                lemma: "என்ன".to_owned(),
                pos: PosTag::Pronoun,
                verb_class: None,
                features: GrammaticalFeatures {
                    number: Some(NumberTag::Singular),
                    case: Some(case),
                    ..Default::default()
                },
                profile: MorphProfile::SenthamizhV1,
            };
            let res = morph_generate(&req, None).expect(expected);
            assert_eq!(res.surface, expected);
            #[cfg(feature = "analyze")]
            {
                let analyzed = morph_analyze(&res.surface, &ana_opts, None).unwrap();
                assert!(
                    analyzed
                        .analyses
                        .iter()
                        .any(|a| a.pos == PosTag::Pronoun && a.features.case == Some(case)),
                    "{expected}: missing Pronoun {case:?} reading: {:?}",
                    analyzed.analyses
                );
            }
        }

        // #15: Reject oblique generation for analysis-only pronouns (`யான்`, `யாம்`) while allowing Nominative.
        for pron in ["யான்", "யாம்"] {
            let nom = GenerateRequest {
                lemma: pron.to_owned(),
                pos: PosTag::Pronoun,
                verb_class: None,
                features: GrammaticalFeatures::default(),
                profile: MorphProfile::SenthamizhV1,
            };
            assert_eq!(morph_generate(&nom, None).unwrap().surface, pron);
            for bad_case in [CaseTag::Accusative, CaseTag::Dative, CaseTag::Genitive] {
                let obl = GenerateRequest {
                    lemma: pron.to_owned(),
                    pos: PosTag::Pronoun,
                    verb_class: None,
                    features: GrammaticalFeatures {
                        case: Some(bad_case),
                        ..Default::default()
                    },
                    profile: MorphProfile::SenthamizhV1,
                };
                assert!(matches!(
                    morph_generate(&obl, None),
                    Err(MorphError::UnsupportedInflection(_))
                ));
            }
            let obl_pp = GenerateRequest {
                lemma: pron.to_owned(),
                pos: PosTag::Pronoun,
                verb_class: None,
                features: GrammaticalFeatures {
                    postpositions: vec!["மேல்".to_owned()],
                    ..Default::default()
                },
                profile: MorphProfile::SenthamizhV1,
            };
            assert!(matches!(
                morph_generate(&obl_pp, None),
                Err(MorphError::UnsupportedInflection(_))
            ));
        }

        // #16: Oblique postpositions with explicit `CaseTag::Genitive` avoid `-உடைய`.
        for (lemma, pos, num, pp, expected) in [
            ("மரம்", PosTag::Noun, NumberTag::Singular, "மேல்", "மரத்தின்மேல்"),
            ("மரம்", PosTag::Noun, NumberTag::Plural, "மேல்", "மரங்களின்மேல்"),
            ("நான்", PosTag::Pronoun, NumberTag::Singular, "மேல்", "என்மேல்"),
        ] {
            let req = GenerateRequest {
                lemma: lemma.to_owned(),
                pos,
                verb_class: None,
                features: GrammaticalFeatures {
                    number: Some(num),
                    case: Some(CaseTag::Genitive),
                    postpositions: vec![pp.to_owned()],
                    ..Default::default()
                },
                profile: MorphProfile::SenthamizhV1,
            };
            let res = morph_generate(&req, None).unwrap();
            assert_eq!(res.surface, expected);
            assert!(!res.surface.contains("உடைய"));
        }

        // #17: Clitic host licensing checked for every clitic in chain (`verb_nonfinite` allows `தான்`, `ஆம்` allows `தான்`, `verb_nonfinite` forbids `ஆம்`).
        let bad_clitic_chain = GenerateRequest {
            lemma: "படி".to_owned(),
            pos: PosTag::Verb,
            verb_class: None,
            features: GrammaticalFeatures {
                construction: Some(VerbalConstruction::NonFinite),
                mood: Some(MoodTag::Infinitive),
                clitics: vec!["தான்".to_owned(), "ஆம்".to_owned()],
                ..Default::default()
            },
            profile: MorphProfile::SenthamizhV1,
        };
        assert!(matches!(
            morph_generate(&bad_clitic_chain, None),
            Err(MorphError::IncompatibleFeatures(_))
        ));

        // #18: `MoodTag::VerbalNoun` generation for all 10 irregulars + Class 1-7 regular verbs, and invalid tense/polarity rejections.
        for (lemma, vc, expected) in [
            ("வா", None, "வருதல்"),
            ("தா", None, "தருதல்"),
            ("போ", None, "போதல்"),
            ("ஆகு", None, "ஆகுதல்"),
            ("சொல்", None, "சொல்லுதல்"),
            ("காண்", None, "காணுதல்"),
            ("நில்", None, "நிற்றல்"),
            ("சா", None, "சாதல்"),
            ("வே", None, "வேதல்"),
            ("நொ", None, "நொதல்"),
            ("செய்", Some(VerbSubClass::Class1a), "செய்தல்"),
            ("விழு", Some(VerbSubClass::Class2), "விழுதல்"),
            ("ஓடு", Some(VerbSubClass::Class3), "ஓடுதல்"),
            ("படு", Some(VerbSubClass::Class4), "படுதல்"),
            ("உண்", Some(VerbSubClass::Class5aNn), "உண்தல்"),
            ("கல்", Some(VerbSubClass::Class5b), "கற்தல்"),
            ("கேள்", Some(VerbSubClass::Class5c), "கேட்தல்"),
            ("படி", Some(VerbSubClass::Class6), "படித்தல்"),
            ("நட", Some(VerbSubClass::Class7), "நடத்தல்"),
        ] {
            let req = GenerateRequest {
                lemma: lemma.to_owned(),
                pos: PosTag::Verb,
                verb_class: vc,
                features: GrammaticalFeatures {
                    construction: Some(VerbalConstruction::NonFinite),
                    mood: Some(MoodTag::VerbalNoun),
                    ..Default::default()
                },
                profile: MorphProfile::SenthamizhV1,
            };
            let res = morph_generate(&req, None).expect(expected);
            assert_eq!(res.surface, expected);
            #[cfg(feature = "analyze")]
            {
                let analyzed = morph_analyze(&res.surface, &ana_opts, None).unwrap();
                assert!(
                    analyzed.analyses.iter().any(|a| {
                        a.lemma == lemma && a.features.mood == Some(MoodTag::VerbalNoun)
                    }),
                    "{expected}: analyzer missed VerbalNoun for {lemma}"
                );
            }
        }
        for bad_feat in [
            GrammaticalFeatures {
                construction: Some(VerbalConstruction::NonFinite),
                mood: Some(MoodTag::VerbalNoun),
                tense: Some(TenseTag::Past),
                ..Default::default()
            },
            GrammaticalFeatures {
                construction: Some(VerbalConstruction::NonFinite),
                mood: Some(MoodTag::VerbalNoun),
                polarity: Some(Polarity::Negative),
                ..Default::default()
            },
        ] {
            let bad_req = GenerateRequest {
                lemma: "படி".to_owned(),
                pos: PosTag::Verb,
                verb_class: None,
                features: bad_feat,
                profile: MorphProfile::SenthamizhV1,
            };
            assert!(matches!(
                morph_generate(&bad_req, None),
                Err(MorphError::IncompatibleFeatures(_))
            ));
        }

        // #19 & #20d: `features.verb_class` & `features.verb_class_source` validation + lexicon explicit `sub_class`/`madras_class`.
        let lex_entries = vec![CompactEntry {
            entry_id: "syn_thayaari_v6".to_owned(),
            headword: "தயாரி".to_owned(),
            pos: Some("VERB".to_owned()),
            verb_class: Some("6".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        }];
        let lex_store = super::support::synthetic_v2_registry("gen_lex_vc", lex_entries).unwrap();
        let lex_ref: &dyn LexiconStore = &lex_store;
        let lex_ok = GenerateRequest {
            lemma: "தயாரி".to_owned(),
            pos: PosTag::Verb,
            verb_class: Some(VerbSubClass::Class6),
            features: GrammaticalFeatures {
                construction: Some(VerbalConstruction::SimpleFinite),
                tense: Some(TenseTag::Past),
                png: Some(PngTag::ThirdSgMasc),
                ..Default::default()
            },
            profile: MorphProfile::SenthamizhV1,
        };
        let lex_res = morph_generate(&lex_ok, Some(lex_ref)).unwrap();
        assert_eq!(lex_res.verb_class_source, Some(StemSource::LexiconVerified));
        assert_eq!(
            lex_res.verb_class_used.and_then(|c| c.sub_class),
            Some(VerbSubClass::Class6)
        );
        assert_eq!(
            lex_res.verb_class_used.and_then(|c| c.madras_class),
            Some(11)
        );

        for bad_vc in [
            VerbClassInfo {
                graul_class: 0,
                sub_class: None,
                madras_class: None,
                irregular: false,
            },
            VerbClassInfo {
                graul_class: 6,
                sub_class: None,
                madras_class: Some(15),
                irregular: false,
            },
            VerbClassInfo {
                graul_class: 3,
                sub_class: Some(VerbSubClass::Class6),
                madras_class: Some(11),
                irregular: false,
            },
            VerbClassInfo {
                graul_class: 3,
                sub_class: Some(VerbSubClass::Class3),
                madras_class: Some(6),
                irregular: false,
            },
        ] {
            let bad = GenerateRequest {
                lemma: "படி".to_owned(),
                pos: PosTag::Verb,
                verb_class: None,
                features: GrammaticalFeatures {
                    construction: Some(VerbalConstruction::SimpleFinite),
                    tense: Some(TenseTag::Past),
                    png: Some(PngTag::ThirdSgMasc),
                    verb_class: Some(bad_vc),
                    ..Default::default()
                },
                profile: MorphProfile::SenthamizhV1,
            };
            assert!(matches!(
                morph_generate(&bad, None),
                Err(MorphError::IncompatibleFeatures(_))
            ));
        }
        let bad_src = GenerateRequest {
            lemma: "படி".to_owned(),
            pos: PosTag::Verb,
            verb_class: None,
            features: GrammaticalFeatures {
                construction: Some(VerbalConstruction::SimpleFinite),
                tense: Some(TenseTag::Past),
                png: Some(PngTag::ThirdSgMasc),
                verb_class_source: Some(StemSource::LexiconVerified),
                ..Default::default()
            },
            profile: MorphProfile::SenthamizhV1,
        };
        assert!(matches!(
            morph_generate(&bad_src, None),
            Err(MorphError::IncompatibleFeatures(_))
        ));

        // #20b: Neuter plural Genitive (`அவற்றின்`, `எல்லாவற்றின்`, `படித்தவற்றினுடைய`).
        for (pron, expected) in [
            ("அவை", "அவற்றின்"),
            ("இவை", "இவற்றின்"),
            ("எவை", "எவற்றின்"),
            ("எல்லாம்", "எல்லாவற்றின்"),
        ] {
            let req = GenerateRequest {
                lemma: pron.to_owned(),
                pos: PosTag::Pronoun,
                verb_class: None,
                features: GrammaticalFeatures {
                    number: Some(NumberTag::Plural),
                    case: Some(CaseTag::Genitive),
                    ..Default::default()
                },
                profile: MorphProfile::SenthamizhV1,
            };
            assert_eq!(morph_generate(&req, None).unwrap().surface, expected);
        }
        let p_avai_gen = morph_generate(
            &GenerateRequest {
                lemma: "படி".to_owned(),
                pos: PosTag::Verb,
                verb_class: None,
                features: GrammaticalFeatures {
                    construction: Some(VerbalConstruction::ParticipialNoun),
                    tense: Some(TenseTag::Past),
                    nominalizer: Some("அவை".to_owned()),
                    case: Some(CaseTag::Genitive),
                    ..Default::default()
                },
                profile: MorphProfile::SenthamizhV1,
            },
            None,
        )
        .unwrap();
        assert_eq!(p_avai_gen.surface, "படித்தவற்றினுடைய");

        // #20c: Valimigal after `CaseTag::Dative` before clitic (`வீட்டுக்குத்தான்`, `அவனுக்குத்தான்`).
        let dat_noun = morph_generate(
            &GenerateRequest {
                lemma: "வீடு".to_owned(),
                pos: PosTag::Noun,
                verb_class: None,
                features: GrammaticalFeatures {
                    number: Some(NumberTag::Singular),
                    case: Some(CaseTag::Dative),
                    clitics: vec!["தான்".to_owned()],
                    ..Default::default()
                },
                profile: MorphProfile::SenthamizhV1,
            },
            None,
        )
        .unwrap();
        assert_eq!(dat_noun.surface, "வீட்டிற்குத்தான்");
        assert_eq!(dat_noun.alternatives, vec!["வீட்டுக்குத்தான்"]);
        let dat_pron = morph_generate(
            &GenerateRequest {
                lemma: "அவன்".to_owned(),
                pos: PosTag::Pronoun,
                verb_class: None,
                features: GrammaticalFeatures {
                    number: Some(NumberTag::Singular),
                    case: Some(CaseTag::Dative),
                    clitics: vec!["தான்".to_owned()],
                    ..Default::default()
                },
                profile: MorphProfile::SenthamizhV1,
            },
            None,
        )
        .unwrap();
        assert_eq!(dat_pron.surface, "அவனுக்குத்தான்");

        // #20e: `pronoun_nom_gloss` handles `"masculine"` and `"feminine"`.
        for (pron, expected_gloss) in [("அவன்", "pronoun_3sg_masc"), ("அவள்", "pronoun_3sg_fem")]
        {
            let res = morph_generate(
                &GenerateRequest {
                    lemma: pron.to_owned(),
                    pos: PosTag::Pronoun,
                    verb_class: None,
                    features: GrammaticalFeatures::default(),
                    profile: MorphProfile::SenthamizhV1,
                },
                None,
            )
            .unwrap();
            assert!(
                res.segments
                    .iter()
                    .any(|s| s.slot == MorphemeSlot::Pakuti && s.gloss == expected_gloss),
                "{pron}: expected {expected_gloss} in {:?}",
                res.segments
            );
        }
    }
}
