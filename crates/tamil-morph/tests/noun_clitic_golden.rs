//! Contract checks for the planned nominal analysis fixtures.
//!
//! T020 compares the selected planned rows with the public analyzer.
#![cfg(feature = "analyze")]

mod support;

use std::collections::BTreeSet;

use serde_json::Value;
use tamil_core::Letters;
use tamil_lexicon::{LexiconStore, QueryScope};
use tamil_morph::{
    AnalyzeOptions, AnalyzeResult, CaseTag, MorphError, MorphProfile, MorphemeSegment,
    MorphemeSlot, PosTag, StemSource, HARD_MAX_ANALYSES, MAX_CLITIC_LAYERS,
};
use tamil_norm::normalize_nfc;
use tamil_punarchi::{phonology::contains_joiner, tables::rule_by_id};

const T017_PREFIX: &str = "morph_analyze_";
const T017_GUARD_IDS: &[&str] = &[
    "morph_analyze_safety_zwj_passthrough",
    "morph_analyze_safety_empty",
    "morph_analyze_err_unknown_profile",
];
const T011_NOMINAL_IDS: &[&str] = &[
    "morph_clitic_viittilumaa_analyze",
    "morph_clitic_atutaanee_analyze",
    "morph_pronoun_taan_bare_analyze",
    "morph_pronoun_taanum_analyze",
    "morph_clitic_puttakattaittaan_analyze",
    "morph_clitic_atumaattumaa_analyze",
    "morph_sl_umakku_analyze",
];

fn nominal_rows() -> Vec<Value> {
    support::load_morph_vectors()
        .unwrap()
        .into_iter()
        .filter(is_nominal_row)
        .collect()
}

fn is_nominal_row(row: &Value) -> bool {
    row["op"] == "morph_analyze"
        && row["id"].as_str().is_some_and(|id| {
            T011_NOMINAL_IDS.contains(&id)
                || T017_GUARD_IDS.contains(&id)
                || (id.starts_with(T017_PREFIX)
                    && row["tags"].as_array().is_some_and(|tags| {
                        tags.iter().any(|tag| tag == "noun" || tag == "pronoun")
                            && !tags.iter().any(|tag| tag == "verb")
                    }))
        })
}

fn check_alignment(surface: &str, segments: &[MorphemeSegment]) -> Result<(), String> {
    let mut offsets = vec![0];
    offsets.extend(Letters::new(surface).scan(0, |offset, letter| {
        *offset += letter.len();
        Some(*offset)
    }));

    let mut previous: Option<&MorphemeSegment> = None;
    for (index, segment) in segments.iter().enumerate() {
        let start = offsets.get(segment.start_unit).copied();
        let end = offsets.get(segment.end_unit).copied();
        if start != Some(segment.start_byte)
            || end != Some(segment.end_byte)
            || surface.get(segment.start_byte..segment.end_byte) != Some(segment.surface.as_str())
        {
            return Err(format!(
                "segment {index}: invalid written-unit span or surface slice"
            ));
        }
        if segment.underlying.is_empty() || segment.gloss.is_empty() {
            return Err(format!("segment {index}: missing underlying form or gloss"));
        }
        if segment.start_unit == segment.end_unit {
            let boundary = previous.map_or(0, |prior| prior.end_unit);
            if segment.start_unit != boundary
                || segment.fused_left
                || segment.fused_right
                || previous.is_some_and(|prior| prior.fused_right)
            {
                return Err(format!("segment {index}: invalid zero-width anchor"));
            }
            continue;
        }
        let (boundary, fused) =
            previous.map_or((0, false), |prior| (prior.end_unit, prior.fused_right));
        if fused != segment.fused_left
            || segment.start_unit.checked_add(usize::from(fused)) != Some(boundary)
            || segment.end_unit < boundary
            || (segment.fused_left && segment.fused_right && segment.end_unit == boundary)
        {
            return Err(format!(
                "segment {index}: gap or invalid shared written-unit boundary"
            ));
        }
        previous = Some(segment);
    }
    if !segments.is_empty()
        && previous.is_none_or(|last| last.fused_right || last.end_byte != surface.len())
    {
        return Err("alignment does not cover the surface".to_owned());
    }
    Ok(())
}

