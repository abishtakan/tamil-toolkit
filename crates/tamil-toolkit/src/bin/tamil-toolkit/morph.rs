use std::path::Path;

use serde_json::{json, Map, Value};

const USAGE: &str = "USAGE:
    tamil-toolkit morph stem <WORD> [OPTIONS]
    tamil-toolkit morph analyze <WORD> [--max-analyses N] [OPTIONS]
    tamil-toolkit morph split <WORD> [--max-depth N] [--max-splits N] [--poetic] [OPTIONS]
    tamil-toolkit morph generate --lemma <WORD> --pos <POS> [INFLECTION] [OPTIONS]

OPTIONS:
    --profile PROFILE        Morphology profile (default senthamizh-v1)
    --pack FILE              Mount a lexicon pack for this call (repeatable)
    --no-lexicon             Skip lexicon lookups

INFLECTION:
    --verb-class CLASS       Explicit verb subclass
    --number NUMBER          Singular or plural, using lower-case wire names
    --case CASE              Case name, such as locative
    --case-number N          Traditional case number (1–8)
    --construction NAME      Verbal construction, such as simple_finite
    --tense TENSE            Past, present, or future, using lower-case wire names
    --polarity POLARITY      Affirmative or negative, using lower-case wire names
    --mood MOOD              Mood, such as finite
    --png PNG                Person/number/gender tag, such as third_sg_masc
    --nominalizer WORD       Participial nominalizer
    --auxiliary WORD         Auxiliary verb (repeatable)
    --postposition WORD      Bound postposition (repeatable)
    --clitic WORD            Clitic in attachment order (repeatable)

Results are printed as JSON. Use -- before a positional word beginning with a dash.";

pub(super) fn run(args: &[String]) -> Result<(), String> {
    let Some((command, args)) = args.split_first() else {
        return Err(USAGE.to_owned());
    };
    if matches!(command.as_str(), "-h" | "--help" | "help")
        || matches!(args.first().map(String::as_str), Some("-h" | "--help"))
    {
        println!("{USAGE}");
        return Ok(());
    }
    let operation = match command.as_str() {
        "stem" => "morph_stem",
        "analyze" => "morph_analyze",
        "split" => "morph_split_compound",
        "generate" => "morph_generate",
        _ => return Err(format!("unknown morphology subcommand: {command}")),
    };
    let mut input = Map::new();
    let mut features = Map::new();
    let mut packs = Vec::new();
    let mut args = args.iter().map(String::as_str);
    let mut positional_only = false;
    while let Some(arg) = args.next() {
        if !positional_only {
            match arg {
                "--" => {
                    positional_only = true;
                    continue;
                }
                "--help" | "-h" => {
                    println!("{USAGE}");
                    return Ok(());
                }
                "--pack" => {
                    packs.push(next_value(&mut args, arg)?);
                    continue;
                }
                "--no-lexicon" => {
                    set_once(&mut input, "use_lexicon", false.into())?;
                    continue;
                }
                "--poetic" if command == "split" => {
                    set_once(&mut input, "poetic", true.into())?;
                    continue;
                }
                "--profile" => set_once(&mut input, "profile", next_value(&mut args, arg)?.into())?,
                "--max-analyses" if command == "analyze" => {
                    set_once(&mut input, "max_analyses", integer(&mut args, arg)?)?;
                }
                "--max-depth" | "--max-splits" if command == "split" => {
                    let field = if arg == "--max-depth" {
                        "max_depth"
                    } else {
                        "max_splits"
                    };
                    set_once(&mut input, field, integer(&mut args, arg)?)?;
                }
                _ if command == "generate" => {
                    parse_generate_option(arg, &mut args, &mut input, &mut features)?;
                }
                _ if arg.starts_with('-') => {
                    return Err(format!("unknown morphology option: {arg}"))
                }
                _ => set_once(&mut input, "word", arg.into())?,
            }
        } else if command == "generate" {
            return Err(format!("unexpected positional argument: {arg}"));
        } else {
            set_once(&mut input, "word", arg.into())?;
        }
    }
    if command == "generate" {
        input.insert("features".to_owned(), features.into());
    }
    if input.get("use_lexicon") == Some(&Value::Bool(false)) && !packs.is_empty() {
        return Err("--pack cannot be combined with --no-lexicon".to_owned());
    }
    for path in packs {
        tamil_toolkit::lexicon::load_pack_file(Path::new(path))?;
    }
    let result = tamil_toolkit::execute(&json!({ "op": operation, "input": input }))?;
    println!("{result}");
    Ok(())
}

fn parse_generate_option<'a>(
    arg: &str,
    args: &mut impl Iterator<Item = &'a str>,
    input: &mut Map<String, Value>,
    features: &mut Map<String, Value>,
) -> Result<(), String> {
    match arg {
        "--lemma" | "--pos" | "--verb-class" => {
            let field = arg.trim_start_matches("--").replace('-', "_");
            set_once(input, &field, next_value(args, arg)?.into())
        }
        "--number" | "--case" | "--construction" | "--tense" | "--polarity" | "--mood"
        | "--png" | "--nominalizer" => set_once(features, &arg[2..], next_value(args, arg)?.into()),
        "--case-number" => set_once(features, "case_number", integer(args, arg)?),
        "--auxiliary" | "--postposition" | "--clitic" => {
            let field = match arg {
                "--auxiliary" => "auxiliaries",
                "--postposition" => "postpositions",
                _ => "clitics",
            };
            let value = features
                .entry(field)
                .or_insert_with(|| Value::Array(Vec::new()));
            let Value::Array(items) = value else {
                return Err(format!("duplicate morphology argument: {field}"));
            };
            items.push(next_value(args, arg)?.into());
            Ok(())
        }
        _ => Err(format!("unknown morphology generation option: {arg}")),
    }
}

fn next_value<'a>(
    args: &mut impl Iterator<Item = &'a str>,
    option: &str,
) -> Result<&'a str, String> {
    args.next()
        .filter(|value| !value.starts_with("--"))
        .ok_or_else(|| format!("{option} requires a value"))
}

fn integer<'a>(args: &mut impl Iterator<Item = &'a str>, option: &str) -> Result<Value, String> {
    next_value(args, option)?
        .parse::<u64>()
        .map(Value::from)
        .map_err(|_| format!("{option} requires a nonnegative integer"))
}

fn set_once(input: &mut Map<String, Value>, field: &str, value: Value) -> Result<(), String> {
    if input.contains_key(field) {
        return Err(format!("duplicate morphology argument: {field}"));
    }
    input.insert(field.to_owned(), value);
    Ok(())
}
