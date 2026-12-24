//! Verbal stem recovery for `morph_stem` (`senthamizh-v1`).
//!
//! Derives static lookup structures once from compiled `crate::tables`
//! (`VERB_CLASS_PARADIGM`, `PNG_SUFFIX`, `CONSTRUCTION_RULE`, `AUXILIARY`,
//! `DEFECTIVE_VERB`, `CORE_VERB`) and recovers citation lemmas via bounded
//! right-to-left suffix peeling plus conservative reverse/forward verification.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use tamil_core::LetterQuantity;
use tamil_lexicon::LexiconStore;
use tamil_punarchi::phonology::LEGAL_EETRU_MEI;

use crate::clitic::{CliticHost, HostMask as CliticHostMask, SearchBudget};
use crate::fast_tamil::{
    fast_classify_quantity_nfc, fast_classify_ugaram_units, fast_compose_uyirmei_nfc,
    fast_contains_joiner, fast_is_independent_uyir_nfc, fast_is_kuril_nfc, fast_is_mei_nfc,
    fast_is_native_mei, fast_is_tamil_token_nfc, fast_is_thanikkuril_otru_pair, fast_last_unit_nfc,
    fast_replace_trailing_unit_nfc, fast_split_uyirmei_nfc, fast_strip_suffix_nfc,
    fast_unit_vowel_nfc, FastLetters, SuffixSpec,
};
use crate::lexicon_bridge::{resolve_verb_classes, LexiconBudget, VerbClassResolution};
use crate::tables::{self, RuleRow};
use crate::{PngTag, StemSource, VerbSubClass, MAX_INVERSE_PROPOSALS, MAX_MORPH_INPUT_BYTES};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct VerbReading {
    pub(super) lemma: String,
    pub(super) source: StemSource,
    pub(super) suffixes: Vec<&'static str>,
    pub(super) specificity: u8,
}

impl VerbReading {
    /// True for endings the tables recognize only as classical forms.
    pub(super) fn is_analysis_only(&self) -> bool {
        self.specificity == SPEC_ANALYSIS_ONLY
    }
}

const SPEC_BARE: u8 = 0;
const SPEC_WEAK_OPTATIVE: u8 = 1;
const SPEC_ANALYSIS_ONLY: u8 = 2;
const SPEC_FUTURE_NEUT_UM: u8 = 3;
const SPEC_NONFINITE: u8 = 4;
const SPEC_FINITE_OR_MODAL: u8 = 5;
const SPEC_IRREGULAR: u8 = 6;
const SPEC_AUX_1: u8 = 7;
const SPEC_AUX_2: u8 = 8;
const SPEC_DEFECTIVE: u8 = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct VerbHostMask {
    finite: bool,
    conditional: bool,
    nonfinite: bool,
}

impl VerbHostMask {
    fn from_host(host: Option<CliticHost>) -> Option<Self> {
        match host {
            None => Some(Self {
                finite: true,
                conditional: true,
                nonfinite: true,
            }),
            Some(CliticHost::VerbFinite) => Some(Self {
                finite: true,
                conditional: false,
                nonfinite: false,
            }),
            Some(CliticHost::VerbConditional) => Some(Self {
                finite: false,
                conditional: true,
                nonfinite: false,
            }),
            Some(CliticHost::VerbNonfinite) => Some(Self {
                finite: false,
                conditional: false,
                nonfinite: true,
            }),
            Some(_) => None,
        }
    }

    fn from_clitic_mask(mask: CliticHostMask) -> Self {
        Self {
            finite: mask.contains(CliticHost::VerbFinite),
            conditional: mask.contains(CliticHost::VerbConditional),
            nonfinite: mask.contains(CliticHost::VerbNonfinite),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComplementKind {
    Vinaiyecham,
    Infinitive,
}

#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub(crate) struct DefectiveEntry {
    pub(crate) lemma: &'static str,
    pub(crate) finite: bool,
    pub(crate) nonfinite: bool,
    pub(crate) mood: &'static str,
    pub(crate) tense: Option<&'static str>,
    pub(crate) polarity: &'static str,
    pub(crate) png: Option<PngTag>,
}

#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub(crate) struct PngEntry {
    pub(crate) form: &'static str,
    pub(crate) spec: Option<SuffixSpec>,
    pub(crate) png: PngTag,
    pub(crate) past: bool,
    pub(crate) present: bool,
    pub(crate) future: bool,
    pub(crate) negative: bool,
    pub(crate) analysis_only: bool,
}

#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub(crate) struct ParadigmEntry {
    pub(crate) graul_class: u8,
    pub(crate) sub_class: VerbSubClass,
    pub(crate) madras_class: u8,
    pub(crate) strong: bool,
    pub(crate) past_sandhi: &'static str,
    pub(crate) past_idainilai: &'static str,
    pub(crate) present_sandhi: &'static str,
    pub(crate) present_idainilai: &'static str,
    pub(crate) present_neut_pl: &'static str,
    pub(crate) future_sandhi: &'static str,
    pub(crate) future_idainilai: &'static str,
    pub(crate) future_personal_participle: &'static str,
    pub(crate) future_neut_participle: &'static str,
    pub(crate) infinitive_suffix: &'static str,
    pub(crate) avp_suffix: &'static str,
    pub(crate) neg_stem_suffix: &'static str,
    pub(crate) imperative_pl_suffix: &'static str,
    pub(crate) verbal_noun_suffix: &'static str,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub(crate) struct IrregularEntry {
    pub(crate) lemma: &'static str,
    pub(crate) past_stem: &'static str,
    pub(crate) present_stem: &'static str,
    pub(crate) present_kintu_stem: String,
    pub(crate) future_stem: &'static str,
    pub(crate) future_neut_um: String,
    pub(crate) infinitive: &'static str,
    pub(crate) avp: &'static str,
    pub(crate) avp_suffix: &'static str,
    pub(crate) neg_stem: &'static str,
    pub(crate) imperative_pl: &'static str,
    pub(crate) imp_pl_suffix: &'static str,
    pub(crate) neut_past_3sg: Option<&'static str>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub(crate) struct AuxEntry {
    pub(crate) id: &'static str,
    pub(crate) lemma: &'static str,
    pub(crate) sub_class: Option<VerbSubClass>,
    pub(crate) irregular: Option<IrregularEntry>,
    pub(crate) complement: ComplementKind,
    pub(crate) aspect_or_voice: &'static str,
    pub(crate) allowed_following: Vec<&'static str>,
    pub(crate) avp_surface: String,
    pub(crate) infinitive_surface: String,
}

#[derive(Debug, Default)]
#[allow(dead_code)]
pub(crate) struct ConstructionSet {
    pub(crate) has_villai: bool,
    pub(crate) has_maattu: bool,
    pub(crate) has_maattu_neuter_aatu: bool,
    pub(crate) has_modal_laam: bool,
    pub(crate) has_optative_attum: bool,
    pub(crate) has_conditional_aal: bool,
    pub(crate) neuter_neg_aatu: Vec<&'static str>,
    pub(crate) neg_conditional: Vec<&'static str>,
    pub(crate) neg_vinaiyecham: Vec<&'static str>,
    pub(crate) neg_peyarecham: Vec<&'static str>,
    pub(crate) neg_imperative: Vec<&'static str>,
    pub(crate) verbal_noun_forms: Vec<&'static str>,
    pub(crate) imp_pl_forms: Vec<&'static str>,
}

#[allow(dead_code)]
pub(crate) struct VerbIndex {
    pub(crate) defective: BTreeMap<&'static str, Vec<DefectiveEntry>>,
    pub(crate) png: Vec<PngEntry>,
    pub(crate) paradigms: Vec<ParadigmEntry>,
    pub(crate) irregulars: Vec<IrregularEntry>,
    pub(crate) irreg_past: BTreeMap<&'static str, Vec<&'static str>>,
    pub(crate) irreg_present: BTreeMap<String, Vec<(&'static str, &'static str)>>,
    pub(crate) irreg_future: BTreeMap<&'static str, Vec<&'static str>>,
    pub(crate) irreg_future_neut: BTreeMap<String, Vec<&'static str>>,
    pub(crate) irreg_infinitive: BTreeMap<&'static str, Vec<&'static str>>,
    pub(crate) irreg_avp: BTreeMap<&'static str, Vec<(&'static str, &'static str)>>,
    pub(crate) irreg_neg_stem: BTreeMap<&'static str, Vec<&'static str>>,
    pub(crate) irreg_imp_pl: BTreeMap<&'static str, Vec<(&'static str, &'static str)>>,
    pub(crate) irreg_neut_past_3sg: BTreeMap<&'static str, Vec<&'static str>>,
    /// Irregular optatives and `தல்` verbal nouns by surface (`வருக`, `காணுதல்`, `நிற்றல்`).
    pub(crate) irreg_optative_or_noun: BTreeMap<String, Vec<(&'static str, &'static str)>>,
    pub(crate) auxiliaries: Vec<AuxEntry>,
    pub(crate) constructions: ConstructionSet,
    pub(crate) present_kiry_form: &'static str,
    pub(crate) present_kinru_form: &'static str,
}

static VERB_INDEX: OnceLock<VerbIndex> = OnceLock::new();

pub(crate) fn verb_index() -> &'static VerbIndex {
    VERB_INDEX.get_or_init(build_verb_index)
}

pub(crate) fn parse_png_tag(raw: &str) -> Option<PngTag> {
    match raw {
        "first_sg" => Some(PngTag::FirstSg),
        "first_pl" => Some(PngTag::FirstPl),
        "second_sg" => Some(PngTag::SecondSg),
        "second_pl" => Some(PngTag::SecondPl),
        "third_sg_masc" => Some(PngTag::ThirdSgMasc),
        "third_sg_fem" => Some(PngTag::ThirdSgFem),
        "third_sg_hon" => Some(PngTag::ThirdSgHonorific),
        "third_sg_neut" => Some(PngTag::ThirdSgNeut),
        "third_pl_epicene" => Some(PngTag::ThirdPlEpicene),
        "third_pl_neut" => Some(PngTag::ThirdPlNeut),
        _ => None,
    }
}

fn build_verb_index() -> VerbIndex {
    let mut defective: BTreeMap<&'static str, Vec<DefectiveEntry>> = BTreeMap::new();
    for row in tables::DEFECTIVE_VERB {
        let (Some(lemma), Some(surface), Some(mood), Some(polarity)) = (
            row.text("lemma"),
            row.text("surface"),
            row.text("mood"),
            row.text("polarity"),
        ) else {
            continue;
        };
        let finite = matches!(mood, "finite" | "modal");
        let nonfinite = matches!(mood, "peyarecham" | "vinaiyecham");
        defective.entry(surface).or_default().push(DefectiveEntry {
            lemma,
            finite,
            nonfinite,
            mood,
            tense: row.text("tense"),
            polarity,
            png: row.text("png").and_then(parse_png_tag),
        });
    }

    let mut png = Vec::new();
    for row in tables::PNG_SUFFIX {
        let (Some(form), Some(png_tag)) =
            (row.text("form"), row.text("png").and_then(parse_png_tag))
        else {
            continue;
        };
        let mut past = false;
        let mut present = false;
        let mut future = false;
        let mut negative = false;
        for t in row.texts("tense_filter") {
            match t {
                "past" => past = true,
                "present" => present = true,
                "future" => future = true,
                "negative" => negative = true,
                _ => {}
            }
        }
        png.push(PngEntry {
            form,
            spec: SuffixSpec::from_static(form),
            png: png_tag,
            past,
            present,
            future,
            negative,
            analysis_only: row.flag("analysis_only").unwrap_or(false),
        });
    }

    let mut paradigms = Vec::new();
    let mut present_kiry_form = "";
    let mut present_kinru_form = "";
    for row in tables::VERB_CLASS_PARADIGM {
        let Some(vc) = row.verb_class() else {
            continue;
        };
        let Some(sub_class) = vc.sub_class else {
            continue;
        };
        let present_idainilai = row.text("present_idainilai").unwrap_or("");
        if present_kiry_form.is_empty() && !present_idainilai.is_empty() {
            present_kiry_form = present_idainilai;
        }
        let present_neut_pl = row.text("present_neut_pl").unwrap_or("");
        if present_kinru_form.is_empty() && !present_neut_pl.is_empty() {
            if let Some(stem) = derive_kinru_from_neut_pl(present_neut_pl) {
                present_kinru_form = stem;
            }
        }
        paradigms.push(ParadigmEntry {
            graul_class: vc.graul_class,
            sub_class,
            madras_class: vc.madras_class.unwrap_or(0),
            strong: row.text("strength") == Some("strong"),
            past_sandhi: row.text("past_sandhi").unwrap_or(""),
            past_idainilai: row.text("past_idainilai").unwrap_or(""),
            present_sandhi: row.text("present_sandhi").unwrap_or(""),
            present_idainilai,
            present_neut_pl,
            future_sandhi: row.text("future_sandhi").unwrap_or(""),
            future_idainilai: row.text("future_idainilai").unwrap_or(""),
            future_personal_participle: row.text("future_personal_participle").unwrap_or(""),
            future_neut_participle: row.text("future_neut_participle").unwrap_or(""),
            infinitive_suffix: row.text("infinitive_suffix").unwrap_or(""),
            avp_suffix: row.text("avp_suffix").unwrap_or(""),
            neg_stem_suffix: row.text("neg_stem_suffix").unwrap_or(""),
            imperative_pl_suffix: row.text("imperative_pl_suffix").unwrap_or(""),
            verbal_noun_suffix: row.text("verbal_noun_suffix").unwrap_or(""),
        });
    }

    let constructions = build_construction_set();

    let mut irregulars = Vec::new();
    let mut irreg_past: BTreeMap<&'static str, Vec<&'static str>> = BTreeMap::new();
    let mut irreg_present: BTreeMap<String, Vec<(&'static str, &'static str)>> = BTreeMap::new();
    let mut irreg_future: BTreeMap<&'static str, Vec<&'static str>> = BTreeMap::new();
    let mut irreg_future_neut: BTreeMap<String, Vec<&'static str>> = BTreeMap::new();
    let mut irreg_infinitive: BTreeMap<&'static str, Vec<&'static str>> = BTreeMap::new();
    let mut irreg_avp: BTreeMap<&'static str, Vec<(&'static str, &'static str)>> = BTreeMap::new();
    let mut irreg_neg_stem: BTreeMap<&'static str, Vec<&'static str>> = BTreeMap::new();
    let mut irreg_imp_pl: BTreeMap<&'static str, Vec<(&'static str, &'static str)>> =
        BTreeMap::new();
    let mut irreg_neut_past_3sg: BTreeMap<&'static str, Vec<&'static str>> = BTreeMap::new();
    let mut irreg_optative_or_noun: BTreeMap<String, Vec<(&'static str, &'static str)>> =
        BTreeMap::new();

    for row in tables::CORE_VERB {
        if !row.flag("irregular").unwrap_or(false) {
            continue;
        }
        let Some(entry) = parse_irregular_entry(*row, present_kiry_form, present_kinru_form) else {
            continue;
        };
        irreg_past
            .entry(entry.past_stem)
            .or_default()
            .push(entry.lemma);
        irreg_present
            .entry(entry.present_stem.to_owned())
            .or_default()
            .push((entry.lemma, present_kiry_form));
        if !entry.present_kintu_stem.is_empty() {
            irreg_present
                .entry(entry.present_kintu_stem.clone())
                .or_default()
                .push((entry.lemma, present_kinru_form));
        }
        irreg_future
            .entry(entry.future_stem)
            .or_default()
            .push(entry.lemma);
        irreg_future_neut
            .entry(entry.future_neut_um.clone())
            .or_default()
            .push(entry.lemma);
        irreg_infinitive
            .entry(entry.infinitive)
            .or_default()
            .push(entry.lemma);
        irreg_avp
            .entry(entry.avp)
            .or_default()
            .push((entry.lemma, entry.avp_suffix));
        irreg_neg_stem
            .entry(entry.neg_stem)
            .or_default()
            .push(entry.lemma);
        irreg_imp_pl
            .entry(entry.imperative_pl)
            .or_default()
            .push((entry.lemma, entry.imp_pl_suffix));
        if let Some(neut) = entry.neut_past_3sg {
            irreg_neut_past_3sg
                .entry(neut)
                .or_default()
                .push(entry.lemma);
        }
        for (surface, suffix) in irregular_optative_and_noun(&entry, present_kiry_form) {
            irreg_optative_or_noun
                .entry(surface)
                .or_default()
                .push((entry.lemma, suffix));
        }
        irregulars.push(entry);
    }

    let mut auxiliaries = Vec::new();
    for row in tables::AUXILIARY {
        let (Some(id), Some(lemma), Some(sub_str), Some(comp_str)) = (
            row.text("id"),
            row.text("lemma"),
            row.text("sub_class"),
            row.text("licensed_complement"),
        ) else {
            continue;
        };
        let complement = match comp_str {
            "vinaiyecham" => ComplementKind::Vinaiyecham,
            "infinitive" => ComplementKind::Infinitive,
            _ => continue,
        };
        let allowed_following: Vec<&'static str> = row.texts("allowed_following_aux").collect();
        let irreg = irregulars.iter().find(|e| e.lemma == lemma).cloned();
        let sub_class = if irreg.is_some() {
            None
        } else {
            sub_str.parse::<VerbSubClass>().ok()
        };
        let (avp_surface, infinitive_surface) = if let Some(ref ir) = irreg {
            (ir.avp.to_owned(), ir.infinitive.to_owned())
        } else if let Some(sub) = sub_class {
            let p = paradigms.iter().find(|p| p.sub_class == sub);
            let avp = p
                .map(|p| synthesize_regular_avp(lemma, p))
                .unwrap_or_default();
            let inf = p
                .map(|p| synthesize_regular_infinitive(lemma, p))
                .unwrap_or_default();
            (avp, inf)
        } else {
            (String::new(), String::new())
        };
        let aspect_or_voice = row.text("aspect_or_voice").unwrap_or("auxiliary");
        auxiliaries.push(AuxEntry {
            id,
            lemma,
            sub_class,
            irregular: irreg,
            complement,
            aspect_or_voice,
            allowed_following,
            avp_surface,
            infinitive_surface,
        });
    }

    VerbIndex {
        defective,
        png,
        paradigms,
        irregulars,
        irreg_past,
        irreg_present,
        irreg_future,
        irreg_future_neut,
        irreg_infinitive,
        irreg_avp,
        irreg_neg_stem,
        irreg_imp_pl,
        irreg_neut_past_3sg,
        irreg_optative_or_noun,
        auxiliaries,
        constructions,
        present_kiry_form,
        present_kinru_form,
    }
}

