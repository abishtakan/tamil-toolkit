#![forbid(unsafe_code)]

use tamil_norm::{repair_tamil_text, RepairOptions};

#[test]
fn test_repair_duplicate_pulli() {
    let input = "\u{0B95}\u{0BCD}\u{0BCD}"; // க்்
    let res = repair_tamil_text(input, &RepairOptions::default());
    assert_eq!(res.text, "\u{0B95}\u{0BCD}"); // க்
    assert_eq!(res.diagnostics.duplicate_pulli_count, 1);
    assert_eq!(res.diagnostics.total_repairs, 1);

    // Triple pulli
    let input3 = "\u{0BA4}\u{0BCD}\u{0BCD}\u{0BCD}";
    let res3 = repair_tamil_text(input3, &RepairOptions::default());
    assert_eq!(res3.text, "\u{0BA4}\u{0BCD}");
    assert_eq!(res3.diagnostics.duplicate_pulli_count, 2);
    assert_eq!(res3.diagnostics.total_repairs, 2);
}

#[test]
fn test_repair_visual_kombu() {
    // ெ + க -> கெ
    let input_e = "\u{0BC6}\u{0B95}";
    let res_e = repair_tamil_text(input_e, &RepairOptions::default());
    assert_eq!(res_e.text, "\u{0B95}\u{0BC6}");
    assert_eq!(res_e.diagnostics.visual_kombu_count, 1);

    // ே + க -> கே
    let input_ee = "\u{0BC7}\u{0B95}";
    let res_ee = repair_tamil_text(input_ee, &RepairOptions::default());
    assert_eq!(res_ee.text, "\u{0B95}\u{0BC7}");
    assert_eq!(res_ee.diagnostics.visual_kombu_count, 1);

    // ை + க -> கை
    let input_ai = "\u{0BC8}\u{0B95}";
    let res_ai = repair_tamil_text(input_ai, &RepairOptions::default());
    assert_eq!(res_ai.text, "\u{0B95}\u{0BC8}");
    assert_eq!(res_ai.diagnostics.visual_kombu_count, 1);

    // ெ + க + ா -> கொ
    let input_o = "\u{0BC6}\u{0B95}\u{0BBE}";
    let res_o = repair_tamil_text(input_o, &RepairOptions::default());
    assert_eq!(res_o.text, "\u{0B95}\u{0BCA}");
    assert_eq!(res_o.diagnostics.visual_kombu_count, 1);

    // ே + க + ா -> கோ
    let input_oo = "\u{0BC7}\u{0B95}\u{0BBE}";
    let res_oo = repair_tamil_text(input_oo, &RepairOptions::default());
    assert_eq!(res_oo.text, "\u{0B95}\u{0BCB}");
    assert_eq!(res_oo.diagnostics.visual_kombu_count, 1);

    // ெ + க + ௗ -> கௌ
    let input_au = "\u{0BC6}\u{0B95}\u{0BD7}";
    let res_au = repair_tamil_text(input_au, &RepairOptions::default());
    assert_eq!(res_au.text, "\u{0B95}\u{0BCC}");
    assert_eq!(res_au.diagnostics.visual_kombu_count, 1);
}

#[test]
fn test_repair_soft_hyphens_and_controls() {
    let input = "த\u{00AD}மிழ்\u{0007}";
    let res = repair_tamil_text(input, &RepairOptions::default());
    assert_eq!(res.text, "தமிழ்");
    assert_eq!(res.diagnostics.stripped_control_count, 2);
    assert_eq!(res.diagnostics.total_repairs, 2);
}

#[test]
fn test_repair_joiner_preservation_and_stripping() {
    let zwj = char::from_u32(0x200D).unwrap();
    let input = format!("\u{0B95}{zwj}\u{0BCD}");
    // Default: preserves joiners
    let res_default = repair_tamil_text(&input, &RepairOptions::default());
    assert_eq!(res_default.text, input);
    assert_eq!(res_default.diagnostics.stripped_control_count, 0);

    // Opt-in: strip joiners
    let opt = RepairOptions {
        strip_joiners: true,
        ..Default::default()
    };
    let res_strip = repair_tamil_text(&input, &opt);
    assert_eq!(res_strip.text, "\u{0B95}\u{0BCD}");
    assert_eq!(res_strip.diagnostics.stripped_control_count, 1);
}

