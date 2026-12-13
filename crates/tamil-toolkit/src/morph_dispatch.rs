//! Typed JSON dispatcher wiring for `tamil-morph` operations.

use serde_json::{Map, Value};

use crate::{lexicon, morph};

const STEM_FIELDS: &[&str] = &["word", "profile", "use_lexicon"];
const ANALYZE_FIELDS: &[&str] = &["word", "profile", "max_analyses", "use_lexicon"];
const COMPOUND_FIELDS: &[&str] = &[
    "word",
    "profile",
    "max_depth",
    "max_splits",
    "poetic",
    "use_lexicon",
];

#[cfg(feature = "morph-generate")]
const GENERATE_FIELDS: &[&str] = &[
    "lemma",
    "pos",
    "features",
    "verb_class",
    "profile",
    "use_lexicon",
];

#[cfg(feature = "morph-generate")]
const FEATURE_FIELDS: &[&str] = &[
    "construction",
    "verb_class",
    "verb_class_source",
    "number",
    "case_number",
    "case",
    "tense",
    "polarity",
    "mood",
    "png",
    "nominalizer",
    "auxiliaries",
    "postpositions",
    "clitics",
];

fn expect_input_object(input: &Value) -> Result<&Map<String, Value>, String> {
    input
        .as_object()
        .ok_or_else(|| "expected morphology input object".to_owned())
}

fn reject_unknown_keys(
    obj: &Map<String, Value>,
    allowed: &[&str],
    kind: &str,
) -> Result<(), String> {
    for key in obj.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("unknown morphology {kind}: {key}"));
        }
    }
    Ok(())
}

fn required_string<'a>(obj: &'a Map<String, Value>, field: &str) -> Result<&'a str, String> {
    obj.get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("expected morphology '{field}' string"))
}

fn optional_profile(obj: &Map<String, Value>) -> Result<morph::MorphProfile, String> {
    match obj.get("profile") {
        None | Some(Value::Null) => Ok(morph::MorphProfile::SenthamizhV1),
        Some(value) => {
            let raw = value
                .as_str()
                .ok_or_else(|| "expected morphology 'profile' string".to_owned())?;
            if raw == "senthamizh-v1" {
                Ok(morph::MorphProfile::SenthamizhV1)
            } else {
                Err(morph::MorphError::UnknownProfile(raw.to_owned()).to_string())
            }
        }
    }
}

fn optional_bool(obj: &Map<String, Value>, field: &str, default: bool) -> Result<bool, String> {
    match obj.get(field) {
        None | Some(Value::Null) => Ok(default),
        Some(value) => value
            .as_bool()
            .ok_or_else(|| format!("expected morphology '{field}' boolean")),
    }
}

fn optional_positive_capped_usize(
    obj: &Map<String, Value>,
    field: &str,
    default: usize,
    cap: usize,
) -> Result<usize, String> {
    match obj.get(field) {
        None | Some(Value::Null) => Ok(default),
        Some(value) => {
            let parsed = value
                .as_u64()
                .filter(|&n| n >= 1)
                .ok_or_else(|| format!("expected morphology '{field}' positive integer"))?;
            Ok(usize::try_from(parsed).unwrap_or(cap).min(cap))
        }
    }
}

pub(crate) fn execute_stem(input: &Value) -> Result<Value, String> {
    let obj = expect_input_object(input)?;
    reject_unknown_keys(obj, STEM_FIELDS, "option")?;
    let word = required_string(obj, "word")?;
    let profile = optional_profile(obj)?;
    let use_lexicon = optional_bool(obj, "use_lexicon", true)?;

    lexicon::with_runtime_store(use_lexicon, |store| {
        let result = morph::morph_stem(word, profile, store).map_err(|e| e.to_string())?;
        serde_json::to_value(result).map_err(|e| e.to_string())
    })
}

