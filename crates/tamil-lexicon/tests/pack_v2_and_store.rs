//! Unit and property tests for `tamil-lexicon` (`TMLPACK2`, `PackRegistry`, and `LexiconStore`).
#![forbid(unsafe_code)]

use proptest::prelude::*;
use tamil_lexicon::{
    build_compact_pack, pack_category, CompactEntry, CompactForm, CompactPackInput,
    CompactPackView, CompactRelation, CompactSense, LexiconCategory, LexiconProfile, LexiconStore,
    LookupStatus, PackRegistry, PackTier, PrefixSearchOptions, QueryScope, TierFilter,
    CHECKSUM_OFFSET_V2, HEADER_SIZE_V2,
};

fn sample_open_input() -> CompactPackInput {
    CompactPackInput {
        pack_id: "core_test".to_owned(),
        pack_tier: PackTier::VerifiedOpen,
        rights_status: "CC-BY-SA-4.0".to_owned(),
        license: "CC-BY-SA-4.0".to_owned(),
        dataset_version: "0.2.0".to_owned(),
        description: "Test verified open pack".to_owned(),
        source_ids: vec!["enwiktionary".to_owned()],
        attribution_notice: "CC-BY-SA-4.0 Wiktionary contributors".to_owned(),
        entries: vec![
            CompactEntry {
                entry_id: "open_001".to_owned(),
                headword: "\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}".to_owned(), // தமிழ்
                pos: Some("NOUN".to_owned()),
                forms: vec![],
                senses: vec![CompactSense {
                    gloss_ta: Some(
                        "\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD} \u{0BAE}\u{0BCA}\u{0BB4}\u{0BBF}"
                            .to_owned(),
                    ),
                    gloss_en: Some("Tamil language".to_owned()),
                    ..Default::default()
                }],
                domain: Some("linguistics".to_owned()),
                region: None,
                register: Some("standard".to_owned()),
                origin_language: None,
                pure_tamil_equivalent: None,
                standard_equivalent: None,
                scientific_name: None,
                literary_source: None,
                source_id: "enwiktionary".to_owned(),
                source_locator: "enwiktionary:oldid=1".to_owned(),
                rights_status: "CC-BY-SA-4.0".to_owned(),
                permalink: Some("https://en.wiktionary.org/w/index.php?oldid=1".to_owned()),
                ..Default::default()
            },
            CompactEntry {
                entry_id: "open_002".to_owned(),
                headword: "\u{0BA8}\u{0BA9}\u{0BCD}\u{0BB1}\u{0BBF}".to_owned(), // நன்றி
                pos: Some("NOUN".to_owned()),
                senses: vec![CompactSense {
                    gloss_en: Some("gratitude".to_owned()),
                    ..Default::default()
                }],
                source_id: "enwiktionary".to_owned(),
                source_locator: "enwiktionary:oldid=2".to_owned(),
                rights_status: "CC-BY-SA-4.0".to_owned(),
                ..Default::default()
            },
            CompactEntry {
                entry_id: "open_003".to_owned(),
                headword: "\u{0BA8}\u{0BA9}\u{0BCD}\u{0BB1}\u{0BBF}".to_owned(), // நன்றி (homograph)
                pos: Some("INTJ".to_owned()),
                senses: vec![CompactSense {
                    gloss_en: Some("thank you".to_owned()),
                    ..Default::default()
                }],
                source_id: "enwiktionary".to_owned(),
                source_locator: "enwiktionary:oldid=2".to_owned(),
                rights_status: "CC-BY-SA-4.0".to_owned(),
                ..Default::default()
            },
        ],
        relations: vec![],
        build_folded_index: true,
    }
}

