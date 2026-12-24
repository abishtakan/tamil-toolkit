//! Structural validation of untrusted index bytes, run once when a pack is loaded.
//!
//! The `fst` crate trusts its input: `Fst::new` reads only the header and footer, `verify` only
//! a CRC, and following a malformed node panics or loops. These checks establish what later
//! queries rely on, using time and memory linear in the bytes they check.

/// Largest payload block, and therefore largest single entry, in a `TMLPACK2` pack.
pub(crate) const MAX_BLOCK_BYTES: usize = 8 << 20;

const FST_VERSION: u64 = 3;
/// First node byte, after the version and type words.
const FST_FIRST_NODE: usize = 16;
/// Key count, root address, and CRC.
const FST_FOOTER: usize = 20;
/// Nodes with more transitions than this carry a 256-byte lookup table.
const FST_INDEX_THRESHOLD: usize = 32;

/// One node, split into the byte ranges that the `fst` crate reads. Transition tables are
/// stored last transition first.
struct FstNode<'a> {
    /// Lowest address used by the node. Its state byte is the highest.
    start: usize,
    is_final: bool,
    transitions: usize,
    /// Empty when the single input is encoded in the state byte.
    inputs: &'a [u8],
    index: Option<&'a [u8]>,
    /// Empty when the single transition targets the node stored directly below.
    deltas: &'a [u8],
    outputs: &'a [u8],
    final_output: &'a [u8],
}

/// Whether the state byte marks a node with one transition, no output, and the node directly
/// below it as target. Long keys consist mostly of these, so they skip the general path.
fn is_link(state: u8) -> bool {
    state & 0xC0 == 0xC0
}

fn read_fst_node(fst: &[u8], address: usize) -> Option<FstNode<'_>> {
    let mut at = address + 1;
    let mut take = |len: usize| {
        let start = at.checked_sub(len).filter(|&s| s >= FST_FIRST_NODE)?;
        let bytes = fst.get(start..at)?;
        at = start;
        Some(bytes)
    };
    let state = take(1)?[0];
    let low_bits = usize::from(state & 0x3F);
    let mut node = FstNode {
        start: 0,
        is_final: false,
        transitions: 1,
        inputs: &[],
        index: None,
        deltas: &[],
        outputs: &[],
        final_output: &[],
    };
    if state & 0x80 != 0 {
        if low_bits == 0 {
            node.inputs = take(1)?;
        }
        if state & 0x40 == 0 {
            let (delta_size, output_size) = pack_sizes(take(1)?[0])?;
            if delta_size == 0 {
                return None;
            }
            node.deltas = take(delta_size)?;
            node.outputs = take(output_size)?;
        }
    } else {
        node.is_final = state & 0x40 != 0;
        node.transitions = match low_bits {
            // A stored count of 1 stands for 256.
            0 => match take(1)?[0] {
                1 => 256,
                count => usize::from(count),
            },
            count => count,
        };
        let (delta_size, output_size) = pack_sizes(take(1)?[0])?;
        if delta_size == 0 && node.transitions > 0 {
            return None;
        }
        if node.transitions > FST_INDEX_THRESHOLD {
            node.index = Some(take(256)?);
        }
        node.inputs = take(node.transitions)?;
        node.deltas = take(node.transitions * delta_size)?;
        node.outputs = take(node.transitions * output_size)?;
        if node.is_final {
            node.final_output = take(output_size)?;
        }
    }
    node.start = at;
    Some(node)
}

/// Splits a pack-sizes byte into `(transition, output)` widths.
fn pack_sizes(byte: u8) -> Option<(usize, usize)> {
    let sizes = (usize::from(byte >> 4), usize::from(byte & 0x0F));
    (sizes.0 <= 8 && sizes.1 <= 8).then_some(sizes)
}

fn uint_le(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .rev()
        .fold(0, |value, byte| (value << 8) | u64::from(*byte))
}

impl FstNode<'_> {
    /// The `i`th value of a table that stores one fixed-width value per transition.
    fn value(&self, table: &[u8], i: usize) -> u64 {
        let width = table.len() / self.transitions;
        let at = (self.transitions - 1 - i) * width;
        uint_le(&table[at..at + width])
    }

    /// Address of the `i`th target, `0` being the shared empty final node.
    fn target(&self, i: usize) -> Option<usize> {
        if self.deltas.is_empty() {
            return Some(self.start - 1);
        }
        match self.value(self.deltas, i) {
            0 => Some(0),
            delta => self.start.checked_sub(usize::try_from(delta).ok()?),
        }
    }

    /// Inputs must ascend, and the lookup table must name exactly those inputs.
    fn inputs_are_consistent(&self) -> bool {
        let input = |i: usize| self.inputs[self.transitions - 1 - i];
        if self.inputs.windows(2).any(|pair| pair[0] <= pair[1]) {
            return false;
        }
        self.index.is_none_or(|index| {
            (0..self.transitions).all(|i| usize::from(index[usize::from(input(i))]) == i)
                && index
                    .iter()
                    .filter(|&&i| usize::from(i) < self.transitions)
                    .count()
                    == self.transitions
        })
    }
}

