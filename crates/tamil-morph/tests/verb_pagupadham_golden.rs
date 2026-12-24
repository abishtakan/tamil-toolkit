//! Structural contract and runtime checks for planned verbal analysis fixtures.
#![cfg(feature = "analyze")]

mod support;

use std::collections::BTreeSet;

use serde_json::Value;
use tamil_core::Letters;
use tamil_lexicon::LexiconStore;
use tamil_morph::{
    AnalyzeOptions, AnalyzeResult, MorphError, MorphemeSegment, MorphemeSlot, PosTag, StemSource,
    VerbalConstruction, HARD_MAX_ANALYSES, MAX_AUXILIARY_LAYERS, MAX_CLITIC_LAYERS,
};
use tamil_punarchi::tables::rule_by_id;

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

fn verb_rows() -> Vec<Value> {
    support::load_morph_vectors()
        .unwrap()
        .into_iter()
        .filter(is_verb_row)
        .collect()
}

fn check_alignment(surface: &str, segments: &[MorphemeSegment]) -> Result<(), String> {
    let mut offsets = vec![0];
    offsets.extend(Letters::new(surface).scan(0, |offset, letter| {
        *offset += letter.len();
        Some(*offset)
    }));
    let mut previous: Option<&MorphemeSegment> = None;
    for (index, segment) in segments.iter().enumerate() {
        if offsets.get(segment.start_unit).copied() != Some(segment.start_byte)
            || offsets.get(segment.end_unit).copied() != Some(segment.end_byte)
            || surface.get(segment.start_byte..segment.end_byte) != Some(segment.surface.as_str())
            || segment.underlying.is_empty()
            || segment.gloss.is_empty()
        {
            return Err(format!(
                "segment {index}: invalid exact UTF-8/written-unit span"
            ));
        }
        if let Some(prior) = previous {
            let shared = prior.fused_right;
            if shared != segment.fused_left
                || segment.start_unit.checked_add(usize::from(shared)) != Some(prior.end_unit)
                || segment.end_unit < prior.end_unit
                || (segment.fused_left
                    && segment.fused_right
                    && segment.start_unit + 1 == segment.end_unit)
            {
                return Err(format!(
                    "segment {index}: invalid or triple fused-unit sharing"
                ));
            }
        } else if segment.start_unit != 0 || segment.fused_left {
            return Err(format!(
                "segment {index}: alignment does not start at surface origin"
            ));
        }
        previous = Some(segment);
    }
    if !segments.is_empty()
        && previous.is_some_and(|last| last.end_unit != offsets.len() - 1 || last.fused_right)
    {
        return Err("alignment does not end at surface end".to_owned());
    }
    Ok(())
}

