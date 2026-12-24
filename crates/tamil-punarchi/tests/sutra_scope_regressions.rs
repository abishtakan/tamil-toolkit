//! Sutra-scope regressions: each test cites the rule card in
//! `specs/025-tamil-punarchi/research/` that fixes the expected surface.

mod support;

use tamil_core::Letters;
use tamil_norm::normalize_nfd;
use tamil_punarchi::{
    punarchi_join, punarchi_split_candidates, ContextSubtype, GrammaticalRelation, LexicalClass,
    PunarchiContext, PunarchiJoinResult, PunarchiProfile, SplitCandidate,
};

const UNSPEC: GrammaticalRelation = GrammaticalRelation::Unspecified;
const ALVAZHI: GrammaticalRelation = GrammaticalRelation::Alvazhi;
const VETRUMAI: GrammaticalRelation = GrammaticalRelation::Vetrumai;

fn ctx(relation: GrammaticalRelation) -> PunarchiContext {
    PunarchiContext {
        relation,
        ..Default::default()
    }
}

fn sub(subtype: ContextSubtype) -> PunarchiContext {
    PunarchiContext {
        subtype: Some(subtype),
        ..Default::default()
    }
}

fn class(relation: GrammaticalRelation, lexical_class: LexicalClass) -> PunarchiContext {
    PunarchiContext {
        relation,
        lexical_class: Some(lexical_class),
        ..Default::default()
    }
}

fn join(first: &str, second: &str, context: &PunarchiContext) -> PunarchiJoinResult {
    punarchi_join(first, second, context, PunarchiProfile::NannoolV1)
        .unwrap_or_else(|e| panic!("join failed for {first} + {second}: {e}"))
}

/// `(surface, required_context, optional_variant)` for every alternative.
fn alternatives(result: &PunarchiJoinResult) -> Vec<(&str, Option<&str>, bool)> {
    result
        .alternatives
        .iter()
        .map(|a| {
            (
                a.surface.as_str(),
                a.required_context.as_deref(),
                a.optional_variant,
            )
        })
        .collect()
}

fn surfaces(result: &PunarchiJoinResult) -> Vec<&str> {
    std::iter::once(result.surface.as_str())
        .chain(result.alternatives.iter().map(|a| a.surface.as_str()))
        .collect()
}

fn split(surface: &str) -> Vec<SplitCandidate> {
    punarchi_split_candidates(surface, PunarchiProfile::NannoolV1, false)
        .unwrap_or_else(|e| panic!("split failed for {surface}: {e}"))
}

/// Sutra 188 (viruttiyurai_pno=251-252, kandigai=188): the stem changes of 189-193 do not block
/// the unmodified numeral, so it is always offered beside them.
#[test]
fn sutra_188_keeps_the_natural_numeral() {
    for (first, second, changed, natural) in [
        ("இரண்டு", "ஆயிரம்", "ஈராயிரம்", "இரண்டாயிரம்"),
        ("இரண்டு", "கழஞ்சு", "இருகழஞ்சு", "இரண்டுகழஞ்சு"),
        ("மூன்று", "படி", "முப்படி", "மூன்றுபடி"),
        ("நான்கு", "பொருள்", "நாற்பொருள்", "நான்குபொருள்"),
        ("ஐந்து", "பூதம்", "ஐம்பூதம்", "ஐந்துபூதம்"),
        ("ஆறு", "குணம்", "அறுகுணம்", "ஆறுகுணம்"),
        ("ஏழு", "கடல்", "ஏழ்கடல்", "ஏழுகடல்"),
        ("எட்டு", "கோடி", "எண்கோடி", "எட்டுக்கோடி"),
    ] {
        for context in [ctx(UNSPEC), ctx(ALVAZHI), sub(ContextSubtype::Panputhogai)] {
            let result = join(first, second, &context);
            assert_eq!(result.surface, changed, "{first} + {second} {context:?}");
            assert!(
                alternatives(&result).contains(&(natural, None, true)),
                "{first} + {second} {context:?}: {:?}",
                alternatives(&result)
            );
        }
    }
    // Only the river sense of ஆறு doubles under 183; a numeral never offers ஆற்று.
    assert!(!surfaces(&join("ஆறு", "குணம்", &ctx(UNSPEC)))
        .iter()
        .any(|s| s.starts_with("ஆற்று")));
}

