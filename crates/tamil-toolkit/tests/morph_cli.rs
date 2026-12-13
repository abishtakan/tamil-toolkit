use std::path::Path;
use std::process::{Command, Output};

use serde_json::{json, Value};

fn morph(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tamil-toolkit"))
        .arg("morph")
        .args(args)
        .output()
        .expect("run tamil-toolkit morph")
}

fn successful_output(args: &[&str]) -> Value {
    let output = morph(args);
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("JSON morphology result")
}

#[test]
fn cli_runs_stem_analyze_and_split_through_dispatcher() {
    for (command, operation, word, options) in [
        ("stem", "morph_stem", "மரங்களிலும்", &[][..]),
        (
            "analyze",
            "morph_analyze",
            "படித்தார்கள்",
            &["--max-analyses", "1"][..],
        ),
        (
            "split",
            "morph_split_compound",
            "மலர்க்கொத்து",
            &["--max-depth", "2"][..],
        ),
    ] {
        let mut args = vec![command, word, "--no-lexicon"];
        args.extend_from_slice(options);
        let mut input = json!({ "word": word, "use_lexicon": false });
        if command == "analyze" {
            input["max_analyses"] = json!(1);
        } else if command == "split" {
            input["max_depth"] = json!(2);
        }
        let expected = tamil_toolkit::execute(&json!({ "op": operation, "input": input })).unwrap();
        assert_eq!(successful_output(&args), expected, "{operation}");
    }
}

#[test]
fn cli_mounts_real_lexicon_and_propagates_dispatcher_errors() {
    let pack = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/morph-v0.1/morph_v01_fixture.tlpack");
    let result = successful_output(&["stem", "மரம்", "--pack", pack.to_str().unwrap()]);
    assert_eq!(result["stem_source"], "lexicon_verified");

    let output = morph(&["stem", "மரம்", "--profile", "unknown"]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap().trim_end(),
        "unknown morphology profile: unknown"
    );
}

#[test]
fn cli_runs_generate_or_reports_disabled_feature() {
    let args = [
        "generate",
        "--lemma",
        "மரம்",
        "--pos",
        "noun",
        "--number",
        "plural",
        "--case",
        "locative",
        "--clitic",
        "உம்",
    ];
    if cfg!(feature = "morph-generate") {
        assert_eq!(successful_output(&args)["surface"], "மரங்களிலும்");
    } else {
        let output = morph(&args);
        assert!(!output.status.success());
        assert_eq!(
            String::from_utf8(output.stderr).unwrap().trim_end(),
            "unsupported operation: morph_generate"
        );
    }
}