fn sample_local_input() -> CompactPackInput {
    CompactPackInput {
        pack_id: "local_term_test".to_owned(),
        pack_tier: PackTier::LocalHistorical,
        rights_status: "unresolved".to_owned(),
        license: "UNRESOLVED_LOCAL_ONLY".to_owned(),
        dataset_version: "0.2.0".to_owned(),
        description: "Test local terminology pack".to_owned(),
        source_ids: vec!["TVA_KALAICHOL".to_owned()],
        attribution_notice: "Owner-supplied local archive".to_owned(),
        entries: vec![CompactEntry {
            entry_id: "lterm_001".to_owned(),
            headword: "\u{0B85}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}\u{0BB3}\u{0BCD} \u{0B95}\u{0BCB}\u{0B9F}\u{0BC1}".to_owned(), // அக்குள் கோடு
            pos: None,
            forms: vec![CompactForm {
                role: "variant".to_owned(),
                text: "\u{0B85}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}\u{0BB3}\u{0BCD}\u{0B95}\u{0BCB}\u{0B9F}\u{0BC1}".to_owned(), // அக்குள்கோடு
            }],
            senses: vec![CompactSense {
                gloss_en: Some("mid axillary line".to_owned()),
                domain: Some("Anatomy".to_owned()),
                ..Default::default()
            }],
            domain: Some("Anatomy".to_owned()),
            region: None,
            register: None,
            origin_language: None,
            pure_tamil_equivalent: None,
            standard_equivalent: None,
            scientific_name: None,
            literary_source: None,
            source_id: "TVA_KALAICHOL".to_owned(),
            source_locator: "secondary_specialized_technical_terms.csv:1".to_owned(),
            rights_status: "unresolved".to_owned(),
            ..Default::default()
        }],
        relations: vec![CompactRelation {
            source_headword: "\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}".to_owned(),
            target_headword:
                "\u{0B9A}\u{0BC6}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}"
                    .to_owned(),
            relation_code: "RELATED".to_owned(),
            directionality: "symmetric".to_owned(),
            source_id: "primary_relationships.csv".to_owned(),
            source_locator: "primary_relationships.csv:1".to_owned(),
        }],
        build_folded_index: true,
    }
}

