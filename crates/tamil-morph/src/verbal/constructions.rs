//! Construction-specific 6-part *Pagu-padham* verbal stem and inflection analyzers
//! (`senthamizh-v1`).
//!
//! All paradigm classes, PNG endings, negative/non-finite/modal/optative/imperative rules,
//! nominalizer heads, defective cells, and irregular principal parts are read from
//! `crate::stem::verb::verb_index()` and `crate::tables`.

use std::collections::BTreeMap;

use tamil_core::{compose_uyirmei, is_mei, split_uyirmei, Letters};
use tamil_lexicon::LexiconStore;
use tamil_punarchi::phonology::{is_native_mei, unit_vowel};
use tamil_punarchi::{classify_ugaram, is_thanikkuril_otru};

use crate::clitic::{CliticCandidate, SearchBudget};
use crate::lexicon_bridge::{LexiconBudget, VerbClassResolution};
use crate::nominal::units::{
    collect_units, join_units, peel_suffix_units, push_rule, segment_from_span, span_of_units,
    UnitNode, UnitSpan,
};
use crate::nominal::{
    append_slice_and_clitics, chariyai_in_allows_case, peel_chariyai_in_units, peel_outer_slices,
    OuterSlice,
};
use crate::stem::verb::{
    cached_resolve, degeminate_class4_past_stem, graul_class_of, has_unique_subclass,
    is_stop_mutating_class, is_valid_verb_lemma, lemma_phonology_fits_subclass,
    replace_trailing_unit, synthesize_class3_past_stem, IrregularEntry, VerbIndex,
};
use crate::tables::{self};
use crate::{
    AnalysisEvidence, CaseTag, GrammaticalFeatures, MoodTag, MorphAnalysis, MorphemeSegment,
    MorphemeSlot, NumberTag, PngTag, Polarity, PosTag, StemSource, TenseTag, VerbClassInfo,
    VerbSubClass, VerbalConstruction,
};

const U: &str = "\u{0B89}";
const A: &str = "\u{0B85}";
const AA: &str = "\u{0B86}";
const I: &str = "\u{0B87}";
const AI: &str = "\u{0B90}";
const UM: &str = "\u{0B89}\u{0BAE}\u{0BCD}";
const K_MEI: &str = "\u{0B95}\u{0BCD}";
const M_MEI: &str = "\u{0BAE}\u{0BCD}";
const T_MEI: &str = "\u{0BA4}\u{0BCD}";
const TT_MEI: &str = "\u{0B9F}\u{0BCD}";
const NN_MEI: &str = "\u{0BA3}\u{0BCD}";
const N_MEI: &str = "\u{0BA9}\u{0BCD}";
const ND_MEI: &str = "\u{0BA8}\u{0BCD}";
const P_MEI: &str = "\u{0BAA}\u{0BCD}";
const Y_MEI: &str = "\u{0BAF}\u{0BCD}";
const V_MEI: &str = "\u{0BB5}\u{0BCD}";
const L_MEI: &str = "\u{0BB2}\u{0BCD}";
const LL_MEI: &str = "\u{0BB3}\u{0BCD}";
const RR_MEI: &str = "\u{0BB1}\u{0BCD}";
const KKA: &str = "\u{0B95}\u{0BCD}\u{0B95}";
const KA: &str = "\u{0B95}";
const KK_MEI: &str = "\u{0B95}\u{0BCD}\u{0B95}\u{0BCD}";
const PP_MEI: &str = "\u{0BAA}\u{0BCD}\u{0BAA}\u{0BCD}";
const IY: &str = "\u{0B87}\u{0BAF}\u{0BCD}";
const IRRU: &str = "\u{0B87}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}";
const TU: &str = "\u{0BA4}\u{0BC1}";
const ILLAI: &str = "\u{0B87}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BC8}";
const MAATTU: &str = "\u{0BAE}\u{0BBE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}";
const AATU: &str = "\u{0B86}\u{0BA4}\u{0BC1}";
const LAAM: &str = "\u{0BB2}\u{0BBE}\u{0BAE}\u{0BCD}";
const ATTUM: &str = "\u{0B85}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}\u{0BAE}\u{0BCD}";
const AAL: &str = "\u{0B86}\u{0BB2}\u{0BCD}";
const UNGAL: &str = "\u{0B89}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}";
const AN_CHARIYAI: &str = "\u{0B85}\u{0BA9}\u{0BCD}";
const AR_CHARIYAI: &str = "\u{0B85}\u{0BB1}\u{0BCD}";
const ARRU_CHARIYAI: &str = "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}";
const KAL: &str = "\u{0B95}\u{0BB3}\u{0BCD}";
const ATU: &str = "\u{0B85}\u{0BA4}\u{0BC1}";
const AVAI: &str = "\u{0B85}\u{0BB5}\u{0BC8}";
const AV: &str = "\u{0B85}\u{0BB5}\u{0BCD}";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VerbalHostMask {
    pub finite: bool,
    pub conditional: bool,
    pub nonfinite: bool,
}

/// Role of the stem being matched (main verb `Pakuti` vs final `Auxiliary`).
#[derive(Debug, Clone, Copy)]
pub(crate) enum StemRole {
    MainVerb,
    Auxiliary {
        lemma: &'static str,
        sub_class: Option<VerbSubClass>,
        irregular: bool,
        aspect_or_voice: &'static str,
        fused_left: bool,
    },
}

/// One resolved verbal construction match prior to auxiliary-chain wrapping or clitic attachment.
#[derive(Debug, Clone)]
pub(crate) struct ConstructionMatch {
    pub lemma: String,
    pub stem_source: StemSource,
    pub verb_class: VerbClassInfo,
    pub verb_class_source: StemSource,
    pub construction: VerbalConstruction,
    pub tense: Option<TenseTag>,
    pub polarity: Polarity,
    pub mood: MoodTag,
    pub png: Option<PngTag>,
    pub segments: Vec<MorphemeSegment>,
    pub rules: Vec<String>,
    pub analysis_only: bool,
    pub exact_construction: bool,
}

/// A matched stem before outer inflection.
#[derive(Debug, Clone)]
pub(crate) struct StemCandidate {
    pub lemma: String,
    pub exact_irregular: Option<&'static IrregularEntry>,
    pub required_class: Option<VerbSubClass>,
    pub pakuti_seg: MorphemeSegment,
    pub prefix_segs: Vec<MorphemeSegment>,
    pub rules: Vec<String>,
    pub has_227: bool,
    pub allow_rule_inferred: bool,
    pub analysis_only: bool,
}

pub(crate) fn png_gloss(png: PngTag) -> &'static str {
    match png {
        PngTag::FirstSg => "first_sg",
        PngTag::FirstPl => "first_pl",
        PngTag::SecondSg => "second_sg",
        PngTag::SecondPl => "second_pl",
        PngTag::ThirdSgMasc => "third_sg_masc",
        PngTag::ThirdSgFem => "third_sg_fem",
        PngTag::ThirdSgHonorific => "third_sg_hon",
        PngTag::ThirdSgNeut => "third_sg_neut",
        PngTag::ThirdPlEpicene => "third_pl_epicene",
        PngTag::ThirdPlNeut => "third_pl_neut",
    }
}

pub(crate) fn ugaram_elision_rule(stem: &str) -> &'static str {
    if classify_ugaram(stem).is_kurriyalugaram() {
        "nannool_164_kurriyalugaram_elision"
    } else {
        "nannool_164_mutriyalugaram_elision"
    }
}

/// Canonical rule ordering for single-verb analyses:
/// `204` sits after elision/glide/otru/valimigal rules and before `227` when `227` came from `pakuti`.
pub(crate) fn finalize_single_verb_rules(rules: &mut Vec<String>, stem_has_227: bool) {
    if stem_has_227 {
        let mut mutation_rules = Vec::new();
        rules.retain(|r| {
            if matches!(
                r.as_str(),
                "nannool_227_la_lla_nasal_mutation" | "nannool_227_la_lla_stop_mutation"
            ) {
                mutation_rules.push(r.clone());
                false
            } else {
                true
            }
        });
        for r in mutation_rules {
            push_rule(rules, &r);
        }
    }
}

/// Collect all valid single-stem construction matches over `units` for `role`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn collect_constructions(
    nfc_surface: &str,
    units: &[UnitNode],
    mask: VerbalHostMask,
    role: StemRole,
    index: &'static VerbIndex,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
) -> Vec<ConstructionMatch> {
    let mut out = Vec::new();
    if units.is_empty() {
        return out;
    }

    if mask.finite {
        collect_simple_finite(
            nfc_surface,
            units,
            role,
            index,
            lexicon,
            budget,
            cache,
            &mut out,
        );
        collect_periphrastic_negative_villai(
            nfc_surface,
            units,
            role,
            index,
            lexicon,
            budget,
            cache,
            &mut out,
        );
        collect_periphrastic_negative_maattu(
            nfc_surface,
            units,
            role,
            index,
            lexicon,
            budget,
            cache,
            &mut out,
        );
        collect_neuter_negative_aatu(
            nfc_surface,
            units,
            role,
            index,
            lexicon,
            budget,
            cache,
            &mut out,
        );
        collect_imperative_and_optative_and_modal(
            nfc_surface,
            units,
            role,
            index,
            lexicon,
            budget,
            cache,
            &mut out,
        );
    }

    if mask.conditional {
        collect_conditional(
            nfc_surface,
            units,
            role,
            index,
            lexicon,
            budget,
            cache,
            &mut out,
        );
    }

    if mask.nonfinite {
        collect_nonfinite(
            nfc_surface,
            units,
            role,
            index,
            lexicon,
            budget,
            cache,
            &mut out,
        );
    }

    if mask.finite || mask.nonfinite {
        collect_future_neut_um(
            nfc_surface,
            units,
            mask,
            role,
            index,
            lexicon,
            budget,
            cache,
            &mut out,
        );
    }

    out
}

/// Defective literary verbs (`DEFECTIVE_VERB`).
pub(crate) fn collect_defective(
    nfc_surface: &str,
    host_units: &[UnitNode],
    mask: VerbalHostMask,
    index: &'static VerbIndex,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
) -> (Vec<ConstructionMatch>, Vec<&'static str>) {
    let host_text = join_units(host_units);
    let mut out = Vec::new();
    let mut matched_lemmas = Vec::new();
    let Some(entries) = index.defective.get(host_text.as_str()) else {
        return (out, matched_lemmas);
    };

    for entry in entries {
        if !((mask.finite && entry.finite) || (mask.nonfinite && entry.nonfinite)) {
            continue;
        }
        let Some(mood) = parse_mood_tag(entry.mood) else {
            continue;
        };
        let polarity = if entry.polarity == "negative" {
            Polarity::Negative
        } else {
            Polarity::Affirmative
        };
        let tense = entry.tense.and_then(parse_tense_tag);

        let res = cached_resolve(entry.lemma, lexicon, budget, cache);
        let stem_source = if res.lexicon_attested {
            StemSource::LexiconVerified
        } else {
            StemSource::CuratedVerbTable
        };
        let Some(verb_class) = res.classes.first().copied() else {
            continue;
        };
        let verb_class_source = res.verb_class_source;

        if let Some((segments, rules)) =
            decompose_defective_segments(nfc_surface, host_units, entry.lemma, &host_text, mood)
        {
            matched_lemmas.push(entry.lemma);
            out.push(ConstructionMatch {
                lemma: entry.lemma.to_owned(),
                stem_source,
                verb_class,
                verb_class_source,
                construction: VerbalConstruction::Defective,
                tense,
                polarity,
                mood,
                png: entry.png,
                segments,
                rules,
                analysis_only: false,
                exact_construction: true,
            });
        }
    }

    (out, matched_lemmas)
}

fn decompose_defective_segments(
    nfc_surface: &str,
    units: &[UnitNode],
    lemma: &str,
    host_text: &str,
    mood: MoodTag,
) -> Option<(Vec<MorphemeSegment>, Vec<String>)> {
    let mut rules = Vec::new();
    match lemma {
        // உள் -> உள்ள + து/ன/∅
        "\u{0B89}\u{0BB3}\u{0BCD}" => {
            let (suffix, gloss) = match host_text {
                "\u{0B89}\u{0BB3}\u{0BCD}\u{0BB3}\u{0BA4}\u{0BC1}" => (ATU, "third_sg_neut"),
                "\u{0B89}\u{0BB3}\u{0BCD}\u{0BB3}\u{0BA9}" => ("\u{0B85}\u{0BA9}", "third_pl_neut"),
                "\u{0B89}\u{0BB3}\u{0BCD}\u{0BB3}" => (A, "peyarecham"),
                _ => return None,
            };
            let (rem, vikuti_span) = peel_suffix_units(units, suffix)?;
            if rem.len() != 3 || rem[2].text != LL_MEI || rem[1].text != LL_MEI {
                return None;
            }
            let pakuti_span = span_of_units(&rem[..2])?;
            let sandhi_node = &rem[2];
            let sandhi_span = UnitSpan {
                start_byte: sandhi_node.start_byte,
                end_byte: sandhi_node.end_byte,
                start_unit: sandhi_node.orig_unit,
                end_unit: sandhi_node.orig_unit + 1,
                fused_left: false,
                fused_right: true,
            };
            push_rule(&mut rules, "nannool_205_thanikkuril_otru");
            push_rule(&mut rules, "nannool_204_udalmel_uyir");
            Some((
                vec![
                    segment_from_span(
                        MorphemeSlot::Pakuti,
                        lemma,
                        nfc_surface,
                        "root_defective",
                        pakuti_span,
                    ),
                    segment_from_span(
                        MorphemeSlot::Sandhi,
                        LL_MEI,
                        nfc_surface,
                        "thanikkuril_otru",
                        sandhi_span,
                    ),
                    segment_from_span(
                        MorphemeSlot::Vikuti,
                        suffix,
                        nfc_surface,
                        gloss,
                        vikuti_span,
                    ),
                ],
                rules,
            ))
        }
        // இல் / அல்
        "\u{0B87}\u{0BB2}\u{0BCD}" | "\u{0B85}\u{0BB2}\u{0BCD}" => {
            if units.len() < 3 || units[1].text != L_MEI {
                return None;
            }
            let pakuti_span = span_of_units(&units[..2])?;
            let pakuti = segment_from_span(
                MorphemeSlot::Pakuti,
                lemma,
                nfc_surface,
                "root_defective",
                pakuti_span,
            );
            if host_text == "\u{0B87}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BC8}"
                || host_text == "\u{0B85}\u{0BB2}\u{0BCD}\u{0BB2}"
            {
                let suffix = if host_text == "\u{0B87}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BC8}" {
                    AI
                } else {
                    A
                };
                let (rem, vikuti_span) = peel_suffix_units(units, suffix)?;
                if rem.len() != 3 || rem[2].text != L_MEI {
                    return None;
                }
                let sandhi_node = &rem[2];
                let sandhi_span = UnitSpan {
                    start_byte: sandhi_node.start_byte,
                    end_byte: sandhi_node.end_byte,
                    start_unit: sandhi_node.orig_unit,
                    end_unit: sandhi_node.orig_unit + 1,
                    fused_left: false,
                    fused_right: true,
                };
                push_rule(&mut rules, "nannool_205_thanikkuril_otru");
                push_rule(&mut rules, "nannool_204_udalmel_uyir");
                return Some((
                    vec![
                        pakuti,
                        segment_from_span(
                            MorphemeSlot::Sandhi,
                            L_MEI,
                            nfc_surface,
                            "thanikkuril_otru",
                            sandhi_span,
                        ),
                        segment_from_span(
                            MorphemeSlot::Vikuti,
                            suffix,
                            nfc_surface,
                            "defective_negative",
                            vikuti_span,
                        ),
                    ],
                    rules,
                ));
            }
            if host_text == "\u{0B85}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BA4}\u{0BC1}" {
                let (rem, vikuti_span) = peel_suffix_units(units, ATU)?;
                if rem.len() != 3 || rem[2].text != L_MEI {
                    return None;
                }
                let sandhi_node = &rem[2];
                let sandhi_span = UnitSpan {
                    start_byte: sandhi_node.start_byte,
                    end_byte: sandhi_node.end_byte,
                    start_unit: sandhi_node.orig_unit,
                    end_unit: sandhi_node.orig_unit + 1,
                    fused_left: false,
                    fused_right: true,
                };
                push_rule(&mut rules, "nannool_205_thanikkuril_otru");
                push_rule(&mut rules, "nannool_204_udalmel_uyir");
                return Some((
                    vec![
                        pakuti,
                        segment_from_span(
                            MorphemeSlot::Sandhi,
                            L_MEI,
                            nfc_surface,
                            "thanikkuril_otru",
                            sandhi_span,
                        ),
                        segment_from_span(
                            MorphemeSlot::Vikuti,
                            ATU,
                            nfc_surface,
                            "third_sg_neut",
                            vikuti_span,
                        ),
                    ],
                    rules,
                ));
            }
            // இல்லாத / இல்லாமல் / இல்லாது / அல்லாமல்
            let (tail, v_gloss) = if host_text.ends_with("\u{0BA4}") {
                ("\u{0BA4}", "neg_peyarecham")
            } else if host_text.ends_with("\u{0BAE}\u{0BB2}\u{0BCD}") {
                ("\u{0BAE}\u{0BB2}\u{0BCD}", "neg_vinaiyecham")
            } else if host_text.ends_with(TU) {
                (TU, "neg_vinaiyecham")
            } else {
                return None;
            };
            let (rem_t, vikuti_span) = peel_suffix_units(units, tail)?;
            let (rem_aa, idainilai_span) = peel_suffix_units(&rem_t, AA)?;
            if rem_aa.len() != 3 || rem_aa[2].text != L_MEI {
                return None;
            }
            let sandhi_node = &rem_aa[2];
            let sandhi_span = UnitSpan {
                start_byte: sandhi_node.start_byte,
                end_byte: sandhi_node.end_byte,
                start_unit: sandhi_node.orig_unit,
                end_unit: sandhi_node.orig_unit + 1,
                fused_left: false,
                fused_right: true,
            };
            push_rule(&mut rules, "nannool_205_thanikkuril_otru");
            push_rule(&mut rules, "nannool_204_udalmel_uyir");
            let mut id_span = idainilai_span;
            id_span.fused_left = true;
            Some((
                vec![
                    pakuti,
                    segment_from_span(
                        MorphemeSlot::Sandhi,
                        L_MEI,
                        nfc_surface,
                        "thanikkuril_otru",
                        sandhi_span,
                    ),
                    segment_from_span(
                        MorphemeSlot::Idainilai,
                        AA,
                        nfc_surface,
                        "negative",
                        id_span,
                    ),
                    segment_from_span(
                        MorphemeSlot::Vikuti,
                        tail,
                        nfc_surface,
                        v_gloss,
                        vikuti_span,
                    ),
                ],
                rules,
            ))
        }
        // வேண்டு -> வேண்டும் / வேண்டாம் / வேண்டிய
        "\u{0BB5}\u{0BC7}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BC1}" => {
            let (suffix, gloss) = match mood {
                MoodTag::Modal
                    if host_text
                        == "\u{0BB5}\u{0BC7}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BC1}\u{0BAE}\u{0BCD}" =>
                {
                    (UM, "modal_um")
                }
                MoodTag::Modal => ("\u{0B86}\u{0BAE}\u{0BCD}", "defective_negative"),
                MoodTag::Peyarecham => ("\u{0B87}\u{0BAF}", "past_peyarecham"),
                _ => return None,
            };
            let (rem, vikuti_span) = peel_suffix_units(units, suffix)?;
            let pakuti_span = span_of_units(&rem)?;
            push_rule(&mut rules, "nannool_164_kurriyalugaram_elision");
            push_rule(&mut rules, "nannool_204_udalmel_uyir");
            Some((
                vec![
                    segment_from_span(
                        MorphemeSlot::Pakuti,
                        lemma,
                        nfc_surface,
                        "root_defective",
                        pakuti_span,
                    ),
                    segment_from_span(
                        MorphemeSlot::Vikuti,
                        suffix,
                        nfc_surface,
                        gloss,
                        vikuti_span,
                    ),
                ],
                rules,
            ))
        }
        // மாட்டு -> மாட்டாது
        MAATTU => {
            let (rem, vikuti_span) = peel_suffix_units(units, AATU)?;
            let pakuti_span = span_of_units(&rem)?;
            push_rule(&mut rules, "nannool_164_kurriyalugaram_elision");
            push_rule(&mut rules, "nannool_204_udalmel_uyir");
            Some((
                vec![
                    segment_from_span(
                        MorphemeSlot::Pakuti,
                        lemma,
                        nfc_surface,
                        "root_defective",
                        pakuti_span,
                    ),
                    segment_from_span(
                        MorphemeSlot::Vikuti,
                        AATU,
                        nfc_surface,
                        "defective_negative",
                        vikuti_span,
                    ),
                ],
                rules,
            ))
        }
        _ => None,
    }
}