#[test]
fn test_repair_clean_text_is_idempotent() {
    let input = "தமிழ் வாழ்க!";
    let res = repair_tamil_text(input, &RepairOptions::default());
    assert_eq!(res.text, input);
    assert_eq!(res.diagnostics.total_repairs, 0);

    let res2 = repair_tamil_text(&res.text, &RepairOptions::default());
    assert_eq!(res2.text, res.text);
    assert_eq!(res2.diagnostics.total_repairs, 0);
}

#[test]
fn canonical_attached_kombus_before_consonants_are_never_flagged_or_corrupted() {
    let opts = RepairOptions::default();
    for clean in ["பல்கலைக்கழகம்", "சென்னை", "வேலை", "பெண்", "கெகா"]
    {
        let res = repair_tamil_text(clean, &opts);
        assert_eq!(res.text, clean, "clean word modified: {clean}");
        assert_eq!(
            res.diagnostics.visual_kombu_count, 0,
            "false visual kombu: {clean}"
        );
        assert_eq!(
            res.diagnostics.total_repairs, 0,
            "unexpected repair: {clean}"
        );
    }

    let r1 = repair_tamil_text("\u{0BC6}\u{0B95}", &opts);
    assert_eq!(r1.text, "\u{0B95}\u{0BC6}");
    assert_eq!(r1.diagnostics.visual_kombu_count, 1);

    let r2 = repair_tamil_text(
        "\u{0BC6}\u{0B9A}\u{0BA9}\u{0BCD}\u{0BCD}\u{0BA9}\u{0BC8}",
        &opts,
    );
    assert_eq!(r2.text, "\u{0B9A}\u{0BC6}\u{0BA9}\u{0BCD}\u{0BA9}\u{0BC8}");
    assert_eq!(r2.diagnostics.visual_kombu_count, 1);
    assert_eq!(r2.diagnostics.duplicate_pulli_count, 1);

    let r3 = repair_tamil_text("பல்\u{0BC8}க", &opts);
    assert_eq!(r3.text, "பல்கை");
    assert_eq!(r3.diagnostics.visual_kombu_count, 1);

    let r4 = repair_tamil_text("\u{0BC6}\u{0B95}\u{0BB3}\u{0BBF}", &opts);
    assert_eq!(r4.text, "கெளி");
    assert_eq!(r4.diagnostics.visual_kombu_count, 1);
}

/// Times `work` on an input and on 32 copies of its repeated part. Linear work takes about 32 times as long and
/// quadratic work about 1,000 times, so a limit of 192 leaves a sixfold margin either way. The runs alternate and
/// the quickest of each counts, so a pause on a busy machine cannot decide the result.
fn assert_linear_growth(label: &str, small: &str, large: &str, work: impl Fn(&str)) {
    let time = |text: &str| {
        let start = std::time::Instant::now();
        work(text);
        start.elapsed()
    };
    let (mut base, mut grown) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..5 {
        base = base.min(time(small));
        grown = grown.min(time(large));
    }
    assert!(
        grown < base * 192,
        "{label}: 32x the input took {grown:?} against {base:?}"
    );
}

#[test]
fn visual_order_repair_grows_linearly_with_input() {
    let opts = RepairOptions::default();
    let small = "\u{0BC6}\u{0B95}\u{0BBE} ".repeat(1_000);
    assert_linear_growth("visual order", &small, &small.repeat(32), |text| {
        assert!(!repair_tamil_text(text, &opts).text.is_empty());
    });
}

#[test]
fn stripped_characters_do_not_hide_a_visual_kombu() {
    let soft_hyphen = repair_tamil_text("\u{0BC6}\u{00AD}\u{0B95}", &RepairOptions::default());
    assert_eq!(soft_hyphen.text, "\u{0B95}\u{0BC6}");
    assert_eq!(soft_hyphen.diagnostics.visual_kombu_count, 1);
    assert_eq!(soft_hyphen.diagnostics.stripped_control_count, 1);
    assert_eq!(soft_hyphen.diagnostics.total_repairs, 2);

    let opts = RepairOptions {
        strip_joiners: true,
        ..Default::default()
    };
    let input: String = [0x0BC6, 0x200D, 0x0B95, 0x200C, 0x0BBE]
        .into_iter()
        .filter_map(char::from_u32)
        .collect();
    let joiner = repair_tamil_text(&input, &opts);
    assert_eq!(joiner.text, "\u{0B95}\u{0BCA}");
    assert_eq!(joiner.diagnostics.visual_kombu_count, 1);
    assert_eq!(joiner.diagnostics.stripped_control_count, 2);
}