/// The `க` optative and the `தல்` verbal noun of an irregular verb, paired with the suffix.
fn irregular_optative_and_noun(
    entry: &IrregularEntry,
    present_kiry_form: &str,
) -> Vec<(String, &'static str)> {
    const KA: &str = "\u{0B95}";
    const TAL: &str = "\u{0BA4}\u{0BB2}\u{0BCD}";
    let base = entry
        .present_stem
        .strip_suffix(present_kiry_form)
        .filter(|base| !base.is_empty());
    let mut out: Vec<_> = base
        .map(|base| (format!("{base}{KA}"), KA))
        .into_iter()
        .collect();
    out.extend(match entry.lemma {
        "\u{0BA8}\u{0BBF}\u{0BB2}\u{0BCD}" => {
            vec![(
                "\u{0BA8}\u{0BBF}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BB2}\u{0BCD}".to_owned(),
                TAL,
            )]
        }
        "\u{0B9A}\u{0BCA}\u{0BB2}\u{0BCD}" => {
            vec![(format!("{}\u{0BB2}\u{0BC1}{TAL}", entry.lemma), TAL)]
        }
        "\u{0B95}\u{0BBE}\u{0BA3}\u{0BCD}" => {
            vec![(format!("\u{0B95}\u{0BBE}\u{0BA3}\u{0BC1}{TAL}"), TAL)]
        }
        lemma => {
            let mut nouns = vec![(format!("{lemma}{TAL}"), TAL)];
            nouns.extend(
                base.filter(|base| *base != lemma)
                    .map(|base| (format!("{base}{TAL}"), TAL)),
            );
            nouns
        }
    });
    out
}

fn derive_kinru_from_neut_pl(neut_pl: &'static str) -> Option<&'static str> {
    if neut_pl.contains("\u{0B95}\u{0BBF}\u{0BA9}\u{0BCD}\u{0BB1}") {
        Some("\u{0B95}\u{0BBF}\u{0BA9}\u{0BCD}\u{0BB1}\u{0BC1}")
    } else {
        None
    }
}

fn build_construction_set() -> ConstructionSet {
    let mut set = ConstructionSet::default();
    for row in tables::CONSTRUCTION_RULE {
        let Some(construction) = row.text("construction") else {
            continue;
        };
        let subtype = row.text("subtype").unwrap_or("");
        match (construction, subtype) {
            ("periphrastic_negative_villai", _) => set.has_villai = true,
            ("periphrastic_negative_maattu", _) => {
                set.has_maattu = true;
                if row.texts("suffix_forms").any(|s| {
                    s == "\u{0BAE}\u{0BBE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BBE}\u{0BA4}\u{0BC1}"
                }) {
                    set.has_maattu_neuter_aatu = true;
                }
            }
            ("modal_aaku", _) => set.has_modal_laam = true,
            ("optative", _)
                if row
                    .texts("suffix_forms")
                    .any(|s| s == "\u{0B85}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}\u{0BAE}\u{0BCD}") =>
            {
                set.has_optative_attum = true;
            }
            ("neuter_negative_aatu", _) => set.neuter_neg_aatu.extend(row.texts("suffix_forms")),
            ("non_finite", "conditional") => set.has_conditional_aal = true,
            ("non_finite", "negative_conditional") => {
                set.neg_conditional.extend(row.texts("suffix_forms"))
            }
            ("non_finite", "neg_vinaiyecham") => {
                set.neg_vinaiyecham.extend(row.texts("suffix_forms"))
            }
            ("non_finite", "neg_peyarecham") => {
                set.neg_peyarecham.extend(row.texts("suffix_forms"))
            }
            ("non_finite", "verbal_noun") => {
                set.verbal_noun_forms.extend(row.texts("suffix_forms"))
            }
            ("imperative", "affirmative_imperative") => {
                for form in row.texts("suffix_forms") {
                    if !form.is_empty() {
                        set.imp_pl_forms.push(form);
                    }
                }
            }
            ("imperative", "negative_imperative") => {
                set.neg_imperative.extend(row.texts("suffix_forms"))
            }
            _ => {}
        }
    }
    set
}

fn parse_irregular_entry(
    row: RuleRow,
    present_kiry: &'static str,
    present_kinru: &'static str,
) -> Option<IrregularEntry> {
    let lemma = row.text("lemma")?;
    let past_stem = row.text("past_stem")?;
    let present_stem = row.text("present_stem")?;
    let future_stem = row.text("future_stem")?;
    let infinitive = row.text("infinitive")?;
    let avp = row.text("avp")?;
    let neg_stem = row.text("neg_stem")?;
    let imperative_pl = row.text("imperative_pl")?;
    let neut_past_3sg = row.text("neut_past_3sg");

    let present_kintu_stem = if !present_kiry.is_empty() && !present_kinru.is_empty() {
        present_stem
            .strip_suffix(present_kiry)
            .map(|prefix| format!("{prefix}{present_kinru}"))
            .unwrap_or_default()
    } else {
        String::new()
    };

    let future_neut_um = derive_irregular_future_neut(present_stem, future_stem, infinitive);
    let avp_suffix = detect_avp_suffix(avp);
    let imp_pl_suffix = detect_imp_pl_suffix(imperative_pl);

    Some(IrregularEntry {
        lemma,
        past_stem,
        present_stem,
        present_kintu_stem,
        future_stem,
        future_neut_um,
        infinitive,
        avp,
        avp_suffix,
        neg_stem,
        imperative_pl,
        imp_pl_suffix,
        neut_past_3sg,
    })
}

fn derive_irregular_future_neut(present_stem: &str, future_stem: &str, infinitive: &str) -> String {
    let has_ru_present = present_stem.contains("\u{0BB0}\u{0BC1}\u{0B95}\u{0BBF}\u{0BB1}");
    if has_ru_present {
        if let Some(base) = future_stem.strip_suffix("\u{0BB5}\u{0BCD}") {
            if fast_last_unit_nfc(base).and_then(fast_unit_vowel_nfc) == Some("\u{0B89}") {
                return format!("{base}\u{0BAE}\u{0BCD}");
            }
        }
    }
    if let Some(stem) = fast_strip_suffix_nfc(infinitive, "\u{0B85}") {
        let stem = stem.as_ref();
        let mut it = FastLetters::new(stem);
        let thanik = match (it.next(), it.next(), it.next()) {
            (Some(u0), Some(u1), None) => fast_is_thanikkuril_otru_pair(u0, u1),
            _ => false,
        };
        if thanik {
            if let Some(last) = fast_last_unit_nfc(stem) {
                if let Some(u_unit) = fast_compose_uyirmei_nfc(last, "\u{0B89}") {
                    return format!("{stem}{u_unit}\u{0BAE}\u{0BCD}");
                }
            }
        }
        if let Some(last) = fast_last_unit_nfc(stem) {
            if fast_is_mei_nfc(last) {
                if let Some(um_unit) = fast_compose_uyirmei_nfc(last, "\u{0B89}") {
                    return format!(
                        "{}{um_unit}\u{0BAE}\u{0BCD}",
                        &stem[..stem.len() - last.len()]
                    );
                }
            }
        }
    }
    String::new()
}

fn detect_avp_suffix(avp: &str) -> &'static str {
    const CANDIDATES: &[&str] = &[
        "\u{0BA4}\u{0BCD}\u{0BA4}\u{0BC1}", // த்து
        "\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}", // ந்து
        "\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}", // ற்று
        "\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}", // ட்டு
        "\u{0BA4}\u{0BC1}",                 // து
        "\u{0B9F}\u{0BC1}",                 // டு
        "\u{0BB1}\u{0BC1}",                 // று
        "\u{0B87}",                         // இ
        "\u{0BAF}\u{0BCD}",                 // ய்
    ];
    for &sfx in CANDIDATES {
        if super::strip_suffix(avp, sfx).is_some() {
            return sfx;
        }
    }
    ""
}

fn detect_imp_pl_suffix(imp_pl: &str) -> &'static str {
    if super::strip_suffix(imp_pl, "\u{0B89}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}").is_some() {
        "\u{0B89}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}"
    } else if super::strip_suffix(imp_pl, "\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}").is_some() {
        "\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}"
    } else {
        ""
    }
}

pub(crate) fn synthesize_regular_avp(lemma: &str, p: &ParadigmEntry) -> String {
    match p.sub_class {
        VerbSubClass::Class4 => {
            if let Some(last) = fast_last_unit_nfc(lemma) {
                if let Some((mei, _)) = fast_split_uyirmei_nfc(last) {
                    if let Some(gem_u) = fast_compose_uyirmei_nfc(mei, "\u{0B89}") {
                        return format!("{}{mei}{gem_u}", &lemma[..lemma.len() - last.len()],);
                    }
                }
            }
            String::new()
        }
        VerbSubClass::Class1c => replace_trailing_unit(
            lemma,
            "\u{0BB3}\u{0BCD}",
            "\u{0BA3}\u{0BCD}\u{0B9F}\u{0BC1}",
        )
        .unwrap_or_default(),
        VerbSubClass::Class1b => replace_trailing_unit(
            lemma,
            "\u{0BB2}\u{0BCD}",
            "\u{0BA9}\u{0BCD}\u{0BB1}\u{0BC1}",
        )
        .unwrap_or_default(),
        VerbSubClass::Class5c => replace_trailing_unit(
            lemma,
            "\u{0BB3}\u{0BCD}",
            "\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}",
        )
        .unwrap_or_default(),
        VerbSubClass::Class5b => replace_trailing_unit(
            lemma,
            "\u{0BB2}\u{0BCD}",
            "\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}",
        )
        .unwrap_or_default(),
        VerbSubClass::Class3 => {
            if let Some(last) = fast_last_unit_nfc(lemma) {
                if let Some((mei, uyir)) = fast_split_uyirmei_nfc(last) {
                    if uyir == "\u{0B89}" {
                        if let Some(i_unit) = fast_compose_uyirmei_nfc(mei, "\u{0B87}") {
                            return format!("{}{i_unit}", &lemma[..lemma.len() - last.len()]);
                        }
                    }
                } else if fast_is_mei_nfc(last) {
                    if let Some(i_unit) = fast_compose_uyirmei_nfc(last, "\u{0B87}") {
                        return format!("{}{i_unit}", &lemma[..lemma.len() - last.len()]);
                    }
                }
            }
            String::new()
        }
        _ => format!("{lemma}{}", p.avp_suffix),
    }
}

pub(crate) fn synthesize_regular_infinitive(lemma: &str, p: &ParadigmEntry) -> String {
    match p.sub_class {
        VerbSubClass::Class5c => {
            replace_trailing_unit(lemma, "\u{0BB3}\u{0BCD}", "\u{0B9F}\u{0BCD}\u{0B95}")
                .unwrap_or_default()
        }
        VerbSubClass::Class5b => {
            replace_trailing_unit(lemma, "\u{0BB2}\u{0BCD}", "\u{0BB1}\u{0BCD}\u{0B95}")
                .unwrap_or_default()
        }
        VerbSubClass::Class6 | VerbSubClass::Class7 => format!("{lemma}{}", p.infinitive_suffix),
        _ => {
            let is_thanik = {
                let mut it = FastLetters::new(lemma);
                match (it.next(), it.next(), it.next()) {
                    (Some(u0), Some(u1), None) => fast_is_thanikkuril_otru_pair(u0, u1),
                    _ => false,
                }
            };
            if is_thanik {
                if let Some(last) = fast_last_unit_nfc(lemma) {
                    if let Some(a_unit) = fast_compose_uyirmei_nfc(last, "\u{0B85}") {
                        return format!("{lemma}{a_unit}");
                    }
                }
            }
            if let Some(last) = fast_last_unit_nfc(lemma) {
                if let Some((mei, uyir)) = fast_split_uyirmei_nfc(last) {
                    if uyir == "\u{0B89}" {
                        if let Some(a_unit) = fast_compose_uyirmei_nfc(mei, "\u{0B85}") {
                            return format!("{}{a_unit}", &lemma[..lemma.len() - last.len()]);
                        }
                    }
                } else if fast_is_mei_nfc(last) {
                    if let Some(a_unit) = fast_compose_uyirmei_nfc(last, "\u{0B85}") {
                        return format!("{}{a_unit}", &lemma[..lemma.len() - last.len()]);
                    }
                }
            }
            format!("{lemma}\u{0BAF}")
        }
    }
}

#[derive(Debug, Clone)]
struct OuterCandidate {
    stem: String,
    exact_irregular_lemma: Option<&'static str>,
    required_class: Option<VerbSubClass>,
    /// Populated when the outermost verbal tail already peeled an irregular auxiliary
    /// (`வா`, `போ`, `ஆகு`): `(aux_id, aux_lemma, aux_complement)`.
    pre_peeled_aux: Option<(&'static str, &'static str, ComplementKind)>,
    suffixes: Vec<&'static str>,
    specificity: u8,
    allow_rule_inferred: bool,
}

#[allow(dead_code)]
pub(super) fn readings(
    surface: &str,
    host: Option<CliticHost>,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
) -> Vec<VerbReading> {
    let Some(mask) = VerbHostMask::from_host(host) else {
        return Vec::new();
    };
    let mut cache: BTreeMap<String, VerbClassResolution> = BTreeMap::new();
    let mut search_budget = SearchBudget::new(crate::MAX_CHART_STATES, MAX_INVERSE_PROPOSALS);
    readings_inner(
        surface,
        mask,
        host == Some(CliticHost::VerbFinite),
        lexicon,
        budget,
        &mut cache,
        &mut search_budget,
    )
}

