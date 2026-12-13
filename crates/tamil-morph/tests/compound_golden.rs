//! Structural contract for planned compound split fixtures.
#![cfg(feature = "compound")]

mod support;

use std::collections::BTreeSet;

use serde_json::Value;
use support::synthetic_compound_entries;
use tamil_core::Letters;
use tamil_lexicon::{LexiconStore, QueryScope};
use tamil_morph::{
    CompoundOptions, CompoundSplitResult, MorphError, HARD_MAX_COMPOUND_DEPTH,
    MAX_INVERSE_PROPOSALS,
};

fn compound_rows() -> Vec<Value> {
    support::load_morph_vectors()
        .unwrap()
        .into_iter()
        .filter(|row| row["op"] == "morph_split_compound")
        .collect()
}

fn check_row(row: &Value) -> Result<(), String> {
    if let Some(expected_error) = row.get("expected_error") {
        if !expected_error.is_string() || row.get("expected").is_some() {
            return Err("error row must contain only a string expected_error".to_owned());
        }
        return Ok(());
    }
    let expected = &row["expected"];
    let result: CompoundSplitResult = serde_json::from_value(expected.clone())
        .map_err(|error| format!("invalid typed wire payload: {error}"))?;
    if serde_json::to_value(&result).unwrap() != *expected {
        return Err("typed result changes fixture payload on serialization".to_owned());
    }
    let surface = &result.surface;
    let mut offsets = vec![0];
    offsets.extend(Letters::new(surface).scan(0, |offset, letter| {
        *offset += letter.len();
        Some(*offset)
    }));

    for (split_index, split) in result.splits.iter().enumerate() {
        if split.constituents.len() < 2 || split.boundaries.len() + 1 != split.constituents.len() {
            return Err(format!(
                "split {split_index}: constituent/boundary count mismatch"
            ));
        }
        if split.all_lexicon_verified != split.constituents.iter().all(|part| part.lexicon_verified)
        {
            return Err(format!(
                "split {split_index}: all_lexicon_verified disagrees with constituents"
            ));
        }
        for (part_index, part) in split.constituents.iter().enumerate() {
            if part.lemma.is_empty()
                || part.surface.is_empty()
                || offsets.get(part.start_unit).copied() != Some(part.start_byte)
                || offsets.get(part.end_unit).copied() != Some(part.end_byte)
                || part.start_byte > part.end_byte
                || part.end_byte > surface.len()
                || surface.get(part.start_byte..part.end_byte) != Some(part.surface.as_str())
                || part.start_unit > part.end_unit
            {
                return Err(format!(
                    "split {split_index}, constituent {part_index}: invalid original-surface span"
                ));
            }
            if part.inflection_stripped.iter().any(String::is_empty) {
                return Err(format!(
                    "split {split_index}, constituent {part_index}: empty stripped inflection"
                ));
            }
        }
        for (boundary_index, boundary) in split.boundaries.iter().enumerate() {
            if boundary.rule_id.is_empty() || boundary.sutra == 0 {
                return Err(format!(
                    "split {split_index}, boundary {boundary_index}: missing rule identity"
                ));
            }
            let left = &split.constituents[boundary_index];
            let right = &split.constituents[boundary_index + 1];
            match (
                boundary.projectable_break,
                boundary.break_byte,
                boundary.break_unit,
            ) {
                (true, Some(byte), Some(unit))
                    if offsets.get(unit).copied() == Some(byte)
                        && left.end_unit == unit
                        && right.start_unit == unit => {}
                (false, None, None) => {}
                _ => {
                    return Err(format!(
                    "split {split_index}, boundary {boundary_index}: inconsistent projected break"
                ))
                }
            }
        }
    }
    Ok(())
}

#[test]
fn compound_golden_payloads_obey_typed_structural_contract() {
    let rows = compound_rows();
    assert!(rows.len() >= 30, "compound draft requires at least 30 rows");
    let ids: BTreeSet<_> = rows.iter().map(|row| row["id"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), rows.len(), "fixture IDs must be unique");
    let errors: Vec<_> = rows
        .iter()
        .filter_map(|row| {
            check_row(row)
                .err()
                .map(|error| format!("{}: {error}", row["id"]))
        })
        .collect();
    assert!(errors.is_empty(), "{}", errors.join("\n"));

    if !rows.is_empty() {
        let attestation_values: BTreeSet<_> = rows
            .iter()
            .filter_map(|row| row["expected"]["whole_word_attested"].as_bool())
            .collect();
        let has_null = rows
            .iter()
            .any(|row| row["expected"]["whole_word_attested"].is_null());
        assert!(
            has_null,
            "include a lexicon-free null whole-word attestation case"
        );
        assert!(
            attestation_values.contains(&false),
            "include an unattested whole-word case"
        );
        assert!(
            attestation_values.contains(&true),
            "include an attested whole-word case"
        );
    }
}

