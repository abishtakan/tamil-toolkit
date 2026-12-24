//! Hiatus separator (dot 1) between a consonant and a vowel letter.
//! Rule and sources: docs/specs/codec-braille.md.
use proptest::prelude::*;
use tamil_codec::{braille_to_unicode, unicode_to_braille, ErrorPolicy::Strict};
use tamil_core::normalize_nfc;

#[test]
fn consonant_then_vowel_letter_is_written_with_dot_1() {
    for (text, cells) in [
        // NIEPVD Bharati Braille 2.1, Tamil rule 2: dots 13-1-35.
        ("\u{0b95}\u{0b88}", "\u{2805}\u{2801}\u{2814}"),
        // The dependent sign keeps its two-cell form.
        ("\u{0b95}\u{0bc0}", "\u{2805}\u{2814}"),
        (
            "\u{0bae}\u{0b87}\u{0b95}\u{0bbe}",
            "\u{280d}\u{2801}\u{280a}\u{2805}\u{281c}",
        ),
        (
            "\u{0b95}\u{0bcd}\u{0bb7}\u{0b87}",
            "\u{281f}\u{2801}\u{280a}",
        ),
        ("\u{0b95}\u{0b85}", "\u{2805}\u{2801}\u{2801}"),
    ] {
        assert_eq!(unicode_to_braille(text, Strict).as_deref(), Ok(cells));
        assert_eq!(braille_to_unicode(cells, Strict).as_deref(), Ok(text));
    }
}

#[test]
fn dot_1_without_a_following_vowel_is_still_the_letter_a() {
    assert_eq!(
        braille_to_unicode("\u{2805}\u{2801}", Strict).as_deref(),
        Ok("\u{0b95}\u{0b85}")
    );
    assert_eq!(
        braille_to_unicode("\u{2805}\u{2801}\u{2805}", Strict).as_deref(),
        Ok("\u{0b95}\u{0b85}\u{0b95}")
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]
    /// Any Tamil-block text that strict mode accepts must come back unchanged.
    #[test]
    fn accepted_tamil_text_roundtrips(
        text in prop::collection::vec(
            prop::sample::select(
                ('\u{0b82}'..='\u{0bd7}').chain([' ', '\n']).collect::<Vec<char>>(),
            ),
            0..16,
        )
        .prop_map(|chars| chars.into_iter().collect::<String>())
    ) {
        if let Ok(cells) = unicode_to_braille(&text, Strict) {
            prop_assert_eq!(braille_to_unicode(&cells, Strict).unwrap(), normalize_nfc(&text));
        }
    }
}