pub(super) fn readings_for_host_mask(
    surface: &str,
    clitic_mask: CliticHostMask,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
    search_budget: &mut SearchBudget,
) -> Vec<VerbReading> {
    let mask = VerbHostMask::from_clitic_mask(clitic_mask);
    if !mask.finite && !mask.conditional && !mask.nonfinite {
        return Vec::new();
    }
    readings_inner(
        surface,
        mask,
        mask.finite,
        lexicon,
        budget,
        cache,
        search_budget,
    )
}

fn readings_inner(
    surface: &str,
    mask: VerbHostMask,
    allow_bare_imperative: bool,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
    search_budget: &mut SearchBudget,
) -> Vec<VerbReading> {
    if surface.is_empty()
        || surface.len() > MAX_MORPH_INPUT_BYTES
        || fast_contains_joiner(surface)
        || surface.chars().any(char::is_whitespace)
        || !fast_is_tamil_token_nfc(surface)
    {
        return Vec::new();
    }

    let index = verb_index();
    let mut results: Vec<VerbReading> = Vec::new();
    let mut has_finite_reading = false;

    // 1. Defective literary verbs (`DEFECTIVE_VERB`).
    if let Some(entries) = index.defective.get(surface) {
        for entry in entries {
            if (mask.finite && entry.finite) || (mask.nonfinite && entry.nonfinite) {
                if mask.finite && entry.finite {
                    has_finite_reading = true;
                }
                let res = cached_resolve(entry.lemma, lexicon, budget, cache);
                let source = if res.lexicon_attested {
                    StemSource::LexiconVerified
                } else {
                    StemSource::CuratedVerbTable
                };
                push_reading(
                    &mut results,
                    VerbReading {
                        lemma: entry.lemma.to_owned(),
                        source,
                        suffixes: Vec::new(),
                        specificity: SPEC_DEFECTIVE,
                    },
                );
            }
        }
    }

    // Do not strip protected roots (except bare 2sg imperative under explicit VerbFinite host).
    if let Some(protected) = tables::protected_root(surface) {
        if allow_bare_imperative && protected.text("pos") == Some("verb") {
            let res = cached_resolve(surface, lexicon, budget, cache);
            if res.lexicon_attested || matches!(res.stem_source, StemSource::CuratedVerbTable) {
                push_reading(
                    &mut results,
                    VerbReading {
                        lemma: surface.to_owned(),
                        source: res.stem_source,
                        suffixes: Vec::new(),
                        specificity: SPEC_BARE,
                    },
                );
            }
        }
        return results;
    }

    // 2. Collect bounded outer verbal candidates (finite, negative, modal, conditional, nonfinite).
    let mut outer_candidates = Vec::new();
    collect_outer_candidates(surface, mask, index, &mut outer_candidates);

    let mut proposals = 0usize;
    for cand in outer_candidates {
        if proposals >= MAX_INVERSE_PROPOSALS {
            search_budget.mark_truncated();
            break;
        }
        proposals += 1;

        if let Some(irreg_lemma) = cand.exact_irregular_lemma {
            let res = cached_resolve(irreg_lemma, lexicon, budget, cache);
            let source = if res.lexicon_attested {
                StemSource::LexiconVerified
            } else {
                StemSource::CuratedVerbTable
            };
            push_reading(
                &mut results,
                VerbReading {
                    lemma: irreg_lemma.to_owned(),
                    source,
                    suffixes: cand.suffixes.clone(),
                    specificity: cand.specificity,
                },
            );
            has_finite_reading |= mask.finite;
            continue;
        }

        // Direct 0-auxiliary main-verb verification.
        if cand.pre_peeled_aux.is_none() {
            if let Some(req_class) = cand.required_class {
                if let Some(reading) = verify_regular_candidate(
                    &cand.stem,
                    req_class,
                    &cand.suffixes,
                    cand.specificity,
                    cand.allow_rule_inferred,
                    lexicon,
                    budget,
                    cache,
                ) {
                    push_reading(&mut results, reading);
                    has_finite_reading |= mask.finite;
                }
            }
        }

        // Auxiliary chain peeling (1 or 2 licensed auxiliary links).
        let before_aux = results.len();
        peel_auxiliary_chains(
            &cand,
            index,
            lexicon,
            budget,
            cache,
            &mut proposals,
            search_budget,
            &mut results,
        );
        if results.len() > before_aux {
            has_finite_reading |= mask.finite;
        }
    }

    // 3. Bare 2sg imperative under explicit `VerbFinite` host (e.g. after clitic peeling).
    if allow_bare_imperative
        && (!has_finite_reading || results.is_empty())
        && is_valid_verb_lemma(surface)
    {
        let res = cached_resolve(surface, lexicon, budget, cache);
        if res.lexicon_attested || tables::curated_verbs(surface).next().is_some() {
            push_reading(
                &mut results,
                VerbReading {
                    lemma: surface.to_owned(),
                    source: res.stem_source,
                    suffixes: Vec::new(),
                    specificity: SPEC_BARE,
                },
            );
        }
    }

    results
}

fn push_reading(out: &mut Vec<VerbReading>, reading: VerbReading) {
    if let Some(existing) = out
        .iter_mut()
        .find(|item| item.lemma == reading.lemma && item.suffixes == reading.suffixes)
    {
        if (reading.source, std::cmp::Reverse(reading.specificity))
            < (existing.source, std::cmp::Reverse(existing.specificity))
        {
            *existing = reading;
        }
    } else {
        out.push(reading);
    }
}

pub(crate) fn cached_resolve(
    lemma: &str,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
) -> VerbClassResolution {
    if let Some(existing) = cache.get(lemma) {
        return existing.clone();
    }
    let resolved = resolve_verb_classes(lemma, lexicon, budget);
    cache.insert(lemma.to_owned(), resolved.clone());
    resolved
}

fn collect_outer_candidates(
    surface: &str,
    mask: VerbHostMask,
    index: &VerbIndex,
    out: &mut Vec<OuterCandidate>,
) {
    if mask.finite {
        collect_finite_outer(surface, index, out);
        collect_periphrastic_negative_outer(surface, index, out);
        collect_modal_optative_imperative_outer(surface, index, out);
    }
    if mask.conditional {
        collect_conditional_outer(surface, index, out);
    }
    if mask.nonfinite {
        collect_nonfinite_outer(surface, index, out);
    }
    if mask.finite || mask.nonfinite {
        collect_future_neut_um_candidates(surface, index, SPEC_FUTURE_NEUT_UM, out);
    }
}

fn collect_finite_outer(surface: &str, index: &VerbIndex, out: &mut Vec<OuterCandidate>) {
    if let Some(lemmas) = index.irreg_neut_past_3sg.get(surface) {
        for &lemma in lemmas {
            out.push(OuterCandidate {
                stem: String::new(),
                exact_irregular_lemma: Some(lemma),
                required_class: None,
                pre_peeled_aux: None,
                suffixes: vec!["\u{0B87}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}"],
                specificity: SPEC_ANALYSIS_ONLY,
                allow_rule_inferred: false,
            });
        }
    }

    for png in &index.png {
        if png.form == "\u{0B89}\u{0BAE}\u{0BCD}" {
            continue;
        }
        let Some(spec) = png.spec else {
            continue;
        };
        if png.form == "\u{0B87}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}" {
            if let Some(pre) = spec.strip(surface) {
                for lemma in restore_u_candidates(pre.as_ref()) {
                    out.push(OuterCandidate {
                        stem: lemma,
                        exact_irregular_lemma: None,
                        required_class: Some(VerbSubClass::Class3),
                        pre_peeled_aux: None,
                        suffixes: vec![png.form],
                        specificity: SPEC_ANALYSIS_ONLY,
                        allow_rule_inferred: false,
                    });
                }
            }
            continue;
        }

        let Some(tense_stem) = spec.strip(surface) else {
            continue;
        };
        let tense_stem = tense_stem.as_ref();
        let allow_rule = !png.analysis_only;
        let base_spec = if png.analysis_only {
            SPEC_ANALYSIS_ONLY
        } else {
            SPEC_FINITE_OR_MODAL
        };

        if png.present {
            collect_present_candidates(tense_stem, png.form, index, base_spec, allow_rule, out);
        }
        if png.past {
            collect_past_candidates(
                tense_stem,
                png.form,
                index,
                if png.analysis_only {
                    SPEC_ANALYSIS_ONLY
                } else {
                    SPEC_IRREGULAR
                },
                base_spec,
                allow_rule,
                out,
            );
        }
        if png.future {
            collect_future_candidates(tense_stem, png.form, index, base_spec, allow_rule, out);
        }
    }
}

fn collect_periphrastic_negative_outer(
    surface: &str,
    index: &VerbIndex,
    out: &mut Vec<OuterCandidate>,
) {
    if index.constructions.has_villai {
        const VILLAI: &str = "\u{0BB5}\u{0BBF}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BC8}";
        if let Some(inf_surface) = fast_strip_suffix_nfc(surface, VILLAI) {
            collect_from_infinitive(
                inf_surface.as_ref(),
                &[VILLAI],
                index,
                SPEC_FINITE_OR_MODAL,
                true,
                out,
            );
        }
    }

    if index.constructions.has_maattu {
        const MAATTU: &str = "\u{0BAE}\u{0BBE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}";
        const AATU: &str = "\u{0B86}\u{0BA4}\u{0BC1}";
        let maattu_pngs = index
            .png
            .iter()
            .filter(|png| png.negative && !png.analysis_only)
            .map(|png| png.form)
            .chain(index.constructions.has_maattu_neuter_aatu.then_some(AATU));
        for png_form in maattu_pngs {
            let Some(pre_png) = fast_strip_suffix_nfc(surface, png_form) else {
                continue;
            };
            let Some(restored) = restore_trailing_u(pre_png.as_ref()) else {
                continue;
            };
            if let Some(inf_surface) = fast_strip_suffix_nfc(&restored, MAATTU) {
                collect_from_infinitive(
                    inf_surface.as_ref(),
                    &[png_form, MAATTU],
                    index,
                    SPEC_FINITE_OR_MODAL,
                    true,
                    out,
                );
            }
        }
    }

    for &sfx in &index.constructions.neuter_neg_aatu {
        collect_neg_stem_suffix(surface, sfx, index, SPEC_FINITE_OR_MODAL, true, out);
    }
}

fn collect_modal_optative_imperative_outer(
    surface: &str,
    index: &VerbIndex,
    out: &mut Vec<OuterCandidate>,
) {
    if index.constructions.has_modal_laam {
        const LAAM: &str = "\u{0BB2}\u{0BBE}\u{0BAE}\u{0BCD}";
        if let Some(inf_surface) = fast_strip_suffix_nfc(surface, LAAM) {
            let strong_inf = inf_surface.ends_with("\u{0B95}\u{0BCD}\u{0B95}");
            collect_from_infinitive(
                inf_surface.as_ref(),
                &[LAAM],
                index,
                SPEC_FINITE_OR_MODAL,
                strong_inf,
                out,
            );
        }
    }

    if index.constructions.has_optative_attum {
        const ATTUM: &str = "\u{0B85}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}\u{0BAE}\u{0BCD}";
        if let Some(pre_attum) = fast_strip_suffix_nfc(surface, ATTUM) {
            // `-ம் + அட்டும்` is spelt like the clitic `மட்டும்`, so it proves no unknown verb.
            let allow_rule_inferred = !pre_attum.ends_with("\u{0BAE}\u{0BCD}");
            if let Some(inf_surface) = compose_trailing_vowel(pre_attum.as_ref(), "\u{0B85}") {
                collect_from_infinitive(
                    &inf_surface,
                    &[ATTUM],
                    index,
                    SPEC_FINITE_OR_MODAL,
                    allow_rule_inferred,
                    out,
                );
            }
        }
    }

    const KA: &str = "\u{0B95}";
    if let Some(pre_ka) = fast_strip_suffix_nfc(surface, KA) {
        let pre_ka = pre_ka.as_ref();
        for p in &index.paradigms {
            if !matches!(
                p.sub_class,
                VerbSubClass::Class5b
                    | VerbSubClass::Class5c
                    | VerbSubClass::Class6
                    | VerbSubClass::Class7
            ) {
                out.push(OuterCandidate {
                    stem: pre_ka.to_owned(),
                    exact_irregular_lemma: None,
                    required_class: Some(p.sub_class),
                    pre_peeled_aux: None,
                    suffixes: vec![KA],
                    specificity: SPEC_WEAK_OPTATIVE,
                    allow_rule_inferred: false,
                });
            }
        }
    }

    if let Some(entries) = index.irreg_optative_or_noun.get(surface) {
        for &(lemma, sfx) in entries {
            out.push(OuterCandidate {
                stem: String::new(),
                exact_irregular_lemma: Some(lemma),
                required_class: None,
                pre_peeled_aux: None,
                suffixes: vec![sfx],
                specificity: SPEC_IRREGULAR,
                allow_rule_inferred: false,
            });
        }
    }

    if let Some(entries) = index.irreg_imp_pl.get(surface) {
        for &(lemma, sfx) in entries {
            out.push(OuterCandidate {
                stem: String::new(),
                exact_irregular_lemma: Some(lemma),
                required_class: None,
                pre_peeled_aux: None,
                suffixes: if sfx.is_empty() { vec![] } else { vec![sfx] },
                specificity: SPEC_IRREGULAR,
                allow_rule_inferred: false,
            });
        }
    }
    for aux in &index.auxiliaries {
        if let Some(ref ir) = aux.irregular {
            if let Some(before) = fast_strip_suffix_nfc(surface, ir.imperative_pl) {
                let mut sfx = Vec::new();
                if !ir.imp_pl_suffix.is_empty() {
                    sfx.push(ir.imp_pl_suffix);
                }
                sfx.push(aux.lemma);
                out.push(OuterCandidate {
                    stem: before.into_owned(),
                    exact_irregular_lemma: None,
                    required_class: None,
                    pre_peeled_aux: Some((aux.id, aux.lemma, aux.complement)),
                    suffixes: sfx,
                    specificity: SPEC_AUX_1,
                    allow_rule_inferred: true,
                });
            }
        }
    }
    for &sfx in &index.constructions.imp_pl_forms {
        if let Some(pre) = fast_strip_suffix_nfc(surface, sfx) {
            let candidates = if sfx == "\u{0B89}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}" {
                invert_vowel_boundary_stems(pre.as_ref())
            } else {
                vec![pre.into_owned()]
            };
            for lemma in candidates {
                for p in &index.paradigms {
                    out.push(OuterCandidate {
                        stem: lemma.clone(),
                        exact_irregular_lemma: None,
                        required_class: Some(p.sub_class),
                        pre_peeled_aux: None,
                        suffixes: vec![sfx],
                        specificity: SPEC_NONFINITE,
                        allow_rule_inferred: true,
                    });
                }
            }
        }
    }

    for &sfx in &index.constructions.neg_imperative {
        collect_neg_stem_suffix(surface, sfx, index, SPEC_FINITE_OR_MODAL, true, out);
    }
}

fn collect_conditional_outer(surface: &str, index: &VerbIndex, out: &mut Vec<OuterCandidate>) {
    if index.constructions.has_conditional_aal {
        const AAL: &str = "\u{0B86}\u{0BB2}\u{0BCD}";
        if let Some(past_stem) = fast_strip_suffix_nfc(surface, AAL) {
            let first = out.len();
            collect_past_candidates(
                past_stem.as_ref(),
                AAL,
                index,
                SPEC_IRREGULAR,
                SPEC_FINITE_OR_MODAL,
                true,
                out,
            );
            for candidate in &mut out[first..] {
                if candidate.required_class.is_some_and(is_stop_mutating_class) {
                    candidate.allow_rule_inferred = false;
                }
            }
        }
    }

    for &sfx in &index.constructions.neg_conditional {
        collect_neg_stem_suffix(surface, sfx, index, SPEC_FINITE_OR_MODAL, true, out);
    }
}

