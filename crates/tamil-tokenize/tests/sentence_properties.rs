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

/// Times `work` on an input and on 32 copies of its repeated part. Linear work takes about 32 times as long and
/// quadratic work about 1,000 times, so a limit of 192 leaves a sixfold margin either way. The runs alternate and
/// the quickest of each counts, so a pause on a busy machine cannot decide the result.
fn assert_linear_growth(label: &str, small: &str, large: &str, work: impl Fn(&str)) {
    let time = |text: &str| {
        let start = std::time::Instant::now();
        work(text);
        start.elapsed()
    };
    let (mut base, mut grown) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..5 {
        base = base.min(time(small));
        grown = grown.min(time(large));
    }
    assert!(
        grown < base * 192,
        "{label}: 32x the input took {grown:?} against {base:?}"
    );
}

#[test]
fn long_tails_after_a_period_grow_linearly_with_input() {
    // Spaces, closing marks, and both kinds with combining marks and format characters.
    for tail in [" ", ")", ")\u{0300}", " \u{2060}"] {
        let case = |repeats| format!("a.{}b", tail.repeat(repeats));
        assert_linear_growth(tail, &case(500), &case(16_000), |text| {
            assert_eq!(segment_sentences(text).len(), 1);
        });
    }
}