/// 64 consecutive addresses: which of them are nodes, and how many nodes precede them.
#[derive(Clone, Copy, Default)]
struct AddressWord {
    nodes: u64,
    before: u32,
}

/// Position of a node among all nodes in address order.
fn node_position(words: &[AddressWord], address: usize) -> Option<usize> {
    let word = words.get(address / 64)?;
    let bit = 1u64 << (address % 64);
    (word.nodes & bit != 0)
        .then(|| word.before as usize + (word.nodes & (bit - 1)).count_ones() as usize)
}

/// Checks that `fst` maps exactly `key_count` nonempty keys to their ranks `0..key_count`, and
/// that every read the `fst` crate can make while searching it is in bounds and terminates.
pub(crate) fn check_fst(fst: &[u8], key_count: u32, label: &str) -> Result<(), String> {
    fst_is_ranked_map(fst, key_count)
        .ok_or_else(|| format!("{label}: invalid fst for {key_count} keys"))
}

fn fst_is_ranked_map(fst: &[u8], key_count: u32) -> Option<()> {
    let footer = fst.len().checked_sub(FST_FOOTER)?;
    // Addresses fit the `u32` node counters, and `usize` on 32-bit targets.
    if footer <= FST_FIRST_NODE || u32::try_from(fst.len()).is_err() {
        return None;
    }
    let expected = u64::from(key_count);
    let word = |at: usize| uint_le(&fst[at..at + 8]);
    if word(0) != FST_VERSION || word(8) != 0 || word(footer) != expected {
        return None;
    }
    // The builder writes the root last. A final root would be the empty key, which no entry has
    // and no cursor can name.
    let root = footer - 1;
    if word(footer + 8) != root as u64 || read_fst_node(fst, root)?.is_final {
        return None;
    }

    // Nodes are stored back to back, so walking down from the root visits each byte once.
    let mut words = vec![AddressWord::default(); footer.div_ceil(64)];
    let mut address = root;
    loop {
        words[address / 64].nodes |= 1 << (address % 64);
        let state = fst[address];
        let start = if is_link(state) {
            // The input takes a byte of its own unless the state byte encodes it.
            address - usize::from(state & 0x3F == 0)
        } else {
            read_fst_node(fst, address)?.start
        };
        if start <= FST_FIRST_NODE {
            break;
        }
        address = start - 1;
    }
    let mut node_count = 0u32;
    for word in &mut words {
        word.before = node_count;
        node_count += word.nodes.count_ones();
    }

    // Targets lie below their node, so ascending order knows every target's key count. Counting
    // keys bounds the number of paths; requiring one per node rules out exponential dead ends.
    let mut keys_below: Vec<u32> = Vec::with_capacity(node_count as usize);
    for (index, word) in words.iter().enumerate() {
        let mut left = word.nodes;
        while left != 0 {
            let address = index * 64 + left.trailing_zeros() as usize;
            left &= left - 1;
            if is_link(fst[address]) {
                keys_below.push(*keys_below.last()?);
                continue;
            }
            let node = read_fst_node(fst, address)?;
            if !node.inputs_are_consistent() || uint_le(node.final_output) != 0 {
                return None;
            }
            let mut keys = u64::from(node.is_final);
            for i in 0..node.transitions {
                // A path's outputs add up to its key's rank.
                if node.value(node.outputs, i) != keys {
                    return None;
                }
                keys += match node.target(i)? {
                    0 => 1,
                    // The node directly below, which is the one just counted.
                    target if target + 1 == node.start => u64::from(*keys_below.last()?),
                    target if target < node.start => {
                        u64::from(keys_below[node_position(&words, target)?])
                    }
                    _ => return None,
                };
            }
            if keys > expected || (keys == 0 && !(address == root && key_count == 0)) {
                return None;
            }
            keys_below.push(u32::try_from(keys).ok()?);
        }
    }
    (keys_below.last() == Some(&key_count)).then_some(())
}

fn u32_at(row: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([row[at], row[at + 1], row[at + 2], row[at + 3]])
}

/// Checks an index of FST keys, `(start, count)` ranges, and entry ordinals: ranges divide the
/// postings exactly, and each key names existing entries in strictly ascending order.
pub(crate) fn check_key_index(
    fst: &[u8],
    ranges: &[u8],
    postings: &[u8],
    key_count: u32,
    entry_count: u32,
    label: &str,
) -> Result<(), String> {
    check_fst(fst, key_count, label)?;
    if ranges.len() as u64 != u64::from(key_count) * 8 || postings.len() % 4 != 0 {
        return Err(format!("{label}: posting table length mismatch"));
    }
    let mut ordinals = postings.chunks_exact(4).map(|row| u32_at(row, 0));
    let mut next_start = 0u32;
    for (key, range) in ranges.chunks_exact(8).enumerate() {
        let (start, count) = (u32_at(range, 0), u32_at(range, 4));
        let mut previous = None;
        let valid = start == next_start
            && count > 0
            && (0..count).all(|_| {
                let ordinal = ordinals.next();
                let ascending = ordinal > previous && ordinal < Some(entry_count);
                previous = ordinal;
                ascending
            });
        if !valid {
            return Err(format!("{label}: invalid postings for key {key}"));
        }
        next_start = start
            .checked_add(count)
            .ok_or_else(|| format!("{label}: posting range overflow"))?;
    }
    if ordinals.next().is_some() {
        return Err(format!("{label}: postings without a key"));
    }
    Ok(())
}