fn collect_nonfinite_outer(surface: &str, index: &VerbIndex, out: &mut Vec<OuterCandidate>) {
    for &sfx in &index.constructions.neg_vinaiyecham {
        collect_neg_stem_suffix(surface, sfx, index, SPEC_NONFINITE, true, out);
    }

    for &sfx in &index.constructions.neg_peyarecham {
        collect_neg_stem_suffix(surface, sfx, index, SPEC_NONFINITE, true, out);
    }

    collect_from_infinitive(surface, &[], index, SPEC_NONFINITE, false, out);

    collect_avp_candidates(surface, index, SPEC_NONFINITE, false, out);

    const A: &str = "\u{0B85}";
    if let Some(tense_stem) = fast_strip_suffix_nfc(surface, A) {
        let tense_stem = tense_stem.as_ref();
        collect_present_candidates(tense_stem, A, index, SPEC_NONFINITE, true, out);
        collect_past_candidates(
            tense_stem,
            A,
            index,
            SPEC_IRREGULAR,
            SPEC_NONFINITE,
            false,
            out,
        );
    }

    for &sfx in &index.constructions.verbal_noun_forms {
        let strong_vn = sfx == "\u{0BA4}\u{0BCD}\u{0BA4}\u{0BB2}\u{0BCD}"
            || sfx == "\u{0B95}\u{0BCD}\u{0B95}\u{0BC8}";
        if let Some(pre) = fast_strip_suffix_nfc(surface, sfx) {
            let pre = pre.as_ref();
            if strong_vn {
                for p in &index.paradigms {
                    if p.strong
                        && (p.verbal_noun_suffix == sfx || sfx.ends_with("\u{0B95}\u{0BC8}"))
                    {
                        out.push(OuterCandidate {
                            stem: pre.to_owned(),
                            exact_irregular_lemma: None,
                            required_class: Some(p.sub_class),
                            pre_peeled_aux: None,
                            suffixes: vec![sfx],
                            specificity: SPEC_NONFINITE,
                            // Many nouns end in `-க்கை` (`கோரிக்கை`, `வாழ்க்கை`).
                            allow_rule_inferred: !sfx.ends_with('\u{0BC8}'),
                        });
                    }
                }
            } else if sfx == "\u{0BA4}\u{0BB2}\u{0BCD}" {
                for (lemma, sub) in invert_tal_verbal_noun(pre, index) {
                    out.push(OuterCandidate {
                        stem: lemma,
                        exact_irregular_lemma: None,
                        required_class: Some(sub),
                        pre_peeled_aux: None,
                        suffixes: vec![sfx],
                        specificity: SPEC_NONFINITE,
                        allow_rule_inferred: false,
                    });
                }
            } else if sfx == "\u{0B95}\u{0BC8}" {
                for p in &index.paradigms {
                    if !p.strong {
                        out.push(OuterCandidate {
                            stem: pre.to_owned(),
                            exact_irregular_lemma: None,
                            required_class: Some(p.sub_class),
                            pre_peeled_aux: None,
                            suffixes: vec![sfx],
                            specificity: SPEC_NONFINITE,
                            allow_rule_inferred: false,
                        });
                    }
                }
            } else if sfx == "\u{0B85}\u{0BB2}\u{0BCD}" {
                for lemma in invert_vowel_boundary_stems(pre) {
                    for p in &index.paradigms {
                        out.push(OuterCandidate {
                            stem: lemma.clone(),
                            exact_irregular_lemma: None,
                            required_class: Some(p.sub_class),
                            pre_peeled_aux: None,
                            suffixes: vec![sfx],
                            specificity: SPEC_NONFINITE,
                            allow_rule_inferred: false,
                        });
                    }
                }
            }
        }
    }
}

fn collect_present_candidates(
    tense_stem: &str,
    outer_sfx: &'static str,
    index: &VerbIndex,
    specificity: u8,
    allow_rule_inferred: bool,
    out: &mut Vec<OuterCandidate>,
) {
    let Some(restored) = restore_trailing_u(tense_stem) else {
        return;
    };

    if let Some(entries) = index.irreg_present.get(&restored) {
        for &(lemma, idainilai) in entries {
            out.push(OuterCandidate {
                stem: String::new(),
                exact_irregular_lemma: Some(lemma),
                required_class: None,
                pre_peeled_aux: None,
                suffixes: if idainilai.is_empty() {
                    vec![outer_sfx]
                } else {
                    vec![outer_sfx, idainilai]
                },
                specificity: specificity.max(SPEC_IRREGULAR),
                allow_rule_inferred: false,
            });
        }
    }

    for aux in &index.auxiliaries {
        if let Some(ref ir) = aux.irregular {
            for (pres, idainilai) in [
                (ir.present_stem, index.present_kiry_form),
                (ir.present_kintu_stem.as_str(), index.present_kinru_form),
            ] {
                if pres.is_empty() {
                    continue;
                }
                if let Some(before) = fast_strip_suffix_nfc(&restored, pres) {
                    let mut sfx = vec![outer_sfx];
                    if !idainilai.is_empty() {
                        sfx.push(idainilai);
                    }
                    sfx.push(aux.lemma);
                    out.push(OuterCandidate {
                        stem: before.into_owned(),
                        exact_irregular_lemma: None,
                        required_class: None,
                        pre_peeled_aux: Some((aux.id, aux.lemma, aux.complement)),
                        suffixes: sfx,
                        specificity: SPEC_AUX_1,
                        allow_rule_inferred: true,
                    });
                }
            }
        }
    }

    for idainilai in [index.present_kiry_form, index.present_kinru_form] {
        if idainilai.is_empty() {
            continue;
        }
        let Some(pre_present) = fast_strip_suffix_nfc(&restored, idainilai) else {
            continue;
        };
        let pre_present = pre_present.as_ref();
        for p in &index.paradigms {
            if !p.present_sandhi.is_empty() {
                if let Some(lemma) = pre_present.strip_suffix(p.present_sandhi) {
                    if !lemma.is_empty() {
                        out.push(OuterCandidate {
                            stem: lemma.to_owned(),
                            exact_irregular_lemma: None,
                            required_class: Some(p.sub_class),
                            pre_peeled_aux: None,
                            suffixes: vec![outer_sfx, idainilai],
                            specificity,
                            allow_rule_inferred,
                        });
                    }
                }
            } else {
                for lemma in invert_before_k_suffix(pre_present, p.sub_class) {
                    out.push(OuterCandidate {
                        stem: lemma,
                        exact_irregular_lemma: None,
                        required_class: Some(p.sub_class),
                        pre_peeled_aux: None,
                        suffixes: vec![outer_sfx, idainilai],
                        specificity,
                        allow_rule_inferred,
                    });
                }
            }
        }
    }
}

fn collect_past_candidates(
    tense_stem: &str,
    outer_sfx: &'static str,
    index: &VerbIndex,
    irreg_spec: u8,
    reg_spec: u8,
    allow_rule_inferred: bool,
    out: &mut Vec<OuterCandidate>,
) {
    if let Some(lemmas) = index.irreg_past.get(tense_stem) {
        for &lemma in lemmas {
            out.push(OuterCandidate {
                stem: String::new(),
                exact_irregular_lemma: Some(lemma),
                required_class: None,
                pre_peeled_aux: None,
                suffixes: vec![outer_sfx],
                specificity: irreg_spec,
                allow_rule_inferred: false,
            });
        }
    }

    for aux in &index.auxiliaries {
        if let Some(ref ir) = aux.irregular {
            if let Some(before) = fast_strip_suffix_nfc(tense_stem, ir.past_stem) {
                out.push(OuterCandidate {
                    stem: before.into_owned(),
                    exact_irregular_lemma: None,
                    required_class: None,
                    pre_peeled_aux: Some((aux.id, aux.lemma, aux.complement)),
                    suffixes: vec![outer_sfx, aux.lemma],
                    specificity: SPEC_AUX_1,
                    allow_rule_inferred: true,
                });
            }
        }
    }

    for p in &index.paradigms {
        match p.past_idainilai {
            "geminate" => {
                if let Some(stem) = degeminate_class4_past_stem(tense_stem) {
                    out.push(OuterCandidate {
                        stem,
                        exact_irregular_lemma: None,
                        required_class: Some(p.sub_class),
                        pre_peeled_aux: None,
                        suffixes: vec![outer_sfx],
                        specificity: reg_spec,
                        allow_rule_inferred,
                    });
                }
            }
            "\u{0B87}\u{0BA9}\u{0BCD}" => {
                if let Some(pre_in) = fast_strip_suffix_nfc(tense_stem, p.past_idainilai) {
                    push_class3_past_candidates(
                        tense_stem,
                        pre_in.as_ref(),
                        p.sub_class,
                        outer_sfx,
                        p.past_idainilai,
                        reg_spec,
                        allow_rule_inferred,
                        out,
                    );
                }
                const IY: &str = "\u{0B87}\u{0BAF}\u{0BCD}";
                if is_class3_iy_outer_suffix(outer_sfx, reg_spec) {
                    if let Some(pre_iy) = fast_strip_suffix_nfc(tense_stem, IY) {
                        push_class3_past_candidates(
                            tense_stem,
                            pre_iy.as_ref(),
                            p.sub_class,
                            outer_sfx,
                            IY,
                            reg_spec,
                            allow_rule_inferred,
                            out,
                        );
                    }
                }
            }
            "\u{0BA4}\u{0BCD}" => {
                if let Some(pre_t) = fast_strip_suffix_nfc(tense_stem, p.past_idainilai) {
                    let pre_t_ref = pre_t.as_ref();
                    let lemma_opt = if p.past_sandhi.is_empty() {
                        Some(pre_t.into_owned())
                    } else {
                        pre_t_ref.strip_suffix(p.past_sandhi).map(str::to_owned)
                    };
                    if let Some(lemma) = lemma_opt.filter(|l| !l.is_empty()) {
                        out.push(OuterCandidate {
                            stem: lemma,
                            exact_irregular_lemma: None,
                            required_class: Some(p.sub_class),
                            pre_peeled_aux: None,
                            suffixes: vec![outer_sfx, p.past_idainilai],
                            specificity: reg_spec,
                            allow_rule_inferred,
                        });
                    }
                }
            }
            "\u{0B9F}\u{0BCD}" => {
                if let Some(pre_d) = fast_strip_suffix_nfc(tense_stem, p.past_idainilai) {
                    let pre_d_ref = pre_d.as_ref();
                    let lemma_opt = match p.sub_class {
                        VerbSubClass::Class5aNn => Some(pre_d.into_owned()),
                        VerbSubClass::Class1c => {
                            replace_trailing_unit(pre_d_ref, "\u{0BA3}\u{0BCD}", "\u{0BB3}\u{0BCD}")
                        }
                        VerbSubClass::Class5c => {
                            replace_trailing_unit(pre_d_ref, "\u{0B9F}\u{0BCD}", "\u{0BB3}\u{0BCD}")
                        }
                        _ => None,
                    };
                    if let Some(lemma) = lemma_opt.filter(|l| !l.is_empty()) {
                        out.push(OuterCandidate {
                            stem: lemma,
                            exact_irregular_lemma: None,
                            required_class: Some(p.sub_class),
                            pre_peeled_aux: None,
                            suffixes: vec![outer_sfx, p.past_idainilai],
                            specificity: reg_spec,
                            allow_rule_inferred,
                        });
                    }
                }
            }
            "\u{0BB1}\u{0BCD}" => {
                if let Some(pre_r) = fast_strip_suffix_nfc(tense_stem, p.past_idainilai) {
                    let pre_r_ref = pre_r.as_ref();
                    let lemma_opt = match p.sub_class {
                        VerbSubClass::Class5aN => Some(pre_r.into_owned()),
                        VerbSubClass::Class1b => {
                            replace_trailing_unit(pre_r_ref, "\u{0BA9}\u{0BCD}", "\u{0BB2}\u{0BCD}")
                        }
                        VerbSubClass::Class5b => {
                            replace_trailing_unit(pre_r_ref, "\u{0BB1}\u{0BCD}", "\u{0BB2}\u{0BCD}")
                        }
                        _ => None,
                    };
                    if let Some(lemma) = lemma_opt.filter(|l| !l.is_empty()) {
                        out.push(OuterCandidate {
                            stem: lemma,
                            exact_irregular_lemma: None,
                            required_class: Some(p.sub_class),
                            pre_peeled_aux: None,
                            suffixes: vec![outer_sfx, p.past_idainilai],
                            specificity: reg_spec,
                            allow_rule_inferred,
                        });
                    }
                }
            }
            _ => {}
        }
    }
}

fn collect_future_candidates(
    tense_stem: &str,
    outer_sfx: &'static str,
    index: &VerbIndex,
    specificity: u8,
    allow_rule_inferred: bool,
    out: &mut Vec<OuterCandidate>,
) {
    if let Some(lemmas) = index.irreg_future.get(tense_stem) {
        for &lemma in lemmas {
            out.push(OuterCandidate {
                stem: String::new(),
                exact_irregular_lemma: Some(lemma),
                required_class: None,
                pre_peeled_aux: None,
                suffixes: vec![outer_sfx],
                specificity: specificity.max(SPEC_IRREGULAR),
                allow_rule_inferred: false,
            });
        }
    }

    for aux in &index.auxiliaries {
        if let Some(ref ir) = aux.irregular {
            if let Some(before) = fast_strip_suffix_nfc(tense_stem, ir.future_stem) {
                out.push(OuterCandidate {
                    stem: before.into_owned(),
                    exact_irregular_lemma: None,
                    required_class: None,
                    pre_peeled_aux: Some((aux.id, aux.lemma, aux.complement)),
                    suffixes: vec![outer_sfx, aux.lemma],
                    specificity: SPEC_AUX_1,
                    allow_rule_inferred: true,
                });
            }
        }
    }

    for p in &index.paradigms {
        let Some(pre_id) = fast_strip_suffix_nfc(tense_stem, p.future_idainilai) else {
            continue;
        };
        let pre_id_ref = pre_id.as_ref();
        if !p.future_sandhi.is_empty() {
            if let Some(lemma) = pre_id_ref.strip_suffix(p.future_sandhi) {
                if !lemma.is_empty() {
                    out.push(OuterCandidate {
                        stem: lemma.to_owned(),
                        exact_irregular_lemma: None,
                        required_class: Some(p.sub_class),
                        pre_peeled_aux: None,
                        suffixes: vec![outer_sfx, p.future_idainilai],
                        specificity,
                        allow_rule_inferred,
                    });
                }
            }
        } else if p.future_idainilai == "\u{0BAA}\u{0BCD}" {
            for lemma in invert_before_k_suffix(pre_id_ref, p.sub_class) {
                out.push(OuterCandidate {
                    stem: lemma,
                    exact_irregular_lemma: None,
                    required_class: Some(p.sub_class),
                    pre_peeled_aux: None,
                    suffixes: vec![outer_sfx, p.future_idainilai],
                    specificity,
                    allow_rule_inferred,
                });
            }
        } else {
            out.push(OuterCandidate {
                stem: pre_id.into_owned(),
                exact_irregular_lemma: None,
                required_class: Some(p.sub_class),
                pre_peeled_aux: None,
                suffixes: vec![outer_sfx, p.future_idainilai],
                specificity,
                allow_rule_inferred,
            });
        }
    }
}

fn collect_future_neut_um_candidates(
    surface: &str,
    index: &VerbIndex,
    specificity: u8,
    out: &mut Vec<OuterCandidate>,
) {
    const UM: &str = "\u{0B89}\u{0BAE}\u{0BCD}";
    if let Some(lemmas) = index.irreg_future_neut.get(surface) {
        for &lemma in lemmas {
            out.push(OuterCandidate {
                stem: String::new(),
                exact_irregular_lemma: Some(lemma),
                required_class: None,
                pre_peeled_aux: None,
                suffixes: vec![UM],
                specificity: specificity.max(SPEC_IRREGULAR),
                allow_rule_inferred: false,
            });
        }
    }
    for aux in &index.auxiliaries {
        if let Some(ref ir) = aux.irregular {
            if !ir.future_neut_um.is_empty() {
                if let Some(before) = fast_strip_suffix_nfc(surface, &ir.future_neut_um) {
                    out.push(OuterCandidate {
                        stem: before.into_owned(),
                        exact_irregular_lemma: None,
                        required_class: None,
                        pre_peeled_aux: Some((aux.id, aux.lemma, aux.complement)),
                        suffixes: vec![UM, aux.lemma],
                        specificity: SPEC_AUX_1,
                        allow_rule_inferred: true,
                    });
                }
            }
        }
    }

    let Some(pre_um) = fast_strip_suffix_nfc(surface, UM) else {
        return;
    };
    let pre_um = pre_um.as_ref();
    if let Some(strong_base) = pre_um.strip_suffix("\u{0B95}\u{0BCD}\u{0B95}\u{0BCD}") {
        if !strong_base.is_empty() {
            for p in &index.paradigms {
                if p.strong {
                    out.push(OuterCandidate {
                        stem: strong_base.to_owned(),
                        exact_irregular_lemma: None,
                        required_class: Some(p.sub_class),
                        pre_peeled_aux: None,
                        suffixes: vec![UM],
                        specificity,
                        allow_rule_inferred: false,
                    });
                }
            }
        }
    }
    collect_stop_mutated_k_stem(pre_um, UM, index, specificity, out);
    for lemma in invert_vowel_boundary_stems(pre_um) {
        for p in &index.paradigms {
            if !p.strong && !is_stop_mutating_class(p.sub_class) {
                out.push(OuterCandidate {
                    stem: lemma.clone(),
                    exact_irregular_lemma: None,
                    required_class: Some(p.sub_class),
                    pre_peeled_aux: None,
                    suffixes: vec![UM],
                    specificity,
                    allow_rule_inferred: false,
                });
            }
        }
    }
}

