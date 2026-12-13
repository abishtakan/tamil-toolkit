mod support;

use proptest::prelude::*;
use tamil_lexicon::{CompactEntry, LexiconStore, PackRegistry};
use tamil_morph::{
    morph_stem, MorphError, MorphProfile, PosTag, StemResult, StemSource, MAX_MORPH_INPUT_BYTES,
};
use tamil_norm::normalize_nfc;

fn stem_registry() -> PackRegistry {
    // Stable synthetic seed set shared by the T013 stem vectors. Keep entries
    // explicit so pack-backed rows exercise the real mounted v2 lookup path.
    let mut entries = support::synthetic_noun_entries();
    entries.extend([
        CompactEntry {
            entry_id: "t014_minukku_verb".to_owned(),
            headword: "மினுக்கு".to_owned(),
            pos: Some("VERB".to_owned()),
            verb_class: Some("3".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
        CompactEntry {
            entry_id: "t014_othungu_verb".to_owned(),
            headword: "ஒதுங்கு".to_owned(),
            pos: Some("VERB".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
    ]);
    support::synthetic_v2_registry("morph_stem_t014", entries).unwrap()
}

#[test]
fn every_morph_stem_golden_row_matches_typed_result() {
    let rows = support::load_morph_vectors().unwrap();
    let registry = stem_registry();
    let mut checked = 0;
    let mut failures = Vec::new();

    for row in rows.iter().filter(|row| row["op"] == "morph_stem") {
        checked += 1;
        let id = row["id"].as_str().expect("fixture row id");
        let input = &row["input"];
        let word = input["word"].as_str().expect("stem input word");
        let lexicon = input["use_lexicon"]
            .as_bool()
            .unwrap_or(true)
            .then_some(&registry as &dyn LexiconStore);
        let profile = match input.get("profile") {
            Some(value) => serde_json::from_value(value.clone()).map_err(|_| {
                MorphError::UnknownProfile(value.as_str().expect("profile string").to_owned())
            }),
            None => Ok(MorphProfile::default()),
        };
        // Unknown profiles stop at the wire-to-enum boundary of the Rust API.
        let actual = profile.and_then(|profile| morph_stem(word, profile, lexicon));
        if let Some(expected_error) = row["expected_error"].as_str() {
            match actual {
                Err(error) if error.to_string() == expected_error => {}
                other => failures.push(format!(
                    "{id}: expected error {expected_error:?}, got {other:?}"
                )),
            }
            continue;
        }
        let expected: StemResult = serde_json::from_value(row["expected"].clone())
            .unwrap_or_else(|error| panic!("{id}: invalid StemResult fixture: {error}"));
        if actual.as_ref() != Ok(&expected) {
            failures.push(format!("{id}: expected {expected:?}, got {actual:?}"));
        }
    }
    assert!(
        checked >= 93,
        "expected every T013 stem row, including T011"
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn stem_input_limit_is_measured_in_utf8_bytes() {
    let at_limit = format!("{}a", "\u{0B85}".repeat(MAX_MORPH_INPUT_BYTES / 3));
    assert_eq!(at_limit.len(), MAX_MORPH_INPUT_BYTES);
    assert!(morph_stem(&at_limit, MorphProfile::SenthamizhV1, None).is_ok());
    let over_limit = "\u{0B85}".repeat(MAX_MORPH_INPUT_BYTES / 3 + 1);
    let error = morph_stem(&over_limit, MorphProfile::SenthamizhV1, None).unwrap_err();
    assert_eq!(
        error,
        MorphError::InputTooLong {
            bytes: over_limit.len(),
            max_bytes: MAX_MORPH_INPUT_BYTES,
        }
    );
}

#[test]
fn focused_review_regressions() {
    let registry = stem_registry();
    let cases = [
        // Locative form built from the sourced noun எழுத்து.
        (
            "எழுத்தில்",
            "எழுத்து",
            PosTag::Noun,
            StemSource::RuleInferred,
            false,
        ),
        // Past form of the uncurated verb கசி.
        (
            "கசிந்தது",
            "கசி",
            PosTag::Verb,
            StemSource::RuleInferred,
            false,
        ),
        // Conditional form of the uncurated verb தயாரி.
        (
            "தயாரித்தால்",
            "தயாரி",
            PosTag::Verb,
            StemSource::RuleInferred,
            false,
        ),
        // Past participle of Class 3 எழுது.
        (
            "எழுதியது",
            "எழுது",
            PosTag::Verb,
            StemSource::CuratedVerbTable,
            false,
        ),
        // Lexicon-backed past form from the existing untagged seed.
        (
            "ஒதுங்கியது",
            "ஒதுங்கு",
            PosTag::Verb,
            StemSource::LexiconVerified,
            true,
        ),
        (
            "வரும்",
            "வா",
            PosTag::Verb,
            StemSource::CuratedVerbTable,
            false,
        ),
        (
            "தரும்",
            "தா",
            PosTag::Verb,
            StemSource::CuratedVerbTable,
            false,
        ),
        (
            "நடந்துவரும்",
            "நட",
            PosTag::Verb,
            StemSource::CuratedVerbTable,
            false,
        ),
        // Dative case plus chariyai on வீடு.
        (
            "வீட்டிற்கு",
            "வீடு",
            PosTag::Noun,
            StemSource::RuleInferred,
            false,
        ),
        // Accusative case plus chariyai on மரம்.
        (
            "மரத்தினை",
            "மரம்",
            PosTag::Noun,
            StemSource::RuleInferred,
            false,
        ),
        (
            "மரத்தினை",
            "மரம்",
            PosTag::Noun,
            StemSource::LexiconVerified,
            true,
        ),
        (
            "அதற்கு",
            "அது",
            PosTag::Pronoun,
            StemSource::ClosedClass,
            false,
        ),
        (
            "படிக்கமாட்டாது",
            "படி",
            PosTag::Verb,
            StemSource::CuratedVerbTable,
            false,
        ),
    ];

    let mut failures = Vec::new();
    for (surface, lemma, pos, source, use_lexicon) in cases {
        let result = morph_stem(
            surface,
            MorphProfile::default(),
            use_lexicon.then_some(&registry as &dyn LexiconStore),
        )
        .unwrap_or_else(|error| panic!("{surface}: {error}"));
        if (result.lemma.as_str(), result.pos, result.stem_source) != (lemma, pos, source) {
            failures.push(format!(
                "{surface}: expected ({lemma}, {pos:?}, {source:?}), got {result:?}"
            ));
        }
    }

    // Constructed past finite form of synthetic Tamil VERB seed பண்ணு (class 3).
    let registry = support::synthetic_v2_registry(
        "stem_irregular_class3",
        vec![CompactEntry {
            entry_id: "synthetic_pannu_verb".to_owned(),
            headword: "பண்ணு".to_owned(),
            pos: Some("VERB".to_owned()),
            verb_class: Some("3".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        }],
    )
    .unwrap();
    let result = morph_stem("பண்ணினான்", MorphProfile::default(), Some(&registry)).unwrap();
    if (result.lemma.as_str(), result.pos, result.stem_source)
        != ("பண்ணு", PosTag::Verb, StemSource::LexiconVerified)
    {
        failures.push(format!("பண்ணினான்: expected pack-backed பண்ணு, got {result:?}"));
    }

    // Regression checks for demonstrative pronouns, restore_m 4-unit guard, protected roots,
    // Grantha finals, l_to_r/ll_to_t plurals, and Class 4 compound verbs.
    let mut reg_entries = support::synthetic_noun_entries();
    reg_entries.extend([
        CompactEntry {
            entry_id: "syn_college_noun".to_owned(),
            headword: "காலேஜ்".to_owned(),
            pos: Some("NOUN".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
        CompactEntry {
            entry_id: "syn_porul_noun".to_owned(),
            headword: "பொருள்".to_owned(),
            pos: Some("NOUN".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
        CompactEntry {
            entry_id: "syn_sol_noun".to_owned(),
            headword: "சொல்".to_owned(),
            pos: Some("NOUN".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
        CompactEntry {
            entry_id: "syn_yerpadu_verb".to_owned(),
            headword: "ஏற்படு".to_owned(),
            pos: Some("VERB".to_owned()),
            verb_class: Some("4".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
        CompactEntry {
            entry_id: "syn_velippadu_verb".to_owned(),
            headword: "வெளிப்படு".to_owned(),
            pos: Some("VERB".to_owned()),
            verb_class: Some("4".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
    ]);
    let reg_pack = support::synthetic_v2_registry("stem_regressions", reg_entries).unwrap();
    let stem_reg_cases = [
        (
            "அதன்",
            "அது",
            PosTag::Pronoun,
            StemSource::ClosedClass,
            false,
        ),
        (
            "இதன்",
            "இது",
            PosTag::Pronoun,
            StemSource::ClosedClass,
            false,
        ),
        (
            "எதன்",
            "எது",
            PosTag::Pronoun,
            StemSource::ClosedClass,
            false,
        ),
        (
            "அதை",
            "அது",
            PosTag::Pronoun,
            StemSource::ClosedClass,
            false,
        ),
        (
            "அதில்",
            "அது",
            PosTag::Pronoun,
            StemSource::ClosedClass,
            false,
        ),
        (
            "அதால்",
            "அது",
            PosTag::Pronoun,
            StemSource::ClosedClass,
            false,
        ),
        (
            "அதோடு",
            "அது",
            PosTag::Pronoun,
            StemSource::ClosedClass,
            false,
        ),
        (
            "இதை",
            "இது",
            PosTag::Pronoun,
            StemSource::ClosedClass,
            false,
        ),
        (
            "இதில்",
            "இது",
            PosTag::Pronoun,
            StemSource::ClosedClass,
            false,
        ),
        (
            "எதை",
            "எது",
            PosTag::Pronoun,
            StemSource::ClosedClass,
            false,
        ),
        (
            "எதில்",
            "எது",
            PosTag::Pronoun,
            StemSource::ClosedClass,
            false,
        ),
        (
            "அவற்றிற்கு",
            "அவை",
            PosTag::Pronoun,
            StemSource::ClosedClass,
            false,
        ),
        (
            "அவற்றினை",
            "அவை",
            PosTag::Pronoun,
            StemSource::ClosedClass,
            false,
        ),
        (
            "எல்லாவற்றினை",
            "எல்லாம்",
            PosTag::Pronoun,
            StemSource::ClosedClass,
            false,
        ),
        (
            "மரமும்",
            "மரம்",
            PosTag::Noun,
            StemSource::RuleInferred,
            false,
        ),
        ("வீடும்", "வீடு", PosTag::Noun, StemSource::RuleInferred, false),
        ("கையும்", "கை", PosTag::Noun, StemSource::RuleInferred, false),
        ("பூவும்", "பூ", PosTag::Noun, StemSource::RuleInferred, false),
        (
            "காலேஜில்",
            "காலேஜ்",
            PosTag::Noun,
            StemSource::LexiconVerified,
            true,
        ),
        (
            "பொருட்கள்",
            "பொருள்",
            PosTag::Noun,
            StemSource::LexiconVerified,
            true,
        ),
        (
            "சொற்கள்",
            "சொல்",
            PosTag::Noun,
            StemSource::LexiconVerified,
            true,
        ),
        (
            "ஏற்பட்டான்",
            "ஏற்படு",
            PosTag::Verb,
            StemSource::LexiconVerified,
            true,
        ),
        (
            "வெளிப்பட்டான்",
            "வெளிப்படு",
            PosTag::Verb,
            StemSource::LexiconVerified,
            true,
        ),
    ];
    for (surface, lemma, pos, source, use_lexicon) in stem_reg_cases {
        let result = morph_stem(
            surface,
            MorphProfile::default(),
            use_lexicon.then_some(&reg_pack as &dyn LexiconStore),
        )
        .unwrap_or_else(|error| panic!("{surface}: {error}"));
        if (result.lemma.as_str(), result.pos, result.stem_source) != (lemma, pos, source) {
            failures.push(format!(
                "{surface}: expected ({lemma}, {pos:?}, {source:?}), got {result:?}"
            ));
        }
    }
    for (bad_m_surface, forbidden_m_stem) in [
        ("நத்தை", "நம்"),
        ("பத்தில்", "பம்"),
        ("சத்தில்", "சம்"),
        ("மத்தில்", "மம்"),
    ] {
        let result = morph_stem(bad_m_surface, MorphProfile::default(), None).unwrap();
        if result.lemma == forbidden_m_stem {
            failures.push(format!(
                "{bad_m_surface}: over-stemmed to {forbidden_m_stem}: {result:?}"
            ));
        }
    }
    let atukku = morph_stem("அதுக்கு", MorphProfile::default(), None).unwrap();
    if atukku.pos == PosTag::Noun {
        failures.push(format!("அதுக்கு should not propose Noun: {atukku:?}"));
    }
    let naanai = morph_stem("நானை", MorphProfile::default(), None).unwrap();
    if naanai.pos == PosTag::Noun && naanai.lemma == "நான்" {
        failures.push(format!("நானை should not propose Noun நான்: {naanai:?}"));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    #[test]
    fn stem_is_deterministic_and_preserves_the_surface(
        chars in proptest::collection::vec(prop_oneof![
            any::<char>(),
            (0x0B85..=0x0BCD_u32).prop_filter_map("Tamil scalar", char::from_u32),
            (0x200C..=0x200D_u32).prop_filter_map("joiner scalar", char::from_u32),
        ], 0..100),
    ) {
        let word: String = chars.into_iter().collect();
        let result = morph_stem(&word, MorphProfile::default(), None);
        if word.len() > MAX_MORPH_INPUT_BYTES {
            prop_assert_eq!(result, Err(MorphError::InputTooLong {
                bytes: word.len(),
                max_bytes: MAX_MORPH_INPUT_BYTES,
            }));
        } else {
            let repeated = morph_stem(&word, MorphProfile::default(), None);
            prop_assert_eq!(&result, &repeated);
            let result = result.unwrap();
            if word.contains(|scalar: char| matches!(u32::from(scalar), 0x200C | 0x200D)) {
                prop_assert_eq!(&result.surface, &word);
                prop_assert_eq!(&result.lemma, &word);
            } else {
                prop_assert_eq!(&result.surface, &normalize_nfc(&word));
            }
            prop_assert_eq!(result.changed, result.lemma != result.surface);
        }
    }
}
