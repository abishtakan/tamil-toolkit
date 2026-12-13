#![allow(dead_code)]

use std::collections::BTreeMap;

use serde_json::Value;
use tamil_lexicon::{
    build_compact_pack, CompactEntry, CompactLookupResult, CompactPackInput, CompactPackSummary,
    FuzzySearchResult, LexiconStore, LookupStatus, PackRegistry, PrefixSearchOptions,
    PrefixSearchResult, QueryScope, RelationsResult,
};

/// Load the planned morph golden file at runtime so tests can run while it is being authored.
/// Errors identify the one-based JSONL row, including malformed non-empty lines.
pub fn load_morph_vectors() -> Result<Vec<Value>, String> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/morph_v01.jsonl");
    let raw = std::fs::read_to_string(&path)
        .map_err(|error| format!("failed to read {}: {error}", path.display()))?;
    raw.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, line)| {
            serde_json::from_str(line)
                .map_err(|error| format!("{} row {}: {error}", path.display(), index + 1))
        })
        .collect()
}

/// The fixed synthetic noun pack entries shared by the stem and nominal fixtures.
pub fn synthetic_noun_entries() -> Vec<CompactEntry> {
    [
        "மரம்",
        "ராஜா",
        "கை",
        "பூ",
        "கல்",
        "கூடு",
        "கக்கூசு",
        "தொறவல்",
        "கதிரை",
        "குசினி",
        "கந்தோர்",
    ]
    .into_iter()
    .enumerate()
    .map(|(index, headword)| CompactEntry {
        entry_id: format!("t014_noun_{index}"),
        headword: headword.to_owned(),
        pos: Some("NOUN".to_owned()),
        source_id: "tamil-morph-test-fixture".to_owned(),
        ..CompactEntry::default()
    })
    .collect()
}

/// Synthetic coarse-class verb evidence used by the standalone verbal runner.
/// The entries carry only the class tags present in T011's real pack contract.
pub fn synthetic_verb_entries() -> Vec<CompactEntry> {
    [("மினுக்கு", "3"), ("ஒதுங்கு", "3"), ("சலி", "6"), ("தீர்", "2")]
        .into_iter()
        .enumerate()
        .map(|(index, (headword, verb_class))| CompactEntry {
            entry_id: format!("t022_verb_{index}"),
            headword: headword.to_owned(),
            pos: Some("VERB".to_owned()),
            verb_class: Some(verb_class.to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        })
        .collect()
}

/// Synthetic compound and constituent entries aligned with the T026/T028 pack seam.
pub fn synthetic_compound_entries() -> Vec<CompactEntry> {
    [
        "அகம்",
        "அடி",
        "அதிகாரம்",
        "ஆட்சி",
        "இலை",
        "உறுதி",
        "ஊர்",
        "எருமை",
        "எழுத்து",
        "ஓட்டம்",
        "கண்",
        "கறி",
        "கலம்",
        "கலை",
        "கல்",
        "கள்",
        "கழகம்",
        "காடு",
        "காட்டி",
        "காப்பு",
        "குளம்",
        "கொத்து",
        "சிறுமை",
        "சிலை",
        "செம்மை",
        "செவி",
        "தமிழ்",
        "தாமரை",
        "நகர்",
        "நன்மை",
        "நாடு",
        "நுணுக்கு",
        "நூல்",
        "பல்",
        "பழம்",
        "பூ",
        "பெருமை",
        "பொன்",
        "பொருள்",
        "மரம்",
        "மலர்",
        "வயிறு",
        "வாசனை",
        "வாடை",
        "வாழை",
        "வெறுமை",
        "வேர்",
        "நல்",
        "நெடு",
        "மா",
        "ஊராட்சி",
        "எழுத்துவாசனை",
        "காட்டெருமை",
        "காப்புறுதி",
        "சிற்றூர்",
        "தமிழ்நாடு",
        "நுணுக்குக்காட்டி",
        "நூலகம்",
        "பல்கலைக்கழகம்",
        "பேரூராட்சி",
        "மரக்கறி",
        "மரக்கலம்",
        "மாநகராட்சி",
        "வயிற்றோட்டம்",
        "வாழைப்பழம்",
        "வெற்றிலை",
    ]
    .into_iter()
    .enumerate()
    .map(|(index, headword)| CompactEntry {
        entry_id: format!("t028_compound_{index}"),
        headword: headword.to_owned(),
        pos: Some(
            if ["நல்", "நெடு", "மா"].contains(&headword) {
                "ADJ"
            } else {
                "NOUN"
            }
            .to_owned(),
        ),
        source_id: "tamil-morph-test-fixture".to_owned(),
        ..CompactEntry::default()
    })
    .collect()
}

/// Deterministic test double with exact-query fixtures and optional injected lookup failures.
#[derive(Debug, Default, Clone)]
pub struct MockLexiconStore {
    fixtures: BTreeMap<String, CompactLookupResult>,
    errors: BTreeMap<String, String>,
}

impl MockLexiconStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_fixture(mut self, query: impl Into<String>, result: CompactLookupResult) -> Self {
        self.fixtures.insert(query.into(), result);
        self
    }

    pub fn with_lookup_error(mut self, query: impl Into<String>, error: impl Into<String>) -> Self {
        self.errors.insert(query.into(), error.into());
        self
    }
}