/// Classes 5b and 5c mutate a final `ல்`/`ள்` to `ற்`/`ட்`, which leaves the past stem of
/// `கேள்` (`கேட்ட்`) identical in shape to the oblique of a noun such as `வீடு` (`வீட்ட்`).
/// A conditional in `-ஆல்` therefore needs lexical or curated evidence for the verb.
pub(crate) fn is_stop_mutating_class(sub: VerbSubClass) -> bool {
    matches!(sub, VerbSubClass::Class5b | VerbSubClass::Class5c)
}

/// Recover attested `கேள்`/`கல்` from the `கேட்க்`/`கற்க்` base of `கேட்கும்` and `கற்காமல்`.
fn collect_stop_mutated_k_stem(
    pre: &str,
    sfx: &'static str,
    index: &VerbIndex,
    specificity: u8,
    out: &mut Vec<OuterCandidate>,
) {
    let Some(base) = pre.strip_suffix("\u{0B95}\u{0BCD}") else {
        return;
    };
    for p in &index.paradigms {
        if !is_stop_mutating_class(p.sub_class) {
            continue;
        }
        for stem in invert_before_k_suffix(base, p.sub_class) {
            out.push(OuterCandidate {
                stem,
                exact_irregular_lemma: None,
                required_class: Some(p.sub_class),
                pre_peeled_aux: None,
                suffixes: vec![sfx],
                specificity,
                allow_rule_inferred: false,
            });
        }
    }
}

fn collect_neg_stem_suffix(
    surface: &str,
    sfx: &'static str,
    index: &VerbIndex,
    specificity: u8,
    allow_rule_inferred: bool,
    out: &mut Vec<OuterCandidate>,
) {
    if let Some(tail) = sfx.strip_prefix("\u{0B86}") {
        if let Some(neg_stem) = surface.strip_suffix(tail) {
            if let Some(lemmas) = index.irreg_neg_stem.get(neg_stem) {
                for &lemma in lemmas {
                    out.push(OuterCandidate {
                        stem: String::new(),
                        exact_irregular_lemma: Some(lemma),
                        required_class: None,
                        pre_peeled_aux: None,
                        suffixes: vec![sfx],
                        specificity: specificity.max(SPEC_IRREGULAR),
                        allow_rule_inferred: false,
                    });
                }
            }
            for aux in &index.auxiliaries {
                if let Some(ref ir) = aux.irregular {
                    if let Some(before) = fast_strip_suffix_nfc(neg_stem, ir.neg_stem) {
                        out.push(OuterCandidate {
                            stem: before.into_owned(),
                            exact_irregular_lemma: None,
                            required_class: None,
                            pre_peeled_aux: Some((aux.id, aux.lemma, aux.complement)),
                            suffixes: vec![sfx, aux.lemma],
                            specificity: SPEC_AUX_1,
                            allow_rule_inferred: true,
                        });
                    }
                }
            }
        }
    }

    let Some(pre) = fast_strip_suffix_nfc(surface, sfx) else {
        return;
    };
    let pre = pre.as_ref();
    let is_strong_sfx = sfx.starts_with("\u{0B95}\u{0BCD}\u{0B95}\u{0BBE}");
    if is_strong_sfx {
        for p in &index.paradigms {
            if p.strong {
                out.push(OuterCandidate {
                    stem: pre.to_owned(),
                    exact_irregular_lemma: None,
                    required_class: Some(p.sub_class),
                    pre_peeled_aux: None,
                    suffixes: vec![sfx],
                    specificity,
                    allow_rule_inferred,
                });
            }
        }
    } else {
        collect_stop_mutated_k_stem(pre, sfx, index, specificity, out);
        for lemma in invert_vowel_boundary_stems(pre) {
            for p in &index.paradigms {
                if !p.strong {
                    out.push(OuterCandidate {
                        stem: lemma.clone(),
                        exact_irregular_lemma: None,
                        required_class: Some(p.sub_class),
                        pre_peeled_aux: None,
                        suffixes: vec![sfx],
                        specificity,
                        allow_rule_inferred,
                    });
                }
            }
        }
    }
}

