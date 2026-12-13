//! Focused Rust dispatcher, validation, lexicon-guard, feature-gate, and oracle tests
//! for the four `tamil-morph` operations wired into `tamil-toolkit`.
#![forbid(unsafe_code)]

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Mutex;

use serde_json::{json, Value};
use tamil_toolkit::lexicon::{
    build_compact_pack, clear_runtime_packs, load_pack_bytes, CompactEntry, CompactPackInput,
    PackTier,
};
use tamil_toolkit::{execute, execute_json, morph, OPERATIONS};

static REGISTRY_TEST_LOCK: Mutex<()> = Mutex::new(());

fn mount_synthetic_morph_pack() {
    let entries = vec![
        CompactEntry {
            entry_id: "morph_dispatch_maram".to_owned(),
            headword: "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}".to_owned(),
            pos: Some("NOUN".to_owned()),
            source_id: "morph-dispatch-test".to_owned(),
            ..CompactEntry::default()
        },
        CompactEntry {
            entry_id: "morph_dispatch_malai".to_owned(),
            headword: "\u{0BAE}\u{0BB2}\u{0BC8}".to_owned(),
            pos: Some("NOUN".to_owned()),
            source_id: "morph-dispatch-test".to_owned(),
            ..CompactEntry::default()
        },
        CompactEntry {
            entry_id: "morph_dispatch_minukku".to_owned(),
            headword: "\u{0BAE}\u{0BBF}\u{0BA9}\u{0BC1}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}".to_owned(),
            pos: Some("VERB".to_owned()),
            verb_class: Some("3".to_owned()),
            source_id: "morph-dispatch-test".to_owned(),
            ..CompactEntry::default()
        },
    ];
    let bytes = build_compact_pack(&CompactPackInput {
        pack_id: "morph_dispatch_fixture".to_owned(),
        pack_tier: PackTier::VerifiedOpen,
        rights_status: "Apache-2.0".to_owned(),
        license: "Apache-2.0".to_owned(),
        dataset_version: "0.1.0".to_owned(),
        description: "Focused dispatcher test pack".to_owned(),
        source_ids: vec!["morph-dispatch-test".to_owned()],
        attribution_notice: "Synthetic test fixture".to_owned(),
        entries,
        relations: vec![],
        build_folded_index: false,
    })
    .expect("build synthetic morph pack");
    load_pack_bytes(bytes).expect("load synthetic morph pack");
}

#[test]
fn morph_reexport_and_operations_inventory_match_features() {
    assert_eq!(morph::STATUS, "active");
    assert!(OPERATIONS.contains(&"morph_stem"));
    assert!(OPERATIONS.contains(&"morph_analyze"));
    assert!(OPERATIONS.contains(&"morph_split_compound"));
    #[cfg(feature = "morph-generate")]
    assert!(OPERATIONS.contains(&"morph_generate"));
    #[cfg(not(feature = "morph-generate"))]
    assert!(!OPERATIONS.contains(&"morph_generate"));
}

