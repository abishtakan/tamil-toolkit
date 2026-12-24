//! `words_to_number` on hostile and over-long input. Spec: docs/specs/numerals-v0.4.md.
use std::time::{Duration, Instant};
use tamil_numerals::{to_words, words_to_number, Locale};

const LOCALES: [Locale; 2] = [Locale::TN, Locale::SL];
const LIMIT: usize = 512;
const TOO_LONG: &str = "Tamil number words exceed 512 bytes";

/// "two crore lakh crore lakh ...": each repeat used to multiply the parsing time.
fn repeated_place_value(locale: Locale, limit: usize) -> String {
    let place = |value| {
        to_words(value, locale)
            .unwrap()
            .split(' ')
            .nth(1)
            .unwrap()
            .to_owned()
    };
    let mut text = to_words(2, locale).unwrap();
    let unit = format!(" {} {}", place(20_000_001), place(200_001));
    while text.len() + unit.len() <= limit {
        text.push_str(&unit);
    }
    text
}

#[test]
fn repeated_place_values_are_rejected_quickly() {
    for locale in LOCALES {
        let text = repeated_place_value(locale, LIMIT);
        assert!(text.len() > LIMIT - 64);
        let start = Instant::now();
        assert_eq!(
            words_to_number(&text, locale).unwrap_err(),
            "invalid Tamil number words"
        );
        assert!(start.elapsed() < Duration::from_secs(1), "{locale:?}");
    }
}

#[test]
fn text_longer_than_any_number_is_an_explicit_error() {
    let long = repeated_place_value(Locale::TN, 100_000);
    assert_eq!(words_to_number(&long, Locale::TN).unwrap_err(), TOO_LONG);
    assert_eq!(
        words_to_number(&"1".repeat(LIMIT + 1), Locale::TN).unwrap_err(),
        TOO_LONG
    );
    assert_eq!(
        words_to_number(&"1".repeat(LIMIT), Locale::TN).unwrap_err(),
        "invalid Tamil number words"
    );
}

/// The place values are spelled independently, so the longest crore, lakh, thousand, and
/// remainder together give the longest number.
#[test]
fn the_limit_leaves_room_for_the_longest_number() {
    for locale in LOCALES {
        let longest = |unit: i64, count: i64| {
            (0..count)
                .max_by_key(|n| {
                    to_words(1 + 2 * 10_000_000 + n * unit, locale)
                        .unwrap()
                        .len()
                })
                .unwrap()
                * unit
        };
        let crore = (1..100)
            .max_by_key(|n| to_words(n * 10_000_000 + 1, locale).unwrap().len())
            .unwrap()
            * 10_000_000;
        let remainder = (0..1_000)
            .max_by_key(|n| to_words(20_000_000 + n, locale).unwrap().len())
            .unwrap();
        let value = -(crore + longest(100_000, 100) + longest(1_000, 100) + remainder);
        let words = to_words(value, locale).unwrap();
        println!("{locale:?} {value}: {} bytes", words.len());
        assert!(words.len() * 3 / 2 < LIMIT, "{} bytes", words.len());
        assert_eq!(words_to_number(&words, locale), Ok(value));
    }
}
