//! Bamini keys that share their last byte with the next syllable; docs/specs/codec-v0.1.md.

use tamil_codec::{bamini_to_unicode, unicode_to_bamini, ErrorPolicy};

/// Spellings produced by the frozen Pakeetharan encoder in tests/reference/codec-v0.1.
#[test]
fn s_is_the_letter_la_when_it_carries_a_sign() {
    for (unicode, bamini) in [
        ("வெளி", "ntsp"),
        ("வெள்ளி", "nts;sp"),
        ("வெளியீடு", "ntspaPL"),
        ("வெளீடு", "ntsPL"),
        ("ஒளி", "xsp"),
        ("ஒள்", "xs;"),
        ("கெளா", "nfsh"),
        // No sign follows, so `s` is still the AU length mark.
        ("கௌரவம்", "nfsutk;"),
        ("ஔவை", "xsit"),
        ("பௌர்ணமி", "ngsu;zkp"),
    ] {
        for policy in [ErrorPolicy::Strict, ErrorPolicy::Preserve] {
            assert_eq!(
                bamini_to_unicode(bamini, policy).as_deref(),
                Ok(unicode),
                "{bamini}"
            );
        }
        assert_eq!(unicode_to_bamini(unicode).as_deref(), Ok(bamini));
    }
}

/// The primary source lists `h;` as a spelling of RA with pulli.
#[test]
fn h_is_the_letter_ra_when_it_carries_a_pulli() {
    for (bamini, unicode) in [
        ("mth;", "அவர்"),
        ("Ngh;", "பேர்"),
        ("Fh;", "குர்"),
        ("nfsh;", "கௌர்"),
        ("jh", "தா"),
    ] {
        assert_eq!(
            bamini_to_unicode(bamini, ErrorPolicy::Strict).as_deref(),
            Ok(unicode),
            "{bamini}"
        );
    }
}

/// `ள` with no sign still joins into the AU key, and nothing typed is guessed at.
#[test]
fn unreadable_joins_are_still_errors() {
    assert_eq!(
        unicode_to_bamini("கெள").unwrap_err(),
        "Bamini encoding is not reversible for this input"
    );
    assert_eq!(
        bamini_to_unicode("nf;", ErrorPolicy::Strict).unwrap_err(),
        "unsupported Bamini scalar at byte 2: U+003B"
    );
    assert_eq!(
        bamini_to_unicode("nf;", ErrorPolicy::Preserve).as_deref(),
        Ok("கெ;")
    );
}