#[test]
fn dispatcher_morph_ops_respect_use_lexicon_and_empty_registry() {
    let _guard = REGISTRY_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clear_runtime_packs().expect("clear runtime packs");

    // Empty registry with use_lexicon defaulted/true behaves identically to lexicon = None.
    let empty_stem = execute(&json!({
        "op": "morph_stem",
        "input": { "word": "\u{0BAE}\u{0BB0}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BBF}\u{0BB2}\u{0BCD}" }
    }))
    .expect("stem without mounted packs");
    assert_eq!(empty_stem["lemma"], "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}");
    assert_eq!(empty_stem["stem_source"], "rule_inferred");

    // Mount synthetic pack: default/true uses LexiconStore, false skips it.
    mount_synthetic_morph_pack();

    let lex_stem = execute(&json!({
        "op": "morph_stem",
        "input": { "word": "\u{0BAE}\u{0BB0}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BBF}\u{0BB2}\u{0BCD}" }
    }))
    .expect("stem with mounted pack");
    assert_eq!(lex_stem["lemma"], "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}");
    assert_eq!(lex_stem["stem_source"], "lexicon_verified");

    let no_lex_stem = execute(&json!({
        "op": "morph_stem",
        "input": {
            "word": "\u{0BAE}\u{0BB0}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BBF}\u{0BB2}\u{0BCD}",
            "use_lexicon": false
        }
    }))
    .expect("stem with use_lexicon=false");
    assert_eq!(no_lex_stem["stem_source"], "rule_inferred");

    let analyze = execute(&json!({
        "op": "morph_analyze",
        "input": {
            "word": "\u{0BAE}\u{0BB0}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BBF}\u{0BB2}\u{0BCD}",
            "max_analyses": 99,
            "use_lexicon": true
        }
    }))
    .expect("analyze with mounted pack");
    assert_eq!(
        analyze["analyses"][0]["lemma"],
        "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}"
    );
    assert_eq!(analyze["analyses"][0]["stem_source"], "lexicon_verified");

    let split_lex = execute(&json!({
        "op": "morph_split_compound",
        "input": {
            "word": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BB2}\u{0BC8}",
            "max_depth": 10,
            "max_splits": 50,
            "poetic": false,
            "use_lexicon": true
        }
    }))
    .expect("split with mounted pack");
    assert_eq!(split_lex["whole_word_attested"], json!(false));

    let split_no_lex = execute(&json!({
        "op": "morph_split_compound",
        "input": {
            "word": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BB2}\u{0BC8}",
            "use_lexicon": false
        }
    }))
    .expect("split with use_lexicon=false");
    assert_eq!(split_no_lex["whole_word_attested"], Value::Null);

    #[cfg(feature = "morph-generate")]
    {
        let generated = execute(&json!({
            "op": "morph_generate",
            "input": {
                "lemma": "\u{0BAE}\u{0BBF}\u{0BA9}\u{0BC1}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
                "pos": "verb",
                "features": {
                    "construction": "simple_finite",
                    "tense": "past",
                    "polarity": "affirmative",
                    "mood": "finite",
                    "png": "third_sg_masc"
                },
                "use_lexicon": true
            }
        }))
        .expect("generate verb using mounted pack verb class");
        assert_eq!(generated["verb_class_source"], "lexicon_verified");
        assert_eq!(generated["verb_class_used"]["graul_class"], 3);
    }

    clear_runtime_packs().expect("cleanup runtime packs");
}

#[cfg(not(feature = "morph-generate"))]
#[test]
fn feature_off_morph_generate_returns_standard_unsupported_operation() {
    let err = execute(&json!({
        "op": "morph_generate",
        "input": {
            "lemma": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}",
            "pos": "noun",
            "features": {
                "number": "singular",
                "case": "nominative"
            }
        }
    }))
    .expect_err("morph_generate must fail when morph-generate feature is disabled");
    assert_eq!(err, "unsupported operation: morph_generate");
}