impl LexiconStore for MockLexiconStore {
    fn list_packs(&self) -> Vec<CompactPackSummary> {
        Vec::new()
    }

    fn search_english(
        &self,
        _query: &str,
        _options: &PrefixSearchOptions,
    ) -> Result<PrefixSearchResult, String> {
        Err("unexpected English search in morphology test".to_owned())
    }

    fn contains_word(&self, word: &str, scope: &QueryScope) -> bool {
        self.lookup_compact(word, scope)
            .is_ok_and(|result| result.total_entries > 0)
    }

    fn lookup_compact(
        &self,
        word: &str,
        scope: &QueryScope,
    ) -> Result<CompactLookupResult, String> {
        if scope.folded {
            return Err("MockLexiconStore rejects folded lookup".to_owned());
        }
        if let Some(error) = self.errors.get(word) {
            return Err(error.clone());
        }
        Ok(self
            .fixtures
            .get(word)
            .cloned()
            .unwrap_or_else(|| CompactLookupResult {
                status: LookupStatus::NotFound,
                query: word.to_owned(),
                canonical_query: word.to_owned(),
                folded: false,
                searched_packs: Vec::new(),
                total_entries: 0,
                entries: Vec::new(),
            }))
    }

    fn prefix_search(
        &self,
        _prefix: &str,
        _options: &PrefixSearchOptions,
    ) -> Result<PrefixSearchResult, String> {
        Err("unexpected prefix search in morphology test".to_owned())
    }

    fn lookup_relations(
        &self,
        _word: &str,
        _scope: &QueryScope,
    ) -> Result<RelationsResult, String> {
        Err("unexpected relations lookup in morphology test".to_owned())
    }

    fn fuzzy_search(
        &self,
        _word: &str,
        _max_distance: u32,
        _options: &PrefixSearchOptions,
    ) -> Result<FuzzySearchResult, String> {
        Err("unexpected fuzzy search in morphology test".to_owned())
    }

    fn longest_prefix_matches(
        &self,
        _word: &str,
        _scope: &QueryScope,
    ) -> Result<Vec<String>, String> {
        Err("unexpected longest-prefix lookup in morphology test".to_owned())
    }
}

/// Build a real v2 pack and mount it in a registry. Entries are supplied by the caller;
/// provenance is deliberately synthetic and contains no corpus data.
pub fn synthetic_v2_registry(
    pack_id: &str,
    entries: Vec<CompactEntry>,
) -> Result<PackRegistry, String> {
    let input = CompactPackInput {
        pack_id: pack_id.to_owned(),
        pack_tier: tamil_lexicon::PackTier::VerifiedOpen,
        rights_status: "test-fixture".to_owned(),
        license: "Apache-2.0".to_owned(),
        dataset_version: "test-fixture-1".to_owned(),
        description: "Synthetic tamil-morph test fixture".to_owned(),
        source_ids: vec!["tamil-morph-test-fixture".to_owned()],
        attribution_notice: "Synthetic data supplied by the test".to_owned(),
        entries,
        relations: Vec::new(),
        build_folded_index: false,
    };
    let bytes = build_compact_pack(&input)?;
    let mut registry = PackRegistry::new();
    registry.load_pack_bytes(bytes)?;
    Ok(registry)
}