/// Sutra 188 limits the stem change to numeral compounds. A relation declared to be something
/// else (subject + predicate, coordination) leaves the numeral alone.
#[test]
fn sutra_188_does_not_reach_declared_non_compounds() {
    let subject = sub(ContextSubtype::Ezhuvai);
    assert_eq!(surfaces(&join("ஒன்று", "வந்தது", &subject)), ["ஒன்றுவந்தது"]);
    assert_eq!(
        surfaces(&join("இரண்டு", "போயிற்று", &subject)),
        ["இரண்டுபோயிற்று"]
    );
    // ஏழு still elides its உ before a vowel (188 by way of 164): no stem change is involved.
    assert_eq!(surfaces(&join("ஏழு", "ஆயிரம்", &subject)), ["ஏழாயிரம்"]);
}

/// Sutra 189 (viruttiyurai_pno=252, kandigai=189) attests ஒராயிரம் / இராயிரம், single ர.
#[test]
fn sutra_189_short_stem_is_not_doubled_by_205() {
    let one = join("ஒன்று", "ஆயிரம்", &ctx(UNSPEC));
    assert_eq!(surfaces(&one), ["ஓராயிரம்", "ஒராயிரம்", "ஒன்றாயிரம்"]);
    let two = join("இரண்டு", "ஆயிரம்", &ctx(UNSPEC));
    assert_eq!(surfaces(&two), ["ஈராயிரம்", "இராயிரம்", "இரண்டாயிரம்"]);
}

/// Sutra 192 lists stops, nasals, vowels and வ. It says nothing about ர / ல (or loan consonants),
/// so ஐந்து joins them unchanged.
#[test]
fn sutra_192_is_not_extended_to_unlisted_consonants() {
    for (second, surface) in [
        ("ரூபாய்", "ஐந்துரூபாய்"),
        ("லட்சம்", "ஐந்துலட்சம்"),
        ("ஜாதி", "ஐந்துஜாதி"),
    ] {
        let result = join("ஐந்து", second, &ctx(UNSPEC));
        assert_eq!(surfaces(&result), [surface]);
        assert!(result.steps.iter().all(|s| s.sutra != 192));
    }
}

/// Sutra 179 (viruttiyurai_pno=245, kandigai=179): அது / இது / உது stay natural before stops.
#[test]
fn sutra_179_demonstratives_default_to_the_natural_join() {
    for (first, natural, oblique) in [
        ("அது", "அதுகுறிது", "அதன்குறிது"),
        ("இது", "இதுகுறிது", "இதன்குறிது"),
        ("உது", "உதுகுறிது", "உதன்குறிது"),
    ] {
        let result = join(first, "குறிது", &ctx(UNSPEC));
        assert_eq!(result.surface, natural);
        assert_eq!(result.steps[0].rule_id, "nannool_179_mutriyalugaram_iyalbu");
        assert_eq!(alternatives(&result), [(oblique, Some("vetrumai"), false)]);
        assert_eq!(join(first, "குறிது", &ctx(ALVAZHI)).surface, natural);
        assert_eq!(join(first, "குறிது", &ctx(VETRUMAI)).surface, oblique);
    }
}

/// Sutra 179's one exception (viruttiyurai_pno=245, kandigai=179): `உது காண்` or `உதுக் காண்`.
#[test]
fn sutra_179_uthu_kaan_doubles_optionally() {
    for context in [ctx(UNSPEC), ctx(ALVAZHI)] {
        let result = join("உது", "காண்", &context);
        assert_eq!(result.surface, "உதுகாண்");
        assert!(alternatives(&result).contains(&("உதுக்காண்", None, true)));
    }
    // The exception is that pair only.
    assert!(!surfaces(&join("அது", "காண்", &ctx(UNSPEC))).contains(&"அதுக்காண்"));
    assert!(!surfaces(&join("உது", "கண்டான்", &ctx(UNSPEC))).contains(&"உதுக்கண்டான்"));
    assert!(split("உதுக்காண்")
        .iter()
        .any(|c| (c.first.as_str(), c.second.as_str()) == ("உது", "காண்")));
}

