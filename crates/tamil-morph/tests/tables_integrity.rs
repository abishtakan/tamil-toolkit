mod support;

use std::collections::BTreeSet;

use tamil_lexicon::{CompactEntry, CompactForm, LexiconStore, QueryScope};
use tamil_morph::lexicon_bridge::{resolve_verb_classes, LexiconBudget};
use tamil_morph::tables::{
    class_from_madras, class_from_subclass, pronoun, CASE_ALLOMORPH, OBLIQUE_RULE, PLURAL_RULE,
};
use tamil_morph::{GrammaticalFeatures, MorphProfile, VerbSubClass};
use tamil_punarchi::tables::{oblique_forms, CASE_SUFFIXES, CHARIYAIS, CLOSED_CLASSES};

#[test]
fn exact_graul_to_madras_crosswalk_round_trips() {
    use VerbSubClass::*;
    let expected = [
        (1, Class1a),
        (1, Class1c),
        (1, Class1b),
        (2, Class2),
        (3, Class3),
        (4, Class4),
        (5, Class5aNn),
        (5, Class5aN),
        (5, Class5c),
        (5, Class5b),
        (6, Class6),
        (7, Class7),
    ];
    for (index, (graul, subclass)) in expected.into_iter().enumerate() {
        let madras = index as u8 + 1;
        let class = class_from_madras(madras).unwrap();
        assert_eq!(class.graul_class, graul);
        assert_eq!(class.sub_class, Some(subclass));
        assert!(!class.irregular);
        assert_eq!(class_from_subclass(subclass), Some(class));
    }
    assert!(class_from_madras(0).is_none());
    assert!(class_from_madras(13).is_none());
}

#[test]
fn nominal_chariyai_references_match_punarchi() {
    let allowed: BTreeSet<_> = CHARIYAIS.iter().map(|row| row.id).collect();
    let referenced: BTreeSet<_> = OBLIQUE_RULE
        .iter()
        .filter_map(|row| row.text("chariyai_id"))
        .chain(
            PLURAL_RULE
                .iter()
                .flat_map(|row| row.texts("allows_post_plural_chariyai")),
        )
        .collect();
    assert!(!referenced.is_empty());
    assert!(
        referenced.is_subset(&allowed),
        "unknown references: {:?}",
        referenced.difference(&allowed)
    );
}

#[test]
fn classical_case_references_match_punarchi() {
    let expected: BTreeSet<_> = CASE_SUFFIXES
        .iter()
        .map(|row| (row.case_number, row.form))
        .collect();
    let actual: BTreeSet<_> = CASE_ALLOMORPH
        .iter()
        .filter_map(|row| Some((row.number("punarchi_case_ref")?, row.text("form").unwrap())))
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn classical_pronoun_obliques_match_punarchi() {
    let class = CLOSED_CLASSES
        .iter()
        .find(|class| class.class_id == "pronoun_oblique_stems")
        .unwrap();
    for stem in class.stems {
        let row = pronoun(stem).unwrap_or_else(|| panic!("missing pronoun {stem:?}"));
        let expected: BTreeSet<_> = oblique_forms(class.class_id, stem)
            .unwrap()
            .iter()
            .copied()
            .collect();
        let actual: BTreeSet<_> = row
            .texts("oblique_stems")
            .chain(row.texts("analysis_only_obliques"))
            .collect();
        assert_eq!(actual, expected, "oblique forms for {stem:?}");
    }
}

#[test]
fn synthetic_pack_uses_the_production_registry() {
    let lemma = "\u{0b85}\u{0bb1}\u{0bbf}";
    let alias = "\u{0b85}\u{0bb0}\u{0bbf}";
    let entry = CompactEntry {
        entry_id: "morph_verbal_fixture".to_owned(),
        headword: lemma.to_owned(),
        pos: Some("VERB".to_owned()),
        verb_class: Some("2".to_owned()),
        forms: vec![CompactForm {
            role: "variant".to_owned(),
            text: alias.to_owned(),
        }],
        source_id: "tamil-morph-test-fixture".to_owned(),
        ..CompactEntry::default()
    };
    let store = support::synthetic_v2_registry("morph_foundations", vec![entry.clone()]).unwrap();
    let result = store.lookup_compact(lemma, &QueryScope::default()).unwrap();
    assert_eq!(result.total_entries, 1);
    assert_eq!(result.entries[0].entry, entry);

    let mut budget = LexiconBudget::default();
    let exact = resolve_verb_classes(lemma, Some(&store), &mut budget);
    let variant = resolve_verb_classes(alias, Some(&store), &mut budget);
    assert!(exact.canonical_match);
    assert!(variant.lexicon_attested);
    assert!(!variant.canonical_match);
    assert_eq!(variant.lemma, alias);
    assert_eq!(variant.matched_headword.as_deref(), Some(lemma));
}

#[test]
fn foundational_wire_names_and_sparse_fields_are_stable() {
    assert_eq!(
        serde_json::to_value(MorphProfile::default()).unwrap(),
        "senthamizh-v1",
    );
    assert_eq!(
        serde_json::to_value(VerbSubClass::Class5aNn).unwrap(),
        "class5a_nn",
    );
    assert_eq!(
        serde_json::to_value(GrammaticalFeatures::default()).unwrap(),
        serde_json::json!({}),
    );
}
