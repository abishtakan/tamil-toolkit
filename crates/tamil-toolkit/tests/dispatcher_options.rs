//! Options the shared dispatcher must default or reject the same way for every binding.
use serde_json::{json, Value};
use tamil_toolkit::execute;

fn run(op: &str, input: &Value) -> Result<Value, String> {
    execute(&json!({"op": op, "input": input}))
}

/// Tamil Nadu in one word: five letters, so 2/2 margins break it and 3/3 margins do not.
const FIVE_LETTERS: &str =
    "\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}\u{0BA8}\u{0BBE}\u{0B9F}\u{0BC1}";

fn with(base: &Value, name: &str, value: Value) -> Value {
    let mut input = base.clone();
    input[name] = value;
    input
}

#[test]
fn hyphenation_uses_the_specified_default_margins() {
    // docs/specs/hyphen-v0.1.md section 2: left_min = 3 and right_min = 3.
    let word = FIVE_LETTERS;
    for (op, input) in [
        ("hyphenate_word", json!({"word": word})),
        ("hyphenation_points", json!({"word": word})),
        ("hyphenate_text", json!({"text": word})),
        ("wrap_text", json!({"text": word, "max_width": 4})),
    ] {
        let explicit = with(&with(&input, "left_min", json!(3)), "right_min", json!(3));
        let loose = with(&with(&input, "left_min", json!(2)), "right_min", json!(2));
        let default = run(op, &input).unwrap();
        assert_eq!(default, run(op, &explicit).unwrap(), "{op}");
        assert_ne!(default, run(op, &loose).unwrap(), "{op}");
        let null = with(&input, "left_min", Value::Null);
        assert_eq!(default, run(op, &null).unwrap(), "{op}");
    }
}

#[test]
fn hyphenation_rejects_invalid_options() {
    let base = json!({"word": FIVE_LETTERS, "text": FIVE_LETTERS, "max_width": 4});
    for op in [
        "hyphenate_word",
        "hyphenation_points",
        "hyphenate_text",
        "wrap_text",
    ] {
        for name in ["left_min", "right_min"] {
            for value in [
                json!("3"),
                json!(-1),
                json!(2.5),
                json!(true),
                json!(1u64 << 32),
            ] {
                let error = run(op, &with(&base, name, value.clone())).unwrap_err();
                assert_eq!(
                    error,
                    format!("expected a 32-bit non-negative integer for '{name}'"),
                    "{op} {value}"
                );
            }
        }
        let error = run(op, &with(&base, "delimiter", json!(45))).unwrap_err();
        assert_eq!(error, "expected a string for 'delimiter'", "{op}");
    }
}

#[test]
fn collation_rejects_invalid_profiles() {
    let text = "\u{0B85}";
    for (op, input, name) in [
        ("compare", json!({"left": text, "right": text}), "profile"),
        ("sort_words", json!({"words": [text]}), "profile"),
        ("sort_key", json!({"text": text}), "profile"),
        ("search_key", json!({"text": text}), "profile"),
        ("folded_search_key", json!({"text": text}), "profile"),
        ("folded_search_key", json!({"text": text}), "fold_profile"),
        (
            "folded_search_key",
            json!({"text": text}),
            "collate_profile",
        ),
    ] {
        let default = run(op, &input).unwrap();
        assert_eq!(default, run(op, &with(&input, name, Value::Null)).unwrap());
        for value in [json!(1), json!(["agara-v1"]), json!({})] {
            let error = run(op, &with(&input, name, value)).unwrap_err();
            assert_eq!(error, format!("expected a string for '{name}'"), "{op}");
        }
        assert!(
            run(op, &with(&input, name, json!("no-such-profile"))).is_err(),
            "{op}"
        );
    }
}