#[test]
fn tmlpack2_is_deterministic_and_roundtrips_homographs_variants_folded_and_relations() {
    let bytes_a = build_compact_pack(&sample_open_input()).expect("build open A");
    let bytes_b = build_compact_pack(&sample_open_input()).expect("build open B");
    assert_eq!(bytes_a, bytes_b, "TMLPACK2 build must be byte-identical");

    let local_bytes = build_compact_pack(&sample_local_input()).expect("build local");

    let mut reg = PackRegistry::new();
    let s1 = reg.load_pack_bytes(bytes_a).expect("load open");
    let s2 = reg.load_pack_bytes(local_bytes).expect("load local");
    assert_eq!(s1.pack_tier, PackTier::VerifiedOpen);
    assert_eq!(s2.pack_tier, PackTier::LocalHistorical);
    assert!(s1.has_folded_index);
    assert!(s2.has_relations);

    // Homographs preserved
    let res = reg
        .lookup_compact(
            "\u{0BA8}\u{0BA9}\u{0BCD}\u{0BB1}\u{0BBF}",
            &QueryScope::default(),
        )
        .expect("lookup nanri");
    assert_eq!(res.status, LookupStatus::Matched);
    assert_eq!(res.total_entries, 2);

    // POS filter & LexiconStore::has_word_with_pos
    assert!(reg.has_word_with_pos(
        "\u{0BA8}\u{0BA9}\u{0BCD}\u{0BB1}\u{0BBF}",
        "INTJ",
        &QueryScope::default()
    ));
    assert!(!reg.has_word_with_pos(
        "\u{0BA8}\u{0BA9}\u{0BCD}\u{0BB1}\u{0BBF}",
        "VERB",
        &QueryScope::default()
    ));

    // Variant form lookup (spaceless Sorkuvai variant resolves to canonical TVA entry)
    let var_res = reg
        .lookup_compact(
            "\u{0B85}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}\u{0BB3}\u{0BCD}\u{0B95}\u{0BCB}\u{0B9F}\u{0BC1}",
            &QueryScope::default(),
        )
        .expect("lookup variant");
    assert_eq!(var_res.total_entries, 1);
    assert_eq!(
        var_res.entries[0].entry.headword,
        "\u{0B85}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}\u{0BB3}\u{0BCD} \u{0B95}\u{0BCB}\u{0B9F}\u{0BC1}"
    );

    // Tier isolation: Open-only excludes local_historical pack
    let open_only = QueryScope {
        tier: TierFilter::Open,
        ..Default::default()
    };
    assert!(!reg.contains_word(
        "\u{0B85}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}\u{0BB3}\u{0BCD} \u{0B95}\u{0BCB}\u{0B9F}\u{0BC1}",
        &open_only
    ));
    assert!(reg.contains_word("\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}", &open_only));

    // Mayangoli-folded lookup: "தமில்" (ல instead of ழ) finds "தமிழ்"!
    let folded_scope = QueryScope {
        folded: true,
        ..Default::default()
    };
    let folded_res = reg
        .lookup_compact("\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB2}\u{0BCD}", &folded_scope)
        .expect("folded lookup");
    assert_eq!(folded_res.total_entries, 1);
    assert_eq!(
        folded_res.entries[0].entry.headword,
        "\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}"
    );

    // Prefix search
    let pfx = reg
        .prefix_search(
            "\u{0BA4}\u{0BAE}",
            &PrefixSearchOptions {
                limit: 10,
                after_key: None,
                scope: QueryScope::default(),
            },
        )
        .expect("prefix search");
    assert_eq!(pfx.hits.len(), 1);
    assert_eq!(
        pfx.hits[0].headword,
        "\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}"
    );

    // Longest-prefix stemmer probe (Rank 3-4 primitive)
    let stems = reg
        .longest_prefix_matches(
            "\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}\u{0BA8}\u{0BBE}\u{0B9F}\u{0BC1}",
            &QueryScope::default(),
        )
        .expect("stems");
    assert_eq!(stems, vec!["\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}"]);

    // Bounded Damerau-Levenshtein fuzzy search (Rank 3-4 primitive: தமில் -> தமிழ்)
    let fuzzy = reg
        .fuzzy_search(
            "\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB2}\u{0BCD}",
            1,
            &PrefixSearchOptions::default(),
        )
        .expect("fuzzy search");
    assert!(fuzzy
        .hits
        .iter()
        .any(|h| h.headword == "\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}" && h.distance == 1));

    // Relations lookup
    let rels = reg
        .lookup_relations(
            "\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}",
            &QueryScope::default(),
        )
        .expect("relations");
    assert_eq!(rels.status, LookupStatus::Matched);
    assert_eq!(rels.relations.len(), 1);
    assert_eq!(rels.relations[0].relation_code, "RELATED");

    // Category mapping & category-filtered lookup
    assert_eq!(s1.category, LexiconCategory::Dictionary);
    assert_eq!(s2.category, LexiconCategory::Terminology);
    assert_eq!(pack_category("local_phrases"), LexiconCategory::Phrases);
    assert_eq!(pack_category("regional"), LexiconCategory::Regional);
    assert_eq!(pack_category("names_taxa"), LexiconCategory::NamesTaxa);
    assert_eq!(pack_category("local_literary"), LexiconCategory::Heritage);
    assert_eq!(pack_category("local_relations"), LexiconCategory::Relations);
    assert!(LexiconProfile::OpenLite.includes_pack_stem("core", false));
    assert!(!LexiconProfile::OpenLite.includes_pack_stem("ta_wiktionary", false));
    assert!(LexiconProfile::Open.includes_pack_stem("ta_wiktionary", false));
    assert!(!LexiconProfile::Open.includes_pack_stem("local_core", true));
    assert!(LexiconProfile::Local.includes_pack_stem("local_core", true));
    assert!(LexiconProfile::Full.includes_pack_stem("local_core", true));

    let term_only = QueryScope {
        category: Some(LexiconCategory::Terminology),
        ..Default::default()
    };
    assert!(!reg.contains_word("\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}", &term_only));
    assert!(reg.contains_word(
        "\u{0B85}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}\u{0BB3}\u{0BCD} \u{0B95}\u{0BCB}\u{0B9F}\u{0BC1}",
        &term_only
    ));

    // Unified WordDefinition merges meanings + relations + provenance (including local_relations!)
    let def = reg
        .define(
            "\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}",
            &QueryScope::default(),
        )
        .expect("define tamil");
    assert_eq!(def.status, LookupStatus::Matched);
    assert_eq!(def.headword, "\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}");
    assert!(def.has_verified_open);
    assert!(
        def.has_local_historical,
        "local_relations provenance must be recorded"
    );
    assert_eq!(def.categories, vec![LexiconCategory::Dictionary]);
    assert_eq!(def.meanings_en.len(), 1);
    assert_eq!(def.meanings_en[0].text, "Tamil language");
    assert_eq!(def.meanings_ta.len(), 1);
    assert_eq!(
        def.relations.related,
        vec!["\u{0B9A}\u{0BC6}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}"]
    );
    assert_eq!(def.sources.len(), 2);

    // Category filter on define() must NOT leak relations when category has zero entry matches (H2)
    let def_term_miss = reg
        .define("\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}", &term_only)
        .expect("define tamil in terminology");
    assert_eq!(def_term_miss.status, LookupStatus::NotFound);
    assert_eq!(def_term_miss.entry_count, 0);
    assert!(def_term_miss.relations.related.is_empty());
}