/// Sutra 179: the third-case marker -ஒடு stays natural before stops in both relations; 183 must
/// not double it. The marker's long spelling -ஓடு is listed beside it in research/01a (151).
#[test]
fn sutra_179_third_case_marker_is_not_doubled_by_183() {
    for context in [ctx(UNSPEC), ctx(VETRUMAI), sub(ContextSubtype::Case3)] {
        for (second, surface) in [
            ("கொண்டான்", "சாத்தனொடுகொண்டான்"),
            ("சென்றான்", "சாத்தனொடுசென்றான்"),
            ("தந்தான்", "சாத்தனொடுதந்தான்"),
            ("போயினான்", "சாத்தனொடுபோயினான்"),
            ("நின்றான்", "சாத்தனொடுநின்றான்"),
        ] {
            assert_eq!(surfaces(&join("சாத்தனொடு", second, &context)), [surface]);
        }
    }
    let marked = join("சாத்தனொடு", "கொண்டான்", &sub(ContextSubtype::Case3));
    assert_eq!(marked.steps[0].rule_id, "nannool_179_mutriyalugaram_iyalbu");

    let long = join("அவனோடு", "பேசினான்", &sub(ContextSubtype::Case3));
    assert_eq!(surfaces(&long), ["அவனோடுபேசினான்"]);
    // Without the case context the word may be a noun in ஓடு (மண்டையோடு), which 183 does double.
    for relation in [UNSPEC, VETRUMAI] {
        let either = join("மண்டையோடு", "சில்லு", &ctx(relation));
        assert_eq!(either.surface, "மண்டையோடுசில்லு");
        assert_eq!(
            alternatives(&either),
            [("மண்டையோட்டுச்சில்லு", Some("common_noun"), false)]
        );
    }
    // Two-unit nouns are not case markers.
    assert_eq!(join("கோடு", "கால்", &ctx(VETRUMAI)).surface, "கோட்டுக்கால்");
}

/// Sutra 207 (viruttiyurai_pno=265): imperatives take உ and then stay natural (உரிஞு கொற்றா,
/// உண்ணு கொற்றா / உண் கொற்றா); only the verbal noun doubles (உரிஞுக் கடிது).
#[test]
fn sutra_207_imperative_does_not_double() {
    let imperative = sub(ContextSubtype::Imperative);
    assert_eq!(surfaces(&join("உரிஞ்", "கொற்றா", &imperative)), ["உரிஞுகொற்றா"]);
    assert_eq!(
        surfaces(&join("உண்", "கொற்றா", &imperative)),
        ["உண்ணுகொற்றா", "உண்கொற்றா"]
    );
    let noun = class(ALVAZHI, LexicalClass::VerbalNounRoot);
    assert_eq!(join("உரிஞ்", "கடிது", &noun).surface, "உரிஞுக்கடிது");
}

/// Sutra 224 (viruttiyurai_pno=275, kandigai=224): வேய் and ஆர் alternate between the doubled stop
/// and the homorganic nasal in Vetrumai, பாழ் in Panputhogai. நாய், தேர், பூழ் only double.
#[test]
fn sutra_224_attested_nasal_alternation() {
    for (first, second, context, doubled, nasal) in [
        ("வேய்", "குழல்", ctx(VETRUMAI), "வேய்க்குழல்", "வேய்ங்குழல்"),
        ("ஆர்", "கோடு", ctx(VETRUMAI), "ஆர்க்கோடு", "ஆர்ங்கோடு"),
        (
            "பாழ்",
            "கிணறு",
            sub(ContextSubtype::Panputhogai),
            "பாழ்க்கிணறு",
            "பாழ்ங்கிணறு",
        ),
    ] {
        let result = join(first, second, &context);
        assert_eq!(result.surface, doubled);
        assert_eq!(alternatives(&result), [(nasal, None, true)]);
        assert_eq!(
            result.alternatives[0].steps[0].rule_id,
            "nannool_224_ya_ra_zha_nasal"
        );
    }
    assert_eq!(
        alternatives(&join("வேய்", "குழல்", &ctx(UNSPEC))),
        [
            ("வேய்க்குழல்", Some("vetrumai"), false),
            ("வேய்ங்குழல்", Some("vetrumai"), true),
        ]
    );
    for first in ["நாய்", "தேர்", "பூழ்"] {
        assert!(join(first, "கால்", &ctx(VETRUMAI)).alternatives.is_empty());
    }
}

/// Sutra 236 (viruttiyurai_pno=283, kandigai=236): தெவ்வுமுனை / தெம்முனை.
#[test]
fn sutra_236_optional_form_keeps_both_nasals() {
    for (second, primary, optional) in [
        ("முனை", "தெவ்வுமுனை", "தெம்முனை"),
        ("மன்னர்", "தெவ்வுமன்னர்", "தெம்மன்னர்"),
    ] {
        let result = join("தெவ்", second, &ctx(UNSPEC));
        assert_eq!(surfaces(&result), [primary, optional]);
    }
}

