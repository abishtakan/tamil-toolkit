//! Closed-class pronoun recovery across TN/SL literary and classical forms.

use tamil_core::compose_uyirmei;
use tamil_punarchi::is_thanikkuril_otru;
use tamil_punarchi::phonology::unit_vowel;
use tamil_punarchi::tables::{in_closed_class, oblique_forms};

use super::units::{
    allows_dative_kku, join_units, peel_suffix_units, push_rule, segment_from_span, span_of_units,
    UnitNode, UnitSpan,
};
use super::{
    build_nominal_candidate, chariyai_in_allows_case, peel_chariyai_in_units, NominalCandidate,
    OuterSlice,
};
use crate::tables::{self, RuleRow, RuleValue};
use crate::{CaseTag, MorphemeSegment, MorphemeSlot, NumberTag, PosTag, StemSource};

const U: &str = "\u{0B89}";
const AI: &str = "\u{0B90}";
const T_MEI: &str = "\u{0BA4}\u{0BCD}";
const Y_MEI: &str = "\u{0BAF}\u{0BCD}";
const V_MEI: &str = "\u{0BB5}\u{0BCD}";
const AN_CHARIYAI: &str = "\u{0B85}\u{0BA9}\u{0BCD}";
const AR_CHARIYAI: &str = "\u{0B85}\u{0BB1}\u{0BCD}";
const ARRU_CHARIYAI: &str = "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}";
const NAAN: &str = "\u{0BA8}\u{0BBE}\u{0BA9}\u{0BCD}";
const ELLAAM: &str = "\u{0B8E}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BBE}\u{0BAE}\u{0BCD}";
const ELLAA: &str = "\u{0B8E}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BBE}";

pub(super) fn collect_pronoun_candidates(
    nfc_surface: &str,
    slice: &OuterSlice<'_>,
    out: &mut Vec<NominalCandidate>,
) {
    let post_governs = slice.postposition.as_ref().map(|p| p.governs_case);

    // 1. Bare nominative pronoun (unhosted or nominative-governing postposition, no overt case).
    if slice.case.is_none() && matches!(post_governs, None | Some("nominative")) {
        if let Some(row) = tables::pronoun(&slice.stem_text) {
            out.extend(emit_bare_pronoun(
                nfc_surface,
                slice,
                row,
                &slice.stem_units,
                None,
            ));
        } else if post_governs.is_some() {
            // A glide joins the pronoun to `அற்ற`/`இல்லாத` (`அவையற்ற`, `அதுவில்லாத`).
            if let Some((glide, host, rule)) = split_glide(&slice.stem_units) {
                if let Some(row) = tables::pronoun(&join_units(host)) {
                    let link = Some((glide, rule));
                    out.extend(emit_bare_pronoun(nfc_surface, slice, row, host, link));
                }
            }
        }
        // Bare genitive override (`அதன்`, `இதன்`, `எதன்`) when unhosted.
        if post_governs.is_none() {
            if let Some(cand) = emit_bare_genitive_demonstrative(nfc_surface, slice) {
                out.push(cand);
            }
        }
        return;
    }

    // Bare genitive demonstrative (`அதன்`, `இதன்`, `எதன்`) before an oblique-governing postposition.
    let matched_bare_genitive = if slice.case.is_none() && post_governs == Some("oblique") {
        if let Some(cand) = emit_bare_genitive_demonstrative(nfc_surface, slice) {
            out.push(cand);
            true
        } else {
            false
        }
    } else {
        false
    };

    // 2. Oblique / case-inflected pronoun.
    // 2a. Plural neuter demonstratives with `அற்று` (`அவை`, `இவை`, `எவை`, `எல்லாம்`).
    collect_arru_pronouns(nfc_surface, slice, out);

    // 2b. Singular neuter demonstratives with `அன்` (`அது`, `இது`, `எது`).
    collect_an_pronouns(nfc_surface, slice, out);

    // 2c. Direct `mutriyalugaram_elision` on `அது`/`இது`/`எது` (`அதை`, `அதில்`, `அதால்`).
    collect_elided_u_pronouns(nfc_surface, slice, out);

    // 2d. Closed-class oblique stems (with optional `thanikkuril_otru` doubling).
    collect_oblique_stem_pronouns(nfc_surface, slice, matched_bare_genitive, out);
}