fn check_typed_row(row: &Value) -> Result<(), String> {
    let expected = &row["expected"];
    let result: AnalyzeResult = serde_json::from_value(expected.clone())
        .map_err(|error| format!("invalid typed wire payload: {error}"))?;
    if serde_json::to_value(&result).unwrap() != *expected {
        return Err("typed result changes fixture payload on serialization".to_owned());
    }
    if result.analyses.len() > HARD_MAX_ANALYSES {
        return Err("analysis list exceeds hard cap".to_owned());
    }
    let mut ambiguity_ids = BTreeSet::new();
    for (index, analysis) in result.analyses.iter().enumerate() {
        if analysis.pos != PosTag::Verb {
            return Err(format!("analysis {index} is not verbal"));
        }
        let features = &analysis.features;
        if features.construction.is_none() || features.verb_class.is_none() {
            return Err(format!(
                "analysis {index} lacks construction or explicit class"
            ));
        }
        if features.verb_class_source.is_none() {
            return Err(format!("analysis {index} lacks verb class source"));
        }
        if analysis.stem_source == StemSource::Passthrough {
            return Err(format!("analysis {index} uses passthrough source"));
        }
        if features.auxiliaries.len() > MAX_AUXILIARY_LAYERS {
            return Err(format!("analysis {index} exceeds auxiliary bound"));
        }
        if features.clitics.len() > MAX_CLITIC_LAYERS {
            return Err(format!("analysis {index} exceeds clitic bound"));
        }
        let auxiliary_slots: Vec<_> = analysis
            .segments
            .iter()
            .filter(|segment| segment.slot == MorphemeSlot::Auxiliary)
            .map(|segment| segment.underlying.as_str())
            .collect();
        if auxiliary_slots.len() > MAX_AUXILIARY_LAYERS
            || (!features.auxiliaries.is_empty()
                && auxiliary_slots
                    != features
                        .auxiliaries
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>())
        {
            return Err(format!(
                "analysis {index}: auxiliary features disagree with slots"
            ));
        }
        let class = features.verb_class.unwrap();
        if !(1..=7).contains(&class.graul_class)
            || class.sub_class.is_some_and(|sub| {
                let family = match sub {
                    tamil_morph::VerbSubClass::Class1a
                    | tamil_morph::VerbSubClass::Class1b
                    | tamil_morph::VerbSubClass::Class1c => 1,
                    tamil_morph::VerbSubClass::Class2 => 2,
                    tamil_morph::VerbSubClass::Class3 => 3,
                    tamil_morph::VerbSubClass::Class4 => 4,
                    tamil_morph::VerbSubClass::Class5aNn
                    | tamil_morph::VerbSubClass::Class5aN
                    | tamil_morph::VerbSubClass::Class5b
                    | tamil_morph::VerbSubClass::Class5c => 5,
                    tamil_morph::VerbSubClass::Class6 => 6,
                    tamil_morph::VerbSubClass::Class7 => 7,
                };
                family != class.graul_class
            })
            || class.madras_class.is_some_and(|n| !(1..=13).contains(&n))
        {
            return Err(format!(
                "analysis {index}: inconsistent explicit verb class"
            ));
        }
        check_alignment(&result.surface, &analysis.segments)
            .map_err(|error| format!("analysis {index}: {error}"))?;
        for rule in &analysis.punarchi_rules {
            if rule_by_id(rule).is_none() {
                return Err(format!("analysis {index}: undeclared Punarchi rule {rule}"));
            }
        }
        let identity =
            serde_json::to_string(&(analysis.lemma.as_str(), analysis.pos, features)).unwrap();
        if !ambiguity_ids.insert(identity) {
            return Err(format!("analysis {index}: duplicate analysis identity"));
        }
    }
    if result.analyses.is_empty() {
        return Err("verbal row must declare at least one expected analysis".to_owned());
    }
    if result
        .analyses
        .iter()
        .any(|a| a.features.construction == Some(VerbalConstruction::AuxiliaryChain))
        && result
            .analyses
            .iter()
            .any(|a| a.features.auxiliaries.len() > MAX_AUXILIARY_LAYERS)
    {
        return Err("auxiliary chain exceeds declared maximum".to_owned());
    }
    Ok(())
}