/// Checks that compressed blocks fill `blocks_len` in order, and that the `(block, offset, len)`
/// spans divide the decompressed blocks exactly. No two spans can then share a byte.
pub(crate) fn check_block_spans(
    block_index: &[u8],
    blocks_len: usize,
    spans: &[u8],
    label: &str,
) -> Result<(), String> {
    if block_index.len() % 16 != 0 || spans.len() % 12 != 0 {
        return Err(format!("{label}: block table length mismatch"));
    }
    let mut spans = spans.chunks_exact(12).peekable();
    let mut next_offset = 0u64;
    for (number, block) in block_index.chunks_exact(16).enumerate() {
        let (offset, len, raw_len) = (uint_le(&block[..8]), u32_at(block, 8), u32_at(block, 12));
        if offset != next_offset || len == 0 || raw_len as usize > MAX_BLOCK_BYTES {
            return Err(format!("{label}: invalid block {number}"));
        }
        next_offset += u64::from(len);
        let mut filled = 0u32;
        while filled < raw_len {
            let span = spans.next().filter(|span| {
                u32_at(span, 0) as usize == number
                    && u32_at(span, 4) == filled
                    && (1..=raw_len - filled).contains(&u32_at(span, 8))
            });
            let Some(span) = span else {
                return Err(format!("{label}: spans do not divide block {number}"));
            };
            filled += u32_at(span, 8);
        }
        if raw_len == 0 {
            return Err(format!("{label}: empty block {number}"));
        }
    }
    if next_offset != blocks_len as u64 || spans.peek().is_some() {
        return Err(format!("{label}: blocks and spans do not match"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use fst::{IntoStreamer, Map, MapBuilder, Streamer};

    fn ranked_fst<'a>(keys: impl IntoIterator<Item = &'a [u8]>) -> (Vec<u8>, u32) {
        let mut builder = MapBuilder::memory();
        let mut count = 0;
        for key in keys {
            builder.insert(key, u64::from(count)).unwrap();
            count += 1;
        }
        (builder.into_inner().unwrap(), count)
    }

    /// Reads every key and value the way queries do.
    fn assert_ranked(fst: &[u8], key_count: u32) {
        let map = Map::new(fst).unwrap();
        let mut stream = map.into_stream();
        let mut previous: Option<Vec<u8>> = None;
        let mut rank = 0;
        while let Some((key, value)) = stream.next() {
            assert_eq!(value, rank);
            assert!(previous.as_deref() < Some(key));
            previous = Some(key.to_vec());
            rank += 1;
        }
        assert_eq!(rank, u64::from(key_count));
    }

    fn sample_fsts() -> Vec<(Vec<u8>, u32)> {
        let wide: Vec<Vec<u8>> = (0..=255u8)
            .flat_map(|a| [vec![a], vec![a, 0], vec![a, b'x', 7]])
            .collect();
        let shared: Vec<String> = (0..3_000)
            .map(|i| format!("\u{0B95}{i:05}\u{0BC1}\u{0B95}\u{0BB3}\u{0BCD}"))
            .collect();
        vec![
            ranked_fst([]),
            ranked_fst([&b"a"[..]]),
            ranked_fst([&b"a"[..], b"ab", b"b"]),
            ranked_fst(wide.iter().map(Vec::as_slice)),
            ranked_fst(shared.iter().map(String::as_bytes)),
        ]
    }

    #[test]
    fn accepts_what_the_fst_builder_writes() {
        for (fst, count) in sample_fsts() {
            check_fst(&fst, count, "sample").unwrap();
            assert_ranked(&fst, count);
            assert!(check_fst(&fst, count + 1, "sample").is_err());
            assert!(check_fst(&fst[..fst.len() - 1], count, "sample").is_err());
        }
    }

    #[test]
    fn rejects_an_empty_key() {
        for keys in [vec![&b""[..]], vec![&b""[..], b"a"]] {
            let (fst, count) = ranked_fst(keys);
            assert!(check_fst(&fst, count, "sample").is_err());
        }
    }

    #[test]
    fn accepts_only_mutations_that_stay_a_ranked_map() {
        let mut state = 1u64;
        let mut random = |bound: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (state >> 33) as usize % bound
        };
        let mut accepted = 0;
        for (fst, count) in sample_fsts() {
            for _ in 0..4_000 {
                let mut bytes = fst.clone();
                for _ in 0..=random(2) {
                    let at = random(bytes.len());
                    bytes[at] = random(256) as u8;
                }
                if check_fst(&bytes, count, "mutated").is_ok() {
                    accepted += 1;
                    assert_ranked(&bytes, count);
                }
            }
        }
        assert!(accepted > 100, "only {accepted} mutations were accepted");
    }
}
