//! Edit-distance search that walks the FST and leaves a branch as soon as no key below it can
//! be close enough, so an edit is found at any position, the first letter included.

use fst::raw::{Fst, Node};

use crate::budget::QueryBudget;

/// Largest supported distance.
pub(crate) const MAX_DISTANCE: u32 = 2;

/// `(distance, key, key ordinal)`.
pub(crate) type FuzzyMatch = (u32, String, u64);

const BAND: usize = 2 * MAX_DISTANCE as usize + 1;

/// One row of the optimal string alignment (restricted Damerau-Levenshtein) table. After `i` key
/// characters, cell `c` holds the distance to the first `i + c - 2` characters of the word.
/// Anything outside this band is further than [`MAX_DISTANCE`].
type Row = [u8; BAND];

struct Frame<'f> {
    node: Node<'f>,
    next_transition: usize,
    ordinal: u64,
    /// Complete characters on the path, and where the next one starts.
    chars: usize,
    char_start: usize,
}

/// Returns every key within `max_distance` of `word`, nearest first and then in key order, and
/// whether the walk finished within `budget`.
pub(crate) fn fuzzy_keys<D: AsRef<[u8]>>(
    fst: &Fst<D>,
    word: &[char],
    max_distance: u32,
    budget: &mut QueryBudget,
) -> (Vec<FuzzyMatch>, bool) {
    // Distances above the limit are all alike.
    let far = max_distance.min(MAX_DISTANCE) as u8 + 1;
    let mut matches = Vec::new();
    let mut complete = true;
    let mut key: Vec<u8> = Vec::new();
    let mut chars: Vec<char> = Vec::new();
    let mut rows = vec![first_row(word.len(), far)];
    let mut stack = vec![Frame {
        node: fst.root(),
        next_transition: 0,
        ordinal: 0,
        chars: 0,
        char_start: 0,
    }];
    while let Some(depth) = stack.len().checked_sub(1) {
        let frame = &mut stack[depth];
        if frame.next_transition == frame.node.len() {
            stack.pop();
            continue;
        }
        if !budget.scan(1) {
            complete = false;
            break;
        }
        let transition = frame.node.transition(frame.next_transition);
        frame.next_transition += 1;
        let mut next = Frame {
            node: fst.node(transition.addr),
            next_transition: 0,
            ordinal: frame.ordinal + transition.out.value(),
            chars: frame.chars,
            char_start: frame.char_start,
        };
        key.truncate(depth);
        key.push(transition.inp);
        match std::str::from_utf8(&key[next.char_start..]) {
            Ok(text) => {
                chars.truncate(next.chars);
                chars.extend(text.chars());
                next.chars = chars.len();
                next.char_start = key.len();
                rows.truncate(next.chars);
                let row = next_row(word, &chars, &rows, far);
                if row.iter().all(|&distance| distance == far) {
                    continue;
                }
                rows.push(row);
                let end = (word.len() + BAND / 2).checked_sub(next.chars);
                let distance = end.and_then(|cell| row.get(cell)).copied().unwrap_or(far);
                if distance < far && next.node.is_final() {
                    if !budget.scan(key.len() + 64) {
                        complete = false;
                        break;
                    }
                    let text = String::from_utf8_lossy(&key).into_owned();
                    matches.push((u32::from(distance), text, next.ordinal));
                }
            }
            // Part of a character so far.
            Err(error) if error.error_len().is_none() => {}
            Err(_) => continue,
        }
        stack.push(next);
    }
    matches.sort();
    (matches, complete)
}

fn first_row(word_len: usize, far: u8) -> Row {
    std::array::from_fn(|cell| match cell.checked_sub(BAND / 2) {
        Some(j) if j <= word_len => far.min(j as u8),
        _ => far,
    })
}

/// Computes the row for `key`, given the rows of all its shorter prefixes.
fn next_row(word: &[char], key: &[char], rows: &[Row], far: u8) -> Row {
    let i = key.len();
    let previous = &rows[i - 1];
    let mut row = [far; BAND];
    for cell in 0..BAND {
        let Some(j) = (i + cell)
            .checked_sub(BAND / 2)
            .filter(|&j| j <= word.len())
        else {
            continue;
        };
        let mut best = far;
        if cell + 1 < BAND {
            best = best.min(previous[cell + 1] + 1);
        }
        if cell > 0 {
            best = best.min(row[cell - 1] + 1);
        }
        if j > 0 {
            best = best.min(previous[cell] + u8::from(word[j - 1] != key[i - 1]));
        }
        if i > 1 && j > 1 && word[j - 1] == key[i - 2] && word[j - 2] == key[i - 1] {
            best = best.min(rows[i - 2][cell] + 1);
        }
        row[cell] = best;
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Textbook optimal string alignment distance, without a band.
    fn distance(a: &[char], b: &[char]) -> u32 {
        let mut table = vec![vec![0u32; b.len() + 1]; a.len() + 1];
        for i in 0..=a.len() {
            for j in 0..=b.len() {
                table[i][j] = if i == 0 || j == 0 {
                    (i + j) as u32
                } else {
                    let mut best = (table[i - 1][j] + 1)
                        .min(table[i][j - 1] + 1)
                        .min(table[i - 1][j - 1] + u32::from(a[i - 1] != b[j - 1]));
                    if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                        best = best.min(table[i - 2][j - 2] + 1);
                    }
                    best
                };
            }
        }
        table[a.len()][b.len()]
    }

    #[test]
    fn walk_finds_exactly_the_keys_within_the_distance() {
        // Scalars of one to four UTF-8 bytes, two of which share their leading bytes.
        let alphabet = ['a', '\u{E9}', '\u{0B95}', '\u{0B99}', '\u{11FC0}'];
        let mut state = 7u64;
        let mut random = |bound: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (state >> 33) as usize % bound
        };
        let mut word = |max_len: usize| -> String {
            (0..=random(max_len))
                .map(|_| alphabet[random(alphabet.len())])
                .collect()
        };
        let keys: BTreeSet<String> = (0..2_000).map(|_| word(7)).collect();
        let fst = Fst::from_iter_map(keys.iter().zip(0u64..)).unwrap();
        for _ in 0..300 {
            let query: Vec<char> = word(8).chars().collect();
            for limit in 1..=MAX_DISTANCE {
                let mut expected: Vec<FuzzyMatch> = keys
                    .iter()
                    .zip(0u64..)
                    .map(|(key, ordinal)| {
                        let chars: Vec<char> = key.chars().collect();
                        (distance(&chars, &query), key.clone(), ordinal)
                    })
                    .filter(|(distance, ..)| *distance <= limit)
                    .collect();
                expected.sort();
                let mut budget = QueryBudget::new();
                assert_eq!(
                    fuzzy_keys(&fst, &query, limit, &mut budget),
                    (expected, true)
                );
            }
        }
    }
}