fn collect_from_infinitive(
    inf_surface: &str,
    outer_suffixes: &[&'static str],
    index: &VerbIndex,
    specificity: u8,
    allow_rule_inferred: bool,
    out: &mut Vec<OuterCandidate>,
) {
    if let Some(lemmas) = index.irreg_infinitive.get(inf_surface) {
        for &lemma in lemmas {
            out.push(OuterCandidate {
                stem: String::new(),
                exact_irregular_lemma: Some(lemma),
                required_class: None,
                pre_peeled_aux: None,
                suffixes: outer_suffixes.to_vec(),
                specificity: specificity.max(SPEC_IRREGULAR),
                allow_rule_inferred: false,
            });
        }
    }
    for aux in &index.auxiliaries {
        if let Some(ref ir) = aux.irregular {
            if let Some(before) = fast_strip_suffix_nfc(inf_surface, ir.infinitive) {
                let mut sfx = outer_suffixes.to_vec();
                sfx.push(aux.lemma);
                out.push(OuterCandidate {
                    stem: before.into_owned(),
                    exact_irregular_lemma: None,
                    required_class: None,
                    pre_peeled_aux: Some((aux.id, aux.lemma, aux.complement)),
                    suffixes: sfx,
                    specificity: SPEC_AUX_1,
                    allow_rule_inferred: true,
                });
            }
        }
    }

    const KKA: &str = "\u{0B95}\u{0BCD}\u{0B95}";
    if let Some(stem) = fast_strip_suffix_nfc(inf_surface, KKA) {
        let stem = stem.as_ref();
        let mut sfx = outer_suffixes.to_vec();
        sfx.push(KKA);
        for p in &index.paradigms {
            if p.infinitive_suffix == KKA {
                out.push(OuterCandidate {
                    stem: stem.to_owned(),
                    exact_irregular_lemma: None,
                    required_class: Some(p.sub_class),
                    pre_peeled_aux: None,
                    suffixes: sfx.clone(),
                    specificity,
                    allow_rule_inferred,
                });
            }
        }
    }

    const KA: &str = "\u{0B95}";
    if let Some(pre) = fast_strip_suffix_nfc(inf_surface, KA) {
        let pre = pre.as_ref();
        let mut sfx = outer_suffixes.to_vec();
        sfx.push(KA);
        for p in &index.paradigms {
            if p.infinitive_suffix == KA {
                for lemma in invert_before_k_suffix(pre, p.sub_class) {
                    out.push(OuterCandidate {
                        stem: lemma,
                        exact_irregular_lemma: None,
                        required_class: Some(p.sub_class),
                        pre_peeled_aux: None,
                        suffixes: sfx.clone(),
                        specificity,
                        allow_rule_inferred: false,
                    });
                }
            }
        }
    }

    const A: &str = "\u{0B85}";
    if let Some(pre) = fast_strip_suffix_nfc(inf_surface, A) {
        let mut sfx = outer_suffixes.to_vec();
        sfx.push(A);
        for lemma in invert_vowel_boundary_stems(pre.as_ref()) {
            for p in &index.paradigms {
                if p.infinitive_suffix == A {
                    out.push(OuterCandidate {
                        stem: lemma.clone(),
                        exact_irregular_lemma: None,
                        required_class: Some(p.sub_class),
                        pre_peeled_aux: None,
                        suffixes: sfx.clone(),
                        specificity,
                        allow_rule_inferred: allow_rule_inferred && !outer_suffixes.is_empty(),
                    });
                }
            }
        }
    }
}

fn collect_avp_candidates(
    avp_surface: &str,
    index: &VerbIndex,
    specificity: u8,
    allow_rule_inferred: bool,
    out: &mut Vec<OuterCandidate>,
) {
    if let Some(entries) = index.irreg_avp.get(avp_surface) {
        for &(lemma, avp_sfx) in entries {
            out.push(OuterCandidate {
                stem: String::new(),
                exact_irregular_lemma: Some(lemma),
                required_class: None,
                pre_peeled_aux: None,
                suffixes: if avp_sfx.is_empty() {
                    Vec::new()
                } else {
                    vec![avp_sfx]
                },
                specificity: specificity.max(SPEC_IRREGULAR),
                allow_rule_inferred: false,
            });
        }
    }
    for aux in &index.auxiliaries {
        if let Some(ref ir) = aux.irregular {
            if let Some(before) = fast_strip_suffix_nfc(avp_surface, ir.avp) {
                out.push(OuterCandidate {
                    stem: before.into_owned(),
                    exact_irregular_lemma: None,
                    required_class: None,
                    pre_peeled_aux: Some((aux.id, aux.lemma, aux.complement)),
                    suffixes: vec![aux.lemma],
                    specificity: SPEC_AUX_1,
                    allow_rule_inferred: true,
                });
            }
        }
    }

    for p in &index.paradigms {
        match p.sub_class {
            VerbSubClass::Class4 => {
                for (sfx, u_end) in [
                    ("\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}", "\u{0B95}\u{0BC1}"),
                    ("\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}", "\u{0B9F}\u{0BC1}"),
                    ("\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}", "\u{0BB1}\u{0BC1}"),
                ] {
                    if let Some(pre) = fast_strip_suffix_nfc(avp_surface, sfx) {
                        let stem = format!("{}{u_end}", pre.as_ref());
                        out.push(OuterCandidate {
                            stem,
                            exact_irregular_lemma: None,
                            required_class: Some(VerbSubClass::Class4),
                            pre_peeled_aux: None,
                            suffixes: vec![sfx],
                            specificity,
                            allow_rule_inferred,
                        });
                    }
                }
            }
            VerbSubClass::Class3 => {
                if let Some(pre) = fast_strip_suffix_nfc(avp_surface, p.avp_suffix) {
                    let pre = pre.as_ref();
                    if pre.ends_with("\u{0BB3}\u{0BCD}") {
                        out.push(OuterCandidate {
                            stem: pre.to_owned(),
                            exact_irregular_lemma: None,
                            required_class: Some(VerbSubClass::Class3),
                            pre_peeled_aux: None,
                            suffixes: vec![p.avp_suffix],
                            specificity,
                            allow_rule_inferred,
                        });
                    }
                    for lemma in restore_u_candidates(pre) {
                        out.push(OuterCandidate {
                            stem: lemma,
                            exact_irregular_lemma: None,
                            required_class: Some(VerbSubClass::Class3),
                            pre_peeled_aux: None,
                            suffixes: vec![p.avp_suffix],
                            specificity,
                            allow_rule_inferred,
                        });
                    }
                }
            }
            VerbSubClass::Class1c => {
                const NTU: &str = "\u{0BA3}\u{0BCD}\u{0B9F}\u{0BC1}";
                if let Some(pre) = fast_strip_suffix_nfc(avp_surface, NTU) {
                    out.push(OuterCandidate {
                        stem: format!("{}\u{0BB3}\u{0BCD}", pre.as_ref()),
                        exact_irregular_lemma: None,
                        required_class: Some(VerbSubClass::Class1c),
                        pre_peeled_aux: None,
                        suffixes: vec![p.avp_suffix],
                        specificity,
                        allow_rule_inferred,
                    });
                }
            }
            VerbSubClass::Class1b => {
                const NRU: &str = "\u{0BA9}\u{0BCD}\u{0BB1}\u{0BC1}";
                if let Some(pre) = fast_strip_suffix_nfc(avp_surface, NRU) {
                    out.push(OuterCandidate {
                        stem: format!("{}\u{0BB2}\u{0BCD}", pre.as_ref()),
                        exact_irregular_lemma: None,
                        required_class: Some(VerbSubClass::Class1b),
                        pre_peeled_aux: None,
                        suffixes: vec![p.avp_suffix],
                        specificity,
                        allow_rule_inferred,
                    });
                }
            }
            VerbSubClass::Class5c => {
                if let Some(pre) = fast_strip_suffix_nfc(avp_surface, p.avp_suffix) {
                    out.push(OuterCandidate {
                        stem: format!("{}\u{0BB3}\u{0BCD}", pre.as_ref()),
                        exact_irregular_lemma: None,
                        required_class: Some(VerbSubClass::Class5c),
                        pre_peeled_aux: None,
                        suffixes: vec![p.avp_suffix],
                        specificity,
                        allow_rule_inferred,
                    });
                }
            }
            VerbSubClass::Class5b => {
                if let Some(pre) = fast_strip_suffix_nfc(avp_surface, p.avp_suffix) {
                    out.push(OuterCandidate {
                        stem: format!("{}\u{0BB2}\u{0BCD}", pre.as_ref()),
                        exact_irregular_lemma: None,
                        required_class: Some(VerbSubClass::Class5b),
                        pre_peeled_aux: None,
                        suffixes: vec![p.avp_suffix],
                        specificity,
                        allow_rule_inferred,
                    });
                }
            }
            _ => {
                if let Some(pre) = fast_strip_suffix_nfc(avp_surface, p.avp_suffix) {
                    out.push(OuterCandidate {
                        stem: pre.into_owned(),
                        exact_irregular_lemma: None,
                        required_class: Some(p.sub_class),
                        pre_peeled_aux: None,
                        suffixes: vec![p.avp_suffix],
                        specificity,
                        allow_rule_inferred,
                    });
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn peel_auxiliary_chains(
    cand: &OuterCandidate,
    index: &VerbIndex,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
    proposals: &mut usize,
    search_budget: &mut SearchBudget,
    results: &mut Vec<VerbReading>,
) {
    if let Some((aux2_id, aux2_lemma, aux2_comp)) = cand.pre_peeled_aux {
        for complement in recover_complement_before_aux(&cand.stem, aux2_lemma, aux2_comp) {
            emit_aux_and_nested(
                &complement,
                aux2_id,
                aux2_comp,
                &cand.suffixes,
                index,
                lexicon,
                budget,
                cache,
                proposals,
                search_budget,
                results,
            );
        }
        return;
    }

    let Some(req_class) = cand.required_class else {
        return;
    };

    for aux2 in &index.auxiliaries {
        if *proposals >= MAX_INVERSE_PROPOSALS {
            search_budget.mark_truncated();
            break;
        }
        if aux2.sub_class != Some(req_class) {
            continue;
        }
        let Some(raw_before) = fast_strip_suffix_nfc(&cand.stem, aux2.lemma) else {
            continue;
        };
        let mut sfx1 = cand.suffixes.clone();
        sfx1.push(aux2.lemma);
        for complement in
            recover_complement_before_aux(raw_before.as_ref(), aux2.lemma, aux2.complement)
        {
            emit_aux_and_nested(
                &complement,
                aux2.id,
                aux2.complement,
                &sfx1,
                index,
                lexicon,
                budget,
                cache,
                proposals,
                search_budget,
                results,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_aux_and_nested(
    complement: &str,
    aux2_id: &'static str,
    aux2_comp: ComplementKind,
    sfx1: &[&'static str],
    index: &VerbIndex,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
    proposals: &mut usize,
    search_budget: &mut SearchBudget,
    results: &mut Vec<VerbReading>,
) {
    // 1-auxiliary chain reading.
    emit_complement_main_verb(
        complement,
        aux2_comp,
        sfx1,
        SPEC_AUX_1,
        index,
        lexicon,
        budget,
        cache,
        proposals,
        search_budget,
        results,
    );

    // 2-auxiliary chain reading (`aux1` -> `aux2`).
    for aux1 in &index.auxiliaries {
        if *proposals >= MAX_INVERSE_PROPOSALS {
            search_budget.mark_truncated();
            break;
        }
        if !aux1.allowed_following.contains(&aux2_id) {
            continue;
        }
        let aux1_form = match aux2_comp {
            ComplementKind::Vinaiyecham => &aux1.avp_surface,
            ComplementKind::Infinitive => &aux1.infinitive_surface,
        };
        if aux1_form.is_empty() {
            continue;
        }
        let Some(raw_before_1) = fast_strip_suffix_nfc(complement, aux1_form) else {
            continue;
        };
        for comp1 in
            recover_complement_before_aux(raw_before_1.as_ref(), aux1.lemma, aux1.complement)
        {
            let mut sfx2 = sfx1.to_vec();
            sfx2.push(aux1.lemma);
            emit_complement_main_verb(
                &comp1,
                aux1.complement,
                &sfx2,
                SPEC_AUX_2,
                index,
                lexicon,
                budget,
                cache,
                proposals,
                search_budget,
                results,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_complement_main_verb(
    complement: &str,
    kind: ComplementKind,
    prefix_suffixes: &[&'static str],
    specificity: u8,
    index: &VerbIndex,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
    proposals: &mut usize,
    search_budget: &mut SearchBudget,
    results: &mut Vec<VerbReading>,
) {
    let mut main_cands = Vec::new();
    match kind {
        ComplementKind::Vinaiyecham => {
            collect_avp_candidates(complement, index, specificity, true, &mut main_cands);
        }
        ComplementKind::Infinitive => {
            collect_from_infinitive(complement, &[], index, specificity, true, &mut main_cands);
        }
    }
    for mc in main_cands {
        if *proposals >= MAX_INVERSE_PROPOSALS {
            search_budget.mark_truncated();
            break;
        }
        *proposals += 1;
        if mc.pre_peeled_aux.is_some() {
            continue;
        }
        let mut full_suffixes = prefix_suffixes.to_vec();
        full_suffixes.extend(mc.suffixes);
        if let Some(irreg_lemma) = mc.exact_irregular_lemma {
            let res = cached_resolve(irreg_lemma, lexicon, budget, cache);
            let source = if res.lexicon_attested {
                StemSource::LexiconVerified
            } else {
                StemSource::CuratedVerbTable
            };
            push_reading(
                results,
                VerbReading {
                    lemma: irreg_lemma.to_owned(),
                    source,
                    suffixes: full_suffixes,
                    specificity,
                },
            );
        } else if let Some(req_class) = mc.required_class {
            if let Some(reading) = verify_regular_candidate(
                &mc.stem,
                req_class,
                &full_suffixes,
                specificity,
                true,
                lexicon,
                budget,
                cache,
            ) {
                push_reading(results, reading);
            }
        }
    }
}

fn recover_complement_before_aux(
    raw_before: &str,
    aux_lemma: &str,
    expected: ComplementKind,
) -> Vec<String> {
    let mut out = Vec::new();
    let Some(aux_first) = FastLetters::new(aux_lemma).next() else {
        return out;
    };

    if fast_is_independent_uyir_nfc(aux_first) {
        if expected == ComplementKind::Vinaiyecham {
            out.extend(restore_u_candidates(raw_before));
            if raw_before.ends_with("\u{0BAF}\u{0BCD}") {
                out.push(raw_before.to_owned());
                if let Some(stripped) = raw_before.strip_suffix("\u{0BAF}\u{0BCD}") {
                    if !stripped.is_empty() {
                        out.push(stripped.to_owned());
                    }
                }
            }
        } else if let Some(stripped) = raw_before.strip_suffix("\u{0BB5}\u{0BCD}") {
            if !stripped.is_empty() {
                out.push(stripped.to_owned());
            }
        }
        if !raw_before.ends_with('\u{0BCD}') {
            out.push(raw_before.to_owned());
        }
    } else {
        out.push(raw_before.to_owned());
        if let Some((mei, _)) = fast_split_uyirmei_nfc(aux_first) {
            if matches!(
                mei,
                "\u{0B95}\u{0BCD}"
                    | "\u{0B9A}\u{0BCD}"
                    | "\u{0B9F}\u{0BCD}"
                    | "\u{0BA4}\u{0BCD}"
                    | "\u{0BAA}\u{0BCD}"
                    | "\u{0BB1}\u{0BCD}"
            ) {
                if let Some(stripped) = raw_before.strip_suffix(mei) {
                    if !stripped.is_empty() {
                        out.push(stripped.to_owned());
                    }
                }
            }
        }
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn verify_regular_candidate(
    lemma: &str,
    required_class: VerbSubClass,
    suffixes: &[&'static str],
    specificity: u8,
    allow_rule_inferred: bool,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    cache: &mut BTreeMap<String, VerbClassResolution>,
) -> Option<VerbReading> {
    if !is_valid_verb_lemma(lemma) {
        return None;
    }
    if !allow_rule_inferred && lexicon.is_none() && tables::curated_verbs(lemma).next().is_none() {
        return None;
    }
    let res = cached_resolve(lemma, lexicon, budget, cache);
    if res.classes.is_empty() {
        return None;
    }

    let is_rule_inferred_only = res.stem_source == StemSource::RuleInferred;
    if is_rule_inferred_only && !allow_rule_inferred {
        return None;
    }
    let class_is_rule_inferred = res.verb_class_source == StemSource::RuleInferred;

    let mut matched = false;
    let mut primary_fallback = false;
    for (idx, vc) in res.classes.iter().enumerate() {
        if vc.irregular {
            continue;
        }
        if let Some(sub) = vc.sub_class {
            if sub == required_class
                && (!class_is_rule_inferred || lemma_phonology_fits_subclass(lemma, required_class))
            {
                matched = true;
                if is_rule_inferred_only && idx == 0 {
                    primary_fallback = true;
                }
                break;
            }
        } else if vc.graul_class == graul_class_of(required_class)
            && (has_unique_subclass(vc.graul_class)
                || lemma_phonology_fits_subclass(lemma, required_class))
        {
            matched = true;
            break;
        }
    }

    if !matched {
        return None;
    }

    let adjusted_spec = if primary_fallback {
        specificity.saturating_add(1)
    } else {
        specificity
    };

    Some(VerbReading {
        lemma: res.lemma,
        source: res.stem_source,
        suffixes: suffixes.to_vec(),
        specificity: adjusted_spec,
    })
}

pub(crate) fn is_valid_verb_lemma(lemma: &str) -> bool {
    if lemma.is_empty() || lemma.len() > MAX_MORPH_INPUT_BYTES {
        return false;
    }
    let mut has_vowel = false;
    let mut last: Option<&str> = None;
    for u in FastLetters::new(lemma) {
        let q = fast_classify_quantity_nfc(u);
        if q == LetterQuantity::Other {
            return false;
        }
        if q != LetterQuantity::Mei {
            has_vowel = true;
        }
        last = Some(u);
    }
    let Some(last) = last else {
        return false;
    };
    if !has_vowel {
        return false;
    }
    if fast_is_mei_nfc(last) {
        return LEGAL_EETRU_MEI.contains(&last);
    }
    true
}

pub(crate) fn has_unique_subclass(graul_class: u8) -> bool {
    matches!(graul_class, 2 | 3 | 4 | 6 | 7)
}

fn is_class3_iy_outer_suffix(outer_sfx: &str, reg_spec: u8) -> bool {
    outer_sfx == "\u{0B85}\u{0BA4}\u{0BC1}"
        || (outer_sfx == "\u{0B85}" && reg_spec != SPEC_ANALYSIS_ONLY)
}

pub(crate) fn synthesize_class3_past_stem(lemma: &str, idainilai: &str) -> Option<String> {
    let tail = idainilai.strip_prefix("\u{0B87}")?;
    let last = fast_last_unit_nfc(lemma)?;
    let head = &lemma[..lemma.len() - last.len()];
    let i_unit = if let Some((mei, uyir)) = fast_split_uyirmei_nfc(last) {
        if uyir != "\u{0B89}" {
            return None;
        }
        fast_compose_uyirmei_nfc(mei, "\u{0B87}")?
    } else if last == "\u{0BB3}\u{0BCD}" {
        fast_compose_uyirmei_nfc(last, "\u{0B87}")?
    } else {
        return None;
    };
    let mut out = String::with_capacity(head.len() + i_unit.len() + tail.len());
    out.push_str(head);
    out.push_str(i_unit);
    out.push_str(tail);
    Some(out)
}

#[allow(clippy::too_many_arguments)]
fn push_class3_past_candidates(
    tense_stem: &str,
    pre: &str,
    sub_class: VerbSubClass,
    outer_sfx: &'static str,
    idainilai: &'static str,
    reg_spec: u8,
    allow_rule_inferred: bool,
    out: &mut Vec<OuterCandidate>,
) {
    if pre.ends_with("\u{0BB3}\u{0BCD}")
        && synthesize_class3_past_stem(pre, idainilai).as_deref() == Some(tense_stem)
    {
        out.push(OuterCandidate {
            stem: pre.to_owned(),
            exact_irregular_lemma: None,
            required_class: Some(sub_class),
            pre_peeled_aux: None,
            suffixes: vec![outer_sfx, idainilai],
            specificity: reg_spec,
            allow_rule_inferred,
        });
    }
    for lemma in restore_u_candidates(pre) {
        if synthesize_class3_past_stem(&lemma, idainilai).as_deref() == Some(tense_stem) {
            out.push(OuterCandidate {
                stem: lemma,
                exact_irregular_lemma: None,
                required_class: Some(sub_class),
                pre_peeled_aux: None,
                suffixes: vec![outer_sfx, idainilai],
                specificity: reg_spec,
                allow_rule_inferred,
            });
        }
    }
}

pub(crate) fn graul_class_of(sub: VerbSubClass) -> u8 {
    match sub {
        VerbSubClass::Class1a | VerbSubClass::Class1b | VerbSubClass::Class1c => 1,
        VerbSubClass::Class2 => 2,
        VerbSubClass::Class3 => 3,
        VerbSubClass::Class4 => 4,
        VerbSubClass::Class5aNn
        | VerbSubClass::Class5aN
        | VerbSubClass::Class5b
        | VerbSubClass::Class5c => 5,
        VerbSubClass::Class6 => 6,
        VerbSubClass::Class7 => 7,
    }
}

pub(crate) fn lemma_phonology_fits_subclass(lemma: &str, sub: VerbSubClass) -> bool {
    let units: Vec<&str> = FastLetters::new(lemma).collect();
    let Some(&last) = units.last() else {
        return false;
    };
    let vowel = fast_unit_vowel_nfc(last);
    match sub {
        VerbSubClass::Class1a => {
            last == "\u{0BAF}\u{0BCD}" || matches!(vowel, Some("\u{0B89}" | "\u{0B90}"))
        }
        VerbSubClass::Class1b | VerbSubClass::Class5b => last == "\u{0BB2}\u{0BCD}",
        VerbSubClass::Class1c | VerbSubClass::Class5c => last == "\u{0BB3}\u{0BCD}",
        VerbSubClass::Class2 => {
            matches!(
                last,
                "\u{0BAF}\u{0BCD}" | "\u{0BB0}\u{0BCD}" | "\u{0BB4}\u{0BCD}"
            ) || matches!(vowel, Some("\u{0B87}" | "\u{0B90}" | "\u{0B89}"))
        }
        VerbSubClass::Class3 => {
            fast_classify_ugaram_units(&units).is_kurriyalugaram()
                || last == "\u{0BB5}\u{0BC1}"
                || last == "\u{0BB3}\u{0BC1}"
                || last == "\u{0BB3}\u{0BCD}"
        }
        VerbSubClass::Class4 => {
            let n = units.len();
            n >= 2
                && fast_is_kuril_nfc(units[n - 2])
                && fast_split_uyirmei_nfc(units[n - 1]).is_some_and(|(mei, uyir)| {
                    uyir == "\u{0B89}"
                        && matches!(
                            mei,
                            "\u{0B95}\u{0BCD}" | "\u{0B9F}\u{0BCD}" | "\u{0BB1}\u{0BCD}"
                        )
                })
        }
        VerbSubClass::Class5aNn => last == "\u{0BA3}\u{0BCD}",
        VerbSubClass::Class5aN => last == "\u{0BA9}\u{0BCD}",
        VerbSubClass::Class6 => {
            vowel != Some("\u{0B85}")
                && (matches!(
                    vowel,
                    Some("\u{0B87}" | "\u{0B90}" | "\u{0B86}" | "\u{0B8A}" | "\u{0B89}")
                ) || matches!(
                    last,
                    "\u{0BAF}\u{0BCD}" | "\u{0BB0}\u{0BCD}" | "\u{0BB4}\u{0BCD}"
                ))
        }
        VerbSubClass::Class7 => vowel == Some("\u{0B85}") || vowel == Some("\u{0B89}"),
    }
}

#[allow(dead_code)]
fn is_class4_cvcu(lemma: &str) -> bool {
    let mut it = FastLetters::new(lemma);
    let (Some(u0), Some(u1), None) = (it.next(), it.next(), it.next()) else {
        return false;
    };
    fast_is_kuril_nfc(u0)
        && fast_split_uyirmei_nfc(u1).is_some_and(|(mei, uyir)| {
            uyir == "\u{0B89}"
                && matches!(
                    mei,
                    "\u{0B95}\u{0BCD}" | "\u{0B9F}\u{0BCD}" | "\u{0BB1}\u{0BCD}"
                )
        })
}

pub(crate) fn degeminate_class4_past_stem(tense_stem: &str) -> Option<String> {
    let units: Vec<&str> = FastLetters::new(tense_stem).collect();
    let n = units.len();
    if n < 3 {
        return None;
    }
    let last = units[n - 1];
    if units[n - 2] != last
        || !matches!(
            last,
            "\u{0B95}\u{0BCD}" | "\u{0B9F}\u{0BCD}" | "\u{0BB1}\u{0BCD}"
        )
        || !fast_is_kuril_nfc(units[n - 3])
    {
        return None;
    }
    let u_unit = fast_compose_uyirmei_nfc(last, "\u{0B89}")?;
    let tail_bytes = units[n - 2].len() + last.len();
    let head = &tense_stem[..tense_stem.len() - tail_bytes];
    let mut out = String::with_capacity(head.len() + u_unit.len());
    out.push_str(head);
    out.push_str(u_unit);
    Some(out)
}

fn restore_trailing_u(stem: &str) -> Option<String> {
    let last = fast_last_unit_nfc(stem)?;
    if !fast_is_mei_nfc(last) || !fast_is_native_mei(last) {
        return None;
    }
    let u_unit = fast_compose_uyirmei_nfc(last, "\u{0B89}")?;
    let head = &stem[..stem.len() - last.len()];
    let mut out = String::with_capacity(head.len() + u_unit.len());
    out.push_str(head);
    out.push_str(u_unit);
    Some(out)
}

fn compose_trailing_vowel(stem: &str, vowel: &str) -> Option<String> {
    let last = fast_last_unit_nfc(stem)?;
    if !fast_is_mei_nfc(last) || !fast_is_native_mei(last) {
        return None;
    }
    let unit = fast_compose_uyirmei_nfc(last, vowel)?;
    let head = &stem[..stem.len() - last.len()];
    let mut out = String::with_capacity(head.len() + unit.len());
    out.push_str(head);
    out.push_str(unit);
    Some(out)
}

fn restore_u_candidates(pre: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(last) = fast_last_unit_nfc(pre) else {
        return out;
    };
    if fast_is_mei_nfc(last) && fast_is_native_mei(last) {
        if let Some(u_unit) = fast_compose_uyirmei_nfc(last, "\u{0B89}") {
            let head = &pre[..pre.len() - last.len()];
            let mut s = String::with_capacity(head.len() + u_unit.len());
            s.push_str(head);
            s.push_str(u_unit);
            out.push(s);
        }
    }
    out
}

fn invert_vowel_boundary_stems(pre: &str) -> Vec<String> {
    let mut out = Vec::new();
    let units: Vec<&str> = FastLetters::new(pre).collect();
    let Some(&last) = units.last() else {
        return out;
    };

    out.push(pre.to_owned());

    if units.len() == 3
        && units[1] == last
        && fast_is_mei_nfc(last)
        && fast_is_native_mei(last)
        && fast_is_thanikkuril_otru_pair(units[0], units[1])
    {
        let mut base = String::with_capacity(units[0].len() + units[1].len());
        base.push_str(units[0]);
        base.push_str(units[1]);
        out.push(base);
    }

    if units.len() >= 2 {
        let prev = units[units.len() - 2];
        if let Some(prev_v) = fast_unit_vowel_nfc(prev) {
            let is_glide = (last == "\u{0BAF}\u{0BCD}"
                && matches!(prev_v, "\u{0B87}" | "\u{0B88}" | "\u{0B90}" | "\u{0B8F}"))
                || (last == "\u{0BB5}\u{0BCD}"
                    && matches!(
                        prev_v,
                        "\u{0B85}"
                            | "\u{0B86}"
                            | "\u{0B89}"
                            | "\u{0B8A}"
                            | "\u{0B8E}"
                            | "\u{0B92}"
                            | "\u{0B93}"
                            | "\u{0B94}"
                            | "\u{0B8F}"
                    ));
            if is_glide {
                out.push(pre[..pre.len() - last.len()].to_owned());
            }
        }
    }

    out.extend(restore_u_candidates(pre));

    out
}

fn invert_before_k_suffix(pre: &str, sub: VerbSubClass) -> Vec<String> {
    match sub {
        VerbSubClass::Class5c => replace_trailing_unit(pre, "\u{0B9F}\u{0BCD}", "\u{0BB3}\u{0BCD}")
            .into_iter()
            .collect(),
        VerbSubClass::Class5b => replace_trailing_unit(pre, "\u{0BB1}\u{0BCD}", "\u{0BB2}\u{0BCD}")
            .into_iter()
            .collect(),
        _ => vec![pre.to_owned()],
    }
}

fn invert_tal_verbal_noun(pre: &str, index: &VerbIndex) -> Vec<(String, VerbSubClass)> {
    let mut out = Vec::new();
    for p in &index.paradigms {
        if p.verbal_noun_suffix != "\u{0BA4}\u{0BB2}\u{0BCD}" {
            continue;
        }
        match p.sub_class {
            VerbSubClass::Class5c => {
                if let Some(lemma) =
                    replace_trailing_unit(pre, "\u{0B9F}\u{0BCD}", "\u{0BB3}\u{0BCD}")
                {
                    out.push((lemma, VerbSubClass::Class5c));
                }
            }
            VerbSubClass::Class5b => {
                if let Some(lemma) =
                    replace_trailing_unit(pre, "\u{0BB1}\u{0BCD}", "\u{0BB2}\u{0BCD}")
                {
                    out.push((lemma, VerbSubClass::Class5b));
                }
            }
            _ => out.push((pre.to_owned(), p.sub_class)),
        }
    }
    out
}

pub(crate) fn replace_trailing_unit(s: &str, from: &str, to: &str) -> Option<String> {
    fast_replace_trailing_unit_nfc(s, from, to)
}

#[cfg(test)]
mod tests {
    use tamil_lexicon::{
        build_compact_pack, CompactEntry, CompactPackInput, PackRegistry, PackTier,
    };

    use super::*;

    fn test_registry() -> PackRegistry {
        let entries = vec![
            CompactEntry {
                entry_id: "v_minukku".to_owned(),
                headword: "\u{0BAE}\u{0BBF}\u{0BA9}\u{0BC1}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}"
                    .to_owned(), // மினுக்கு
                pos: Some("VERB".to_owned()),
                verb_class: Some("3".to_owned()),
                source_id: "test".to_owned(),
                ..CompactEntry::default()
            },
            CompactEntry {
                entry_id: "v_othungu".to_owned(),
                headword: "\u{0B92}\u{0BA4}\u{0BC1}\u{0B99}\u{0BCD}\u{0B95}\u{0BC1}".to_owned(), // ஒதுங்கு
                pos: Some("VERB".to_owned()),
                verb_class: None,
                source_id: "test".to_owned(),
                ..CompactEntry::default()
            },
            CompactEntry {
                entry_id: "v_pannu".to_owned(),
                headword: "\u{0BAA}\u{0BA3}\u{0BCD}\u{0BA3}\u{0BC1}".to_owned(), // பண்ணு
                pos: Some("VERB".to_owned()),
                verb_class: Some("3".to_owned()),
                source_id: "test".to_owned(),
                ..CompactEntry::default()
            },
            CompactEntry {
                entry_id: "v_eerpadu".to_owned(),
                headword: "\u{0B8F}\u{0BB1}\u{0BCD}\u{0BAA}\u{0B9F}\u{0BC1}".to_owned(), // ஏற்படு
                pos: Some("VERB".to_owned()),
                verb_class: Some("4".to_owned()),
                source_id: "test".to_owned(),
                ..CompactEntry::default()
            },
            CompactEntry {
                entry_id: "v_malal".to_owned(),
                headword: "\u{0BAE}\u{0BB2}\u{0BB2}\u{0BCD}".to_owned(), // மலல்
                pos: Some("VERB".to_owned()),
                verb_class: Some("1".to_owned()),
                source_id: "test".to_owned(),
                ..CompactEntry::default()
            },
            CompactEntry {
                entry_id: "v_kala".to_owned(),
                headword: "\u{0B95}\u{0BB2}".to_owned(), // கல
                pos: Some("VERB".to_owned()),
                verb_class: None,
                source_id: "test".to_owned(),
                ..CompactEntry::default()
            },
            CompactEntry {
                entry_id: "v_sali".to_owned(),
                headword: "\u{0B9A}\u{0BB2}\u{0BBF}".to_owned(), // சலி
                pos: Some("VERB".to_owned()),
                verb_class: Some("6".to_owned()),
                source_id: "test".to_owned(),
                ..CompactEntry::default()
            },
            CompactEntry {
                entry_id: "n_maram".to_owned(),
                headword: "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}".to_owned(), // மரம்
                pos: Some("NOUN".to_owned()),
                source_id: "test".to_owned(),
                ..CompactEntry::default()
            },
        ];
        let input = CompactPackInput {
            pack_id: "verb_unit_test".to_owned(),
            pack_tier: PackTier::VerifiedOpen,
            rights_status: "test".to_owned(),
            license: "Apache-2.0".to_owned(),
            dataset_version: "1".to_owned(),
            description: "verb unit test".to_owned(),
            source_ids: vec!["test".to_owned()],
            attribution_notice: "test".to_owned(),
            entries,
            relations: Vec::new(),
            build_folded_index: false,
        };
        let bytes = build_compact_pack(&input).unwrap();
        let mut reg = PackRegistry::new();
        reg.load_pack_bytes(bytes).unwrap();
        reg
    }

    fn has_reading(
        list: &[VerbReading],
        lemma: &str,
        source: StemSource,
        suffixes: &[&str],
    ) -> bool {
        list.iter()
            .any(|r| r.lemma == lemma && r.source == source && r.suffixes == suffixes)
    }

    #[test]
    fn host_constraints_gate_verbal_constructions() {
        let mut budget = LexiconBudget::default();

        // Conditional (வந்தால்) is licensed by None and VerbConditional, not VerbFinite/VerbNonfinite.
        let vandaal = "\u{0BB5}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BB2}\u{0BCD}";
        assert!(has_reading(
            &readings(
                vandaal,
                Some(CliticHost::VerbConditional),
                None,
                &mut budget
            ),
            "\u{0BB5}\u{0BBE}",
            StemSource::CuratedVerbTable,
            &["\u{0B86}\u{0BB2}\u{0BCD}"],
        ));
        assert!(readings(vandaal, Some(CliticHost::VerbFinite), None, &mut budget).is_empty());
        assert!(readings(vandaal, Some(CliticHost::VerbNonfinite), None, &mut budget).is_empty());
        assert!(readings(vandaal, Some(CliticHost::Noun), None, &mut budget).is_empty());

        // Modal (படிக்கலாம்) is VerbFinite, not VerbNonfinite or VerbConditional.
        let padikkalaam =
            "\u{0BAA}\u{0B9F}\u{0BBF}\u{0B95}\u{0BCD}\u{0B95}\u{0BB2}\u{0BBE}\u{0BAE}\u{0BCD}";
        assert!(has_reading(
            &readings(padikkalaam, Some(CliticHost::VerbFinite), None, &mut budget),
            "\u{0BAA}\u{0B9F}\u{0BBF}",
            StemSource::CuratedVerbTable,
            &[
                "\u{0BB2}\u{0BBE}\u{0BAE}\u{0BCD}",
                "\u{0B95}\u{0BCD}\u{0B95}"
            ],
        ));
        assert!(readings(
            padikkalaam,
            Some(CliticHost::VerbNonfinite),
            None,
            &mut budget
        )
        .is_empty());
        assert!(readings(
            padikkalaam,
            Some(CliticHost::VerbConditional),
            None,
            &mut budget
        )
        .is_empty());

        // Infinitive (படிக்க) is VerbNonfinite, not VerbFinite.
        let padikka = "\u{0BAA}\u{0B9F}\u{0BBF}\u{0B95}\u{0BCD}\u{0B95}";
        assert!(has_reading(
            &readings(padikka, Some(CliticHost::VerbNonfinite), None, &mut budget),
            "\u{0BAA}\u{0B9F}\u{0BBF}",
            StemSource::CuratedVerbTable,
            &["\u{0B95}\u{0BCD}\u{0B95}"],
        ));
        assert!(readings(padikka, Some(CliticHost::VerbFinite), None, &mut budget).is_empty());
    }

    #[test]
    fn regular_irregular_defective_and_dual_class_recovery() {
        let mut budget = LexiconBudget::default();

        // All 12 regular classes via representative past forms + dual-class தீர் + irregulars.
        let cases = [
            (
                "\u{0B9A}\u{0BC6}\u{0BAF}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BA9}\u{0BCD}",
                "\u{0B9A}\u{0BC6}\u{0BAF}\u{0BCD}",
                &["\u{0B86}\u{0BA9}\u{0BCD}", "\u{0BA4}\u{0BCD}"][..],
            ), // செய்தான் -> செய் (1a)
            (
                "\u{0B86}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BBE}\u{0BA9}\u{0BCD}",
                "\u{0B86}\u{0BB3}\u{0BCD}",
                &["\u{0B86}\u{0BA9}\u{0BCD}", "\u{0B9F}\u{0BCD}"][..],
            ), // ஆண்டான் -> ஆள் (1c)
            (
                "\u{0B95}\u{0BCA}\u{0BA9}\u{0BCD}\u{0BB1}\u{0BBE}\u{0BA9}\u{0BCD}",
                "\u{0B95}\u{0BCA}\u{0BB2}\u{0BCD}",
                &["\u{0B86}\u{0BA9}\u{0BCD}", "\u{0BB1}\u{0BCD}"][..],
            ), // கொன்றான் -> கொல் (1b)
            (
                "\u{0B85}\u{0BB1}\u{0BBF}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BA9}\u{0BCD}",
                "\u{0B85}\u{0BB1}\u{0BBF}",
                &["\u{0B86}\u{0BA9}\u{0BCD}", "\u{0BA4}\u{0BCD}"][..],
            ), // அறிந்தான் -> அறி (2)
            (
                "\u{0B86}\u{0B95}\u{0BCD}\u{0B95}\u{0BBF}\u{0BA9}\u{0BBE}\u{0BA9}\u{0BCD}",
                "\u{0B86}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
                &["\u{0B86}\u{0BA9}\u{0BCD}", "\u{0B87}\u{0BA9}\u{0BCD}"][..],
            ), // ஆக்கினான் -> ஆக்கு (3)
            (
                "\u{0BAA}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BBE}\u{0BA9}\u{0BCD}",
                "\u{0BAA}\u{0B9F}\u{0BC1}",
                &["\u{0B86}\u{0BA9}\u{0BCD}"][..],
            ), // பட்டான் -> படு (4)
            (
                "\u{0B89}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BBE}\u{0BA9}\u{0BCD}",
                "\u{0B89}\u{0BA3}\u{0BCD}",
                &["\u{0B86}\u{0BA9}\u{0BCD}", "\u{0B9F}\u{0BCD}"][..],
            ), // உண்டான் -> உண் (5a_nn)
            (
                "\u{0BA4}\u{0BBF}\u{0BA9}\u{0BCD}\u{0BB1}\u{0BBE}\u{0BA9}\u{0BCD}",
                "\u{0BA4}\u{0BBF}\u{0BA9}\u{0BCD}",
                &["\u{0B86}\u{0BA9}\u{0BCD}", "\u{0BB1}\u{0BCD}"][..],
            ), // தின்றான் -> தின் (5a_n)
            (
                "\u{0B95}\u{0BC7}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BBE}\u{0BA9}\u{0BCD}",
                "\u{0B95}\u{0BC7}\u{0BB3}\u{0BCD}",
                &["\u{0B86}\u{0BA9}\u{0BCD}", "\u{0B9F}\u{0BCD}"][..],
            ), // கேட்டான் -> கேள் (5c)
            (
                "\u{0B95}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BBE}\u{0BA9}\u{0BCD}",
                "\u{0B95}\u{0BB2}\u{0BCD}",
                &["\u{0B86}\u{0BA9}\u{0BCD}", "\u{0BB1}\u{0BCD}"][..],
            ), // கற்றான் -> கல் (5b)
            (
                "\u{0BAA}\u{0B9F}\u{0BBF}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BA9}\u{0BCD}",
                "\u{0BAA}\u{0B9F}\u{0BBF}",
                &["\u{0B86}\u{0BA9}\u{0BCD}", "\u{0BA4}\u{0BCD}"][..],
            ), // படித்தான் -> படி (6)
            (
                "\u{0BA8}\u{0B9F}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BA9}\u{0BCD}",
                "\u{0BA8}\u{0B9F}",
                &["\u{0B86}\u{0BA9}\u{0BCD}", "\u{0BA4}\u{0BCD}"][..],
            ), // நடந்தான் -> நட (7)
            (
                "\u{0BA4}\u{0BC0}\u{0BB0}\u{0BCD}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BA9}\u{0BCD}",
                "\u{0BA4}\u{0BC0}\u{0BB0}\u{0BCD}",
                &["\u{0B86}\u{0BA9}\u{0BCD}", "\u{0BA4}\u{0BCD}"][..],
            ), // தீர்ந்தான் -> தீர் (dual 2)
            (
                "\u{0BA4}\u{0BC0}\u{0BB0}\u{0BCD}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BA9}\u{0BCD}",
                "\u{0BA4}\u{0BC0}\u{0BB0}\u{0BCD}",
                &["\u{0B86}\u{0BA9}\u{0BCD}", "\u{0BA4}\u{0BCD}"][..],
            ), // தீர்த்தான் -> தீர் (dual 6)
            (
                "\u{0BAA}\u{0BCB}\u{0BAF}\u{0BBF}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}",
                "\u{0BAA}\u{0BCB}",
                &["\u{0B87}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}"][..],
            ), // போயிற்று -> போ
            (
                "\u{0B95}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BBE}\u{0BA9}\u{0BCD}",
                "\u{0B95}\u{0BBE}\u{0BA3}\u{0BCD}",
                &["\u{0B86}\u{0BA9}\u{0BCD}"][..],
            ), // கண்டான் -> காண்
            (
                "\u{0B9A}\u{0BC6}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BA9}\u{0BCD}",
                "\u{0B9A}\u{0BBE}",
                &["\u{0B86}\u{0BA9}\u{0BCD}"][..],
            ), // செத்தான் -> சா
        ];
        for (surface, lemma, sfx) in cases {
            let out = readings(surface, None, None, &mut budget);
            assert!(
                has_reading(&out, lemma, StemSource::CuratedVerbTable, sfx),
                "expected {lemma} {sfx:?} for {surface}, got {out:?}"
            );
        }

        // Defective verb forms.
        let ullatu = readings(
            "\u{0B89}\u{0BB3}\u{0BCD}\u{0BB3}\u{0BA4}\u{0BC1}",
            Some(CliticHost::VerbFinite),
            None,
            &mut budget,
        );
        assert!(has_reading(
            &ullatu,
            "\u{0B89}\u{0BB3}\u{0BCD}",
            StemSource::CuratedVerbTable,
            &[]
        ));
        assert!(readings(
            "\u{0B89}\u{0BB3}\u{0BCD}\u{0BB3}\u{0BA4}\u{0BC1}",
            Some(CliticHost::VerbNonfinite),
            None,
            &mut budget
        )
        .is_empty());
    }

    #[test]
    fn auxiliary_chains_one_two_and_cap() {
        let mut budget = LexiconBudget::default();

        // 2-link regular auxiliary chain: படித்துக்கொண்டிருக்கிறான்
        let two_link = readings(
            "\u{0BAA}\u{0B9F}\u{0BBF}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BC1}\u{0B95}\u{0BCD}\u{0B95}\u{0BCA}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BBF}\u{0BB0}\u{0BC1}\u{0B95}\u{0BCD}\u{0B95}\u{0BBF}\u{0BB1}\u{0BBE}\u{0BA9}\u{0BCD}",
            Some(CliticHost::VerbFinite),
            None,
            &mut budget,
        );
        assert!(has_reading(
            &two_link,
            "\u{0BAA}\u{0B9F}\u{0BBF}",
            StemSource::CuratedVerbTable,
            &[
                "\u{0B86}\u{0BA9}\u{0BCD}",
                "\u{0B95}\u{0BBF}\u{0BB1}\u{0BC1}",
                "\u{0B87}\u{0BB0}\u{0BC1}",
                "\u{0B95}\u{0BCA}\u{0BB3}\u{0BCD}",
                "\u{0BA4}\u{0BCD}\u{0BA4}\u{0BC1}",
            ],
        ));

        // 1-link irregular auxiliary: நடந்துவருகிறான் (வா)
        let irreg_aux = readings(
            "\u{0BA8}\u{0B9F}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}\u{0BB5}\u{0BB0}\u{0BC1}\u{0B95}\u{0BBF}\u{0BB1}\u{0BBE}\u{0BA9}\u{0BCD}",
            Some(CliticHost::VerbFinite),
            None,
            &mut budget,
        );
        assert!(has_reading(
            &irreg_aux,
            "\u{0BA8}\u{0B9F}",
            StemSource::CuratedVerbTable,
            &[
                "\u{0B86}\u{0BA9}\u{0BCD}",
                "\u{0B95}\u{0BBF}\u{0BB1}\u{0BC1}",
                "\u{0BB5}\u{0BBE}",
                "\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}",
            ],
        ));

        // 1-link conditional auxiliary: வந்துவிட்டால்
        let cond_aux = readings(
            "\u{0BB5}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}\u{0BB5}\u{0BBF}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BBE}\u{0BB2}\u{0BCD}",
            Some(CliticHost::VerbConditional),
            None,
            &mut budget,
        );
        assert!(has_reading(
            &cond_aux,
            "\u{0BB5}\u{0BBE}",
            StemSource::CuratedVerbTable,
            &[
                "\u{0B86}\u{0BB2}\u{0BCD}",
                "\u{0BB5}\u{0BBF}\u{0B9F}\u{0BC1}",
                "\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}",
            ],
        ));

        // 3-link chain (படித்துக்கொண்டிருந்துவிட்டான்) must NOT strip 3 auxiliaries down to படி.
        let three_link = readings(
            "\u{0BAA}\u{0B9F}\u{0BBF}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BC1}\u{0B95}\u{0BCD}\u{0B95}\u{0BCA}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BBF}\u{0BB0}\u{0BC1}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}\u{0BB5}\u{0BBF}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BBE}\u{0BA9}\u{0BCD}",
            None,
            None,
            &mut budget,
        );
        assert!(!three_link
            .iter()
            .any(|r| r.lemma == "\u{0BAA}\u{0B9F}\u{0BBF}"));
    }

    #[test]
    fn lexicon_provenance_and_conservative_guards() {
        let reg = test_registry();
        let mut budget = LexiconBudget::default();

        // Attested POS=VERB without verb_class -> LexiconVerified stem source via RuleInferred class.
        let otunginaan = readings(
            "\u{0B92}\u{0BA4}\u{0BC1}\u{0B99}\u{0BCD}\u{0B95}\u{0BBF}\u{0BA9}\u{0BBE}\u{0BA9}\u{0BCD}",
            None,
            Some(&reg),
            &mut budget,
        );
        assert!(has_reading(
            &otunginaan,
            "\u{0B92}\u{0BA4}\u{0BC1}\u{0B99}\u{0BCD}\u{0B95}\u{0BC1}",
            StemSource::LexiconVerified,
            &["\u{0B86}\u{0BA9}\u{0BCD}", "\u{0B87}\u{0BA9}\u{0BCD}"],
        ));

        // Attested NOUN மரம் inflected as மரத்தை / மரத்தால் / மரமும் must NOT produce bogus verb readings.
        for noun_form in [
            "\u{0BAE}\u{0BB0}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BC8}",
            "\u{0BAE}\u{0BB0}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BB2}\u{0BCD}",
            "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BC1}\u{0BAE}\u{0BCD}",
            "\u{0BB5}\u{0BC0}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}\u{0BB2}",
            "\u{0B8E}\u{0BB4}\u{0BC1}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BC1}",
        ] {
            assert!(
                readings(noun_form, None, Some(&reg), &mut budget).is_empty(),
                "unexpected verb reading for {noun_form}"
            );
        }
    }

    #[test]
    fn class3_iy_irregular_future_coarse_class_and_maattu_neuter() {
        let reg = test_registry();
        let mut budget = LexiconBudget::default();

        // Finding #3: Class 3 past 3sg neuter -இயது and past peyarecham -இய.
        let ezhutiyatu = "\u{0B8E}\u{0BB4}\u{0BC1}\u{0BA4}\u{0BBF}\u{0BAF}\u{0BA4}\u{0BC1}"; // எழுதியது
        let ezhutiya = "\u{0B8E}\u{0BB4}\u{0BC1}\u{0BA4}\u{0BBF}\u{0BAF}"; // எழுதிய
        let ezhutu = "\u{0B8E}\u{0BB4}\u{0BC1}\u{0BA4}\u{0BC1}"; // எழுது
        assert!(has_reading(
            &readings(ezhutiyatu, Some(CliticHost::VerbFinite), None, &mut budget),
            ezhutu,
            StemSource::CuratedVerbTable,
            &["\u{0B85}\u{0BA4}\u{0BC1}", "\u{0B87}\u{0BAF}\u{0BCD}"],
        ));
        assert!(has_reading(
            &readings(ezhutiya, Some(CliticHost::VerbNonfinite), None, &mut budget),
            ezhutu,
            StemSource::CuratedVerbTable,
            &["\u{0B85}", "\u{0B87}\u{0BAF}\u{0BCD}"],
        ));
        assert!(readings(ezhutiya, Some(CliticHost::VerbFinite), None, &mut budget).is_empty());

        // Guard: -இய் must not fire for non-neuter/conditional/plural suffixes or non-Class-3 adjectives.
        for rejected in [
            "\u{0B8E}\u{0BB4}\u{0BC1}\u{0BA4}\u{0BBF}\u{0BAF}\u{0BBE}\u{0BB2}\u{0BCD}", // எழுதியால்
            "\u{0B8E}\u{0BB4}\u{0BC1}\u{0BA4}\u{0BBF}\u{0BAF}\u{0BBE}\u{0BA9}\u{0BCD}", // எழுதியான்
            "\u{0B8E}\u{0BB4}\u{0BC1}\u{0BA4}\u{0BBF}\u{0BAF}\u{0BA9}",                 // எழுதியன
            "\u{0BAA}\u{0BC6}\u{0BB0}\u{0BBF}\u{0BAF}\u{0BA4}\u{0BC1}",                 // பெரியது
            "\u{0B9A}\u{0BBF}\u{0BB1}\u{0BBF}\u{0BAF}\u{0BA4}\u{0BC1}",                 // சிறியது
            "\u{0BAA}\u{0BC1}\u{0BA4}\u{0BBF}\u{0BAF}\u{0BA4}\u{0BC1}",                 // புதியது
            "\u{0B95}\u{0BB0}\u{0BBF}\u{0BAF}\u{0BA4}\u{0BC1}",                         // கரியது
            "\u{0B87}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BBF}\u{0BAF}",                         // இந்திய
        ] {
            assert!(
                readings(rejected, None, None, &mut budget).is_empty(),
                "unexpected verb reading for {rejected}"
            );
        }

        // Pack-only untagged Class 3: ஒதுங்கியது -> ஒதுங்கு (LexiconVerified).
        assert!(has_reading(
            &readings(
                "\u{0B92}\u{0BA4}\u{0BC1}\u{0B99}\u{0BCD}\u{0B95}\u{0BBF}\u{0BAF}\u{0BA4}\u{0BC1}",
                None,
                Some(&reg),
                &mut budget
            ),
            "\u{0B92}\u{0BA4}\u{0BC1}\u{0B99}\u{0BCD}\u{0B95}\u{0BC1}",
            StemSource::LexiconVerified,
            &["\u{0B85}\u{0BA4}\u{0BC1}", "\u{0B87}\u{0BAF}\u{0BCD}"],
        ));

        // Finding #4: Irregular future neuter composition (வரும் / தரும் / நடந்துவரும்).
        let index = verb_index();
        assert!(index
            .irreg_future_neut
            .contains_key("\u{0BB5}\u{0BB0}\u{0BC1}\u{0BAE}\u{0BCD}")); // வரும்
        assert!(index
            .irreg_future_neut
            .contains_key("\u{0BA4}\u{0BB0}\u{0BC1}\u{0BAE}\u{0BCD}")); // தரும்
        assert!(!index
            .irreg_future_neut
            .contains_key("\u{0BB5}\u{0BB0}\u{0BC1}\u{0B89}\u{0BAE}\u{0BCD}")); // *வருஉம்
        assert!(!index
            .irreg_future_neut
            .contains_key("\u{0BA4}\u{0BB0}\u{0BC1}\u{0B89}\u{0BAE}\u{0BCD}")); // *தருஉம்
        for form in index.irreg_future_neut.keys() {
            assert!(
                !form.contains("\u{0BCD}\u{0BC1}"),
                "malformed pulli+vowel in {form}"
            );
        }
        assert!(has_reading(
            &readings(
                "\u{0BB5}\u{0BB0}\u{0BC1}\u{0BAE}\u{0BCD}",
                None,
                None,
                &mut budget
            ),
            "\u{0BB5}\u{0BBE}",
            StemSource::CuratedVerbTable,
            &["\u{0B89}\u{0BAE}\u{0BCD}"],
        ));
        assert!(has_reading(
            &readings(
                "\u{0BA4}\u{0BB0}\u{0BC1}\u{0BAE}\u{0BCD}",
                None,
                None,
                &mut budget
            ),
            "\u{0BA4}\u{0BBE}",
            StemSource::CuratedVerbTable,
            &["\u{0B89}\u{0BAE}\u{0BCD}"],
        ));
        assert!(has_reading(
            &readings(
                "\u{0BA8}\u{0B9F}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}\u{0BB5}\u{0BB0}\u{0BC1}\u{0BAE}\u{0BCD}",
                None,
                None,
                &mut budget
            ),
            "\u{0BA8}\u{0B9F}",
            StemSource::CuratedVerbTable,
            &[
                "\u{0B89}\u{0BAE}\u{0BCD}",
                "\u{0BB5}\u{0BBE}",
                "\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}"
            ],
        ));

        // Finding #5: Coarse unique-subclass tags (3/4) bypass pack-free heuristic; 1/5 keep it.
        let panninaan = "\u{0BAA}\u{0BA3}\u{0BCD}\u{0BA3}\u{0BBF}\u{0BA9}\u{0BBE}\u{0BA9}\u{0BCD}"; // பண்ணினான்
        assert!(has_reading(
            &readings(panninaan, None, Some(&reg), &mut budget),
            "\u{0BAA}\u{0BA3}\u{0BCD}\u{0BA3}\u{0BC1}",
            StemSource::LexiconVerified,
            &["\u{0B86}\u{0BA9}\u{0BCD}", "\u{0B87}\u{0BA9}\u{0BCD}"],
        ));
        assert!(readings(panninaan, None, None, &mut budget).is_empty());
        assert!(has_reading(
            &readings(
                "\u{0B8F}\u{0BB1}\u{0BCD}\u{0BAA}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BBE}\u{0BA9}\u{0BCD}",
                None,
                Some(&reg),
                &mut budget
            ),
            "\u{0B8F}\u{0BB1}\u{0BCD}\u{0BAA}\u{0B9F}\u{0BC1}",
            StemSource::LexiconVerified,
            &["\u{0B86}\u{0BA9}\u{0BCD}"],
        ));
        // Coarse Graul 1 (-ல் -> Class1b only, not Class1a/Class1c) and untagged fallback guard.
        assert!(has_reading(
            &readings(
                "\u{0BAE}\u{0BB2}\u{0BA9}\u{0BCD}\u{0BB1}\u{0BBE}\u{0BA9}\u{0BCD}",
                None,
                Some(&reg),
                &mut budget
            ),
            "\u{0BAE}\u{0BB2}\u{0BB2}\u{0BCD}",
            StemSource::LexiconVerified,
            &["\u{0B86}\u{0BA9}\u{0BCD}", "\u{0BB1}\u{0BCD}"],
        ));
        assert!(readings(
            "\u{0BAE}\u{0BB2}\u{0BB2}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BA9}\u{0BCD}",
            None,
            Some(&reg),
            &mut budget
        )
        .is_empty());
        assert!(readings(
            "\u{0B95}\u{0BB2}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BA9}\u{0BCD}",
            None,
            Some(&reg),
            &mut budget
        )
        .is_empty());

        // Finding #8: const_neg_maattu neuter -மாட்டாது and non-duplicated -உம் candidates.
        let padikkamaattaatu = "\u{0BAA}\u{0B9F}\u{0BBF}\u{0B95}\u{0BCD}\u{0B95}\u{0BAE}\u{0BBE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BBE}\u{0BA4}\u{0BC1}";
        assert!(has_reading(
            &readings(
                padikkamaattaatu,
                Some(CliticHost::VerbFinite),
                None,
                &mut budget
            ),
            "\u{0BAA}\u{0B9F}\u{0BBF}",
            StemSource::CuratedVerbTable,
            &[
                "\u{0B86}\u{0BA4}\u{0BC1}",
                "\u{0BAE}\u{0BBE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}",
                "\u{0B95}\u{0BCD}\u{0B95}"
            ],
        ));
        assert!(!readings(
            padikkamaattaatu,
            Some(CliticHost::VerbNonfinite),
            None,
            &mut budget
        )
        .iter()
        .any(|r| r.lemma == "\u{0BAA}\u{0B9F}\u{0BBF}"));
        assert!(readings(
            padikkamaattaatu,
            Some(CliticHost::VerbConditional),
            None,
            &mut budget
        )
        .is_empty());

        let mask_both = VerbHostMask::from_host(None).unwrap();
        for um_surface in [
            "\u{0BB5}\u{0BB0}\u{0BC1}\u{0BAE}\u{0BCD}",
            "\u{0BA8}\u{0B9F}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}\u{0BB5}\u{0BB0}\u{0BC1}\u{0BAE}\u{0BCD}",
            "\u{0BAA}\u{0B9F}\u{0BBF}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}\u{0BAE}\u{0BCD}",
        ] {
            let mut cands = Vec::new();
            collect_outer_candidates(um_surface, mask_both, index, &mut cands);
            let keys: std::collections::BTreeSet<_> = cands
                .iter()
                .map(|c| {
                    (
                        c.stem.clone(),
                        c.exact_irregular_lemma,
                        c.required_class,
                        c.pre_peeled_aux.map(|(id, _, _)| id),
                        c.suffixes.clone(),
                    )
                })
                .collect();
            assert_eq!(
                keys.len(),
                cands.len(),
                "duplicated -உம் candidates for {um_surface}"
            );
        }
    }
}