#[test]
fn compound_bounds_and_integration_follow_up_are_explicit() {
    assert_eq!(HARD_MAX_COMPOUND_DEPTH, 4);
    assert_eq!(MAX_INVERSE_PROPOSALS, 64);
}

#[test]
fn public_depth_and_output_caps_bound_compound_results() {
    let registry = support::synthetic_v2_registry(
        "morph_split_compound_t028_caps",
        synthetic_compound_entries(),
    )
    .unwrap();
    let word = "மாநெடுமலர்க்கொத்து";
    let run = |max_depth, max_splits| {
        tamil_morph::morph_split_compound(
            word,
            &CompoundOptions {
                max_depth,
                max_splits,
                ..CompoundOptions::default()
            },
            Some(&registry),
        )
        .unwrap()
    };
    let depth_two = run(2, 64);
    let depth_three = run(3, 64);
    let hard_limit = run(HARD_MAX_COMPOUND_DEPTH, 64);
    assert!(depth_two
        .splits
        .iter()
        .all(|split| split.constituents.len() <= 2));
    assert!(depth_three
        .splits
        .iter()
        .all(|split| split.constituents.len() <= 3));
    assert!(hard_limit
        .splits
        .iter()
        .all(|split| split.constituents.len() <= HARD_MAX_COMPOUND_DEPTH as usize));
    assert!(hard_limit
        .splits
        .iter()
        .any(|split| split.constituents.len() == 4));

    let ambiguous_word = "கட்செவி";
    let full = tamil_morph::morph_split_compound(
        ambiguous_word,
        &CompoundOptions::default(),
        Some(&registry),
    )
    .unwrap();
    let capped = tamil_morph::morph_split_compound(
        ambiguous_word,
        &CompoundOptions {
            max_splits: 1,
            ..CompoundOptions::default()
        },
        Some(&registry),
    )
    .unwrap();
    assert_eq!(full.splits.len(), 2);
    assert!(!full.truncated);
    assert_eq!(capped.splits, full.splits[..1]);
    assert!(capped.truncated);
}

#[test]
fn compound_golden_rows_match_public_runtime() {
    let rows = compound_rows();
    assert_eq!(rows.len(), 44, "canonical compound fixture count");
    let entries = synthetic_compound_entries();
    let registry = support::synthetic_v2_registry("morph_split_compound_t028", entries)
        .expect("valid synthetic v2 compound pack");
    for row in rows {
        let id = row["id"].as_str().expect("fixture ID");
        let input = &row["input"];
        let word = input["word"].as_str().expect("fixture word");
        let use_lexicon = input
            .get("use_lexicon")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let mut options = CompoundOptions::default();
        let profile = input.get("profile").map_or(Ok(options.profile), |value| {
            let name = value.as_str().expect("fixture profile name");
            serde_json::from_value(value.clone())
                .map_err(|_| MorphError::UnknownProfile(name.to_owned()))
        });
        if let Some(value) = input.get("max_depth") {
            options.max_depth = value.as_u64().expect("fixture max_depth") as u8;
        }
        if let Some(value) = input.get("max_splits") {
            options.max_splits = value.as_u64().expect("fixture max_splits") as usize;
        }
        if let Some(value) = input.get("poetic") {
            options.poetic = value.as_bool().expect("fixture poetic flag");
        }
        let store = use_lexicon.then_some(&registry as &dyn LexiconStore);
        let actual = profile.and_then(|profile| {
            options.profile = profile;
            tamil_morph::morph_split_compound(word, &options, store)
        });
        if let Some(expected_error) = row.get("expected_error") {
            assert_eq!(
                actual.unwrap_err().to_string(),
                expected_error.as_str().unwrap(),
                "{id}"
            );
            continue;
        }
        let actual = actual.unwrap_or_else(|error| panic!("{id}: {error}"));
        check_row(&serde_json::json!({"expected": actual}))
            .unwrap_or_else(|error| panic!("{id}: {error}"));
        let expected: CompoundSplitResult = serde_json::from_value(row["expected"].clone())
            .unwrap_or_else(|error| panic!("{id}: invalid typed expected: {error}"));
        assert_eq!(
            serde_json::to_string(&actual).unwrap(),
            serde_json::to_string(&expected).unwrap(),
            "{id}: complete public result"
        );
    }
}