#[test]
fn tmlpack2_rejects_corrupted_bytes_and_bad_checksum() {
    let original = build_compact_pack(&sample_open_input()).expect("build");
    assert!(original.len() > HEADER_SIZE_V2);

    // Corrupt payload byte
    let mut bad_payload = original.clone();
    let last = bad_payload.len() - 1;
    bad_payload[last] ^= 0xFF;
    assert!(CompactPackView::parse(bad_payload).is_err());

    // Corrupt checksum byte
    let mut bad_chk = original.clone();
    bad_chk[CHECKSUM_OFFSET_V2] ^= 0x01;
    assert!(CompactPackView::parse(bad_chk).is_err());

    // Corrupt magic
    let mut bad_magic = original;
    bad_magic[7] = b'9';
    assert!(CompactPackView::parse(bad_magic).is_err());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]
    #[test]
    fn prop_tmlpack2_arbitrary_tamil_headwords_roundtrip_nfc(
        words in prop::collection::vec("[\u{0B85}-\u{0BB9}][\u{0BBE}-\u{0BCD}]{0,2}", 1..12)
    ) {
        let entries: Vec<CompactEntry> = words
            .iter()
            .enumerate()
            .map(|(i, w)| CompactEntry {
                entry_id: format!("p_{i:04}"),
                headword: w.clone(),
                pos: Some("NOUN".to_owned()),
                forms: vec![],
                senses: vec![],
                domain: None,
                region: None,
                register: None,
                origin_language: None,
                pure_tamil_equivalent: None,
                standard_equivalent: None,
                scientific_name: None,
                literary_source: None,
                source_id: "prop".to_owned(),
                source_locator: format!("prop:{i}"),
                rights_status: "CC-BY-SA-4.0".to_owned(),
                ..Default::default()
            })
            .collect();
        let bytes = build_compact_pack(&CompactPackInput {
            pack_id: "prop_pack".to_owned(),
            pack_tier: PackTier::VerifiedOpen,
            rights_status: "CC-BY-SA-4.0".to_owned(),
            license: "CC-BY-SA-4.0".to_owned(),
            dataset_version: "0.2.0".to_owned(),
            description: "prop".to_owned(),
            source_ids: vec!["prop".to_owned()],
            attribution_notice: "prop".to_owned(),
            entries,
            relations: vec![],
            build_folded_index: true,
        }).expect("build prop pack");
        let view = CompactPackView::parse(bytes).expect("parse prop pack");
        for w in &words {
            let nfc = tamil_norm::normalize_nfc(w);
            prop_assert!(view.contains_exact(&nfc));
            let found = view.lookup_exact(w).expect("lookup");
            prop_assert!(!found.is_empty());
        }
    }
}