/// Bare 2sg imperative (`சேர்`, `அறு`, `பிரி`, etc.) for curated or lexicon-attested verbs.
pub(crate) fn collect_bare_imperative(
    nfc_surface: &str,
    host_units: &[UnitNode],
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
) -> Vec<ConstructionMatch> {
    let lemma = join_units(host_units);
    if !is_valid_verb_lemma(&lemma) {
        return Vec::new();
    }
    let res = cached_resolve(&lemma, lexicon, budget, cache);
    if !(res.lexicon_attested || tables::curated_verbs(&lemma).next().is_some()) {
        return Vec::new();
    }
    let Some(pakuti_span) = span_of_units(host_units) else {
        return Vec::new();
    };
    let seg = segment_from_span(
        MorphemeSlot::Pakuti,
        &lemma,
        nfc_surface,
        "root",
        pakuti_span,
    );
    res.classes
        .into_iter()
        .map(|vc| ConstructionMatch {
            lemma: res.lemma.clone(),
            stem_source: res.stem_source,
            verb_class: vc,
            verb_class_source: res.verb_class_source,
            construction: VerbalConstruction::Imperative,
            tense: None,
            polarity: Polarity::Affirmative,
            mood: MoodTag::Imperative,
            png: Some(PngTag::SecondSg),
            segments: vec![seg.clone()],
            rules: Vec::new(),
            analysis_only: false,
            exact_construction: true,
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn collect_simple_finite(
    nfc_surface: &str,
    units: &[UnitNode],
    role: StemRole,
    index: &'static VerbIndex,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
    out: &mut Vec<ConstructionMatch>,
) {
    // 1. Irregular neuter past 3sg (`போயிற்று`, `ஆயிற்று`).
    let surface_text = join_units(units);
    if let Some(lemmas) = index.irreg_neut_past_3sg.get(surface_text.as_str()) {
        for &lemma in lemmas {
            if let Some((rem_iy, vikuti_span)) = peel_suffix_units(units, IRRU) {
                if rem_iy.len() >= 2 && rem_iy[rem_iy.len() - 1].text == Y_MEI {
                    let y_node = &rem_iy[rem_iy.len() - 1];
                    let mut pakuti_units = rem_iy[..rem_iy.len() - 1].to_vec();
                    if let Some(u) = pakuti_units.last_mut() {
                        u.fused_right = false;
                    }
                    if let Some(pakuti_span) = span_of_units(&pakuti_units) {
                        let y_span = UnitSpan {
                            start_byte: y_node.start_byte,
                            end_byte: y_node.end_byte,
                            start_unit: y_node.orig_unit,
                            end_unit: y_node.orig_unit + 1,
                            fused_left: false,
                            fused_right: true,
                        };
                        let pakuti_gloss = if join_units(&pakuti_units) == lemma {
                            "root"
                        } else {
                            "root_irregular"
                        };
                        let stem_cand = StemCandidate {
                            lemma: lemma.to_owned(),
                            exact_irregular: find_irregular(index, lemma),
                            required_class: None,
                            pakuti_seg: build_root_seg(
                                nfc_surface,
                                role,
                                lemma,
                                pakuti_gloss,
                                pakuti_span,
                            ),
                            prefix_segs: vec![segment_from_span(
                                MorphemeSlot::Sandhi,
                                Y_MEI,
                                nfc_surface,
                                "udambadumei_y",
                                y_span,
                            )],
                            rules: vec![
                                "nannool_162_udambadumei_y".to_owned(),
                                "nannool_204_udalmel_uyir".to_owned(),
                            ],
                            has_227: false,
                            allow_rule_inferred: false,
                            analysis_only: true,
                        };
                        let vikuti_seg = segment_from_span(
                            MorphemeSlot::Vikuti,
                            IRRU,
                            nfc_surface,
                            "third_sg_neut_past",
                            vikuti_span,
                        );
                        push_verified_match(
                            stem_cand,
                            vec![vikuti_seg],
                            Vec::new(),
                            VerbalConstruction::SimpleFinite,
                            Some(TenseTag::Past),
                            Polarity::Affirmative,
                            MoodTag::Finite,
                            Some(PngTag::ThirdSgNeut),
                            role,
                            lexicon,
                            budget,
                            cache,
                            out,
                        );
                    }
                }
            }
        }
    }

    // 2. Class 3 neuter past 3sg (`இற்று`, e.g. `ஆக்கிற்று`).
    if let Some((rem_irru, vikuti_span)) = peel_suffix_units(units, IRRU) {
        for cand in match_class3_irru_stem(nfc_surface, &rem_irru, role) {
            let vikuti_seg = segment_from_span(
                MorphemeSlot::Vikuti,
                IRRU,
                nfc_surface,
                "third_sg_neut_past",
                vikuti_span,
            );
            push_verified_match(
                cand,
                vec![vikuti_seg],
                vec!["nannool_204_udalmel_uyir".to_owned()],
                VerbalConstruction::SimpleFinite,
                Some(TenseTag::Past),
                Polarity::Affirmative,
                MoodTag::Finite,
                Some(PngTag::ThirdSgNeut),
                role,
                lexicon,
                budget,
                cache,
                out,
            );
        }
    }

    // 3. Standard finite PNG suffixes (excluding `உம்` and `இற்று`).
    for png in &index.png {
        if png.form == UM || png.form == IRRU {
            continue;
        }
        let Some((tense_units, vikuti_span)) = peel_suffix_units(units, png.form) else {
            continue;
        };
        let vikuti_seg = segment_from_span(
            MorphemeSlot::Vikuti,
            png.form,
            nfc_surface,
            png_gloss(png.png),
            vikuti_span,
        );
        let mut tail_rules = Vec::new();
        if vikuti_span.fused_left {
            push_rule(&mut tail_rules, "nannool_204_udalmel_uyir");
        }

        if png.present {
            for (stem_cand, idainilai_segs, id_rules) in
                match_present_stem(nfc_surface, &tense_units, role, index, !png.analysis_only)
            {
                if png.png == PngTag::ThirdPlNeut
                    && idainilai_segs
                        .iter()
                        .all(|seg| seg.underlying != index.present_kinru_form)
                {
                    continue;
                }
                let mut segs = idainilai_segs;
                segs.push(vikuti_seg.clone());
                let mut rules = id_rules;
                for r in &tail_rules {
                    push_rule(&mut rules, r);
                }
                let mut cand = stem_cand;
                if png.analysis_only {
                    cand.analysis_only = true;
                }
                push_verified_match(
                    cand,
                    segs,
                    rules,
                    VerbalConstruction::SimpleFinite,
                    Some(TenseTag::Present),
                    Polarity::Affirmative,
                    MoodTag::Finite,
                    Some(png.png),
                    role,
                    lexicon,
                    budget,
                    cache,
                    out,
                );
            }
        }

        if png.past {
            let allow_iy = png.png == PngTag::ThirdSgNeut && !png.analysis_only;
            for (stem_cand, idainilai_segs, id_rules) in match_past_stem(
                nfc_surface,
                &tense_units,
                role,
                index,
                !png.analysis_only,
                allow_iy,
            ) {
                let mut segs = idainilai_segs;
                segs.push(vikuti_seg.clone());
                let mut rules = id_rules;
                for r in &tail_rules {
                    push_rule(&mut rules, r);
                }
                let mut cand = stem_cand;
                if png.analysis_only {
                    cand.analysis_only = true;
                }
                push_verified_match(
                    cand,
                    segs,
                    rules,
                    VerbalConstruction::SimpleFinite,
                    Some(TenseTag::Past),
                    Polarity::Affirmative,
                    MoodTag::Finite,
                    Some(png.png),
                    role,
                    lexicon,
                    budget,
                    cache,
                    out,
                );
            }
        }

        if png.future {
            for (stem_cand, idainilai_segs, id_rules) in
                match_future_stem(nfc_surface, &tense_units, role, index, !png.analysis_only)
            {
                let mut segs = idainilai_segs;
                segs.push(vikuti_seg.clone());
                let mut rules = id_rules;
                for r in &tail_rules {
                    push_rule(&mut rules, r);
                }
                let mut cand = stem_cand;
                if png.analysis_only {
                    cand.analysis_only = true;
                }
                push_verified_match(
                    cand,
                    segs,
                    rules,
                    VerbalConstruction::SimpleFinite,
                    Some(TenseTag::Future),
                    Polarity::Affirmative,
                    MoodTag::Finite,
                    Some(png.png),
                    role,
                    lexicon,
                    budget,
                    cache,
                    out,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_future_neut_um(
    nfc_surface: &str,
    units: &[UnitNode],
    mask: VerbalHostMask,
    role: StemRole,
    index: &'static VerbIndex,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
    out: &mut Vec<ConstructionMatch>,
) {
    let Some((pre_um, um_span)) = peel_suffix_units(units, UM) else {
        return;
    };
    let um_matches = match_future_neut_um_stem(nfc_surface, &pre_um, role, index);
    for (stem_cand, um_rules) in um_matches {
        if mask.finite {
            let vikuti_seg = segment_from_span(
                MorphemeSlot::Vikuti,
                UM,
                nfc_surface,
                "third_sg_neut_future",
                um_span,
            );
            let mut rules = um_rules.clone();
            if um_span.fused_left {
                push_rule(&mut rules, "nannool_204_udalmel_uyir");
            }
            push_verified_match(
                stem_cand.clone(),
                vec![vikuti_seg],
                rules,
                VerbalConstruction::SimpleFinite,
                Some(TenseTag::Future),
                Polarity::Affirmative,
                MoodTag::Finite,
                Some(PngTag::ThirdSgNeut),
                role,
                lexicon,
                budget,
                cache,
                out,
            );
        }
        if mask.nonfinite {
            let vikuti_seg = segment_from_span(
                MorphemeSlot::Vikuti,
                UM,
                nfc_surface,
                "future_peyarecham",
                um_span,
            );
            let mut rules = um_rules;
            if um_span.fused_left {
                push_rule(&mut rules, "nannool_204_udalmel_uyir");
            }
            push_verified_match(
                stem_cand,
                vec![vikuti_seg],
                rules,
                VerbalConstruction::NonFinite,
                Some(TenseTag::Future),
                Polarity::Affirmative,
                MoodTag::Peyarecham,
                None,
                role,
                lexicon,
                budget,
                cache,
                out,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_periphrastic_negative_villai(
    nfc_surface: &str,
    units: &[UnitNode],
    role: StemRole,
    index: &'static VerbIndex,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
    out: &mut Vec<ConstructionMatch>,
) {
    if !index.constructions.has_villai {
        return;
    }
    let Some((rem_v, villai_span)) = peel_suffix_units(units, ILLAI) else {
        return;
    };
    if !villai_span.fused_left {
        return;
    }
    let Some(v_node) = rem_v.last() else {
        return;
    };
    if v_node.text != V_MEI || rem_v.len() < 2 {
        return;
    }
    let inf_units = &rem_v[..rem_v.len() - 1];
    let Some(inf_last) = inf_units.last() else {
        return;
    };
    if unit_vowel(&inf_last.text).is_none() {
        return;
    }
    let v_span = UnitSpan {
        start_byte: v_node.start_byte,
        end_byte: v_node.end_byte,
        start_unit: v_node.orig_unit,
        end_unit: v_node.orig_unit + 1,
        fused_left: false,
        fused_right: true,
    };

    let sandhi_seg = segment_from_span(
        MorphemeSlot::Sandhi,
        V_MEI,
        nfc_surface,
        "udambadumei_v",
        v_span,
    );
    let aux_seg = segment_from_span(
        MorphemeSlot::Auxiliary,
        ILLAI,
        nfc_surface,
        "periphrastic_negative_villai",
        villai_span,
    );

    for (stem_cand, inf_segs, mut rules) in
        match_infinitive_units(nfc_surface, inf_units, role, index, true)
    {
        push_rule(&mut rules, "nannool_162_udambadumei_v");
        push_rule(&mut rules, "nannool_204_udalmel_uyir");
        let mut segs = inf_segs;
        segs.push(sandhi_seg.clone());
        segs.push(aux_seg.clone());
        push_verified_match(
            stem_cand,
            segs,
            rules,
            VerbalConstruction::PeriphrasticNegativeVillai,
            None,
            Polarity::Negative,
            MoodTag::Finite,
            None,
            role,
            lexicon,
            budget,
            cache,
            out,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_periphrastic_negative_maattu(
    nfc_surface: &str,
    units: &[UnitNode],
    role: StemRole,
    index: &'static VerbIndex,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
    out: &mut Vec<ConstructionMatch>,
) {
    if !index.constructions.has_maattu {
        return;
    }
    let maattu_pngs = index
        .png
        .iter()
        .filter(|png| png.negative && !png.analysis_only)
        .map(|png| (png.form, png.png))
        .chain(
            index
                .constructions
                .has_maattu_neuter_aatu
                .then_some((AATU, PngTag::ThirdSgNeut)),
        );

    for (png_form, png_tag) in maattu_pngs {
        let Some((pre_png, vikuti_span)) = peel_suffix_units(units, png_form) else {
            continue;
        };
        let Some((inf_units, maattu_span)) = peel_suffix_units(&pre_png, MAATTU) else {
            continue;
        };
        if !maattu_span.fused_right {
            continue;
        }
        let aux_seg = segment_from_span(
            MorphemeSlot::Auxiliary,
            MAATTU,
            nfc_surface,
            "neg_maattu",
            maattu_span,
        );
        let vikuti_seg = segment_from_span(
            MorphemeSlot::Vikuti,
            png_form,
            nfc_surface,
            png_gloss(png_tag),
            vikuti_span,
        );
        for (stem_cand, inf_segs, mut rules) in
            match_infinitive_units(nfc_surface, &inf_units, role, index, true)
        {
            push_rule(&mut rules, "nannool_164_kurriyalugaram_elision");
            push_rule(&mut rules, "nannool_204_udalmel_uyir");
            let mut segs = inf_segs;
            segs.push(aux_seg.clone());
            segs.push(vikuti_seg.clone());
            push_verified_match(
                stem_cand,
                segs,
                rules,
                VerbalConstruction::PeriphrasticNegativeMaattu,
                Some(TenseTag::Future),
                Polarity::Negative,
                MoodTag::Finite,
                Some(png_tag),
                role,
                lexicon,
                budget,
                cache,
                out,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_neuter_negative_aatu(
    nfc_surface: &str,
    units: &[UnitNode],
    role: StemRole,
    index: &'static VerbIndex,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
    out: &mut Vec<ConstructionMatch>,
) {
    if index.constructions.neuter_neg_aatu.is_empty() {
        return;
    }
    let Some((rem_tu, tu_span)) = peel_suffix_units(units, TU) else {
        return;
    };
    for (stem_cand, id_segs, rules) in match_neg_stem(nfc_surface, &rem_tu, role, index, true) {
        let mut segs = id_segs;
        segs.push(segment_from_span(
            MorphemeSlot::Vikuti,
            TU,
            nfc_surface,
            "third_sg_neut",
            tu_span,
        ));
        push_verified_match(
            stem_cand,
            segs,
            rules,
            VerbalConstruction::NeuterNegativeAatu,
            Some(TenseTag::Future),
            Polarity::Negative,
            MoodTag::Finite,
            Some(PngTag::ThirdSgNeut),
            role,
            lexicon,
            budget,
            cache,
            out,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_imperative_and_optative_and_modal(
    nfc_surface: &str,
    units: &[UnitNode],
    role: StemRole,
    index: &'static VerbIndex,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
    out: &mut Vec<ConstructionMatch>,
) {
    // 1. Modal `infinitive + லாம்`
    if index.constructions.has_modal_laam {
        if let Some((inf_units, laam_span)) = peel_suffix_units(units, LAAM) {
            let aux_seg = segment_from_span(
                MorphemeSlot::Auxiliary,
                LAAM,
                nfc_surface,
                "modal_aaku",
                laam_span,
            );
            let strong_inf = inf_units.len() >= 2
                && inf_units[inf_units.len() - 2].text == K_MEI
                && inf_units[inf_units.len() - 1].text == KA;
            for (stem_cand, inf_segs, rules) in
                match_infinitive_units(nfc_surface, &inf_units, role, index, strong_inf)
            {
                let mut segs = inf_segs;
                segs.push(aux_seg.clone());
                push_verified_match(
                    stem_cand,
                    segs,
                    rules,
                    VerbalConstruction::ModalAaku,
                    None,
                    Polarity::Affirmative,
                    MoodTag::Modal,
                    None,
                    role,
                    lexicon,
                    budget,
                    cache,
                    out,
                );
            }
        }
    }

    // 2. Optative `infinitive + அட்டும்`
    if index.constructions.has_optative_attum {
        if let Some((pre_attum, attum_span)) = peel_suffix_units(units, ATTUM) {
            if attum_span.fused_left {
                let vikuti_seg = segment_from_span(
                    MorphemeSlot::Vikuti,
                    ATTUM,
                    nfc_surface,
                    "optative",
                    attum_span,
                );
                // Case A: strong/k infinitive ending in `க்க` or `க` where `க` fused with `அட்டும்` (`pre_attum` ends in `க்`).
                if let Some(last) = pre_attum.last() {
                    if last.text == K_MEI {
                        if let Ok(ka_unit) = compose_uyirmei(K_MEI, A) {
                            let mut inf_units = pre_attum.clone();
                            if let Some(u) = inf_units.last_mut() {
                                u.text = ka_unit;
                                u.fused_right = true;
                            }
                            for (stem_cand, inf_segs, mut rules) in
                                match_infinitive_units(nfc_surface, &inf_units, role, index, true)
                            {
                                push_rule(&mut rules, "nannool_204_udalmel_uyir");
                                let mut segs = inf_segs;
                                segs.push(vikuti_seg.clone());
                                push_verified_match(
                                    stem_cand,
                                    segs,
                                    rules,
                                    VerbalConstruction::Optative,
                                    None,
                                    Polarity::Affirmative,
                                    MoodTag::Optative,
                                    None,
                                    role,
                                    lexicon,
                                    budget,
                                    cache,
                                    out,
                                );
                            }
                        }
                    }
                    // Case B: weak `-அ` infinitive whose `-அ` fused/elided onto `அட்டும்` (`வர` + `அட்டும்` -> `வரட்டும்`, `சொல்ல` + `அட்டும்` -> `சொல்லட்டும்`).
                    if is_native_mei(&last.text) {
                        if let Ok(a_unit) = compose_uyirmei(&last.text, A) {
                            let mut inf_units = pre_attum.clone();
                            if let Some(u) = inf_units.last_mut() {
                                u.text = a_unit;
                                u.fused_right = false;
                            }
                            // `-ம் + அட்டும்` is spelt like the clitic `மட்டும்`, so it proves no
                            // unknown verb.
                            let allow_rule_inferred = last.text != M_MEI;
                            for (stem_cand, _inf_segs, mut rules) in match_infinitive_units(
                                nfc_surface,
                                &inf_units,
                                role,
                                index,
                                allow_rule_inferred,
                            ) {
                                // Avoid triple fusion on 1-unit fused `vikuti`; attach `attum` directly after `pakuti` (+ any sandhi).
                                if stem_cand.pakuti_seg.end_unit == attum_span.start_unit + 1
                                    || stem_cand
                                        .prefix_segs
                                        .last()
                                        .is_some_and(|s| s.end_unit == attum_span.start_unit + 1)
                                {
                                    push_rule(&mut rules, "nannool_204_udalmel_uyir");
                                    push_verified_match(
                                        stem_cand,
                                        vec![vikuti_seg.clone()],
                                        rules,
                                        VerbalConstruction::Optative,
                                        None,
                                        Polarity::Affirmative,
                                        MoodTag::Optative,
                                        None,
                                        role,
                                        lexicon,
                                        budget,
                                        cache,
                                        out,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. Weak / irregular optative `stem + க` (e.g. `வாழ்க`, `வருக`)
    if let Some((pre_ka, ka_span)) = peel_suffix_units(units, KA) {
        let pre_text = join_units(&pre_ka);
        if let Some(pakuti_span) = span_of_units(&pre_ka) {
            let vikuti_seg =
                segment_from_span(MorphemeSlot::Vikuti, KA, nfc_surface, "optative", ka_span);
            // Irregular `வா -> வரு`, `தா -> தரு`, etc. (matching present base before `கிறு`)
            for ir in &index.irregulars {
                let pres_base = ir
                    .present_stem
                    .strip_suffix(index.present_kiry_form)
                    .unwrap_or("");
                if !pres_base.is_empty() && pres_base == pre_text {
                    let gloss = if pres_base == ir.lemma {
                        "root"
                    } else {
                        "root_irregular"
                    };
                    let cand = StemCandidate {
                        lemma: ir.lemma.to_owned(),
                        exact_irregular: Some(ir),
                        required_class: None,
                        pakuti_seg: build_root_seg(nfc_surface, role, ir.lemma, gloss, pakuti_span),
                        prefix_segs: Vec::new(),
                        rules: Vec::new(),
                        has_227: false,
                        allow_rule_inferred: false,
                        analysis_only: false,
                    };
                    push_verified_match(
                        cand,
                        vec![vikuti_seg.clone()],
                        Vec::new(),
                        VerbalConstruction::Optative,
                        None,
                        Polarity::Affirmative,
                        MoodTag::Optative,
                        None,
                        role,
                        lexicon,
                        budget,
                        cache,
                        out,
                    );
                }
            }
            for p in &index.paradigms {
                if !matches!(
                    p.sub_class,
                    VerbSubClass::Class5b
                        | VerbSubClass::Class5c
                        | VerbSubClass::Class6
                        | VerbSubClass::Class7
                ) {
                    let cand = StemCandidate {
                        lemma: pre_text.clone(),
                        exact_irregular: None,
                        required_class: Some(p.sub_class),
                        pakuti_seg: build_root_seg(
                            nfc_surface,
                            role,
                            &pre_text,
                            "root",
                            pakuti_span,
                        ),
                        prefix_segs: Vec::new(),
                        rules: Vec::new(),
                        has_227: false,
                        allow_rule_inferred: false,
                        analysis_only: false,
                    };
                    push_verified_match(
                        cand,
                        vec![vikuti_seg.clone()],
                        Vec::new(),
                        VerbalConstruction::Optative,
                        None,
                        Polarity::Affirmative,
                        MoodTag::Optative,
                        None,
                        role,
                        lexicon,
                        budget,
                        cache,
                        out,
                    );
                }
            }
        }
    }

    // 4. Affirmative imperative plural (`-உங்கள்`, `-ங்கள்`, irregulars).
    let surface_text = join_units(units);
    if let Some(entries) = index.irreg_imp_pl.get(surface_text.as_str()) {
        for &(lemma, sfx) in entries {
            if sfx.is_empty() {
                continue;
            }
            if let Some((rem, vikuti_span)) = peel_suffix_units(units, sfx) {
                if let Some(ir) = find_irregular(index, lemma) {
                    if let Some(cand) =
                        match_irreg_imp_pl_stem(nfc_surface, &rem, vikuti_span, ir, role)
                    {
                        let vikuti_seg = segment_from_span(
                            MorphemeSlot::Vikuti,
                            sfx,
                            nfc_surface,
                            "second_pl",
                            vikuti_span,
                        );
                        push_verified_match(
                            cand,
                            vec![vikuti_seg],
                            Vec::new(),
                            VerbalConstruction::Imperative,
                            None,
                            Polarity::Affirmative,
                            MoodTag::Imperative,
                            Some(PngTag::SecondPl),
                            role,
                            lexicon,
                            budget,
                            cache,
                            out,
                        );
                    }
                }
            }
        }
    }
    for &sfx in &index.constructions.imp_pl_forms {
        if !index
            .paradigms
            .iter()
            .any(|p| p.imperative_pl_suffix == sfx)
        {
            continue;
        }
        let Some((pre, vikuti_span)) = peel_suffix_units(units, sfx) else {
            continue;
        };
        let vikuti_seg = segment_from_span(
            MorphemeSlot::Vikuti,
            sfx,
            nfc_surface,
            "second_pl",
            vikuti_span,
        );
        let cands = if sfx == UNGAL {
            invert_vowel_boundary_stems_units(nfc_surface, &pre, role, true)
        } else if let Some(pakuti_span) = span_of_units(&pre) {
            let lemma = join_units(&pre);
            vec![StemCandidate {
                lemma: lemma.clone(),
                exact_irregular: None,
                required_class: None,
                pakuti_seg: build_root_seg(nfc_surface, role, &lemma, "root", pakuti_span),
                prefix_segs: Vec::new(),
                rules: Vec::new(),
                has_227: false,
                allow_rule_inferred: true,
                analysis_only: false,
            }]
        } else {
            Vec::new()
        };
        for mut cand in cands {
            // Skip if an irregular already matched this exact lemma + surface.
            if index
                .irreg_imp_pl
                .get(surface_text.as_str())
                .is_some_and(|list| list.iter().any(|&(irr_l, _)| irr_l == cand.lemma))
            {
                continue;
            }
            let mut rules = Vec::new();
            if vikuti_span.fused_left {
                push_rule(&mut rules, "nannool_204_udalmel_uyir");
            }
            for p in &index.paradigms {
                if p.imperative_pl_suffix != sfx {
                    continue;
                }
                cand.required_class = Some(p.sub_class);
                push_verified_match(
                    cand.clone(),
                    vec![vikuti_seg.clone()],
                    rules.clone(),
                    VerbalConstruction::Imperative,
                    None,
                    Polarity::Affirmative,
                    MoodTag::Imperative,
                    Some(PngTag::SecondPl),
                    role,
                    lexicon,
                    budget,
                    cache,
                    out,
                );
            }
        }
    }

    // 5. Negative imperative (`-தே` / `-தீர்கள்` on `neg_stem`).
    for (tail, png, gloss) in [
        ("\u{0BA4}\u{0BC7}", PngTag::SecondSg, "neg_imperative_sg"),
        (
            "\u{0BA4}\u{0BC0}\u{0BB0}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}",
            PngTag::SecondPl,
            "neg_imperative_pl",
        ),
    ] {
        let Some((rem_neg, vikuti_span)) = peel_suffix_units(units, tail) else {
            continue;
        };
        for (stem_cand, id_segs, rules) in match_neg_stem(nfc_surface, &rem_neg, role, index, true)
        {
            let mut segs = id_segs;
            segs.push(segment_from_span(
                MorphemeSlot::Vikuti,
                tail,
                nfc_surface,
                gloss,
                vikuti_span,
            ));
            push_verified_match(
                stem_cand,
                segs,
                rules,
                VerbalConstruction::Imperative,
                None,
                Polarity::Negative,
                MoodTag::Imperative,
                Some(png),
                role,
                lexicon,
                budget,
                cache,
                out,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_conditional(
    nfc_surface: &str,
    units: &[UnitNode],
    role: StemRole,
    index: &'static VerbIndex,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
    out: &mut Vec<ConstructionMatch>,
) {
    // 1. Affirmative conditional: `past_stem + ஆல்`
    if index.constructions.has_conditional_aal {
        if let Some((tense_units, aal_span)) = peel_suffix_units(units, AAL) {
            let vikuti_seg = segment_from_span(
                MorphemeSlot::Vikuti,
                AAL,
                nfc_surface,
                "conditional",
                aal_span,
            );
            let mut tail_rules = Vec::new();
            if aal_span.fused_left {
                push_rule(&mut tail_rules, "nannool_204_udalmel_uyir");
            }
            for (mut stem_cand, id_segs, mut rules) in
                match_past_stem(nfc_surface, &tense_units, role, index, true, false)
            {
                // `வீட்டால்` is the instrumental of `வீடு`, not evidence for a verb `வீள்`.
                if stem_cand.required_class.is_some_and(is_stop_mutating_class) {
                    stem_cand.allow_rule_inferred = false;
                }
                let mut segs = id_segs;
                segs.push(vikuti_seg.clone());
                for r in &tail_rules {
                    push_rule(&mut rules, r);
                }
                push_verified_match(
                    stem_cand,
                    segs,
                    rules,
                    VerbalConstruction::NonFinite,
                    Some(TenseTag::Past),
                    Polarity::Affirmative,
                    MoodTag::Conditional,
                    None,
                    role,
                    lexicon,
                    budget,
                    cache,
                    out,
                );
            }
        }
    }

    // 2. Negative conditional: `neg_stem + விட்டால்`
    const VITTAAL: &str = "\u{0BB5}\u{0BBF}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BBE}\u{0BB2}\u{0BCD}";
    if let Some((rem_neg, v_span)) = peel_suffix_units(units, VITTAAL) {
        let vikuti_seg = segment_from_span(
            MorphemeSlot::Vikuti,
            VITTAAL,
            nfc_surface,
            "negative_conditional",
            v_span,
        );
        for (stem_cand, id_segs, rules) in match_neg_stem(nfc_surface, &rem_neg, role, index, true)
        {
            let mut segs = id_segs;
            segs.push(vikuti_seg.clone());
            push_verified_match(
                stem_cand,
                segs,
                rules,
                VerbalConstruction::NonFinite,
                None,
                Polarity::Negative,
                MoodTag::NegativeConditional,
                None,
                role,
                lexicon,
                budget,
                cache,
                out,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_nonfinite(
    nfc_surface: &str,
    units: &[UnitNode],
    role: StemRole,
    index: &'static VerbIndex,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
    out: &mut Vec<ConstructionMatch>,
) {
    // 1. Negative vinaiyecham (`-து`, `-மல்`) & negative peyarecham (`-த`)
    for (tail, mood, gloss) in [
        (TU, MoodTag::Vinaiyecham, "neg_vinaiyecham"),
        (
            "\u{0BAE}\u{0BB2}\u{0BCD}",
            MoodTag::Vinaiyecham,
            "neg_vinaiyecham",
        ),
        ("\u{0BA4}", MoodTag::Peyarecham, "neg_peyarecham"),
    ] {
        if let Some((rem_neg, v_span)) = peel_suffix_units(units, tail) {
            let vikuti_seg =
                segment_from_span(MorphemeSlot::Vikuti, tail, nfc_surface, gloss, v_span);
            for (stem_cand, id_segs, rules) in
                match_neg_stem(nfc_surface, &rem_neg, role, index, true)
            {
                let mut segs = id_segs;
                segs.push(vikuti_seg.clone());
                push_verified_match(
                    stem_cand,
                    segs,
                    rules,
                    VerbalConstruction::NonFinite,
                    None,
                    Polarity::Negative,
                    mood,
                    None,
                    role,
                    lexicon,
                    budget,
                    cache,
                    out,
                );
            }
        }
    }

    // 2. Infinitive
    for (stem_cand, inf_segs, rules) in
        match_infinitive_units(nfc_surface, units, role, index, true)
    {
        push_verified_match(
            stem_cand,
            inf_segs,
            rules,
            VerbalConstruction::NonFinite,
            None,
            Polarity::Affirmative,
            MoodTag::Infinitive,
            None,
            role,
            lexicon,
            budget,
            cache,
            out,
        );
    }

    // 3. Affirmative vinaiyecham (AvP)
    for (stem_cand, avp_segs, rules) in match_avp_units(nfc_surface, units, role, index, true) {
        push_verified_match(
            stem_cand,
            avp_segs,
            rules,
            VerbalConstruction::NonFinite,
            Some(TenseTag::Past),
            Polarity::Affirmative,
            MoodTag::Vinaiyecham,
            None,
            role,
            lexicon,
            budget,
            cache,
            out,
        );
    }

    // 4. Past & Present Peyarecham (`past/pres_stem + அ`)
    if let Some((tense_units, a_span)) = peel_suffix_units(units, A) {
        if a_span.fused_left {
            let vikuti_seg =
                segment_from_span(MorphemeSlot::Vikuti, A, nfc_surface, "peyarecham", a_span);
            for (stem_cand, id_segs, mut rules) in
                match_present_stem(nfc_surface, &tense_units, role, index, true)
            {
                push_rule(&mut rules, "nannool_204_udalmel_uyir");
                let mut segs = id_segs;
                segs.push(vikuti_seg.clone());
                push_verified_match(
                    stem_cand,
                    segs,
                    rules,
                    VerbalConstruction::NonFinite,
                    Some(TenseTag::Present),
                    Polarity::Affirmative,
                    MoodTag::Peyarecham,
                    None,
                    role,
                    lexicon,
                    budget,
                    cache,
                    out,
                );
            }
            for (stem_cand, id_segs, mut rules) in
                match_past_stem(nfc_surface, &tense_units, role, index, true, true)
            {
                push_rule(&mut rules, "nannool_204_udalmel_uyir");
                let mut segs = id_segs;
                segs.push(vikuti_seg.clone());
                push_verified_match(
                    stem_cand,
                    segs,
                    rules,
                    VerbalConstruction::NonFinite,
                    Some(TenseTag::Past),
                    Polarity::Affirmative,
                    MoodTag::Peyarecham,
                    None,
                    role,
                    lexicon,
                    budget,
                    cache,
                    out,
                );
            }
        }
    }

    // 5. Verbal noun (`தல்`, `த்தல்`, `கை`, `க்கை`, `அல்`)
    for &sfx in &index.constructions.verbal_noun_forms {
        let Some((pre, v_span)) = peel_suffix_units(units, sfx) else {
            continue;
        };
        let vikuti_seg = segment_from_span(
            MorphemeSlot::Vikuti,
            sfx,
            nfc_surface,
            "verbal_noun",
            v_span,
        );
        let strong_vn = sfx == "\u{0BA4}\u{0BCD}\u{0BA4}\u{0BB2}\u{0BCD}"
            || sfx == "\u{0B95}\u{0BCD}\u{0B95}\u{0BC8}";
        if strong_vn {
            if let Some(pakuti_span) = span_of_units(&pre) {
                let lemma = join_units(&pre);
                for p in &index.paradigms {
                    if p.strong
                        && (p.verbal_noun_suffix == sfx || sfx.ends_with("\u{0B95}\u{0BC8}"))
                    {
                        let cand = StemCandidate {
                            lemma: lemma.clone(),
                            exact_irregular: None,
                            required_class: Some(p.sub_class),
                            pakuti_seg: build_root_seg(
                                nfc_surface,
                                role,
                                &lemma,
                                "root",
                                pakuti_span,
                            ),
                            prefix_segs: Vec::new(),
                            rules: Vec::new(),
                            has_227: false,
                            allow_rule_inferred: true,
                            analysis_only: false,
                        };
                        push_verified_match(
                            cand,
                            vec![vikuti_seg.clone()],
                            Vec::new(),
                            VerbalConstruction::NonFinite,
                            None,
                            Polarity::Affirmative,
                            MoodTag::VerbalNoun,
                            None,
                            role,
                            lexicon,
                            budget,
                            cache,
                            out,
                        );
                    }
                }
            }
        } else if sfx == "\u{0BA4}\u{0BB2}\u{0BCD}" {
            let pre_text = join_units(&pre);
            if let Some(pakuti_span) = span_of_units(&pre) {
                for ir in &index.irregulars {
                    let pres_base = ir
                        .present_stem
                        .strip_suffix(index.present_kiry_form)
                        .unwrap_or("");
                    let matched_irreg = match ir.lemma {
                        "\u{0B9A}\u{0BCA}\u{0BB2}\u{0BCD}" => {
                            pre_text == "\u{0B9A}\u{0BCA}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BC1}"
                        }
                        "\u{0B95}\u{0BBE}\u{0BA3}\u{0BCD}" => {
                            pre_text == "\u{0B95}\u{0BBE}\u{0BA3}\u{0BC1}"
                        }
                        "\u{0BA8}\u{0BBF}\u{0BB2}\u{0BCD}" => false,
                        _ => {
                            pre_text == ir.lemma || (!pres_base.is_empty() && pre_text == pres_base)
                        }
                    };
                    if matched_irreg {
                        let gloss = if pre_text == ir.lemma {
                            "root"
                        } else {
                            "root_irregular"
                        };
                        let cand = StemCandidate {
                            lemma: ir.lemma.to_owned(),
                            exact_irregular: Some(ir),
                            required_class: None,
                            pakuti_seg: build_root_seg(
                                nfc_surface,
                                role,
                                ir.lemma,
                                gloss,
                                pakuti_span,
                            ),
                            prefix_segs: Vec::new(),
                            rules: Vec::new(),
                            has_227: false,
                            allow_rule_inferred: false,
                            analysis_only: false,
                        };
                        push_verified_match(
                            cand,
                            vec![vikuti_seg.clone()],
                            Vec::new(),
                            VerbalConstruction::NonFinite,
                            None,
                            Polarity::Affirmative,
                            MoodTag::VerbalNoun,
                            None,
                            role,
                            lexicon,
                            budget,
                            cache,
                            out,
                        );
                    }
                }
            }
            for p in &index.paradigms {
                if p.verbal_noun_suffix != "\u{0BA4}\u{0BB2}\u{0BCD}" {
                    continue;
                }
                let (lemma_opt, gloss, has_227, rules) = match p.sub_class {
                    VerbSubClass::Class5c => (
                        replace_trailing_unit(&pre_text, TT_MEI, LL_MEI),
                        "stem_ll_to_t",
                        true,
                        vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                    ),
                    VerbSubClass::Class5b => (
                        replace_trailing_unit(&pre_text, RR_MEI, L_MEI),
                        "stem_l_to_r",
                        true,
                        vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                    ),
                    _ => (Some(pre_text.clone()), "root", false, Vec::new()),
                };
                if let (Some(lemma), Some(pakuti_span)) = (lemma_opt, span_of_units(&pre)) {
                    let cand = StemCandidate {
                        lemma: lemma.clone(),
                        exact_irregular: None,
                        required_class: Some(p.sub_class),
                        pakuti_seg: build_root_seg(nfc_surface, role, &lemma, gloss, pakuti_span),
                        prefix_segs: Vec::new(),
                        rules,
                        has_227,
                        allow_rule_inferred: false,
                        analysis_only: false,
                    };
                    push_verified_match(
                        cand,
                        vec![vikuti_seg.clone()],
                        Vec::new(),
                        VerbalConstruction::NonFinite,
                        None,
                        Polarity::Affirmative,
                        MoodTag::VerbalNoun,
                        None,
                        role,
                        lexicon,
                        budget,
                        cache,
                        out,
                    );
                }
            }
        } else if sfx == "\u{0B95}\u{0BC8}" {
            if let Some(pakuti_span) = span_of_units(&pre) {
                let pre_text = join_units(&pre);
                for ir in &index.irregulars {
                    let pres_base = ir
                        .present_stem
                        .strip_suffix(index.present_kiry_form)
                        .unwrap_or("");
                    if (!pres_base.is_empty() && pre_text == pres_base)
                        || (ir.lemma == "\u{0B86}\u{0B95}\u{0BC1}" && pre_text == ir.lemma)
                    {
                        let (gloss, rules, has_227) = if pre_text == ir.lemma {
                            ("root", Vec::new(), false)
                        } else if ir.lemma == "\u{0BA8}\u{0BBF}\u{0BB2}\u{0BCD}" {
                            (
                                "stem_l_to_r",
                                vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                                true,
                            )
                        } else {
                            ("root_irregular", Vec::new(), false)
                        };
                        let cand = StemCandidate {
                            lemma: ir.lemma.to_owned(),
                            exact_irregular: Some(ir),
                            required_class: None,
                            pakuti_seg: build_root_seg(
                                nfc_surface,
                                role,
                                ir.lemma,
                                gloss,
                                pakuti_span,
                            ),
                            prefix_segs: Vec::new(),
                            rules,
                            has_227,
                            allow_rule_inferred: false,
                            analysis_only: false,
                        };
                        push_verified_match(
                            cand,
                            vec![vikuti_seg.clone()],
                            Vec::new(),
                            VerbalConstruction::NonFinite,
                            None,
                            Polarity::Affirmative,
                            MoodTag::VerbalNoun,
                            None,
                            role,
                            lexicon,
                            budget,
                            cache,
                            out,
                        );
                    }
                }
                for p in &index.paradigms {
                    if !p.strong {
                        let (lemma_opt, gloss, has_227, rules) = match p.sub_class {
                            VerbSubClass::Class5c => (
                                replace_trailing_unit(&pre_text, TT_MEI, LL_MEI),
                                "stem_ll_to_t",
                                true,
                                vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                            ),
                            VerbSubClass::Class5b => (
                                replace_trailing_unit(&pre_text, RR_MEI, L_MEI),
                                "stem_l_to_r",
                                true,
                                vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                            ),
                            _ => (Some(pre_text.clone()), "root", false, Vec::new()),
                        };
                        if let Some(lemma) = lemma_opt {
                            let cand = StemCandidate {
                                lemma: lemma.clone(),
                                exact_irregular: None,
                                required_class: Some(p.sub_class),
                                pakuti_seg: build_root_seg(
                                    nfc_surface,
                                    role,
                                    &lemma,
                                    gloss,
                                    pakuti_span,
                                ),
                                prefix_segs: Vec::new(),
                                rules,
                                has_227,
                                allow_rule_inferred: false,
                                analysis_only: false,
                            };
                            push_verified_match(
                                cand,
                                vec![vikuti_seg.clone()],
                                Vec::new(),
                                VerbalConstruction::NonFinite,
                                None,
                                Polarity::Affirmative,
                                MoodTag::VerbalNoun,
                                None,
                                role,
                                lexicon,
                                budget,
                                cache,
                                out,
                            );
                        }
                    }
                }
            }
        } else if sfx == "\u{0B85}\u{0BB2}\u{0BCD}" {
            if v_span.fused_left {
                if let Some(last) = pre.last() {
                    if is_native_mei(&last.text) {
                        if let Ok(a_unit) = compose_uyirmei(&last.text, A) {
                            let mut inf_units = pre.clone();
                            if let Some(u) = inf_units.last_mut() {
                                u.text = a_unit;
                                u.fused_right = false;
                            }
                            let inf_text = join_units(&inf_units);
                            if let Some(lemmas) = index.irreg_infinitive.get(inf_text.as_str()) {
                                for &lemma in lemmas {
                                    if let Some(ir) = find_irregular(index, lemma) {
                                        if let Some((cand, _inf_segs)) = match_irregular_infinitive(
                                            nfc_surface,
                                            &inf_units,
                                            ir,
                                            role,
                                        ) {
                                            if cand.pakuti_seg.end_unit == v_span.start_unit + 1
                                                || cand.prefix_segs.last().is_some_and(|s| {
                                                    s.end_unit == v_span.start_unit + 1
                                                })
                                            {
                                                let mut rules =
                                                    vec!["nannool_204_udalmel_uyir".to_owned()];
                                                push_verified_match(
                                                    cand,
                                                    vec![vikuti_seg.clone()],
                                                    std::mem::take(&mut rules),
                                                    VerbalConstruction::NonFinite,
                                                    None,
                                                    Polarity::Affirmative,
                                                    MoodTag::VerbalNoun,
                                                    None,
                                                    role,
                                                    lexicon,
                                                    budget,
                                                    cache,
                                                    out,
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            for mut cand in invert_vowel_boundary_stems_units(nfc_surface, &pre, role, false) {
                let mut rules = Vec::new();
                if v_span.fused_left {
                    push_rule(&mut rules, "nannool_204_udalmel_uyir");
                }
                for p in &index.paradigms {
                    cand.required_class = Some(p.sub_class);
                    push_verified_match(
                        cand.clone(),
                        vec![vikuti_seg.clone()],
                        rules.clone(),
                        VerbalConstruction::NonFinite,
                        None,
                        Polarity::Affirmative,
                        MoodTag::VerbalNoun,
                        None,
                        role,
                        lexicon,
                        budget,
                        cache,
                        out,
                    );
                }
            }
        }
    }
    // Irregular `நில் + தல் -> நிற்றல்`.
    if let Some((pre_ral, ral_span)) = peel_suffix_units(units, "\u{0BB1}\u{0BB2}\u{0BCD}") {
        if join_units(&pre_ral) == "\u{0BA8}\u{0BBF}\u{0BB1}\u{0BCD}" {
            if let (Some(ir), Some(pakuti_span)) = (
                find_irregular(index, "\u{0BA8}\u{0BBF}\u{0BB2}\u{0BCD}"),
                span_of_units(&pre_ral),
            ) {
                let vikuti_seg = segment_from_span(
                    MorphemeSlot::Vikuti,
                    "\u{0BA4}\u{0BB2}\u{0BCD}",
                    nfc_surface,
                    "verbal_noun",
                    ral_span,
                );
                let cand = StemCandidate {
                    lemma: ir.lemma.to_owned(),
                    exact_irregular: Some(ir),
                    required_class: None,
                    pakuti_seg: build_root_seg(
                        nfc_surface,
                        role,
                        ir.lemma,
                        "stem_l_to_r",
                        pakuti_span,
                    ),
                    prefix_segs: Vec::new(),
                    rules: vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                    has_227: true,
                    allow_rule_inferred: false,
                    analysis_only: false,
                };
                push_verified_match(
                    cand,
                    vec![vikuti_seg],
                    Vec::new(),
                    VerbalConstruction::NonFinite,
                    None,
                    Polarity::Affirmative,
                    MoodTag::VerbalNoun,
                    None,
                    role,
                    lexicon,
                    budget,
                    cache,
                    out,
                );
            }
        }
    }
}

/// Output of bounded participial-noun recovery across outer nominal slices.
pub(crate) struct ParticipialNounsResult {
    pub candidates: Vec<(MorphAnalysis, AnalysisEvidence)>,
    pub states_exhausted: bool,
    pub truncated: bool,
}

/// Participial noun recovery (`NOMINALIZER_HEAD` + outer `nominal::peel_outer_slices`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn collect_participial_nouns(
    nfc_surface: &str,
    host_units: &[UnitNode],
    clitic_cand: &CliticCandidate,
    index: &'static VerbIndex,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    search_budget: &mut SearchBudget,
    states_visited: &mut usize,
    max_states: usize,
    raw_count: usize,
    max_proposals: usize,
    cache: &mut BTreeMap<String, VerbClassResolution>,
) -> ParticipialNounsResult {
    // Charge the first outer nominal slice (`Option A` bare slice) before calling `peel_outer_slices`
    // so an exhausted budget skips slice peeling and lexicon lookups altogether.
    if *states_visited >= max_states || raw_count >= max_proposals * 4 {
        return ParticipialNounsResult {
            candidates: Vec::new(),
            states_exhausted: *states_visited >= max_states,
            truncated: true,
        };
    }
    if !search_budget.try_visit_state() {
        return ParticipialNounsResult {
            candidates: Vec::new(),
            states_exhausted: true,
            truncated: true,
        };
    }
    *states_visited += 1;

    let slices = peel_outer_slices(nfc_surface, host_units, clitic_cand);
    let mut out = Vec::new();
    let mut states_exhausted = false;
    let mut truncated = false;

    for (slice_idx, slice) in slices.iter().enumerate() {
        if slice_idx > 0 {
            if *states_visited >= max_states || raw_count + out.len() >= max_proposals * 4 {
                states_exhausted = *states_visited >= max_states;
                truncated = true;
                break;
            }
            if !search_budget.try_visit_state() {
                states_exhausted = true;
                truncated = true;
                break;
            }
            *states_visited += 1;
        }
        for nom_row in tables::NOMINALIZER_HEAD {
            let Some(nom_form) = nom_row.text("form") else {
                continue;
            };
            let Some(nom_png) = nom_row
                .text("png")
                .and_then(crate::stem::verb::parse_png_tag)
            else {
                continue;
            };
            let base_number = if nom_form
                == "\u{0B85}\u{0BB5}\u{0BB0}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}"
                || nom_form == AVAI
            {
                NumberTag::Plural
            } else {
                NumberTag::Singular
            };

            let nom_branches =
                match_nominalizer_head(nfc_surface, slice, nom_form, nom_png, base_number);
            for branch in nom_branches {
                let attaches: Vec<&'static str> = nom_row.texts("attaches_to").collect();
                let participles = match_participle_for_nominalizer(
                    nfc_surface,
                    &branch.rem_units,
                    &attaches,
                    index,
                );
                for pm in participles {
                    let Some(resolved) =
                        verify_stem_candidate(&pm.stem_cand, lexicon, budget, cache)
                    else {
                        continue;
                    };
                    let mut segments = vec![pm.stem_cand.pakuti_seg.clone()];
                    segments.extend(pm.stem_cand.prefix_segs.iter().cloned());
                    segments.extend(pm.segments);
                    segments.extend(branch.segments.iter().cloned());

                    let mut all_rules = pm.stem_cand.rules.clone();
                    for r in pm.rules {
                        push_rule(&mut all_rules, &r);
                    }
                    for r in &branch.rules {
                        push_rule(&mut all_rules, r);
                    }

                    let (postpositions, clitics, _has_postposition, clitic_ao) =
                        append_slice_and_clitics(nfc_surface, slice, &mut segments, &mut all_rules);
                    finalize_single_verb_rules(&mut all_rules, pm.stem_cand.has_227);
                    crate::verbal::order_verbal_rules(&mut all_rules, false);

                    let (case_number, case_tag, case_ao) = match slice.case.as_ref() {
                        Some(c) => (c.case_number, c.case_tag, c.analysis_only),
                        None => (1, CaseTag::Nominative, false),
                    };

                    let affix_layers = segments
                        .iter()
                        .filter(|seg| {
                            !matches!(seg.slot, MorphemeSlot::Pakuti | MorphemeSlot::Sandhi)
                        })
                        .count();

                    let analysis = MorphAnalysis {
                        lemma: resolved.lemma,
                        pos: PosTag::Verb,
                        stem_source: resolved.stem_source,
                        features: GrammaticalFeatures {
                            construction: Some(VerbalConstruction::ParticipialNoun),
                            verb_class: Some(resolved.verb_class),
                            verb_class_source: Some(resolved.verb_class_source),
                            number: Some(branch.number),
                            case_number: Some(case_number),
                            case: Some(case_tag),
                            tense: pm.tense,
                            polarity: Some(pm.polarity),
                            mood: Some(MoodTag::ParticipialNoun),
                            png: Some(nom_png),
                            nominalizer: Some(nom_form.to_owned()),
                            auxiliaries: Vec::new(),
                            postpositions,
                            clitics,
                        },
                        segments,
                        punarchi_rules: all_rules,
                    };
                    let evidence = AnalysisEvidence {
                        exact_pos_match: resolved.stem_source == StemSource::LexiconVerified,
                        analysis_only: pm.stem_cand.analysis_only || case_ao || clitic_ao,
                        exact_construction: true,
                        affix_layers,
                    };
                    out.push((analysis, evidence));
                }
            }
        }
    }

    ParticipialNounsResult {
        candidates: out,
        states_exhausted,
        truncated,
    }
}

struct NomHeadBranch {
    rem_units: Vec<UnitNode>,
    number: NumberTag,
    segments: Vec<MorphemeSegment>,
    rules: Vec<String>,
}

fn match_nominalizer_head(
    nfc_surface: &str,
    slice: &OuterSlice<'_>,
    nom_form: &'static str,
    nom_png: PngTag,
    base_number: NumberTag,
) -> Vec<NomHeadBranch> {
    let mut branches = Vec::new();
    let gloss = png_gloss(nom_png);
    let case_info = slice.case.as_ref();
    let post_governs = slice.postposition.as_ref().map(|p| p.governs_case);

    // Reject pronoun-only `அக்கு` case on participial nouns.
    if case_info.is_some_and(|c| c.id == "case_4_akku") {
        return branches;
    }

    // Helper to check `case_4_kku` validity on consonantal heads.
    let check_kku = |ends_in_y_r_zh: bool, is_u_final: bool| -> bool {
        let Some(c) = case_info else { return true };
        if c.id == "case_4_kku" {
            return ends_in_y_r_zh || is_u_final;
        }
        true
    };

    if nom_form == ATU {
        let is_bare = case_info.is_none() && matches!(post_governs, None | Some("nominative"));
        if is_bare {
            if let Some((rem, span)) = peel_suffix_units(&slice.stem_units, ATU) {
                let valid_clitic_fusion = !span.fused_right
                    || (slice.postposition.is_none()
                        && !slice.clitic_candidate.clitics.is_empty()
                        && slice.stem_units.last().is_some_and(|u| {
                            u.fused_right
                                && matches!(
                                    u.text.as_str(),
                                    "\u{0BA4}\u{0BC1}" | "\u{0BA4}\u{0BCD}"
                                )
                        }));
                if span.fused_left && valid_clitic_fusion {
                    branches.push(NomHeadBranch {
                        rem_units: rem,
                        number: NumberTag::Singular,
                        segments: vec![segment_from_span(
                            MorphemeSlot::Nominalizer,
                            ATU,
                            nfc_surface,
                            gloss,
                            span,
                        )],
                        rules: vec!["nannool_204_udalmel_uyir".to_owned()],
                    });
                }
            }
        }
        // `அது` with `mutriyalugaram_elision` (e.g. `செய்ததை`, `செய்ததில்`, `செய்ததால்`):
        let allows_elision = case_info.is_some_and(|c| c.requires_singular_oblique)
            || (case_info.is_none() && post_governs == Some("oblique"));
        if allows_elision
            && slice
                .stem_units
                .last()
                .is_some_and(|u| u.fused_right && u.text == T_MEI)
        {
            if let Some((rem, mut span)) = peel_suffix_units(&slice.stem_units, ATU) {
                if span.fused_left && span.fused_right {
                    // Extend `nominalizer` surface span to include the fused outer vowel unit
                    // when `case` starts at the fused `தை`/`தில்`/`தால்` unit (e.g. `செய்ததை`: `ததை` + `தை`).
                    if let Some(c) = case_info {
                        if let Some(first_c_seg) = c.segments.first() {
                            if first_c_seg.fused_left {
                                if let Some(first_u) =
                                    collect_units(&nfc_surface[first_c_seg.start_byte..]).first()
                                {
                                    span.end_byte = first_c_seg.start_byte + first_u.end_byte;
                                    span.end_unit = first_c_seg.start_unit + 1;
                                }
                            }
                        }
                    }
                    branches.push(NomHeadBranch {
                        rem_units: rem,
                        number: NumberTag::Singular,
                        segments: vec![segment_from_span(
                            MorphemeSlot::Nominalizer,
                            ATU,
                            nfc_surface,
                            gloss,
                            span,
                        )],
                        rules: vec![
                            "nannool_164_mutriyalugaram_elision".to_owned(),
                            "nannool_204_udalmel_uyir".to_owned(),
                        ],
                    });
                }
            }
        }
        // `அது` + `chariyai_an` (`செய்ததனை`, `செய்ததற்கு`, `செய்ததனால்`)
        if let Some(c) = case_info {
            let is_ku = c.id == "case_4_ku";
            if is_ku || c.requires_singular_oblique {
                let target_an = if is_ku { AR_CHARIYAI } else { AN_CHARIYAI };
                if let Some((before_an, an_span)) = peel_suffix_units(&slice.stem_units, target_an)
                {
                    if let Some((rem, mut atu_span)) = peel_suffix_units(&before_an, ATU) {
                        if atu_span.fused_left && atu_span.fused_right {
                            atu_span.end_byte =
                                an_span.start_byte + an_span.surface_first_len(nfc_surface);
                            let mut rules = vec![
                                "nannool_164_mutriyalugaram_elision".to_owned(),
                                "nannool_244_chariyai_an".to_owned(),
                                "nannool_204_udalmel_uyir".to_owned(),
                            ];
                            if is_ku {
                                push_rule(&mut rules, "nannool_209_nna_na_vetrumai_stop");
                            }
                            branches.push(NomHeadBranch {
                                rem_units: rem,
                                number: NumberTag::Singular,
                                segments: vec![
                                    segment_from_span(
                                        MorphemeSlot::Nominalizer,
                                        ATU,
                                        nfc_surface,
                                        gloss,
                                        atu_span,
                                    ),
                                    segment_from_span(
                                        MorphemeSlot::Chariyai,
                                        AN_CHARIYAI,
                                        nfc_surface,
                                        "chariyai_an",
                                        an_span,
                                    ),
                                ],
                                rules,
                            });
                        }
                    }
                }
            }
        }
        return branches;
    }

    if nom_form == AVAI {
        // Bare `அவை` (or with `chariyai_in`? No, bare or plural `கள்` or `அற்று`).
        if case_info.is_none_or(|c| c.allowed_after_plural) {
            // Optional `கள்` plural (`படித்தவைகள்`)
            if let Some((before_kal, kal_span)) = peel_suffix_units(&slice.stem_units, KAL) {
                if let Some((rem, nom_span)) = peel_suffix_units(&before_kal, AVAI) {
                    if nom_span.fused_left {
                        branches.push(NomHeadBranch {
                            rem_units: rem,
                            number: NumberTag::Plural,
                            segments: vec![
                                segment_from_span(
                                    MorphemeSlot::Nominalizer,
                                    AVAI,
                                    nfc_surface,
                                    gloss,
                                    nom_span,
                                ),
                                segment_from_span(
                                    MorphemeSlot::Plural,
                                    KAL,
                                    nfc_surface,
                                    "plural",
                                    kal_span,
                                ),
                            ],
                            rules: vec!["nannool_204_udalmel_uyir".to_owned()],
                        });
                    }
                }
            }
            if check_kku(false, false) && case_info.is_none_or(|c| c.id != "case_4_kku") {
                if let Some((rem, nom_span)) = peel_suffix_units(&slice.stem_units, AVAI) {
                    if nom_span.fused_left {
                        branches.push(NomHeadBranch {
                            rem_units: rem,
                            number: NumberTag::Plural,
                            segments: vec![segment_from_span(
                                MorphemeSlot::Nominalizer,
                                AVAI,
                                nfc_surface,
                                gloss,
                                nom_span,
                            )],
                            rules: vec!["nannool_204_udalmel_uyir".to_owned()],
                        });
                    }
                }
            }
        }
        // `அவை` + `அற்று` (`படித்தவற்றை`, `படித்தவற்றில்`)
        let requires_obl = case_info.is_none_or(|c| c.requires_singular_oblique)
            || case_info.is_some_and(|c| c.id == "case_4_kku");
        if requires_obl {
            let mut sub_branches: Vec<(Vec<UnitNode>, Option<MorphemeSegment>, Vec<String>)> =
                vec![(slice.stem_units.clone(), None, Vec::new())];
            if let Some(c) = case_info {
                if chariyai_in_allows_case(c) {
                    if let Some((rem, seg, in_rules)) =
                        peel_chariyai_in_units(nfc_surface, &slice.stem_units, c.id)
                    {
                        sub_branches.push((rem, Some(seg), in_rules));
                    }
                }
            }
            for (units_before_arru, in_seg, in_rules) in sub_branches {
                if let Some((before_arru, arru_span)) =
                    peel_suffix_units(&units_before_arru, ARRU_CHARIYAI)
                {
                    if let Some((rem, nom_span)) = peel_suffix_units(&before_arru, AV) {
                        if nom_span.fused_left && nom_span.fused_right {
                            let mut segs = vec![
                                segment_from_span(
                                    MorphemeSlot::Nominalizer,
                                    AVAI,
                                    nfc_surface,
                                    gloss,
                                    nom_span,
                                ),
                                segment_from_span(
                                    MorphemeSlot::Chariyai,
                                    ARRU_CHARIYAI,
                                    nfc_surface,
                                    "chariyai_arru",
                                    arru_span,
                                ),
                            ];
                            if let Some(s) = in_seg {
                                segs.push(s);
                            }
                            let mut rules = vec![
                                "nannool_244_chariyai_arru".to_owned(),
                                "nannool_204_udalmel_uyir".to_owned(),
                            ];
                            if arru_span.fused_right {
                                push_rule(&mut rules, "nannool_164_kurriyalugaram_elision");
                            }
                            rules.extend(in_rules);
                            branches.push(NomHeadBranch {
                                rem_units: rem,
                                number: NumberTag::Plural,
                                segments: segs,
                                rules,
                            });
                        }
                    }
                }
            }
        }
        return branches;
    }

    // Consonantal heads: `அவன்`, `அவள்`, `அவர்`, `அவர்கள்`
    let allowed_num = if base_number == NumberTag::Plural {
        case_info.is_none_or(|c| c.allowed_after_plural)
    } else {
        true
    };
    let ends_r = nom_form == "\u{0B85}\u{0BB5}\u{0BB0}\u{0BCD}";
    if allowed_num && check_kku(ends_r, false) {
        let mut sub_branches: Vec<(Vec<UnitNode>, Option<MorphemeSegment>, Vec<String>)> =
            vec![(slice.stem_units.clone(), None, Vec::new())];
        if let Some(c) = case_info {
            if chariyai_in_allows_case(c) {
                if let Some((rem, seg, in_rules)) =
                    peel_chariyai_in_units(nfc_surface, &slice.stem_units, c.id)
                {
                    sub_branches.push((rem, Some(seg), in_rules));
                }
            }
        }
        for (units_before_nom, in_seg, in_rules) in sub_branches {
            if let Some((rem, nom_span)) = peel_suffix_units(&units_before_nom, nom_form) {
                if nom_span.fused_left {
                    let mut segs = vec![segment_from_span(
                        MorphemeSlot::Nominalizer,
                        nom_form,
                        nfc_surface,
                        gloss,
                        nom_span,
                    )];
                    if let Some(s) = in_seg {
                        segs.push(s);
                    }
                    let mut rules = vec!["nannool_204_udalmel_uyir".to_owned()];
                    rules.extend(in_rules);
                    branches.push(NomHeadBranch {
                        rem_units: rem,
                        number: base_number,
                        segments: segs,
                        rules,
                    });
                }
            }
        }
    }

    branches
}

trait UnitSpanExt {
    fn surface_first_len(&self, s: &str) -> usize;
}
impl UnitSpanExt for UnitSpan {
    fn surface_first_len(&self, s: &str) -> usize {
        Letters::new(&s[self.start_byte..self.end_byte])
            .next()
            .map_or(0, str::len)
    }
}

struct ParticipleStemMatch {
    stem_cand: StemCandidate,
    segments: Vec<MorphemeSegment>,
    rules: Vec<String>,
    tense: Option<TenseTag>,
    polarity: Polarity,
}

fn match_participle_for_nominalizer(
    nfc_surface: &str,
    rem_before_nom: &[UnitNode],
    attaches_to: &[&'static str],
    index: &'static VerbIndex,
) -> Vec<ParticipleStemMatch> {
    let mut out = Vec::new();
    let role = StemRole::MainVerb;

    if attaches_to.contains(&"past_peyarecham") {
        for (stem_cand, segments, rules) in
            match_past_stem(nfc_surface, rem_before_nom, role, index, true, true)
        {
            out.push(ParticipleStemMatch {
                stem_cand,
                segments,
                rules,
                tense: Some(TenseTag::Past),
                polarity: Polarity::Affirmative,
            });
        }
    }

    if attaches_to.contains(&"present_peyarecham") {
        for (stem_cand, segments, rules) in
            match_present_stem(nfc_surface, rem_before_nom, role, index, true)
        {
            out.push(ParticipleStemMatch {
                stem_cand,
                segments,
                rules,
                tense: Some(TenseTag::Present),
                polarity: Polarity::Affirmative,
            });
        }
    }

    if attaches_to.contains(&"future_personal") || attaches_to.contains(&"future_neuter") {
        let wants_personal = attaches_to.contains(&"future_personal");
        let wants_neuter = attaches_to.contains(&"future_neuter");
        for (stem_cand, segments, rules) in match_future_participle_stem(
            nfc_surface,
            rem_before_nom,
            role,
            index,
            wants_personal,
            wants_neuter,
        ) {
            out.push(ParticipleStemMatch {
                stem_cand,
                segments,
                rules,
                tense: Some(TenseTag::Future),
                polarity: Polarity::Affirmative,
            });
        }
    }

    if attaches_to.contains(&"neg_peyarecham") {
        if let Some((rem_neg, t_span)) = peel_suffix_units(rem_before_nom, T_MEI) {
            if t_span.fused_right {
                let vikuti_seg = segment_from_span(
                    MorphemeSlot::Vikuti,
                    T_MEI,
                    nfc_surface,
                    "neg_peyarecham",
                    t_span,
                );
                for (stem_cand, mut segments, rules) in
                    match_neg_stem(nfc_surface, &rem_neg, role, index, true)
                {
                    segments.push(vikuti_seg.clone());
                    out.push(ParticipleStemMatch {
                        stem_cand,
                        segments,
                        rules,
                        tense: None,
                        polarity: Polarity::Negative,
                    });
                }
            }
        }
    }

    out
}

// ============================================================================
// Stem-level inverse matchers (present, past, future, future_neut, inf, avp, neg)
// ============================================================================

fn match_present_stem(
    nfc_surface: &str,
    tense_units: &[UnitNode],
    role: StemRole,
    index: &'static VerbIndex,
    allow_rule_inferred: bool,
) -> Vec<(StemCandidate, Vec<MorphemeSegment>, Vec<String>)> {
    let mut out = Vec::new();
    for idainilai in [index.present_kiry_form, index.present_kinru_form] {
        if idainilai.is_empty() {
            continue;
        }
        let Some((pre_present, id_span)) = peel_suffix_units(tense_units, idainilai) else {
            continue;
        };
        let id_seg = segment_from_span(
            MorphemeSlot::Idainilai,
            idainilai,
            nfc_surface,
            "present",
            id_span,
        );
        let mut id_rules = Vec::new();
        if id_span.fused_right {
            push_rule(&mut id_rules, "nannool_164_kurriyalugaram_elision");
        }

        let pre_text = join_units(&pre_present);
        // 1. Irregulars (matching `ir.present_stem` prefix before `கிறு`)
        for ir in &index.irregulars {
            let expected_pre = ir
                .present_stem
                .strip_suffix(index.present_kiry_form)
                .unwrap_or("");
            if !expected_pre.is_empty() && expected_pre == pre_text {
                if let Some(pakuti_span) = span_of_units(&pre_present) {
                    let (gloss, rules, has_227) = if pre_text == ir.lemma {
                        ("root", Vec::new(), false)
                    } else if ir.lemma == "\u{0BA8}\u{0BBF}\u{0BB2}\u{0BCD}" {
                        (
                            "stem_l_to_r",
                            vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                            true,
                        )
                    } else {
                        ("root_irregular", Vec::new(), false)
                    };
                    out.push((
                        StemCandidate {
                            lemma: ir.lemma.to_owned(),
                            exact_irregular: Some(ir),
                            required_class: None,
                            pakuti_seg: build_root_seg(
                                nfc_surface,
                                role,
                                ir.lemma,
                                gloss,
                                pakuti_span,
                            ),
                            prefix_segs: Vec::new(),
                            rules,
                            has_227,
                            allow_rule_inferred: false,
                            analysis_only: false,
                        },
                        vec![id_seg.clone()],
                        id_rules.clone(),
                    ));
                }
            }
        }

        // 2. Regular paradigms
        for p in &index.paradigms {
            if !p.present_sandhi.is_empty() {
                if let Some((stem_units, s_span)) =
                    peel_suffix_units(&pre_present, p.present_sandhi)
                {
                    if let Some(pakuti_span) = span_of_units(&stem_units) {
                        let lemma = join_units(&stem_units);
                        let sandhi_seg = segment_from_span(
                            MorphemeSlot::Sandhi,
                            p.present_sandhi,
                            nfc_surface,
                            "strong_sandhi",
                            s_span,
                        );
                        out.push((
                            StemCandidate {
                                lemma: lemma.clone(),
                                exact_irregular: None,
                                required_class: Some(p.sub_class),
                                pakuti_seg: build_root_seg(
                                    nfc_surface,
                                    role,
                                    &lemma,
                                    "root",
                                    pakuti_span,
                                ),
                                prefix_segs: Vec::new(),
                                rules: Vec::new(),
                                has_227: false,
                                allow_rule_inferred,
                                analysis_only: false,
                            },
                            vec![sandhi_seg, id_seg.clone()],
                            id_rules.clone(),
                        ));
                    }
                }
            } else if let Some(pakuti_span) = span_of_units(&pre_present) {
                let (lemma_opt, gloss, has_227, rules) = match p.sub_class {
                    VerbSubClass::Class5c => (
                        replace_trailing_unit(&pre_text, TT_MEI, LL_MEI),
                        "stem_ll_to_t",
                        true,
                        vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                    ),
                    VerbSubClass::Class5b => (
                        replace_trailing_unit(&pre_text, RR_MEI, L_MEI),
                        "stem_l_to_r",
                        true,
                        vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                    ),
                    _ => (Some(pre_text.clone()), "root", false, Vec::new()),
                };
                if let Some(lemma) = lemma_opt {
                    out.push((
                        StemCandidate {
                            lemma: lemma.clone(),
                            exact_irregular: None,
                            required_class: Some(p.sub_class),
                            pakuti_seg: build_root_seg(
                                nfc_surface,
                                role,
                                &lemma,
                                gloss,
                                pakuti_span,
                            ),
                            prefix_segs: Vec::new(),
                            rules,
                            has_227,
                            allow_rule_inferred,
                            analysis_only: false,
                        },
                        vec![id_seg.clone()],
                        id_rules.clone(),
                    ));
                }
            }
        }
    }
    out
}

pub(crate) fn match_past_stem(
    nfc_surface: &str,
    tense_units: &[UnitNode],
    role: StemRole,
    index: &'static VerbIndex,
    allow_rule_inferred: bool,
    allow_class3_iy: bool,
) -> Vec<(StemCandidate, Vec<MorphemeSegment>, Vec<String>)> {
    let mut out = Vec::new();
    let tense_text = join_units(tense_units);

    // 1. Irregulars
    if let Some(lemmas) = index.irreg_past.get(tense_text.as_str()) {
        for &lemma in lemmas {
            if let Some(ir) = find_irregular(index, lemma) {
                if let Some((cand, segs)) =
                    match_irregular_past_stem(nfc_surface, tense_units, ir, role)
                {
                    out.push((cand, segs, Vec::new()));
                }
            }
        }
    }

    // 2. Regular paradigms
    for p in &index.paradigms {
        match p.past_idainilai {
            "geminate" => {
                if let Some(lemma) = degeminate_class4_past_stem(&tense_text) {
                    if tense_units.len() >= 3 {
                        let split = tense_units.len() - 1;
                        let pakuti_units = &tense_units[..split];
                        let id_node = &tense_units[split];
                        if let Some(pakuti_span) = span_of_units(pakuti_units) {
                            let id_span = UnitSpan {
                                start_byte: id_node.start_byte,
                                end_byte: id_node.end_byte,
                                start_unit: id_node.orig_unit,
                                end_unit: id_node.orig_unit + 1,
                                fused_left: false,
                                fused_right: id_node.fused_right,
                            };
                            let id_seg = segment_from_span(
                                MorphemeSlot::Idainilai,
                                &id_node.text,
                                nfc_surface,
                                "past",
                                id_span,
                            );
                            out.push((
                                StemCandidate {
                                    lemma: lemma.clone(),
                                    exact_irregular: None,
                                    required_class: Some(p.sub_class),
                                    pakuti_seg: build_root_seg(
                                        nfc_surface,
                                        role,
                                        &lemma,
                                        "stem_geminate",
                                        pakuti_span,
                                    ),
                                    prefix_segs: Vec::new(),
                                    rules: vec!["nannool_164_mutriyalugaram_elision".to_owned()],
                                    has_227: false,
                                    allow_rule_inferred,
                                    analysis_only: false,
                                },
                                vec![id_seg],
                                Vec::new(),
                            ));
                        }
                    }
                }
            }
            "\u{0B87}\u{0BA9}\u{0BCD}" => {
                let id_forms: &[&str] = if allow_class3_iy {
                    &["\u{0B87}\u{0BA9}\u{0BCD}", IY]
                } else {
                    &["\u{0B87}\u{0BA9}\u{0BCD}"]
                };
                for &id_form in id_forms {
                    if let Some((pre_in, id_span)) = peel_suffix_units(tense_units, id_form) {
                        if let Some(pakuti_span) = span_of_units(&pre_in) {
                            let pre_text = join_units(&pre_in);
                            let mut lemma_cands = Vec::new();
                            if pre_text.ends_with(LL_MEI) {
                                lemma_cands.push(pre_text.clone());
                            }
                            if let Some(last) = pre_in.last() {
                                if is_mei(&last.text) && is_native_mei(&last.text) {
                                    if let Ok(u_unit) = compose_uyirmei(&last.text, U) {
                                        lemma_cands.push(format!(
                                            "{}{u_unit}",
                                            &pre_text[..pre_text.len() - last.text.len()]
                                        ));
                                    }
                                }
                            }
                            for lemma in lemma_cands {
                                if synthesize_class3_past_stem(&lemma, id_form).as_deref()
                                    == Some(tense_text.as_str())
                                {
                                    let mut rules = Vec::new();
                                    if lemma.ends_with('\u{0BC1}')
                                        || split_uyirmei(Letters::new(&lemma).last().unwrap_or(""))
                                            .is_ok_and(|parts| parts.uyir == U)
                                    {
                                        push_rule(&mut rules, ugaram_elision_rule(&lemma));
                                    }
                                    push_rule(&mut rules, "nannool_204_udalmel_uyir");
                                    let id_seg = segment_from_span(
                                        MorphemeSlot::Idainilai,
                                        id_form,
                                        nfc_surface,
                                        "past",
                                        id_span,
                                    );
                                    out.push((
                                        StemCandidate {
                                            lemma: lemma.clone(),
                                            exact_irregular: None,
                                            required_class: Some(p.sub_class),
                                            pakuti_seg: build_root_seg(
                                                nfc_surface,
                                                role,
                                                &lemma,
                                                "root",
                                                pakuti_span,
                                            ),
                                            prefix_segs: Vec::new(),
                                            rules,
                                            has_227: false,
                                            allow_rule_inferred,
                                            analysis_only: false,
                                        },
                                        vec![id_seg],
                                        Vec::new(),
                                    ));
                                }
                            }
                        }
                    }
                }
            }
            T_MEI => {
                if let Some((pre_t, id_span)) = peel_suffix_units(tense_units, T_MEI) {
                    let id_seg = segment_from_span(
                        MorphemeSlot::Idainilai,
                        T_MEI,
                        nfc_surface,
                        "past",
                        id_span,
                    );
                    if !p.past_sandhi.is_empty() {
                        if let Some((stem_units, s_span)) = peel_suffix_units(&pre_t, p.past_sandhi)
                        {
                            if let Some(pakuti_span) = span_of_units(&stem_units) {
                                let lemma = join_units(&stem_units);
                                let sandhi_gloss = if p.past_sandhi == ND_MEI {
                                    "nasal_sandhi"
                                } else {
                                    "strong_sandhi"
                                };
                                let sandhi_seg = segment_from_span(
                                    MorphemeSlot::Sandhi,
                                    p.past_sandhi,
                                    nfc_surface,
                                    sandhi_gloss,
                                    s_span,
                                );
                                out.push((
                                    StemCandidate {
                                        lemma: lemma.clone(),
                                        exact_irregular: None,
                                        required_class: Some(p.sub_class),
                                        pakuti_seg: build_root_seg(
                                            nfc_surface,
                                            role,
                                            &lemma,
                                            "root",
                                            pakuti_span,
                                        ),
                                        prefix_segs: Vec::new(),
                                        rules: Vec::new(),
                                        has_227: false,
                                        allow_rule_inferred,
                                        analysis_only: false,
                                    },
                                    vec![sandhi_seg, id_seg],
                                    Vec::new(),
                                ));
                            }
                        }
                    } else if let Some(pakuti_span) = span_of_units(&pre_t) {
                        let lemma = join_units(&pre_t);
                        out.push((
                            StemCandidate {
                                lemma: lemma.clone(),
                                exact_irregular: None,
                                required_class: Some(p.sub_class),
                                pakuti_seg: build_root_seg(
                                    nfc_surface,
                                    role,
                                    &lemma,
                                    "root",
                                    pakuti_span,
                                ),
                                prefix_segs: Vec::new(),
                                rules: Vec::new(),
                                has_227: false,
                                allow_rule_inferred,
                                analysis_only: false,
                            },
                            vec![id_seg],
                            Vec::new(),
                        ));
                    }
                }
            }
            TT_MEI => {
                if let Some((pre_d, id_span)) = peel_suffix_units(tense_units, TT_MEI) {
                    if let Some(pakuti_span) = span_of_units(&pre_d) {
                        let pre_text = join_units(&pre_d);
                        let (lemma_opt, gloss, has_227, rules) = match p.sub_class {
                            VerbSubClass::Class5aNn => (Some(pre_text), "root", false, Vec::new()),
                            VerbSubClass::Class1c => (
                                replace_trailing_unit(&pre_text, NN_MEI, LL_MEI),
                                "stem_ll_to_nn",
                                true,
                                vec!["nannool_227_la_lla_nasal_mutation".to_owned()],
                            ),
                            VerbSubClass::Class5c => (
                                replace_trailing_unit(&pre_text, TT_MEI, LL_MEI),
                                "stem_ll_to_t",
                                true,
                                vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                            ),
                            _ => (None, "root", false, Vec::new()),
                        };
                        if let Some(lemma) = lemma_opt {
                            let id_seg = segment_from_span(
                                MorphemeSlot::Idainilai,
                                TT_MEI,
                                nfc_surface,
                                "past",
                                id_span,
                            );
                            out.push((
                                StemCandidate {
                                    lemma: lemma.clone(),
                                    exact_irregular: None,
                                    required_class: Some(p.sub_class),
                                    pakuti_seg: build_root_seg(
                                        nfc_surface,
                                        role,
                                        &lemma,
                                        gloss,
                                        pakuti_span,
                                    ),
                                    prefix_segs: Vec::new(),
                                    rules,
                                    has_227,
                                    allow_rule_inferred,
                                    analysis_only: false,
                                },
                                vec![id_seg],
                                Vec::new(),
                            ));
                        }
                    }
                }
            }
            RR_MEI => {
                if let Some((pre_r, id_span)) = peel_suffix_units(tense_units, RR_MEI) {
                    if let Some(pakuti_span) = span_of_units(&pre_r) {
                        let pre_text = join_units(&pre_r);
                        let (lemma_opt, gloss, has_227, rules) = match p.sub_class {
                            VerbSubClass::Class5aN => (Some(pre_text), "root", false, Vec::new()),
                            VerbSubClass::Class1b => (
                                replace_trailing_unit(&pre_text, N_MEI, L_MEI),
                                "stem_l_to_n",
                                true,
                                vec!["nannool_227_la_lla_nasal_mutation".to_owned()],
                            ),
                            VerbSubClass::Class5b => (
                                replace_trailing_unit(&pre_text, RR_MEI, L_MEI),
                                "stem_l_to_r",
                                true,
                                vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                            ),
                            _ => (None, "root", false, Vec::new()),
                        };
                        if let Some(lemma) = lemma_opt {
                            let id_seg = segment_from_span(
                                MorphemeSlot::Idainilai,
                                RR_MEI,
                                nfc_surface,
                                "past",
                                id_span,
                            );
                            out.push((
                                StemCandidate {
                                    lemma: lemma.clone(),
                                    exact_irregular: None,
                                    required_class: Some(p.sub_class),
                                    pakuti_seg: build_root_seg(
                                        nfc_surface,
                                        role,
                                        &lemma,
                                        gloss,
                                        pakuti_span,
                                    ),
                                    prefix_segs: Vec::new(),
                                    rules,
                                    has_227,
                                    allow_rule_inferred,
                                    analysis_only: false,
                                },
                                vec![id_seg],
                                Vec::new(),
                            ));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    out
}

fn match_future_stem(
    nfc_surface: &str,
    tense_units: &[UnitNode],
    role: StemRole,
    index: &'static VerbIndex,
    allow_rule_inferred: bool,
) -> Vec<(StemCandidate, Vec<MorphemeSegment>, Vec<String>)> {
    let mut out = Vec::new();
    let tense_text = join_units(tense_units);

    // 1. Irregulars (`future_stem`)
    if let Some(lemmas) = index.irreg_future.get(tense_text.as_str()) {
        for &lemma in lemmas {
            if let Some(ir) = find_irregular(index, lemma) {
                if let Some((cand, segs)) =
                    match_irregular_future_stem(nfc_surface, tense_units, ir, role)
                {
                    out.push((cand, segs, Vec::new()));
                }
            }
        }
    }

    // 2. Regular paradigms
    for p in &index.paradigms {
        let Some((pre_id, id_span)) = peel_suffix_units(tense_units, p.future_idainilai) else {
            continue;
        };
        let id_seg = segment_from_span(
            MorphemeSlot::Idainilai,
            p.future_idainilai,
            nfc_surface,
            "future",
            id_span,
        );
        if !p.future_sandhi.is_empty() {
            if let Some((stem_units, s_span)) = peel_suffix_units(&pre_id, p.future_sandhi) {
                if let Some(pakuti_span) = span_of_units(&stem_units) {
                    let lemma = join_units(&stem_units);
                    let sandhi_seg = segment_from_span(
                        MorphemeSlot::Sandhi,
                        p.future_sandhi,
                        nfc_surface,
                        "strong_sandhi",
                        s_span,
                    );
                    out.push((
                        StemCandidate {
                            lemma: lemma.clone(),
                            exact_irregular: None,
                            required_class: Some(p.sub_class),
                            pakuti_seg: build_root_seg(
                                nfc_surface,
                                role,
                                &lemma,
                                "root",
                                pakuti_span,
                            ),
                            prefix_segs: Vec::new(),
                            rules: Vec::new(),
                            has_227: false,
                            allow_rule_inferred,
                            analysis_only: false,
                        },
                        vec![sandhi_seg, id_seg],
                        Vec::new(),
                    ));
                }
            }
        } else if let Some(pakuti_span) = span_of_units(&pre_id) {
            let pre_text = join_units(&pre_id);
            let (lemma_opt, gloss, has_227, rules) = match p.sub_class {
                VerbSubClass::Class5c => (
                    replace_trailing_unit(&pre_text, TT_MEI, LL_MEI),
                    "stem_ll_to_t",
                    true,
                    vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                ),
                VerbSubClass::Class5b => (
                    replace_trailing_unit(&pre_text, RR_MEI, L_MEI),
                    "stem_l_to_r",
                    true,
                    vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                ),
                _ => (Some(pre_text), "root", false, Vec::new()),
            };
            if let Some(lemma) = lemma_opt {
                out.push((
                    StemCandidate {
                        lemma: lemma.clone(),
                        exact_irregular: None,
                        required_class: Some(p.sub_class),
                        pakuti_seg: build_root_seg(nfc_surface, role, &lemma, gloss, pakuti_span),
                        prefix_segs: Vec::new(),
                        rules,
                        has_227,
                        allow_rule_inferred,
                        analysis_only: false,
                    },
                    vec![id_seg],
                    Vec::new(),
                ));
            }
        }
    }

    out
}

fn match_future_participle_stem(
    nfc_surface: &str,
    rem_before_nom: &[UnitNode],
    role: StemRole,
    index: &'static VerbIndex,
    wants_personal: bool,
    wants_neuter: bool,
) -> Vec<(StemCandidate, Vec<MorphemeSegment>, Vec<String>)> {
    let mut out = Vec::new();
    let tense_text = join_units(rem_before_nom);

    // 1. Irregulars (`future_stem` / `future_personal` `ப்` on weak irregulars like `வரு`, `தரு`, `போ`, `ஆகு`, `சொல்`, `சா`, `வே`, `நோ`)
    for ir in &index.irregulars {
        // Neuter future participle (`-வ்-` / `நிற்ப்` / `காண்ப்`)
        if wants_neuter && tense_text == ir.future_stem {
            if let Some((cand, segs)) =
                match_irregular_future_stem(nfc_surface, rem_before_nom, ir, role)
            {
                out.push((cand, segs, Vec::new()));
            }
        }
        // Personal future participle (`-ப்-` on weak irregular stems, or `நிற்ப்`/`காண்ப்`)
        if wants_personal {
            if let Some((pre_p, p_span)) = peel_suffix_units(rem_before_nom, P_MEI) {
                let pre_text = join_units(&pre_p);
                let expected_base = if ir.future_stem.ends_with(V_MEI) {
                    ir.future_stem.strip_suffix(V_MEI).unwrap_or("")
                } else {
                    ir.future_stem.strip_suffix(P_MEI).unwrap_or("")
                };
                if !expected_base.is_empty() && pre_text == expected_base {
                    if let Some(pakuti_span) = span_of_units(&pre_p) {
                        let (gloss, rules, has_227) = if pre_text == ir.lemma {
                            ("root", Vec::new(), false)
                        } else if ir.lemma == "\u{0BA8}\u{0BBF}\u{0BB2}\u{0BCD}" {
                            (
                                "stem_l_to_r",
                                vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                                true,
                            )
                        } else {
                            ("root_irregular", Vec::new(), false)
                        };
                        let id_seg = segment_from_span(
                            MorphemeSlot::Idainilai,
                            P_MEI,
                            nfc_surface,
                            "future",
                            p_span,
                        );
                        out.push((
                            StemCandidate {
                                lemma: ir.lemma.to_owned(),
                                exact_irregular: Some(ir),
                                required_class: None,
                                pakuti_seg: build_root_seg(
                                    nfc_surface,
                                    role,
                                    ir.lemma,
                                    gloss,
                                    pakuti_span,
                                ),
                                prefix_segs: Vec::new(),
                                rules,
                                has_227,
                                allow_rule_inferred: false,
                                analysis_only: false,
                            },
                            vec![id_seg],
                            Vec::new(),
                        ));
                    }
                }
            }
        }
    }

    // 2. Regular paradigms
    for p in &index.paradigms {
        let mut marker_forms = Vec::new();
        if wants_personal {
            marker_forms.push(p.future_personal_participle);
        }
        if wants_neuter && !marker_forms.contains(&p.future_neut_participle) {
            marker_forms.push(p.future_neut_participle);
        }
        for marker in marker_forms {
            match marker {
                PP_MEI => {
                    let Some((pre_id, id_span)) = peel_suffix_units(rem_before_nom, P_MEI) else {
                        continue;
                    };
                    let Some((stem_units, s_span)) = peel_suffix_units(&pre_id, P_MEI) else {
                        continue;
                    };
                    let Some(pakuti_span) = span_of_units(&stem_units) else {
                        continue;
                    };
                    let lemma = join_units(&stem_units);
                    let sandhi_seg = segment_from_span(
                        MorphemeSlot::Sandhi,
                        P_MEI,
                        nfc_surface,
                        "strong_sandhi",
                        s_span,
                    );
                    let id_seg = segment_from_span(
                        MorphemeSlot::Idainilai,
                        P_MEI,
                        nfc_surface,
                        "future",
                        id_span,
                    );
                    out.push((
                        StemCandidate {
                            lemma: lemma.clone(),
                            exact_irregular: None,
                            required_class: Some(p.sub_class),
                            pakuti_seg: build_root_seg(
                                nfc_surface,
                                role,
                                &lemma,
                                "root",
                                pakuti_span,
                            ),
                            prefix_segs: Vec::new(),
                            rules: Vec::new(),
                            has_227: false,
                            allow_rule_inferred: true,
                            analysis_only: false,
                        },
                        vec![sandhi_seg, id_seg],
                        Vec::new(),
                    ));
                }
                P_MEI | V_MEI => {
                    let Some((pre_id, id_span)) = peel_suffix_units(rem_before_nom, marker) else {
                        continue;
                    };
                    let Some(pakuti_span) = span_of_units(&pre_id) else {
                        continue;
                    };
                    let pre_text = join_units(&pre_id);
                    let (lemma_opt, gloss, has_227, rules) = match p.sub_class {
                        VerbSubClass::Class5c => (
                            replace_trailing_unit(&pre_text, TT_MEI, LL_MEI),
                            "stem_ll_to_t",
                            true,
                            vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                        ),
                        VerbSubClass::Class5b => (
                            replace_trailing_unit(&pre_text, RR_MEI, L_MEI),
                            "stem_l_to_r",
                            true,
                            vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                        ),
                        _ => (Some(pre_text), "root", false, Vec::new()),
                    };
                    if let Some(lemma) = lemma_opt {
                        let id_seg = segment_from_span(
                            MorphemeSlot::Idainilai,
                            marker,
                            nfc_surface,
                            "future",
                            id_span,
                        );
                        out.push((
                            StemCandidate {
                                lemma: lemma.clone(),
                                exact_irregular: None,
                                required_class: Some(p.sub_class),
                                pakuti_seg: build_root_seg(
                                    nfc_surface,
                                    role,
                                    &lemma,
                                    gloss,
                                    pakuti_span,
                                ),
                                prefix_segs: Vec::new(),
                                rules,
                                has_227,
                                allow_rule_inferred: true,
                                analysis_only: false,
                            },
                            vec![id_seg],
                            Vec::new(),
                        ));
                    }
                }
                _ => {}
            }
        }
    }

    out
}

fn match_future_neut_um_stem(
    nfc_surface: &str,
    pre_um: &[UnitNode],
    role: StemRole,
    index: &'static VerbIndex,
) -> Vec<(StemCandidate, Vec<String>)> {
    let mut out = Vec::new();
    let um_surface = match pre_um.last() {
        Some(last) if is_native_mei(&last.text) => compose_uyirmei(&last.text, U)
            .ok()
            .map(|u_unit| format!("{}{}ம்", join_units(&pre_um[..pre_um.len() - 1]), u_unit))
            .unwrap_or_default(),
        _ => String::new(),
    };

    // 1. Irregular future neuter `-உம்`
    if let Some(lemmas) = index.irreg_future_neut.get(&um_surface) {
        for &lemma in lemmas {
            if let Some(ir) = find_irregular(index, lemma) {
                if pre_um.len() >= 2 && pre_um[pre_um.len() - 1].text == K_MEI {
                    let stem_units = &pre_um[..pre_um.len() - 1];
                    if lemma == "\u{0BA8}\u{0BBF}\u{0BB2}\u{0BCD}"
                        && join_units(stem_units) == "\u{0BA8}\u{0BBF}\u{0BB1}\u{0BCD}"
                    {
                        if let Some(pakuti_span) = span_of_units(stem_units) {
                            let k_node = &pre_um[pre_um.len() - 1];
                            let s_span = UnitSpan {
                                start_byte: k_node.start_byte,
                                end_byte: k_node.end_byte,
                                start_unit: k_node.orig_unit,
                                end_unit: k_node.orig_unit + 1,
                                fused_left: false,
                                fused_right: true,
                            };
                            out.push((
                                StemCandidate {
                                    lemma: lemma.to_owned(),
                                    exact_irregular: Some(ir),
                                    required_class: None,
                                    pakuti_seg: build_root_seg(
                                        nfc_surface,
                                        role,
                                        lemma,
                                        "stem_l_to_r",
                                        pakuti_span,
                                    ),
                                    prefix_segs: vec![segment_from_span(
                                        MorphemeSlot::Sandhi,
                                        K_MEI,
                                        nfc_surface,
                                        "strong_sandhi",
                                        s_span,
                                    )],
                                    rules: vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                                    has_227: true,
                                    allow_rule_inferred: false,
                                    analysis_only: false,
                                },
                                Vec::new(),
                            ));
                        }
                        continue;
                    }
                }
                if let Some(pakuti_span) = span_of_units(pre_um) {
                    let mut rules = Vec::new();
                    let gloss = if lemma == "\u{0B86}\u{0B95}\u{0BC1}" {
                        push_rule(&mut rules, "nannool_164_kurriyalugaram_elision");
                        "root"
                    } else if join_units(pre_um) == lemma {
                        "root"
                    } else {
                        "root_irregular"
                    };
                    out.push((
                        StemCandidate {
                            lemma: lemma.to_owned(),
                            exact_irregular: Some(ir),
                            required_class: None,
                            pakuti_seg: build_root_seg(
                                nfc_surface,
                                role,
                                lemma,
                                gloss,
                                pakuti_span,
                            ),
                            prefix_segs: Vec::new(),
                            rules,
                            has_227: false,
                            allow_rule_inferred: false,
                            analysis_only: false,
                        },
                        Vec::new(),
                    ));
                }
            }
        }
    }

    // 2. Strong `Class 6/7`: `-க்க்-` + `உம்`
    if let Some((stem_units, kk_span)) = peel_suffix_units(pre_um, KK_MEI) {
        if let Some(pakuti_span) = span_of_units(&stem_units) {
            let lemma = join_units(&stem_units);
            let sandhi_seg = segment_from_span(
                MorphemeSlot::Sandhi,
                KK_MEI,
                nfc_surface,
                "strong_sandhi",
                kk_span,
            );
            for p in &index.paradigms {
                if p.strong {
                    out.push((
                        StemCandidate {
                            lemma: lemma.clone(),
                            exact_irregular: None,
                            required_class: Some(p.sub_class),
                            pakuti_seg: build_root_seg(
                                nfc_surface,
                                role,
                                &lemma,
                                "root",
                                pakuti_span,
                            ),
                            prefix_segs: vec![sandhi_seg.clone()],
                            rules: Vec::new(),
                            has_227: false,
                            allow_rule_inferred: false,
                            analysis_only: false,
                        },
                        Vec::new(),
                    ));
                }
            }
        }
    }

    // 3. Class 5b / 5c `-க்-` + `உம்` (`கற்கும்`, `கேட்கும்`)
    if let Some((stem_units, k_span)) = peel_suffix_units(pre_um, K_MEI) {
        if let Some(pakuti_span) = span_of_units(&stem_units) {
            let pre_text = join_units(&stem_units);
            for (sub, from, to, gloss) in [
                (VerbSubClass::Class5c, TT_MEI, LL_MEI, "stem_ll_to_t"),
                (VerbSubClass::Class5b, RR_MEI, L_MEI, "stem_l_to_r"),
            ] {
                if let Some(lemma) = replace_trailing_unit(&pre_text, from, to) {
                    let sandhi_seg = segment_from_span(
                        MorphemeSlot::Sandhi,
                        K_MEI,
                        nfc_surface,
                        "strong_sandhi",
                        k_span,
                    );
                    out.push((
                        StemCandidate {
                            lemma: lemma.clone(),
                            exact_irregular: None,
                            required_class: Some(sub),
                            pakuti_seg: build_root_seg(
                                nfc_surface,
                                role,
                                &lemma,
                                gloss,
                                pakuti_span,
                            ),
                            prefix_segs: vec![sandhi_seg],
                            rules: vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                            has_227: true,
                            allow_rule_inferred: false,
                            analysis_only: false,
                        },
                        Vec::new(),
                    ));
                }
            }
        }
    }

    // 4. Weak/middle `Class 1..5a`: vowel-boundary inversion (exclude Class 5b/5c which take `-க்-` in future neut `உம்`)
    for mut cand in invert_vowel_boundary_stems_units(nfc_surface, pre_um, role, false) {
        for p in &index.paradigms {
            if !p.strong && !matches!(p.sub_class, VerbSubClass::Class5b | VerbSubClass::Class5c) {
                cand.required_class = Some(p.sub_class);
                out.push((cand.clone(), Vec::new()));
            }
        }
    }

    out
}

pub(crate) fn match_infinitive_units(
    nfc_surface: &str,
    inf_units: &[UnitNode],
    role: StemRole,
    index: &'static VerbIndex,
    allow_rule_inferred: bool,
) -> Vec<(StemCandidate, Vec<MorphemeSegment>, Vec<String>)> {
    let mut out = Vec::new();
    let inf_text = join_units(inf_units);

    // 1. Irregular infinitives (`வர`, `தர`, `நிற்க`, `போக`, `ஆக`, `சொல்ல`, `காண`, `சாக`, `வேக`, `நோக`)
    if let Some(lemmas) = index.irreg_infinitive.get(inf_text.as_str()) {
        for &lemma in lemmas {
            if let Some(ir) = find_irregular(index, lemma) {
                if let Some((cand, segs)) =
                    match_irregular_infinitive(nfc_surface, inf_units, ir, role)
                {
                    out.push((cand, segs, Vec::new()));
                }
            }
        }
    }

    // 2. Strong `க்க` (`படிக்க`)
    if let Some((stem_units, kka_span)) = peel_suffix_units(inf_units, KKA) {
        if let Some(pakuti_span) = span_of_units(&stem_units) {
            let lemma = join_units(&stem_units);
            let vikuti_seg = segment_from_span(
                MorphemeSlot::Vikuti,
                KKA,
                nfc_surface,
                "infinitive",
                kka_span,
            );
            for p in &index.paradigms {
                if p.infinitive_suffix == KKA {
                    out.push((
                        StemCandidate {
                            lemma: lemma.clone(),
                            exact_irregular: None,
                            required_class: Some(p.sub_class),
                            pakuti_seg: build_root_seg(
                                nfc_surface,
                                role,
                                &lemma,
                                "root",
                                pakuti_span,
                            ),
                            prefix_segs: Vec::new(),
                            rules: Vec::new(),
                            has_227: false,
                            allow_rule_inferred,
                            analysis_only: false,
                        },
                        vec![vikuti_seg.clone()],
                        Vec::new(),
                    ));
                }
            }
        }
    }

    // 3. Middle `க` (`கேட்க`, `கற்க`)
    if let Some((pre_ka, ka_span)) = peel_suffix_units(inf_units, KA) {
        if let Some(pakuti_span) = span_of_units(&pre_ka) {
            let pre_text = join_units(&pre_ka);
            let vikuti_seg =
                segment_from_span(MorphemeSlot::Vikuti, KA, nfc_surface, "infinitive", ka_span);
            for p in &index.paradigms {
                if p.infinitive_suffix != KA {
                    continue;
                }
                let (lemma_opt, gloss, has_227, rules) = match p.sub_class {
                    VerbSubClass::Class5c => (
                        replace_trailing_unit(&pre_text, TT_MEI, LL_MEI),
                        "stem_ll_to_t",
                        true,
                        vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                    ),
                    VerbSubClass::Class5b => (
                        replace_trailing_unit(&pre_text, RR_MEI, L_MEI),
                        "stem_l_to_r",
                        true,
                        vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                    ),
                    _ => (Some(pre_text.clone()), "root", false, Vec::new()),
                };
                if let Some(lemma) = lemma_opt {
                    out.push((
                        StemCandidate {
                            lemma: lemma.clone(),
                            exact_irregular: None,
                            required_class: Some(p.sub_class),
                            pakuti_seg: build_root_seg(
                                nfc_surface,
                                role,
                                &lemma,
                                gloss,
                                pakuti_span,
                            ),
                            prefix_segs: Vec::new(),
                            rules,
                            has_227,
                            allow_rule_inferred: false,
                            analysis_only: false,
                        },
                        vec![vikuti_seg.clone()],
                        Vec::new(),
                    ));
                }
            }
        }
    }

    // 4. Weak `அ` (`செய்ய`, `எழுத`, `அறிய`, `விடு -> விட`)
    if let Some((pre_a, a_span)) = peel_suffix_units(inf_units, A) {
        if a_span.fused_left {
            let vikuti_seg =
                segment_from_span(MorphemeSlot::Vikuti, A, nfc_surface, "infinitive", a_span);
            for mut cand in invert_vowel_boundary_stems_units(nfc_surface, &pre_a, role, false) {
                for p in &index.paradigms {
                    if p.infinitive_suffix == A {
                        cand.required_class = Some(p.sub_class);
                        cand.allow_rule_inferred = allow_rule_inferred;
                        out.push((
                            cand.clone(),
                            vec![vikuti_seg.clone()],
                            vec!["nannool_204_udalmel_uyir".to_owned()],
                        ));
                    }
                }
            }
        }
    }

    out
}

pub(crate) fn match_avp_units(
    nfc_surface: &str,
    avp_units: &[UnitNode],
    role: StemRole,
    index: &'static VerbIndex,
    allow_rule_inferred: bool,
) -> Vec<(StemCandidate, Vec<MorphemeSegment>, Vec<String>)> {
    let mut out = Vec::new();
    let avp_text = join_units(avp_units);
    let avp_lookup = if avp_units.last().is_some_and(|u| u.fused_right) {
        avp_units
            .last()
            .filter(|last| is_native_mei(&last.text))
            .and_then(|last| {
                compose_uyirmei(&last.text, U).ok().map(|u_unit| {
                    format!("{}{u_unit}", &avp_text[..avp_text.len() - last.text.len()])
                })
            })
            .unwrap_or_else(|| avp_text.clone())
    } else {
        avp_text.clone()
    };

    // 1. Irregular AvP (`வந்து`, `தந்து`, `நின்று`, `போய்`, `ஆகி`, `சொல்லி`, `கண்டு`, `செத்து`, `வெந்து`, `நொந்து`)
    // `போய்` keeps its own coda before a vowel (`போயிருந்தான்`), so try the written text too.
    let literal = (avp_lookup != avp_text).then_some(avp_text.as_str());
    for entries in std::iter::once(avp_lookup.as_str())
        .chain(literal)
        .filter_map(|text| index.irreg_avp.get(text))
    {
        for &(lemma, avp_sfx) in entries {
            if let Some(ir) = find_irregular(index, lemma) {
                if let Some((cand, segs)) =
                    match_irregular_avp(nfc_surface, avp_units, ir, avp_sfx, role)
                {
                    out.push((cand, segs, Vec::new()));
                }
            }
        }
    }

    // 2. Regular paradigms
    for p in &index.paradigms {
        match p.sub_class {
            VerbSubClass::Class4 => {
                for (sfx, u_end) in [
                    ("\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}", "\u{0B95}\u{0BC1}"),
                    ("\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}", "\u{0B9F}\u{0BC1}"),
                    ("\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}", "\u{0BB1}\u{0BC1}"),
                ] {
                    if let Some((pre, _)) = peel_suffix_units(avp_units, sfx) {
                        if avp_units.len() >= 2 {
                            let gem_start = avp_units.len() - 1;
                            let pakuti_units = &avp_units[..gem_start];
                            if let (Some(pakuti_span), Some(v_span)) = (
                                span_of_units(pakuti_units),
                                span_of_units(&avp_units[gem_start..]),
                            ) {
                                let lemma = format!("{}{u_end}", join_units(&pre));
                                let v_seg = segment_from_span(
                                    MorphemeSlot::Vikuti,
                                    u_end,
                                    nfc_surface,
                                    "vinaiyecham",
                                    v_span,
                                );
                                out.push((
                                    StemCandidate {
                                        lemma: lemma.clone(),
                                        exact_irregular: None,
                                        required_class: Some(VerbSubClass::Class4),
                                        pakuti_seg: build_root_seg(
                                            nfc_surface,
                                            role,
                                            &lemma,
                                            "stem_geminate",
                                            pakuti_span,
                                        ),
                                        prefix_segs: Vec::new(),
                                        rules: vec!["nannool_164_mutriyalugaram_elision".to_owned()],
                                        has_227: false,
                                        allow_rule_inferred,
                                        analysis_only: false,
                                    },
                                    vec![v_seg],
                                    Vec::new(),
                                ));
                            }
                        }
                    }
                }
            }
            VerbSubClass::Class3 => {
                if let Some((pre, i_span)) = peel_suffix_units(avp_units, p.avp_suffix) {
                    if let Some(pakuti_span) = span_of_units(&pre) {
                        let pre_text = join_units(&pre);
                        let v_seg = segment_from_span(
                            MorphemeSlot::Vikuti,
                            p.avp_suffix,
                            nfc_surface,
                            "vinaiyecham",
                            i_span,
                        );
                        if pre_text.ends_with(LL_MEI) {
                            out.push((
                                StemCandidate {
                                    lemma: pre_text.clone(),
                                    exact_irregular: None,
                                    required_class: Some(VerbSubClass::Class3),
                                    pakuti_seg: build_root_seg(
                                        nfc_surface,
                                        role,
                                        &pre_text,
                                        "root",
                                        pakuti_span,
                                    ),
                                    prefix_segs: Vec::new(),
                                    rules: vec!["nannool_204_udalmel_uyir".to_owned()],
                                    has_227: false,
                                    allow_rule_inferred,
                                    analysis_only: false,
                                },
                                vec![v_seg.clone()],
                                Vec::new(),
                            ));
                        }
                        if let Some(last) = pre.last() {
                            if is_mei(&last.text) && is_native_mei(&last.text) {
                                if let Ok(u_unit) = compose_uyirmei(&last.text, U) {
                                    let lemma = format!(
                                        "{}{u_unit}",
                                        &pre_text[..pre_text.len() - last.text.len()]
                                    );
                                    let rules = vec![
                                        ugaram_elision_rule(&lemma).to_owned(),
                                        "nannool_204_udalmel_uyir".to_owned(),
                                    ];
                                    out.push((
                                        StemCandidate {
                                            lemma: lemma.clone(),
                                            exact_irregular: None,
                                            required_class: Some(VerbSubClass::Class3),
                                            pakuti_seg: build_root_seg(
                                                nfc_surface,
                                                role,
                                                &lemma,
                                                "root",
                                                pakuti_span,
                                            ),
                                            prefix_segs: Vec::new(),
                                            rules,
                                            has_227: false,
                                            allow_rule_inferred,
                                            analysis_only: false,
                                        },
                                        vec![v_seg],
                                        Vec::new(),
                                    ));
                                }
                            }
                        }
                    }
                }
            }
            VerbSubClass::Class1c => {
                const NTU: &str = "\u{0BA3}\u{0BCD}\u{0B9F}\u{0BC1}";
                if let Some((pre, _)) = peel_suffix_units(avp_units, NTU) {
                    let split = avp_units.len() - 1;
                    if let (Some(pakuti_span), Some(v_span)) = (
                        span_of_units(&avp_units[..split]),
                        span_of_units(&avp_units[split..]),
                    ) {
                        let lemma = format!("{}{LL_MEI}", join_units(&pre));
                        let v_seg = segment_from_span(
                            MorphemeSlot::Vikuti,
                            p.avp_suffix,
                            nfc_surface,
                            "vinaiyecham",
                            v_span,
                        );
                        let mut rules = vec!["nannool_227_la_lla_nasal_mutation".to_owned()];
                        if v_span.fused_right {
                            push_rule(&mut rules, ugaram_elision_rule(&avp_lookup));
                        }
                        out.push((
                            StemCandidate {
                                lemma: lemma.clone(),
                                exact_irregular: None,
                                required_class: Some(VerbSubClass::Class1c),
                                pakuti_seg: build_root_seg(
                                    nfc_surface,
                                    role,
                                    &lemma,
                                    "stem_ll_to_nn",
                                    pakuti_span,
                                ),
                                prefix_segs: Vec::new(),
                                rules,
                                has_227: true,
                                allow_rule_inferred,
                                analysis_only: false,
                            },
                            vec![v_seg],
                            Vec::new(),
                        ));
                    }
                }
            }
            VerbSubClass::Class1b => {
                const NRU: &str = "\u{0BA9}\u{0BCD}\u{0BB1}\u{0BC1}";
                if let Some((pre, _)) = peel_suffix_units(avp_units, NRU) {
                    let split = avp_units.len() - 1;
                    if let (Some(pakuti_span), Some(v_span)) = (
                        span_of_units(&avp_units[..split]),
                        span_of_units(&avp_units[split..]),
                    ) {
                        let lemma = format!("{}{L_MEI}", join_units(&pre));
                        let v_seg = segment_from_span(
                            MorphemeSlot::Vikuti,
                            p.avp_suffix,
                            nfc_surface,
                            "vinaiyecham",
                            v_span,
                        );
                        let mut rules = vec!["nannool_227_la_lla_nasal_mutation".to_owned()];
                        if v_span.fused_right {
                            push_rule(&mut rules, ugaram_elision_rule(&avp_lookup));
                        }
                        out.push((
                            StemCandidate {
                                lemma: lemma.clone(),
                                exact_irregular: None,
                                required_class: Some(VerbSubClass::Class1b),
                                pakuti_seg: build_root_seg(
                                    nfc_surface,
                                    role,
                                    &lemma,
                                    "stem_l_to_n",
                                    pakuti_span,
                                ),
                                prefix_segs: Vec::new(),
                                rules,
                                has_227: true,
                                allow_rule_inferred,
                                analysis_only: false,
                            },
                            vec![v_seg],
                            Vec::new(),
                        ));
                    }
                }
            }
            VerbSubClass::Class5c => {
                if let Some((pre, v_span)) = peel_suffix_units(avp_units, p.avp_suffix) {
                    if let Some(pakuti_span) = span_of_units(&pre) {
                        let lemma = format!("{}{LL_MEI}", join_units(&pre));
                        let v_seg = segment_from_span(
                            MorphemeSlot::Vikuti,
                            p.avp_suffix,
                            nfc_surface,
                            "vinaiyecham",
                            v_span,
                        );
                        let mut rules = vec!["nannool_227_la_lla_stop_mutation".to_owned()];
                        if v_span.fused_right {
                            push_rule(&mut rules, ugaram_elision_rule(&avp_lookup));
                        }
                        out.push((
                            StemCandidate {
                                lemma: lemma.clone(),
                                exact_irregular: None,
                                required_class: Some(VerbSubClass::Class5c),
                                pakuti_seg: build_root_seg(
                                    nfc_surface,
                                    role,
                                    &lemma,
                                    "stem_ll_to_t",
                                    pakuti_span,
                                ),
                                prefix_segs: Vec::new(),
                                rules,
                                has_227: true,
                                allow_rule_inferred,
                                analysis_only: false,
                            },
                            vec![v_seg],
                            Vec::new(),
                        ));
                    }
                }
            }
            VerbSubClass::Class5b => {
                if let Some((pre, v_span)) = peel_suffix_units(avp_units, p.avp_suffix) {
                    if let Some(pakuti_span) = span_of_units(&pre) {
                        let lemma = format!("{}{L_MEI}", join_units(&pre));
                        let v_seg = segment_from_span(
                            MorphemeSlot::Vikuti,
                            p.avp_suffix,
                            nfc_surface,
                            "vinaiyecham",
                            v_span,
                        );
                        let mut rules = vec!["nannool_227_la_lla_stop_mutation".to_owned()];
                        if v_span.fused_right {
                            push_rule(&mut rules, ugaram_elision_rule(&avp_lookup));
                        }
                        out.push((
                            StemCandidate {
                                lemma: lemma.clone(),
                                exact_irregular: None,
                                required_class: Some(VerbSubClass::Class5b),
                                pakuti_seg: build_root_seg(
                                    nfc_surface,
                                    role,
                                    &lemma,
                                    "stem_l_to_r",
                                    pakuti_span,
                                ),
                                prefix_segs: Vec::new(),
                                rules,
                                has_227: true,
                                allow_rule_inferred,
                                analysis_only: false,
                            },
                            vec![v_seg],
                            Vec::new(),
                        ));
                    }
                }
            }
            _ => {
                if let Some((pre, v_span)) = peel_suffix_units(avp_units, p.avp_suffix) {
                    if let Some(pakuti_span) = span_of_units(&pre) {
                        let lemma = join_units(&pre);
                        let v_seg = segment_from_span(
                            MorphemeSlot::Vikuti,
                            p.avp_suffix,
                            nfc_surface,
                            "vinaiyecham",
                            v_span,
                        );
                        let mut rules = Vec::new();
                        if v_span.fused_right {
                            push_rule(&mut rules, ugaram_elision_rule(&avp_lookup));
                        }
                        out.push((
                            StemCandidate {
                                lemma: lemma.clone(),
                                exact_irregular: None,
                                required_class: Some(p.sub_class),
                                pakuti_seg: build_root_seg(
                                    nfc_surface,
                                    role,
                                    &lemma,
                                    "root",
                                    pakuti_span,
                                ),
                                prefix_segs: Vec::new(),
                                rules,
                                has_227: false,
                                allow_rule_inferred,
                                analysis_only: false,
                            },
                            vec![v_seg],
                            Vec::new(),
                        ));
                    }
                }
            }
        }
    }

    out
}

fn match_neg_stem(
    nfc_surface: &str,
    neg_units: &[UnitNode],
    role: StemRole,
    index: &'static VerbIndex,
    allow_rule_inferred: bool,
) -> Vec<(StemCandidate, Vec<MorphemeSegment>, Vec<String>)> {
    let mut out = Vec::new();
    let neg_text = join_units(neg_units);

    let Some((pre_aa, aa_span)) = peel_suffix_units(neg_units, AA) else {
        return out;
    };
    if !aa_span.fused_left {
        return out;
    }

    // 1. Irregular `neg_stem` (e.g. `வரா`, `தரா`, `நில்லா`, `போகா`, `ஆகா`, `சொல்லா`, `காணா`, `சாகா`, `வேகா`, `நோகா`)
    if let Some(lemmas) = index.irreg_neg_stem.get(neg_text.as_str()) {
        for &lemma in lemmas {
            if let Some(ir) = find_irregular(index, lemma) {
                let id_seg = segment_from_span(
                    MorphemeSlot::Idainilai,
                    AA,
                    nfc_surface,
                    "negative",
                    aa_span,
                );
                // `நில்லா` / `சொல்லா`: `thanikkuril_otru`
                if (lemma == "\u{0BA8}\u{0BBF}\u{0BB2}\u{0BCD}"
                    || lemma == "\u{0B9A}\u{0BCA}\u{0BB2}\u{0BCD}")
                    && pre_aa.len() >= 3
                    && pre_aa[pre_aa.len() - 1].text == pre_aa[pre_aa.len() - 2].text
                {
                    let s_node = &pre_aa[pre_aa.len() - 1];
                    let mut p_units = pre_aa[..pre_aa.len() - 1].to_vec();
                    if let Some(u) = p_units.last_mut() {
                        u.fused_right = false;
                    }
                    if let Some(pakuti_span) = span_of_units(&p_units) {
                        let s_span = UnitSpan {
                            start_byte: s_node.start_byte,
                            end_byte: s_node.end_byte,
                            start_unit: s_node.orig_unit,
                            end_unit: s_node.orig_unit + 1,
                            fused_left: false,
                            fused_right: true,
                        };
                        let sandhi_seg = segment_from_span(
                            MorphemeSlot::Sandhi,
                            &s_node.text,
                            nfc_surface,
                            "thanikkuril_otru",
                            s_span,
                        );
                        out.push((
                            StemCandidate {
                                lemma: lemma.to_owned(),
                                exact_irregular: Some(ir),
                                required_class: None,
                                pakuti_seg: build_root_seg(
                                    nfc_surface,
                                    role,
                                    lemma,
                                    "root",
                                    pakuti_span,
                                ),
                                prefix_segs: vec![sandhi_seg],
                                rules: vec![
                                    "nannool_205_thanikkuril_otru".to_owned(),
                                    "nannool_204_udalmel_uyir".to_owned(),
                                ],
                                has_227: false,
                                allow_rule_inferred: false,
                                analysis_only: false,
                            },
                            vec![id_seg],
                            Vec::new(),
                        ));
                    }
                } else if let Some(pakuti_span) = span_of_units(neg_units) {
                    let mut rules = vec!["nannool_204_udalmel_uyir".to_owned()];
                    let (p_span, gloss) = if join_units(&pre_aa) == lemma {
                        (span_of_units(&pre_aa).unwrap_or(pakuti_span), "root")
                    } else if lemma == "\u{0B86}\u{0B95}\u{0BC1}" {
                        push_rule(&mut rules, "nannool_164_kurriyalugaram_elision");
                        (span_of_units(&pre_aa).unwrap_or(pakuti_span), "root")
                    } else {
                        let mut s = pakuti_span;
                        s.fused_right = true;
                        (s, "root_irregular")
                    };
                    out.push((
                        StemCandidate {
                            lemma: lemma.to_owned(),
                            exact_irregular: Some(ir),
                            required_class: None,
                            pakuti_seg: build_root_seg(nfc_surface, role, lemma, gloss, p_span),
                            prefix_segs: Vec::new(),
                            rules,
                            has_227: false,
                            allow_rule_inferred: false,
                            analysis_only: false,
                        },
                        vec![id_seg],
                        Vec::new(),
                    ));
                }
            }
        }
    }

    // 2. Strong `Class 6/7`: `-க்க்-` + `ஆ` (`படிக்கா-`, `நடக்கா-`)
    if pre_aa.len() >= 3
        && pre_aa[pre_aa.len() - 2].text == K_MEI
        && pre_aa[pre_aa.len() - 1].text == K_MEI
    {
        let stem_units = &pre_aa[..pre_aa.len() - 2];
        if let Some(pakuti_span) = span_of_units(stem_units) {
            let k_first = &pre_aa[pre_aa.len() - 2];
            let k_last = &pre_aa[pre_aa.len() - 1];
            let kk_span = UnitSpan {
                start_byte: k_first.start_byte,
                end_byte: k_last.end_byte,
                start_unit: k_first.orig_unit,
                end_unit: k_last.orig_unit + 1,
                fused_left: false,
                fused_right: true,
            };
            let sandhi_seg = segment_from_span(
                MorphemeSlot::Sandhi,
                KK_MEI,
                nfc_surface,
                "strong_sandhi",
                kk_span,
            );
            let id_seg = segment_from_span(
                MorphemeSlot::Idainilai,
                AA,
                nfc_surface,
                "negative",
                aa_span,
            );
            let lemma = join_units(stem_units);
            for p in &index.paradigms {
                if p.strong {
                    out.push((
                        StemCandidate {
                            lemma: lemma.clone(),
                            exact_irregular: None,
                            required_class: Some(p.sub_class),
                            pakuti_seg: build_root_seg(
                                nfc_surface,
                                role,
                                &lemma,
                                "root",
                                pakuti_span,
                            ),
                            prefix_segs: vec![sandhi_seg.clone()],
                            rules: vec!["nannool_204_udalmel_uyir".to_owned()],
                            has_227: false,
                            allow_rule_inferred,
                            analysis_only: false,
                        },
                        vec![id_seg.clone()],
                        Vec::new(),
                    ));
                }
            }
        }
    }

    // 2b. Middle `Class 5b/5c`: `-க்-` + `ஆ` (`கற்கா-`, `கேட்கா-`)
    if pre_aa.len() >= 2
        && pre_aa[pre_aa.len() - 1].text == K_MEI
        && !(pre_aa.len() >= 3 && pre_aa[pre_aa.len() - 2].text == K_MEI)
    {
        let stem_units = &pre_aa[..pre_aa.len() - 1];
        if let Some(pakuti_span) = span_of_units(stem_units) {
            let k_node = &pre_aa[pre_aa.len() - 1];
            let k_span = UnitSpan {
                start_byte: k_node.start_byte,
                end_byte: k_node.end_byte,
                start_unit: k_node.orig_unit,
                end_unit: k_node.orig_unit + 1,
                fused_left: false,
                fused_right: true,
            };
            let sandhi_seg = segment_from_span(
                MorphemeSlot::Sandhi,
                K_MEI,
                nfc_surface,
                "strong_sandhi",
                k_span,
            );
            let id_seg = segment_from_span(
                MorphemeSlot::Idainilai,
                AA,
                nfc_surface,
                "negative",
                aa_span,
            );
            let pre_text = join_units(stem_units);
            for (sub, from, to, gloss) in [
                (VerbSubClass::Class5c, TT_MEI, LL_MEI, "stem_ll_to_t"),
                (VerbSubClass::Class5b, RR_MEI, L_MEI, "stem_l_to_r"),
            ] {
                if let Some(lemma) = replace_trailing_unit(&pre_text, from, to) {
                    out.push((
                        StemCandidate {
                            lemma: lemma.clone(),
                            exact_irregular: None,
                            required_class: Some(sub),
                            pakuti_seg: build_root_seg(
                                nfc_surface,
                                role,
                                &lemma,
                                gloss,
                                pakuti_span,
                            ),
                            prefix_segs: vec![sandhi_seg.clone()],
                            rules: vec![
                                "nannool_227_la_lla_stop_mutation".to_owned(),
                                "nannool_204_udalmel_uyir".to_owned(),
                            ],
                            has_227: true,
                            allow_rule_inferred: false,
                            analysis_only: false,
                        },
                        vec![id_seg.clone()],
                        Vec::new(),
                    ));
                }
            }
        }
    }

    // 3. Weak/Middle `Class 1..5a`: vowel-boundary inversion (`செய்யா`, `எழுதா`, `அறியா`, `விடா`)
    let id_seg = segment_from_span(
        MorphemeSlot::Idainilai,
        AA,
        nfc_surface,
        "negative",
        aa_span,
    );
    for mut cand in invert_vowel_boundary_stems_units(nfc_surface, &pre_aa, role, false) {
        push_rule(&mut cand.rules, "nannool_204_udalmel_uyir");
        cand.allow_rule_inferred = allow_rule_inferred;
        for p in &index.paradigms {
            if !p.strong && !matches!(p.sub_class, VerbSubClass::Class5b | VerbSubClass::Class5c) {
                cand.required_class = Some(p.sub_class);
                out.push((cand.clone(), vec![id_seg.clone()], Vec::new()));
            }
        }
    }

    out
}

fn match_class3_irru_stem(
    nfc_surface: &str,
    pre: &[UnitNode],
    role: StemRole,
) -> Vec<StemCandidate> {
    let mut out = Vec::new();
    let Some(pakuti_span) = span_of_units(pre) else {
        return out;
    };
    let Some(last) = pre.last() else {
        return out;
    };
    if last.text == LL_MEI {
        let lemma = join_units(pre);
        out.push(StemCandidate {
            lemma: lemma.clone(),
            exact_irregular: None,
            required_class: Some(VerbSubClass::Class3),
            pakuti_seg: build_root_seg(nfc_surface, role, &lemma, "root", pakuti_span),
            prefix_segs: Vec::new(),
            rules: Vec::new(),
            has_227: false,
            allow_rule_inferred: false,
            analysis_only: true,
        });
    }
    if is_mei(&last.text) && is_native_mei(&last.text) {
        if let Ok(u_unit) = compose_uyirmei(&last.text, U) {
            let pre_text = join_units(pre);
            let lemma = format!("{}{u_unit}", &pre_text[..pre_text.len() - last.text.len()]);
            out.push(StemCandidate {
                lemma: lemma.clone(),
                exact_irregular: None,
                required_class: Some(VerbSubClass::Class3),
                pakuti_seg: build_root_seg(nfc_surface, role, &lemma, "root", pakuti_span),
                prefix_segs: Vec::new(),
                rules: vec![ugaram_elision_rule(&lemma).to_owned()],
                has_227: false,
                allow_rule_inferred: false,
                analysis_only: true,
            });
        }
    }
    out
}

fn invert_vowel_boundary_stems_units(
    nfc_surface: &str,
    pre: &[UnitNode],
    role: StemRole,
    allow_rule_inferred: bool,
) -> Vec<StemCandidate> {
    let mut out = Vec::new();
    let Some(last) = pre.last() else {
        return out;
    };
    let pre_text = join_units(pre);

    // 1. Direct (consonant-final root fused with vowel)
    if let Some(pakuti_span) = span_of_units(pre) {
        if is_valid_verb_lemma(&pre_text) {
            out.push(StemCandidate {
                lemma: pre_text.clone(),
                exact_irregular: None,
                required_class: None,
                pakuti_seg: build_root_seg(nfc_surface, role, &pre_text, "root", pakuti_span),
                prefix_segs: Vec::new(),
                rules: Vec::new(),
                has_227: false,
                allow_rule_inferred,
                analysis_only: false,
            });
        }
    }

    // 2. *Thanikkuril Otru* (`செய் + ய்`, `சொல் + ல்`, `கொல் + ல்`, `உண் + ண்`)
    if pre.len() == 3 && pre[1].text == last.text && is_mei(&last.text) && is_native_mei(&last.text)
    {
        let mut p_units = pre[..2].to_vec();
        if let Some(u) = p_units.last_mut() {
            u.fused_right = false;
        }
        let base = join_units(&p_units);
        if is_thanikkuril_otru(&base) {
            if let Some(pakuti_span) = span_of_units(&p_units) {
                let s_span = UnitSpan {
                    start_byte: last.start_byte,
                    end_byte: last.end_byte,
                    start_unit: last.orig_unit,
                    end_unit: last.orig_unit + 1,
                    fused_left: false,
                    fused_right: true,
                };
                let sandhi_seg = segment_from_span(
                    MorphemeSlot::Sandhi,
                    &last.text,
                    nfc_surface,
                    "thanikkuril_otru",
                    s_span,
                );
                out.push(StemCandidate {
                    lemma: base.clone(),
                    exact_irregular: None,
                    required_class: None,
                    pakuti_seg: build_root_seg(nfc_surface, role, &base, "root", pakuti_span),
                    prefix_segs: vec![sandhi_seg],
                    rules: vec!["nannool_205_thanikkuril_otru".to_owned()],
                    has_227: false,
                    allow_rule_inferred,
                    analysis_only: false,
                });
            }
        }
    }

    // 3. *Udambadumei* `ய்` / `வ்` glides
    if pre.len() >= 2 {
        let prev = &pre[pre.len() - 2];
        if let Some(prev_v) = unit_vowel(&prev.text) {
            let glide = if last.text == Y_MEI
                && matches!(
                    prev_v.as_str(),
                    "\u{0B87}" | "\u{0B88}" | "\u{0B90}" | "\u{0B8F}"
                ) {
                Some((Y_MEI, "udambadumei_y", "nannool_162_udambadumei_y"))
            } else if last.text == V_MEI
                && matches!(
                    prev_v.as_str(),
                    "\u{0B85}"
                        | "\u{0B86}"
                        | "\u{0B89}"
                        | "\u{0B8A}"
                        | "\u{0B8E}"
                        | "\u{0B92}"
                        | "\u{0B93}"
                        | "\u{0B94}"
                        | "\u{0B8F}"
                )
            {
                Some((V_MEI, "udambadumei_v", "nannool_162_udambadumei_v"))
            } else {
                None
            };
            if let Some((mei, gloss, rule)) = glide {
                let mut p_units = pre[..pre.len() - 1].to_vec();
                if let Some(u) = p_units.last_mut() {
                    u.fused_right = false;
                }
                if let Some(pakuti_span) = span_of_units(&p_units) {
                    let lemma = join_units(&p_units);
                    let s_span = UnitSpan {
                        start_byte: last.start_byte,
                        end_byte: last.end_byte,
                        start_unit: last.orig_unit,
                        end_unit: last.orig_unit + 1,
                        fused_left: false,
                        fused_right: true,
                    };
                    let sandhi_seg =
                        segment_from_span(MorphemeSlot::Sandhi, mei, nfc_surface, gloss, s_span);
                    out.push(StemCandidate {
                        lemma: lemma.clone(),
                        exact_irregular: None,
                        required_class: None,
                        pakuti_seg: build_root_seg(nfc_surface, role, &lemma, "root", pakuti_span),
                        prefix_segs: vec![sandhi_seg],
                        rules: vec![rule.to_owned()],
                        has_227: false,
                        allow_rule_inferred,
                        analysis_only: false,
                    });
                }
            }
        }
    }

    // 4. *Kurriyalugaram* / *Mutriyalugaram* `-உ` restoration
    if is_mei(&last.text) && is_native_mei(&last.text) {
        if let Ok(u_unit) = compose_uyirmei(&last.text, U) {
            if let Some(pakuti_span) = span_of_units(pre) {
                let lemma = format!("{}{u_unit}", &pre_text[..pre_text.len() - last.text.len()]);
                out.push(StemCandidate {
                    lemma: lemma.clone(),
                    exact_irregular: None,
                    required_class: None,
                    pakuti_seg: build_root_seg(nfc_surface, role, &lemma, "root", pakuti_span),
                    prefix_segs: Vec::new(),
                    rules: vec![ugaram_elision_rule(&lemma).to_owned()],
                    has_227: false,
                    allow_rule_inferred,
                    analysis_only: false,
                });
            }
        }
    }

    out
}

// ============================================================================
// Irregular principal-part segment decomposers
// ============================================================================

fn match_irregular_past_stem(
    nfc_surface: &str,
    tense_units: &[UnitNode],
    ir: &'static IrregularEntry,
    role: StemRole,
) -> Option<(StemCandidate, Vec<MorphemeSegment>)> {
    let lemma = ir.lemma;
    match lemma {
        "\u{0BB5}\u{0BBE}" | "\u{0BA4}\u{0BBE}" | "\u{0BB5}\u{0BC7}" | "\u{0BA8}\u{0BCA}" => {
            // `வந்த்`, `தந்த்`, `வெந்த்`, `நொந்த்` -> `pakuti` (0..1) + `idainilai` `ந்த்` (1..3)
            if tense_units.len() != 3 {
                return None;
            }
            let pakuti_span = span_of_units(&tense_units[..1])?;
            let id_span = span_of_units(&tense_units[1..])?;
            Some((
                StemCandidate {
                    lemma: lemma.to_owned(),
                    exact_irregular: Some(ir),
                    required_class: None,
                    pakuti_seg: build_root_seg(
                        nfc_surface,
                        role,
                        lemma,
                        "root_irregular",
                        pakuti_span,
                    ),
                    prefix_segs: Vec::new(),
                    rules: Vec::new(),
                    has_227: false,
                    allow_rule_inferred: false,
                    analysis_only: false,
                },
                vec![segment_from_span(
                    MorphemeSlot::Idainilai,
                    "\u{0BA8}\u{0BCD}\u{0BA4}\u{0BCD}",
                    nfc_surface,
                    "past",
                    id_span,
                )],
            ))
        }
        "\u{0BA8}\u{0BBF}\u{0BB2}\u{0BCD}" => {
            // `நின்ற்` -> `நின்` (`stem_l_to_n`) + `ற்` (`past`)
            let (pre, id_span) = peel_suffix_units(tense_units, RR_MEI)?;
            let pakuti_span = span_of_units(&pre)?;
            Some((
                StemCandidate {
                    lemma: lemma.to_owned(),
                    exact_irregular: Some(ir),
                    required_class: None,
                    pakuti_seg: build_root_seg(
                        nfc_surface,
                        role,
                        lemma,
                        "stem_l_to_n",
                        pakuti_span,
                    ),
                    prefix_segs: Vec::new(),
                    rules: vec!["nannool_227_la_lla_nasal_mutation".to_owned()],
                    has_227: true,
                    allow_rule_inferred: false,
                    analysis_only: false,
                },
                vec![segment_from_span(
                    MorphemeSlot::Idainilai,
                    RR_MEI,
                    nfc_surface,
                    "past",
                    id_span,
                )],
            ))
        }
        "\u{0BAA}\u{0BCB}" | "\u{0B86}\u{0B95}\u{0BC1}" | "\u{0B9A}\u{0BCA}\u{0BB2}\u{0BCD}" => {
            // `போன்`, `ஆன்`, `சொன்ன்` -> last unit `ன்` is `past`
            let (pre, id_span) = peel_suffix_units(tense_units, N_MEI)?;
            let pakuti_span = span_of_units(&pre)?;
            let gloss = if join_units(&pre) == lemma {
                "root"
            } else {
                "root_irregular"
            };
            Some((
                StemCandidate {
                    lemma: lemma.to_owned(),
                    exact_irregular: Some(ir),
                    required_class: None,
                    pakuti_seg: build_root_seg(nfc_surface, role, lemma, gloss, pakuti_span),
                    prefix_segs: Vec::new(),
                    rules: Vec::new(),
                    has_227: false,
                    allow_rule_inferred: false,
                    analysis_only: false,
                },
                vec![segment_from_span(
                    MorphemeSlot::Idainilai,
                    N_MEI,
                    nfc_surface,
                    "past",
                    id_span,
                )],
            ))
        }
        "\u{0B95}\u{0BBE}\u{0BA3}\u{0BCD}" => {
            // `கண்ட்` -> `கண்` (`root_irregular`) + `ட்` (`past`)
            let (pre, id_span) = peel_suffix_units(tense_units, TT_MEI)?;
            let pakuti_span = span_of_units(&pre)?;
            Some((
                StemCandidate {
                    lemma: lemma.to_owned(),
                    exact_irregular: Some(ir),
                    required_class: None,
                    pakuti_seg: build_root_seg(
                        nfc_surface,
                        role,
                        lemma,
                        "root_irregular",
                        pakuti_span,
                    ),
                    prefix_segs: Vec::new(),
                    rules: Vec::new(),
                    has_227: false,
                    allow_rule_inferred: false,
                    analysis_only: false,
                },
                vec![segment_from_span(
                    MorphemeSlot::Idainilai,
                    TT_MEI,
                    nfc_surface,
                    "past",
                    id_span,
                )],
            ))
        }
        "\u{0B9A}\u{0BBE}" => {
            // `செத்த்` -> `செ` (`root_irregular`) + `த்` (`strong_sandhi`) + `த்` (`past`)
            let (pre_id, id_span) = peel_suffix_units(tense_units, T_MEI)?;
            let (pre_s, s_span) = peel_suffix_units(&pre_id, T_MEI)?;
            let pakuti_span = span_of_units(&pre_s)?;
            Some((
                StemCandidate {
                    lemma: lemma.to_owned(),
                    exact_irregular: Some(ir),
                    required_class: None,
                    pakuti_seg: build_root_seg(
                        nfc_surface,
                        role,
                        lemma,
                        "root_irregular",
                        pakuti_span,
                    ),
                    prefix_segs: Vec::new(),
                    rules: Vec::new(),
                    has_227: false,
                    allow_rule_inferred: false,
                    analysis_only: false,
                },
                vec![
                    segment_from_span(
                        MorphemeSlot::Sandhi,
                        T_MEI,
                        nfc_surface,
                        "strong_sandhi",
                        s_span,
                    ),
                    segment_from_span(MorphemeSlot::Idainilai, T_MEI, nfc_surface, "past", id_span),
                ],
            ))
        }
        _ => None,
    }
}

fn match_irregular_future_stem(
    nfc_surface: &str,
    tense_units: &[UnitNode],
    ir: &'static IrregularEntry,
    role: StemRole,
) -> Option<(StemCandidate, Vec<MorphemeSegment>)> {
    let last = tense_units.last()?;
    let id_form = if last.text == V_MEI {
        V_MEI
    } else if last.text == P_MEI {
        P_MEI
    } else {
        return None;
    };
    let (pre, id_span) = peel_suffix_units(tense_units, id_form)?;
    let pakuti_span = span_of_units(&pre)?;
    let pre_text = join_units(&pre);
    let (gloss, rules, has_227) = if pre_text == ir.lemma {
        ("root", Vec::new(), false)
    } else if ir.lemma == "\u{0BA8}\u{0BBF}\u{0BB2}\u{0BCD}" {
        (
            "stem_l_to_r",
            vec!["nannool_227_la_lla_stop_mutation".to_owned()],
            true,
        )
    } else {
        ("root_irregular", Vec::new(), false)
    };
    Some((
        StemCandidate {
            lemma: ir.lemma.to_owned(),
            exact_irregular: Some(ir),
            required_class: None,
            pakuti_seg: build_root_seg(nfc_surface, role, ir.lemma, gloss, pakuti_span),
            prefix_segs: Vec::new(),
            rules,
            has_227,
            allow_rule_inferred: false,
            analysis_only: false,
        },
        vec![segment_from_span(
            MorphemeSlot::Idainilai,
            id_form,
            nfc_surface,
            "future",
            id_span,
        )],
    ))
}

fn match_irregular_infinitive(
    nfc_surface: &str,
    inf_units: &[UnitNode],
    ir: &'static IrregularEntry,
    role: StemRole,
) -> Option<(StemCandidate, Vec<MorphemeSegment>)> {
    match ir.lemma {
        "\u{0BB5}\u{0BBE}" | "\u{0BA4}\u{0BBE}" => {
            // `வர`, `தர`: `pakuti` (`வா`/`தா`, `0..2`, `fused_right: true`) + `vikuti` (`அ`, `1..2`, `fused_left: true`)
            let (_pre, a_span) = peel_suffix_units(inf_units, A)?;
            let mut pakuti_span = span_of_units(inf_units)?;
            pakuti_span.fused_right = true;
            Some((
                StemCandidate {
                    lemma: ir.lemma.to_owned(),
                    exact_irregular: Some(ir),
                    required_class: None,
                    pakuti_seg: build_root_seg(
                        nfc_surface,
                        role,
                        ir.lemma,
                        "root_irregular",
                        pakuti_span,
                    ),
                    prefix_segs: Vec::new(),
                    rules: vec!["nannool_204_udalmel_uyir".to_owned()],
                    has_227: false,
                    allow_rule_inferred: false,
                    analysis_only: false,
                },
                vec![segment_from_span(
                    MorphemeSlot::Vikuti,
                    A,
                    nfc_surface,
                    "infinitive",
                    a_span,
                )],
            ))
        }
        "\u{0BA8}\u{0BBF}\u{0BB2}\u{0BCD}" => {
            // `நிற்க`: `நிற்` (`stem_l_to_r`) + `க` (`infinitive`)
            let (pre, k_span) = peel_suffix_units(inf_units, KA)?;
            let pakuti_span = span_of_units(&pre)?;
            Some((
                StemCandidate {
                    lemma: ir.lemma.to_owned(),
                    exact_irregular: Some(ir),
                    required_class: None,
                    pakuti_seg: build_root_seg(
                        nfc_surface,
                        role,
                        ir.lemma,
                        "stem_l_to_r",
                        pakuti_span,
                    ),
                    prefix_segs: Vec::new(),
                    rules: vec!["nannool_227_la_lla_stop_mutation".to_owned()],
                    has_227: true,
                    allow_rule_inferred: false,
                    analysis_only: false,
                },
                vec![segment_from_span(
                    MorphemeSlot::Vikuti,
                    KA,
                    nfc_surface,
                    "infinitive",
                    k_span,
                )],
            ))
        }
        "\u{0B9A}\u{0BCA}\u{0BB2}\u{0BCD}" => {
            // `சொல்ல`: `சொல்` + `ல்` (`thanikkuril_otru`) + `அ` (`infinitive`)
            let (pre_a, a_span) = peel_suffix_units(inf_units, A)?;
            if pre_a.len() != 3 || pre_a[2].text != L_MEI {
                return None;
            }
            let mut p_units = pre_a[..2].to_vec();
            if let Some(u) = p_units.last_mut() {
                u.fused_right = false;
            }
            let pakuti_span = span_of_units(&p_units)?;
            let s_node = &pre_a[2];
            let s_span = UnitSpan {
                start_byte: s_node.start_byte,
                end_byte: s_node.end_byte,
                start_unit: s_node.orig_unit,
                end_unit: s_node.orig_unit + 1,
                fused_left: false,
                fused_right: true,
            };
            Some((
                StemCandidate {
                    lemma: ir.lemma.to_owned(),
                    exact_irregular: Some(ir),
                    required_class: None,
                    pakuti_seg: build_root_seg(nfc_surface, role, ir.lemma, "root", pakuti_span),
                    prefix_segs: vec![segment_from_span(
                        MorphemeSlot::Sandhi,
                        L_MEI,
                        nfc_surface,
                        "thanikkuril_otru",
                        s_span,
                    )],
                    rules: vec![
                        "nannool_205_thanikkuril_otru".to_owned(),
                        "nannool_204_udalmel_uyir".to_owned(),
                    ],
                    has_227: false,
                    allow_rule_inferred: false,
                    analysis_only: false,
                },
                vec![segment_from_span(
                    MorphemeSlot::Vikuti,
                    A,
                    nfc_surface,
                    "infinitive",
                    a_span,
                )],
            ))
        }
        "\u{0B95}\u{0BBE}\u{0BA3}\u{0BCD}" => {
            let (pre, a_span) = peel_suffix_units(inf_units, A)?;
            let pakuti_span = span_of_units(&pre)?;
            Some((
                StemCandidate {
                    lemma: ir.lemma.to_owned(),
                    exact_irregular: Some(ir),
                    required_class: None,
                    pakuti_seg: build_root_seg(nfc_surface, role, ir.lemma, "root", pakuti_span),
                    prefix_segs: Vec::new(),
                    rules: vec!["nannool_204_udalmel_uyir".to_owned()],
                    has_227: false,
                    allow_rule_inferred: false,
                    analysis_only: false,
                },
                vec![segment_from_span(
                    MorphemeSlot::Vikuti,
                    A,
                    nfc_surface,
                    "infinitive",
                    a_span,
                )],
            ))
        }
        // `போக`, `ஆக`, `சாக`, `வேக`, `நோக`
        _ => {
            let (pre, k_span) = peel_suffix_units(inf_units, KA)?;
            let pakuti_span = span_of_units(&pre)?;
            let mut rules = Vec::new();
            let gloss = if ir.lemma == "\u{0B86}\u{0B95}\u{0BC1}" {
                push_rule(&mut rules, "nannool_164_kurriyalugaram_elision");
                "root_irregular"
            } else {
                "root"
            };
            Some((
                StemCandidate {
                    lemma: ir.lemma.to_owned(),
                    exact_irregular: Some(ir),
                    required_class: None,
                    pakuti_seg: build_root_seg(nfc_surface, role, ir.lemma, gloss, pakuti_span),
                    prefix_segs: Vec::new(),
                    rules,
                    has_227: false,
                    allow_rule_inferred: false,
                    analysis_only: false,
                },
                vec![segment_from_span(
                    MorphemeSlot::Vikuti,
                    KA,
                    nfc_surface,
                    "infinitive",
                    k_span,
                )],
            ))
        }
    }
}

fn match_irregular_avp(
    nfc_surface: &str,
    avp_units: &[UnitNode],
    ir: &'static IrregularEntry,
    avp_sfx: &'static str,
    role: StemRole,
) -> Option<(StemCandidate, Vec<MorphemeSegment>)> {
    if ir.lemma == "\u{0B9A}\u{0BCA}\u{0BB2}\u{0BCD}" {
        // `சொல்லி`: `சொல்` + `ல்` (`thanikkuril_otru`) + `இ` (`vinaiyecham`)
        let (pre_i, i_span) = peel_suffix_units(avp_units, I)?;
        if pre_i.len() != 3 || pre_i[2].text != L_MEI {
            return None;
        }
        let mut p_units = pre_i[..2].to_vec();
        if let Some(u) = p_units.last_mut() {
            u.fused_right = false;
        }
        let pakuti_span = span_of_units(&p_units)?;
        let s_node = &pre_i[2];
        let s_span = UnitSpan {
            start_byte: s_node.start_byte,
            end_byte: s_node.end_byte,
            start_unit: s_node.orig_unit,
            end_unit: s_node.orig_unit + 1,
            fused_left: false,
            fused_right: true,
        };
        return Some((
            StemCandidate {
                lemma: ir.lemma.to_owned(),
                exact_irregular: Some(ir),
                required_class: None,
                pakuti_seg: build_root_seg(nfc_surface, role, ir.lemma, "root", pakuti_span),
                prefix_segs: vec![segment_from_span(
                    MorphemeSlot::Sandhi,
                    L_MEI,
                    nfc_surface,
                    "thanikkuril_otru",
                    s_span,
                )],
                rules: vec![
                    "nannool_205_thanikkuril_otru".to_owned(),
                    "nannool_204_udalmel_uyir".to_owned(),
                ],
                has_227: false,
                allow_rule_inferred: false,
                analysis_only: false,
            },
            vec![segment_from_span(
                MorphemeSlot::Vikuti,
                I,
                nfc_surface,
                "vinaiyecham",
                i_span,
            )],
        ));
    }

    if avp_sfx.is_empty() {
        return None;
    }
    let (pre, v_span) = peel_suffix_units(avp_units, avp_sfx)?;
    let pakuti_span = span_of_units(&pre)?;
    let pre_text = join_units(&pre);
    let mut rules = Vec::new();
    let (gloss, has_227) = if ir.lemma == "\u{0BA8}\u{0BBF}\u{0BB2}\u{0BCD}" {
        push_rule(&mut rules, "nannool_227_la_lla_nasal_mutation");
        ("stem_l_to_n", true)
    } else if ir.lemma == "\u{0B86}\u{0B95}\u{0BC1}" {
        push_rule(&mut rules, "nannool_164_kurriyalugaram_elision");
        push_rule(&mut rules, "nannool_204_udalmel_uyir");
        ("root", false)
    } else if pre_text == ir.lemma {
        ("root", false)
    } else {
        ("root_irregular", false)
    };
    // `போய்` ends in a consonant, so nothing is elided before the auxiliary.
    let elides_u = v_span.fused_right && ir.avp.ends_with('\u{0BC1}');
    if elides_u && !rules.iter().any(|r| r.contains("164")) {
        push_rule(&mut rules, ugaram_elision_rule(ir.avp));
    }
    Some((
        StemCandidate {
            lemma: ir.lemma.to_owned(),
            exact_irregular: Some(ir),
            required_class: None,
            pakuti_seg: build_root_seg(nfc_surface, role, ir.lemma, gloss, pakuti_span),
            prefix_segs: Vec::new(),
            rules,
            has_227,
            allow_rule_inferred: false,
            analysis_only: false,
        },
        vec![segment_from_span(
            MorphemeSlot::Vikuti,
            avp_sfx,
            nfc_surface,
            "vinaiyecham",
            v_span,
        )],
    ))
}

fn match_irreg_imp_pl_stem(
    nfc_surface: &str,
    pre: &[UnitNode],
    vikuti_span: UnitSpan,
    ir: &'static IrregularEntry,
    role: StemRole,
) -> Option<StemCandidate> {
    if (ir.lemma == "\u{0BA8}\u{0BBF}\u{0BB2}\u{0BCD}"
        || ir.lemma == "\u{0B9A}\u{0BCA}\u{0BB2}\u{0BCD}")
        && pre.len() == 3
        && pre[2].text == pre[1].text
    {
        let mut p_units = pre[..2].to_vec();
        if let Some(u) = p_units.last_mut() {
            u.fused_right = false;
        }
        let pakuti_span = span_of_units(&p_units)?;
        let s_node = &pre[2];
        let s_span = UnitSpan {
            start_byte: s_node.start_byte,
            end_byte: s_node.end_byte,
            start_unit: s_node.orig_unit,
            end_unit: s_node.orig_unit + 1,
            fused_left: false,
            fused_right: true,
        };
        return Some(StemCandidate {
            lemma: ir.lemma.to_owned(),
            exact_irregular: Some(ir),
            required_class: None,
            pakuti_seg: build_root_seg(nfc_surface, role, ir.lemma, "root", pakuti_span),
            prefix_segs: vec![segment_from_span(
                MorphemeSlot::Sandhi,
                &s_node.text,
                nfc_surface,
                "thanikkuril_otru",
                s_span,
            )],
            rules: vec![
                "nannool_205_thanikkuril_otru".to_owned(),
                "nannool_204_udalmel_uyir".to_owned(),
            ],
            has_227: false,
            allow_rule_inferred: false,
            analysis_only: false,
        });
    }

    let pakuti_span = span_of_units(pre)?;
    let pre_text = join_units(pre);
    let mut rules = Vec::new();
    let gloss = if pre_text == ir.lemma {
        "root"
    } else if ir.lemma == "\u{0B86}\u{0B95}\u{0BC1}" {
        push_rule(&mut rules, "nannool_164_kurriyalugaram_elision");
        "root"
    } else {
        "root_irregular"
    };
    if vikuti_span.fused_left {
        push_rule(&mut rules, "nannool_204_udalmel_uyir");
    }
    Some(StemCandidate {
        lemma: ir.lemma.to_owned(),
        exact_irregular: Some(ir),
        required_class: None,
        pakuti_seg: build_root_seg(nfc_surface, role, ir.lemma, gloss, pakuti_span),
        prefix_segs: Vec::new(),
        rules,
        has_227: false,
        allow_rule_inferred: false,
        analysis_only: false,
    })
}

// ============================================================================
// Verification & Candidate Assembly
// ============================================================================

pub(crate) struct VerifiedStem {
    pub lemma: String,
    pub stem_source: StemSource,
    pub verb_class: VerbClassInfo,
    pub verb_class_source: StemSource,
}

pub(crate) fn verify_stem_candidate(
    cand: &StemCandidate,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
) -> Option<VerifiedStem> {
    if !is_valid_verb_lemma(&cand.lemma) {
        return None;
    }
    let res = cached_resolve(&cand.lemma, lexicon, budget, cache);
    if res.classes.is_empty() {
        return None;
    }

    if cand.exact_irregular.is_some() {
        let vc = res.classes.iter().find(|c| c.irregular).copied()?;
        return Some(VerifiedStem {
            lemma: res.lemma,
            stem_source: if res.lexicon_attested {
                StemSource::LexiconVerified
            } else {
                StemSource::CuratedVerbTable
            },
            verb_class: vc,
            verb_class_source: res.verb_class_source,
        });
    }

    let req_class = cand.required_class?;
    if res.stem_source == StemSource::RuleInferred && !cand.allow_rule_inferred {
        return None;
    }
    let class_is_rule_inferred = res.verb_class_source == StemSource::RuleInferred;

    for vc in &res.classes {
        if vc.irregular {
            continue;
        }
        if let Some(sub) = vc.sub_class {
            if sub == req_class
                && (!class_is_rule_inferred
                    || lemma_phonology_fits_subclass(&cand.lemma, req_class))
            {
                return Some(VerifiedStem {
                    lemma: res.lemma,
                    stem_source: res.stem_source,
                    verb_class: *vc,
                    verb_class_source: res.verb_class_source,
                });
            }
        } else if vc.graul_class == graul_class_of(req_class)
            && (has_unique_subclass(vc.graul_class)
                || lemma_phonology_fits_subclass(&cand.lemma, req_class))
        {
            return Some(VerifiedStem {
                lemma: res.lemma,
                stem_source: res.stem_source,
                verb_class: *vc,
                verb_class_source: res.verb_class_source,
            });
        }
    }

    None
}

#[allow(clippy::too_many_arguments)]
fn push_verified_match(
    cand: StemCandidate,
    tail_segs: Vec<MorphemeSegment>,
    tail_rules: Vec<String>,
    construction: VerbalConstruction,
    tense: Option<TenseTag>,
    polarity: Polarity,
    mood: MoodTag,
    png: Option<PngTag>,
    role: StemRole,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
    out: &mut Vec<ConstructionMatch>,
) {
    match role {
        StemRole::Auxiliary {
            lemma: aux_lemma,
            sub_class: aux_sub,
            irregular: aux_irreg,
            ..
        } => {
            if cand.lemma != aux_lemma {
                return;
            }
            if aux_irreg {
                if cand.exact_irregular.is_none() {
                    return;
                }
            } else if let Some(req_sub) = cand.required_class {
                if Some(req_sub) != aux_sub {
                    return;
                }
            } else {
                return;
            }
            let mut segments = vec![cand.pakuti_seg];
            segments.extend(cand.prefix_segs);
            segments.extend(tail_segs);

            let mut rules = cand.rules;
            for r in tail_rules {
                push_rule(&mut rules, &r);
            }

            out.push(ConstructionMatch {
                lemma: aux_lemma.to_owned(),
                stem_source: StemSource::CuratedVerbTable,
                verb_class: VerbClassInfo {
                    graul_class: aux_sub.map_or(0, graul_class_of),
                    sub_class: aux_sub,
                    madras_class: None,
                    irregular: aux_irreg,
                },
                verb_class_source: StemSource::CuratedVerbTable,
                construction,
                tense,
                polarity,
                mood,
                png,
                segments,
                rules,
                analysis_only: cand.analysis_only,
                exact_construction: true,
            });
        }
        StemRole::MainVerb => {
            let Some(resolved) = verify_stem_candidate(&cand, lexicon, budget, cache) else {
                return;
            };
            let mut segments = vec![cand.pakuti_seg];
            segments.extend(cand.prefix_segs);
            segments.extend(tail_segs);

            let mut rules = cand.rules;
            for r in tail_rules {
                push_rule(&mut rules, &r);
            }
            finalize_single_verb_rules(&mut rules, cand.has_227);

            out.push(ConstructionMatch {
                lemma: resolved.lemma,
                stem_source: resolved.stem_source,
                verb_class: resolved.verb_class,
                verb_class_source: resolved.verb_class_source,
                construction,
                tense,
                polarity,
                mood,
                png,
                segments,
                rules,
                analysis_only: cand.analysis_only,
                exact_construction: true,
            });
        }
    }
}

pub(crate) fn build_root_seg(
    nfc_surface: &str,
    role: StemRole,
    lemma: &str,
    gloss: &str,
    mut span: UnitSpan,
) -> MorphemeSegment {
    match role {
        StemRole::MainVerb => {
            segment_from_span(MorphemeSlot::Pakuti, lemma, nfc_surface, gloss, span)
        }
        StemRole::Auxiliary {
            aspect_or_voice,
            fused_left,
            ..
        } => {
            if fused_left {
                span.fused_left = true;
            }
            segment_from_span(
                MorphemeSlot::Auxiliary,
                lemma,
                nfc_surface,
                format!("aux_{aspect_or_voice}"),
                span,
            )
        }
    }
}

pub(crate) fn find_irregular(
    index: &'static VerbIndex,
    lemma: &str,
) -> Option<&'static IrregularEntry> {
    index.irregulars.iter().find(|e| e.lemma == lemma)
}

fn parse_mood_tag(raw: &str) -> Option<MoodTag> {
    match raw {
        "finite" => Some(MoodTag::Finite),
        "infinitive" => Some(MoodTag::Infinitive),
        "vinaiyecham" => Some(MoodTag::Vinaiyecham),
        "peyarecham" => Some(MoodTag::Peyarecham),
        "conditional" => Some(MoodTag::Conditional),
        "negative_conditional" => Some(MoodTag::NegativeConditional),
        "imperative" => Some(MoodTag::Imperative),
        "optative" => Some(MoodTag::Optative),
        "verbal_noun" => Some(MoodTag::VerbalNoun),
        "participial_noun" => Some(MoodTag::ParticipialNoun),
        "modal" => Some(MoodTag::Modal),
        _ => None,
    }
}

fn parse_tense_tag(raw: &str) -> Option<TenseTag> {
    match raw {
        "past" => Some(TenseTag::Past),
        "present" => Some(TenseTag::Present),
        "future" => Some(TenseTag::Future),
        _ => None,
    }
}
