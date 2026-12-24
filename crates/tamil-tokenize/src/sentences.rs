use unicode_segmentation::UnicodeSegmentation;

use crate::abbreviation;
use crate::span::{Source, SourceSpan};
use crate::tables::{contains, FORMAT, LETTER, MARK, SENTENCE_TAIL, TERMINATOR, WHITESPACE};

/// The UAX #29 sentence classes that can follow a terminator without ending its tail.
#[derive(Clone, Copy, PartialEq)]
enum Tail {
    Close,
    Space,
    /// Extend and Format, which SB5 attaches to the scalar before them.
    Attached,
}

fn tail_class(scalar: char) -> Option<Tail> {
    if !contains(SENTENCE_TAIL, scalar) {
        None
    } else if contains(WHITESPACE, scalar) {
        Some(Tail::Space)
    } else if [MARK, FORMAT, LETTER]
        .iter()
        .any(|ranges| contains(ranges, scalar))
    {
        // LETTER covers the halfwidth voicing marks, which are letters with Extend.
        Some(Tail::Attached)
    } else {
        Some(Tail::Close)
    }
}

/// Offsets where the untailored UAX #29 sentences start.
///
/// The segmentation crate rescans the following text at every Close and Sp scalar after a
/// period (SB8), which is quadratic for a long run. No boundary falls inside a run of one
/// class and its length changes no rule, so the crate sees one scalar for each run.
fn baseline(text: &str) -> Vec<usize> {
    let mut reduced = String::with_capacity(text.len());
    // Reduced offset of each scalar kept after a gap, with the bytes omitted before it.
    let mut gaps = Vec::new();
    let mut omitted = 0;
    let mut in_gap = false;
    let mut run = None;
    for scalar in text.chars() {
        let class = tail_class(scalar);
        if run.is_some() && (class == run || class == Some(Tail::Attached)) {
            omitted += scalar.len_utf8();
            in_gap = true;
            continue;
        }
        if in_gap {
            gaps.push((reduced.len(), omitted));
            in_gap = false;
        }
        run = class.filter(|&class| class != Tail::Attached);
        reduced.push(scalar);
    }
    reduced
        .split_sentence_bound_indices()
        .map(|(offset, _)| {
            let passed = gaps.partition_point(|&(kept, _)| kept <= offset);
            offset + passed.checked_sub(1).map_or(0, |last| gaps[last].1)
        })
        .collect()
}

/// Return abbreviation-aware sentence spans with outer whitespace omitted.
pub fn segment_sentences(text: &str) -> Vec<SourceSpan<'_>> {
    let source = Source::new(text);
    let mut boundaries = source.boundaries(baseline(text).into_iter());
    for matched in abbreviation::find(&source) {
        boundaries[matched.start + 1..matched.end].fill(false);
        if matched.continues_sentence(&source) {
            // The baseline may place the break after closing punctuation and spaces.
            let mut tail = matched.end;
            while source.units.get(tail).is_some_and(|unit| {
                !unit.hard
                    && unit.text.chars().all(|scalar| {
                        contains(SENTENCE_TAIL, scalar) && !contains(TERMINATOR, scalar)
                    })
            }) {
                tail += 1;
            }
            boundaries[matched.end..=tail].fill(false);
        }
    }
    for (i, unit) in source.units.iter().enumerate() {
        if unit.hard {
            boundaries[i + 1] = true;
        }
    }
    let mut result = Vec::new();
    let mut start = 0;
    for (end, _) in boundaries
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, boundary)| **boundary)
    {
        let segment = &source.units[start..end];
        if let Some(first) = segment.iter().position(|unit| !unit.whitespace) {
            let last = segment.iter().rposition(|unit| !unit.whitespace).unwrap();
            result.push(source.span(start + first, start + last + 1));
        }
        start = end;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn upstream(text: &str) -> Vec<usize> {
        text.split_sentence_bound_indices()
            .map(|(offset, _)| offset)
            .collect()
    }

    #[test]
    fn every_tail_scalar_keeps_the_upstream_boundaries() {
        for &[first, last] in SENTENCE_TAIL {
            for scalar in (first..=last).filter_map(char::from_u32) {
                for text in [
                    format!("A.{scalar}{scalar}b"),
                    format!("A.){scalar}{scalar}) B"),
                    format!("A. {scalar}{scalar} b"),
                    format!("A! {scalar}{scalar},)B"),
                    format!("\n{scalar}{scalar}a.{scalar}1"),
                ] {
                    assert_eq!(baseline(&text), upstream(&text), "{text:?}");
                }
            }
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(10_000))]
        #[test]
        fn baseline_matches_upstream(scalars in prop::collection::vec(
            prop_oneof![
                // Every sentence class, weighted towards long terminator tails.
                8 => prop::sample::select(vec![
                    '.', '.', '!', ')', ')', '"', ' ', ' ', '\u{00A0}', '\u{0300}', char::from_u32(0x200D).unwrap(),
                    '\u{2060}', '\u{FF9E}', ',', '1', 'a', 'B', '\u{0B95}', '\u{0BCD}', '\r',
                    '\n', '\u{0085}', '\u{2029}', '\u{1F600}',
                ]),
                1 => any::<char>(),
            ],
            0..64,
        )) {
            let text: String = scalars.into_iter().collect();
            prop_assert_eq!(baseline(&text), upstream(&text));
        }
    }
}