#[test]
fn typed_wire_validation_and_error_strings_are_exact() {
    let _guard = REGISTRY_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clear_runtime_packs().expect("clear runtime packs");

    assert_eq!(
        execute(&json!({ "op": "morph_stem", "input": "not_an_object" })).unwrap_err(),
        "expected morphology input object"
    );
    assert_eq!(
        execute(&json!({ "op": "morph_stem", "input": {} })).unwrap_err(),
        "expected morphology 'word' string"
    );
    assert_eq!(
        execute(&json!({
            "op": "morph_stem",
            "input": { "word": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}", "extra": true }
        }))
        .unwrap_err(),
        "unknown morphology option: extra"
    );
    assert_eq!(
        execute(&json!({
            "op": "morph_stem",
            "input": { "word": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}", "profile": "koduntamizh-v1" }
        }))
        .unwrap_err(),
        "unknown morphology profile: koduntamizh-v1"
    );
    assert_eq!(
        execute(&json!({
            "op": "morph_stem",
            "input": { "word": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}", "profile": 42 }
        }))
        .unwrap_err(),
        "expected morphology 'profile' string"
    );
    assert_eq!(
        execute(&json!({
            "op": "morph_stem",
            "input": { "word": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}", "use_lexicon": "yes" }
        }))
        .unwrap_err(),
        "expected morphology 'use_lexicon' boolean"
    );

    let too_long = "\u{0B85}".repeat(86);
    assert_eq!(
        execute(&json!({
            "op": "morph_stem",
            "input": { "word": too_long, "use_lexicon": false }
        }))
        .unwrap_err(),
        "morphology input is 258 bytes, maximum is 256"
    );

    assert_eq!(
        execute(&json!({
            "op": "morph_analyze",
            "input": { "word": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}", "max_analyses": 0 }
        }))
        .unwrap_err(),
        "expected morphology 'max_analyses' positive integer"
    );
    assert_eq!(
        execute(&json!({
            "op": "morph_analyze",
            "input": { "word": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}", "max_analyses": "8" }
        }))
        .unwrap_err(),
        "expected morphology 'max_analyses' positive integer"
    );
    assert_eq!(
        execute(&json!({
            "op": "morph_split_compound",
            "input": { "word": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}", "max_depth": 0 }
        }))
        .unwrap_err(),
        "expected morphology 'max_depth' positive integer"
    );
    assert_eq!(
        execute(&json!({
            "op": "morph_split_compound",
            "input": { "word": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}", "max_splits": -1 }
        }))
        .unwrap_err(),
        "expected morphology 'max_splits' positive integer"
    );
    assert_eq!(
        execute(&json!({
            "op": "morph_split_compound",
            "input": { "word": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}", "poetic": "true" }
        }))
        .unwrap_err(),
        "expected morphology 'poetic' boolean"
    );

    #[cfg(feature = "morph-generate")]
    {
        assert_eq!(
            execute(&json!({
                "op": "morph_generate",
                "input": {
                    "lemma": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}",
                    "pos": "noun",
                    "features": { "tense": "past" }
                }
            }))
            .unwrap_err(),
            "incompatible morphology features: tense is not valid for noun"
        );
        assert_eq!(
            execute(&json!({
                "op": "morph_generate",
                "input": {
                    "lemma": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}",
                    "pos": "adjective",
                    "features": {}
                }
            }))
            .unwrap_err(),
            "unsupported inflection: generation does not support POS adjective"
        );
        assert_eq!(
            execute(&json!({
                "op": "morph_generate",
                "input": {
                    "lemma": "",
                    "pos": "noun",
                    "features": { "number": "singular" }
                }
            }))
            .unwrap_err(),
            "empty morphology input"
        );
        assert_eq!(
            execute(&json!({
                "op": "morph_generate",
                "input": {
                    "lemma": "\u{0BAA}\u{0B9F}\u{0BBF}",
                    "pos": "verb",
                    "verb_class": "class99",
                    "features": { "construction": "simple_finite" }
                }
            }))
            .unwrap_err(),
            "invalid verb class: class99"
        );
        assert_eq!(
            execute(&json!({
                "op": "morph_generate",
                "input": {
                    "lemma": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}",
                    "pos": "bogus_pos",
                    "features": {}
                }
            }))
            .unwrap_err(),
            "invalid morphology pos: bogus_pos"
        );
        assert_eq!(
            execute(&json!({
                "op": "morph_generate",
                "input": {
                    "lemma": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}",
                    "pos": "noun",
                    "features": "not_an_object"
                }
            }))
            .unwrap_err(),
            "expected morphology 'features' object"
        );
        assert_eq!(
            execute(&json!({
                "op": "morph_generate",
                "input": {
                    "lemma": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}",
                    "pos": "noun",
                    "features": { "unknown_key": 1 }
                }
            }))
            .unwrap_err(),
            "unknown morphology feature: unknown_key"
        );
    }

    // Also confirm execute_json works for valid morphology requests.
    let json_out = execute_json(
        &json!({
            "op": "morph_stem",
            "input": { "word": "\u{0BAE}\u{0BB0}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BBF}\u{0BB2}\u{0BCD}", "use_lexicon": false }
        })
        .to_string(),
    )
    .expect("execute_json morph_stem");
    let parsed: Value = serde_json::from_str(&json_out).expect("parse execute_json output");
    assert_eq!(parsed["lemma"], "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}");
}

