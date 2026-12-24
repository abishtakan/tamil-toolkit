#![forbid(unsafe_code)]

use tamil_norm::{fold_for_search, FoldingProfile};

#[test]
fn test_mayangoli_lateral_folding() {
    // பழம் (fruit) vs பலம் (strength) vs பளம் -> பலம்
    assert_eq!(fold_for_search("பழம்", FoldingProfile::Mayangoli), "பலம்");
    assert_eq!(fold_for_search("பளம்", FoldingProfile::Mayangoli), "பலம்");
    assert_eq!(fold_for_search("பலம்", FoldingProfile::Mayangoli), "பலம்");

    // வெள்ளம் (flood) vs வெல்லம் (jaggery) -> வெல்லம்
    assert_eq!(fold_for_search("வெள்ளம்", FoldingProfile::Mayangoli), "வெல்லம்");
    assert_eq!(fold_for_search("வெல்லம்", FoldingProfile::Mayangoli), "வெல்லம்");

    // கிளி (parrot) vs கிலி (fear) -> கிலி
    assert_eq!(fold_for_search("கிளி", FoldingProfile::Mayangoli), "கிலி");
}

#[test]
fn test_mayangoli_nasal_folding() {
    // மணம் (fragrance) vs மனம் (mind) -> மனம்
    assert_eq!(fold_for_search("மணம்", FoldingProfile::Mayangoli), "மனம்");
    assert_eq!(fold_for_search("மனம்", FoldingProfile::Mayangoli), "மனம்");

    // கண் (eye) -> கன்
    assert_eq!(fold_for_search("கண்", FoldingProfile::Mayangoli), "கன்");

    // Dental ந is preserved by default
    assert_eq!(
        fold_for_search("நன்றி", FoldingProfile::Mayangoli),
        "நன்ரி" // dental ந kept, hard ற -> medial ர
    );
}

#[test]
fn test_mayangoli_rhotic_folding() {
    // கறி (curry) vs கரி (charcoal) -> கரி
    assert_eq!(fold_for_search("கறி", FoldingProfile::Mayangoli), "கரி");
    assert_eq!(fold_for_search("கரி", FoldingProfile::Mayangoli), "கரி");

    // பறை -> பரை
    assert_eq!(fold_for_search("பறை", FoldingProfile::Mayangoli), "பரை");
}

#[test]
fn test_grantha_folding() {
    // ஸ, ஷ -> ச
    assert_eq!(fold_for_search("சந்தோஷம்", FoldingProfile::Grantha), "சந்தோசம்");
    assert_eq!(fold_for_search("கஷ்டம்", FoldingProfile::Grantha), "கச்டம்");

    // ஜ -> ச
    assert_eq!(fold_for_search("ராஜா", FoldingProfile::Grantha), "ராசா");

    // ஹ -> க
    assert_eq!(fold_for_search("மஹால்", FoldingProfile::Grantha), "மகால்");

    // க்ஷ -> ச (க்ஷ் -> ச்)
    assert_eq!(fold_for_search("லக்ஷ்மி", FoldingProfile::Grantha), "லச்மி");
    assert_eq!(fold_for_search("மோக்ஷம்", FoldingProfile::Grantha), "மோசம்");

    // ஸ்ரீ -> சீ
    assert_eq!(fold_for_search("ஸ்ரீலங்கா", FoldingProfile::Grantha), "சீலங்கா");
}

#[test]
fn test_comprehensive_folding() {
    let input = "  ஸ்ரீ  லக்ஷ்மி   Pazham!  ";
    let folded = fold_for_search(input, FoldingProfile::Comprehensive);
    assert_eq!(folded, "சீ லச்மி pazham!");
}

#[test]
fn canonically_equivalent_text_folds_to_the_same_key() {
    let text =
        |codes: &[u32]| -> String { codes.iter().filter_map(|&c| char::from_u32(c)).collect() };
    for (composed, decomposed) in [
        (text(&[0x00C9]), text(&[0x45, 0x0301])),
        (text(&[0x212A]), text(&[0x4B])),
        (text(&[0x1E94]), text(&[0x5A, 0x0331])),
        (text(&[0x0B94]), text(&[0x0B92, 0x0BD7])),
    ] {
        for profile in [
            FoldingProfile::Mayangoli,
            FoldingProfile::Grantha,
            FoldingProfile::Comprehensive,
        ] {
            let key = fold_for_search(&composed, profile);
            assert_eq!(key, fold_for_search(&decomposed, profile), "{profile:?}");
            assert_eq!(key, fold_for_search(&key, profile), "{profile:?}");
        }
    }
    // FR-011 lowercases ASCII only, whichever canonical form arrives.
    let key = fold_for_search(&text(&[0x43, 0x45, 0x0301]), FoldingProfile::Comprehensive);
    assert_eq!(key, text(&[0x63, 0x00C9]));
}

#[test]
fn a_trailing_joiner_neither_blocks_folding_nor_disappears() {
    let [zwnj, zwj] = [0x200C, 0x200D].map(|code| char::from_u32(code).unwrap().to_string());
    for joiners in [zwnj.clone(), zwj.clone(), zwnj + &zwj] {
        for (letter, folded, profile) in [
            ("ழ்", "ல்", FoldingProfile::Mayangoli),
            ("ளி", "லி", FoldingProfile::Mayangoli),
            ("ண்", "ன்", FoldingProfile::Comprehensive),
            ("ஜா", "சா", FoldingProfile::Grantha),
            ("க்ஷ", "ச", FoldingProfile::Grantha),
            ("ஸ்ரீ", "சீ", FoldingProfile::Comprehensive),
            ("A", "a", FoldingProfile::Comprehensive),
        ] {
            assert_eq!(
                fold_for_search(&format!("{letter}{joiners}க"), profile),
                format!("{folded}{joiners}க"),
                "{letter:?} {joiners:?} {profile:?}"
            );
        }
    }
}

mod nfd_folding_validation {
    use tamil_norm::{fold_for_search, FoldingProfile};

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
    fn nfd_vs_nfc_23_consonant_sweep_across_all_profiles() {
        for base in BASES {
            for &(nfc_c, ref nfd_codes) in SPLIT_VOWELS {
                let nfc = format!("{base}{}", char::from_u32(nfc_c).unwrap());
                let nfd = format!("{base}{}", scalars(nfd_codes));
                for profile in [
                    FoldingProfile::Mayangoli,
                    FoldingProfile::Grantha,
                    FoldingProfile::Comprehensive,
                ] {
                    assert_eq!(
                        fold_for_search(&nfc, profile),
                        fold_for_search(&nfd, profile),
                        "mismatch for {nfc:?} vs {nfd:?} under {profile:?}"
                    );
                }
            }
        }
    }
}
