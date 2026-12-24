//! Evidence rules for unlisted words: when a reading may replace the surface, and how readings
//! from different parts of speech compete.

mod support;

use tamil_lexicon::{CompactEntry, PackRegistry};
use tamil_morph::{morph_stem, MorphProfile, PosTag, StemSource};

fn stem(word: &str, pack: Option<&PackRegistry>) -> tamil_morph::StemResult {
    morph_stem(word, MorphProfile::default(), pack.map(|pack| pack as _)).unwrap()
}

/// `(headword, pack POS)` for closed-class words outside the noun, verb, and pronoun paradigms.
const OTHER_HEADWORDS: [(&str, &str, PosTag); 3] = [
    ("மிக", "ADV", PosTag::Adverb),
    ("ஆனால்", "CONJ", PosTag::Conjunction),
    ("அந்த", "DET", PosTag::Unknown),
];

fn pack(entries: &[(&str, &str)]) -> PackRegistry {
    let entries = entries
        .iter()
        .enumerate()
        .map(|(index, (headword, pos))| CompactEntry {
            entry_id: format!("evidence_{index}"),
            headword: (*headword).to_owned(),
            pos: Some((*pos).to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        })
        .collect();
    support::synthetic_v2_registry("morph_evidence_fixture", entries).unwrap()
}

#[test]
fn bare_nouns_in_ai_stay_whole_without_evidence() {
    // Citation nouns that end like an accusative (`வேல்` + `ஐ`), a doubled short root
    // (`சென்` + `ஐ`), an elided `உ` (`குழந்து` + `ஐ`), or a `-க்கை` verbal noun.
    for word in [
        "மலை",
        "இலை",
        "வேலை",
        "விலை",
        "சாலை",
        "கடலை",
        "சென்னை",
        "எல்லை",
        "குழந்தை",
        "தந்தை",
        "கோரிக்கை",
        "தீவினை",
    ] {
        let result = stem(word, None);
        assert_eq!(
            (&*result.lemma, result.stem_source, result.changed),
            (word, StemSource::Passthrough, false)
        );
    }
}

#[test]
fn evidence_licenses_the_accusative() {
    // A glide, `அத்து`, `ட்டு`, a listed root, and a doubled clitic each show the case ending.
    for (word, lemma) in [
        ("மலையை", "மலை"),
        ("மரத்தை", "மரம்"),
        ("வீட்டை", "வீடு"),
        ("கல்லை", "கல்"),
        ("வேலைத்தான்", "வேல்"),
    ] {
        assert_eq!(stem(word, None).lemma, lemma, "{word}");
    }
    // A pack settles the spelling that two nouns share.
    let one = pack(&[("வேல்", "NOUN")]);
    assert_eq!(stem("வேலை", Some(&one)).lemma, "வேல்");
    let both = pack(&[("வேல்", "NOUN"), ("வேலை", "NOUN")]);
    assert_eq!(stem("வேலை", Some(&both)).lemma, "வேலை");
}

#[test]
fn attested_words_outside_the_paradigms_keep_their_headword() {
    let entries = OTHER_HEADWORDS.map(|(headword, pos, _)| (headword, pos));
    let pack = pack(&entries);
    for (word, _, pos) in OTHER_HEADWORDS {
        let result = stem(word, Some(&pack));
        assert_eq!(
            (&*result.lemma, result.pos, result.stem_source),
            (word, pos, StemSource::LexiconVerified)
        );
        #[cfg(feature = "analyze")]
        {
            let analyzed =
                tamil_morph::morph_analyze(word, &Default::default(), Some(&pack)).unwrap();
            let first = &analyzed.analyses[0];
            assert_eq!(
                (&*first.lemma, first.pos, first.stem_source),
                (word, pos, StemSource::LexiconVerified)
            );
        }
    }
}

#[test]
fn classical_readings_rank_below_modern_ones() {
    // `என்` + `அ` as a genitive of `நான்` is `analysis_only`; `என` is the infinitive of `என்`.
    // The closed-class source of the pronoun must not lift the classical reading to the top.
    for word in ["என", "எனவே"] {
        assert_eq!(stem(word, None).lemma, "என்", "{word}");
        #[cfg(feature = "analyze")]
        {
            let analyzed = tamil_morph::morph_analyze(word, &Default::default(), None).unwrap();
            let order: Vec<_> = analyzed
                .analyses
                .iter()
                .map(|analysis| (&*analysis.lemma, analysis.pos))
                .collect();
            assert_eq!(order[0], ("என்", PosTag::Verb), "{word}");
            assert!(order.contains(&("நான்", PosTag::Pronoun)), "{word}");
        }
    }
}

#[cfg(feature = "analyze")]
#[test]
fn a_listed_noun_survives_a_curated_verb_reading() {
    // `செல்` + `வை` is a curated verb chain; `செலவு` is listed with `கதவு` under Nannul 164.
    for word in ["செலவை", "செலவைத்தானே"] {
        let result = tamil_morph::morph_analyze(word, &Default::default(), None).unwrap();
        assert!(
            result
                .analyses
                .iter()
                .any(|analysis| analysis.lemma == "செலவு" && analysis.pos == PosTag::Noun),
            "{word}: {result:?}"
        );
    }
}