#[test]
fn actual_tamil_oracle_dispatches_morphology_operations() {
    let oracle_bin = env!("CARGO_BIN_EXE_tamil-oracle");
    let base_requests = [
        json!({
            "op": "morph_stem",
            "input": { "word": "\u{0BAE}\u{0BB0}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BBF}\u{0BB2}\u{0BCD}", "use_lexicon": false }
        }),
        json!({
            "op": "morph_analyze",
            "input": { "word": "\u{0BAA}\u{0B9F}\u{0BBF}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BB0}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}", "use_lexicon": false }
        }),
        json!({
            "op": "morph_split_compound",
            "input": { "word": "\u{0BAE}\u{0BB2}\u{0BB0}\u{0BCD}\u{0B95}\u{0BCD}\u{0B95}\u{0BCA}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BC1}", "use_lexicon": false }
        }),
    ];
    #[cfg(feature = "morph-generate")]
    let requests = {
        let mut items = base_requests.to_vec();
        items.push(json!({
            "op": "morph_generate",
            "input": {
                "lemma": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}",
                "pos": "noun",
                "features": {
                    "number": "plural",
                    "case": "locative",
                    "clitics": ["\u{0B89}\u{0BAE}\u{0BCD}"]
                },
                "use_lexicon": false
            }
        }));
        items
    };
    #[cfg(not(feature = "morph-generate"))]
    let requests = base_requests;

    let payload: String = requests.iter().map(|req| format!("{req}\n")).collect();
    let mut child = Command::new(oracle_bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn tamil-oracle");
    child
        .stdin
        .take()
        .expect("oracle stdin")
        .write_all(payload.as_bytes())
        .expect("write oracle stdin");
    let output = child.wait_with_output().expect("wait for tamil-oracle");
    assert!(
        output.status.success(),
        "tamil-oracle failed: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8(output.stdout).expect("utf-8 oracle stdout");
    let lines: Vec<Value> = stdout
        .lines()
        .map(|line| serde_json::from_str(line).expect("parse oracle JSON line"))
        .collect();
    assert_eq!(lines.len(), requests.len());
    assert_eq!(lines[0]["lemma"], "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}");
    assert_eq!(lines[1]["analyses"][0]["lemma"], "\u{0BAA}\u{0B9F}\u{0BBF}");
    assert_eq!(
        lines[2]["splits"][0]["constituents"][0]["lemma"],
        "\u{0BAE}\u{0BB2}\u{0BB0}\u{0BCD}"
    );
    #[cfg(feature = "morph-generate")]
    assert_eq!(
        lines[3]["surface"],
        "\u{0BAE}\u{0BB0}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BBF}\u{0BB2}\u{0BC1}\u{0BAE}\u{0BCD}"
    );

    #[cfg(not(feature = "morph-generate"))]
    {
        let mut off_child = Command::new(oracle_bin)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn tamil-oracle for feature-off generate");
        let gen_req = json!({
            "op": "morph_generate",
            "input": {
                "lemma": "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}",
                "pos": "noun",
                "features": { "number": "singular", "case": "nominative" }
            }
        });
        off_child
            .stdin
            .take()
            .expect("oracle stdin")
            .write_all(format!("{gen_req}\n").as_bytes())
            .expect("write oracle stdin");
        let off_out = off_child.wait_with_output().expect("wait for tamil-oracle");
        assert!(!off_out.status.success());
        assert_eq!(
            String::from_utf8_lossy(&off_out.stderr).trim(),
            "unsupported operation: morph_generate"
        );
    }
}