/// Sutra 181 (kandigai=181): temporal particles stay natural; locative ones double.
#[test]
fn sutra_181_temporal_particles_have_no_doubled_reading() {
    let temporal = class(UNSPEC, LexicalClass::TemporalParticle);
    assert_eq!(surfaces(&join("அன்று", "கண்டான்", &temporal)), ["அன்றுகண்டான்"]);
}

/// Sutra 166 (viruttiyurai_pno=234, kandigai=166) names the vowel-final trees that take the nasal
/// and separates them from trees that double.
#[test]
fn sutra_166_nasal_is_limited_to_the_attested_trees() {
    let tree = class(VETRUMAI, LexicalClass::TreeName);
    for (first, second, surface) in [
        ("விள", "காய்", "விளங்காய்"),
        ("கள", "கனி", "களங்கனி"),
        ("மா", "பழம்", "மாம்பழம்"),
        ("காயா", "பூ", "காயாம்பூ"),
        ("வாழை", "காய்", "வாழைக்காய்"),
    ] {
        assert_eq!(join(first, second, &tree).surface, surface);
    }
}

/// FR-007: offsets index the submitted string. Decomposed input has different byte lengths, and a
/// two-part vowel sign must not be cut.
#[test]
fn split_offsets_index_the_submitted_string() {
    for word in ["கோவழகிது", "பலாவழகிது", "கல்லடி", "ஒவ்வொன்று", "பௌவநீர்"]
    {
        let composed = split(word);
        assert!(!composed.is_empty(), "{word}");
        for (form, candidates) in [
            (word.to_owned(), composed.clone()),
            (normalize_nfd(word), split(&normalize_nfd(word))),
        ] {
            let mut offsets = vec![0usize];
            for unit in Letters::new(&form) {
                offsets.push(offsets.last().unwrap() + unit.len());
            }
            assert_eq!(candidates.len(), composed.len(), "{word}");
            for (candidate, reference) in candidates.iter().zip(&composed) {
                assert_eq!(candidate.first, reference.first);
                assert_eq!(candidate.second, reference.second);
                assert_eq!(candidate.split_unit, reference.split_unit);
                assert_eq!(
                    candidate.split_byte, offsets[candidate.split_unit],
                    "{form:?}"
                );
            }
        }
    }
}

/// The boundary lies after the retained part of the first word and not after the unit that holds
/// the start of the second.
#[test]
fn closed_class_boundaries_fall_between_the_words() {
    for (surface, first, second, unit) in [
        ("பன்னிரண்டு", "பத்து", "இரண்டு", 2),
        ("பதினொன்று", "பத்து", "ஒன்று", 2),
        ("இருபத்தொன்று", "இருபது", "ஒன்று", 4),
        ("சேதாம்பல்", "செம்மை", "ஆம்பல்", 1),
        ("பனாட்டு", "பனை", "அட்டு", 1),
        ("தொள்ளாயிரம்", "ஒன்பது", "நூறு", 2),
        ("இவ்விரண்டு", "இரண்டு", "இரண்டு", 2),
        ("ஐவைந்து", "ஐந்து", "ஐந்து", 1),
        ("எல்லாவற்றையும்", "எல்லாம்", "ஐ", 3),
        ("எல்லாநம்மையும்", "எல்லாம்", "ஐ", 3),
        ("எல்லார்தம்மையும்", "எல்லாரும்", "ஐ", 4),
        ("எல்லீர்நும்மையும்", "எல்லீரும்", "ஐ", 4),
        ("எல்லாரையும்", "எல்லாரும்", "ஐ", 3),
        ("எல்லீரையும்", "எல்லீரும்", "ஐ", 3),
        ("சேதா", "செம்மை", "ஆ", 1),
        ("பலவற்றை", "பல", "ஐ", 2),
    ] {
        let units: Vec<usize> = split(surface)
            .iter()
            .filter(|c| c.first == first && c.second == second)
            .map(|c| c.split_unit)
            .collect();
        assert!(!units.is_empty(), "{surface}: {first} + {second} missing");
        assert!(
            units.iter().all(|&u| u == unit),
            "{surface}: {units:?} != {unit}"
        );
    }
}

