//! What detection must never get wrong. Rules: docs/specs/003-codec-detection.md.
//!
//! `fixtures/english_prose.txt` is chapters I-III of Lewis Carroll, *Alice's Adventures in
//! Wonderland* (1865, public domain), from Project Gutenberg etext 11 without its header.
use tamil_codec::{
    detect_and_decode, detect_encoding, detect_encoding_cids, lt_tm_codes_to_unicode,
    unicode_to_anjal_bytes, unicode_to_bamini, unicode_to_lt_tm_codes, unicode_to_tab_bytes,
    unicode_to_tam_bytes, unicode_to_tscii_bytes, unicode_to_vanavil_codes,
    vanavil_codes_to_unicode, DetectionStatus, ErrorPolicy,
};

const ENGLISH: &str = include_str!("fixtures/english_prose.txt");

fn assert_undetected(samples: impl Iterator<Item = Vec<u8>>, minimum: usize) {
    let mut count = 0;
    let mut wrong = Vec::new();
    for sample in samples {
        count += 1;
        if let Some(encoding) = detect_encoding(&sample).encoding {
            wrong.push((encoding, String::from_utf8_lossy(&sample).into_owned()));
        }
    }
    assert!(count >= minimum, "corpus shrank to {count} samples");
    assert!(
        wrong.is_empty(),
        "{} of {count}: {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(8)]
    );
}

/// Windows-1252 bytes for the only non-ASCII scalars the prose uses.
fn windows_1252(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match u32::from(c) {
            0x2018 => 0x91,
            0x2019 => 0x92,
            0x201c => 0x93,
            0x201d => 0x94,
            0x2014 => 0x97,
            value => u8::try_from(value).expect("prose stays inside Windows-1252"),
        })
        .collect()
}

#[test]
fn english_prose_is_never_detected() {
    let words: Vec<&str> = ENGLISH.split_whitespace().collect();
    let samples = || {
        ENGLISH
            .lines()
            .map(str::to_owned)
            .chain(words.iter().map(|word| (*word).to_owned()))
            .chain(words.windows(2).map(|pair| pair.join(" ")))
            .chain(words.windows(3).map(|three| three.join(" ")))
            .chain(ENGLISH.split("\n\n").map(str::to_owned))
            .chain([ENGLISH.to_owned()])
    };
    assert_undetected(samples().map(String::into_bytes), 15_000);
    assert_undetected(samples().map(|sample| windows_1252(&sample)), 15_000);
}

#[test]
fn source_code_is_never_detected() {
    let code = [
        include_str!("../build.rs"),
        include_str!("../src/lib.rs"),
        include_str!("../src/braille.rs"),
        include_str!("../Cargo.toml"),
    ];
    let lines = code
        .iter()
        .flat_map(|file| file.lines())
        .filter(|line| line.is_ascii())
        .map(|line| line.as_bytes().to_vec());
    assert_undetected(lines, 1_500);
    assert_undetected(
        [
            "site",
            "math",
            "thread",
            "android",
            "calendar",
            "output.",
            "build:",
            "str.title()",
            "&nbsp;text&amp;more;",
            "a{color:red;font:bold;top:0}",
            "k;k;k;",
            "int x; char y; long z;",
        ]
        .iter()
        .map(|sample| sample.as_bytes().to_vec()),
        12,
    );
}

