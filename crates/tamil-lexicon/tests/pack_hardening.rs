//! Load-time validation, query limits, and search-completeness regressions.
//!
//! A `.tlpack` is untrusted input: its SHA-256 only detects accidental corruption, so every
//! forged pack below carries a correct checksum.
#![forbid(unsafe_code)]

use std::io::Write;
use std::ops::Range;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tamil_lexicon::{
    build_compact_pack, CompactEntry, CompactForm, CompactPackInput, CompactPackView,
    CompactRelation, CompactSense, LexiconStore, PackRegistry, PackTier, PrefixSearchOptions,
    QueryScope, CHECKSUM_OFFSET_V2, HEADER_SIZE_V2,
};

const TAMIL: &str = "\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}";
const WATER: &str = "\u{0BA8}\u{0BC0}\u{0BB0}\u{0BCD}";
const WATERFALL: &str = "\u{0B85}\u{0BB0}\u{0BC1}\u{0BB5}\u{0BBF}";
const TREE: &str = "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}";
const FLOWER: &str = "\u{0BAE}\u{0BB2}\u{0BB0}\u{0BCD}";

fn entry(id: &str, headword: &str, gloss: &str) -> CompactEntry {
    CompactEntry {
        entry_id: id.to_owned(),
        headword: headword.to_owned(),
        senses: vec![CompactSense {
            gloss_en: Some(gloss.to_owned()),
            ..Default::default()
        }],
        source_id: "s1".to_owned(),
        source_locator: format!("s1:{id}"),
        rights_status: "CC-BY-SA-4.0".to_owned(),
        ..Default::default()
    }
}

fn input(pack_id: &str, entries: Vec<CompactEntry>) -> CompactPackInput {
    CompactPackInput {
        pack_id: pack_id.to_owned(),
        pack_tier: PackTier::VerifiedOpen,
        rights_status: "CC-BY-SA-4.0".to_owned(),
        license: "CC-BY-SA-4.0".to_owned(),
        dataset_version: "0.2.0".to_owned(),
        description: "synthetic".to_owned(),
        source_ids: vec!["s1".to_owned()],
        attribution_notice: "synthetic".to_owned(),
        entries,
        relations: vec![],
        build_folded_index: true,
    }
}

/// One small pack that uses every section: exact, folded, relation, and English indexes.
fn full_pack() -> Vec<u8> {
    let entries = [TAMIL, WATER, WATERFALL, TREE, FLOWER, "H2O"]
        .iter()
        .enumerate()
        .map(|(i, headword)| CompactEntry {
            pos: Some(if i % 2 == 0 { "NOUN" } else { "VERB" }.to_owned()),
            domain: Some("Nature, Chemistry".to_owned()),
            forms: vec![CompactForm {
                role: "variant".to_owned(),
                text: format!("{headword}\u{0B95}"),
            }],
            ..entry(
                &format!("e{i}"),
                headword,
                &format!("water gloss{i} falling"),
            )
        })
        .collect();
    let relation = |source: &str, target: &str| CompactRelation {
        source_headword: source.to_owned(),
        target_headword: target.to_owned(),
        relation_code: "SYNONYM".to_owned(),
        directionality: "symmetric".to_owned(),
        source_id: "s1".to_owned(),
        source_locator: "r".to_owned(),
    };
    build_compact_pack(&CompactPackInput {
        relations: vec![relation(TAMIL, WATER), relation(WATER, TREE)],
        ..input("full", entries)
    })
    .expect("build full pack")
}

fn registry(packs: impl IntoIterator<Item = Vec<u8>>) -> PackRegistry {
    let mut registry = PackRegistry::new();
    for bytes in packs {
        registry.load_pack_bytes(bytes).expect("load pack");
    }
    registry
}

fn options(limit: usize, scope: QueryScope) -> PrefixSearchOptions {
    PrefixSearchOptions {
        limit,
        after_key: None,
        scope,
    }
}

