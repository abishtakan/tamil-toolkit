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

    pub(super) fn compatible_features(
        wanted: &GrammaticalFeatures,
        actual: &GrammaticalFeatures,
    ) -> bool {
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
        if wanted.features.construction != Some(VerbalConstruction::ParticipialNoun)
            && wanted.features.postpositions.is_empty()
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
}

/// SC-002 over the paradigm matrix: every table lemma crossed with every feature bundle that
/// the generator accepts, sampled at a fixed stride so a failure is reproducible.
#[cfg(all(feature = "analyze", feature = "generate"))]
mod paradigm_matrix {
    use super::generation_roundtrips::compatible_features;
    use super::support;
    use std::collections::{BTreeMap, BTreeSet};
    use tamil_lexicon::{CompactEntry, LexiconStore, PackRegistry};
    use tamil_morph::{
        morph_analyze, morph_generate, morph_stem, tables, AnalyzeOptions, CaseTag,
        GenerateRequest, GrammaticalFeatures, MoodTag, NumberTag, PngTag, Polarity, PosTag,
        TenseTag, VerbSubClass, VerbalConstruction,
    };

    /// Prime, so that it stays out of step with the feature lists. `1` checks the whole matrix.
    const STRIDE: usize = 13;

    /// Nouns for the stem classes that the tables name only through an example or exception.
    const STEM_CLASS_NOUNS: [&str; 30] = [
        "மலை",
        "தம்பி",
        "பசு",
        "தெரு",
        "நாய்",
        "ஊர்",
        "தமிழ்",
        "பெண்",
        "மகள்",
        "ஆசிரியர்",
        "புத்தகம்",
        "பாட்டு",
        "எழுத்து",
        "பந்து",
        "பாம்பு",
        "கிணறு",
        "காற்று",
        "சோறு",
        "வண்டு",
        "நண்டு",
        "கன்று",
        "குன்று",
        "கதவு",
        "அறிவு",
        "உணவு",
        "பஸ்",
        "பக்ஷி",
        "விழா",
        "நெல்",
        "அரசு",
    ];

    const PNG: [PngTag; 10] = [
        PngTag::FirstSg,
        PngTag::FirstPl,
        PngTag::SecondSg,
        PngTag::SecondPl,
        PngTag::ThirdSgMasc,
        PngTag::ThirdSgFem,
        PngTag::ThirdSgHonorific,
        PngTag::ThirdSgNeut,
        PngTag::ThirdPlEpicene,
        PngTag::ThirdPlNeut,
    ];
    const TENSES: [TenseTag; 3] = [TenseTag::Past, TenseTag::Present, TenseTag::Future];
    const CASES: [CaseTag; 9] = [
        CaseTag::Nominative,
        CaseTag::Accusative,
        CaseTag::Instrumental,
        CaseTag::Sociative,
        CaseTag::Dative,
        CaseTag::Ablative,
        CaseTag::Genitive,
        CaseTag::Locative,
        CaseTag::Vocative,
    ];

    fn nouns() -> BTreeSet<String> {
        let table = tables::IRREGULAR_PLURAL
            .iter()
            .chain(
                tables::PROTECTED_ROOT
                    .iter()
                    .filter(|row| row.text("pos") == Some("noun")),
            )
            .filter_map(|row| row.text("lemma"))
            .filter(|lemma| tables::pronoun(lemma).is_none())
            .map(str::to_owned);
        let fixtures = support::load_morph_vectors()
            .unwrap()
            .into_iter()
            .filter(|row| {
                row["op"] == "morph_generate"
                    && row["expected"].is_object()
                    && row["input"]["pos"] == "noun"
            })
            .map(|row| row["input"]["lemma"].as_str().unwrap().to_owned());
        table
            .chain(fixtures)
            .chain(STEM_CLASS_NOUNS.map(str::to_owned))
            .collect()
    }