#[test]
fn other_languages_are_never_detected() {
    let samples: &[&[u8]] = &[
        // UTF-8: German, Chinese, French, Hindi, Sinhala, Malayalam, punctuation, symbols.
        "Gr\u{fc}\u{df}e aus M\u{fc}nchen".as_bytes(),
        "\u{4f60}\u{597d}\u{4e16}\u{754c}".as_bytes(),
        "caf\u{e9} au lait".as_bytes(),
        "\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947}".as_bytes(),
        "\u{dc1}\u{dca}\u{dbb}\u{dd3} \u{dbd}\u{d82}\u{d9a}\u{dcf}".as_bytes(),
        "\u{d2e}\u{d32}\u{d2f}\u{d3e}\u{d33}\u{d02}".as_bytes(),
        "It\u{2019}s a \u{201c}test\u{201d}".as_bytes(),
        "\u{a9} 2024 Company".as_bytes(),
        // Latin-1 and Windows-1252.
        b"Gr\xfc\xdfe aus M\xfcnchen",
        b"\xa9 2024 Company Name",
        b"Temperature 25\xb0C",
        b"Jos\xe9 Garc\xeda",
        b"d\xe9j\xe0 vu \xe0 la fen\xeatre",
        b"S\xe3o Paulo cora\xe7\xe3o",
        // Windows-1251: "All human beings are born free".
        b"\xc2\xf1\xe5 \xeb\xfe\xe4\xe8 \xf0\xee\xe6\xe4\xe0\xfe\xf2\xf1\xff \xf1\xe2\xee\xe1\xee\xe4\xed\xfb\xec\xe8",
    ];
    assert_undetected(samples.iter().map(|sample| sample.to_vec()), samples.len());
}

#[test]
fn valid_utf8_tamil_is_always_utf8() {
    for text in [
        // Grantha-heavy names: விஜய், ஸ்டாலின், ஜெயலலிதா, ஷாஜஹான், ஸ்ரீ ராஜேஷ்.
        "\u{bb5}\u{bbf}\u{b9c}\u{baf}\u{bcd}",
        "\u{bb8}\u{bcd}\u{b9f}\u{bbe}\u{bb2}\u{bbf}\u{ba9}\u{bcd}",
        "\u{b9c}\u{bc6}\u{baf}\u{bb2}\u{bb2}\u{bbf}\u{ba4}\u{bbe}",
        "\u{bb7}\u{bbe}\u{b9c}\u{bb9}\u{bbe}\u{ba9}\u{bcd}",
        "\u{bb8}\u{bcd}\u{bb0}\u{bc0} \u{bb0}\u{bbe}\u{b9c}\u{bc7}\u{bb7}\u{bcd}",
        // One Tamil word in a long English sentence, and an unusual spelling.
        "The greeting used at the start of a letter or a meeting is \u{bb5}\u{ba3}\u{b95}\u{bcd}\u{b95}\u{bae}\u{bcd}, as described in every phrase book on the shelf",
        "\u{b95}\u{b88}",
    ] {
        let result = detect_encoding(text.as_bytes());
        assert_eq!(result.encoding.as_deref(), Some("utf-8"), "{text:?}");
        assert!((result.confidence - 1.0).abs() < f64::EPSILON);
        assert_eq!(detect_and_decode(text.as_bytes()).as_deref(), Ok(text));
    }
}

#[test]
fn sampling_never_cuts_utf8_or_a_legacy_word_in_two() {
    let word = "\u{ba4}\u{bae}\u{bbf}\u{bb4}\u{bcd}";
    for prefix in 0..64 {
        let text = format!("{}{}", "a".repeat(prefix), word.repeat(400));
        assert!(text.len() > 4096);
        assert_eq!(detect_and_decode(text.as_bytes()).as_deref(), Ok(&*text));
    }
    // A partial read of a UTF-8 stream is still UTF-8.
    let bytes = word.repeat(20).into_bytes();
    assert_eq!(
        detect_encoding(&bytes[..bytes.len() - 1])
            .encoding
            .as_deref(),
        Some("utf-8")
    );

    let sentence = "\u{ba4}\u{bae}\u{bbf}\u{bb4}\u{bcd} \u{bae}\u{bca}\u{bb4}\u{bbf} \u{baf}\u{bbe}\u{bb5}\u{bb0}\u{bc1}\u{b95}\u{bcd}\u{b95}\u{bc1}\u{bae}\u{bcd} ";
    for prefix in 0..24 {
        let text = format!("{}{}", "1".repeat(prefix), sentence.repeat(400));
        for (encoding, bytes) in [
            ("tscii-1.7-v1", unicode_to_tscii_bytes(&text).unwrap()),
            ("tab-v1", unicode_to_tab_bytes(&text).unwrap()),
            ("tam-v1", unicode_to_tam_bytes(&text).unwrap()),
            ("anjal-v1", unicode_to_anjal_bytes(&text).unwrap()),
            ("bamini-v1", unicode_to_bamini(&text).unwrap().into_bytes()),
        ] {
            assert!(bytes.len() > 4096);
            assert_eq!(
                detect_encoding(&bytes).encoding.as_deref(),
                Some(encoding),
                "prefix {prefix}"
            );
        }
    }
}