fn check_result(row: &Value, result: &AnalyzeResult) -> Result<(), String> {
    let input = &row["input"];
    let cross_pos = row["tags"]
        .as_array()
        .is_some_and(|tags| tags.iter().any(|tag| tag == "cross_pos"));
    let word = input["word"].as_str().ok_or("missing input word")?;
    let profile = input
        .get("profile")
        .map_or(Ok(MorphProfile::default()), |value| {
            serde_json::from_value(value.clone()).map_err(|_| "invalid profile for a success row")
        })?;
    let joiner = contains_joiner(word);
    let surface = if joiner {
        word.to_owned()
    } else {
        normalize_nfc(word)
    };
    if result.surface != surface || result.profile != profile {
        return Err("profile or surface differs from the input contract".to_owned());
    }
    if word.trim().is_empty() && (!result.analyses.is_empty() || result.truncated) {
        return Err("empty input must produce an untruncated empty analysis list".to_owned());
    }
    if joiner {
        let [analysis] = result.analyses.as_slice() else {
            return Err("joiner input requires one passthrough reading".to_owned());
        };
        if result.truncated
            || analysis.lemma != word
            || analysis.pos != PosTag::Unknown
            || analysis.stem_source != StemSource::Passthrough
            || analysis.features != Default::default()
            || !analysis.punarchi_rules.is_empty()
        {
            return Err("joiner input must retain exact passthrough semantics".to_owned());
        }
    }
    if result.analyses.len() > HARD_MAX_ANALYSES {
        return Err("analysis list exceeds the hard cap".to_owned());
    }
    if cross_pos
        && (!result.analyses.iter().any(|a| a.pos == PosTag::Verb)
            || !result
                .analyses
                .iter()
                .any(|a| matches!(a.pos, PosTag::Noun | PosTag::Pronoun)))
    {
        return Err("cross-POS fixture requires both nominal and verbal readings".to_owned());
    }
    for (index, analysis) in result.analyses.iter().enumerate() {
        check_alignment(&result.surface, &analysis.segments)
            .map_err(|error| format!("analysis {index}: {error}"))?;
        if analysis.segments.is_empty() {
            return Err(format!("analysis {index}: missing morpheme alignment"));
        }
        let features = &analysis.features;
        match analysis.pos {
            PosTag::Noun | PosTag::Pronoun => {
                let (Some(number), Some(case)) = (features.case_number, features.case) else {
                    return Err(format!(
                        "analysis {index}: missing nominal case number or tag"
                    ));
                };
                let valid_case = if case == CaseTag::Nominative {
                    number == 1
                } else {
                    let case = serde_json::to_value(case).unwrap();
                    tamil_morph::tables::CASE_ALLOMORPH.iter().any(|row| {
                        row.number("case_number") == Some(number)
                            && row.text("case") == case.as_str()
                    })
                };
                let overt_case = analysis.segments.iter().any(|segment| {
                    segment.slot == MorphemeSlot::Case && !segment.surface.is_empty()
                });
                if !valid_case || features.number.is_none() || overt_case != (number != 1) {
                    return Err(format!(
                        "analysis {index}: inconsistent case or number metadata"
                    ));
                }
            }
            PosTag::Verb if cross_pos && features.construction.is_some() => {}
            PosTag::Unknown if joiner => {}
            _ => {
                return Err(format!(
                    "analysis {index}: unexpected POS in nominal fixture"
                ))
            }
        }
        for (slot, expected) in [
            (MorphemeSlot::Postposition, &features.postpositions),
            (MorphemeSlot::Clitic, &features.clitics),
        ] {
            let segments = analysis
                .segments
                .iter()
                .filter(|segment| segment.slot == slot)
                .map(|segment| segment.underlying.as_str());
            if !segments.eq(expected.iter().map(String::as_str)) {
                return Err(format!(
                    "analysis {index}: {slot:?} feature order differs from segments"
                ));
            }
        }
        if features.clitics.len() > MAX_CLITIC_LAYERS {
            return Err(format!(
                "analysis {index}: clitic chain exceeds the hard cap"
            ));
        }
        if analysis.stem_source == StemSource::LexiconVerified
            && input["use_lexicon"].as_bool() == Some(false)
        {
            return Err(format!(
                "analysis {index}: pack-free reading claims lexicon evidence"
            ));
        }
        let mut seen = BTreeSet::new();
        for rule in &analysis.punarchi_rules {
            if rule_by_id(rule).is_none() || !seen.insert(rule) {
                return Err(format!(
                    "analysis {index}: unknown or duplicate Punarchi rule {rule}"
                ));
            }
        }
    }
    Ok(())
}