#[test]
fn definition_relations_respect_pack_scope_and_source() {
    let open = sample_open_input();
    let local = sample_local_input();
    let word = &local.relations[0].source_headword;
    let mut unrelated = sample_local_input();
    unrelated.pack_id = "unrelated".into();
    unrelated.relations[0].source_headword = "\u{0B85}".into();
    unrelated.relations[0].source_locator = "other:1".into();

    let mut registry = PackRegistry::default();
    for pack in [&open, &local, &unrelated] {
        registry
            .load_pack_bytes(build_compact_pack(pack).unwrap())
            .unwrap();
    }
    let scoped = registry
        .define(
            word,
            &QueryScope {
                packs: Some(vec![open.pack_id.clone()]),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(scoped.relations.synonyms.is_empty());
    assert!(!scoped.has_local_historical);

    let combined = registry.define(word, &QueryScope::default()).unwrap();
    assert!(combined.has_local_historical);
    assert!(combined
        .sources
        .iter()
        .any(|source| source.pack_id == local.pack_id
            && source.source_locator == local.relations[0].source_locator));
    assert!(!combined
        .sources
        .iter()
        .any(|source| source.pack_id == unrelated.pack_id));
}

#[test]
fn sparse_filter_reaches_past_old_scan_budget() {
    let mut input = sample_open_input();
    input.build_folded_index = false;
    input.entries = (0..=30_000)
        .map(|i| CompactEntry {
            entry_id: format!("sparse_{i:05}"),
            headword: format!("\u{0B85}{i:05}"),
            domain: (i == 30_000).then(|| "target domain".to_owned()),
            ..Default::default()
        })
        .collect();
    let mut registry = PackRegistry::new();
    registry
        .load_pack_bytes(build_compact_pack(&input).unwrap())
        .unwrap();
    let result = registry
        .prefix_search(
            "\u{0B85}",
            &PrefixSearchOptions {
                limit: 1,
                scope: QueryScope {
                    domain: Some("target domain".into()),
                    ..Default::default()
                },
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(result.hits.len(), 1);
    assert_eq!(result.hits[0].headword, "\u{0B85}30000");
    assert!(!result.has_more);
}

#[test]
fn english_search_pages_in_relevance_order() {
    let mut input = sample_open_input();
    input.entries = ["water bird", "water", "water tank"]
        .into_iter()
        .enumerate()
        .map(|(i, gloss)| CompactEntry {
            entry_id: format!("english_{i}"),
            headword: format!("\u{0B85}{i}"),
            senses: vec![CompactSense {
                gloss_en: Some(gloss.into()),
                ..Default::default()
            }],
            ..Default::default()
        })
        .collect();
    let mut registry = PackRegistry::new();
    registry
        .load_pack_bytes(build_compact_pack(&input).unwrap())
        .unwrap();
    let mut options = PrefixSearchOptions {
        limit: 1,
        ..Default::default()
    };
    let first = registry.search_english("water", &options).unwrap();
    assert_eq!(first.hits[0].headword, "\u{0B85}1");
    assert!(first.has_more);
    options.after_key = first.next_cursor;
    options.limit = 2;
    let next = registry.search_english("water", &options).unwrap();
    let headwords: Vec<_> = next.hits.iter().map(|hit| hit.headword.as_str()).collect();
    assert_eq!(headwords, ["\u{0B85}0", "\u{0B85}2"]);
    assert!(!next.has_more);
    assert!(next.next_cursor.is_none());
}

#[test]
fn prefix_pages_keep_all_headwords_from_shared_variant_keys_and_packs() {
    let alias = |id: &str, headword: &str, variant: &str| CompactEntry {
        entry_id: id.into(),
        headword: headword.into(),
        forms: vec![CompactForm {
            role: "variant".into(),
            text: variant.into(),
        }],
        ..Default::default()
    };
    let mut first = sample_open_input();
    first.entries = vec![
        alias("al_01", "\u{0BB5}", "\u{0B85}1"),
        alias("al_02", "\u{0B95}", "\u{0B85}2"),
    ];
    let mut second = sample_open_input();
    second.pack_id = "second_test".into();
    second.entries = vec![
        alias("al_03", "\u{0BAE}", "\u{0B85}1"),
        alias("al_04", "\u{0BA4}", "\u{0B85}3"),
        alias("al_05", "\u{0BB5}", "\u{0B85}4"),
    ];
    let mut registry = PackRegistry::new();
    for pack in [&first, &second] {
        registry
            .load_pack_bytes(build_compact_pack(pack).unwrap())
            .unwrap();
    }
    for limit in [1, 2, 3] {
        let mut options = PrefixSearchOptions {
            limit,
            ..Default::default()
        };
        let mut results = Vec::new();
        loop {
            let page = registry.prefix_search("\u{0B85}", &options).unwrap();
            assert!(page.hits.len() <= limit);
            results.extend(page.hits.into_iter().map(|hit| hit.headword));
            if !page.has_more {
                break;
            }
            let cursor = page.next_cursor.expect("continuation");
            assert_ne!(Some(&cursor), options.after_key.as_ref());
            options.after_key = Some(cursor);
        }
        assert_eq!(results, ["\u{0BAE}", "\u{0BB5}", "\u{0B95}", "\u{0BA4}"]);
    }
}

#[test]
fn definition_relation_category_is_preserved() {
    let open = sample_open_input();
    let mut local = sample_local_input();
    local.pack_id = "local_relations".into();
    let word = &local.relations[0].source_headword;
    let mut registry = PackRegistry::new();
    for pack in [&open, &local] {
        registry
            .load_pack_bytes(build_compact_pack(pack).unwrap())
            .unwrap();
    }
    let dictionary = registry
        .define(
            word,
            &QueryScope {
                category: Some(LexiconCategory::Dictionary),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(dictionary.status, LookupStatus::Matched);
    assert!(dictionary.relations.related.is_empty());
    assert!(!dictionary.has_local_historical);
    let relations = registry
        .define(
            word,
            &QueryScope {
                category: Some(LexiconCategory::Relations),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(relations.relations.related.len(), 1);
    assert!(relations.has_local_historical);
}

#[test]
fn facet_filters_match_one_sense_with_entry_fallback() {
    let mut input = sample_open_input();
    let word = "\u{0B85}";
    input.entries = vec![CompactEntry {
        entry_id: "facets_01".into(),
        headword: word.into(),
        register: Some("formal".into()),
        senses: vec![
            CompactSense {
                gloss_en: Some("water".into()),
                domain: Some("physics".into()),
                region: Some("TN".into()),
                ..Default::default()
            },
            CompactSense {
                gloss_en: Some("plant".into()),
                domain: Some("botany".into()),
                region: Some("SL".into()),
                ..Default::default()
            },
        ],
        ..Default::default()
    }];
    let mut registry = PackRegistry::new();
    registry
        .load_pack_bytes(build_compact_pack(&input).unwrap())
        .unwrap();
    let mut options = PrefixSearchOptions {
        scope: QueryScope {
            domain: Some("physics".into()),
            region: Some("SL".into()),
            register: Some("formal".into()),
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(
        registry
            .lookup_compact(word, &options.scope)
            .unwrap()
            .status,
        LookupStatus::NotFound
    );
    assert!(registry
        .prefix_search(word, &options)
        .unwrap()
        .hits
        .is_empty());
    assert!(registry
        .search_english("water", &options)
        .unwrap()
        .hits
        .is_empty());
    options.scope.domain = Some("botany".into());
    let botanical = registry.prefix_search(word, &options).unwrap();
    assert_eq!(botanical.hits[0].preview_gloss.as_deref(), Some("plant"));

    options.scope.domain = Some("physics".into());
    options.scope.region = Some("TN".into());
    let definition = registry.define(word, &options.scope).unwrap();
    assert_eq!(
        definition
            .meanings_en
            .iter()
            .map(|meaning| meaning.text.as_str())
            .collect::<Vec<_>>(),
        ["water"]
    );
    assert_eq!(
        registry
            .search_english("water", &options)
            .unwrap()
            .hits
            .len(),
        1
    );
    assert!(registry
        .search_english("plant", &options)
        .unwrap()
        .hits
        .is_empty());
}

#[test]
fn english_fallback_ranks_token_overlap_across_packs() {
    let mut registry = PackRegistry::new();
    for (id, suffix, gloss) in [("core_test", 0, "fish"), ("other", 9, "red bird")] {
        let mut input = sample_open_input();
        input.pack_id = id.into();
        input.entries = vec![CompactEntry {
            entry_id: format!("{id}_01"),
            headword: format!("\u{0B85}{suffix}"),
            senses: vec![CompactSense {
                gloss_en: Some(gloss.into()),
                ..Default::default()
            }],
            ..Default::default()
        }];
        registry
            .load_pack_bytes(build_compact_pack(&input).unwrap())
            .unwrap();
    }
    let mut options = PrefixSearchOptions {
        limit: 1,
        ..Default::default()
    };
    let first = registry.search_english("red bird fish", &options).unwrap();
    assert_eq!(first.hits[0].headword, "\u{0B85}9");
    options.after_key = first.next_cursor;
    let second = registry.search_english("red bird fish", &options).unwrap();
    assert_eq!(second.hits[0].headword, "\u{0B85}0");
    assert!(!second.has_more);
}