fn pronoun_number(row: RuleRow) -> NumberTag {
    match row.text("number") {
        Some("plural") => NumberTag::Plural,
        _ => NumberTag::Singular,
    }
}

fn pronoun_gloss(row: RuleRow, is_oblique: bool, is_analysis_only: bool) -> String {
    let lemma = row.text("lemma").unwrap_or("");
    if lemma == ELLAAM {
        return "pronoun_all_neut".to_owned();
    }
    if row.flag("reflexive") == Some(true) {
        let num = if pronoun_number(row) == NumberTag::Plural {
            "3pl"
        } else {
            "3sg"
        };
        return if is_oblique {
            format!("oblique_pronoun_{num}_refl")
        } else {
            format!("pronoun_reflexive_{num}")
        };
    }

    let person = row.number("person").unwrap_or(3);
    let num = if pronoun_number(row) == NumberTag::Plural {
        "pl"
    } else {
        "sg"
    };
    let mut tag = format!("{person}{num}");
    match row.text("clusivity") {
        Some("inclusive") => tag.push_str("_incl"),
        Some("exclusive") => tag.push_str("_excl"),
        _ => {}
    }
    match row.text("gender") {
        Some("masculine") => tag.push_str("_masc"),
        Some("feminine") => tag.push_str("_fem"),
        Some("neuter") => tag.push_str("_neut"),
        Some("epicene") if person == 2 && row.text("dialect_tag") == Some("SL") => {
            tag.push_str("_hon");
        }
        _ => {}
    }
    if !is_oblique && lemma.starts_with('\u{0B87}') && row.text("gender") == Some("neuter") {
        tag.push_str("_prox");
    } else if !is_oblique && lemma.starts_with('\u{0B8E}') && row.text("gender") == Some("neuter") {
        tag.push_str("_interr");
    }

    let prefix = if is_oblique {
        "oblique_pronoun_"
    } else {
        "pronoun_"
    };
    let suffix = if is_analysis_only { "_classical" } else { "" };
    format!("{prefix}{tag}{suffix}")
}

/// Split a Nannul 162 glide fused with the next vowel off the end of `units`.
fn split_glide(units: &[UnitNode]) -> Option<(&UnitNode, &[UnitNode], &'static str)> {
    let (glide, host) = units.split_last()?;
    let vowel = unit_vowel(&host.last()?.text)?;
    let front = matches!(vowel.as_str(), "\u{0B87}" | "\u{0B88}" | "\u{0B90}");
    let rule = match glide.text.as_str() {
        Y_MEI if front => "nannool_162_udambadumei_y",
        V_MEI if !front => "nannool_162_udambadumei_v",
        _ => return None,
    };
    glide.fused_right.then_some((glide, host, rule))
}

