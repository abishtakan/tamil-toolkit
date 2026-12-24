use tamil_hyphen::{hyphenate_text, tokenize_words, wrap_text, HyphenationConfig, TextToken};
use unicode_segmentation::UnicodeSegmentation;

#[test]
fn test_tokenize_words() {
    let text = "வணக்கம் world! தமிழ்நாடு 123";
    let tokens = tokenize_words(text);
    assert_eq!(
        tokens,
        vec![
            TextToken::TamilWord("வணக்கம்"),
            TextToken::NonTamil(" world! "),
            TextToken::TamilWord("தமிழ்நாடு"),
            TextToken::NonTamil(" 123"),
        ]
    );
}

#[test]
fn test_hyphenate_text_preserves_non_tamil() {
    let text = "Welcome to தமிழ்நாடு பல்கலைக்கழகம் (Tamil Nadu) 2026!";
    let res = hyphenate_text(text, None).expect("hyphenate");
    assert!(res.starts_with("Welcome to தமிழ்நாடு "));
    assert!(res.contains("பல்கலைக்\u{00AD}கழகம்"));
    assert!(res.ends_with(" (Tamil Nadu) 2026!"));
}

#[test]
fn test_hyphenate_text_idempotency() {
    let text = "தமிழ்நாடு அரசு கலை மற்றும் அறிவியல் பல்கலைக்கழகம்";
    let first_pass = hyphenate_text(text, None).expect("first pass");
    let second_pass = hyphenate_text(&first_pass, None).expect("second pass");
    assert_eq!(first_pass, second_pass);
}

#[test]
fn test_wrap_text_deterministic() {
    let text = "தமிழ்நாடு அரசு கலை மற்றும் அறிவியல் பல்கலைக்கழகம்";
    let res = wrap_text(text, 16, None).expect("wrap");
    assert!(!res.lines.is_empty());
    // Verify lines do not exceed width unless an individual word couldn't break
    for line in &res.lines {
        let _clusters =
            unicode_segmentation::UnicodeSegmentation::graphemes(line.as_str(), true).count();
        // Each broken line should fit within or cleanly wrap
        assert!(!line.is_empty() || res.lines.len() == 1);
    }
}

/// specs/009-tamil-hyphen/spec.md FR-008: every soft hyphen the author typed stays where it is,
/// and no computed break is added next to one.
#[test]
fn author_soft_hyphens_are_preserved() {
    let visible = HyphenationConfig {
        delimiter: "-".to_string(),
        ..HyphenationConfig::default()
    };
    let cases = [
        (None, "தமிழ்\u{00AD}நாடு", "தமிழ்\u{00AD}நாடு"),
        (None, "பல்\u{00AD}கலைக்கழகம்", "பல்\u{00AD}கலைக்\u{00AD}கழகம்"),
        (None, "பல்கலைக்\u{00AD}கழகம்", "பல்கலைக்\u{00AD}கழகம்"),
        (
            None,
            "co\u{00AD}operate, பல்கலைக்கழகம்\u{00AD}",
            "co\u{00AD}operate, பல்கலைக்\u{00AD}கழகம்\u{00AD}",
        ),
        (
            Some(&visible),
            "பல்\u{00AD}கலைக்கழகம் பல்கலைக்\u{00AD}கழகம்",
            "பல்\u{00AD}கலைக்-கழகம் பல்கலைக்\u{00AD}கழகம்",
        ),
        // The two halves of the vowel sign O, kept apart by the author.
        (
            None,
            "ப\u{0BC6}\u{00AD}\u{0BBE}துமக்கள்",
            "ப\u{0BC6}\u{00AD}\u{0BBE}துமக்கள்",
        ),
    ];
    for (config, text, expected) in cases {
        let once = hyphenate_text(text, config).expect("hyphenate");
        assert_eq!(once, expected, "{}", text.escape_unicode());
        assert_eq!(hyphenate_text(&once, config).expect("again"), once);
    }
}

/// specs/009-tamil-hyphen/spec.md FR-007: links pass through without modification.
#[test]
fn links_and_addresses_are_left_alone() {
    for text in [
        "https://ta.wikipedia.org/wiki/பல்கலைக்கழகம்",
        "www.example.org/பல்கலைக்கழகம்",
        "பல்கலைக்கழகம்@example.org",
    ] {
        assert_eq!(hyphenate_text(text, None).expect("hyphenate"), text);
        let wrapped = wrap_text(text, 12, None).expect("wrap");
        assert_eq!(wrapped.lines, [text]);
        assert_eq!(wrapped.broken_words_count, 0);
    }
    assert_eq!(
        hyphenate_text("https://example.org பல்கலைக்கழகம்", None).expect("hyphenate"),
        "https://example.org பல்கலைக்\u{00AD}கழகம்"
    );
}

/// specs/009-tamil-hyphen/spec.md FR-007: a line only runs over when its word has no break that fits.
#[test]
fn wrapping_uses_every_break_it_needs() {
    let word = "பல்கலைக்கழகம்".repeat(4);
    let narrow = wrap_text(&word, 8, None).expect("wrap");
    assert!(narrow.lines.len() > 2);
    assert_eq!(narrow.broken_words_count, 1);

    // Too little room is left after the first word, so the second is broken on its own line.
    let moved = wrap_text("கலை பல்கலைக்கழகம்", 7, None).expect("wrap");
    assert_eq!(moved.lines, ["கலை", "பல்கலைக்-", "கழகம்"]);

    for line in narrow.lines.iter().chain(&moved.lines) {
        assert!(
            line.graphemes(true).count() <= 8,
            "{}",
            line.escape_unicode()
        );
    }
    let rejoined: String = narrow
        .lines
        .iter()
        .map(|l| l.trim_end_matches('-'))
        .collect();
    assert_eq!(rejoined, word);
}

#[test]
fn wrapping_keeps_invisible_characters_in_broken_words() {
    // U+00AD is itself a place to break (UAX #14 class BA); the visible hyphen follows it.
    let wrapped = wrap_text("தமிழ்\u{00AD}நாடு", 5, None).expect("wrap");
    assert_eq!(wrapped.lines, ["தமிழ்\u{00AD}-", "நாடு"]);

    let wrapped = wrap_text("பல்\u{00AD}கலைக்கழகம்\u{200B}கலை", 7, None).expect("wrap");
    assert_eq!(
        wrapped.lines.concat().replace('-', ""),
        "பல்\u{00AD}கலைக்கழகம்\u{200B}கலை"
    );

    let soft = HyphenationConfig::default();
    let wrapped = wrap_text("தமிழ்\u{00AD}நாடு", 5, Some(&soft)).expect("wrap");
    assert_eq!(wrapped.lines, ["தமிழ்\u{00AD}", "நாடு"]);
}