#[test]
fn control_stripping_covers_every_unprintable_control_and_keeps_line_breaks() {
    for code in (0x00..0x20).chain(0x7F..0xA0) {
        let control = char::from_u32(code).unwrap();
        let input = format!("\u{0B85}{control}\u{0B86}");
        let result = repair_tamil_text(&input, &RepairOptions::default());
        // Tab plus the UAX #14 mandatory breaks LF, VT, FF, CR and NEL.
        let kept = matches!(code, 0x09..=0x0D | 0x85);
        let expected = if kept {
            input.as_str()
        } else {
            "\u{0B85}\u{0B86}"
        };
        assert_eq!(result.text, expected, "U+{code:04X}");
        assert_eq!(
            result.diagnostics.stripped_control_count,
            usize::from(!kept),
            "U+{code:04X}"
        );
    }
}

#[test]
fn partial_repair_options_use_the_documented_defaults() {
    use serde::{
        de::value::{Error, MapDeserializer},
        Deserialize,
    };
    let parse = |fields: &[(&'static str, bool)]| {
        RepairOptions::deserialize(MapDeserializer::<_, Error>::new(fields.iter().copied()))
    };
    assert_eq!(parse(&[]), Ok(RepairOptions::default()));
    assert_eq!(
        parse(&[("strip_joiners", true)]),
        Ok(RepairOptions {
            strip_joiners: true,
            ..Default::default()
        })
    );
    assert_eq!(
        parse(&[("reorder_visual_kombu", false)]),
        Ok(RepairOptions {
            reorder_visual_kombu: false,
            ..Default::default()
        })
    );
}

mod nfd_repair_validation {
    use tamil_norm::{repair_tamil_text, RepairOptions};

    const BASES: &[&str] = &[
        "\u{0b95}",
        "\u{0b99}",
        "\u{0b9a}",
        "\u{0b9e}",
        "\u{0b9f}",
        "\u{0ba3}",
        "\u{0ba4}",
        "\u{0ba8}",
        "\u{0baa}",
        "\u{0bae}",
        "\u{0baf}",
        "\u{0bb0}",
        "\u{0bb2}",
        "\u{0bb5}",
        "\u{0bb4}",
        "\u{0bb3}",
        "\u{0bb1}",
        "\u{0ba9}",
        "\u{0b9c}",
        "\u{0bb7}",
        "\u{0bb8}",
        "\u{0bb9}",
        "\u{0b95}\u{0bcd}\u{0bb7}",
    ];

    fn scalars(codes: &[u32]) -> String {
        codes.iter().filter_map(|&c| char::from_u32(c)).collect()
    }

    const SPLIT_VOWELS: &[(u32, [u32; 2])] = &[
        (0x0bca, [0x0bc6, 0x0bbe]),
        (0x0bcb, [0x0bc7, 0x0bbe]),
        (0x0bcc, [0x0bc6, 0x0bd7]),
    ];

    #[test]
    fn nfd_vs_nfc_23_consonant_repair_sweep() {
        let opts = RepairOptions::default();
        for base in BASES {
            for &(nfc_c, ref nfd_codes) in SPLIT_VOWELS {
                let nfc = format!("{base}{}", char::from_u32(nfc_c).unwrap());
                let nfd = format!("{base}{}", scalars(nfd_codes));
                let r_nfc = repair_tamil_text(&nfc, &opts);
                let r_nfd = repair_tamil_text(&nfd, &opts);
                assert_eq!(r_nfc.text, r_nfd.text);
                assert_eq!(
                    r_nfc.diagnostics.total_repairs,
                    r_nfd.diagnostics.total_repairs
                );
                assert_eq!(r_nfc.text, nfc);
                assert_eq!(r_nfc.diagnostics.total_repairs, 0);
            }
        }
    }

    #[test]
    fn repair_default_preserves_zwj_zwnj() {
        let s = scalars(&[0x0bb4, 0x0bcd, 0x200c, 0x0b95, 0x0bcd, 0x0bb7, 0x200d]);
        let res = repair_tamil_text(&s, &RepairOptions::default());
        assert_eq!(res.text, s);
        assert_eq!(res.diagnostics.stripped_control_count, 0);
        assert_eq!(res.diagnostics.total_repairs, 0);
    }
}