fn check_expected(row: &Value) -> Result<(), String> {
    let input = &row["input"];
    match (row.get("expected"), row.get("expected_error")) {
        (Some(expected), None) => {
            let result =
                serde_json::from_value(expected.clone()).map_err(|error| error.to_string())?;
            if serde_json::to_value(&result).unwrap() != *expected {
                return Err("typed result changes fixture payload on serialization".to_owned());
            }
            check_result(row, &result)
        }
        (None, Some(error)) => {
            let profile = input["profile"].as_str().ok_or("missing invalid profile")?;
            if serde_json::from_value::<MorphProfile>(input["profile"].clone()).is_ok()
                || error.as_str()
                    != Some(
                        MorphError::UnknownProfile(profile.to_owned())
                            .to_string()
                            .as_str(),
                    )
            {
                return Err("invalid-profile row disagrees with wire error contract".to_owned());
            }
            Ok(())
        }
        _ => Err("expected exactly one result or error".to_owned()),
    }
}

#[test]
fn nominal_golden_payloads_obey_the_typed_contract() {
    let rows = nominal_rows();
    let ids: BTreeSet<_> = rows.iter().map(|row| row["id"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), rows.len(), "fixture IDs must be unique");
    assert!(ids.iter().filter(|id| id.starts_with(T017_PREFIX)).count() >= 80);
    assert!(T011_NOMINAL_IDS.iter().all(|id| ids.contains(id)));
    assert!(T017_GUARD_IDS.iter().all(|id| ids.contains(id)));
    let errors: Vec<_> = rows
        .iter()
        .filter_map(|row| {
            check_expected(row)
                .err()
                .map(|error| format!("{}: {error}", row["id"]))
        })
        .collect();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn nominal_golden_rows_match_the_public_analyzer() {
    let rows = nominal_rows();
    let registry = support::synthetic_v2_registry(
        "morph_analyze_t020_nouns",
        support::synthetic_noun_entries(),
    )
    .unwrap();
    for row in rows {
        let id = row["id"].as_str().expect("fixture ID");
        let input = &row["input"];
        let word = input["word"].as_str().expect("fixture word");
        let use_lexicon = input
            .get("use_lexicon")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let store = use_lexicon.then_some(&registry as &dyn LexiconStore);
        let mut options = AnalyzeOptions::default();
        let profile = input.get("profile").map_or(Ok(options.profile), |value| {
            let name = value.as_str().expect("fixture profile name");
            serde_json::from_value(value.clone())
                .map_err(|_| MorphError::UnknownProfile(name.to_owned()))
        });
        if let Some(value) = input.get("max_analyses") {
            options.max_analyses = serde_json::from_value(value.clone()).expect("fixture limit");
        }
        let actual = profile.and_then(|profile| {
            options.profile = profile;
            tamil_morph::morph_analyze(word, &options, store)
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
        check_result(&row, &actual).unwrap_or_else(|error| panic!("{id}: {error}"));
        let expected: AnalyzeResult = serde_json::from_value(row["expected"].clone()).unwrap();
        assert_eq!(actual, expected, "{id}: complete typed analyzer result");
    }
}

#[test]
fn analyzer_normalizes_nfd_tamil_before_nominal_analysis() {
    let row = nominal_rows()
        .into_iter()
        .find(|row| row["id"] == "morph_analyze_nfd_toottattil")
        .expect("NFD analysis fixture");
    let nfc = row["expected"]["surface"].as_str().unwrap();
    let nfd = row["input"]["word"].as_str().unwrap();
    assert_ne!(nfc, nfd);

    let nfc_result = tamil_morph::morph_analyze(nfc, &AnalyzeOptions::default(), None).unwrap();
    let nfd_result = tamil_morph::morph_analyze(nfd, &AnalyzeOptions::default(), None).unwrap();
    assert!(!nfc_result.analyses.is_empty());
    assert_eq!(nfc_result, nfd_result);
}

#[test]
fn public_analyzer_enforces_the_utf8_byte_limit() {
    let word = "அ".repeat(tamil_morph::MAX_MORPH_INPUT_BYTES / "அ".len() + 1);
    let error = tamil_morph::morph_analyze(&word, &AnalyzeOptions::default(), None).unwrap_err();
    assert_eq!(
        error,
        MorphError::InputTooLong {
            bytes: word.len(),
            max_bytes: tamil_morph::MAX_MORPH_INPUT_BYTES,
        }
    );
}

#[test]
fn pack_backed_nominal_rows_have_exact_seeded_noun_evidence() {
    let registry = support::synthetic_v2_registry(
        "morph_analyze_t017_nouns",
        support::synthetic_noun_entries(),
    )
    .unwrap();
    let rows = nominal_rows();
    let mut expected_headwords = BTreeSet::new();
    let mut checked_rows = 0;
    for row in rows
        .iter()
        .filter(|row| row["input"]["use_lexicon"] == true)
    {
        let id = row["id"].as_str().expect("fixture row ID");
        let analyses = row["expected"]["analyses"]
            .as_array()
            .unwrap_or_else(|| panic!("{id}: missing pack-backed analyses"));
        let mut has_evidence = false;
        for analysis in analyses.iter().filter(|analysis| {
            analysis["pos"] == "noun" && analysis["stem_source"] == "lexicon_verified"
        }) {
            has_evidence = true;
            expected_headwords.insert(
                analysis["lemma"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{id}: missing pack-backed noun lemma")),
            );
        }
        assert!(has_evidence, "{id}: expected exact noun pack evidence");
        checked_rows += 1;
    }
    assert!(
        checked_rows >= 15,
        "expected at least the 15 T017 pack-backed rows"
    );
    let scope = QueryScope {
        folded: false,
        pos: Some("NOUN".to_owned()),
        ..QueryScope::default()
    };
    for headword in expected_headwords {
        let evidence = registry
            .lookup_compact(headword, &scope)
            .unwrap_or_else(|error| panic!("exact noun lookup {headword:?}: {error}"));
        assert!(
            evidence.total_entries > 0,
            "missing exact noun {headword:?}"
        );
        assert!(
            evidence.entries.iter().any(|entry| {
                entry.entry.headword == headword && entry.entry.pos.as_deref() == Some("NOUN")
            }),
            "exact lookup for {headword:?} lacks exact NOUN evidence"
        );
    }
}

#[test]
fn alignment_rejects_interrupted_or_triple_fusion() {
    let surface = "abc";
    let segment = |start, end, fused_left, fused_right| MorphemeSegment {
        slot: MorphemeSlot::Sandhi,
        underlying: "x".to_owned(),
        surface: surface[start..end].to_owned(),
        gloss: "alignment check".to_owned(),
        start_byte: start,
        end_byte: end,
        start_unit: start,
        end_unit: end,
        fused_left,
        fused_right,
    };
    let first = segment(0, 2, false, true);
    let last = segment(1, 3, true, false);
    assert!(check_alignment(surface, &[first.clone(), last.clone()]).is_ok());

    let anchor = segment(2, 2, false, false);
    assert!(check_alignment(surface, &[first.clone(), anchor, last.clone()]).is_err());
    let triple = segment(1, 2, true, true);
    assert!(check_alignment(surface, &[first, triple, last]).is_err());
}

#[test]
fn verbal_analysis_rows_are_outside_the_nominal_suite() {
    let row = serde_json::json!({
        "id": "morph_analyze_verb_test",
        "op": "morph_analyze",
        "tags": ["analyze", "verb", "noun"],
    });
    assert!(!is_nominal_row(&row));
}