/// Inverse of 188-193 and 197: every numeral join splits back to the numeral.
#[test]
fn every_numeral_join_is_recovered() {
    let numerals = [
        "ஒன்று",
        "இரண்டு",
        "மூன்று",
        "நான்கு",
        "ஐந்து",
        "ஆறு",
        "ஏழு",
        "எட்டு",
        "ஒன்பது",
        "பத்து",
    ];
    let followers = [
        "கலம்",
        "கழஞ்சு",
        "நாழி",
        "வட்டி",
        "மொழி",
        "அடி",
        "ஆயிரம்",
        "பத்து",
        "நூறு",
        "இலை",
        "கால்",
        "திசை",
        "யானை",
    ];
    let mut missing = Vec::new();
    for first in numerals {
        for second in followers.into_iter().chain(numerals) {
            for surface in surfaces(&join(first, second, &ctx(UNSPEC))) {
                if !split(surface)
                    .iter()
                    .any(|c| c.first == first && c.second == second)
                {
                    missing.push(format!("{first} + {second} -> {surface}"));
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "{} missing: {missing:#?}",
        missing.len()
    );
}

fn has_rule(steps: &serde_json::Value, reversible: &dyn Fn(&str) -> bool) -> bool {
    steps
        .as_array()
        .unwrap()
        .iter()
        .all(|s| reversible(s["rule_id"].as_str().unwrap()))
}

/// SC-004: every golden join whose rules are all declared `reversible` is recovered by the splitter,
/// alternatives included.
#[test]
fn every_reversible_golden_join_is_recovered() {
    let reversible = |id: &str| {
        tamil_punarchi::tables::rule_by_id(id)
            .unwrap_or_else(|| panic!("unknown rule {id}"))
            .reversible
    };
    let mut checked = 0usize;
    let mut missing = Vec::new();
    for row in support::vectors_by_op("punarchi_join") {
        let Some(expected) = row.get("expected") else {
            continue;
        };
        let first = tamil_norm::normalize_nfc(row["input"]["first"].as_str().unwrap());
        let second = tamil_norm::normalize_nfc(row["input"]["second"].as_str().unwrap());
        if tamil_punarchi::has_boundary_barrier(&first, &second) {
            continue; // FR-008 passthrough: no Tamil boundary to recover.
        }
        let poetic = row["input"]["context"]["poetic"].as_bool().unwrap_or(false);
        for outcome in
            std::iter::once(expected).chain(expected["alternatives"].as_array().unwrap().iter())
        {
            if !has_rule(&outcome["steps"], &reversible) {
                continue;
            }
            checked += 1;
            let surface = outcome["surface"].as_str().unwrap();
            let found = punarchi_split_candidates(surface, PunarchiProfile::NannoolV1, poetic)
                .unwrap()
                .iter()
                .any(|c| c.first == first && c.second == second);
            if !found {
                missing.push(format!("{}: {first} + {second} -> {surface}", row["id"]));
            }
        }
    }
    assert!(checked > 200, "only {checked} golden outcomes checked");
    assert!(
        missing.is_empty(),
        "{} missing: {missing:#?}",
        missing.len()
    );
}

/// Every rule row of an executable sutra is emitted by a golden derivation, unless its flags say
/// that it only gates other rules or that a later sutra carries its trace.
#[test]
fn every_executable_rule_is_emitted_by_a_golden() {
    use std::collections::BTreeSet;
    use tamil_punarchi::tables;

    let mut emitted = BTreeSet::new();
    for row in support::load_punarchi_vectors() {
        let Some(expected) = row.get("expected") else {
            continue;
        };
        let mut collect = |steps: &serde_json::Value| {
            for step in steps.as_array().into_iter().flatten() {
                emitted.insert(step["rule_id"].as_str().unwrap().to_owned());
            }
        };
        collect(&expected["steps"]);
        for alternative in expected["alternatives"].as_array().into_iter().flatten() {
            collect(&alternative["steps"]);
        }
    }

    let mut problems = Vec::new();
    for rule in tables::RULES {
        let traced_by = rule.flags.iter().find_map(|f| f.strip_prefix("traced_by:"));
        let gate = rule.flags.contains(&"gate_only");
        match traced_by {
            Some(id) if !emitted.contains(id) => problems.push(format!("{} -> {id}", rule.id)),
            Some(_) => {}
            None if gate == emitted.contains(rule.id) => problems.push(rule.id.to_owned()),
            None => {}
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