    /// The empty chain, every clitic, and every pair that the clitic table licenses.
    fn clitic_chains() -> Vec<Vec<String>> {
        let form = |id| tables::clitic(id).unwrap().text("form").unwrap().to_owned();
        let mut chains = vec![Vec::new()];
        for outer in tables::CLITIC {
            let id = outer.text("id").unwrap();
            chains.push(vec![form(id)]);
            for inner in outer.texts("allowed_inner_clitics") {
                chains.push(vec![form(inner), form(id)]);
            }
        }
        chains
    }

    fn nominal_features() -> Vec<GrammaticalFeatures> {
        let chains = clitic_chains();
        let mut out = Vec::new();
        for number in [NumberTag::Singular, NumberTag::Plural] {
            for case in CASES {
                let base = GrammaticalFeatures {
                    number: Some(number),
                    case: Some(case),
                    ..Default::default()
                };
                out.extend(chains.iter().map(|clitics| GrammaticalFeatures {
                    clitics: clitics.clone(),
                    ..base.clone()
                }));
                out.extend(tables::POSTPOSITION.iter().map(|row| GrammaticalFeatures {
                    postpositions: vec![row.text("form").unwrap().to_owned()],
                    ..base.clone()
                }));
            }
        }
        out
    }

    fn verbal_features() -> Vec<GrammaticalFeatures> {
        use VerbalConstruction as C;
        let form = |construction, polarity| GrammaticalFeatures {
            construction: Some(construction),
            polarity: Some(polarity),
            ..Default::default()
        };
        let (yes, no) = (Polarity::Affirmative, Polarity::Negative);
        let mut out = vec![
            form(C::PeriphrasticNegativeVillai, no),
            form(C::NeuterNegativeAatu, no),
            form(C::Optative, yes),
            form(C::ModalAaku, yes),
        ];
        for png in PNG {
            out.extend(TENSES.map(|tense| GrammaticalFeatures {
                tense: Some(tense),
                png: Some(png),
                ..form(C::SimpleFinite, yes)
            }));
            out.push(GrammaticalFeatures {
                png: Some(png),
                ..form(C::PeriphrasticNegativeMaattu, no)
            });
            out.extend([yes, no].map(|polarity| GrammaticalFeatures {
                png: Some(png),
                ..form(C::Imperative, polarity)
            }));
        }
        for mood in [
            MoodTag::Infinitive,
            MoodTag::Vinaiyecham,
            MoodTag::Conditional,
            MoodTag::NegativeConditional,
            MoodTag::Peyarecham,
            MoodTag::VerbalNoun,
        ] {
            for polarity in [yes, no] {
                for tense in [None].into_iter().chain(TENSES.map(Some)) {
                    out.push(GrammaticalFeatures {
                        mood: Some(mood),
                        tense,
                        ..form(C::NonFinite, polarity)
                    });
                }
            }
        }
        for head in tables::NOMINALIZER_HEAD {
            for tense in [None].into_iter().chain(TENSES.map(Some)) {
                for case in [None].into_iter().chain(CASES.map(Some)) {
                    out.push(GrammaticalFeatures {
                        nominalizer: head.text("form").map(str::to_owned),
                        tense,
                        case,
                        ..form(C::ParticipialNoun, if tense.is_none() { no } else { yes })
                    });
                }
            }
        }
        let lemma = |row: &tables::RuleRow| row.text("lemma").unwrap().to_owned();
        for first in tables::AUXILIARY {
            for second in [None].into_iter().chain(tables::AUXILIARY.iter().map(Some)) {
                out.push(GrammaticalFeatures {
                    auxiliaries: [Some(first), second]
                        .into_iter()
                        .flatten()
                        .map(lemma)
                        .collect(),
                    tense: Some(TenseTag::Past),
                    png: Some(PngTag::ThirdSgNeut),
                    ..form(C::AuxiliaryChain, yes)
                });
            }
        }
        out
    }

