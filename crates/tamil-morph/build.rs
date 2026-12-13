use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

use serde::Deserialize;
use toml::Value;
use unicode_normalization::is_nfc;

type Row = BTreeMap<String, Value>;

const CROSSWALK: [(i64, &str); 12] = [
    (1, "class1a"),
    (1, "class1c"),
    (1, "class1b"),
    (2, "class2"),
    (3, "class3"),
    (4, "class4"),
    (5, "class5a_nn"),
    (5, "class5a_n"),
    (5, "class5c"),
    (5, "class5b"),
    (6, "class6"),
    (7, "class7"),
];

#[derive(Deserialize)]
struct Metadata {
    profile: String,
    version: String,
    license: String,
    sources: Vec<String>,
    verb_system: Option<String>,
}

#[derive(Deserialize)]
struct Document {
    metadata: Metadata,
    #[serde(flatten)]
    sections: BTreeMap<String, Vec<Row>>,
}

fn validate_text(value: &Value, field: &str) -> Result<(), String> {
    match value {
        Value::String(value) if !is_nfc(value) => {
            return Err(format!("{field}: non-NFC value {value:?}"));
        }
        Value::Array(values) => {
            for item in values {
                validate_text(item, field)?;
            }
        }
        Value::Table(values) => {
            for (key, item) in values {
                if !is_nfc(key) {
                    return Err(format!("{field}: non-NFC key {key:?}"));
                }
                validate_text(item, &format!("{field}.{key}"))?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn read_document(path: &Path) -> Result<Document, String> {
    println!("cargo:rerun-if-changed={}", path.display());
    let raw = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let value: Value = toml::from_str(&raw).map_err(|error| error.to_string())?;
    validate_text(&value, "morphology data")?;
    value
        .try_into()
        .map_err(|error: toml::de::Error| error.to_string())
}

fn text<'a>(row: &'a Row, key: &str) -> Result<&'a str, String> {
    row.get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("expected non-empty string field {key:?} in {row:?}"))
}

fn integer(row: &Row, key: &str) -> Result<i64, String> {
    row.get(key)
        .and_then(Value::as_integer)
        .ok_or_else(|| format!("expected integer field {key:?} in {row:?}"))
}

fn list<'a>(row: &'a Row, key: &str) -> Result<Vec<&'a str>, String> {
    row.get(key)
        .and_then(Value::as_array)
        .and_then(|values| values.iter().map(Value::as_str).collect())
        .ok_or_else(|| format!("expected string array field {key:?} in {row:?}"))
}

fn flag(row: &Row, key: &str) -> Result<bool, String> {
    row.get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("expected boolean field {key:?} in {row:?}"))
}

fn validate_crosswalk(rows: &[Row]) -> Result<(), String> {
    let mut found = BTreeSet::new();
    for row in rows {
        let madras = integer(row, "madras_class")?;
        let actual = (integer(row, "graul_class")?, text(row, "sub_class")?);
        let expected = madras
            .checked_sub(1)
            .and_then(|index| usize::try_from(index).ok())
            .and_then(|index| CROSSWALK.get(index));
        if expected != Some(&actual) || !found.insert(madras) {
            return Err(format!(
                "invalid or duplicate crosswalk row: Madras {madras}, {actual:?}"
            ));
        }
    }
    if found.len() != CROSSWALK.len() {
        return Err("regular verb crosswalk must contain all 12 Madras classes".into());
    }
    Ok(())
}

fn validate_chain(rows: &[Row], references: &str) -> Result<(), String> {
    let graph: BTreeMap<_, _> = rows
        .iter()
        .map(|row| Ok((text(row, "id")?, list(row, references)?)))
        .collect::<Result<_, String>>()?;
    let mut finished = BTreeSet::new();
    let mut visiting = BTreeSet::new();
    for id in graph.keys().copied() {
        visit_chain(id, &graph, &mut visiting, &mut finished)?;
    }
    Ok(())
}