#[test]
fn compound_inverse_morphology_keeps_attested_nouns_and_rejects_plural_suffix_nouns() {
    let registry = support::synthetic_v2_registry(
        "morph_split_compound_t028_inverse_morphology",
        synthetic_compound_entries(),
    )
    .expect("valid synthetic v2 compound pack");
    let packed = Some(&registry as &dyn LexiconStore);

    for (word, noun) in [
        (
            "\u{bb5}\u{bc6}\u{bb1}\u{bcd}\u{bb1}\u{bbf}\u{bb2}\u{bc8}\u{baf}\u{bc1}\u{bae}\u{bcd}",
            "\u{b87}\u{bb2}\u{bc8}",
        ),
        (
            "\u{baa}\u{bb2}\u{bcd}\u{b95}\u{bb2}\u{bc8}\u{baf}\u{bc1}\u{bae}\u{bcd}",
            "\u{b95}\u{bb2}\u{bc8}",
        ),
    ] {
        let with_pack =
            tamil_morph::morph_split_compound(word, &CompoundOptions::default(), packed).unwrap();
        assert!(
            with_pack.splits.iter().any(|split| split.constituents.iter().any(|part| {
                part.lemma == noun
                    && part.lexicon_verified
                    && part.inflection_stripped == ["\u{b89}\u{bae}\u{bcd}"]
            })),
            "{word} should retain attested noun {noun} after stripping only outer \u{b89}\u{bae}\u{bcd}"
        );

        let without_pack =
            tamil_morph::morph_split_compound(word, &CompoundOptions::default(), None).unwrap();
        assert!(
            without_pack.splits.iter().any(|split| split.constituents.iter().any(|part| {
                part.lemma == noun
                    && !part.lexicon_verified
                    && part.inflection_stripped == ["\u{b89}\u{bae}\u{bcd}"]
            })),
            "{word} should retain noun {noun} with only outer \u{b89}\u{bae}\u{bcd} stripped without a pack"
        );
    }

    for word in ["\u{bae}\u{bb2}\u{bb0}\u{bcd}\u{b95}\u{bcd}\u{b95}\u{bca}\u{ba4}\u{bcd}\u{ba4}\u{bc1}\u{b95}\u{bb3}\u{bbf}\u{bb2}\u{bcd}", "\u{bae}\u{bb0}\u{b95}\u{bcd}\u{b95}\u{bb2}\u{b99}\u{bcd}\u{b95}\u{bb3}\u{bbf}\u{bb2}\u{bcd}"] {
        let result = tamil_morph::morph_split_compound(
            word,
            &CompoundOptions::default(),
            packed,
        )
        .unwrap();
        assert!(
            result.splits.iter().all(|split| {
                split.constituents.iter().all(|part| part.lemma != "\u{b95}\u{bb3}\u{bcd}")
            }),
            "{word} must not analyze plural -\u{b95}\u{bb3}\u{bcd} plus case as lexical \u{b95}\u{bb3}\u{bcd}"
        );
    }

    let flower_plural = tamil_morph::morph_split_compound(
        "\u{bb5}\u{bbe}\u{bb4}\u{bc8}\u{baa}\u{bcd}\u{baa}\u{bc2}\u{b95}\u{bcd}\u{b95}\u{bb3}\u{bcd}",
        &CompoundOptions::default(),
        packed,
    )
    .unwrap();
    assert!(
        flower_plural.splits.iter().any(|split| split.constituents.iter().any(|part| {
            part.lemma == "\u{baa}\u{bc2}" && part.lexicon_verified
        })),
        "\u{bb5}\u{bbe}\u{bb4}\u{bc8}\u{baa}\u{bcd}\u{baa}\u{bc2}\u{b95}\u{bcd}\u{b95}\u{bb3}\u{bcd} should recover attested \u{baa}\u{bc2} through plural -\u{b95}\u{bcd}\u{b95}\u{bb3}\u{bcd}"
    );
    assert_eq!(
        tamil_morph::morph_split_compound("\u{b95}\u{b9f}\u{bcd}\u{b9a}\u{bc6}\u{bb5}\u{bbf}", &CompoundOptions::default(), packed)
            .unwrap()
            .splits
            .len(),
        2,
        "adding the \u{baa}\u{bc2} seed must preserve both \u{b95}\u{b9f}\u{bcd}\u{b9a}\u{bc6}\u{bb5}\u{bbf} alternatives"
    );
}

#[test]
fn synthetic_v2_pack_seam_is_a_real_mounted_lexicon() {
    let registry =
        support::synthetic_v2_registry("morph_split_compound_t026", synthetic_compound_entries())
            .expect("valid synthetic v2 compound evidence pack");
    for headword in ["மலர்", "கொத்து", "நல்", "நெடு", "மா", "ஊராட்சி", "வெற்றிலை"]
    {
        let result = registry
            .lookup_compact(headword, &QueryScope::default())
            .expect("exact lookup against mounted v2 pack");
        assert_eq!(result.total_entries, 1, "v2 lookup for {headword}");
        assert_eq!(
            result.entries[0].entry.pos.as_deref(),
            Some(if ["நல்", "நெடு", "மா"].contains(&headword) {
                "ADJ"
            } else {
                "NOUN"
            })
        );
    }
    for headword in ["கட்செவி", "கல்லடி", "செந்தமிழ்", "மலர்க்கொத்து"]
    {
        let result = registry
            .lookup_compact(headword, &QueryScope::default())
            .unwrap();
        assert_eq!(result.total_entries, 0, "unseeded compound {headword}");
    }
}