pub(crate) fn execute_analyze(input: &Value) -> Result<Value, String> {
    let obj = expect_input_object(input)?;
    reject_unknown_keys(obj, ANALYZE_FIELDS, "option")?;
    let word = required_string(obj, "word")?;
    let profile = optional_profile(obj)?;
    let max_analyses = optional_positive_capped_usize(
        obj,
        "max_analyses",
        morph::DEFAULT_MAX_ANALYSES,
        morph::HARD_MAX_ANALYSES,
    )?;
    let use_lexicon = optional_bool(obj, "use_lexicon", true)?;

    let options = morph::AnalyzeOptions {
        profile,
        max_analyses,
    };
    lexicon::with_runtime_store(use_lexicon, |store| {
        let result = morph::morph_analyze(word, &options, store).map_err(|e| e.to_string())?;
        serde_json::to_value(result).map_err(|e| e.to_string())
    })
}

pub(crate) fn execute_split_compound(input: &Value) -> Result<Value, String> {
    let obj = expect_input_object(input)?;
    reject_unknown_keys(obj, COMPOUND_FIELDS, "option")?;
    let word = required_string(obj, "word")?;
    let profile = optional_profile(obj)?;
    let max_depth = optional_positive_capped_usize(
        obj,
        "max_depth",
        usize::from(morph::DEFAULT_COMPOUND_DEPTH),
        usize::from(morph::HARD_MAX_COMPOUND_DEPTH),
    )? as u8;
    let max_splits = optional_positive_capped_usize(
        obj,
        "max_splits",
        morph::DEFAULT_MAX_ANALYSES,
        morph::HARD_MAX_ANALYSES,
    )?;
    let poetic = optional_bool(obj, "poetic", false)?;
    let use_lexicon = optional_bool(obj, "use_lexicon", true)?;

    let options = morph::CompoundOptions {
        profile,
        max_depth,
        max_splits,
        poetic,
    };
    lexicon::with_runtime_store(use_lexicon, |store| {
        let result =
            morph::morph_split_compound(word, &options, store).map_err(|e| e.to_string())?;
        serde_json::to_value(result).map_err(|e| e.to_string())
    })
}

#[cfg(feature = "morph-generate")]
pub(crate) fn execute_generate(input: &Value) -> Result<Value, String> {
    let obj = expect_input_object(input)?;
    reject_unknown_keys(obj, GENERATE_FIELDS, "option")?;
    let lemma = required_string(obj, "lemma")?.to_owned();
    let pos_raw = required_string(obj, "pos")?;
    let pos: morph::PosTag = serde_json::from_value(Value::String(pos_raw.to_owned()))
        .map_err(|_| format!("invalid morphology pos: {pos_raw}"))?;
    let profile = optional_profile(obj)?;
    let verb_class = match obj.get("verb_class") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let raw = value
                .as_str()
                .ok_or_else(|| "expected morphology 'verb_class' string".to_owned())?;
            Some(
                raw.parse::<morph::VerbSubClass>()
                    .map_err(|e| e.to_string())?,
            )
        }
    };
    let features_val = obj
        .get("features")
        .ok_or_else(|| "expected morphology 'features' object".to_owned())?;
    let features_obj = features_val
        .as_object()
        .ok_or_else(|| "expected morphology 'features' object".to_owned())?;
    reject_unknown_keys(features_obj, FEATURE_FIELDS, "feature")?;
    let features: morph::GrammaticalFeatures = serde_json::from_value(features_val.clone())
        .map_err(|e| format!("invalid morphology features: {e}"))?;
    let use_lexicon = optional_bool(obj, "use_lexicon", true)?;

    let request = morph::GenerateRequest {
        lemma,
        pos,
        verb_class,
        features,
        profile,
    };
    lexicon::with_runtime_store(use_lexicon, |store| {
        let result = morph::morph_generate(&request, store).map_err(|e| e.to_string())?;
        serde_json::to_value(result).map_err(|e| e.to_string())
    })
}