fn visit_chain<'a>(
    id: &'a str,
    graph: &BTreeMap<&'a str, Vec<&'a str>>,
    visiting: &mut BTreeSet<&'a str>,
    finished: &mut BTreeSet<&'a str>,
) -> Result<(), String> {
    if finished.contains(id) {
        return Ok(());
    }
    if !visiting.insert(id) {
        return Err(format!("cyclic chain through {id:?}"));
    }
    let references = graph
        .get(id)
        .ok_or_else(|| format!("chain references undeclared ID {id:?}"))?;
    let mut successors = BTreeSet::new();
    for reference in references {
        if !successors.insert(*reference) {
            return Err(format!("{id:?}: duplicate chain reference {reference:?}"));
        }
        visit_chain(reference, graph, visiting, finished)?;
    }
    visiting.remove(id);
    finished.insert(id);
    Ok(())
}

fn validate_document(document: &Document, file: &str) -> Result<(), String> {
    let metadata = &document.metadata;
    if metadata.profile != "senthamizh-v1"
        || metadata.version != "0.1"
        || metadata.license != "Apache-2.0"
        || metadata.sources.is_empty()
        || metadata
            .sources
            .iter()
            .any(|source| source.trim().is_empty())
        || (file == "morph-verbs.toml" && metadata.verb_system.as_deref() != Some("graul-7"))
    {
        return Err("invalid morphology metadata".into());
    }
    let expected_sections: &[&str] = match file {
        "morph-clitics.toml" => &["clitic"],
        "morph-nouns.toml" => &[
            "plural_rule",
            "irregular_plural",
            "oblique_rule",
            "case_allomorph",
            "postposition",
            "pronoun",
            "protected_root",
        ],
        "morph-verbs.toml" => &[
            "verb_class_paradigm",
            "png_suffix",
            "construction_rule",
            "nominalizer_head",
            "auxiliary",
            "defective_verb",
            "core_verb",
            "phonological_fallback",
        ],
        _ => unreachable!("morphology source file names are declared in compile_tables"),
    };
    for section in expected_sections {
        if document.sections.get(*section).is_none_or(Vec::is_empty) {
            return Err(format!("missing or empty {section:?} table"));
        }
    }
    let mut ids = BTreeSet::new();
    for (section, rows) in &document.sections {
        if !expected_sections.contains(&section.as_str()) {
            return Err(format!("unexpected {section:?} table"));
        }
        let mut identities = BTreeSet::new();
        for row in rows {
            if row.contains_key("id") {
                let id = text(row, "id")?;
                if !ids.insert(id) {
                    return Err(format!("duplicate ID {id:?} in {section}"));
                }
            }
            if matches!(section.as_str(), "core_verb" | "pronoun" | "protected_root") {
                let lemma = text(row, "lemma")?;
                let subclass = row.get("sub_class").and_then(Value::as_str);
                if !identities.insert((lemma, subclass)) {
                    return Err(format!(
                        "duplicate lemma and class {lemma:?}, {subclass:?} in {section}"
                    ));
                }
            }
            if section == "protected_root" {
                text(row, "notes")?;
            } else {
                text(row, "source_ref")?;
            }
            if section == "defective_verb" {
                text(row, "lemma")?;
            }
        }
        match section.as_str() {
            "clitic" => {
                validate_chain(rows, "allowed_inner_clitics")?;
                let mut forms = BTreeSet::new();
                for row in rows {
                    let form = text(row, "form")?;
                    text(row, "tag")?;
                    flag(row, "takes_glide")?;
                    flag(row, "analysis_only")?;
                    let hosts = list(row, "allowed_hosts")?;
                    if !forms.insert(form)
                        || hosts.is_empty()
                        || hosts.iter().any(|host| {
                            !matches!(
                                *host,
                                "noun"
                                    | "pronoun"
                                    | "verb_finite"
                                    | "verb_conditional"
                                    | "verb_nonfinite"
                                    | "participial_noun"
                                    | "adverb"
                                    | "postposition"
                                    | "numeral"
                            )
                        })
                    {
                        return Err(format!(
                            "duplicate clitic form or invalid hosts for {form:?}"
                        ));
                    }
                }
            }
            "auxiliary" => {
                validate_chain(rows, "allowed_following_aux")?;
                for row in rows {
                    validate_subclass(text(row, "sub_class")?)?;
                }
            }
            "phonological_fallback" => {
                for row in rows {
                    for subclass in list(row, "candidate_sub_classes")? {
                        validate_subclass(subclass)?;
                    }
                }
            }
            "verb_class_paradigm" => validate_crosswalk(rows)?,
            "core_verb" => {
                for row in rows {
                    let graul = integer(row, "graul_class")?;
                    let irregular = flag(row, "irregular")?;
                    if !(1..=7).contains(&graul) {
                        return Err(format!("invalid core verb Graul family {graul}"));
                    }
                    if let Some(subclass) = row.get("sub_class") {
                        let subclass = subclass.as_str().ok_or("sub_class must be a string")?;
                        if !CROSSWALK.contains(&(graul, subclass)) {
                            return Err(format!(
                                "invalid core verb subclass {subclass:?} for family {graul}"
                            ));
                        }
                    }
                    let madras = integer(row, "madras_class")?;
                    let expected = madras
                        .checked_sub(1)
                        .and_then(|index| usize::try_from(index).ok())
                        .and_then(|index| CROSSWALK.get(index));
                    let valid = if irregular {
                        madras == 13
                    } else {
                        expected == Some(&(graul, text(row, "sub_class")?))
                    };
                    if !valid {
                        return Err(format!("inconsistent Madras class {madras} in {row:?}"));
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn validate_subclass(subclass: &str) -> Result<(), String> {
    if CROSSWALK.iter().any(|&(_, name)| name == subclass) {
        Ok(())
    } else {
        Err(format!("unknown verb subclass reference {subclass:?}"))
    }
}

fn render_value(output: &mut String, value: &Value) -> Result<(), String> {
    match value {
        Value::String(value) => write!(output, "RuleValue::Text({value:?})").unwrap(),
        Value::Integer(value) => write!(output, "RuleValue::Integer({value})").unwrap(),
        Value::Boolean(value) => write!(output, "RuleValue::Flag({value})").unwrap(),
        Value::Array(items) => {
            output.push_str("RuleValue::List(&[");
            for item in items {
                render_value(output, item)?;
                output.push(',');
            }
            output.push_str("])");
        }
        Value::Table(fields) => {
            output.push_str("RuleValue::Table(&[");
            for (key, value) in fields {
                render_field(output, key, value)?;
            }
            output.push_str("])");
        }
        _ => return Err(format!("unsupported value in morphology data: {value:?}")),
    }
    Ok(())
}

fn render_field(output: &mut String, key: &str, value: &Value) -> Result<(), String> {
    write!(output, "({key:?}, ").unwrap();
    render_value(output, value)?;
    output.push_str("),");
    Ok(())
}

fn compile_tables() -> Result<String, String> {
    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let workspace_lexicon = manifest_dir.join("../../lexicon");
    let local_lexicon = manifest_dir.join("lexicon");
    let mut output = String::new();
    let mut ids = BTreeSet::new();
    for name in ["morph-clitics.toml", "morph-nouns.toml", "morph-verbs.toml"] {
        let canonical = workspace_lexicon.join(name);
        let path = if canonical.is_file() {
            canonical
        } else {
            local_lexicon.join(name)
        };
        let document = read_document(&path).map_err(|error| format!("{name}: {error}"))?;
        validate_document(&document, name).map_err(|error| format!("{name}: {error}"))?;
        for (section, mut rows) in document.sections {
            if matches!(
                section.as_str(),
                "core_verb" | "defective_verb" | "pronoun" | "protected_root"
            ) {
                rows.sort_by(|left, right| {
                    text(left, "lemma")
                        .unwrap()
                        .cmp(text(right, "lemma").unwrap())
                        .then_with(|| {
                            let class =
                                |row: &Row| row.get("madras_class").and_then(Value::as_integer);
                            class(left).cmp(&class(right))
                        })
                });
            }
            writeln!(
                output,
                "pub static {}: &[RuleRow] = &[",
                section.to_ascii_uppercase()
            )
            .unwrap();
            for row in rows {
                if let Some(id) = row.get("id").and_then(Value::as_str) {
                    if !ids.insert(id.to_owned()) {
                        return Err(format!("{name}: duplicate ID {id:?}"));
                    }
                }
                output.push_str("    RuleRow(&[");
                for (key, value) in row {
                    render_field(&mut output, &key, &value)?;
                }
                output.push_str("]),\n");
            }
            output.push_str("];\n");
        }
    }
    Ok(output)
}

fn main() {
    let generated = compile_tables().unwrap_or_else(|error| panic!("{error}"));
    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("morph_tables.rs");
    fs::write(&path, generated).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
}