fn emit_bare_pronoun(
    nfc_surface: &str,
    slice: &OuterSlice<'_>,
    row: RuleRow,
    host: &[UnitNode],
    glide: Option<(&UnitNode, &'static str)>,
) -> Option<NominalCandidate> {
    let lemma = row.text("lemma")?;
    let span = span_of_units(host)?;
    let pakuti = segment_from_span(
        MorphemeSlot::Pakuti,
        lemma,
        nfc_surface,
        pronoun_gloss(row, false, false),
        span,
    );
    let mut segments = vec![pakuti];
    let mut rules = Vec::new();
    if let Some((glide, rule)) = glide {
        segments.push(segment_from_span(
            MorphemeSlot::Sandhi,
            glide.text.clone(),
            nfc_surface,
            rule.trim_start_matches("nannool_162_"),
            span_of_units(std::slice::from_ref(glide))?,
        ));
        push_rule(&mut rules, rule);
        push_rule(&mut rules, "nannool_204_udalmel_uyir");
    } else if span.fused_right {
        push_rule(&mut rules, "nannool_204_udalmel_uyir");
    }
    Some(build_nominal_candidate(
        nfc_surface,
        lemma.to_owned(),
        PosTag::Pronoun,
        StemSource::ClosedClass,
        pronoun_number(row),
        1,
        CaseTag::Nominative,
        segments,
        rules,
        slice,
        false,
        true,
    ))
}

fn emit_bare_genitive_demonstrative(
    nfc_surface: &str,
    slice: &OuterSlice<'_>,
) -> Option<NominalCandidate> {
    if slice.stem_units.len() < 3 {
        return None;
    }
    let last_text = &slice.stem_units[slice.stem_units.len() - 1].text;
    if last_text != "\u{0BA9}\u{0BCD}" {
        return None;
    }
    let mut matched = None;
    for row in tables::PRONOUN.iter().copied() {
        let Some(lemma) = row.text("lemma") else {
            continue;
        };
        if !in_closed_class("demonstrative_u_stems", lemma) {
            continue;
        }
        if let Some(RuleValue::Table(overrides)) = row.field("case_overrides") {
            let is_gen = overrides.iter().any(|(k, v)| {
                *k == "genitive" && matches!(v, RuleValue::Text(s) if *s == slice.stem_text)
            });
            if is_gen {
                matched = Some(row);
                break;
            }
        }
    }
    let row = matched?;
    let lemma = row.text("lemma")?;
    let (rem, an_span) = peel_suffix_units(&slice.stem_units, AN_CHARIYAI)?;
    if !an_span.fused_left {
        return None;
    }
    let pakuti_span = span_of_units(&rem)?;
    let pakuti = segment_from_span(
        MorphemeSlot::Pakuti,
        lemma,
        nfc_surface,
        pronoun_gloss(row, false, false),
        pakuti_span,
    );
    let case_seg = segment_from_span(
        MorphemeSlot::Case,
        AN_CHARIYAI,
        nfc_surface,
        "genitive",
        an_span,
    );
    let mut rules = Vec::new();
    push_rule(&mut rules, "nannool_244_chariyai_an");
    push_rule(&mut rules, "nannool_164_mutriyalugaram_elision");
    push_rule(&mut rules, "nannool_204_udalmel_uyir");
    Some(build_nominal_candidate(
        nfc_surface,
        lemma.to_owned(),
        PosTag::Pronoun,
        StemSource::ClosedClass,
        pronoun_number(row),
        6,
        CaseTag::Genitive,
        vec![pakuti, case_seg],
        rules,
        slice,
        false,
        true,
    ))
}

fn collect_arru_pronouns(
    nfc_surface: &str,
    slice: &OuterSlice<'_>,
    out: &mut Vec<NominalCandidate>,
) {
    let case_info = slice.case.as_ref();
    let requires_oblique = case_info.is_none_or(|c| c.requires_singular_oblique)
        || case_info.is_some_and(|c| c.id == "case_4_kku");
    if !requires_oblique {
        return;
    }

    let mut branches: Vec<(Vec<UnitNode>, Option<MorphemeSegment>, Vec<String>)> =
        vec![(slice.stem_units.clone(), None, Vec::new())];
    if let Some(c) = case_info {
        if chariyai_in_allows_case(c) {
            if let Some((rem, seg, in_rules)) =
                peel_chariyai_in_units(nfc_surface, &slice.stem_units, c.id)
            {
                branches.push((rem, Some(seg), in_rules));
            }
        }
    }

    for (units_before_arru, chariyai_in_seg, in_rules) in branches {
        let Some((rem_units, arru_span)) = peel_suffix_units(&units_before_arru, ARRU_CHARIYAI)
        else {
            continue;
        };
        let Some(last) = rem_units.last() else {
            continue;
        };
        if !last.fused_right || last.text != V_MEI {
            continue;
        }
        let has_um_clitic = slice
            .clitic_candidate
            .clitics
            .iter()
            .any(|c| c.form == "\u{0B89}\u{0BAE}\u{0BCD}");

        // Path 1: `எல்லாம்` -> `எல்லா` + `வ்` + `அற்று`
        let before_v = &rem_units[..rem_units.len() - 1];
        if !before_v.is_empty() && join_units(before_v) == ELLAA {
            if let Some(row) = tables::pronoun(ELLAAM) {
                let mut pakuti_units = before_v.to_vec();
                if let Some(u) = pakuti_units.last_mut() {
                    u.fused_right = false;
                }
                if let (Some(pakuti_span), Some(v_span)) = (
                    span_of_units(&pakuti_units),
                    span_of_units(std::slice::from_ref(last)),
                ) {
                    let mut v_span = v_span;
                    v_span.fused_left = false;
                    v_span.fused_right = true;
                    let mut segments = vec![
                        segment_from_span(
                            MorphemeSlot::Pakuti,
                            ELLAAM,
                            nfc_surface,
                            pronoun_gloss(row, false, false),
                            pakuti_span,
                        ),
                        segment_from_span(
                            MorphemeSlot::Sandhi,
                            V_MEI,
                            nfc_surface,
                            "udambadumei_v",
                            v_span,
                        ),
                        segment_from_span(
                            MorphemeSlot::Chariyai,
                            ARRU_CHARIYAI,
                            nfc_surface,
                            "chariyai_arru",
                            arru_span,
                        ),
                    ];
                    if let Some(in_seg) = chariyai_in_seg.clone() {
                        segments.push(in_seg);
                    }
                    let mut rules = vec![
                        "nannool_219_magara_elision".to_owned(),
                        "nannool_162_udambadumei_v".to_owned(),
                        if has_um_clitic {
                            "nannool_245_ellaam_arru_um".to_owned()
                        } else {
                            "nannool_244_chariyai_arru".to_owned()
                        },
                    ];
                    if arru_span.fused_right {
                        push_rule(&mut rules, "nannool_164_kurriyalugaram_elision");
                    }
                    rules.extend(in_rules.clone());
                    push_inflected_pronoun(
                        nfc_surface,
                        slice,
                        row,
                        segments,
                        rules,
                        false,
                        true,
                        out,
                    );
                }
            }
        }

        // Path 2: `அவை` / `இவை` / `எவை` (`அவ்` + `அற்று`)
        let v_stem = join_units(&rem_units);
        if in_closed_class("demonstrative_v_stems", &v_stem) {
            if let Ok(vai_unit) = compose_uyirmei(V_MEI, AI) {
                let prefix = join_units(before_v);
                let candidate_lemma = format!("{prefix}{vai_unit}");
                if let Some(row) = tables::pronoun(&candidate_lemma) {
                    if let Some(pakuti_span) = span_of_units(&rem_units) {
                        let mut segments = vec![
                            segment_from_span(
                                MorphemeSlot::Pakuti,
                                candidate_lemma.clone(),
                                nfc_surface,
                                pronoun_gloss(row, false, false),
                                pakuti_span,
                            ),
                            segment_from_span(
                                MorphemeSlot::Chariyai,
                                ARRU_CHARIYAI,
                                nfc_surface,
                                "chariyai_arru",
                                arru_span,
                            ),
                        ];
                        if let Some(in_seg) = chariyai_in_seg.clone() {
                            segments.push(in_seg);
                        }
                        let mut rules = vec!["nannool_244_chariyai_arru".to_owned()];
                        if arru_span.fused_right {
                            push_rule(&mut rules, "nannool_164_kurriyalugaram_elision");
                        }
                        rules.extend(in_rules.clone());
                        push_inflected_pronoun(
                            nfc_surface,
                            slice,
                            row,
                            segments,
                            rules,
                            false,
                            true,
                            out,
                        );
                    }
                }
            }
        }
    }
}

fn is_neuter_u_demonstrative(lemma: &str) -> bool {
    in_closed_class("demonstrative_u_stems", lemma)
        || in_closed_class("mutriyalugaram_elision_stems", lemma)
        || tables::pronoun(lemma).is_some_and(|r| {
            r.text("number") == Some("singular")
                && r.text("gender") == Some("neuter")
                && lemma.ends_with("\u{0BA4}\u{0BC1}")
        })
}

fn collect_an_pronouns(nfc_surface: &str, slice: &OuterSlice<'_>, out: &mut Vec<NominalCandidate>) {
    let Some(case_info) = slice.case.as_ref() else {
        return;
    };
    let is_ku = case_info.id == "case_4_ku";
    if !is_ku && !case_info.requires_singular_oblique {
        return;
    }
    let target_an = if is_ku { AR_CHARIYAI } else { AN_CHARIYAI };
    let Some((rem_units, an_span)) = peel_suffix_units(&slice.stem_units, target_an) else {
        return;
    };
    let Some(last) = rem_units.last() else {
        return;
    };
    if !last.fused_right || last.text != T_MEI {
        return;
    }
    let Ok(tu_unit) = compose_uyirmei(T_MEI, U) else {
        return;
    };
    let prefix = join_units(&rem_units[..rem_units.len() - 1]);
    let candidate_lemma = format!("{prefix}{tu_unit}");
    if !is_neuter_u_demonstrative(&candidate_lemma) {
        return;
    }
    let Some(row) = tables::pronoun(&candidate_lemma) else {
        return;
    };
    let Some(pakuti_span) = span_of_units(&rem_units) else {
        return;
    };

    let segments = vec![
        segment_from_span(
            MorphemeSlot::Pakuti,
            candidate_lemma,
            nfc_surface,
            pronoun_gloss(row, false, false),
            pakuti_span,
        ),
        segment_from_span(
            MorphemeSlot::Chariyai,
            AN_CHARIYAI,
            nfc_surface,
            "chariyai_an",
            an_span,
        ),
    ];
    let mut rules = vec![
        "nannool_244_chariyai_an".to_owned(),
        "nannool_164_mutriyalugaram_elision".to_owned(),
    ];
    if an_span.fused_left || an_span.fused_right {
        push_rule(&mut rules, "nannool_204_udalmel_uyir");
    }
    if is_ku {
        push_rule(&mut rules, "nannool_209_nna_na_vetrumai_stop");
    }
    push_inflected_pronoun(nfc_surface, slice, row, segments, rules, false, true, out);
}

fn collect_elided_u_pronouns(
    nfc_surface: &str,
    slice: &OuterSlice<'_>,
    out: &mut Vec<NominalCandidate>,
) {
    let Some(case_info) = slice.case.as_ref() else {
        return;
    };
    if !case_info.requires_singular_oblique {
        return;
    }
    let Some(last) = slice.stem_units.last() else {
        return;
    };
    if !last.fused_right || last.text != T_MEI {
        return;
    }
    let Ok(tu_unit) = compose_uyirmei(T_MEI, U) else {
        return;
    };
    let prefix = join_units(&slice.stem_units[..slice.stem_units.len() - 1]);
    let candidate_lemma = format!("{prefix}{tu_unit}");
    if !is_neuter_u_demonstrative(&candidate_lemma) {
        return;
    }
    let Some(row) = tables::pronoun(&candidate_lemma) else {
        return;
    };
    let Some(pakuti_span) = span_of_units(&slice.stem_units) else {
        return;
    };
    let segments = vec![segment_from_span(
        MorphemeSlot::Pakuti,
        candidate_lemma,
        nfc_surface,
        pronoun_gloss(row, false, false),
        pakuti_span,
    )];
    let rules = vec![
        "nannool_164_mutriyalugaram_elision".to_owned(),
        "nannool_204_udalmel_uyir".to_owned(),
    ];
    push_inflected_pronoun(nfc_surface, slice, row, segments, rules, false, true, out);
}

fn collect_oblique_stem_pronouns(
    nfc_surface: &str,
    slice: &OuterSlice<'_>,
    matched_bare_genitive: bool,
    out: &mut Vec<NominalCandidate>,
) {
    let case_id = slice.case.as_ref().map(|c| c.id);
    if case_id == Some("case_4_ku") {
        // Sutra 247 pronouns use `அக்கு` (`case_4_akku`) or `உக்கு` (`case_4_ukku`), not bare `-கு`.
        return;
    }
    let post_governs_oblique_without_case = slice.case.is_none()
        && slice
            .postposition
            .as_ref()
            .is_some_and(|p| p.governs_case == "oblique");

    let vowel_boundary = slice.stem_units.last().is_some_and(|u| u.fused_right);
    struct ObliqueStemCandidate {
        text: String,
        units: Vec<UnitNode>,
        otru_sandhi: Option<(UnitNode, String)>,
    }
    // Nannul 205 doubles a short monosyllabic stem before a vowel (`என்னை`), so an undoubled
    // stem there is no oblique. Datives and genitives (`எனக்கு`, `எனது`) do not double.
    let must_double = vowel_boundary
        && is_thanikkuril_otru(&slice.stem_text)
        && !slice
            .case
            .as_ref()
            .is_some_and(|c| matches!(c.case_tag, CaseTag::Dative | CaseTag::Genitive));
    let mut stem_candidates = Vec::new();
    if !must_double {
        stem_candidates.push(ObliqueStemCandidate {
            text: slice.stem_text.clone(),
            units: slice.stem_units.clone(),
            otru_sandhi: None,
        });
    }

    // *Thanikkuril Otru* doubled coda (`என்` + `ன்` + `ஐ` = `என்னை`).
    if vowel_boundary
        && slice.stem_units.len() >= 3
        && !matches!(case_id, Some("case_4_akku" | "case_6_atu"))
    {
        let last = &slice.stem_units[slice.stem_units.len() - 1];
        let prev = &slice.stem_units[slice.stem_units.len() - 2];
        if last.text == prev.text {
            let base_units = slice.stem_units[..slice.stem_units.len() - 1].to_vec();
            let base_text = join_units(&base_units);
            if is_thanikkuril_otru(&base_text) {
                stem_candidates.push(ObliqueStemCandidate {
                    text: base_text,
                    units: base_units,
                    otru_sandhi: Some((last.clone(), last.text.clone())),
                });
            }
        }
    }

    for ObliqueStemCandidate {
        text: oblique_text,
        units: mut pakuti_units,
        otru_sandhi,
    } in stem_candidates
    {
        for row in tables::PRONOUN.iter().copied() {
            let Some(lemma) = row.text("lemma") else {
                continue;
            };
            let in_std = row.texts("oblique_stems").any(|s| s == oblique_text);
            let in_ao = row
                .texts("analysis_only_obliques")
                .any(|s| s == oblique_text);
            if !in_std && !in_ao {
                continue;
            }
            if case_id == Some("case_4_akku")
                && !oblique_forms("pronoun_oblique_stems", lemma)
                    .is_some_and(|forms| forms.contains(&oblique_text.as_str()))
            {
                continue;
            }
            if case_id == Some("case_4_kku")
                && (oblique_text != lemma || !allows_dative_kku(&pakuti_units, &oblique_text))
            {
                continue;
            }
            if post_governs_oblique_without_case {
                if matched_bare_genitive && in_closed_class("demonstrative_u_stems", lemma) {
                    continue;
                }
                // Enforce declared/surface oblique grammar when an oblique postposition lacks a case:
                // reject nominative citation forms whenever the pronoun has distinct oblique stems,
                // and avoid duplicating `அற்று` or truncated demonstrative stems before consonant postpositions.
                if oblique_text == lemma && row.texts("oblique_stems").any(|s| s != lemma) {
                    continue;
                }
                if oblique_text.ends_with(ARRU_CHARIYAI)
                    || (in_closed_class("demonstrative_u_stems", lemma)
                        && !oblique_text.ends_with("\u{0BA9}\u{0BCD}"))
                {
                    continue;
                }
            }

            if otru_sandhi.is_some() {
                if let Some(u) = pakuti_units.last_mut() {
                    u.fused_right = false;
                }
            }
            let Some(pakuti_span) = span_of_units(&pakuti_units) else {
                continue;
            };
            let is_oblique = oblique_text != lemma;
            let is_ao_oblique = in_ao;

            let mut segments = vec![segment_from_span(
                MorphemeSlot::Pakuti,
                oblique_text.clone(),
                nfc_surface,
                pronoun_gloss(row, is_oblique, is_ao_oblique),
                pakuti_span,
            )];
            let mut rules = Vec::new();
            if is_oblique
                && oblique_forms("pronoun_oblique_stems", lemma)
                    .is_some_and(|forms| forms.contains(&oblique_text.as_str()))
            {
                if lemma == NAAN {
                    push_rule(&mut rules, "nannool_247_pronoun_naan_extended");
                } else {
                    push_rule(&mut rules, "nannool_247_pronoun_oblique");
                }
            }
            if let Some((sandhi_node, mei)) = otru_sandhi.clone() {
                let s_span = UnitSpan {
                    start_byte: sandhi_node.start_byte,
                    end_byte: sandhi_node.end_byte,
                    start_unit: sandhi_node.orig_unit,
                    end_unit: sandhi_node.orig_unit + 1,
                    fused_left: false,
                    fused_right: true,
                };
                segments.push(segment_from_span(
                    MorphemeSlot::Sandhi,
                    mei,
                    nfc_surface,
                    "thanikkuril_otru",
                    s_span,
                ));
                push_rule(&mut rules, "nannool_205_thanikkuril_otru");
            }
            if case_id == Some("case_4_kku") {
                let rule = if oblique_text.ends_with("\u{0BAF}\u{0BCD}")
                    || oblique_text.ends_with("\u{0BB0}\u{0BCD}")
                    || oblique_text.ends_with("\u{0BB4}\u{0BCD}")
                {
                    "nannool_224_ya_ra_zha_valimigal"
                } else {
                    "nannool_165_valimigal"
                };
                push_rule(&mut rules, rule);
            }

            let exact_override = is_case_override(
                row,
                slice.case.as_ref().map(|c| c.case_tag),
                &slice.case_host_text,
            );
            push_inflected_pronoun(
                nfc_surface,
                slice,
                row,
                segments,
                rules,
                is_ao_oblique,
                exact_override || !is_ao_oblique,
                out,
            );
        }
    }
}

fn is_case_override(row: RuleRow, case_tag: Option<CaseTag>, inflected_surface: &str) -> bool {
    let Some(tag) = case_tag else {
        return false;
    };
    let name = match tag {
        CaseTag::Accusative => "accusative",
        CaseTag::Dative => "dative",
        CaseTag::Genitive => "genitive",
        CaseTag::Locative => "locative",
        _ => return false,
    };
    let Some(RuleValue::Table(overrides)) = row.field("case_overrides") else {
        return false;
    };
    overrides
        .iter()
        .any(|(k, v)| *k == name && matches!(v, RuleValue::Text(s) if *s == inflected_surface))
}

#[allow(clippy::too_many_arguments)]
fn push_inflected_pronoun(
    nfc_surface: &str,
    slice: &OuterSlice<'_>,
    row: RuleRow,
    segments: Vec<MorphemeSegment>,
    rules: Vec<String>,
    analysis_only_stem: bool,
    exact_construction: bool,
    out: &mut Vec<NominalCandidate>,
) {
    let Some(lemma) = row.text("lemma") else {
        return;
    };
    let (case_number, case_tag, case_ao) = match slice.case.as_ref() {
        Some(c) => (c.case_number, c.case_tag, c.analysis_only),
        None => (1, CaseTag::Nominative, false),
    };
    out.push(build_nominal_candidate(
        nfc_surface,
        lemma.to_owned(),
        PosTag::Pronoun,
        StemSource::ClosedClass,
        pronoun_number(row),
        case_number,
        case_tag,
        segments,
        rules,
        slice,
        analysis_only_stem || case_ao,
        exact_construction,
    ));
}
