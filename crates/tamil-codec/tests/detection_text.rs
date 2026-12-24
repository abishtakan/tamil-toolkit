//! Strings and CID arrays: every route decodes to the source text or says it is uncertain.
use tamil_codec::{
    detect_and_decode_cids, detect_and_decode_text, detect_encoding_text, unicode_to_anjal_bytes,
    unicode_to_bamini, unicode_to_lt_tm_codes, unicode_to_lt_tm_text, unicode_to_tab_bytes,
    unicode_to_tam_bytes, unicode_to_tscii_bytes, unicode_to_vanavil_codes,
    unicode_to_vanavil_text,
};

// தமிழ் மொழி யாவருக்கும் பொதுவானது
const TEXT: &str = "\u{ba4}\u{bae}\u{bbf}\u{bb4}\u{bcd} \u{bae}\u{bca}\u{bb4}\u{bbf} \u{baf}\u{bbe}\u{bb5}\u{bb0}\u{bc1}\u{b95}\u{bcd}\u{b95}\u{bc1}\u{bae}\u{bcd} \u{baa}\u{bca}\u{ba4}\u{bc1}\u{bb5}\u{bbe}\u{ba9}\u{ba4}\u{bc1}";

fn latin1(bytes: Vec<u8>) -> String {
    bytes.into_iter().map(char::from).collect()
}

#[test]
fn legacy_bytes_read_as_latin1_decode_to_the_source_text() {
    for (encoding, text) in [
        ("utf-8", TEXT.to_owned()),
        // UTF-8 bytes misread as Latin-1.
        ("utf-8", latin1(TEXT.as_bytes().to_vec())),
        (
            "tscii-1.7-v1",
            latin1(unicode_to_tscii_bytes(TEXT).unwrap()),
        ),
        ("tab-v1", latin1(unicode_to_tab_bytes(TEXT).unwrap())),
        ("tam-v1", latin1(unicode_to_tam_bytes(TEXT).unwrap())),
        ("anjal-v1", latin1(unicode_to_anjal_bytes(TEXT).unwrap())),
        ("bamini-v1", unicode_to_bamini(TEXT).unwrap()),
        ("lt-tm-cid-v1", unicode_to_lt_tm_text(TEXT).unwrap()),
        (
            "vanavil-avvaiyar-cid-v1",
            unicode_to_vanavil_text(TEXT).unwrap(),
        ),
    ] {
        let result = detect_encoding_text(&text);
        assert_eq!(result.encoding.as_deref(), Some(encoding), "{result:?}");
        assert_eq!(
            detect_and_decode_text(&text).as_deref(),
            Ok(TEXT),
            "{encoding}"
        );
    }
}

#[test]
fn cid_arrays_decode_to_the_source_text() {
    for codes in [
        unicode_to_lt_tm_codes(TEXT).unwrap(),
        unicode_to_vanavil_codes(TEXT).unwrap(),
    ] {
        assert_eq!(detect_and_decode_cids(&codes).as_deref(), Ok(TEXT));
    }
    assert_eq!(
        detect_and_decode_cids(&[]).unwrap_err(),
        "uncertain encoding: empty input"
    );
}

#[test]
fn other_strings_stay_uncertain() {
    for (text, reason) in [
        ("", "empty input"),
        ("abc", "insufficient input length"),
        (
            "Gr\u{fc}\u{df}e aus M\u{fc}nchen",
            "no legacy tamil patterns detected",
        ),
        (
            "\u{4f60}\u{597d}\u{4e16}\u{754c}",
            "no legacy tamil patterns detected",
        ),
        ("Temperature 25\u{b0}C", "no legacy tamil patterns detected"),
        (
            "It\u{2019}s 5 o\u{2019}clock",
            "no legacy tamil patterns detected",
        ),
        (
            "The quick brown fox jumps over the lazy dog.",
            "no legacy tamil patterns detected",
        ),
    ] {
        assert_eq!(
            detect_and_decode_text(text).unwrap_err(),
            format!("uncertain encoding: {reason}"),
            "{text:?}"
        );
    }
}
