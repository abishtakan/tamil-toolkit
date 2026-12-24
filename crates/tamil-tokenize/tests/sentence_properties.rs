#[path = "support/properties.rs"]
mod properties;

use proptest::prelude::*;
use tamil_tokenize::segment_sentences;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]
    #[test]
    fn sentences_preserve_source_and_respect_hard_breaks(text in properties::documents()) {
        let spans = segment_sentences(&text);
        for span in &spans {
            prop_assert!(!span.text.contains(['\r', '\n', '\u{0085}', '\u{2028}', '\u{2029}']), "span crosses a hard separator");
        }
        properties::verify(&text, spans)?;
    }
}

#[test]
fn long_tails_after_a_period_grow_linearly_with_input() {
    fn quickest(text: &str) -> std::time::Duration {
        (0..5)
            .map(|_| {
                let start = std::time::Instant::now();
                assert_eq!(segment_sentences(text).len(), 1);
                start.elapsed()
            })
            .min()
            .unwrap()
    }

    // Spaces, closing marks, and both kinds with combining marks and format characters.
    for tail in [" ", ")", ")\u{0300}", " \u{2060}"] {
        let case = |repeats| format!("a.{}b", tail.repeat(repeats));
        let base = quickest(&case(1_000));
        let grown = quickest(&case(4_000));
        assert!(
            grown < base * 8,
            "{tail:?}: 4x the input took {grown:?} against {base:?}"
        );
    }
}