fn truncated(result: &impl serde::Serialize) -> bool {
    serde_json::to_value(result).expect("serialize")["truncated"] == Value::Bool(true)
}

// --- Forging helpers -------------------------------------------------------------------------

fn u64_at(bytes: &[u8], at: usize) -> usize {
    usize::try_from(u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())).unwrap()
}

fn section(pack: &[u8], index: usize) -> Range<usize> {
    let start = u64_at(pack, 48 + index * 16);
    start..start + u64_at(pack, 56 + index * 16)
}

/// Byte ranges of the exact, folded, relation, and English FSTs of a [`full_pack`].
fn fst_ranges(pack: &[u8]) -> [Range<usize>; 4] {
    let framed =
        |start: usize, framing: usize| start + framing..start + framing + u64_at(pack, start);
    [
        section(pack, 0),
        framed(section(pack, 6).start, 24),
        framed(section(pack, 7).start, 32),
        framed(section(pack, 7).end, 24),
    ]
}

fn reseal(pack: &mut [u8]) {
    let mut hasher = Sha256::new();
    hasher.update(&pack[..CHECKSUM_OFFSET_V2]);
    hasher.update(&pack[HEADER_SIZE_V2..]);
    let digest: [u8; 32] = hasher.finalize().into();
    pack[CHECKSUM_OFFSET_V2..HEADER_SIZE_V2].copy_from_slice(&digest);
}