    fn matrix() -> Vec<GenerateRequest> {
        let nominal = nominal_features();
        let verbal = verbal_features();
        let request =
            |lemma: &str, pos, verb_class, features: &GrammaticalFeatures| GenerateRequest {
                lemma: lemma.to_owned(),
                pos,
                verb_class,
                features: features.clone(),
                profile: Default::default(),
            };
        let mut out = Vec::new();
        for noun in nouns() {
            out.extend(
                nominal
                    .iter()
                    .map(|f| request(&noun, PosTag::Noun, None, f)),
            );
        }
        for row in tables::PRONOUN {
            let lemma = row.text("lemma").unwrap();
            out.extend(
                nominal
                    .iter()
                    .map(|f| request(lemma, PosTag::Pronoun, None, f)),
            );
        }
        for row in tables::CORE_VERB {
            let lemma = row.text("lemma").unwrap();
            let class = row
                .text("sub_class")
                .map(|c| c.parse::<VerbSubClass>().unwrap());
            out.extend(
                verbal
                    .iter()
                    .map(|f| request(lemma, PosTag::Verb, class, f)),
            );
        }
        out
    }

    fn noun_pack() -> PackRegistry {
        let entries = nouns()
            .into_iter()
            .enumerate()
            .map(|(index, headword)| CompactEntry {
                entry_id: format!("matrix_noun_{index}"),
                headword,
                pos: Some("NOUN".to_owned()),
                source_id: "tamil-morph-test-fixture".to_owned(),
                ..CompactEntry::default()
            })
            .collect();
        support::synthetic_v2_registry("morph_matrix_fixture", entries).unwrap()
    }

