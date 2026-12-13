mod support;

use std::collections::BTreeMap;

use proptest::prelude::*;
use serde_json::Value;
use tamil_lexicon::{CompactEntry, CompactForm, PackRegistry};
use tamil_morph::clitic::{
    peel_clitics, peel_clitics_with_options, CliticCandidate, CliticHost, CliticPeelOptions,
    CliticSandhi,
};
use tamil_morph::lexicon_bridge::{
    fallback_verb_classes, lookup_headword, resolve_verb_classes, LexiconBudget,
};
use tamil_morph::{
    AnalyzeResult, CompoundSplitResult, GenerateResult, MorphError, PosTag, StemResult, StemSource,
    VerbClassInfo, MAX_CLITIC_LAYERS, MAX_MORPH_INPUT_BYTES,
};

fn build_t011_pack_registry() -> PackRegistry {
    let entries = vec![
        CompactEntry {
            entry_id: "t011_maram_noun".to_owned(),
            headword: "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}".to_owned(), // மரம்
            pos: Some("NOUN".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
        CompactEntry {
            entry_id: "t011_minukku_verb".to_owned(),
            headword: "\u{0BAE}\u{0BBF}\u{0BA9}\u{0BC1}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}".to_owned(), // மினுக்கு
            pos: Some("VERB".to_owned()),
            verb_class: Some("3".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
        CompactEntry {
            entry_id: "t011_sali_verb".to_owned(),
            headword: "\u{0B9A}\u{0BB2}\u{0BBF}".to_owned(), // சலி
            pos: Some("VERB".to_owned()),
            verb_class: Some("6".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
        // Dual-paradigm verb தீர் attested in pack with only Class 2;
        // Tier 1 curated paradigms (Class 2 + Class 6) must still both survive.
        CompactEntry {
            entry_id: "t011_theer_verb".to_owned(),
            headword: "\u{0BA4}\u{0BC0}\u{0BB0}\u{0BCD}".to_owned(), // தீர்
            pos: Some("VERB".to_owned()),
            verb_class: Some("2".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
    ];
    support::synthetic_v2_registry("morph_t011_pack", entries).unwrap()
}

fn by_id(rows: &[Value]) -> BTreeMap<&str, &Value> {
    rows.iter()
        .map(|row| (row["id"].as_str().expect("row id"), row))
        .collect()
}

fn parse_stem_source(raw: &str) -> StemSource {
    serde_json::from_value(Value::String(raw.to_owned())).expect("valid StemSource")
}

fn find_clitic_candidate<'a>(
    candidates: &'a [CliticCandidate],
    expected_host: &str,
    expected_clitics: &[String],
) -> Option<&'a CliticCandidate> {
    candidates.iter().find(|candidate| {
        candidate.host == expected_host && candidate.clitic_forms() == expected_clitics
    })
}

#[test]
fn t011_projected_clitic_sequences_and_spans_match_golden() {
    let rows = support::load_morph_vectors().unwrap();
    let rows_by_id = by_id(&rows);

    let scoped_clitic_analyze_cases = [
        (
            "morph_clitic_viittilumaa_analyze",
            CliticHost::Noun,
            "\u{0BB5}\u{0BC0}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BBF}\u{0BB2}\u{0BCD}", // வீட்டில்
            None,
        ),
        (
            "morph_clitic_vandaalum_analyze",
            CliticHost::VerbConditional,
            "\u{0BB5}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BB2}\u{0BCD}", // வந்தால்
            None,
        ),
        (
            "morph_clitic_atutaanee_analyze",
            CliticHost::Pronoun,
            "\u{0B85}\u{0BA4}\u{0BC1}", // அது
            None,
        ),
        (
            "morph_pronoun_taanum_analyze",
            CliticHost::Pronoun,
            "\u{0BA4}\u{0BBE}\u{0BA9}\u{0BCD}", // தான்
            None,
        ),
        (
            "morph_clitic_puttakattaittaan_analyze",
            CliticHost::Noun,
            "\u{0BAA}\u{0BC1}\u{0BA4}\u{0BCD}\u{0BA4}\u{0B95}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BC8}", // புத்தகத்தை
            Some("\u{0BA4}\u{0BCD}"),                                                           // த்
        ),
        (
            "morph_clitic_vandaanaam_analyze",
            CliticHost::VerbFinite,
            "\u{0BB5}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BA9}\u{0BCD}", // வந்தான்
            None,
        ),
        (
            "morph_clitic_padikkalaamaa_analyze",
            CliticHost::VerbFinite,
            "\u{0BAA}\u{0B9F}\u{0BBF}\u{0B95}\u{0BCD}\u{0B95}\u{0BB2}\u{0BBE}\u{0BAE}\u{0BCD}", // படிக்கலாம்
            None,
        ),
        (
            "morph_clitic_atumaattumaa_analyze",
            CliticHost::Pronoun,
            "\u{0B85}\u{0BA4}\u{0BC1}", // அது
            None,
        ),
        (
            "morph_clitic_sl_vandeeroo_analyze",
            CliticHost::VerbFinite,
            "\u{0BB5}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC0}\u{0BB0}\u{0BCD}", // வந்தீர்
            None,
        ),
    ];

    for (id, host_cat, expected_host, expected_sandhi) in scoped_clitic_analyze_cases {
        let row = rows_by_id.get(id).unwrap_or_else(|| panic!("missing {id}"));
        let word = row["input"]["word"].as_str().unwrap();
        let analysis = &row["expected"]["analyses"][0];
        let expected_clitics: Vec<String> = analysis["features"]["clitics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();

        let peeled = peel_clitics(word, host_cat).unwrap();
        assert!(!peeled.truncated, "{id} should not truncate");
        let matched = find_clitic_candidate(&peeled.candidates, expected_host, &expected_clitics)
            .unwrap_or_else(|| {
                panic!(
                    "{id}: expected host={expected_host:?} clitics={expected_clitics:?}, got {:?}",
                    peeled.candidates
                )
            });

        assert_eq!(
            matched
                .clitics
                .first()
                .and_then(|c| c.leading_sandhi.as_ref())
                .map(|s| s.form),
            expected_sandhi,
            "{id}: inner sandhi mismatch"
        );

        let expected_clitic_segments: Vec<&Value> = analysis["segments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|seg| seg["slot"] == "clitic")
            .collect();
        assert_eq!(
            matched.clitics.len(),
            expected_clitic_segments.len(),
            "{id}"
        );
        for (actual_seg, exp_seg) in matched.clitics.iter().zip(expected_clitic_segments.iter()) {
            assert_eq!(
                actual_seg.form,
                exp_seg["underlying"].as_str().unwrap(),
                "{id}"
            );
            assert_eq!(actual_seg.tag, exp_seg["gloss"].as_str().unwrap(), "{id}");
            assert_eq!(
                actual_seg.start_byte,
                exp_seg["start_byte"].as_u64().unwrap() as usize,
                "{id} start_byte"
            );
            assert_eq!(
                actual_seg.end_byte,
                exp_seg["end_byte"].as_u64().unwrap() as usize,
                "{id} end_byte"
            );
            assert_eq!(
                actual_seg.start_unit,
                exp_seg["start_unit"].as_u64().unwrap() as usize,
                "{id} start_unit"
            );
            assert_eq!(
                actual_seg.end_unit,
                exp_seg["end_unit"].as_u64().unwrap() as usize,
                "{id} end_unit"
            );
            assert_eq!(
                actual_seg.fused_left,
                exp_seg["fused_left"].as_bool().unwrap(),
                "{id} fused_left"
            );
            assert_eq!(
                actual_seg.fused_right,
                exp_seg["fused_right"].as_bool().unwrap(),
                "{id} fused_right"
            );
        }

        if let Some(sandhi) = matched
            .clitics
            .first()
            .and_then(|c| c.leading_sandhi.as_ref())
        {
            let exp_sandhi = analysis["segments"]
                .as_array()
                .unwrap()
                .iter()
                .find(|seg| seg["slot"] == "sandhi")
                .expect("sandhi segment in golden");
            assert_eq!(
                sandhi.form,
                exp_sandhi["underlying"].as_str().unwrap(),
                "{id}"
            );
            assert_eq!(
                sandhi.start_byte,
                exp_sandhi["start_byte"].as_u64().unwrap() as usize
            );
            assert_eq!(
                sandhi.end_byte,
                exp_sandhi["end_byte"].as_u64().unwrap() as usize
            );
            assert_eq!(
                sandhi.start_unit,
                exp_sandhi["start_unit"].as_u64().unwrap() as usize
            );
            assert_eq!(
                sandhi.end_unit,
                exp_sandhi["end_unit"].as_u64().unwrap() as usize
            );
            assert_eq!(
                sandhi.fused_right,
                exp_sandhi["fused_right"].as_bool().unwrap(),
                "{id} sandhi fused_right"
            );
        }
    }

    // Stem-side clitic projection checks (outer-to-inner stripped prefix of stripped_suffixes).
    let stem_cases = [
        (
            "morph_clitic_viittilumaa_stem",
            CliticHost::Noun,
            "\u{0BB5}\u{0BC0}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BBF}\u{0BB2}\u{0BCD}", // வீட்டில்
            2usize,
        ),
        (
            "morph_clitic_vandaalum_stem",
            CliticHost::VerbConditional,
            "\u{0BB5}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BB2}\u{0BCD}", // வந்தால்
            1usize,
        ),
        (
            "morph_clitic_atutaanee_stem",
            CliticHost::Pronoun,
            "\u{0B85}\u{0BA4}\u{0BC1}", // அது
            2usize,
        ),
        (
            "morph_clitic_marangalilum_stem",
            CliticHost::Noun,
            "\u{0BAE}\u{0BB0}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BBF}\u{0BB2}\u{0BCD}", // மரங்களில்
            1usize,
        ),
    ];

    for (id, host_cat, expected_host, clitic_count) in stem_cases {
        let row = rows_by_id[id];
        let word = row["input"]["word"].as_str().unwrap();
        let expected_stripped: Vec<String> = row["expected"]["stripped_suffixes"]
            .as_array()
            .unwrap()
            .iter()
            .take(clitic_count)
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        let peeled = peel_clitics(word, host_cat).unwrap();
        assert!(
            peeled
                .candidates
                .iter()
                .any(|c| c.host == expected_host && c.stripped_forms() == expected_stripped),
            "{id}: missing projected clitic strip {expected_stripped:?} -> {expected_host}"
        );
    }

    // Bare pronoun தான் must never be peeled as focus clitic -தான்.
    for bare_id in [
        "morph_pronoun_taan_bare_stem",
        "morph_pronoun_taan_bare_analyze",
    ] {
        let word = rows_by_id[bare_id]["input"]["word"].as_str().unwrap();
        let peeled = peel_clitics(word, CliticHost::Pronoun).unwrap();
        assert_eq!(peeled.candidates.len(), 1, "{bare_id}");
        assert_eq!(peeled.candidates[0].host, word);
        assert!(peeled.candidates[0].clitics.is_empty());
    }
}

#[test]
fn t011_class_tiers_and_lexicon_stem_match_golden() {
    let rows = support::load_morph_vectors().unwrap();
    let rows_by_id = by_id(&rows);
    let registry = build_t011_pack_registry();

    // Check lexicon-backed noun attestation for மரங்களிலும் -> மரம்.
    let maram_row = rows_by_id["morph_clitic_marangalilum_stem"];
    let maram_lemma = maram_row["expected"]["lemma"].as_str().unwrap();
    let mut budget = LexiconBudget::default();
    let maram_hit = lookup_headword(
        maram_lemma,
        Some(PosTag::Noun),
        Some(&registry),
        &mut budget,
    );
    assert!(maram_hit.attested);
    assert!(maram_hit.canonical_match);
    assert!(maram_hit.exact_pos_match);
    assert_eq!(
        parse_stem_source(maram_row["expected"]["stem_source"].as_str().unwrap()),
        StemSource::LexiconVerified
    );

    let verb_tier_cases = [
        "morph_clitic_vandaalum_analyze",
        "morph_clitic_vandaanaam_analyze",
        "morph_clitic_padikkalaamaa_analyze",
        "morph_clitic_sl_vandeeroo_analyze",
        "morph_tier1_padittaarkal_analyze",
        "morph_tier1_seitaan_analyze",
        "morph_tier2_coarse_class3_pack",
        "morph_tier2_coarse_class6_pack",
        "morph_tier3_rule_inferred_minukkinaan",
        "morph_tier1_dual_theer_intr",
        "morph_tier1_dual_theer_tr",
        "morph_tier2_dual_theer_tr_pack",
        "morph_tier1_dual_ser_intr",
        "morph_tier1_dual_ser_tr",
        "morph_tier1_dual_ser_ambig_stem",
    ];

    for id in verb_tier_cases {
        let row = rows_by_id.get(id).unwrap_or_else(|| panic!("missing {id}"));
        let use_lexicon = row["input"]["use_lexicon"].as_bool().unwrap_or(false);
        let lexicon: Option<&dyn tamil_lexicon::LexiconStore> =
            if use_lexicon { Some(&registry) } else { None };
        let analyses = row["expected"]["analyses"].as_array().unwrap();
        let lemma = analyses[0]["lemma"].as_str().unwrap();

        let mut local_budget = LexiconBudget::default();
        let resolved = resolve_verb_classes(lemma, lexicon, &mut local_budget);

        let expected_stem_source = parse_stem_source(analyses[0]["stem_source"].as_str().unwrap());
        let expected_vc_source = parse_stem_source(
            analyses[0]["features"]["verb_class_source"]
                .as_str()
                .unwrap(),
        );
        assert_eq!(
            resolved.stem_source, expected_stem_source,
            "{id} stem_source"
        );
        assert_eq!(
            resolved.verb_class_source, expected_vc_source,
            "{id} verb_class_source"
        );

        for analysis in analyses {
            let expected_vc: VerbClassInfo =
                serde_json::from_value(analysis["features"]["verb_class"].clone()).unwrap();
            assert!(
                resolved.classes.contains(&expected_vc),
                "{id}: expected {expected_vc:?} in {:?}",
                resolved.classes
            );
        }
    }

    // Confirm dual-paradigm தீர் preserves BOTH Class 2 and Class 6 even when pack only attests Class 2.
    let mut dual_budget = LexiconBudget::default();
    let theer = resolve_verb_classes(
        "\u{0BA4}\u{0BC0}\u{0BB0}\u{0BCD}", // தீர்
        Some(&registry),
        &mut dual_budget,
    );
    assert_eq!(theer.stem_source, StemSource::LexiconVerified);
    assert_eq!(theer.verb_class_source, StemSource::CuratedVerbTable);
    assert_eq!(theer.classes.len(), 2);
}

#[test]
fn clitic_host_chain_glide_u_restoration_and_limits() {
    // Host matrix: finite verb cannot take -உம்; nonfinite verb cannot take reportative -ஆம்.
    let vandaanum = peel_clitics(
        "\u{0BB5}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BA9}\u{0BC1}\u{0BAE}\u{0BCD}", // வந்தானும்
        CliticHost::VerbFinite,
    )
    .unwrap();
    assert!(
        vandaanum.candidates.iter().all(|c| c.clitics.is_empty()),
        "verb_finite must not peel clitic_um"
    );

    let padikkalaam = peel_clitics(
        "\u{0BAA}\u{0B9F}\u{0BBF}\u{0B95}\u{0BCD}\u{0B95}\u{0BB2}\u{0BBE}\u{0BAE}\u{0BCD}", // படிக்கலாம்
        CliticHost::VerbNonfinite,
    )
    .unwrap();
    assert!(
        !padikkalaam
            .candidates
            .iter()
            .any(|c| c.clitic_forms() == vec!["\u{0B86}\u{0BAE}\u{0BCD}"]),
        "verb_nonfinite must not peel reportative clitic_aam"
    );

    // Invalid chain order (உம் outside ஆ): *அதுஆவும் -> cannot peel ஆ inside உம்.
    let invalid_chain = peel_clitics(
        "\u{0B85}\u{0BA4}\u{0BC1}\u{0BB5}\u{0BBE}\u{0BB5}\u{0BC1}\u{0BAE}\u{0BCD}", // அதுவாவும்
        CliticHost::Pronoun,
    )
    .unwrap();
    assert!(
        !invalid_chain
            .candidates
            .iter()
            .any(|c| c.clitic_forms() == vec!["\u{0B86}", "\u{0B89}\u{0BAE}\u{0BCD}"]),
        "clitic_um must not accept inner clitic_aa"
    );

    // Valid 3-clitic chain: அதுமட்டும்தானே -> அது + ["மட்டும்", "தான்", "ஏ"].
    let three_chain = peel_clitics(
        "\u{0B85}\u{0BA4}\u{0BC1}\u{0BAE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}\u{0BAE}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BA9}\u{0BC7}",
        CliticHost::Pronoun,
    )
    .unwrap();
    assert!(!three_chain.truncated);
    assert!(three_chain.candidates.iter().any(|c| {
        c.host == "\u{0B85}\u{0BA4}\u{0BC1}"
            && c.clitic_forms()
                == vec![
                    "\u{0BAE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}\u{0BAE}\u{0BCD}",
                    "\u{0BA4}\u{0BBE}\u{0BA9}\u{0BCD}",
                    "\u{0B8F}",
                ]
    }));

    // 4-clitic chain hits MAX_CLITIC_LAYERS (3) and surfaces truncated=true.
    let four_chain = peel_clitics(
        "\u{0B85}\u{0BA4}\u{0BC1}\u{0BAE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}\u{0BAE}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BA9}\u{0BC7}\u{0BAF}\u{0BBE}\u{0BAE}\u{0BCD}",
        CliticHost::Pronoun,
    )
    .unwrap();
    assert!(four_chain.truncated);
    assert!(four_chain
        .candidates
        .iter()
        .all(|c| c.clitics.len() <= MAX_CLITIC_LAYERS));

    // Tight state budget triggers truncation cleanly.
    let tight = peel_clitics_with_options(
        "\u{0BB5}\u{0BC0}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BBF}\u{0BB2}\u{0BC1}\u{0BAE}\u{0BBE}", // வீட்டிலுமா
        CliticHost::Noun,
        CliticPeelOptions {
            max_clitics: 3,
            max_states: 1,
            max_candidates: 32,
        },
    )
    .unwrap();
    assert!(tight.truncated);

    // Ambiguity retention & deduplication: சேயா retains both சே (glide ய்) and சேய்,
    // and மலையா retains மலை alongside மலைய்.
    let seeyaa = peel_clitics(
        "\u{0B9A}\u{0BC7}\u{0BAF}\u{0BBE}", // சேயா
        CliticHost::Noun,
    )
    .unwrap();
    assert!(seeyaa
        .candidates
        .iter()
        .any(|c| c.host == "\u{0B9A}\u{0BC7}" && c.clitic_forms() == vec!["\u{0B86}"]));
    assert!(seeyaa
        .candidates
        .iter()
        .any(|c| c.host == "\u{0B9A}\u{0BC7}\u{0BAF}\u{0BCD}"
            && c.clitic_forms() == vec!["\u{0B86}"]));

    let malaiyaa = peel_clitics(
        "\u{0BAE}\u{0BB2}\u{0BC8}\u{0BAF}\u{0BBE}", // மலையா
        CliticHost::Noun,
    )
    .unwrap();
    assert!(malaiyaa
        .candidates
        .iter()
        .any(|c| c.host == "\u{0BAE}\u{0BB2}\u{0BC8}" && c.clitic_forms() == vec!["\u{0B86}"]));
    assert!(malaiyaa
        .candidates
        .iter()
        .any(|c| c.host == "\u{0BAE}\u{0BB2}\u{0BC8}\u{0BAF}\u{0BCD}"
            && c.clitic_forms() == vec!["\u{0B86}"]));
    let unique_hosts: BTreeMap<_, _> = malaiyaa
        .candidates
        .iter()
        .map(|c| ((c.host.clone(), c.clitic_ids()), ()))
        .collect();
    assert_eq!(unique_hosts.len(), malaiyaa.candidates.len());

    // Glide வ் restoration on பூவா and Grantha ராஜாவுமா.
    let poovaa = peel_clitics("\u{0BAA}\u{0BC2}\u{0BB5}\u{0BBE}", CliticHost::Noun).unwrap();
    assert!(poovaa
        .candidates
        .iter()
        .any(|c| c.host == "\u{0BAA}\u{0BC2}" && c.clitic_forms() == vec!["\u{0B86}"]));

    let rajaavumaa = peel_clitics(
        "\u{0BB0}\u{0BBE}\u{0B9C}\u{0BBE}\u{0BB5}\u{0BC1}\u{0BAE}\u{0BBE}", // ராஜாவுமா
        CliticHost::Noun,
    )
    .unwrap();
    assert!(rajaavumaa.candidates.iter().any(|c| {
        c.host == "\u{0BB0}\u{0BBE}\u{0B9C}\u{0BBE}"
            && c.clitic_forms() == vec!["\u{0B89}\u{0BAE}\u{0BCD}", "\u{0B86}"]
    }));

    // Kurriyalugaram உ restoration on செய்தும் and Thanikkuril otru on கண்ணும்.
    let seithum = peel_clitics(
        "\u{0B9A}\u{0BC6}\u{0BAF}\u{0BCD}\u{0BA4}\u{0BC1}\u{0BAE}\u{0BCD}", // செய்தும்
        CliticHost::VerbNonfinite,
    )
    .unwrap();
    assert!(seithum.candidates.iter().any(|c| {
        c.host == "\u{0B9A}\u{0BC6}\u{0BAF}\u{0BCD}\u{0BA4}\u{0BC1}"
            && c.clitic_forms() == vec!["\u{0B89}\u{0BAE}\u{0BCD}"]
    }));

    let kannum = peel_clitics(
        "\u{0B95}\u{0BA3}\u{0BCD}\u{0BA3}\u{0BC1}\u{0BAE}\u{0BCD}", // கண்ணும்
        CliticHost::Noun,
    )
    .unwrap();
    assert!(kannum.candidates.iter().any(|c| {
        c.host == "\u{0B95}\u{0BA3}\u{0BCD}" && c.clitic_forms() == vec!["\u{0B89}\u{0BAE}\u{0BCD}"]
    }));

    // Valimigal sandhi க் before கூட on படிக்கக்கூட.
    let padikkakkuuda = peel_clitics(
        "\u{0BAA}\u{0B9F}\u{0BBF}\u{0B95}\u{0BCD}\u{0B95}\u{0B95}\u{0BCD}\u{0B95}\u{0BC2}\u{0B9F}", // படிக்கக்கூட
        CliticHost::VerbNonfinite,
    )
    .unwrap();
    assert!(padikkakkuuda.candidates.iter().any(|c| {
        c.host == "\u{0BAA}\u{0B9F}\u{0BBF}\u{0B95}\u{0BCD}\u{0B95}"
            && c.clitic_forms() == vec!["\u{0B95}\u{0BC2}\u{0B9F}"]
            && c.clitics[0].leading_sandhi
                == Some(CliticSandhi {
                    form: "\u{0B95}\u{0BCD}",
                    rule_id: "nannool_165_valimigal",
                    start_byte: 18,
                    end_byte: 24,
                    start_unit: 4,
                    end_unit: 5,
                    fused_right: false,
                })
    }));
}

#[test]
fn clitic_safety_joiners_mixed_language_bare_pronoun_nfd_and_length_cap() {
    let rows = support::load_morph_vectors().unwrap();
    let rows_by_id = by_id(&rows);

    // Bare pronouns preserved unpeeled.
    for pronoun in [
        "\u{0BA4}\u{0BBE}\u{0BA9}\u{0BCD}",                         // தான்
        "\u{0BA8}\u{0BBE}\u{0BAE}\u{0BCD}",                         // நாம்
        "\u{0B8E}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BBE}\u{0BAE}\u{0BCD}", // எல்லாம்
    ] {
        let peeled = peel_clitics(pronoun, CliticHost::Pronoun).unwrap();
        assert_eq!(peeled.candidates.len(), 1);
        assert!(peeled.candidates[0].clitics.is_empty());
        assert_eq!(peeled.candidates[0].host, pronoun);
    }

    // ZWJ safety vector from morph_v01.jsonl plus internal ZWJ/ZWNJ barriers.
    let zwj_word = rows_by_id["morph_safety_zwj_passthrough"]["input"]["word"]
        .as_str()
        .unwrap();
    let zwj = char::from_u32(0x200D).unwrap();
    let zwnj = char::from_u32(0x200C).unwrap();
    let internal_zwj =
        format!("\u{0BA4}\u{0BAE}\u{0BBF}\u{0BB4}\u{0BCD}{zwj}\u{0BA4}\u{0BBE}\u{0BA9}\u{0BCD}");
    let internal_zwnj = format!("\u{0B85}\u{0BA4}\u{0BC1}{zwnj}\u{0B8F}");
    for barrier in [zwj_word, internal_zwj.as_str(), internal_zwnj.as_str()] {
        let peeled = peel_clitics(barrier, CliticHost::Noun).unwrap();
        assert_eq!(peeled.candidates.len(), 1);
        assert!(peeled.candidates[0].clitics.is_empty());
        assert_eq!(peeled.candidates[0].host, barrier);
    }

    // Mixed-language and non-Tamil tokens must never strip.
    for mixed in ["book\u{0B89}\u{0BAE}\u{0BCD}", "123\u{0B86}", "hello"] {
        let peeled = peel_clitics(mixed, CliticHost::Noun).unwrap();
        assert_eq!(peeled.candidates.len(), 1);
        assert!(peeled.candidates[0].clitics.is_empty());
        assert_eq!(peeled.candidates[0].host, mixed);
    }

    // NFD safety vector from morph_v01.jsonl normalizes cleanly to NFC without stripping.
    let nfd_row = rows_by_id["morph_safety_nfd_only_unchanged"];
    let nfd_word = nfd_row["input"]["word"].as_str().unwrap();
    let nfc_expected = nfd_row["expected"]["surface"].as_str().unwrap();
    let nfd_peeled = peel_clitics(nfd_word, CliticHost::VerbFinite).unwrap();
    assert_eq!(nfd_peeled.surface, nfc_expected);
    assert_eq!(nfd_peeled.candidates.len(), 1);
    assert!(nfd_peeled.candidates[0].clitics.is_empty());

    // Oversized input returns InputTooLong.
    let too_long = "\u{0B85}".repeat(MAX_MORPH_INPUT_BYTES);
    assert!(matches!(
        peel_clitics(&too_long, CliticHost::Noun),
        Err(MorphError::InputTooLong { .. })
    ));
}

#[test]
fn lexicon_bridge_alias_canonical_pos_folded_false_and_error_fallback() {
    assert_eq!(
        LexiconBudget::new(usize::MAX).remaining(),
        tamil_morph::MAX_LEXICON_LOOKUPS,
    );
    let entries = vec![
        // Variant-only NOUN hit for அமை (headword = அமைதி).
        CompactEntry {
            entry_id: "e1_amaithi_noun".to_owned(),
            headword: "\u{0B85}\u{0BAE}\u{0BC8}\u{0BA4}\u{0BBF}".to_owned(), // அமைதி
            pos: Some("NOUN".to_owned()),
            forms: vec![CompactForm {
                role: "variant".to_owned(),
                text: "\u{0B85}\u{0BAE}\u{0BC8}".to_owned(), // அமை
            }],
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
        // Canonical VERB hit for அமை.
        CompactEntry {
            entry_id: "e2_amai_verb".to_owned(),
            headword: "\u{0B85}\u{0BAE}\u{0BC8}".to_owned(), // அமை
            pos: Some("VERB".to_owned()),
            verb_class: Some("6".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
        // Variant VERB hit for கூறு (headword = கூறு_பழைய, class 6).
        CompactEntry {
            entry_id: "e3_kooru_variant_verb".to_owned(),
            headword: "\u{0B95}\u{0BC2}\u{0BB1}\u{0BC1}_\u{0BAA}\u{0BB4}\u{0BC8}\u{0BAF}".to_owned(),
            pos: Some("VERB".to_owned()),
            verb_class: Some("6".to_owned()),
            forms: vec![CompactForm {
                role: "variant".to_owned(),
                text: "\u{0B95}\u{0BC2}\u{0BB1}\u{0BC1}".to_owned(), // கூறு
            }],
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
        // Canonical VERB hit for கூறு (class 3).
        CompactEntry {
            entry_id: "e4_kooru_canonical_verb".to_owned(),
            headword: "\u{0B95}\u{0BC2}\u{0BB1}\u{0BC1}".to_owned(), // கூறு
            pos: Some("VERB".to_owned()),
            verb_class: Some("3".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
        // Variant-only NOUN hit for பொருள்.
        CompactEntry {
            entry_id: "e5_porul_variant_noun".to_owned(),
            headword: "\u{0BAA}\u{0BCA}\u{0BB0}\u{0BC1}\u{0BB3}\u{0BCD}_\u{0BAE}\u{0BBE}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}".to_owned(),
            pos: Some("NOUN".to_owned()),
            forms: vec![CompactForm {
                role: "variant".to_owned(),
                text: "\u{0BAA}\u{0BCA}\u{0BB0}\u{0BC1}\u{0BB3}\u{0BCD}".to_owned(), // பொருள்
            }],
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
        // Multiple distinct coarse classes (2 and 6) on non-curated பலபடி.
        CompactEntry {
            entry_id: "e6_palapadi_c2".to_owned(),
            headword: "\u{0BAA}\u{0BB2}\u{0BAA}\u{0B9F}\u{0BBF}".to_owned(), // பலபடி
            pos: Some("VERB".to_owned()),
            verb_class: Some("2".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
        CompactEntry {
            entry_id: "e7_palapadi_c6".to_owned(),
            headword: "\u{0BAA}\u{0BB2}\u{0BAA}\u{0B9F}\u{0BBF}".to_owned(), // பலபடி
            pos: Some("VERB".to_owned()),
            verb_class: Some("6".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
        // Attested VERB without verb_class -> honest RuleInferred class provenance.
        CompactEntry {
            entry_id: "e8_puthuvinai_no_vc".to_owned(),
            headword: "\u{0BAA}\u{0BC1}\u{0BA4}\u{0BC1}\u{0BB5}\u{0BBF}\u{0BA9}\u{0BC8}".to_owned(), // புதுவினை
            pos: Some("VERB".to_owned()),
            verb_class: None,
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
        // Mayangoli contrast: அறை exists, அரை must NOT match under folded=false.
        CompactEntry {
            entry_id: "e9_arai_noun".to_owned(),
            headword: "\u{0B85}\u{0BB1}\u{0BC8}".to_owned(), // அறை
            pos: Some("NOUN".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        },
    ];
    let registry = support::synthetic_v2_registry("morph_bridge_cases", entries).unwrap();
    let mut budget = LexiconBudget::default();

    // POS filtering selects canonical VERB over variant NOUN.
    let amai_verb = lookup_headword(
        "\u{0B85}\u{0BAE}\u{0BC8}",
        Some(PosTag::Verb),
        Some(&registry),
        &mut budget,
    );
    assert!(amai_verb.attested);
    assert!(amai_verb.canonical_match);
    assert_eq!(amai_verb.coarse_verb_classes.len(), 1);
    assert_eq!(amai_verb.coarse_verb_classes[0].graul_class, 6);
    assert_eq!(amai_verb.coarse_verb_classes[0].sub_class, None);
    assert_eq!(amai_verb.coarse_verb_classes[0].madras_class, None);

    // POS filtering for NOUN returns the variant NOUN hit.
    let amai_noun = lookup_headword(
        "\u{0B85}\u{0BAE}\u{0BC8}",
        Some(PosTag::Noun),
        Some(&registry),
        &mut budget,
    );
    assert!(amai_noun.attested);
    assert!(!amai_noun.canonical_match);
    assert_eq!(
        amai_noun.matched_headword.as_deref(),
        Some("\u{0B85}\u{0BAE}\u{0BC8}\u{0BA4}\u{0BBF}")
    );

    // Canonical VERB hit beats variant VERB hit within VERB POS.
    let kooru = lookup_headword(
        "\u{0B95}\u{0BC2}\u{0BB1}\u{0BC1}",
        Some(PosTag::Verb),
        Some(&registry),
        &mut budget,
    );
    assert!(kooru.attested);
    assert!(kooru.canonical_match);
    assert_eq!(kooru.coarse_verb_classes.len(), 1);
    assert_eq!(kooru.coarse_verb_classes[0].graul_class, 3);
    assert_eq!(kooru.coarse_verb_classes[0].sub_class, None);

    // Variant-only NOUN hit succeeds for NOUN and misses for VERB.
    let porul_noun = lookup_headword(
        "\u{0BAA}\u{0BCA}\u{0BB0}\u{0BC1}\u{0BB3}\u{0BCD}",
        Some(PosTag::Noun),
        Some(&registry),
        &mut budget,
    );
    assert!(porul_noun.attested);
    assert!(!porul_noun.canonical_match);
    let porul_verb = lookup_headword(
        "\u{0BAA}\u{0BCA}\u{0BB0}\u{0BC1}\u{0BB3}\u{0BCD}",
        Some(PosTag::Verb),
        Some(&registry),
        &mut budget,
    );
    assert!(!porul_verb.attested);

    // Multiple distinct coarse families collected with no invented subclass.
    let palapadi = resolve_verb_classes(
        "\u{0BAA}\u{0BB2}\u{0BAA}\u{0B9F}\u{0BBF}",
        Some(&registry),
        &mut budget,
    );
    assert_eq!(palapadi.stem_source, StemSource::LexiconVerified);
    assert_eq!(palapadi.verb_class_source, StemSource::LexiconVerified);
    assert_eq!(
        palapadi.classes,
        vec![
            VerbClassInfo {
                graul_class: 2,
                sub_class: None,
                madras_class: None,
                irregular: false,
            },
            VerbClassInfo {
                graul_class: 6,
                sub_class: None,
                madras_class: None,
                irregular: false,
            },
        ]
    );

    // Attested VERB without verb_class keeps LexiconVerified stem + honest RuleInferred classes.
    let puthuvinai = resolve_verb_classes(
        "\u{0BAA}\u{0BC1}\u{0BA4}\u{0BC1}\u{0BB5}\u{0BBF}\u{0BA9}\u{0BC8}",
        Some(&registry),
        &mut budget,
    );
    assert_eq!(puthuvinai.stem_source, StemSource::LexiconVerified);
    assert_eq!(puthuvinai.verb_class_source, StemSource::RuleInferred);
    assert_eq!(
        puthuvinai.classes,
        fallback_verb_classes("\u{0BAA}\u{0BC1}\u{0BA4}\u{0BC1}\u{0BB5}\u{0BBF}\u{0BA9}\u{0BC8}")
    );

    // folded=false never folds Mayangoli அரை into அறை.
    let mayangoli = lookup_headword(
        "\u{0B85}\u{0BB0}\u{0BC8}", // அரை
        Some(PosTag::Noun),
        Some(&registry),
        &mut budget,
    );
    assert!(!mayangoli.attested);

    // MockLexiconStore error injection degrades gracefully for both Tier 1 and Tier 3.
    let mock_err = support::MockLexiconStore::new()
        .with_lookup_error("\u{0BAA}\u{0B9F}\u{0BBF}", "injected I/O failure")
        .with_lookup_error(
            "\u{0BAE}\u{0BBF}\u{0BA9}\u{0BC1}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
            "injected timeout",
        );

    let err_headword = lookup_headword(
        "\u{0BAA}\u{0B9F}\u{0BBF}",
        Some(PosTag::Verb),
        Some(&mock_err),
        &mut budget,
    );
    assert!(!err_headword.attested);
    assert!(err_headword.had_error);

    let err_tier1 = resolve_verb_classes("\u{0BAA}\u{0B9F}\u{0BBF}", Some(&mock_err), &mut budget);
    assert!(err_tier1.had_error);
    assert_eq!(err_tier1.stem_source, StemSource::CuratedVerbTable);
    assert_eq!(err_tier1.verb_class_source, StemSource::CuratedVerbTable);
    assert_eq!(err_tier1.classes[0].graul_class, 6);

    let err_tier3 = resolve_verb_classes(
        "\u{0BAE}\u{0BBF}\u{0BA9}\u{0BC1}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
        Some(&mock_err),
        &mut budget,
    );
    assert!(err_tier3.had_error);
    assert_eq!(err_tier3.stem_source, StemSource::RuleInferred);
    assert_eq!(err_tier3.verb_class_source, StemSource::RuleInferred);
    assert_eq!(err_tier3.classes[0].graul_class, 3);

    // Lookup budget enforcement caps queries and marks truncated.
    let mut tight_budget = LexiconBudget::new(1);
    let first = lookup_headword(
        "\u{0B85}\u{0BAE}\u{0BC8}",
        Some(PosTag::Verb),
        Some(&registry),
        &mut tight_budget,
    );
    assert!(first.attested);
    assert!(!first.truncated);
    assert_eq!(tight_budget.used(), 1);
    assert_eq!(tight_budget.remaining(), 0);

    let second = lookup_headword(
        "\u{0B95}\u{0BC2}\u{0BB1}\u{0BC1}",
        Some(PosTag::Verb),
        Some(&registry),
        &mut tight_budget,
    );
    assert!(!second.attested);
    assert!(second.truncated);
    assert!(tight_budget.is_truncated());
}

#[test]
fn clitic_leading_sandhi_glide_chained_coda_u_restoration_and_invalid_codas() {
    // Standalone glide (ய் and வ்) carries per-clitic leading_sandhi with exact NFC span and right fusion.
    let seeyaa = peel_clitics("\u{0B9A}\u{0BC7}\u{0BAF}\u{0BBE}", CliticHost::Noun).unwrap();
    let seeyaa_glide = find_clitic_candidate(
        &seeyaa.candidates,
        "\u{0B9A}\u{0BC7}",
        &["\u{0B86}".to_owned()],
    )
    .expect("சே + ஆ glide candidate");
    assert_eq!(seeyaa_glide.host_end_byte, 6);
    assert_eq!(seeyaa_glide.host_end_unit, 1);
    assert!(!seeyaa_glide.host_fused_right);
    assert_eq!(seeyaa_glide.clitics[0].start_byte, 6);
    assert_eq!(seeyaa_glide.clitics[0].end_byte, 12);
    assert_eq!(seeyaa_glide.clitics[0].start_unit, 1);
    assert_eq!(seeyaa_glide.clitics[0].end_unit, 2);
    assert!(seeyaa_glide.clitics[0].fused_left);
    assert!(!seeyaa_glide.clitics[0].fused_right);
    assert_eq!(
        seeyaa_glide.clitics[0].leading_sandhi,
        Some(CliticSandhi {
            form: "\u{0BAF}\u{0BCD}",
            rule_id: "nannool_162_udambadumei_y",
            start_byte: 6,
            end_byte: 12,
            start_unit: 1,
            end_unit: 2,
            fused_right: true,
        })
    );

    let poovaa = peel_clitics("\u{0BAA}\u{0BC2}\u{0BB5}\u{0BBE}", CliticHost::Noun).unwrap();
    let poovaa_glide = find_clitic_candidate(
        &poovaa.candidates,
        "\u{0BAA}\u{0BC2}",
        &["\u{0B86}".to_owned()],
    )
    .expect("பூ + ஆ glide candidate");
    assert_eq!(poovaa_glide.host_end_byte, 6);
    assert_eq!(poovaa_glide.host_end_unit, 1);
    assert!(!poovaa_glide.host_fused_right);
    assert_eq!(
        poovaa_glide.clitics[0].leading_sandhi,
        Some(CliticSandhi {
            form: "\u{0BB5}\u{0BCD}",
            rule_id: "nannool_162_udambadumei_v",
            start_byte: 6,
            end_byte: 12,
            start_unit: 1,
            end_unit: 2,
            fused_right: true,
        })
    );

    // Chained glides: பூவேயாம் = பூ + வ் + ஏ + ய் + ஆம், and தீயோவாம் = தீ + ய் + ஓ + வ் + ஆம்.
    let pooveeyaam = peel_clitics(
        "\u{0BAA}\u{0BC2}\u{0BB5}\u{0BC7}\u{0BAF}\u{0BBE}\u{0BAE}\u{0BCD}", // பூவேயாம்
        CliticHost::Noun,
    )
    .unwrap();
    let pooveeyaam_cand = find_clitic_candidate(
        &pooveeyaam.candidates,
        "\u{0BAA}\u{0BC2}",
        &["\u{0B8F}".to_owned(), "\u{0B86}\u{0BAE}\u{0BCD}".to_owned()],
    )
    .expect("பூ + ஏ + ஆம் chained glide");
    assert_eq!(pooveeyaam_cand.host_end_byte, 6);
    assert_eq!(pooveeyaam_cand.host_end_unit, 1);
    assert!(!pooveeyaam_cand.host_fused_right);
    assert_eq!(pooveeyaam_cand.clitics[0].start_byte, 6);
    assert_eq!(pooveeyaam_cand.clitics[0].end_byte, 12);
    assert_eq!(pooveeyaam_cand.clitics[0].start_unit, 1);
    assert_eq!(pooveeyaam_cand.clitics[0].end_unit, 2);
    assert!(pooveeyaam_cand.clitics[0].fused_left);
    assert!(!pooveeyaam_cand.clitics[0].fused_right);
    assert_eq!(
        pooveeyaam_cand.clitics[0].leading_sandhi,
        Some(CliticSandhi {
            form: "\u{0BB5}\u{0BCD}",
            rule_id: "nannool_162_udambadumei_v",
            start_byte: 6,
            end_byte: 12,
            start_unit: 1,
            end_unit: 2,
            fused_right: true,
        })
    );
    assert_eq!(pooveeyaam_cand.clitics[1].start_byte, 12);
    assert_eq!(pooveeyaam_cand.clitics[1].end_byte, 24);
    assert_eq!(pooveeyaam_cand.clitics[1].start_unit, 2);
    assert_eq!(pooveeyaam_cand.clitics[1].end_unit, 4);
    assert!(pooveeyaam_cand.clitics[1].fused_left);
    assert!(!pooveeyaam_cand.clitics[1].fused_right);
    assert_eq!(
        pooveeyaam_cand.clitics[1].leading_sandhi,
        Some(CliticSandhi {
            form: "\u{0BAF}\u{0BCD}",
            rule_id: "nannool_162_udambadumei_y",
            start_byte: 12,
            end_byte: 18,
            start_unit: 2,
            end_unit: 3,
            fused_right: true,
        })
    );

    let theeyoovaam = peel_clitics(
        "\u{0BA4}\u{0BC0}\u{0BAF}\u{0BCB}\u{0BB5}\u{0BBE}\u{0BAE}\u{0BCD}", // தீயோவாம்
        CliticHost::Noun,
    )
    .unwrap();
    let theeyoovaam_cand = find_clitic_candidate(
        &theeyoovaam.candidates,
        "\u{0BA4}\u{0BC0}",
        &["\u{0B93}".to_owned(), "\u{0B86}\u{0BAE}\u{0BCD}".to_owned()],
    )
    .expect("தீ + ஓ + ஆம் chained glide");
    assert_eq!(
        theeyoovaam_cand.clitics[0].leading_sandhi,
        Some(CliticSandhi {
            form: "\u{0BAF}\u{0BCD}",
            rule_id: "nannool_162_udambadumei_y",
            start_byte: 6,
            end_byte: 12,
            start_unit: 1,
            end_unit: 2,
            fused_right: true,
        })
    );
    assert_eq!(
        theeyoovaam_cand.clitics[1].leading_sandhi,
        Some(CliticSandhi {
            form: "\u{0BB5}\u{0BCD}",
            rule_id: "nannool_162_udambadumei_v",
            start_byte: 12,
            end_byte: 18,
            start_unit: 2,
            end_unit: 3,
            fused_right: true,
        })
    );

    // Coda gemination (*Thanikkuril Otru*): கண்ணும் & கண்ணுமா.
    let kannum = peel_clitics(
        "\u{0B95}\u{0BA3}\u{0BCD}\u{0BA3}\u{0BC1}\u{0BAE}\u{0BCD}", // கண்ணும்
        CliticHost::Noun,
    )
    .unwrap();
    let kannum_cand = find_clitic_candidate(
        &kannum.candidates,
        "\u{0B95}\u{0BA3}\u{0BCD}",
        &["\u{0B89}\u{0BAE}\u{0BCD}".to_owned()],
    )
    .expect("கண் + உம் coda doubling");
    assert_eq!(kannum_cand.host_end_byte, 9);
    assert_eq!(kannum_cand.host_end_unit, 2);
    assert!(!kannum_cand.host_fused_right);
    assert_eq!(kannum_cand.clitics[0].start_byte, 9);
    assert_eq!(kannum_cand.clitics[0].end_byte, 21);
    assert_eq!(kannum_cand.clitics[0].start_unit, 2);
    assert_eq!(kannum_cand.clitics[0].end_unit, 4);
    assert!(kannum_cand.clitics[0].fused_left);
    assert!(!kannum_cand.clitics[0].fused_right);
    assert_eq!(
        kannum_cand.clitics[0].leading_sandhi,
        Some(CliticSandhi {
            form: "\u{0BA3}\u{0BCD}",
            rule_id: "nannool_205_thanikkuril_otru",
            start_byte: 9,
            end_byte: 15,
            start_unit: 2,
            end_unit: 3,
            fused_right: true,
        })
    );

    let kannumaa = peel_clitics(
        "\u{0B95}\u{0BA3}\u{0BCD}\u{0BA3}\u{0BC1}\u{0BAE}\u{0BBE}", // கண்ணுமா
        CliticHost::Noun,
    )
    .unwrap();
    let kannumaa_cand = find_clitic_candidate(
        &kannumaa.candidates,
        "\u{0B95}\u{0BA3}\u{0BCD}",
        &["\u{0B89}\u{0BAE}\u{0BCD}".to_owned(), "\u{0B86}".to_owned()],
    )
    .expect("கண் + உம் + ஆ coda doubling chain");
    assert_eq!(kannumaa_cand.host_end_byte, 9);
    assert_eq!(kannumaa_cand.host_end_unit, 2);
    assert!(!kannumaa_cand.host_fused_right);
    assert!(kannumaa_cand.clitics[0].fused_left);
    assert!(kannumaa_cand.clitics[0].fused_right);
    assert_eq!(
        kannumaa_cand.clitics[0].leading_sandhi,
        Some(CliticSandhi {
            form: "\u{0BA3}\u{0BCD}",
            rule_id: "nannool_205_thanikkuril_otru",
            start_byte: 9,
            end_byte: 15,
            start_unit: 2,
            end_unit: 3,
            fused_right: true,
        })
    );
    assert_eq!(kannumaa_cand.clitics[1].leading_sandhi, None);
    assert!(kannumaa_cand.clitics[1].fused_left);
    assert!(!kannumaa_cand.clitics[1].fused_right);

    // Direct consonant & restored உ share preceding host span with leading_sandhi == None.
    let seithum = peel_clitics(
        "\u{0B9A}\u{0BC6}\u{0BAF}\u{0BCD}\u{0BA4}\u{0BC1}\u{0BAE}\u{0BCD}", // செய்தும்
        CliticHost::VerbNonfinite,
    )
    .unwrap();
    let seithum_cand = find_clitic_candidate(
        &seithum.candidates,
        "\u{0B9A}\u{0BC6}\u{0BAF}\u{0BCD}\u{0BA4}\u{0BC1}",
        &["\u{0B89}\u{0BAE}\u{0BCD}".to_owned()],
    )
    .expect("செய்து + உம் restored u");
    assert_eq!(seithum_cand.host_end_byte, 18);
    assert_eq!(seithum_cand.host_end_unit, 3);
    assert!(seithum_cand.host_fused_right);
    assert_eq!(seithum_cand.clitics[0].start_byte, 12);
    assert_eq!(seithum_cand.clitics[0].end_byte, 24);
    assert_eq!(seithum_cand.clitics[0].start_unit, 2);
    assert_eq!(seithum_cand.clitics[0].end_unit, 4);
    assert!(seithum_cand.clitics[0].fused_left);
    assert!(!seithum_cand.clitics[0].fused_right);
    assert_eq!(
        seithum_cand.clitics[0].punarchi_rule,
        Some("nannool_164_kurriyalugaram_elision")
    );
    assert_eq!(seithum_cand.clitics[0].leading_sandhi, None);

    let vandaalum = peel_clitics(
        "\u{0BB5}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BB2}\u{0BC1}\u{0BAE}\u{0BCD}", // வந்தாலும்
        CliticHost::VerbConditional,
    )
    .unwrap();
    let vandaalum_cand = find_clitic_candidate(
        &vandaalum.candidates,
        "\u{0BB5}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BB2}\u{0BCD}",
        &["\u{0B89}\u{0BAE}\u{0BCD}".to_owned()],
    )
    .expect("வந்தால் + உம் direct consonant");
    assert_eq!(vandaalum_cand.host_end_byte, 21);
    assert_eq!(vandaalum_cand.host_end_unit, 4);
    assert!(vandaalum_cand.host_fused_right);
    assert_eq!(vandaalum_cand.clitics[0].leading_sandhi, None);

    // Invalid Path 4 hosts ending in Vallinam codas (க், ச், ட், த், ப், ற்) or ங்
    // must never be proposed or consume search budget.
    let invalid_coda_cases = [
        (
            "\u{0BAA}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}\u{0BAE}\u{0BCD}", // பக்கும்
            "\u{0BAA}\u{0B95}\u{0BCD}",                                 // பக்
            Some("\u{0BAA}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}"),           // பக்கு
        ),
        (
            "\u{0BAA}\u{0B9A}\u{0BCD}\u{0B9A}\u{0BC1}\u{0BAE}\u{0BCD}", // பச்சும்
            "\u{0BAA}\u{0B9A}\u{0BCD}",                                 // பச்
            Some("\u{0BAA}\u{0B9A}\u{0BCD}\u{0B9A}\u{0BC1}"),           // பச்சு
        ),
        (
            "\u{0BAA}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}\u{0BAE}\u{0BCD}", // பட்டும்
            "\u{0BAA}\u{0B9F}\u{0BCD}",                                 // பட்
            Some("\u{0BAA}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}"),           // பட்டு
        ),
        (
            "\u{0BAA}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BC1}\u{0BAE}\u{0BCD}", // பத்தும்
            "\u{0BAA}\u{0BA4}\u{0BCD}",                                 // பத்
            Some("\u{0BAA}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BC1}"),           // பத்து
        ),
        (
            "\u{0BA4}\u{0BAA}\u{0BCD}\u{0BAA}\u{0BC1}\u{0BAE}\u{0BCD}", // தப்பும்
            "\u{0BA4}\u{0BAA}\u{0BCD}",                                 // தப்
            Some("\u{0BA4}\u{0BAA}\u{0BCD}\u{0BAA}\u{0BC1}"),           // தப்பு
        ),
        (
            "\u{0BAA}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}\u{0BAE}\u{0BCD}", // பற்றும்
            "\u{0BAA}\u{0BB1}\u{0BCD}",                                 // பற்
            Some("\u{0BAA}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}"),           // பற்று
        ),
        (
            "\u{0BA4}\u{0B99}\u{0BCD}\u{0B95}\u{0BC1}\u{0BAE}\u{0BCD}", // தங்கும்
            "\u{0BA4}\u{0B99}\u{0BCD}",                                 // தங்
            None,
        ),
    ];

    for (word, invalid_host, expected_u_host) in invalid_coda_cases {
        let peeled = peel_clitics_with_options(
            word,
            CliticHost::Noun,
            CliticPeelOptions {
                max_clitics: 3,
                max_states: 2,
                max_candidates: 32,
            },
        )
        .unwrap();
        assert!(
            !peeled.truncated,
            "{word}: invalid Path 4 host should not exhaust max_states=2 budget"
        );
        assert!(
            peeled.candidates.iter().all(|c| c.host != invalid_host),
            "{word}: must not emit invalid coda host {invalid_host}"
        );
        if let Some(u_host) = expected_u_host {
            assert!(
                peeled
                    .candidates
                    .iter()
                    .any(|c| c.host == u_host
                        && c.clitic_forms() == vec!["\u{0B89}\u{0BAE}\u{0BCD}"]),
                "{word}: expected restored u host {u_host}"
            );
        }
    }
}

#[test]
fn clitic_search_cap_exits_cleanly_at_max_candidates() {
    let word = "\u{0B85}\u{0BA4}\u{0BC1}\u{0BAE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}\u{0BAE}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BA9}\u{0BC7}"; // அதுமட்டும்தானே
    let full = peel_clitics(word, CliticHost::Pronoun).unwrap();
    assert!(!full.truncated);
    assert_eq!(full.candidates.len(), 4);

    for cap in [1usize, 2, 3] {
        let capped = peel_clitics_with_options(
            word,
            CliticHost::Pronoun,
            CliticPeelOptions {
                max_clitics: 3,
                max_states: 512,
                max_candidates: cap,
            },
        )
        .unwrap();
        assert!(capped.truncated, "cap={cap} must mark truncated=true");
        assert_eq!(capped.candidates.len(), cap, "cap={cap}");
    }

    let exact = peel_clitics_with_options(
        word,
        CliticHost::Pronoun,
        CliticPeelOptions {
            max_clitics: 3,
            max_states: 512,
            max_candidates: 4,
        },
    )
    .unwrap();
    assert!(!exact.truncated);
    assert_eq!(exact.candidates.len(), 4);
}

#[test]
fn golden_successful_outputs_deserialize_into_typed_morph_results() {
    let rows = support::load_morph_vectors().unwrap();
    let mut checked = 0usize;

    for row in &rows {
        let id = row["id"].as_str().expect("row id");
        let Some(expected) = row.get("expected") else {
            assert!(
                row.get("expected_error").is_some(),
                "{id}: row must define expected or expected_error"
            );
            continue;
        };

        let round_trip = match row["op"].as_str().expect("row op") {
            "morph_stem" => {
                let parsed: StemResult = serde_json::from_value(expected.clone())
                    .unwrap_or_else(|err| panic!("{id} failed StemResult deserialization: {err}"));
                serde_json::to_value(&parsed).unwrap()
            }
            "morph_analyze" => {
                let parsed: AnalyzeResult = serde_json::from_value(expected.clone())
                    .unwrap_or_else(|err| {
                        panic!("{id} failed AnalyzeResult deserialization: {err}")
                    });
                serde_json::to_value(&parsed).unwrap()
            }
            "morph_split_compound" => {
                let parsed: CompoundSplitResult = serde_json::from_value(expected.clone())
                    .unwrap_or_else(|err| {
                        panic!("{id} failed CompoundSplitResult deserialization: {err}")
                    });
                serde_json::to_value(&parsed).unwrap()
            }
            "morph_generate" => {
                let parsed: GenerateResult = serde_json::from_value(expected.clone())
                    .unwrap_or_else(|err| {
                        panic!("{id} failed GenerateResult deserialization: {err}")
                    });
                serde_json::to_value(&parsed).unwrap()
            }
            other => panic!("{id}: unexpected morph op {other}"),
        };

        assert_eq!(
            round_trip, *expected,
            "{id}: typed Morph round-trip mismatch"
        );
        checked += 1;
    }

    assert!(
        checked > 0,
        "expected at least one successful morph golden row"
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    #[test]
    fn peel_clitics_preserves_span_and_layer_invariants(
        input in "[\\u{0B80}-\\u{0BFF}a-zA-Z0-9\\s]{0,40}",
        host_idx in 0usize..9,
    ) {
        let hosts = [
            CliticHost::Noun,
            CliticHost::Pronoun,
            CliticHost::VerbFinite,
            CliticHost::VerbConditional,
            CliticHost::VerbNonfinite,
            CliticHost::ParticipialNoun,
            CliticHost::Adverb,
            CliticHost::Postposition,
            CliticHost::Numeral,
        ];
        let result = peel_clitics(&input, hosts[host_idx]).unwrap();
        let nfc_len = result.surface.len();

        for candidate in &result.candidates {
            prop_assert!(candidate.clitics.len() <= MAX_CLITIC_LAYERS);
            prop_assert!(candidate.host_end_byte <= nfc_len);
            prop_assert!(result.surface.is_char_boundary(candidate.host_end_byte));

            if let Some(first) = candidate.clitics.first() {
                if candidate.host_fused_right {
                    prop_assert!(first.fused_left);
                    prop_assert!(first.start_byte < candidate.host_end_byte);
                    prop_assert!(first.leading_sandhi.is_none());
                } else if let Some(sandhi) = &first.leading_sandhi {
                    prop_assert!(candidate.host_end_byte <= sandhi.start_byte);
                } else {
                    prop_assert!(candidate.host_end_byte <= first.start_byte);
                }
            }

            for clitic in &candidate.clitics {
                prop_assert!(clitic.start_byte < clitic.end_byte);
                prop_assert!(clitic.end_byte <= nfc_len);
                prop_assert!(clitic.start_unit < clitic.end_unit);
                prop_assert!(result.surface.is_char_boundary(clitic.start_byte));
                prop_assert!(result.surface.is_char_boundary(clitic.end_byte));

                if let Some(sandhi) = &clitic.leading_sandhi {
                    prop_assert!(sandhi.start_byte < sandhi.end_byte);
                    prop_assert!(sandhi.end_byte <= nfc_len);
                    prop_assert!(sandhi.start_unit < sandhi.end_unit);
                    prop_assert!(result.surface.is_char_boundary(sandhi.start_byte));
                    prop_assert!(result.surface.is_char_boundary(sandhi.end_byte));
                    if sandhi.fused_right {
                        prop_assert!(clitic.fused_left);
                        prop_assert_eq!(sandhi.start_byte, clitic.start_byte);
                        prop_assert_eq!(sandhi.start_unit, clitic.start_unit);
                        prop_assert!(sandhi.end_byte <= clitic.end_byte);
                    } else {
                        prop_assert!(sandhi.end_byte <= clitic.start_byte);
                        prop_assert!(sandhi.end_unit <= clitic.start_unit);
                    }
                }
            }
        }
    }
}