fn put_u32(pack: &mut [u8], at: usize, value: u32) {
    pack[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn le(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn deflate(raw: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(raw).unwrap();
    encoder.finish().unwrap()
}

/// Assembles a checksummed pack from raw sections, with no optional index.
struct RawPack {
    keys: u32,
    fst: Vec<u8>,
    ranges: Vec<u32>,
    postings: Vec<u32>,
    entry_loc: Vec<u32>,
    /// Uncompressed payload blocks.
    blocks: Vec<Vec<u8>>,
}

impl RawPack {
    /// One key, one entry, one block.
    fn single() -> Self {
        let raw = serde_json::to_vec(&entry("e", TAMIL, "Tamil")).unwrap();
        Self {
            keys: 1,
            fst: fst_of(&[TAMIL]),
            ranges: vec![0, 1],
            postings: vec![0],
            entry_loc: vec![0, 0, u32::try_from(raw.len()).unwrap()],
            blocks: vec![raw],
        }
    }

    fn seal(&self) -> Vec<u8> {
        let mut block_index = Vec::new();
        let mut blocks = Vec::new();
        for raw in &self.blocks {
            let compressed = deflate(raw);
            block_index.extend((blocks.len() as u64).to_le_bytes());
            block_index.extend(le(&[compressed.len() as u32, raw.len() as u32]));
            blocks.extend(compressed);
        }
        let entries = self.entry_loc.len() / 3;
        let meta = json!({
            "schema_version": 2, "index_format_version": 2, "pack_id": "forged",
            "pack_tier": "verified_open", "rights_status": "CC-BY-SA-4.0",
            "license": "CC-BY-SA-4.0", "dataset_version": "1", "description": "d",
            "source_ids": [], "attribution_notice": "n", "entry_count": entries,
            "sense_count": 0, "relation_count": 0, "distinct_headwords": 1,
        });
        let sections = [
            self.fst.clone(),
            le(&self.ranges),
            le(&self.postings),
            le(&self.entry_loc),
            block_index,
            blocks,
            Vec::new(),
            Vec::new(),
            serde_json::to_vec(&meta).unwrap(),
        ];
        let mut pack = b"TMLPACK2".to_vec();
        pack.extend(le(&[
            2,
            2,
            1,
            self.keys,
            self.postings.len() as u32,
            entries as u32,
            self.blocks.len() as u32,
            0,
            0,
            0,
        ]));
        let mut offset = HEADER_SIZE_V2 as u64;
        for bytes in &sections {
            pack.extend(offset.to_le_bytes());
            pack.extend((bytes.len() as u64).to_le_bytes());
            offset += bytes.len() as u64;
        }
        pack.extend([0; 32]);
        pack.extend(sections.concat());
        reseal(&mut pack);
        pack
    }
}

fn fst_of(keys: &[&str]) -> Vec<u8> {
    let mut builder = fst::MapBuilder::memory();
    for (ordinal, key) in keys.iter().enumerate() {
        builder.insert(key, ordinal as u64).unwrap();
    }
    builder.into_inner().unwrap()
}

/// An FST whose `layers` two-way branches spell `2^layers` paths. `accepting` paths end in a
/// final state; otherwise every path runs into a dead end. The footer claims one key.
fn branching_fst(layers: usize, accepting: bool) -> Vec<u8> {
    let mut fst = 3u64.to_le_bytes().to_vec();
    fst.extend(0u64.to_le_bytes());
    let mut target = 0usize;
    if !accepting {
        fst.extend([0, 0, 0]);
        target = fst.len() - 1;
    }
    let mut node = |inputs: &[u8], target: usize| {
        let delta = if target == 0 { 0 } else { fst.len() - target };
        for _ in inputs {
            fst.extend((delta as u16).to_le_bytes());
        }
        fst.extend(inputs.iter().rev());
        fst.extend([2 << 4, inputs.len() as u8]);
        fst.len() - 1
    };
    for _ in 0..layers {
        target = node(b"ab", target);
    }
    for byte in "\u{0BA4}".bytes().rev() {
        target = node(&[byte], target);
    }
    fst.extend(1u64.to_le_bytes());
    fst.extend((target as u64).to_le_bytes());
    fst.extend([0; 4]);
    fst
}

// --- Load-time validation --------------------------------------------------------------------

#[test]
fn raw_pack_helper_builds_a_loadable_pack() {
    let registry = registry([RawPack::single().seal()]);
    let found = registry
        .lookup_compact(TAMIL, &QueryScope::default())
        .unwrap();
    assert_eq!(found.total_entries, 1);
}

#[test]
fn load_rejects_every_fst_with_an_out_of_range_root() {
    let good = full_pack();
    for (index, range) in fst_ranges(&good).into_iter().enumerate() {
        let mut pack = good.clone();
        let root = range.end - 12;
        pack[root..root + 8].copy_from_slice(&0x7FFF_FFFFu64.to_le_bytes());
        reseal(&mut pack);
        assert!(CompactPackView::parse(pack).is_err(), "fst {index}");
    }
}

#[test]
fn load_rejects_fst_with_more_paths_than_keys() {
    for accepting in [true, false] {
        let pack = RawPack {
            fst: branching_fst(60, accepting),
            ..RawPack::single()
        };
        assert!(
            CompactPackView::parse(pack.seal()).is_err(),
            "accepting={accepting}"
        );
    }
}

#[test]
fn load_rejects_invalid_posting_tables() {
    for (ranges, postings) in [
        (vec![0, u32::MAX], vec![0]),
        (vec![0, 2], vec![0]),
        (vec![1, 1], vec![0]),
        (vec![0, 0], vec![0]),
        (vec![0, 1], vec![1]),
        (vec![0, 2], vec![0, 0]),
        (vec![0, 1], vec![0, 0]),
    ] {
        let label = format!("{ranges:?} {postings:?}");
        let pack = RawPack {
            ranges,
            postings,
            ..RawPack::single()
        };
        assert!(CompactPackView::parse(pack.seal()).is_err(), "{label}");
    }
}

#[test]
fn load_rejects_overlapping_or_unowned_entry_spans() {
    let len = RawPack::single().entry_loc[2];
    for entry_loc in [
        vec![0, 0, len, 0, 0, len],
        vec![0, 0, len - 1],
        vec![0, 1, len - 1],
        vec![0, 0, len + 1],
        vec![1, 0, len],
        vec![0, 0, 0, 0, 0, len],
    ] {
        let label = format!("{entry_loc:?}");
        let pack = RawPack {
            entry_loc,
            ..RawPack::single()
        };
        assert!(CompactPackView::parse(pack.seal()).is_err(), "{label}");
    }
}

#[test]
fn load_rejects_invalid_relation_spans() {
    let good = full_pack();
    let relations = section(&good, 7).start;
    let loc_table = relations + 32 + u64_at(&good, relations);
    // Point the second key's row at the first key's bytes.
    let mut pack = good.clone();
    pack.copy_within(loc_table..loc_table + 12, loc_table + 12);
    reseal(&mut pack);
    assert!(CompactPackView::parse(pack).is_err());
}

#[test]
fn builder_and_loader_reject_inconsistent_rights() {
    for (tier, rights, license) in [
        (PackTier::VerifiedOpen, "unresolved", "CC-BY-SA-4.0"),
        (PackTier::VerifiedOpen, "", "CC-BY-SA-4.0"),
        (
            PackTier::VerifiedOpen,
            "CC-BY-SA-4.0",
            "UNRESOLVED_LOCAL_ONLY",
        ),
        (PackTier::LocalHistorical, "CC-BY-SA-4.0", "CC-BY-SA-4.0"),
    ] {
        let pack = build_compact_pack(&CompactPackInput {
            pack_tier: tier,
            rights_status: rights.to_owned(),
            license: license.to_owned(),
            ..input("rights", vec![entry("e", TAMIL, "Tamil")])
        });
        assert!(pack.is_err(), "{tier:?} {rights:?} {license:?}");
    }

    // The same contradiction written straight into a pack's metadata (same byte length).
    let mut pack = RawPack::single().seal();
    let needle = br#""rights_status":"CC-BY-SA-4.0""#;
    let at = pack
        .windows(needle.len())
        .position(|window| window == needle)
        .unwrap();
    pack[at..at + needle.len()].copy_from_slice(br#""rights_status":"unresolved"  "#);
    reseal(&mut pack);
    let error = CompactPackView::parse(pack).unwrap_err();
    assert!(error.contains("rights_status"), "{error}");
}

/// Applies one seeded mutation, then restores the checksum so the pack reaches validation.
fn mutate(good: &[u8], random: &mut impl FnMut(usize) -> usize) -> Vec<u8> {
    const VALUES: [u32; 8] = [0, 1, 2, 0xFF, 0x1_0000, 0x7FFF_FFFF, 0xFFFF_FFFE, u32::MAX];
    let mut pack = good.to_vec();
    match random(4) {
        // Any FST byte, including its footer.
        0 => {
            let range = fst_ranges(good)[random(4)].clone();
            for _ in 0..=random(3) {
                pack[range.start + random(range.len())] = random(256) as u8;
            }
        }
        // Any aligned word of the table sections.
        1 => {
            let range = section(good, 1 + random(4));
            let at = range.start + random(range.len() / 4) * 4;
            let value = if random(2) == 0 {
                VALUES[random(VALUES.len())]
            } else {
                random(64) as u32
            };
            put_u32(&mut pack, at, value);
        }
        // Any header word after the magic.
        2 => put_u32(&mut pack, 8 + random(46) * 4, VALUES[random(VALUES.len())]),
        // Any bit of the body.
        _ => {
            let body = HEADER_SIZE_V2 + random(good.len() - HEADER_SIZE_V2);
            pack[body] ^= 1 << random(8);
        }
    }
    reseal(&mut pack);
    pack
}

#[test]
fn mutated_packs_never_panic_or_exhaust_memory() {
    let good = full_pack();
    let mut state = 0x7A11_C0DE_u64;
    let mut random = |bound: usize| {
        // SplitMix64, so failures reproduce from the iteration number.
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        usize::try_from((z ^ (z >> 31)) % bound as u64).unwrap()
    };
    let scoped = |folded: bool, pos: Option<&str>| {
        options(
            20,
            QueryScope {
                folded,
                pos: pos.map(str::to_owned),
                ..Default::default()
            },
        )
    };
    let mut loaded = 0;
    for _ in 0..12_000 {
        let mut registry = PackRegistry::new();
        if registry
            .load_pack_bytes(mutate(&good, &mut random))
            .is_err()
        {
            continue;
        }
        loaded += 1;
        for word in [TAMIL, WATERFALL] {
            for folded in [false, true] {
                let scope = scoped(folded, None).scope;
                registry.contains_word(word, &scope);
                let _ = registry.define(word, &scope);
                let _ = registry.prefix_search("", &scoped(folded, None));
            }
            let _ = registry.prefix_search("\u{0BA4}", &scoped(false, Some("VERB")));
            let _ = registry.fuzzy_search(word, 2, &scoped(false, None));
            let _ = registry.longest_prefix_matches(word, &QueryScope::default());
        }
        let _ = registry.search_english("water", &scoped(false, None));
        let _ = registry.search_english("water fall", &scoped(false, None));
    }
    assert!(
        loaded > 500,
        "only {loaded} mutated packs reached the queries"
    );
}

// --- Query limits ----------------------------------------------------------------------------

/// Costs little to store and a lot to decode.
fn expensive_entry(id: usize, domain: &str) -> CompactEntry {
    CompactEntry {
        entry_id: format!("e{id:04}"),
        headword: format!("\u{0B95}{id:04}"),
        domain: Some(domain.to_owned()),
        senses: vec![CompactSense::default(); 6_000],
        rights_status: "CC-BY-SA-4.0".to_owned(),
        ..Default::default()
    }
}

#[test]
fn lookup_reports_a_key_too_large_to_decode() {
    // Four valid 7 MiB entries under one key, which compress to a few kilobytes each.
    let blocks: Vec<Vec<u8>> = (0..4)
        .map(|i| {
            serde_json::to_vec(&CompactEntry {
                source_locator: "a".repeat(7 << 20),
                ..entry(&format!("e{i}"), TAMIL, "g")
            })
            .unwrap()
        })
        .collect();
    let pack = RawPack {
        ranges: vec![0, 4],
        postings: vec![0, 1, 2, 3],
        entry_loc: blocks
            .iter()
            .enumerate()
            .flat_map(|(i, raw)| [i as u32, 0, raw.len() as u32])
            .collect(),
        blocks,
        ..RawPack::single()
    };
    let registry = registry([pack.seal()]);
    let error = registry
        .lookup_compact(TAMIL, &QueryScope::default())
        .unwrap_err();
    assert!(error.contains("decoding limit"), "{error}");
}

#[test]
fn builder_rejects_an_entry_the_reader_could_not_decode() {
    let oversized = CompactEntry {
        source_locator: "a".repeat(9 << 20),
        ..entry("e", TAMIL, "g")
    };
    assert!(build_compact_pack(&input("big", vec![oversized])).is_err());
}

#[test]
fn sparse_filter_stops_with_a_cursor_that_reaches_every_match() {
    let mut entries: Vec<CompactEntry> = (0..90).map(|id| expensive_entry(id, "common")).collect();
    entries.push(expensive_entry(90, "rare"));
    let registry = registry([build_compact_pack(&input("sparse", entries)).unwrap()]);
    let mut page = options(
        5,
        QueryScope {
            domain: Some("rare".to_owned()),
            ..Default::default()
        },
    );
    let mut pages = 0;
    let mut found = Vec::new();
    loop {
        let result = registry.prefix_search("", &page).unwrap();
        pages += 1;
        found.extend(result.hits.into_iter().map(|hit| hit.headword));
        if !result.has_more {
            break;
        }
        assert!(result.next_cursor > page.after_key, "cursor must advance");
        page.after_key = result.next_cursor;
    }
    assert_eq!(found, ["\u{0B95}0090"]);
    assert!(pages > 1, "one call decoded the whole pack");
}

#[test]
fn long_english_query_is_capped_and_says_so() {
    let registry = registry([full_pack()]);
    let short = registry
        .search_english("water", &PrefixSearchOptions::default())
        .unwrap();
    assert!(!short.hits.is_empty());
    assert!(!truncated(&short));

    let words: Vec<String> = (0..5_000).map(|i| format!("w{i}")).collect();
    let long = registry
        .search_english(
            &format!("water {}", words.join(" ")),
            &PrefixSearchOptions::default(),
        )
        .unwrap();
    assert!(!long.hits.is_empty());
    assert!(truncated(&long));
}

#[test]
fn full_english_candidate_window_says_so() {
    let entries = (0..900)
        .map(|i| entry(&format!("e{i:03}"), &format!("\u{0B95}{i:03}"), "water"))
        .collect();
    let registry = registry([build_compact_pack(&input("window", entries)).unwrap()]);
    let result = registry
        .search_english("water", &PrefixSearchOptions::default())
        .unwrap();
    assert!(truncated(&result));
}

// --- English stopwords -----------------------------------------------------------------------

#[test]
fn stopword_query_never_expands_to_longer_words() {
    let registry = registry([build_compact_pack(&input(
        "stop",
        vec![
            entry("e1", TREE, "thistle"),
            entry("e2", FLOWER, "tomato bean"),
        ],
    ))
    .unwrap()]);
    for query in ["this", "to be", "The", "a"] {
        let result = registry
            .search_english(query, &PrefixSearchOptions::default())
            .unwrap();
        assert!(result.hits.is_empty(), "{query}: {:?}", result.hits);
    }
    // An ordinary word keeps its prefix behaviour, alone or beside a stopword.
    for query in ["thist", "the thist", "t"] {
        let result = registry
            .search_english(query, &PrefixSearchOptions::default())
            .unwrap();
        assert!(!result.hits.is_empty(), "{query}");
    }
}

#[test]
fn gloss_made_only_of_stopwords_is_searchable() {
    let registry = registry([build_compact_pack(&input(
        "stop",
        vec![
            entry("e1", TREE, "thistle"),
            entry("e2", FLOWER, "this"),
            entry("e3", WATER, "to be"),
            entry("e4", TAMIL, "I"),
            entry("e5", WATERFALL, "this flower"),
        ],
    ))
    .unwrap()]);
    for (query, headword) in [("this", FLOWER), ("to be", WATER)] {
        let result = registry
            .search_english(query, &PrefixSearchOptions::default())
            .unwrap();
        let hits: Vec<&str> = result.hits.iter().map(|h| h.headword.as_str()).collect();
        assert_eq!(hits, [headword], "{query}");
    }
    let result = registry
        .search_english("I", &PrefixSearchOptions::default())
        .unwrap();
    assert_eq!(result.hits[0].headword, TAMIL);
}

// --- Fuzzy search ----------------------------------------------------------------------------

#[test]
fn fuzzy_search_filters_before_it_truncates() {
    let verb = CompactEntry {
        pos: Some("VERB".to_owned()),
        ..entry("e3", "\u{0B95}\u{0B9F}\u{0BC8}", "v")
    };
    let noun = |id: &str, headword: &str| CompactEntry {
        pos: Some("NOUN".to_owned()),
        ..entry(id, headword, "n")
    };
    let registry = registry([build_compact_pack(&input(
        "fuzzy",
        vec![
            noun("e1", "\u{0B95}\u{0B9F}\u{0BBE}"),
            noun("e2", "\u{0B95}\u{0B9F}\u{0BC1}"),
            verb,
        ],
    ))
    .unwrap()]);
    for limit in 1..=3 {
        let result = registry
            .fuzzy_search(
                "\u{0B95}\u{0B9F}\u{0BBF}",
                1,
                &options(
                    limit,
                    QueryScope {
                        pos: Some("VERB".to_owned()),
                        ..Default::default()
                    },
                ),
            )
            .unwrap();
        assert_eq!(result.hits.len(), 1, "limit {limit}");
    }
}

#[test]
fn fuzzy_limit_counts_headwords_not_spellings() {
    let variant = CompactEntry {
        forms: vec![CompactForm {
            role: "variant".to_owned(),
            text: "\u{0B95}\u{0B9F}\u{0BBE}".to_owned(),
        }],
        ..entry("e1", "\u{0B95}\u{0B9F}", "a")
    };
    let registry = registry([build_compact_pack(&input(
        "fuzzy",
        vec![variant, entry("e2", "\u{0B95}\u{0B9F}\u{0BC1}", "b")],
    ))
    .unwrap()]);
    let result = registry
        .fuzzy_search("\u{0B95}\u{0B9F}", 1, &options(2, QueryScope::default()))
        .unwrap();
    assert_eq!(result.hits.len(), 2);
}

#[test]
fn fuzzy_search_finds_edits_at_every_position() {
    let registry = registry([build_compact_pack(&input(
        "fuzzy",
        vec![entry("e1", TREE, "tree"), entry("e2", FLOWER, "flower")],
    ))
    .unwrap()]);
    let letters: Vec<char> = TREE.chars().collect();
    let mut typos: Vec<Vec<char>> = Vec::new();
    for at in 0..=letters.len() {
        let mut inserted = letters.clone();
        inserted.insert(at, '\u{0B9F}');
        typos.push(inserted);
        if at < letters.len() {
            let mut substituted = letters.clone();
            substituted[at] = '\u{0B9F}';
            typos.push(substituted);
            let mut deleted = letters.clone();
            deleted.remove(at);
            typos.push(deleted);
        }
        if at + 1 < letters.len() {
            let mut swapped = letters.clone();
            swapped.swap(at, at + 1);
            typos.push(swapped);
        }
    }
    for typo in typos {
        let word: String = typo.into_iter().collect();
        let result = registry
            .fuzzy_search(&word, 1, &PrefixSearchOptions::default())
            .unwrap();
        assert!(
            result.hits.iter().any(|hit| hit.headword == TREE),
            "{}",
            word.escape_unicode()
        );
    }
}

// --- Directory loading -----------------------------------------------------------------------

#[cfg(feature = "std-fs")]
mod directory {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tamil_lexicon_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn pack(id: &str, headword: &str) -> Vec<u8> {
        build_compact_pack(&input(id, vec![entry("e", headword, "g")])).unwrap()
    }

    #[test]
    fn failed_directory_load_mounts_nothing() {
        let dir = temp_dir("atomic");
        std::fs::write(dir.join("a.tlpack"), pack("a", TREE)).unwrap();
        std::fs::write(dir.join("b.tlpack"), b"TMLPACK2 truncated").unwrap();
        let mut registry = registry([pack("kept", TAMIL)]);
        assert!(registry.load_pack_dir(&dir).is_err());
        let ids: Vec<String> = registry
            .list_packs()
            .into_iter()
            .map(|p| p.pack_id)
            .collect();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(ids, ["kept"]);
    }

    #[test]
    fn directory_load_reports_each_mounted_pack_once() {
        let dir = temp_dir("duplicate");
        std::fs::write(dir.join("a.tlpack"), pack("same", TREE)).unwrap();
        std::fs::write(dir.join("b.tlpack"), pack("same", FLOWER)).unwrap();
        let mut registry = PackRegistry::new();
        let loaded = registry.load_pack_dir(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        // The later path wins, as it does for two `load_pack_bytes` calls.
        assert_eq!(loaded, registry.list_packs());
        assert!(registry.contains_word(FLOWER, &QueryScope::default()));
    }
}
