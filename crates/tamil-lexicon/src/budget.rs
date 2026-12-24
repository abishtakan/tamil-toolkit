//! Work limits for one query.
//!
//! Load-time validation proves that a pack is well formed, not that it is cheap to read: a few
//! kilobytes can still inflate to gigabytes. A search that spends its [`QueryBudget`] stops and
//! says so through a cursor or `truncated`. The entries of one index key cannot be split across
//! pages, so exceeding a [`KeyBudget`] is an error.

/// Index bytes and postings one query may walk.
const QUERY_SCAN_UNITS: u64 = 64 << 20;
/// Bytes one query may decompress.
const QUERY_INFLATE_BYTES: u64 = 512 << 20;
/// Decoded size of the entries one query may read.
const QUERY_DECODE_BYTES: u64 = 64 << 20;
/// Bytes the entries of one index key may decompress.
pub(crate) const KEY_INFLATE_BYTES: u64 = 256 << 20;
/// Decoded size of the entries of one index key. No key in the published packs needs 32 KiB.
pub(crate) const KEY_DECODE_BYTES: u64 = 16 << 20;

const LIMIT_ERROR: &str = "lexicon: entries exceed the decoding limit of one lookup";

/// Work allowed while reading the entries of one index key.
#[derive(Debug)]
pub(crate) struct KeyBudget {
    inflate: u64,
    decode: u64,
}

impl KeyBudget {
    pub(crate) fn new() -> Self {
        Self {
            inflate: KEY_INFLATE_BYTES,
            decode: KEY_DECODE_BYTES,
        }
    }

    pub(crate) fn inflate(&mut self, bytes: u64) -> Result<(), String> {
        self.inflate = self.inflate.checked_sub(bytes).ok_or(LIMIT_ERROR)?;
        Ok(())
    }

    pub(crate) fn decode(&mut self, bytes: u64) -> Result<(), String> {
        self.decode = self.decode.checked_sub(bytes).ok_or(LIMIT_ERROR)?;
        Ok(())
    }

    pub(crate) fn decoded(&self) -> u64 {
        KEY_DECODE_BYTES - self.decode
    }
}

/// Work left for one query.
#[derive(Debug, Clone)]
pub(crate) struct QueryBudget {
    scan: u64,
    inflate: u64,
    decode: u64,
}

impl QueryBudget {
    pub(crate) fn new() -> Self {
        Self {
            scan: QUERY_SCAN_UNITS,
            inflate: QUERY_INFLATE_BYTES,
            decode: QUERY_DECODE_BYTES,
        }
    }

    /// One of `parts` equal shares, so that every pack advances on every page.
    pub(crate) fn share(&self, parts: usize) -> Self {
        let parts = parts.max(1) as u64;
        Self {
            scan: self.scan / parts,
            inflate: self.inflate / parts,
            decode: self.decode / parts,
        }
    }

    /// Returns `false` once the scan limit is reached.
    pub(crate) fn scan(&mut self, units: usize) -> bool {
        self.scan = self.scan.saturating_sub(units as u64);
        self.scan > 0
    }

    pub(crate) fn charge(&mut self, key: &KeyBudget) {
        self.inflate = self.inflate.saturating_sub(KEY_INFLATE_BYTES - key.inflate);
        self.decode = self.decode.saturating_sub(key.decoded());
    }

    pub(crate) fn can_decode(&self) -> bool {
        self.inflate > 0 && self.decode > 0
    }

    pub(crate) fn is_spent(&self) -> bool {
        self.scan == 0 || !self.can_decode()
    }
}

/// Estimates the heap that a JSON value decodes to. An empty object or string takes two or three
/// bytes of text and up to 200 bytes of memory, so the length of the text alone is no bound.
pub(crate) fn json_decode_cost(json: &[u8]) -> u64 {
    json.iter().fold(json.len() as u64, |cost, byte| {
        cost + match byte {
            b'{' => 200,
            b',' | b'[' => 32,
            _ => 0,
        }
    })
}