#[test]
fn verbal_golden_payloads_obey_typed_structural_contract() {
    let rows = verb_rows();
    let ids: BTreeSet<_> = rows.iter().map(|row| row["id"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), rows.len(), "fixture IDs must be unique");
    let t021_rows = rows
        .iter()
        .filter(|row| {
            row["id"]
                .as_str()
                .is_some_and(|id| id.starts_with("morph_analyze_verb_"))
        })
        .count();
    assert_eq!(t021_rows, 141, "all T021 verbal rows must be selected");
    assert_eq!(
        rows.len(),
        T011_VERB_IDS.len() + 141,
        "runner must select T011 plus T021 verbal rows only"
    );
    assert!(t021_rows >= 85, "T021 independent coverage minimum");
    assert!(
        T011_VERB_IDS.iter().all(|id| ids.contains(id)),
        "T011 verbal selectors must remain present"
    );
    let errors: Vec<_> = rows
        .iter()
        .filter_map(|row| {
            check_typed_row(row)
                .err()
                .map(|e| format!("{}: {e}", row["id"]))
        })
        .collect();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn t011_verb_selectors_exclude_other_analysis_operations() {
    let mut candidate = serde_json::json!({
        "id": "morph_analyze_verb_example", "op": "morph_analyze", "tags": ["verb"]
    });
    assert!(is_verb_row(&candidate));
    candidate["op"] = Value::from("morph_stem");
    assert!(!is_verb_row(&candidate));
    candidate["op"] = Value::from("morph_analyze");
    candidate["id"] = Value::from("morph_analyze_noun_example");
    assert!(!is_verb_row(&candidate));
}

fn analysis_identity(analysis: &tamil_morph::MorphAnalysis) -> String {
    format!(
        "{}:{:?}:{:?}",
        analysis.lemma, analysis.pos, analysis.features
    )
}

fn mismatch_summary(expected: &AnalyzeResult, actual: &AnalyzeResult) -> String {
    let expected_ids: Vec<_> = expected.analyses.iter().map(analysis_identity).collect();
    let actual_ids: Vec<_> = actual.analyses.iter().map(analysis_identity).collect();
    let expected_json = serde_json::to_value(expected).unwrap();
    let actual_json = serde_json::to_value(actual).unwrap();
    let mut changed = Vec::new();
    if expected_json["surface"] != actual_json["surface"] {
        changed.push("surface");
    }
    if expected_json["profile"] != actual_json["profile"] {
        changed.push("profile");
    }
    if expected_json["truncated"] != actual_json["truncated"] {
        changed.push("truncated");
    }
    format!(
        "changed top-level fields: {}; expected {} candidates {:?}; actual {} candidates {:?}",
        if changed.is_empty() {
            "analyses".to_owned()
        } else {
            changed.join(", ")
        },
        expected_ids.len(),
        expected_ids,
        actual_ids.len(),
        actual_ids
    )
}

#[test]
fn verbal_golden_rows_match_the_public_analyzer() {
    // This is real v2 registry data: coarse verb-class evidence and the noun
    // seeds shared with the nominal analyzer suite.
    let registry = support::synthetic_v2_registry(
        "morph_analyze_t022_verbs",
        support::synthetic_verb_entries()
            .into_iter()
            .chain(support::synthetic_noun_entries())
            .collect(),
    )
    .expect("valid synthetic v2 verb and noun evidence pack");
    let rows = verb_rows();
    let mut failures = Vec::new();
    for row in &rows {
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
            match actual {
                Err(error) if error.to_string() == expected_error.as_str().unwrap() => {}
                Err(error) => failures.push(format!(
                    "{id}: expected error {:?}, got {:?}",
                    expected_error.as_str().unwrap(),
                    error.to_string()
                )),
                Ok(result) => failures.push(format!(
                    "{id}: expected error {:?}, got {} analyses",
                    expected_error.as_str().unwrap(),
                    result.analyses.len()
                )),
            }
            continue;
        }
        let actual = match actual {
            Ok(actual) => actual,
            Err(error) => {
                failures.push(format!("{id}: unexpected analyzer error: {error}"));
                continue;
            }
        };
        if let Err(error) = check_typed_row(row) {
            failures.push(format!("{id}: structural validation: {error}"));
            continue;
        }
        let expected: AnalyzeResult = serde_json::from_value(row["expected"].clone())
            .unwrap_or_else(|error| panic!("{id}: invalid expected result: {error}"));
        if actual != expected {
            failures.push(format!(
                "{id}: complete typed result mismatch: {}",
                mismatch_summary(&expected, &actual)
            ));
        }
    }
    assert_eq!(rows.len(), T011_VERB_IDS.len() + 141, "all 156 rows run");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