    /// Feature bundles whose reading the analyzer reports differently, with the reason.
    /// `documented_gaps_are_real` fails when an entry no longer hides anything.
    fn analysis_gap(request: &GenerateRequest, pack_free: bool) -> Option<&'static str> {
        let f = &request.features;
        let lemma = request.lemma.as_str();
        let singular = f.number == Some(NumberTag::Singular);
        let case = f.case?;
        let pronoun = request.pos == PosTag::Pronoun;
        match f.postpositions.first().map(String::as_str) {
            Some("இருந்து") => {
                return Some("`-இல்` + `இருந்து` is reported as the ablative ending")
            }
            Some("உடன்") if pronoun || case == CaseTag::Nominative => {
                return Some("bound `உடன்` is reported as the sociative ending");
            }
            Some("மேல்" | "கீழ்") if pronoun => {
                return Some("a pronoun is spelt alike as nominative and genitive before these");
            }
            _ => {}
        }
        if lemma == "என்ன" && case == CaseTag::Dative {
            return Some("`எதற்கு` is reported as the dative of `எது`");
        }
        if !pack_free || pronoun {
            return None;
        }
        // Without a pack, these forms carry no evidence for the noun.
        match case {
            CaseTag::Vocative => {
                Some("the vocative `ஏ` of an unlisted noun is the emphatic clitic")
            }
            _ if !singular => matches!(lemma, "இல்" | "உள்" | "நெல்")
                .then_some("`ற்கள்`/`ட்கள்` plurals outside the irregular table need a pack"),
            CaseTag::Nominative if f.postpositions.is_empty() => {
                Some("an unmarked, unlisted noun is not identified as a noun")
            }
            CaseTag::Instrumental
                if lemma.ends_with("து") || lemma.ends_with("று") || lemma.ends_with("டு") =>
            {
                Some("`-ந்தால்`, `-ண்டால்`, `-ன்றால்`, `-த்தால்` are also conditional endings")
            }
            CaseTag::Accusative if lemma == "இல்" => Some("`இல்லை` is the negative copula"),
            _ => None,
        }
    }

    /// `வேண்டும்` belongs to the defective modal, not to the regular future of `வேண்டு`.
    fn is_defective_modal(request: &GenerateRequest) -> bool {
        request.lemma == "வேண்டு"
            && request.features.tense == Some(TenseTag::Future)
            && (request.features.png == Some(PngTag::ThirdSgNeut)
                || request.features.mood == Some(MoodTag::Peyarecham))
    }

    fn gap(request: &GenerateRequest, pack_free: bool) -> Option<&'static str> {
        if is_defective_modal(request) {
            return Some("`வேண்டும்` is reported as the defective modal");
        }
        analysis_gap(request, pack_free)
    }

    /// `morph_stem` returns citation lemmas for case, plural, clitic, and verb endings. It keeps
    /// words with a bound postposition and case-marked participial nouns whole.
    fn in_stem_scope(request: &GenerateRequest) -> bool {
        request.features.postpositions.is_empty()
            && request.features.construction != Some(VerbalConstruction::ParticipialNoun)
    }

    /// FR-002: without a pack, the stemmer keeps a bare `-ஐ` that only elides `உ` (`அரசை`),
    /// because many citation nouns end the same way.
    fn kept_by_stemmer(
        request: &GenerateRequest,
        pack_free: bool,
        surface: &str,
        stem: &str,
    ) -> bool {
        let elided = request.lemma.strip_suffix('\u{0BC1}');
        pack_free
            && surface == stem
            && request.pos == PosTag::Noun
            && request.features.case == Some(CaseTag::Accusative)
            && elided.is_some_and(|base| surface.starts_with(&format!("{base}\u{0BC8}")))
    }

    /// `None` when the request is invalid for its paradigm, otherwise the round-trip outcome.
    fn round_trip(
        request: &GenerateRequest,
        store: Option<&dyn LexiconStore>,
    ) -> Option<Result<(), String>> {
        let surface = morph_generate(request, store).ok()?.surface;
        let options = AnalyzeOptions {
            max_analyses: 5,
            ..Default::default()
        };
        let analyses = morph_analyze(&surface, &options, store).unwrap().analyses;
        let recovered = analyses.iter().any(|analysis| {
            analysis.lemma == request.lemma
                && analysis.pos == request.pos
                && request.verb_class.is_none_or(|class| {
                    analysis.features.verb_class.and_then(|info| info.sub_class) == Some(class)
                })
                && compatible_features(&request.features, &analysis.features)
        });
        if !recovered {
            return Some(Err(format!(
                "{surface}: no compatible reading for {request:?}"
            )));
        }
        let unambiguous = analyses
            .iter()
            .all(|analysis| analysis.lemma == request.lemma);
        if unambiguous && in_stem_scope(request) {
            let stem = morph_stem(&surface, request.profile, store).unwrap().lemma;
            if stem != request.lemma && !kept_by_stemmer(request, store.is_none(), &surface, &stem)
            {
                return Some(Err(format!("{surface}: stem {stem} for {request:?}")));
            }
        }
        Some(Ok(()))
    }

    #[test]
    fn paradigm_matrix_roundtrips() {
        let pack = noun_pack();
        let mut checked = 0;
        let mut failures = Vec::new();
        for request in matrix().iter().step_by(STRIDE) {
            for store in [None, Some(&pack as &dyn LexiconStore)] {
                if gap(request, store.is_none()).is_some() {
                    continue;
                }
                if let Some(outcome) = round_trip(request, store) {
                    checked += 1;
                    failures.extend(outcome.err());
                }
            }
        }
        assert!(checked >= 10_000, "only {checked} forms were checked");
        assert!(
            failures.is_empty(),
            "{} of {checked}:\n{}",
            failures.len(),
            failures[..failures.len().min(20)].join("\n")
        );
    }

    #[test]
    fn documented_gaps_are_real() {
        let pack = noun_pack();
        let mut gaps: BTreeMap<&str, bool> = BTreeMap::new();
        for request in &matrix() {
            for store in [None, Some(&pack as &dyn LexiconStore)] {
                let Some(reason) = gap(request, store.is_none()) else {
                    continue;
                };
                let failed = gaps.entry(reason).or_default();
                *failed = *failed || matches!(round_trip(request, store), Some(Err(_)));
            }
        }
        let stale: Vec<_> = gaps.iter().filter(|(_, failed)| !**failed).collect();
        assert!(stale.is_empty(), "remove these exclusions: {stale:?}");
    }
}