/// The LT-TM and Vanavil tables swap these syllables with nasal ones at the same codes
/// (LT-TM ti is Vanavil nni), so the old short-i code range picked the wrong table.
#[test]
fn cid_profiles_are_told_apart_by_the_words_they_produce() {
    for text in [
        // அகர முதல எழுத்தெல்லாம் குத்தி; புத்தி பகுத்தி; செய்தி கட்சிகள்; திருக்குறள் உரை;
        // தமிழ் மொழி அரசியல்.
        "\u{b85}\u{b95}\u{bb0} \u{bae}\u{bc1}\u{ba4}\u{bb2} \u{b8e}\u{bb4}\u{bc1}\u{ba4}\u{bcd}\u{ba4}\u{bc6}\u{bb2}\u{bcd}\u{bb2}\u{bbe}\u{bae}\u{bcd} \u{b95}\u{bc1}\u{ba4}\u{bcd}\u{ba4}\u{bbf}",
        "\u{baa}\u{bc1}\u{ba4}\u{bcd}\u{ba4}\u{bbf} \u{baa}\u{b95}\u{bc1}\u{ba4}\u{bcd}\u{ba4}\u{bbf}",
        "\u{b9a}\u{bc6}\u{baf}\u{bcd}\u{ba4}\u{bbf} \u{b95}\u{b9f}\u{bcd}\u{b9a}\u{bbf}\u{b95}\u{bb3}\u{bcd}",
        "\u{ba4}\u{bbf}\u{bb0}\u{bc1}\u{b95}\u{bcd}\u{b95}\u{bc1}\u{bb1}\u{bb3}\u{bcd} \u{b89}\u{bb0}\u{bc8}",
        "\u{ba4}\u{bae}\u{bbf}\u{bb4}\u{bcd} \u{bae}\u{bca}\u{bb4}\u{bbf} \u{b85}\u{bb0}\u{b9a}\u{bbf}\u{baf}\u{bb2}\u{bcd}",
    ] {
        let lt_tm = unicode_to_lt_tm_codes(text).unwrap();
        let vanavil = unicode_to_vanavil_codes(text).unwrap();
        for (codes, expected) in [
            (&lt_tm, "lt-tm-cid-v1"),
            (&vanavil, "vanavil-avvaiyar-cid-v1"),
        ] {
            let result = detect_encoding_cids(codes);
            assert_eq!(result.encoding.as_deref(), Some(expected), "{text:?}");
        }
    }
}

/// அதி and அணி are both words, and the two tables read the same code as either.
#[test]
fn cid_text_that_reads_well_in_both_tables_stays_uncertain() {
    let codes = unicode_to_lt_tm_codes(
        "\u{b85}\u{ba4}\u{bbf} \u{bb5}\u{ba8}\u{bcd}\u{ba4}\u{bbe}\u{bb0}\u{bcd}",
    )
    .unwrap();
    assert_ne!(
        lt_tm_codes_to_unicode(&codes, ErrorPolicy::Strict),
        vanavil_codes_to_unicode(&codes, ErrorPolicy::Strict)
    );
    assert_eq!(
        detect_encoding_cids(&codes).status,
        DetectionStatus::Uncertain
    );
}
