//! Forward Tamil morphological inflection generator (`morph_generate`).
//!
//! Operates independently of `analyze` and `compound` using declarative rules
//! in [`crate::tables`], pure stem helpers in [`crate::stem`], and Nannool
//! Punarchi joins in `tamil_punarchi`.

use std::collections::BTreeSet;

use tamil_core::{
    classify_quantity, compose_uyirmei, is_mei, split_uyirmei, LetterQuantity, Letters,
};
use tamil_lexicon::LexiconStore;
use tamil_norm::normalize_nfc;
use tamil_punarchi::phonology::{
    classify_ugaram, contains_joiner, is_independent_uyir, is_vallinam_mei,
};
use tamil_punarchi::tables::in_closed_class;
use tamil_punarchi::{
    is_thanikkuril_otru, punarchi_join, ContextSubtype, GrammaticalRelation, PunarchiContext,
    PunarchiProfile,
};

use crate::clitic::CliticHost;
use crate::fast_tamil::fast_unit_vowel_nfc;
use crate::lexicon_bridge::{fallback_verb_classes, lookup_headword, LexiconBudget};
use crate::stem::verb::{
    degeminate_class4_past_stem, graul_class_of, has_unique_subclass, is_valid_verb_lemma,
    lemma_phonology_fits_subclass, replace_trailing_unit, synthesize_regular_avp,
    synthesize_regular_infinitive, verb_index, AuxEntry, ComplementKind, IrregularEntry,
    ParadigmEntry, PngEntry, VerbIndex,
};
use crate::tables::{
    self, class_from_subclass, clitic_allows_inner, RuleRow, CLITIC, IRREGULAR_PLURAL,
    OBLIQUE_RULE, PLURAL_RULE, POSTPOSITION, PRONOUN,
};
use crate::types::{
    CaseTag, GenerateRequest, GenerateResult, GrammaticalFeatures, MoodTag, MorphError,
    MorphProfile, MorphemeSegment, MorphemeSlot, NumberTag, PngTag, Polarity, PosTag, StemSource,
    TenseTag, VerbClassInfo, VerbSubClass, VerbalConstruction, MAX_AUXILIARY_LAYERS,
    MAX_CLITIC_LAYERS, MAX_MORPH_INPUT_BYTES, MAX_PUNARCHI_JOINS,
};

const PUNARCHI_PROFILE: PunarchiProfile = PunarchiProfile::NannoolV1;

#[derive(Clone, Debug)]
struct PieceSpec {
    slot: MorphemeSlot,
    underlying: String,
    gloss: String,
    raw: String,
}

impl PieceSpec {
    fn new(
        slot: MorphemeSlot,
        underlying: impl Into<String>,
        raw: impl Into<String>,
        gloss: impl Into<String>,
    ) -> Self {
        Self {
            slot,
            underlying: underlying.into(),
            gloss: gloss.into(),
            raw: raw.into(),
        }
    }
}

#[derive(Clone, Debug)]
struct BuiltWord {
    surface: String,
    segments: Vec<MorphemeSegment>,
    rules: Vec<String>,
    punarchi_joins_used: usize,
}

#[derive(Clone, Debug)]
struct ResolvedVerb {
    info: Option<VerbClassInfo>,
    source: Option<StemSource>,
    paradigm: Option<ParadigmEntry>,
    irregular: Option<IrregularEntry>,
}

/// Inflect a dictionary lemma into an aligned surface form according to requested features.
pub fn morph_generate(
    request: &GenerateRequest,
    lexicon: Option<&dyn LexiconStore>,
) -> Result<GenerateResult, MorphError> {
    if !matches!(request.profile, MorphProfile::SenthamizhV1) {
        return Err(MorphError::UnknownProfile(format!("{:?}", request.profile)));
    }

    if request.lemma.len() > MAX_MORPH_INPUT_BYTES {
        return Err(MorphError::InputTooLong {
            bytes: request.lemma.len(),
            max_bytes: MAX_MORPH_INPUT_BYTES,
        });
    }
    let raw_trimmed = request.lemma.trim();
    if raw_trimmed.is_empty() {
        return Err(MorphError::EmptyInput);
    }
    if contains_joiner(raw_trimmed) {
        return Err(MorphError::UnsupportedInflection(
            "lemma containing ZWJ/ZWNJ cannot be inflected".to_string(),
        ));
    }
    let lemma = normalize_nfc(raw_trimmed);
    if lemma.is_empty() {
        return Err(MorphError::EmptyInput);
    }
    if contains_joiner(&lemma) {
        return Err(MorphError::UnsupportedInflection(
            "lemma containing ZWJ/ZWNJ cannot be inflected".to_string(),
        ));
    }
    if lemma.len() > MAX_MORPH_INPUT_BYTES {
        return Err(MorphError::InputTooLong {
            bytes: lemma.len(),
            max_bytes: MAX_MORPH_INPUT_BYTES,
        });
    }
    if !crate::stem::is_tamil_token(&lemma) {
        return Err(MorphError::UnsupportedInflection(
            "non-Tamil lemma cannot be inflected".to_string(),
        ));
    }

    let features = normalize_features(&request.features)?;

    match request.pos {
        PosTag::Noun => {
            validate_nominal_features(PosTag::Noun, request.verb_class, &features)?;
            generate_noun(&lemma, &features)
        }
        PosTag::Pronoun => {
            validate_nominal_features(PosTag::Pronoun, request.verb_class, &features)?;
            generate_pronoun(&lemma, &features)
        }
        PosTag::Verb => {
            let construction = validate_verb_features(&features)?;
            generate_verb(&lemma, request.verb_class, construction, &features, lexicon)
        }
        other => Err(MorphError::UnsupportedInflection(format!(
            "generation does not support POS {}",
            pos_str(other)
        ))),
    }
}

fn pos_str(pos: PosTag) -> &'static str {
    match pos {
        PosTag::Noun => "noun",
        PosTag::Pronoun => "pronoun",
        PosTag::Verb => "verb",
        PosTag::Adjective => "adjective",
        PosTag::Adverb => "adverb",
        PosTag::Numeral => "numeral",
        PosTag::Postposition => "postposition",
        PosTag::Particle => "particle",
        PosTag::Conjunction => "conjunction",
        PosTag::Interjection => "interjection",
        PosTag::Unknown => "unknown",
    }
}

fn construction_str(c: VerbalConstruction) -> &'static str {
    match c {
        VerbalConstruction::SimpleFinite => "simple_finite",
        VerbalConstruction::PeriphrasticNegativeVillai => "periphrastic_negative_villai",
        VerbalConstruction::PeriphrasticNegativeMaattu => "periphrastic_negative_maattu",
        VerbalConstruction::NeuterNegativeAatu => "neuter_negative_aatu",
        VerbalConstruction::NonFinite => "non_finite",
        VerbalConstruction::ParticipialNoun => "participial_noun",
        VerbalConstruction::Imperative => "imperative",
        VerbalConstruction::Optative => "optative",
        VerbalConstruction::ModalAaku => "modal_aaku",
        VerbalConstruction::Defective => "defective",
        VerbalConstruction::AuxiliaryChain => "auxiliary_chain",
    }
}

fn subclass_str(s: VerbSubClass) -> &'static str {
    match s {
        VerbSubClass::Class1a => "class1a",
        VerbSubClass::Class1b => "class1b",
        VerbSubClass::Class1c => "class1c",
        VerbSubClass::Class2 => "class2",
        VerbSubClass::Class3 => "class3",
        VerbSubClass::Class4 => "class4",
        VerbSubClass::Class5aNn => "class5a_nn",
        VerbSubClass::Class5aN => "class5a_n",
        VerbSubClass::Class5b => "class5b",
        VerbSubClass::Class5c => "class5c",
        VerbSubClass::Class6 => "class6",
        VerbSubClass::Class7 => "class7",
    }
}

fn normalize_features(input: &GrammaticalFeatures) -> Result<GrammaticalFeatures, MorphError> {
    if input.clitics.len() > MAX_CLITIC_LAYERS {
        return Err(MorphError::IncompatibleFeatures(format!(
            "clitic count {} exceeds maximum {MAX_CLITIC_LAYERS}",
            input.clitics.len()
        )));
    }
    let mut f = input.clone();
    for s in &mut f.clitics {
        if contains_joiner(s) {
            return Err(MorphError::IncompatibleFeatures(
                "unlicensed clitic chain".to_string(),
            ));
        }
        *s = normalize_nfc(s.trim());
    }
    for s in &mut f.postpositions {
        if contains_joiner(s) {
            return Err(MorphError::IncompatibleFeatures(
                "postposition containing joiner is unsupported".to_string(),
            ));
        }
        *s = normalize_nfc(s.trim());
    }
    for s in &mut f.auxiliaries {
        if contains_joiner(s) {
            return Err(MorphError::IncompatibleFeatures(
                "auxiliary containing joiner is unsupported".to_string(),
            ));
        }
        *s = normalize_nfc(s.trim());
    }
    if let Some(nom) = &mut f.nominalizer {
        if contains_joiner(nom) {
            return Err(MorphError::IncompatibleFeatures(
                "nominalizer containing joiner is unsupported".to_string(),
            ));
        }
        *nom = normalize_nfc(nom.trim());
    }
    Ok(f)
}

fn validate_nominal_features(
    pos: PosTag,
    verb_class: Option<VerbSubClass>,
    f: &GrammaticalFeatures,
) -> Result<(), MorphError> {
    let label = pos_str(pos);
    if verb_class.is_some() || f.verb_class.is_some() {
        return Err(MorphError::IncompatibleFeatures(format!(
            "verb_class is not valid for {label}"
        )));
    }
    if f.verb_class_source.is_some() {
        return Err(MorphError::IncompatibleFeatures(format!(
            "verb_class_source is not valid for {label}"
        )));
    }
    if f.tense.is_some() {
        return Err(MorphError::IncompatibleFeatures(format!(
            "tense is not valid for {label}"
        )));
    }
    if f.polarity.is_some() {
        return Err(MorphError::IncompatibleFeatures(format!(
            "polarity is not valid for {label}"
        )));
    }
    if f.mood.is_some() {
        return Err(MorphError::IncompatibleFeatures(format!(
            "mood is not valid for {label}"
        )));
    }
    if f.png.is_some() {
        return Err(MorphError::IncompatibleFeatures(format!(
            "png is not valid for {label}"
        )));
    }
    if f.construction.is_some() {
        return Err(MorphError::IncompatibleFeatures(format!(
            "construction is not valid for {label}"
        )));
    }
    if f.nominalizer.is_some() {
        return Err(MorphError::IncompatibleFeatures(format!(
            "nominalizer is not valid for {label}"
        )));
    }
    if !f.auxiliaries.is_empty() {
        return Err(MorphError::IncompatibleFeatures(format!(
            "auxiliaries are not valid for {label}"
        )));
    }
    validate_case_and_number(f)?;
    Ok(())
}

fn validate_case_and_number(f: &GrammaticalFeatures) -> Result<(), MorphError> {
    let case = resolved_case(f)?;
    if case == Some(CaseTag::Vocative) && !f.postpositions.is_empty() {
        return Err(MorphError::IncompatibleFeatures(
            "postpositions are not valid with vocative case".to_string(),
        ));
    }
    if f.postpositions.len() > 1 {
        return Err(MorphError::IncompatibleFeatures(
            "multiple stacked postpositions are not supported".to_string(),
        ));
    }
    Ok(())
}

fn resolved_case(f: &GrammaticalFeatures) -> Result<Option<CaseTag>, MorphError> {
    if let (Some(c), Some(cn)) = (f.case, f.case_number) {
        if case_tag_number(c) != cn {
            return Err(MorphError::IncompatibleFeatures(format!(
                "case {:?} conflicts with case_number {cn}",
                c
            )));
        }
        return Ok(Some(c));
    }
    if let Some(c) = f.case {
        return Ok(Some(c));
    }
    if let Some(cn) = f.case_number {
        let c = match cn {
            1 => CaseTag::Nominative,
            2 => CaseTag::Accusative,
            3 => CaseTag::Instrumental,
            4 => CaseTag::Dative,
            5 => CaseTag::Ablative,
            6 => CaseTag::Genitive,
            7 => CaseTag::Locative,
            8 => CaseTag::Vocative,
            _ => {
                return Err(MorphError::IncompatibleFeatures(format!(
                    "invalid case_number {cn}"
                )));
            }
        };
        return Ok(Some(c));
    }
    Ok(None)
}

fn case_tag_number(c: CaseTag) -> u8 {
    match c {
        CaseTag::Nominative => 1,
        CaseTag::Accusative => 2,
        CaseTag::Instrumental | CaseTag::Sociative => 3,
        CaseTag::Dative => 4,
        CaseTag::Ablative => 5,
        CaseTag::Genitive => 6,
        CaseTag::Locative => 7,
        CaseTag::Vocative => 8,
    }
}

fn validate_verb_features(f: &GrammaticalFeatures) -> Result<VerbalConstruction, MorphError> {
    let construction = f.construction.ok_or_else(|| {
        MorphError::IncompatibleFeatures("verb generation requires construction".to_string())
    })?;
    let cstr = construction_str(construction);

    if construction != VerbalConstruction::ParticipialNoun {
        if f.case.is_some() {
            return Err(MorphError::IncompatibleFeatures(format!(
                "case is not valid for {cstr} verb"
            )));
        }
        if f.case_number.is_some() {
            return Err(MorphError::IncompatibleFeatures(format!(
                "case_number is not valid for {cstr} verb"
            )));
        }
        if f.number.is_some() {
            return Err(MorphError::IncompatibleFeatures(format!(
                "number is not valid for {cstr} verb"
            )));
        }
        if f.nominalizer.is_some() {
            return Err(MorphError::IncompatibleFeatures(format!(
                "nominalizer is not valid for {cstr} verb"
            )));
        }
        if !f.postpositions.is_empty() {
            return Err(MorphError::IncompatibleFeatures(format!(
                "postpositions are not valid for {cstr} verb"
            )));
        }
    }

    if construction != VerbalConstruction::AuxiliaryChain && !f.auxiliaries.is_empty() {
        return Err(MorphError::IncompatibleFeatures(format!(
            "auxiliaries are not valid for {cstr} verb"
        )));
    }

    if let Some(vc) = f.verb_class {
        if !(1..=7).contains(&vc.graul_class) {
            return Err(MorphError::IncompatibleFeatures(format!(
                "invalid graul_class {} (expected 1..=7)",
                vc.graul_class
            )));
        }
        if let Some(mc) = vc.madras_class {
            let valid_mc = if vc.irregular {
                mc == 13
            } else {
                (1..=12).contains(&mc)
            };
            if !valid_mc {
                return Err(MorphError::IncompatibleFeatures(format!(
                    "invalid madras_class {mc}"
                )));
            }
        }
        if let Some(sub) = vc.sub_class {
            if vc.irregular {
                return Err(MorphError::IncompatibleFeatures(
                    "irregular verb_class cannot specify sub_class".to_string(),
                ));
            }
            if let Some(exp) = class_from_subclass(sub) {
                if vc.graul_class != exp.graul_class
                    || vc
                        .madras_class
                        .is_some_and(|mc| exp.madras_class != Some(mc))
                {
                    return Err(MorphError::IncompatibleFeatures(format!(
                        "inconsistent verb_class {:?} for subclass {:?}",
                        vc, sub
                    )));
                }
            }
        }
    }

    match construction {
        VerbalConstruction::SimpleFinite => {
            if f.tense.is_none() {
                return Err(MorphError::IncompatibleFeatures(
                    "simple_finite verb requires tense".to_string(),
                ));
            }
            if matches!(f.polarity, Some(Polarity::Negative)) {
                return Err(MorphError::IncompatibleFeatures(
                    "simple_finite verb requires affirmative polarity".to_string(),
                ));
            }
            if !matches!(f.mood, None | Some(MoodTag::Finite)) {
                return Err(MorphError::IncompatibleFeatures(
                    "simple_finite verb requires finite mood".to_string(),
                ));
            }
            if f.png.is_none() {
                return Err(MorphError::IncompatibleFeatures(
                    "simple_finite verb requires png".to_string(),
                ));
            }
        }
        VerbalConstruction::PeriphrasticNegativeVillai => {
            if f.tense.is_some() {
                return Err(MorphError::IncompatibleFeatures(
                    "periphrastic_negative_villai leaves tense unspecified".to_string(),
                ));
            }
            if matches!(f.polarity, Some(Polarity::Affirmative)) {
                return Err(MorphError::IncompatibleFeatures(
                    "periphrastic_negative_villai requires negative polarity".to_string(),
                ));
            }
            if !matches!(f.mood, None | Some(MoodTag::Finite)) {
                return Err(MorphError::IncompatibleFeatures(
                    "periphrastic_negative_villai requires finite mood".to_string(),
                ));
            }
            if f.png.is_some() {
                return Err(MorphError::IncompatibleFeatures(
                    "periphrastic_negative_villai leaves png unspecified".to_string(),
                ));
            }
        }
        VerbalConstruction::PeriphrasticNegativeMaattu => {
            if matches!(f.tense, Some(TenseTag::Past | TenseTag::Present)) {
                return Err(MorphError::IncompatibleFeatures(
                    "periphrastic_negative_maattu only supports future/unspecified tense"
                        .to_string(),
                ));
            }
            if matches!(f.polarity, Some(Polarity::Affirmative)) {
                return Err(MorphError::IncompatibleFeatures(
                    "periphrastic_negative_maattu requires negative polarity".to_string(),
                ));
            }
            if !matches!(f.mood, None | Some(MoodTag::Finite)) {
                return Err(MorphError::IncompatibleFeatures(
                    "periphrastic_negative_maattu requires finite mood".to_string(),
                ));
            }
            if f.png.is_none() {
                return Err(MorphError::IncompatibleFeatures(
                    "periphrastic_negative_maattu requires png".to_string(),
                ));
            }
        }
        VerbalConstruction::NeuterNegativeAatu => {
            if matches!(f.tense, Some(TenseTag::Past | TenseTag::Present)) {
                return Err(MorphError::IncompatibleFeatures(
                    "neuter_negative_aatu only supports future/unspecified tense".to_string(),
                ));
            }
            if matches!(f.polarity, Some(Polarity::Affirmative)) {
                return Err(MorphError::IncompatibleFeatures(
                    "neuter_negative_aatu requires negative polarity".to_string(),
                ));
            }
            if !matches!(f.mood, None | Some(MoodTag::Finite)) {
                return Err(MorphError::IncompatibleFeatures(
                    "neuter_negative_aatu requires finite mood".to_string(),
                ));
            }
            if !matches!(f.png, None | Some(PngTag::ThirdSgNeut)) {
                return Err(MorphError::IncompatibleFeatures(
                    "neuter_negative_aatu only supports third_sg_neut".to_string(),
                ));
            }
        }
        VerbalConstruction::NonFinite => {
            if f.png.is_some() {
                return Err(MorphError::IncompatibleFeatures(
                    "non_finite verb leaves png unspecified".to_string(),
                ));
            }
            let mood = f.mood.ok_or_else(|| {
                MorphError::IncompatibleFeatures("non_finite verb requires mood".to_string())
            })?;
            match mood {
                MoodTag::Infinitive => {
                    if f.tense.is_some() || matches!(f.polarity, Some(Polarity::Negative)) {
                        return Err(MorphError::IncompatibleFeatures(
                            "infinitive leaves tense unspecified and affirmative".to_string(),
                        ));
                    }
                }
                MoodTag::Vinaiyecham => {
                    if let Some(tense) = f.tense {
                        if f.polarity == Some(Polarity::Negative) {
                            return Err(MorphError::IncompatibleFeatures(
                                "negative vinaiyecham leaves tense unspecified".to_string(),
                            ));
                        }
                        if tense != TenseTag::Past {
                            return Err(MorphError::IncompatibleFeatures(
                                "affirmative vinaiyecham requires past or unspecified tense"
                                    .to_string(),
                            ));
                        }
                    }
                }
                MoodTag::NegativeConditional => {
                    if f.tense.is_some() || matches!(f.polarity, Some(Polarity::Affirmative)) {
                        return Err(MorphError::IncompatibleFeatures(
                            "negative non-finite leaves tense unspecified and non-affirmative"
                                .to_string(),
                        ));
                    }
                }
                MoodTag::Conditional => {
                    if matches!(f.polarity, Some(Polarity::Negative)) {
                        return Err(MorphError::IncompatibleFeatures(
                            "affirmative conditional cannot be negative".to_string(),
                        ));
                    }
                    if matches!(f.tense, Some(TenseTag::Present | TenseTag::Future)) {
                        return Err(MorphError::IncompatibleFeatures(
                            "conditional requires past or unspecified tense".to_string(),
                        ));
                    }
                }
                MoodTag::Peyarecham => {
                    if matches!(f.polarity, Some(Polarity::Negative)) && f.tense.is_some() {
                        return Err(MorphError::IncompatibleFeatures(
                            "negative peyarecham leaves tense unspecified".to_string(),
                        ));
                    }
                    if !matches!(f.polarity, Some(Polarity::Negative)) && f.tense.is_none() {
                        return Err(MorphError::IncompatibleFeatures(
                            "affirmative peyarecham requires tense".to_string(),
                        ));
                    }
                }
                MoodTag::VerbalNoun => {
                    if f.tense.is_some() || matches!(f.polarity, Some(Polarity::Negative)) {
                        return Err(MorphError::IncompatibleFeatures(
                            "verbal_noun leaves tense unspecified and affirmative".to_string(),
                        ));
                    }
                }
                _ => {
                    return Err(MorphError::IncompatibleFeatures(
                        "unsupported mood for non_finite verb".to_string(),
                    ));
                }
            }
        }
        VerbalConstruction::ParticipialNoun => {
            validate_case_and_number(f)?;
            if !matches!(f.mood, None | Some(MoodTag::ParticipialNoun)) {
                return Err(MorphError::IncompatibleFeatures(
                    "participial_noun requires participial_noun mood".to_string(),
                ));
            }
            if matches!(f.polarity, Some(Polarity::Negative)) {
                if f.tense.is_some() {
                    return Err(MorphError::IncompatibleFeatures(
                        "negative participial_noun leaves tense unspecified".to_string(),
                    ));
                }
            } else if f.tense.is_none() {
                return Err(MorphError::IncompatibleFeatures(
                    "affirmative participial_noun requires tense".to_string(),
                ));
            }
            if f.nominalizer.is_none() && f.png.is_none() {
                return Err(MorphError::IncompatibleFeatures(
                    "participial_noun requires nominalizer or png".to_string(),
                ));
            }
        }
        VerbalConstruction::Imperative => {
            if f.tense.is_some() {
                return Err(MorphError::IncompatibleFeatures(
                    "imperative leaves tense unspecified".to_string(),
                ));
            }
            if !matches!(f.mood, None | Some(MoodTag::Imperative)) {
                return Err(MorphError::IncompatibleFeatures(
                    "imperative requires imperative mood".to_string(),
                ));
            }
            let png = f.png.unwrap_or(PngTag::SecondSg);
            if !matches!(png, PngTag::SecondSg | PngTag::SecondPl) {
                return Err(MorphError::IncompatibleFeatures(
                    "imperative only supports second_sg or second_pl png".to_string(),
                ));
            }
        }
        VerbalConstruction::Optative => {
            if f.tense.is_some()
                || f.png.is_some()
                || matches!(f.polarity, Some(Polarity::Negative))
                || !matches!(f.mood, None | Some(MoodTag::Optative))
            {
                return Err(MorphError::IncompatibleFeatures(
                    "invalid features for optative verb".to_string(),
                ));
            }
        }
        VerbalConstruction::ModalAaku => {
            if f.tense.is_some()
                || f.png.is_some()
                || matches!(f.polarity, Some(Polarity::Negative))
                || !matches!(f.mood, None | Some(MoodTag::Modal))
            {
                return Err(MorphError::IncompatibleFeatures(
                    "invalid features for modal_aaku verb".to_string(),
                ));
            }
        }
        VerbalConstruction::Defective => {}
        VerbalConstruction::AuxiliaryChain => {
            if f.auxiliaries.is_empty() || f.auxiliaries.len() > MAX_AUXILIARY_LAYERS {
                return Err(MorphError::IncompatibleFeatures(format!(
                    "auxiliary_chain requires 1..={MAX_AUXILIARY_LAYERS} auxiliaries"
                )));
            }
            if f.tense.is_none() {
                return Err(MorphError::IncompatibleFeatures(
                    "auxiliary_chain requires tense".to_string(),
                ));
            }
            if matches!(f.polarity, Some(Polarity::Negative)) {
                return Err(MorphError::IncompatibleFeatures(
                    "auxiliary_chain requires affirmative polarity".to_string(),
                ));
            }
            if !matches!(f.mood, None | Some(MoodTag::Finite)) {
                return Err(MorphError::IncompatibleFeatures(
                    "auxiliary_chain requires finite mood".to_string(),
                ));
            }
            if f.png.is_none() {
                return Err(MorphError::IncompatibleFeatures(
                    "auxiliary_chain requires png".to_string(),
                ));
            }
        }
    }

    Ok(construction)
}

/// Build surface string and exact UTF-8 byte & `Letters` unit offsets for each piece.
fn build_word(pieces: &[PieceSpec], raw_rules: &[&str]) -> Result<BuiltWord, MorphError> {
    if pieces.is_empty() {
        return Err(MorphError::IncompatibleFeatures(
            "empty morpheme sequence".to_string(),
        ));
    }

    let mut units: Vec<String> = Vec::new();
    struct Tracked {
        slot: MorphemeSlot,
        underlying: String,
        gloss: String,
        start_unit: usize,
        end_unit: usize,
        fused_left: bool,
        fused_right: bool,
    }

    let mut tracked: Vec<Tracked> = Vec::with_capacity(pieces.len());
    let mut extra_rules: Vec<&'static str> = Vec::new();
    let mut joins_used = 0usize;

    for piece in pieces {
        let piece_units: Vec<String> = Letters::new(&piece.raw).map(str::to_string).collect();
        if piece_units.is_empty() {
            return Err(MorphError::IncompatibleFeatures(format!(
                "empty surface piece for {:?}",
                piece.slot
            )));
        }

        let mut fused_left = false;
        let mut start_unit = units.len();
        let mut rest_idx = 0usize;

        if let Some(prev) = tracked.last_mut() {
            if let Some(prev_last) = units.last().cloned() {
                let first_unit = &piece_units[0];
                if is_mei(&prev_last) && is_independent_uyir(first_unit) {
                    if let Ok(fused) = compose_uyirmei(&prev_last, first_unit) {
                        if let Some(last_mut) = units.last_mut() {
                            *last_mut = fused;
                        }
                        prev.fused_right = true;
                        fused_left = true;
                        start_unit = units.len().saturating_sub(1);
                        rest_idx = 1;
                        extra_rules.push("nannool_204_udalmel_uyir");
                        joins_used += 1;
                    }
                }
            }
        }

        for u in piece_units.into_iter().skip(rest_idx) {
            units.push(u);
        }
        let end_unit = units.len();

        tracked.push(Tracked {
            slot: piece.slot,
            underlying: piece.underlying.clone(),
            gloss: piece.gloss.clone(),
            start_unit,
            end_unit,
            fused_left,
            fused_right: false,
        });
    }

    let surface = units.concat();
    let mut byte_offsets: Vec<usize> = Vec::with_capacity(units.len() + 1);
    byte_offsets.push(0);
    for u in &units {
        byte_offsets.push(byte_offsets.last().copied().unwrap_or(0) + u.len());
    }

    let mut segments = Vec::with_capacity(tracked.len());
    for tr in tracked {
        let start_byte = byte_offsets[tr.start_unit];
        let end_byte = byte_offsets[tr.end_unit];
        if tr.fused_left && tr.fused_right && (tr.end_unit - tr.start_unit) < 2 {
            return Err(MorphError::IncompatibleFeatures(
                "single-unit morpheme cannot fuse on both boundaries".to_string(),
            ));
        }
        segments.push(MorphemeSegment {
            slot: tr.slot,
            underlying: tr.underlying,
            surface: surface[start_byte..end_byte].to_string(),
            start_byte,
            end_byte,
            start_unit: tr.start_unit,
            end_unit: tr.end_unit,
            fused_left: tr.fused_left,
            fused_right: tr.fused_right,
            gloss: tr.gloss,
        });
    }

    let mut rules: Vec<String> = Vec::new();
    for &r in raw_rules {
        if !r.is_empty() && !rules.iter().any(|x| x == r) {
            rules.push(r.to_string());
        }
    }
    for r in extra_rules {
        if !rules.iter().any(|x| x == r) {
            rules.push(r.to_string());
        }
    }

    Ok(BuiltWord {
        surface,
        segments,
        rules,
        punarchi_joins_used: joins_used,
    })
}

fn punarchi_nominal_rules_ordered(raw: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let order = [
        "nannool_219_magara_nasal_assimilation",
        "nannool_219_magara_elision",
        "nannool_227_la_lla_stop_mutation",
        "nannool_227_la_lla_nasal_mutation",
        "nannool_183_du_ru_gemination",
        "nannool_244_chariyai_attu",
        "nannool_247_pronoun_naan_extended",
        "nannool_247_pronoun_oblique",
        "nannool_244_chariyai_in",
        "nannool_244_chariyai_arru",
        "nannool_244_chariyai_an",
        "nannool_164_kurriyalugaram_elision",
        "nannool_164_mutriyalugaram_elision",
        "nannool_205_thanikkuril_otru",
        "nannool_162_udambadumei_v",
        "nannool_162_udambadumei_y",
        "nannool_204_udalmel_uyir",
        "nannool_209_nna_na_vetrumai_stop",
        "nannool_165_valimigal",
        "nannool_224_ya_ra_zha_valimigal",
    ];
    for rule in order {
        if raw.iter().any(|r| r == rule) && seen.insert(rule) {
            out.push(rule.to_string());
        }
    }
    for r in raw {
        if !r.is_empty() && r != "nannool_153_iyalbu_passthrough" && seen.insert(r.as_str()) {
            out.push(r.clone());
        }
    }
    out
}

fn punarchi_verbal_rules_ordered(raw: &[String], is_chain: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let chain_order = [
        "nannool_164_kurriyalugaram_elision",
        "nannool_164_mutriyalugaram_elision",
        "nannool_205_thanikkuril_otru",
        "nannool_162_udambadumei_v",
        "nannool_162_udambadumei_y",
        "nannool_165_valimigal",
        "nannool_224_ya_ra_zha_valimigal",
        "nannool_227_la_lla_stop_mutation",
        "nannool_227_la_lla_nasal_mutation",
        "nannool_204_udalmel_uyir",
    ];
    let single_order = [
        "nannool_164_kurriyalugaram_elision",
        "nannool_164_mutriyalugaram_elision",
        "nannool_205_thanikkuril_otru",
        "nannool_162_udambadumei_v",
        "nannool_162_udambadumei_y",
        "nannool_165_valimigal",
        "nannool_224_ya_ra_zha_valimigal",
        "nannool_204_udalmel_uyir",
        "nannool_227_la_lla_stop_mutation",
        "nannool_227_la_lla_nasal_mutation",
    ];
    let order = if is_chain {
        &chain_order[..]
    } else {
        &single_order[..]
    };
    for &rule in order {
        if raw.iter().any(|r| r == rule) && seen.insert(rule) {
            out.push(rule.to_string());
        }
    }
    for r in raw {
        if !r.is_empty() && r != "nannool_153_iyalbu_passthrough" && seen.insert(r.as_str()) {
            out.push(r.clone());
        }
    }
    out
}

fn find_usable_clitic(form: &str) -> Option<RuleRow> {
    CLITIC
        .iter()
        .copied()
        .find(|row| row.text("form") == Some(form) && row.flag("analysis_only") != Some(true))
}

/// Validate a sequence of clitics against `CLITIC` table rules and attach them onto `pieces`.
fn validate_and_attach_clitics(
    clitics: &[String],
    host: CliticHost,
    is_vocative: bool,
    last_case: Option<CaseTag>,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins_used: &mut usize,
) -> Result<(), MorphError> {
    if clitics.is_empty() {
        return Ok(());
    }
    if is_vocative {
        return Err(MorphError::IncompatibleFeatures(
            "clitics are not valid on vocative case".to_string(),
        ));
    }

    let mut prev_id: Option<&str> = None;
    for clitic_form in clitics {
        let row = find_usable_clitic(clitic_form).ok_or_else(|| {
            MorphError::IncompatibleFeatures("unlicensed clitic chain".to_string())
        })?;
        let cid = row.text("id").ok_or_else(|| {
            MorphError::IncompatibleFeatures("unlicensed clitic chain".to_string())
        })?;

        if !clitic_allows_host(row, host) {
            return Err(MorphError::IncompatibleFeatures(
                "unlicensed clitic chain".to_string(),
            ));
        }
        if let Some(prev) = prev_id {
            if !clitic_allows_inner(cid, prev) {
                return Err(MorphError::IncompatibleFeatures(
                    "unlicensed clitic chain".to_string(),
                ));
            }
        }

        let gloss = row.text("tag").unwrap_or("clitic").to_string();
        let prev_surface_full = reconstruct_surface(pieces)?;

        attach_clitic_piece(
            clitic_form,
            &gloss,
            last_case.filter(|_| prev_id.is_none()),
            &prev_surface_full,
            pieces,
            rules,
            joins_used,
        )?;
        prev_id = Some(cid);
    }
    Ok(())
}

fn clitic_allows_host(row: RuleRow, host: CliticHost) -> bool {
    let host_str = host.as_str();
    if row.texts("blocked_hosts").any(|b| b == host_str) {
        return false;
    }
    let mut any_allowed = false;
    for a in row.texts("allowed_hosts") {
        any_allowed = true;
        if a == host_str {
            return true;
        }
    }
    !any_allowed
}

fn attach_clitic_piece(
    clitic_surface: &str,
    gloss: &str,
    host_case: Option<CaseTag>,
    current_surface: &str,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins_used: &mut usize,
) -> Result<(), MorphError> {
    let first_clitic_unit = Letters::new(clitic_surface).next().unwrap_or("");
    let last_host_unit = Letters::new(current_surface).last().unwrap_or("");

    if is_independent_uyir(first_clitic_unit) {
        if is_mei(last_host_unit) {
            if is_thanikkuril_otru(current_surface) {
                let mut prev = pieces.pop().ok_or_else(|| {
                    MorphError::IncompatibleFeatures("missing host segment".to_string())
                })?;
                prev.raw.push_str(last_host_unit);
                pieces.push(prev);
                rules.push("nannool_205_thanikkuril_otru".to_string());
                *joins_used += 1;
            }
            pieces.push(PieceSpec::new(
                MorphemeSlot::Clitic,
                clitic_surface,
                clitic_surface,
                gloss,
            ));
            return Ok(());
        }

        if let Ok(parts) = split_uyirmei(last_host_unit) {
            if parts.uyir == "\u{0B89}" && classify_ugaram(current_surface).is_kurriyalugaram() {
                let mut prev = pieces.pop().ok_or_else(|| {
                    MorphError::IncompatibleFeatures("missing host segment".to_string())
                })?;
                let strip_len = last_host_unit.len();
                let new_len = prev.raw.len().saturating_sub(strip_len);
                prev.raw.truncate(new_len);
                prev.raw.push_str(&parts.mei);
                pieces.push(prev);
                rules.push("nannool_164_kurriyalugaram_elision".to_string());
                *joins_used += 1;
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Clitic,
                    clitic_surface,
                    clitic_surface,
                    gloss,
                ));
                return Ok(());
            }

            let ctx = PunarchiContext {
                relation: GrammaticalRelation::Alvazhi,
                subtype: None,
                lexical_class: None,
                poetic: false,
            };
            if let Ok(joined) =
                punarchi_join(current_surface, clitic_surface, &ctx, PUNARCHI_PROFILE)
            {
                for step in &joined.steps {
                    let rn = step.rule_id.as_str();
                    if rn == "nannool_162_udambadumei_y" {
                        pieces.push(PieceSpec::new(
                            MorphemeSlot::Sandhi,
                            "\u{0BAF}\u{0BCD}",
                            "\u{0BAF}\u{0BCD}",
                            "udambadumei_y",
                        ));
                        rules.push(rn.to_string());
                        *joins_used += 1;
                        pieces.push(PieceSpec::new(
                            MorphemeSlot::Clitic,
                            clitic_surface,
                            clitic_surface,
                            gloss,
                        ));
                        return Ok(());
                    } else if rn == "nannool_162_udambadumei_v" {
                        pieces.push(PieceSpec::new(
                            MorphemeSlot::Sandhi,
                            "\u{0BB5}\u{0BCD}",
                            "\u{0BB5}\u{0BCD}",
                            "udambadumei_v",
                        ));
                        rules.push(rn.to_string());
                        *joins_used += 1;
                        pieces.push(PieceSpec::new(
                            MorphemeSlot::Clitic,
                            clitic_surface,
                            clitic_surface,
                            gloss,
                        ));
                        return Ok(());
                    }
                }
            }
        }

        if let Some((g_mei, g_gloss, g_rule)) = glide_for_vowel_unit(last_host_unit) {
            pieces.push(PieceSpec::new(MorphemeSlot::Sandhi, g_mei, g_mei, g_gloss));
            rules.push(g_rule.to_string());
            *joins_used += 1;
        }
        pieces.push(PieceSpec::new(
            MorphemeSlot::Clitic,
            clitic_surface,
            clitic_surface,
            gloss,
        ));
        return Ok(());
    }

    if matches!(host_case, Some(CaseTag::Accusative | CaseTag::Dative)) {
        if let Ok(parts) = split_uyirmei(first_clitic_unit) {
            if is_vallinam_mei(&parts.mei) {
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Sandhi,
                    &parts.mei,
                    &parts.mei,
                    "valimigal",
                ));
                rules.push("nannool_165_valimigal".to_string());
                *joins_used += 1;
            }
        }
    }

    pieces.push(PieceSpec::new(
        MorphemeSlot::Clitic,
        clitic_surface,
        clitic_surface,
        gloss,
    ));
    Ok(())
}

fn ugaram_elision_rule_for_word(word: &str) -> &'static str {
    if classify_ugaram(word).is_kurriyalugaram() {
        "nannool_164_kurriyalugaram_elision"
    } else {
        "nannool_164_mutriyalugaram_elision"
    }
}

fn elide_trailing_u_on_last_piece(
    current_surface: &str,
    pieces: &mut [PieceSpec],
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<bool, MorphError> {
    let last_u = Letters::new(current_surface).last().unwrap_or("");
    let Ok(parts) = split_uyirmei(last_u) else {
        return Ok(false);
    };
    if parts.uyir != "\u{0B89}" {
        return Ok(false);
    }
    let Some(prev) = pieces.last_mut() else {
        return Err(MorphError::IncompatibleFeatures(
            "missing host segment".to_string(),
        ));
    };
    let keep = prev.raw.len().saturating_sub(last_u.len());
    prev.raw.truncate(keep);
    prev.raw.push_str(&parts.mei);
    rules.push(ugaram_elision_rule_for_word(current_surface).to_string());
    *joins += 1;
    Ok(true)
}

fn glide_for_vowel_unit(unit: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match fast_unit_vowel_nfc(unit)? {
        "\u{0B87}" | "\u{0B88}" | "\u{0B90}" | "\u{0B8F}" => Some((
            "\u{0BAF}\u{0BCD}",
            "udambadumei_y",
            "nannool_162_udambadumei_y",
        )),
        "\u{0B85}" | "\u{0B86}" | "\u{0B89}" | "\u{0B8A}" | "\u{0B8E}" | "\u{0B92}"
        | "\u{0B93}" | "\u{0B94}" => Some((
            "\u{0BB5}\u{0BCD}",
            "udambadumei_v",
            "nannool_162_udambadumei_v",
        )),
        _ => None,
    }
}

fn reconstruct_surface(pieces: &[PieceSpec]) -> Result<String, MorphError> {
    let built = build_word(pieces, &[])?;
    Ok(built.surface)
}

// ---------------------------------------------------------------------------
// Nominal generation (Nouns & Pronouns)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum ObliqueKind {
    AmToAttu,
    StrongTuRru,
    None,
}

fn generate_noun(lemma: &str, f: &GrammaticalFeatures) -> Result<GenerateResult, MorphError> {
    let number = f.number.unwrap_or(NumberTag::Singular);
    let case = resolved_case(f)?.unwrap_or(CaseTag::Nominative);

    let mut variants = if number == NumberTag::Plural {
        build_noun_plural_variants(lemma, case, f)?
    } else {
        build_noun_singular_variants(lemma, case, f)?
    };

    if variants.is_empty() {
        return Err(MorphError::IncompatibleFeatures(format!(
            "cannot inflect noun {lemma} for requested features"
        )));
    }

    let mut primary = variants.remove(0);
    primary.rules = punarchi_nominal_rules_ordered(&primary.rules);
    if primary.punarchi_joins_used > MAX_PUNARCHI_JOINS {
        return Err(MorphError::IncompatibleFeatures(format!(
            "punarchi join cap exceeded: {} > {MAX_PUNARCHI_JOINS}",
            primary.punarchi_joins_used
        )));
    }

    let mut alternatives: Vec<String> = Vec::new();
    let mut truncated = false;
    for alt in variants {
        if alt.punarchi_joins_used > MAX_PUNARCHI_JOINS {
            truncated = true;
        } else if alt.surface != primary.surface && !alternatives.contains(&alt.surface) {
            alternatives.push(alt.surface);
        }
    }

    Ok(GenerateResult {
        profile: MorphProfile::SenthamizhV1,
        surface: primary.surface,
        alternatives,
        truncated,
        segments: primary.segments,
        punarchi_rules: primary.rules,
        verb_class_used: None,
        verb_class_source: None,
    })
}

fn build_noun_singular_variants(
    lemma: &str,
    case: CaseTag,
    f: &GrammaticalFeatures,
) -> Result<Vec<BuiltWord>, MorphError> {
    let postp = f.postpositions.first().map(String::as_str);

    if case == CaseTag::Nominative && postp.is_none() {
        let mut pieces = vec![PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root")];
        let mut rules = Vec::new();
        let mut joins = 0;
        validate_and_attach_clitics(
            &f.clitics,
            CliticHost::Noun,
            false,
            Some(CaseTag::Nominative),
            &mut pieces,
            &mut rules,
            &mut joins,
        )?;
        let mut built = build_word(&pieces, &[])?;
        built.rules.extend(rules);
        built.punarchi_joins_used += joins;
        return Ok(vec![built]);
    }

    if case == CaseTag::Vocative {
        let (mut pieces, mut rules, mut joins) = build_vocative_noun_base(lemma)?;
        validate_and_attach_clitics(
            &f.clitics,
            CliticHost::Noun,
            true,
            Some(CaseTag::Vocative),
            &mut pieces,
            &mut rules,
            &mut joins,
        )?;
        let mut built = build_word(&pieces, &[])?;
        built.rules.extend(rules);
        built.punarchi_joins_used += joins;
        return Ok(vec![built]);
    }

    let mut results: Vec<BuiltWord> = Vec::new();

    if let Some(pp) = postp {
        let (_pp_row, pp_gloss, governs) = validate_postposition_government(pp, case, false)?;
        if governs == "oblique" && matches!(case, CaseTag::Nominative | CaseTag::Genitive) {
            let vowel_follows = is_independent_uyir(Letters::new(pp).next().unwrap_or(""));
            let (mut pieces, mut rules, mut joins) = if case == CaseTag::Genitive {
                let (mut p, mut r, ob_kind, mut j) = build_singular_oblique_stem(lemma, true)?;
                p.push(PieceSpec::new(
                    MorphemeSlot::Case,
                    "\u{0B87}\u{0BA9}\u{0BCD}",
                    "\u{0B87}\u{0BA9}\u{0BCD}",
                    "genitive",
                ));
                if ob_kind != ObliqueKind::None {
                    r.push("nannool_244_chariyai_in".to_string());
                    j += 1;
                }
                (p, r, j)
            } else {
                let (p, r, _, j) = build_singular_oblique_stem(lemma, vowel_follows)?;
                (p, r, j)
            };
            if case == CaseTag::Genitive {
                attach_postposition_pieces(
                    pp,
                    &pp_gloss,
                    false,
                    &mut pieces,
                    &mut rules,
                    &mut joins,
                )?;
            } else {
                pieces.push(PieceSpec::new(MorphemeSlot::Postposition, pp, pp, pp_gloss));
            }
            validate_and_attach_clitics(
                &f.clitics,
                CliticHost::Noun,
                false,
                None,
                &mut pieces,
                &mut rules,
                &mut joins,
            )?;
            let mut built = build_word(&pieces, &[])?;
            built.rules.extend(rules);
            built.punarchi_joins_used += joins;
            results.push(built);
            return Ok(results);
        }
        if case == CaseTag::Nominative {
            let (mut pieces, mut rules, mut joins) = prepare_vowel_attachment_base(lemma, pp)?;
            pieces.push(PieceSpec::new(MorphemeSlot::Postposition, pp, pp, pp_gloss));
            validate_and_attach_clitics(
                &f.clitics,
                CliticHost::Noun,
                false,
                None,
                &mut pieces,
                &mut rules,
                &mut joins,
            )?;
            let mut built = build_word(&pieces, &[])?;
            built.rules.extend(rules);
            built.punarchi_joins_used += joins;
            results.push(built);
            return Ok(results);
        }

        let case_plans = noun_singular_case_plans(lemma, case)?;
        for mut plan in case_plans {
            attach_postposition_pieces(
                pp,
                &pp_gloss,
                matches!(case, CaseTag::Accusative | CaseTag::Dative),
                &mut plan.pieces,
                &mut plan.rules,
                &mut plan.joins,
            )?;
            validate_and_attach_clitics(
                &f.clitics,
                CliticHost::Noun,
                false,
                None,
                &mut plan.pieces,
                &mut plan.rules,
                &mut plan.joins,
            )?;
            let mut built = build_word(&plan.pieces, &[])?;
            built.rules.extend(plan.rules);
            built.punarchi_joins_used += plan.joins;
            results.push(built);
        }
        return Ok(results);
    }

    let case_plans = noun_singular_case_plans(lemma, case)?;
    for plan in case_plans {
        let mut pieces = plan.pieces;
        let mut rules = plan.rules;
        let mut joins = plan.joins;
        validate_and_attach_clitics(
            &f.clitics,
            CliticHost::Noun,
            false,
            Some(case),
            &mut pieces,
            &mut rules,
            &mut joins,
        )?;
        let mut built = build_word(&pieces, &[])?;
        built.rules.extend(rules);
        built.punarchi_joins_used += joins;
        results.push(built);
    }
    Ok(results)
}

struct CasePlan {
    pieces: Vec<PieceSpec>,
    rules: Vec<String>,
    joins: usize,
}

fn build_vocative_noun_base(
    lemma: &str,
) -> Result<(Vec<PieceSpec>, Vec<String>, usize), MorphError> {
    let (mut pieces, rules, joins) = prepare_vowel_attachment_base(lemma, "\u{0B8F}")?;
    pieces.push(PieceSpec::new(
        MorphemeSlot::Case,
        "\u{0B8F}",
        "\u{0B8F}",
        "vocative",
    ));
    Ok((pieces, rules, joins))
}

fn prepare_vowel_attachment_base(
    lemma: &str,
    suffix: &str,
) -> Result<(Vec<PieceSpec>, Vec<String>, usize), MorphError> {
    let mut pieces = vec![PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root")];
    let mut rules = Vec::new();
    let mut joins = 0;

    let first_u = Letters::new(suffix).next().unwrap_or("");
    if !is_independent_uyir(first_u) {
        return Ok((pieces, rules, joins));
    }

    let last_u = Letters::new(lemma).last().unwrap_or("");
    if is_mei(last_u) {
        if is_thanikkuril_otru(lemma) {
            pieces[0].raw.push_str(last_u);
            rules.push("nannool_205_thanikkuril_otru".to_string());
            joins += 1;
        }
        return Ok((pieces, rules, joins));
    }

    if let Ok(parts) = split_uyirmei(last_u) {
        // Nannul 164 also elides the full `உ` of a closed noun list (`கதவு` -> `கதவை`).
        let elides_mutriyalugaram = in_closed_class("mutriyalugaram_elision_stems", lemma)
            && tables::pronoun(lemma).is_none();
        if parts.uyir == "\u{0B89}"
            && (elides_mutriyalugaram || classify_ugaram(lemma).is_kurriyalugaram())
        {
            let keep = lemma.len().saturating_sub(last_u.len());
            pieces[0].raw.truncate(keep);
            pieces[0].raw.push_str(&parts.mei);
            rules.push(ugaram_elision_rule_for_word(lemma).to_string());
            joins += 1;
            return Ok((pieces, rules, joins));
        }
    }

    if let Some((g_mei, g_gloss, g_rule)) = glide_for_vowel_unit(last_u) {
        pieces.push(PieceSpec::new(MorphemeSlot::Sandhi, g_mei, g_mei, g_gloss));
        rules.push(g_rule.to_string());
        joins += 1;
    }

    Ok((pieces, rules, joins))
}

fn build_singular_oblique_stem(
    lemma: &str,
    vowel_follows: bool,
) -> Result<(Vec<PieceSpec>, Vec<String>, ObliqueKind, usize), MorphError> {
    if let Some(stem_without_m) = lemma.strip_suffix("\u{0BAE}\u{0BCD}") {
        if ends_with_akaram_m(stem_without_m) && !is_am_oblique_exception(lemma) {
            let pieces = vec![
                PieceSpec::new(MorphemeSlot::Pakuti, lemma, stem_without_m, "root"),
                PieceSpec::new(
                    MorphemeSlot::Chariyai,
                    "\u{0B85}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BC1}",
                    if vowel_follows {
                        "\u{0BA4}\u{0BCD}\u{0BA4}\u{0BCD}"
                    } else {
                        "\u{0BA4}\u{0BCD}\u{0BA4}\u{0BC1}"
                    },
                    "am_to_attu",
                ),
            ];
            let rules = vec!["nannool_244_chariyai_attu".to_string()];
            return Ok((pieces, rules, ObliqueKind::AmToAttu, 1));
        }
    }

    if let Some(ob) = check_tu_ru_oblique(lemma, vowel_follows) {
        return Ok(ob);
    }

    if vowel_follows {
        let (pieces, rules, joins) = prepare_vowel_attachment_base(lemma, "\u{0B85}")?;
        Ok((pieces, rules, ObliqueKind::None, joins))
    } else {
        Ok((
            vec![PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root")],
            Vec::new(),
            ObliqueKind::None,
            0,
        ))
    }
}

fn ends_with_akaram_m(stem_without_m: &str) -> bool {
    if let Some(last) = Letters::new(stem_without_m).last() {
        if let Ok(parts) = split_uyirmei(last) {
            return parts.uyir == "\u{0B85}";
        }
    }
    false
}

fn is_am_oblique_exception(lemma: &str) -> bool {
    if Letters::new(lemma).count() <= 2 {
        return true;
    }
    for row in OBLIQUE_RULE {
        if row.text("pattern") == Some("am_to_attu") && row.texts("exceptions").any(|e| e == lemma)
        {
            return true;
        }
    }
    false
}

fn check_tu_ru_oblique(
    lemma: &str,
    vowel_follows: bool,
) -> Option<(Vec<PieceSpec>, Vec<String>, ObliqueKind, usize)> {
    let last_u = Letters::new(lemma).last()?;
    if last_u != "\u{0B9F}\u{0BC1}" && last_u != "\u{0BB1}\u{0BC1}" {
        return None;
    }
    let stem = &lemma[..lemma.len() - last_u.len()];
    let prev_u = Letters::new(stem).last()?;
    if is_mei(prev_u) {
        return None;
    }

    if !matches!(
        classify_ugaram(lemma),
        tamil_punarchi::UgaramClass::NedilThodar | tamil_punarchi::UgaramClass::UyirThodar
    ) {
        return None;
    }

    let pattern = if last_u == "\u{0B9F}\u{0BC1}" {
        "tu_to_ttu"
    } else {
        "ru_to_rru"
    };
    for row in OBLIQUE_RULE {
        if row.text("pattern") == Some(pattern) && row.texts("exceptions").any(|e| e == lemma) {
            return None;
        }
    }

    let (underlying, raw_ob, gloss) = if last_u == "\u{0B9F}\u{0BC1}" {
        (
            "\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}",
            if vowel_follows {
                "\u{0B9F}\u{0BCD}\u{0B9F}\u{0BCD}"
            } else {
                "\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}"
            },
            "tu_to_ttu",
        )
    } else {
        (
            "\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}",
            if vowel_follows {
                "\u{0BB1}\u{0BCD}\u{0BB1}\u{0BCD}"
            } else {
                "\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}"
            },
            "ru_to_rru",
        )
    };

    let pieces = vec![
        PieceSpec::new(MorphemeSlot::Pakuti, lemma, stem, "root"),
        PieceSpec::new(MorphemeSlot::Oblique, underlying, raw_ob, gloss),
    ];
    let rules = vec!["nannool_183_du_ru_gemination".to_string()];
    Some((pieces, rules, ObliqueKind::StrongTuRru, 1))
}

fn noun_singular_case_plans(lemma: &str, case: CaseTag) -> Result<Vec<CasePlan>, MorphError> {
    let mut plans = Vec::new();
    match case {
        CaseTag::Accusative => {
            let (mut pieces, rules, ob_kind, joins) = build_singular_oblique_stem(lemma, true)?;
            pieces.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B90}",
                "\u{0B90}",
                "accusative",
            ));
            plans.push(CasePlan {
                pieces,
                rules,
                joins,
            });
            if ob_kind == ObliqueKind::AmToAttu {
                let (mut alt_p, mut alt_r, _, alt_j) = build_singular_oblique_stem(lemma, true)?;
                alt_p.push(PieceSpec::new(
                    MorphemeSlot::Chariyai,
                    "\u{0B87}\u{0BA9}\u{0BCD}",
                    "\u{0B87}\u{0BA9}\u{0BCD}",
                    "chariyai_in",
                ));
                alt_p.push(PieceSpec::new(
                    MorphemeSlot::Case,
                    "\u{0B90}",
                    "\u{0B90}",
                    "accusative",
                ));
                alt_r.push("nannool_244_chariyai_in".to_string());
                plans.push(CasePlan {
                    pieces: alt_p,
                    rules: alt_r,
                    joins: alt_j + 1,
                });
            }
        }
        CaseTag::Instrumental => {
            let (mut pieces, rules, ob_kind, joins) = build_singular_oblique_stem(lemma, true)?;
            pieces.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B86}\u{0BB2}\u{0BCD}",
                "\u{0B86}\u{0BB2}\u{0BCD}",
                "instrumental",
            ));
            plans.push(CasePlan {
                pieces,
                rules,
                joins,
            });
            if ob_kind == ObliqueKind::AmToAttu {
                let (mut alt_p, mut alt_r, _, alt_j) = build_singular_oblique_stem(lemma, true)?;
                alt_p.push(PieceSpec::new(
                    MorphemeSlot::Chariyai,
                    "\u{0B87}\u{0BA9}\u{0BCD}",
                    "\u{0B87}\u{0BA9}\u{0BCD}",
                    "chariyai_in",
                ));
                alt_p.push(PieceSpec::new(
                    MorphemeSlot::Case,
                    "\u{0B86}\u{0BB2}\u{0BCD}",
                    "\u{0B86}\u{0BB2}\u{0BCD}",
                    "instrumental",
                ));
                alt_r.push("nannool_244_chariyai_in".to_string());
                plans.push(CasePlan {
                    pieces: alt_p,
                    rules: alt_r,
                    joins: alt_j + 1,
                });
            }
        }
        CaseTag::Sociative => {
            let (mut p1, r1, _, j1) = build_singular_oblique_stem(lemma, true)?;
            p1.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B93}\u{0B9F}\u{0BC1}",
                "\u{0B93}\u{0B9F}\u{0BC1}",
                "sociative",
            ));
            plans.push(CasePlan {
                pieces: p1,
                rules: r1,
                joins: j1,
            });
            let (mut p2, r2, _, j2) = build_singular_oblique_stem(lemma, true)?;
            p2.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B89}\u{0B9F}\u{0BA9}\u{0BCD}",
                "\u{0B89}\u{0B9F}\u{0BA9}\u{0BCD}",
                "sociative",
            ));
            plans.push(CasePlan {
                pieces: p2,
                rules: r2,
                joins: j2,
            });
        }
        CaseTag::Dative => {
            let (mut pieces, mut rules, ob_kind, mut joins) =
                build_singular_oblique_stem(lemma, true)?;
            match ob_kind {
                ObliqueKind::AmToAttu | ObliqueKind::StrongTuRru => {
                    pieces.push(PieceSpec::new(
                        MorphemeSlot::Chariyai,
                        "\u{0B87}\u{0BA9}\u{0BCD}",
                        "\u{0B87}\u{0BB1}\u{0BCD}",
                        "chariyai_in",
                    ));
                    pieces.push(PieceSpec::new(
                        MorphemeSlot::Case,
                        "\u{0B95}\u{0BC1}",
                        "\u{0B95}\u{0BC1}",
                        "dative",
                    ));
                    rules.push("nannool_244_chariyai_in".to_string());
                    rules.push("nannool_209_nna_na_vetrumai_stop".to_string());
                    joins += 2;
                    plans.push(CasePlan {
                        pieces,
                        rules,
                        joins,
                    });

                    let (mut alt_p, alt_r, _, alt_j) = build_singular_oblique_stem(lemma, true)?;
                    alt_p.push(PieceSpec::new(
                        MorphemeSlot::Case,
                        "\u{0B89}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
                        "\u{0B89}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
                        "dative",
                    ));
                    plans.push(CasePlan {
                        pieces: alt_p,
                        rules: alt_r,
                        joins: alt_j,
                    });
                }
                ObliqueKind::None => {
                    let last_u = Letters::new(lemma).last().unwrap_or("");
                    if is_eligible_for_direct_kku(last_u) {
                        let direct_pieces = vec![
                            PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"),
                            PieceSpec::new(
                                MorphemeSlot::Case,
                                "\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
                                "\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
                                "dative",
                            ),
                        ];
                        let rule = if last_u == "\u{0BAF}\u{0BCD}" {
                            "nannool_224_ya_ra_zha_valimigal"
                        } else {
                            "nannool_165_valimigal"
                        };
                        plans.push(CasePlan {
                            pieces: direct_pieces,
                            rules: vec![rule.to_string()],
                            joins: 1,
                        });
                    } else {
                        pieces.push(PieceSpec::new(
                            MorphemeSlot::Case,
                            "\u{0B89}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
                            "\u{0B89}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
                            "dative",
                        ));
                        plans.push(CasePlan {
                            pieces,
                            rules,
                            joins,
                        });
                    }
                }
            }
        }
        CaseTag::Ablative => {
            let (mut pieces, rules, _, joins) = build_singular_oblique_stem(lemma, true)?;
            pieces.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B87}\u{0BB2}\u{0BCD}",
                "\u{0B87}\u{0BB2}\u{0BCD}",
                "locative",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Postposition,
                "\u{0B87}\u{0BB0}\u{0BC1}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}",
                "\u{0B87}\u{0BB0}\u{0BC1}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}",
                "from",
            ));
            plans.push(CasePlan {
                pieces,
                rules,
                joins,
            });
        }
        CaseTag::Genitive => {
            let (mut pieces, mut rules, ob_kind, mut joins) =
                build_singular_oblique_stem(lemma, true)?;
            pieces.push(PieceSpec::new(
                MorphemeSlot::Chariyai,
                "\u{0B87}\u{0BA9}\u{0BCD}",
                "\u{0B87}\u{0BA9}\u{0BCD}",
                "chariyai_in",
            ));
            rules.push("nannool_244_chariyai_in".to_string());
            joins += 1;
            pieces.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B89}\u{0B9F}\u{0BC8}\u{0BAF}",
                "\u{0B89}\u{0B9F}\u{0BC8}\u{0BAF}",
                "genitive",
            ));
            plans.push(CasePlan {
                pieces,
                rules,
                joins,
            });

            let (mut alt_p, mut alt_r, _, alt_j) = build_singular_oblique_stem(lemma, true)?;
            alt_p.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B87}\u{0BA9}\u{0BCD}",
                "\u{0B87}\u{0BA9}\u{0BCD}",
                "genitive",
            ));
            if ob_kind != ObliqueKind::None {
                alt_r.push("nannool_244_chariyai_in".to_string());
            }
            plans.push(CasePlan {
                pieces: alt_p,
                rules: alt_r,
                joins: alt_j,
            });
        }
        CaseTag::Locative => {
            let (mut pieces, rules, _, joins) = build_singular_oblique_stem(lemma, true)?;
            pieces.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B87}\u{0BB2}\u{0BCD}",
                "\u{0B87}\u{0BB2}\u{0BCD}",
                "locative",
            ));
            plans.push(CasePlan {
                pieces,
                rules,
                joins,
            });
        }
        CaseTag::Nominative | CaseTag::Vocative => unreachable!(),
    }
    Ok(plans)
}

/// `க்கு` attaches directly after `ய்`, a front vowel, and the `வு` of `அறிவு` (`அறிவுக்கு`).
fn is_eligible_for_direct_kku(last_u: &str) -> bool {
    if matches!(last_u, "\u{0BAF}\u{0BCD}" | "\u{0BB5}\u{0BC1}") {
        return true;
    }
    matches!(
        fast_unit_vowel_nfc(last_u),
        Some("\u{0B87}" | "\u{0B88}" | "\u{0B8F}" | "\u{0B90}")
    )
}

fn build_noun_plural_variants(
    lemma: &str,
    case: CaseTag,
    f: &GrammaticalFeatures,
) -> Result<Vec<BuiltWord>, MorphError> {
    let postp = f.postpositions.first().map(String::as_str);
    let plural_stems = nominal_plural_stems(lemma)?;
    let mut results = Vec::new();

    for (base_pieces, base_rules, base_joins) in plural_stems {
        let mut stem_plans: Vec<CasePlan> = Vec::new();
        if let Some(pp) = postp {
            let (_pp_row, pp_gloss, governs) = validate_postposition_government(pp, case, true)?;
            if governs == "oblique" && case == CaseTag::Genitive {
                let mut p = base_pieces;
                let mut r = base_rules;
                let mut j = base_joins;
                p.push(PieceSpec::new(
                    MorphemeSlot::Case,
                    "\u{0B87}\u{0BA9}\u{0BCD}",
                    "\u{0B87}\u{0BA9}\u{0BCD}",
                    "genitive",
                ));
                attach_postposition_pieces(pp, &pp_gloss, false, &mut p, &mut r, &mut j)?;
                stem_plans.push(CasePlan {
                    pieces: p,
                    rules: r,
                    joins: j,
                });
            } else if case == CaseTag::Nominative {
                let mut p = base_pieces;
                let mut r = base_rules;
                let mut j = base_joins;
                attach_postposition_pieces(pp, &pp_gloss, false, &mut p, &mut r, &mut j)?;
                stem_plans.push(CasePlan {
                    pieces: p,
                    rules: r,
                    joins: j,
                });
            } else {
                let sub_plans = noun_plural_case_plans(base_pieces, base_rules, base_joins, case);
                for mut plan in sub_plans {
                    attach_postposition_pieces(
                        pp,
                        &pp_gloss,
                        matches!(case, CaseTag::Accusative | CaseTag::Dative),
                        &mut plan.pieces,
                        &mut plan.rules,
                        &mut plan.joins,
                    )?;
                    stem_plans.push(plan);
                }
            }
        } else {
            stem_plans.extend(noun_plural_case_plans(
                base_pieces,
                base_rules,
                base_joins,
                case,
            ));
        }

        for mut plan in stem_plans {
            validate_and_attach_clitics(
                &f.clitics,
                CliticHost::Noun,
                case == CaseTag::Vocative,
                (postp.is_none()).then_some(case),
                &mut plan.pieces,
                &mut plan.rules,
                &mut plan.joins,
            )?;
            let mut built = build_word(&plan.pieces, &[])?;
            built.rules.extend(plan.rules);
            built.punarchi_joins_used += plan.joins;
            results.push(built);
        }
    }

    Ok(results)
}

type PluralStemOption = (Vec<PieceSpec>, Vec<String>, usize);

fn nominal_plural_stems(lemma: &str) -> Result<Vec<PluralStemOption>, MorphError> {
    let mut options: Vec<PluralStemOption> = Vec::new();

    let irreg_rows: Vec<RuleRow> = IRREGULAR_PLURAL
        .iter()
        .copied()
        .filter(|r| r.text("lemma") == Some(lemma))
        .collect();

    if !irreg_rows.is_empty() {
        for row in irreg_rows {
            if let Some(pl_surface) = row.text("plural_surface") {
                if let Some(stem_part) = pl_surface.strip_suffix("\u{0B95}\u{0BB3}\u{0BCD}") {
                    let gloss = infer_plural_stem_gloss(lemma, stem_part);
                    let mut rules = Vec::new();
                    if (lemma.ends_with("\u{0BB3}\u{0BCD}")
                        && stem_part.ends_with("\u{0B9F}\u{0BCD}"))
                        || (lemma.ends_with("\u{0BB2}\u{0BCD}")
                            && stem_part.ends_with("\u{0BB1}\u{0BCD}"))
                    {
                        rules.push("nannool_227_la_lla_stop_mutation".to_string());
                    }
                    options.push((
                        vec![
                            PieceSpec::new(MorphemeSlot::Pakuti, lemma, stem_part, gloss),
                            PieceSpec::new(
                                MorphemeSlot::Plural,
                                "\u{0B95}\u{0BB3}\u{0BCD}",
                                "\u{0B95}\u{0BB3}\u{0BCD}",
                                "plural",
                            ),
                        ],
                        rules,
                        1,
                    ));
                }
            }
        }
        if !options.is_empty() {
            return Ok(options);
        }
    }

    if let Some(stem_no_m) = lemma.strip_suffix("\u{0BAE}\u{0BCD}") {
        if ends_with_akaram_m(stem_no_m) && !is_am_oblique_exception(lemma) {
            let nasal_stem = format!("{stem_no_m}\u{0B99}\u{0BCD}");
            options.push((
                vec![
                    PieceSpec::new(MorphemeSlot::Pakuti, lemma, nasal_stem, "stem_m_to_ng"),
                    PieceSpec::new(
                        MorphemeSlot::Plural,
                        "\u{0B95}\u{0BB3}\u{0BCD}",
                        "\u{0B95}\u{0BB3}\u{0BCD}",
                        "plural",
                    ),
                ],
                vec!["nannool_219_magara_nasal_assimilation".to_string()],
                1,
            ));
            return Ok(options);
        }
    }

    if let Some(base) = lemma.strip_suffix("\u{0BB2}\u{0BCD}") {
        if is_thanikkuril_otru(lemma) {
            let mut_stem = format!("{base}\u{0BB1}\u{0BCD}");
            options.push((
                vec![
                    PieceSpec::new(MorphemeSlot::Pakuti, lemma, mut_stem, "stem_l_to_r"),
                    PieceSpec::new(
                        MorphemeSlot::Plural,
                        "\u{0B95}\u{0BB3}\u{0BCD}",
                        "\u{0B95}\u{0BB3}\u{0BCD}",
                        "plural",
                    ),
                ],
                vec!["nannool_227_la_lla_stop_mutation".to_string()],
                1,
            ));
            return Ok(options);
        }
    }
    if let Some(base) = lemma.strip_suffix("\u{0BB3}\u{0BCD}") {
        if is_thanikkuril_otru(lemma) {
            let mut_stem = format!("{base}\u{0B9F}\u{0BCD}");
            options.push((
                vec![
                    PieceSpec::new(MorphemeSlot::Pakuti, lemma, mut_stem, "stem_ll_to_t"),
                    PieceSpec::new(
                        MorphemeSlot::Plural,
                        "\u{0B95}\u{0BB3}\u{0BCD}",
                        "\u{0B95}\u{0BB3}\u{0BCD}",
                        "plural",
                    ),
                ],
                vec!["nannool_227_la_lla_stop_mutation".to_string()],
                1,
            ));
            return Ok(options);
        }
    }

    let plural_suffix = if requires_kkal_plural(lemma) {
        "\u{0B95}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}"
    } else {
        "\u{0B95}\u{0BB3}\u{0BCD}"
    };
    options.push((
        vec![
            PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"),
            PieceSpec::new(MorphemeSlot::Plural, plural_suffix, plural_suffix, "plural"),
        ],
        Vec::new(),
        0,
    ));
    Ok(options)
}

fn infer_plural_stem_gloss(lemma: &str, stem_part: &str) -> &'static str {
    if lemma == stem_part {
        "root"
    } else if lemma.ends_with("\u{0BB3}\u{0BCD}") && stem_part.ends_with("\u{0B9F}\u{0BCD}") {
        "stem_ll_to_t"
    } else if lemma.ends_with("\u{0BB2}\u{0BCD}") && stem_part.ends_with("\u{0BB1}\u{0BCD}") {
        "stem_l_to_r"
    } else {
        "suppletive_plural_stem"
    }
}

fn requires_kkal_plural(lemma: &str) -> bool {
    let _ = PLURAL_RULE;
    let letters: Vec<&str> = Letters::new(lemma).collect();
    if let Some(last) = letters.last() {
        if matches!(
            fast_unit_vowel_nfc(last),
            Some("\u{0B86}" | "\u{0B88}" | "\u{0B8A}" | "\u{0B8F}" | "\u{0B93}")
        ) {
            return true;
        }
    }
    if letters.len() == 2
        && classify_quantity(letters[0]) == LetterQuantity::Kuril
        && fast_unit_vowel_nfc(letters[1]) == Some("\u{0B89}")
    {
        return true;
    }
    false
}

fn noun_plural_case_plans(
    base_pieces: Vec<PieceSpec>,
    base_rules: Vec<String>,
    base_joins: usize,
    case: CaseTag,
) -> Vec<CasePlan> {
    let mut stem_plans = Vec::new();
    match case {
        CaseTag::Nominative => {
            stem_plans.push(CasePlan {
                pieces: base_pieces,
                rules: base_rules,
                joins: base_joins,
            });
        }
        CaseTag::Accusative => {
            let mut p = base_pieces;
            p.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B90}",
                "\u{0B90}",
                "accusative",
            ));
            stem_plans.push(CasePlan {
                pieces: p,
                rules: base_rules,
                joins: base_joins,
            });
        }
        CaseTag::Instrumental => {
            let mut p = base_pieces;
            p.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B86}\u{0BB2}\u{0BCD}",
                "\u{0B86}\u{0BB2}\u{0BCD}",
                "instrumental",
            ));
            stem_plans.push(CasePlan {
                pieces: p,
                rules: base_rules,
                joins: base_joins,
            });
        }
        CaseTag::Sociative => {
            let mut p1 = base_pieces.clone();
            p1.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B93}\u{0B9F}\u{0BC1}",
                "\u{0B93}\u{0B9F}\u{0BC1}",
                "sociative",
            ));
            stem_plans.push(CasePlan {
                pieces: p1,
                rules: base_rules.clone(),
                joins: base_joins,
            });
            let mut p2 = base_pieces;
            p2.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B89}\u{0B9F}\u{0BA9}\u{0BCD}",
                "\u{0B89}\u{0B9F}\u{0BA9}\u{0BCD}",
                "sociative",
            ));
            stem_plans.push(CasePlan {
                pieces: p2,
                rules: base_rules,
                joins: base_joins,
            });
        }
        CaseTag::Dative => {
            let mut p1 = base_pieces.clone();
            p1.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B89}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
                "\u{0B89}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
                "dative",
            ));
            stem_plans.push(CasePlan {
                pieces: p1,
                rules: base_rules.clone(),
                joins: base_joins,
            });

            let mut p2 = base_pieces;
            p2.push(PieceSpec::new(
                MorphemeSlot::Chariyai,
                "\u{0B87}\u{0BA9}\u{0BCD}",
                "\u{0B87}\u{0BB1}\u{0BCD}",
                "chariyai_in",
            ));
            p2.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B95}\u{0BC1}",
                "\u{0B95}\u{0BC1}",
                "dative",
            ));
            let mut r2 = base_rules;
            r2.push("nannool_244_chariyai_in".to_string());
            r2.push("nannool_209_nna_na_vetrumai_stop".to_string());
            stem_plans.push(CasePlan {
                pieces: p2,
                rules: r2,
                joins: base_joins + 2,
            });
        }
        CaseTag::Ablative => {
            let mut p = base_pieces;
            p.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B87}\u{0BB2}\u{0BCD}",
                "\u{0B87}\u{0BB2}\u{0BCD}",
                "locative",
            ));
            p.push(PieceSpec::new(
                MorphemeSlot::Postposition,
                "\u{0B87}\u{0BB0}\u{0BC1}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}",
                "\u{0B87}\u{0BB0}\u{0BC1}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}",
                "from",
            ));
            stem_plans.push(CasePlan {
                pieces: p,
                rules: base_rules,
                joins: base_joins,
            });
        }
        CaseTag::Genitive => {
            let mut p1 = base_pieces.clone();
            p1.push(PieceSpec::new(
                MorphemeSlot::Chariyai,
                "\u{0B87}\u{0BA9}\u{0BCD}",
                "\u{0B87}\u{0BA9}\u{0BCD}",
                "chariyai_in",
            ));
            p1.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B89}\u{0B9F}\u{0BC8}\u{0BAF}",
                "\u{0B89}\u{0B9F}\u{0BC8}\u{0BAF}",
                "genitive",
            ));
            let mut r1 = base_rules.clone();
            r1.push("nannool_244_chariyai_in".to_string());
            stem_plans.push(CasePlan {
                pieces: p1,
                rules: r1,
                joins: base_joins + 1,
            });

            let mut p2 = base_pieces;
            p2.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B87}\u{0BA9}\u{0BCD}",
                "\u{0B87}\u{0BA9}\u{0BCD}",
                "genitive",
            ));
            stem_plans.push(CasePlan {
                pieces: p2,
                rules: base_rules,
                joins: base_joins,
            });
        }
        CaseTag::Locative => {
            let mut p = base_pieces;
            p.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B87}\u{0BB2}\u{0BCD}",
                "\u{0B87}\u{0BB2}\u{0BCD}",
                "locative",
            ));
            stem_plans.push(CasePlan {
                pieces: p,
                rules: base_rules,
                joins: base_joins,
            });
        }
        CaseTag::Vocative => {
            let mut p = base_pieces;
            p.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B8F}",
                "\u{0B8F}",
                "vocative",
            ));
            stem_plans.push(CasePlan {
                pieces: p,
                rules: base_rules,
                joins: base_joins,
            });
        }
    }
    stem_plans
}

fn find_postposition_row(pp: &str) -> Option<RuleRow> {
    POSTPOSITION
        .iter()
        .copied()
        .find(|r| r.text("form") == Some(pp))
}

fn validate_postposition_government(
    pp: &str,
    case: CaseTag,
    is_plural_noun: bool,
) -> Result<(RuleRow, String, &'static str), MorphError> {
    let pp_row = find_postposition_row(pp)
        .ok_or_else(|| MorphError::IncompatibleFeatures(format!("unknown postposition {pp}")))?;
    let pp_gloss = pp_row
        .text("gloss_en")
        .and_then(|g| g.split('/').next())
        .map(str::trim)
        .unwrap_or("postposition")
        .to_string();
    let governs = pp_row.text("governs_case").unwrap_or("nominative");
    let valid = match governs {
        "nominative" => case == CaseTag::Nominative,
        "oblique" => {
            if is_plural_noun {
                case == CaseTag::Genitive
            } else {
                matches!(case, CaseTag::Nominative | CaseTag::Genitive)
            }
        }
        "accusative" => case == CaseTag::Accusative,
        "dative" => case == CaseTag::Dative,
        "locative" => case == CaseTag::Locative,
        _ => false,
    };
    if !valid {
        return Err(MorphError::IncompatibleFeatures(format!(
            "postposition {pp} governs {governs}, incompatible with {:?}",
            case
        )));
    }
    Ok((pp_row, pp_gloss, governs))
}

fn attach_postposition_pieces(
    pp: &str,
    pp_gloss: &str,
    allow_valimigal: bool,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    let first_u = Letters::new(pp).next().unwrap_or("");
    if is_independent_uyir(first_u) {
        let current_surface = reconstruct_surface(pieces)?;
        if !elide_trailing_u_on_last_piece(&current_surface, pieces, rules, joins)? {
            let last_u = Letters::new(&current_surface).last().unwrap_or("");
            if is_mei(last_u) {
                if is_thanikkuril_otru(&current_surface) {
                    let prev = pieces.last_mut().ok_or_else(|| {
                        MorphError::IncompatibleFeatures("missing host segment".to_string())
                    })?;
                    prev.raw.push_str(last_u);
                    rules.push("nannool_205_thanikkuril_otru".to_string());
                    *joins += 1;
                }
            } else if let Some((g_mei, g_gloss, g_rule)) = glide_for_vowel_unit(last_u) {
                pieces.push(PieceSpec::new(MorphemeSlot::Sandhi, g_mei, g_mei, g_gloss));
                rules.push(g_rule.to_string());
                *joins += 1;
            }
        }
    } else if allow_valimigal {
        if let Ok(parts) = split_uyirmei(first_u) {
            if is_vallinam_mei(&parts.mei) {
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Sandhi,
                    &parts.mei,
                    &parts.mei,
                    "valimigal",
                ));
                rules.push("nannool_165_valimigal".to_string());
                *joins += 1;
            }
        }
    }
    pieces.push(PieceSpec::new(MorphemeSlot::Postposition, pp, pp, pp_gloss));
    Ok(())
}

fn generate_pronoun(lemma: &str, f: &GrammaticalFeatures) -> Result<GenerateResult, MorphError> {
    let number = f.number;
    let case = resolved_case(f)?.unwrap_or(CaseTag::Nominative);

    let prow = find_usable_pronoun_row(lemma)?;
    let pron_num = prow.text("number");

    if let Some(req_num) = number {
        let req_str = match req_num {
            NumberTag::Singular => "singular",
            NumberTag::Plural => "plural",
        };
        if let Some(tn) = pron_num {
            if tn != req_str {
                return Err(MorphError::IncompatibleFeatures(format!(
                    "pronoun {lemma} does not support {req_str}"
                )));
            }
        }
    }

    let oblique_stem_opt = usable_pronoun_oblique_stem(prow, lemma);
    let pron_gloss = pronoun_nom_gloss(lemma, prow);
    let oblique_gloss = pronoun_oblique_gloss(lemma, prow);

    let mut pieces: Vec<PieceSpec> = Vec::new();
    let mut rules: Vec<String> = Vec::new();
    let mut joins = 0usize;

    let require_oblique_stem = || {
        oblique_stem_opt.ok_or_else(|| {
            MorphError::UnsupportedInflection(format!(
                "pronoun {lemma} has only analysis-only oblique stems"
            ))
        })
    };

    if let Some(pp) = f.postpositions.first() {
        let (_pp_row, pp_gloss, governs) = validate_postposition_government(pp, case, false)?;
        if governs == "oblique" && matches!(case, CaseTag::Nominative | CaseTag::Genitive) {
            let oblique_stem = require_oblique_stem()?;
            build_pronoun_oblique_postposition_pieces(
                lemma,
                oblique_stem,
                &oblique_gloss,
                &pron_gloss,
                pp,
                &pp_gloss,
                &mut pieces,
                &mut rules,
                &mut joins,
            )?;
        } else if case == CaseTag::Nominative {
            let (mut p, r, j) = prepare_vowel_attachment_base(lemma, pp)?;
            p.push(PieceSpec::new(
                MorphemeSlot::Postposition,
                pp,
                pp,
                &pp_gloss,
            ));
            pieces.extend(p);
            rules.extend(r);
            joins += j;
        } else {
            let oblique_stem = require_oblique_stem()?;
            build_pronoun_case_pieces(
                lemma,
                prow,
                oblique_stem,
                &oblique_gloss,
                case,
                &mut pieces,
                &mut rules,
                &mut joins,
            )?;
            attach_postposition_pieces(
                pp,
                &pp_gloss,
                matches!(case, CaseTag::Accusative | CaseTag::Dative),
                &mut pieces,
                &mut rules,
                &mut joins,
            )?;
        }
    } else if case == CaseTag::Nominative {
        pieces.push(PieceSpec::new(
            MorphemeSlot::Pakuti,
            lemma,
            lemma,
            pron_gloss,
        ));
    } else if case == CaseTag::Vocative {
        return Err(MorphError::IncompatibleFeatures(
            "vocative case is not valid for pronoun".to_string(),
        ));
    } else {
        let oblique_stem = require_oblique_stem()?;
        build_pronoun_case_pieces(
            lemma,
            prow,
            oblique_stem,
            &oblique_gloss,
            case,
            &mut pieces,
            &mut rules,
            &mut joins,
        )?;
    }

    validate_and_attach_clitics(
        &f.clitics,
        CliticHost::Pronoun,
        false,
        f.postpositions.is_empty().then_some(case),
        &mut pieces,
        &mut rules,
        &mut joins,
    )?;

    let mut built = build_word(&pieces, &[])?;
    built.rules.extend(rules);
    built.rules = punarchi_nominal_rules_ordered(&built.rules);
    built.punarchi_joins_used += joins;

    if built.punarchi_joins_used > MAX_PUNARCHI_JOINS {
        return Err(MorphError::IncompatibleFeatures(format!(
            "punarchi join cap exceeded: {} > {MAX_PUNARCHI_JOINS}",
            built.punarchi_joins_used
        )));
    }

    Ok(GenerateResult {
        profile: MorphProfile::SenthamizhV1,
        surface: built.surface,
        alternatives: Vec::new(),
        truncated: false,
        segments: built.segments,
        punarchi_rules: built.rules,
        verb_class_used: None,
        verb_class_source: None,
    })
}

fn find_usable_pronoun_row(lemma: &str) -> Result<RuleRow, MorphError> {
    if let Some(row) = PRONOUN
        .iter()
        .copied()
        .find(|r| r.text("lemma") == Some(lemma))
    {
        return Ok(row);
    }
    Err(MorphError::IncompatibleFeatures(format!(
        "unknown pronoun lemma {lemma}"
    )))
}

fn usable_pronoun_oblique_stem(prow: RuleRow, lemma: &str) -> Option<&'static str> {
    let blocked: Vec<&'static str> = prow.texts("analysis_only_obliques").collect();
    let usable: Vec<&'static str> = prow
        .texts("oblique_stems")
        .filter(|stem| !blocked.contains(stem))
        .collect();
    usable
        .iter()
        .copied()
        .find(|&stem| stem != lemma)
        .or_else(|| usable.first().copied())
}

fn pronoun_nom_gloss(lemma: &str, prow: RuleRow) -> String {
    let person = prow.number("person").unwrap_or(3);
    let num = if prow.text("number") == Some("plural") {
        "pl"
    } else {
        "sg"
    };
    let gender = prow.text("gender").unwrap_or("neut");
    let clus = prow.text("clusivity").unwrap_or("none");
    let refl = prow.flag("reflexive").unwrap_or(false);
    if person == 1 && clus == "inclusive" {
        return "pronoun_1pl_incl".to_string();
    }
    if person == 1 && clus == "exclusive" {
        return "pronoun_1pl_excl".to_string();
    }
    if refl {
        return format!("pronoun_{person}{num}_refl");
    }
    if lemma == "\u{0BA8}\u{0BC0}\u{0BB0}\u{0BCD}" {
        return "pronoun_2sg_hon".to_string();
    }
    match gender {
        "neut" | "neuter" => format!("pronoun_{person}{num}_neut"),
        "masc" | "masculine" => format!("pronoun_{person}{num}_masc"),
        "fem" | "feminine" => format!("pronoun_{person}{num}_fem"),
        _ => format!("pronoun_{person}{num}"),
    }
}

fn pronoun_oblique_gloss(lemma: &str, prow: RuleRow) -> String {
    let person = prow.number("person").unwrap_or(3);
    let num = if prow.text("number") == Some("plural") {
        "pl"
    } else {
        "sg"
    };
    let clus = prow.text("clusivity").unwrap_or("none");
    let refl = prow.flag("reflexive").unwrap_or(false);
    let base = if person == 1 && clus == "inclusive" {
        "oblique_pronoun_1pl_incl".to_string()
    } else if person == 1 && clus == "exclusive" {
        "oblique_pronoun_1pl_excl".to_string()
    } else if refl {
        format!("oblique_pronoun_{person}{num}_refl")
    } else if lemma == "\u{0BA8}\u{0BC0}\u{0BB0}\u{0BCD}" {
        "oblique_pronoun_2sg_hon".to_string()
    } else {
        let gender = prow.text("gender").unwrap_or("epicene");
        match gender {
            "neut" | "neuter" => format!("pronoun_{person}{num}_neut"),
            _ => format!("oblique_pronoun_{person}{num}"),
        }
    };
    base
}

fn pronoun_oblique_rule(lemma: &str) -> &'static str {
    if lemma == "\u{0BA8}\u{0BBE}\u{0BA9}\u{0BCD}" {
        "nannool_247_pronoun_naan_extended"
    } else {
        "nannool_247_pronoun_oblique"
    }
}

fn case_override_text(prow: RuleRow, case_name: &str) -> Option<&'static str> {
    let Some(tables::RuleValue::Table(entries)) = prow.field("case_overrides") else {
        return None;
    };
    entries
        .iter()
        .find_map(|(k, v)| match (*k == case_name, v) {
            (true, tables::RuleValue::Text(s)) => Some(*s),
            _ => None,
        })
}

fn is_arru_plural_pronoun(lemma: &str) -> bool {
    matches!(
        lemma,
        "\u{0B85}\u{0BB5}\u{0BC8}" | "\u{0B87}\u{0BB5}\u{0BC8}" | "\u{0B8E}\u{0BB5}\u{0BC8}"
    )
}

fn is_an_neut_pronoun(lemma: &str) -> bool {
    matches!(
        lemma,
        "\u{0B85}\u{0BA4}\u{0BC1}" | "\u{0B87}\u{0BA4}\u{0BC1}" | "\u{0B8E}\u{0BA4}\u{0BC1}"
    )
}

fn strip_trailing_u_unit(word: &str) -> Option<String> {
    let last_u = Letters::new(word).last()?;
    let parts = split_uyirmei(last_u).ok()?;
    if parts.uyir != "\u{0B89}" {
        return None;
    }
    let keep = word.len().saturating_sub(last_u.len());
    Some(format!("{}{}", &word[..keep], parts.mei))
}

#[allow(clippy::too_many_arguments)]
fn build_pronoun_oblique_postposition_pieces(
    lemma: &str,
    oblique_stem: &str,
    oblique_gloss: &str,
    pron_gloss: &str,
    pp: &str,
    pp_gloss: &str,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    let vowel_follows = is_independent_uyir(Letters::new(pp).next().unwrap_or(""));
    if is_arru_plural_pronoun(lemma) {
        let stem_with_v_mei = lemma
            .strip_suffix("\u{0BB5}\u{0BC8}")
            .map(|prefix| format!("{prefix}\u{0BB5}\u{0BCD}"))
            .unwrap_or_else(|| lemma.to_string());
        pieces.push(PieceSpec::new(
            MorphemeSlot::Pakuti,
            lemma,
            stem_with_v_mei,
            "pronoun_3pl_neut",
        ));
        let arru_raw = if vowel_follows {
            "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BCD}"
        } else {
            "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}"
        };
        pieces.push(PieceSpec::new(
            MorphemeSlot::Chariyai,
            "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}",
            arru_raw,
            "chariyai_arru",
        ));
        rules.push("nannool_244_chariyai_arru".to_string());
        *joins += 1;
        if vowel_follows {
            rules.push("nannool_164_kurriyalugaram_elision".to_string());
            *joins += 1;
        }
        pieces.push(PieceSpec::new(MorphemeSlot::Postposition, pp, pp, pp_gloss));
        return Ok(());
    }
    if lemma == "\u{0B8E}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BBE}\u{0BAE}\u{0BCD}" {
        pieces.push(PieceSpec::new(
            MorphemeSlot::Pakuti,
            lemma,
            "\u{0B8E}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BBE}",
            "pronoun_all_neut",
        ));
        pieces.push(PieceSpec::new(
            MorphemeSlot::Sandhi,
            "\u{0BB5}\u{0BCD}",
            "\u{0BB5}\u{0BCD}",
            "udambadumei_v",
        ));
        let arru_raw = if vowel_follows {
            "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BCD}"
        } else {
            "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}"
        };
        pieces.push(PieceSpec::new(
            MorphemeSlot::Chariyai,
            "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}",
            arru_raw,
            "chariyai_arru",
        ));
        rules.push("nannool_219_magara_elision".to_string());
        rules.push("nannool_162_udambadumei_v".to_string());
        rules.push("nannool_244_chariyai_arru".to_string());
        *joins += 2;
        if vowel_follows {
            rules.push("nannool_164_kurriyalugaram_elision".to_string());
            *joins += 1;
        }
        pieces.push(PieceSpec::new(MorphemeSlot::Postposition, pp, pp, pp_gloss));
        return Ok(());
    }
    if is_an_neut_pronoun(lemma) {
        let stem_no_u = strip_trailing_u_unit(lemma).unwrap_or_else(|| lemma.to_string());
        pieces.push(PieceSpec::new(
            MorphemeSlot::Pakuti,
            lemma,
            stem_no_u,
            pron_gloss,
        ));
        pieces.push(PieceSpec::new(
            MorphemeSlot::Chariyai,
            "\u{0B85}\u{0BA9}\u{0BCD}",
            "\u{0B85}\u{0BA9}\u{0BCD}",
            "chariyai_an",
        ));
        rules.push("nannool_164_mutriyalugaram_elision".to_string());
        rules.push("nannool_244_chariyai_an".to_string());
        *joins += 2;
        pieces.push(PieceSpec::new(MorphemeSlot::Postposition, pp, pp, pp_gloss));
        return Ok(());
    }

    let base_str = if oblique_stem != lemma {
        oblique_stem
    } else {
        lemma
    };
    let g = if oblique_stem != lemma {
        oblique_gloss.to_string()
    } else {
        pron_gloss.to_string()
    };
    pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, base_str, base_str, g));
    if oblique_stem != lemma {
        rules.push(pronoun_oblique_rule(lemma).to_string());
    }
    if vowel_follows && is_thanikkuril_otru(base_str) {
        if let Some(last_c) = Letters::new(base_str).last() {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Sandhi,
                last_c,
                last_c,
                "thanikkuril_otru",
            ));
            rules.push("nannool_205_thanikkuril_otru".to_string());
            *joins += 1;
        }
    }
    pieces.push(PieceSpec::new(MorphemeSlot::Postposition, pp, pp, pp_gloss));
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn build_pronoun_case_pieces(
    lemma: &str,
    prow: RuleRow,
    oblique_stem: &str,
    oblique_gloss: &str,
    case: CaseTag,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    let is_arru_plural = is_arru_plural_pronoun(lemma);
    let is_ellaam = lemma == "\u{0B8E}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BBE}\u{0BAE}\u{0BCD}";
    let is_an_neut = is_an_neut_pronoun(lemma);

    if is_arru_plural {
        let stem_with_v_mei = lemma
            .strip_suffix("\u{0BB5}\u{0BC8}")
            .map(|prefix| format!("{prefix}\u{0BB5}\u{0BCD}"))
            .unwrap_or_else(|| lemma.to_string());
        let pak_gloss = "pronoun_3pl_neut";
        rules.push("nannool_244_chariyai_arru".to_string());
        if case == CaseTag::Dative {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Pakuti,
                lemma,
                stem_with_v_mei,
                pak_gloss,
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Chariyai,
                "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}",
                "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}",
                "chariyai_arru",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
                "\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
                "dative",
            ));
            *joins += 2;
            return Ok(());
        } else if case == CaseTag::Ablative {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Pakuti,
                lemma,
                stem_with_v_mei,
                pak_gloss,
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Chariyai,
                "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}",
                "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BCD}",
                "chariyai_arru",
            ));
            rules.push("nannool_164_kurriyalugaram_elision".to_string());
            pieces.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B87}\u{0BB2}\u{0BCD}",
                "\u{0B87}\u{0BB2}\u{0BCD}",
                "locative",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Postposition,
                "\u{0B87}\u{0BB0}\u{0BC1}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}",
                "\u{0B87}\u{0BB0}\u{0BC1}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}",
                "from",
            ));
            *joins += 3;
            return Ok(());
        } else {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Pakuti,
                lemma,
                stem_with_v_mei,
                pak_gloss,
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Chariyai,
                "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}",
                "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BCD}",
                "chariyai_arru",
            ));
            rules.push("nannool_164_kurriyalugaram_elision".to_string());
            *joins += 2;
        }
    } else if is_ellaam {
        pieces.push(PieceSpec::new(
            MorphemeSlot::Pakuti,
            lemma,
            "\u{0B8E}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BBE}",
            "pronoun_all_neut",
        ));
        pieces.push(PieceSpec::new(
            MorphemeSlot::Sandhi,
            "\u{0BB5}\u{0BCD}",
            "\u{0BB5}\u{0BCD}",
            "udambadumei_v",
        ));
        rules.push("nannool_219_magara_elision".to_string());
        rules.push("nannool_162_udambadumei_v".to_string());
        rules.push("nannool_244_chariyai_arru".to_string());
        if case == CaseTag::Dative {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Chariyai,
                "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}",
                "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}",
                "chariyai_arru",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
                "\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
                "dative",
            ));
            *joins += 3;
            return Ok(());
        } else if case == CaseTag::Ablative {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Chariyai,
                "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}",
                "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BCD}",
                "chariyai_arru",
            ));
            rules.push("nannool_164_kurriyalugaram_elision".to_string());
            pieces.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B87}\u{0BB2}\u{0BCD}",
                "\u{0B87}\u{0BB2}\u{0BCD}",
                "locative",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Postposition,
                "\u{0B87}\u{0BB0}\u{0BC1}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}",
                "\u{0B87}\u{0BB0}\u{0BC1}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}",
                "from",
            ));
            *joins += 4;
            return Ok(());
        } else {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Chariyai,
                "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}",
                "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BCD}",
                "chariyai_arru",
            ));
            rules.push("nannool_164_kurriyalugaram_elision".to_string());
            *joins += 3;
        }
    } else if is_an_neut {
        let stem_no_u = strip_trailing_u_unit(lemma).unwrap_or_else(|| lemma.to_string());
        let pak_gloss = pronoun_nom_gloss(lemma, prow);
        pieces.push(PieceSpec::new(
            MorphemeSlot::Pakuti,
            lemma,
            stem_no_u,
            pak_gloss,
        ));
        rules.push("nannool_164_mutriyalugaram_elision".to_string());
        *joins += 1;

        if case == CaseTag::Dative {
            if let Some(dative_override) = case_override_text(prow, "dative") {
                if dative_override.ends_with("\u{0BA4}\u{0BB1}\u{0BCD}\u{0B95}\u{0BC1}") {
                    pieces.push(PieceSpec::new(
                        MorphemeSlot::Chariyai,
                        "\u{0B85}\u{0BA9}\u{0BCD}",
                        "\u{0B85}\u{0BB1}\u{0BCD}",
                        "chariyai_an",
                    ));
                    pieces.push(PieceSpec::new(
                        MorphemeSlot::Case,
                        "\u{0B95}\u{0BC1}",
                        "\u{0B95}\u{0BC1}",
                        "dative",
                    ));
                    rules.push("nannool_244_chariyai_an".to_string());
                    rules.push("nannool_209_nna_na_vetrumai_stop".to_string());
                    *joins += 2;
                    return Ok(());
                }
            }
            pieces.push(PieceSpec::new(
                MorphemeSlot::Chariyai,
                "\u{0B85}\u{0BA9}\u{0BCD}",
                "\u{0B85}\u{0BA9}\u{0BCD}",
                "chariyai_an",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B89}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
                "\u{0B89}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
                "dative",
            ));
            rules.push("nannool_244_chariyai_an".to_string());
            *joins += 1;
            return Ok(());
        }

        if matches!(
            case,
            CaseTag::Instrumental | CaseTag::Ablative | CaseTag::Genitive | CaseTag::Locative
        ) {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Chariyai,
                "\u{0B85}\u{0BA9}\u{0BCD}",
                "\u{0B85}\u{0BA9}\u{0BCD}",
                "chariyai_an",
            ));
            rules.push("nannool_244_chariyai_an".to_string());
            *joins += 1;
        }
    } else if case == CaseTag::Dative {
        if let Some(dative_override) = case_override_text(prow, "dative") {
            if dative_override.ends_with("\u{0BA4}\u{0BB1}\u{0BCD}\u{0B95}\u{0BC1}") {
                if let Some(stem_base) = oblique_stem.strip_suffix("\u{0BA9}\u{0BCD}") {
                    pieces.push(PieceSpec::new(
                        MorphemeSlot::Pakuti,
                        oblique_stem,
                        format!("{stem_base}\u{0BB1}\u{0BCD}"),
                        oblique_gloss,
                    ));
                    pieces.push(PieceSpec::new(
                        MorphemeSlot::Case,
                        "\u{0B95}\u{0BC1}",
                        "\u{0B95}\u{0BC1}",
                        "dative",
                    ));
                    if oblique_stem != lemma {
                        rules.push(pronoun_oblique_rule(lemma).to_string());
                    }
                    rules.push("nannool_209_nna_na_vetrumai_stop".to_string());
                    *joins += 2;
                    return Ok(());
                }
            }
        }
        pieces.push(PieceSpec::new(
            MorphemeSlot::Pakuti,
            oblique_stem,
            oblique_stem,
            oblique_gloss,
        ));
        let uses_akku = matches!(
            oblique_stem,
            "\u{0B8E}\u{0BA9}\u{0BCD}"
                | "\u{0BA8}\u{0BAE}\u{0BCD}"
                | "\u{0B89}\u{0BAE}\u{0BCD}"
                | "\u{0BA4}\u{0BAE}\u{0BCD}"
                | "\u{0B89}\u{0BA9}\u{0BCD}"
                | "\u{0BA4}\u{0BA9}\u{0BCD}"
                | "\u{0B8E}\u{0BAE}\u{0BCD}"
        );
        if uses_akku && oblique_stem != lemma {
            rules.push(pronoun_oblique_rule(lemma).to_string());
        }
        let dat = if uses_akku {
            "\u{0B85}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}"
        } else {
            "\u{0B89}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}"
        };
        pieces.push(PieceSpec::new(MorphemeSlot::Case, dat, dat, "dative"));
        *joins += 1;
        return Ok(());
    } else {
        let mut raw_stem = oblique_stem.to_string();
        if is_thanikkuril_otru(&raw_stem) {
            if let Some(last_c) = Letters::new(oblique_stem).last() {
                raw_stem.push_str(last_c);
                rules.push("nannool_205_thanikkuril_otru".to_string());
                *joins += 1;
            }
        }
        pieces.push(PieceSpec::new(
            MorphemeSlot::Pakuti,
            oblique_stem,
            raw_stem,
            oblique_gloss,
        ));
        if oblique_stem != lemma {
            rules.push(pronoun_oblique_rule(lemma).to_string());
        }
    }

    match case {
        CaseTag::Accusative => {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B90}",
                "\u{0B90}",
                "accusative",
            ));
        }
        CaseTag::Instrumental => {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B86}\u{0BB2}\u{0BCD}",
                "\u{0B86}\u{0BB2}\u{0BCD}",
                "instrumental",
            ));
        }
        CaseTag::Sociative => {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B93}\u{0B9F}\u{0BC1}",
                "\u{0B93}\u{0B9F}\u{0BC1}",
                "sociative",
            ));
        }
        CaseTag::Ablative => {
            if !is_arru_plural && !is_ellaam {
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Case,
                    "\u{0B87}\u{0BB2}\u{0BCD}",
                    "\u{0B87}\u{0BB2}\u{0BCD}",
                    "locative",
                ));
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Postposition,
                    "\u{0B87}\u{0BB0}\u{0BC1}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}",
                    "\u{0B87}\u{0BB0}\u{0BC1}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}",
                    "from",
                ));
            }
        }
        CaseTag::Genitive => {
            if is_arru_plural || is_ellaam {
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Case,
                    "\u{0B87}\u{0BA9}\u{0BCD}",
                    "\u{0B87}\u{0BA9}\u{0BCD}",
                    "genitive",
                ));
            } else {
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Case,
                    "\u{0B89}\u{0B9F}\u{0BC8}\u{0BAF}",
                    "\u{0B89}\u{0B9F}\u{0BC8}\u{0BAF}",
                    "genitive",
                ));
            }
        }
        CaseTag::Locative => {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B87}\u{0BB2}\u{0BCD}",
                "\u{0B87}\u{0BB2}\u{0BCD}",
                "locative",
            ));
        }
        CaseTag::Dative | CaseTag::Nominative | CaseTag::Vocative => unreachable!(),
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Verb resolution & generation
// ---------------------------------------------------------------------------

fn find_paradigm(idx: &VerbIndex, sub: VerbSubClass) -> Option<&ParadigmEntry> {
    idx.paradigms.iter().find(|p| p.sub_class == sub)
}

fn find_irregular<'a>(idx: &'a VerbIndex, lemma: &str) -> Option<&'a IrregularEntry> {
    idx.irregulars.iter().find(|i| i.lemma == lemma)
}

fn resolve_verb_for_generate(
    lemma: &str,
    explicit: Option<VerbSubClass>,
    construction: VerbalConstruction,
    lexicon: Option<&dyn LexiconStore>,
) -> Result<ResolvedVerb, MorphError> {
    let idx = verb_index();
    let curated: Vec<RuleRow> = tables::curated_verbs(lemma).collect();
    let defective: Vec<RuleRow> = tables::defective_verbs(lemma).collect();

    if construction == VerbalConstruction::Defective {
        if defective.is_empty() {
            return Err(MorphError::IncompatibleFeatures(format!(
                "lemma {lemma} is not a known defective verb"
            )));
        }
        if !curated.is_empty() {
            let row = pick_curated_row(lemma, &curated, explicit)?;
            return build_resolved_from_curated(lemma, row, idx);
        }
        if let Some(lex) = lexicon {
            let mut budget = LexiconBudget::default();
            let hit = lookup_headword(lemma, Some(PosTag::Verb), Some(lex), &mut budget);
            if !hit.coarse_verb_classes.is_empty() {
                if let Some(exp) = explicit {
                    if !hit
                        .coarse_verb_classes
                        .iter()
                        .any(|c| c.graul_class == graul_class_of(exp))
                    {
                        return Err(MorphError::IncompatibleFeatures(format!(
                            "explicit verb_class {:?} conflicts with lexicon verb class for {lemma}",
                            exp
                        )));
                    }
                    let sub_p = find_paradigm(idx, exp).copied();
                    return Ok(ResolvedVerb {
                        info: class_from_subclass(exp),
                        source: Some(StemSource::LexiconVerified),
                        paradigm: sub_p,
                        irregular: None,
                    });
                }
                if hit.coarse_verb_classes.len() == 1 {
                    let gc = hit.coarse_verb_classes[0];
                    let unique_sub = gc
                        .sub_class
                        .or_else(|| disambiguate_coarse_subclass(lemma, gc.graul_class, idx));
                    return Ok(ResolvedVerb {
                        info: Some(gc),
                        source: Some(StemSource::LexiconVerified),
                        paradigm: unique_sub.and_then(|s| find_paradigm(idx, s).copied()),
                        irregular: None,
                    });
                }
            }
        }
        if let Some(exp) = explicit {
            return Err(MorphError::IncompatibleFeatures(format!(
                "explicit verb_class {:?} unsupported for defective {lemma}",
                exp
            )));
        }
        return Ok(ResolvedVerb {
            info: None,
            source: None,
            paradigm: None,
            irregular: None,
        });
    }

    if !curated.is_empty() {
        let row = pick_curated_row(lemma, &curated, explicit)?;
        return build_resolved_from_curated(lemma, row, idx);
    }

    if let Some(lex) = lexicon {
        let mut budget = LexiconBudget::default();
        let hit = lookup_headword(lemma, Some(PosTag::Verb), Some(lex), &mut budget);
        if !hit.coarse_verb_classes.is_empty() {
            if let Some(exp) = explicit {
                let g = graul_class_of(exp);
                if !hit.coarse_verb_classes.iter().any(|c| c.graul_class == g) {
                    return Err(MorphError::IncompatibleFeatures(format!(
                        "explicit verb_class {:?} conflicts with lexicon class for {lemma}",
                        exp
                    )));
                }
                if !lemma_phonology_fits_subclass(lemma, exp) {
                    return Err(MorphError::IncompatibleFeatures(format!(
                        "verb_class {:?} is phonologically incompatible with {lemma}",
                        exp
                    )));
                }
                let p = find_paradigm(idx, exp).copied();
                return Ok(ResolvedVerb {
                    info: Some(class_from_subclass(exp).unwrap_or(VerbClassInfo {
                        graul_class: g,
                        sub_class: Some(exp),
                        madras_class: None,
                        irregular: false,
                    })),
                    source: Some(StemSource::LexiconVerified),
                    paradigm: p,
                    irregular: None,
                });
            }
            if hit.coarse_verb_classes.len() > 1 {
                return Err(MorphError::IncompatibleFeatures(format!(
                    "ambiguous lexicon verb classes for {lemma}"
                )));
            }
            let gc = hit.coarse_verb_classes[0];
            let sub = gc
                .sub_class
                .or_else(|| disambiguate_coarse_subclass(lemma, gc.graul_class, idx))
                .ok_or_else(|| {
                    MorphError::IncompatibleFeatures(format!(
                        "could not uniquely disambiguate subclass for {lemma} (class {})",
                        gc.graul_class
                    ))
                })?;
            let p = find_paradigm(idx, sub).copied();
            return Ok(ResolvedVerb {
                info: Some(gc),
                source: Some(StemSource::LexiconVerified),
                paradigm: p,
                irregular: None,
            });
        }
    }

    if !is_valid_verb_lemma(lemma) {
        return Err(MorphError::IncompatibleFeatures(format!(
            "invalid verb lemma shape: {lemma}"
        )));
    }

    if let Some(exp) = explicit {
        if !lemma_phonology_fits_subclass(lemma, exp) {
            return Err(MorphError::IncompatibleFeatures(format!(
                "verb_class {:?} is incompatible with lemma phonology for {lemma}",
                exp
            )));
        }
        let p = find_paradigm(idx, exp).copied();
        return Ok(ResolvedVerb {
            info: class_from_subclass(exp),
            source: Some(StemSource::RuleInferred),
            paradigm: p,
            irregular: None,
        });
    }

    let fallbacks = fallback_verb_classes(lemma);
    if fallbacks.len() == 1 {
        let info = fallbacks[0];
        let p = info.sub_class.and_then(|s| find_paradigm(idx, s).copied());
        return Ok(ResolvedVerb {
            info: Some(info),
            source: Some(StemSource::RuleInferred),
            paradigm: p,
            irregular: None,
        });
    }

    Err(MorphError::IncompatibleFeatures(format!(
        "verb_class required to disambiguate {lemma}"
    )))
}

fn pick_curated_row(
    lemma: &str,
    rows: &[RuleRow],
    explicit: Option<VerbSubClass>,
) -> Result<RuleRow, MorphError> {
    if let Some(exp) = explicit {
        let exp_str = subclass_str(exp);
        let exp_gc = graul_class_of(exp);
        for &row in rows {
            if row.text("sub_class") == Some(exp_str) {
                return Ok(row);
            }
            if row.flag("irregular") == Some(true) && row.number("graul_class") == Some(exp_gc) {
                return Ok(row);
            }
        }
        return Err(MorphError::IncompatibleFeatures(format!(
            "verb_class {exp_str} is incompatible with curated lemma {lemma}"
        )));
    }

    if rows.len() == 1 {
        return Ok(rows[0]);
    }
    Err(MorphError::IncompatibleFeatures(format!(
        "ambiguous curated verb classes for {lemma}; specify verb_class"
    )))
}

fn build_resolved_from_curated(
    lemma: &str,
    row: RuleRow,
    idx: &VerbIndex,
) -> Result<ResolvedVerb, MorphError> {
    let graul = row.number("graul_class").unwrap_or(1).clamp(1, 7);
    let irregular = row.flag("irregular").unwrap_or(false);
    if irregular {
        let info = row.verb_class().unwrap_or(VerbClassInfo {
            graul_class: graul,
            sub_class: None,
            madras_class: Some(13),
            irregular: true,
        });
        let irreg = find_irregular(idx, lemma).cloned();
        let fallback_sub = sub_from_graul_fallback(lemma, graul);
        return Ok(ResolvedVerb {
            info: Some(info),
            source: Some(StemSource::CuratedVerbTable),
            paradigm: fallback_sub.and_then(|s| find_paradigm(idx, s).copied()),
            irregular: irreg,
        });
    }
    let sub_str = row.text("sub_class").ok_or_else(|| {
        MorphError::IncompatibleFeatures(format!("missing sub_class on curated {lemma}"))
    })?;
    let sub: VerbSubClass = sub_str.parse().map_err(|_| {
        MorphError::IncompatibleFeatures(format!("invalid curated sub_class {sub_str}"))
    })?;
    let p = find_paradigm(idx, sub).copied();
    Ok(ResolvedVerb {
        info: class_from_subclass(sub),
        source: Some(StemSource::CuratedVerbTable),
        paradigm: p,
        irregular: None,
    })
}

fn sub_from_graul_fallback(lemma: &str, graul_class: u8) -> Option<VerbSubClass> {
    match graul_class {
        1 => {
            if lemma.ends_with("\u{0BB3}\u{0BCD}") {
                Some(VerbSubClass::Class1c)
            } else if lemma.ends_with("\u{0BB2}\u{0BCD}") {
                Some(VerbSubClass::Class1b)
            } else {
                Some(VerbSubClass::Class1a)
            }
        }
        2 => Some(VerbSubClass::Class2),
        3 => Some(VerbSubClass::Class3),
        4 => Some(VerbSubClass::Class4),
        5 => {
            if lemma.ends_with("\u{0BA3}\u{0BCD}") {
                Some(VerbSubClass::Class5aNn)
            } else if lemma.ends_with("\u{0BA9}\u{0BCD}") {
                Some(VerbSubClass::Class5aN)
            } else if lemma.ends_with("\u{0BB3}\u{0BCD}") {
                Some(VerbSubClass::Class5c)
            } else {
                Some(VerbSubClass::Class5b)
            }
        }
        6 => Some(VerbSubClass::Class6),
        7 => Some(VerbSubClass::Class7),
        _ => None,
    }
}

fn disambiguate_coarse_subclass(lemma: &str, gc: u8, idx: &VerbIndex) -> Option<VerbSubClass> {
    let matching: Vec<VerbSubClass> = idx
        .paradigms
        .iter()
        .filter(|p| p.graul_class == gc && lemma_phonology_fits_subclass(lemma, p.sub_class))
        .map(|p| p.sub_class)
        .collect();
    if matching.len() == 1 {
        Some(matching[0])
    } else if has_unique_subclass(gc) {
        matching.first().copied()
    } else {
        None
    }
}

fn generate_verb(
    lemma: &str,
    explicit: Option<VerbSubClass>,
    construction: VerbalConstruction,
    f: &GrammaticalFeatures,
    lexicon: Option<&dyn LexiconStore>,
) -> Result<GenerateResult, MorphError> {
    if let (Some(req_sub), Some(f_vc)) = (explicit, f.verb_class) {
        if f_vc.graul_class != graul_class_of(req_sub)
            || f_vc.sub_class.is_some_and(|fs| fs != req_sub)
        {
            return Err(MorphError::IncompatibleFeatures(format!(
                "verb_class {:?} conflicts with features.verb_class {:?}",
                req_sub, f_vc
            )));
        }
    }
    let effective_explicit = explicit.or_else(|| f.verb_class.and_then(|vc| vc.sub_class));
    let resolved = resolve_verb_for_generate(lemma, effective_explicit, construction, lexicon)?;
    if let Some(f_vc) = f.verb_class {
        let res_vc = resolved.info.ok_or_else(|| {
            MorphError::IncompatibleFeatures(format!(
                "features.verb_class {:?} conflicts with unresolved verb class for {lemma}",
                f_vc
            ))
        })?;
        if f_vc.graul_class != res_vc.graul_class
            || f_vc.irregular != res_vc.irregular
            || f_vc
                .sub_class
                .is_some_and(|fs| res_vc.sub_class.is_some_and(|rs| fs != rs))
            || f_vc
                .madras_class
                .is_some_and(|fm| res_vc.madras_class.is_some_and(|rm| fm != rm))
        {
            return Err(MorphError::IncompatibleFeatures(format!(
                "features.verb_class {:?} conflicts with resolved verb class {:?}",
                f_vc, res_vc
            )));
        }
    }
    if let Some(f_src) = f.verb_class_source {
        if resolved.source != Some(f_src) {
            return Err(MorphError::IncompatibleFeatures(format!(
                "features.verb_class_source {:?} conflicts with resolved verb_class_source {:?}",
                f_src, resolved.source
            )));
        }
    }
    let idx = verb_index();

    let mut pieces: Vec<PieceSpec> = Vec::new();
    let mut rules: Vec<String> = Vec::new();
    let mut joins = 0usize;
    let is_chain = construction == VerbalConstruction::AuxiliaryChain;
    let mut clitic_host = CliticHost::VerbFinite;

    if let Some(vc) = f.verb_class {
        if !(1..=7).contains(&vc.graul_class) {
            return Err(MorphError::IncompatibleFeatures(format!(
                "invalid graul_class {} (expected 1..=7)",
                vc.graul_class
            )));
        }
        if let Some(mc) = vc.madras_class {
            let valid_mc = if vc.irregular {
                mc == 13
            } else {
                (1..=12).contains(&mc)
            };
            if !valid_mc {
                return Err(MorphError::IncompatibleFeatures(format!(
                    "invalid madras_class {mc}"
                )));
            }
        }
        if let Some(sub) = vc.sub_class {
            if vc.irregular {
                return Err(MorphError::IncompatibleFeatures(
                    "irregular verb_class cannot specify sub_class".to_string(),
                ));
            }
            if let Some(exp) = class_from_subclass(sub) {
                if vc.graul_class != exp.graul_class
                    || vc
                        .madras_class
                        .is_some_and(|mc| exp.madras_class != Some(mc))
                {
                    return Err(MorphError::IncompatibleFeatures(format!(
                        "inconsistent verb_class {:?} for subclass {:?}",
                        vc, sub
                    )));
                }
            }
        }
    }

    match construction {
        VerbalConstruction::SimpleFinite => {
            let tense = f
                .tense
                .ok_or_else(|| MorphError::IncompatibleFeatures("missing tense".to_string()))?;
            let png = f
                .png
                .ok_or_else(|| MorphError::IncompatibleFeatures("missing png".to_string()))?;
            append_finite_stem_and_png(
                lemma,
                &resolved,
                tense,
                png,
                idx,
                &mut pieces,
                &mut rules,
                &mut joins,
            )?;
        }
        VerbalConstruction::PeriphrasticNegativeVillai => {
            append_infinitive_pieces(lemma, &resolved, idx, &mut pieces, &mut rules, &mut joins)?;
            pieces.push(PieceSpec::new(
                MorphemeSlot::Sandhi,
                "\u{0BB5}\u{0BCD}",
                "\u{0BB5}\u{0BCD}",
                "udambadumei_v",
            ));
            rules.push("nannool_162_udambadumei_v".to_string());
            pieces.push(PieceSpec::new(
                MorphemeSlot::Auxiliary,
                "\u{0B87}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BC8}",
                "\u{0B87}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BC8}",
                "periphrastic_negative_villai",
            ));
            joins += 1;
        }
        VerbalConstruction::PeriphrasticNegativeMaattu => {
            let png = f
                .png
                .ok_or_else(|| MorphError::IncompatibleFeatures("missing png".to_string()))?;
            append_infinitive_pieces(lemma, &resolved, idx, &mut pieces, &mut rules, &mut joins)?;
            if png == PngTag::ThirdSgNeut {
                if !idx.constructions.has_maattu_neuter_aatu {
                    return Err(MorphError::IncompatibleFeatures(
                        "periphrastic_negative_maattu does not support third_sg_neut".to_string(),
                    ));
                }
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Auxiliary,
                    "\u{0BAE}\u{0BBE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}",
                    "\u{0BAE}\u{0BBE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BCD}",
                    "neg_maattu",
                ));
                rules.push("nannool_164_kurriyalugaram_elision".to_string());
                joins += 1;
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Vikuti,
                    "\u{0B86}\u{0BA4}\u{0BC1}",
                    "\u{0B86}\u{0BA4}\u{0BC1}",
                    "third_sg_neut",
                ));
            } else {
                let mut maattu_raw = "\u{0BAE}\u{0BBE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}".to_string();
                let png_entry = find_png_entry(idx, png, None, true)?;
                let png_first = Letters::new(png_entry.form).next().unwrap_or("");
                if is_independent_uyir(png_first) {
                    maattu_raw = "\u{0BAE}\u{0BBE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BCD}".to_string();
                    rules.push("nannool_164_kurriyalugaram_elision".to_string());
                    joins += 1;
                }
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Auxiliary,
                    "\u{0BAE}\u{0BBE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}",
                    maattu_raw,
                    "neg_maattu",
                ));
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Vikuti,
                    png_entry.form,
                    png_entry.form,
                    png_gloss_str(png_entry.png),
                ));
            }
        }
        VerbalConstruction::NeuterNegativeAatu => {
            append_negative_stem_pieces(lemma, &resolved, &mut pieces, &mut rules, &mut joins)?;
            pieces.push(PieceSpec::new(
                MorphemeSlot::Vikuti,
                "\u{0BA4}\u{0BC1}",
                "\u{0BA4}\u{0BC1}",
                "third_sg_neut",
            ));
        }
        VerbalConstruction::NonFinite => {
            let mood = f
                .mood
                .ok_or_else(|| MorphError::IncompatibleFeatures("missing mood".to_string()))?;
            clitic_host = match mood {
                MoodTag::Conditional | MoodTag::NegativeConditional => CliticHost::VerbConditional,
                _ => CliticHost::VerbNonfinite,
            };
            append_nonfinite_pieces(
                lemma,
                &resolved,
                mood,
                f.tense,
                f.polarity,
                idx,
                &mut pieces,
                &mut rules,
                &mut joins,
            )?;
        }
        VerbalConstruction::ParticipialNoun => {
            clitic_host = CliticHost::ParticipialNoun;
            let nom_info = resolve_participial_nominalizer(f)?;
            if matches!(f.polarity, Some(Polarity::Negative)) {
                append_negative_stem_pieces(lemma, &resolved, &mut pieces, &mut rules, &mut joins)?;
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Vikuti,
                    "\u{0BA4}\u{0BCD}",
                    "\u{0BA4}\u{0BCD}",
                    "neg_peyarecham",
                ));
            } else {
                let tense = f.tense.ok_or_else(|| {
                    MorphError::IncompatibleFeatures(
                        "affirmative participial_noun requires tense".to_string(),
                    )
                })?;
                append_tense_stem_for_participial(
                    lemma,
                    &resolved,
                    tense,
                    nom_info.form,
                    &mut pieces,
                    &mut rules,
                    &mut joins,
                )?;
            }

            let explicit_case = resolved_case(f)?;
            append_nominalizer_and_declension(
                &nom_info,
                explicit_case,
                &f.postpositions,
                &mut pieces,
                &mut rules,
                &mut joins,
            )?;
        }
        VerbalConstruction::Imperative => {
            clitic_host = CliticHost::VerbNonfinite;
            let png = f.png.unwrap_or(PngTag::SecondSg);
            if matches!(f.polarity, Some(Polarity::Negative)) {
                append_negative_stem_pieces(lemma, &resolved, &mut pieces, &mut rules, &mut joins)?;
                let (suf, gloss) = match png {
                    PngTag::SecondSg => ("\u{0BA4}\u{0BC7}", "neg_imperative_sg"),
                    PngTag::SecondPl => (
                        "\u{0BA4}\u{0BC0}\u{0BB0}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}",
                        "neg_imperative_pl",
                    ),
                    _ => unreachable!(),
                };
                pieces.push(PieceSpec::new(MorphemeSlot::Vikuti, suf, suf, gloss));
            } else if png == PngTag::SecondPl {
                append_imperative_plural_pieces(
                    lemma,
                    &resolved,
                    idx,
                    &mut pieces,
                    &mut rules,
                    &mut joins,
                )?;
            } else {
                pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
            }
        }
        VerbalConstruction::Optative => {
            append_optative_pieces(lemma, &resolved, idx, &mut pieces, &mut rules, &mut joins)?;
        }
        VerbalConstruction::ModalAaku => {
            append_infinitive_pieces(lemma, &resolved, idx, &mut pieces, &mut rules, &mut joins)?;
            pieces.push(PieceSpec::new(
                MorphemeSlot::Auxiliary,
                "\u{0BB2}\u{0BBE}\u{0BAE}\u{0BCD}",
                "\u{0BB2}\u{0BBE}\u{0BAE}\u{0BCD}",
                "modal_aaku",
            ));
        }
        VerbalConstruction::Defective => {
            clitic_host = append_defective_pieces(lemma, f, &mut pieces, &mut rules, &mut joins)?;
        }
        VerbalConstruction::AuxiliaryChain => {
            append_auxiliary_chain_pieces(
                lemma,
                &resolved,
                f,
                idx,
                &mut pieces,
                &mut rules,
                &mut joins,
            )?;
        }
    }

    validate_and_attach_clitics(
        &f.clitics,
        clitic_host,
        false,
        f.postpositions
            .is_empty()
            .then_some(resolved_case(f)?)
            .flatten(),
        &mut pieces,
        &mut rules,
        &mut joins,
    )?;

    let mut built = build_word(&pieces, &[])?;
    built.rules.extend(rules);
    built.rules = punarchi_verbal_rules_ordered(&built.rules, is_chain);
    built.punarchi_joins_used += joins;

    if built.punarchi_joins_used > MAX_PUNARCHI_JOINS {
        return Err(MorphError::IncompatibleFeatures(format!(
            "punarchi join cap exceeded: {} > {MAX_PUNARCHI_JOINS}",
            built.punarchi_joins_used
        )));
    }

    Ok(GenerateResult {
        profile: MorphProfile::SenthamizhV1,
        surface: built.surface,
        alternatives: Vec::new(),
        truncated: false,
        segments: built.segments,
        punarchi_rules: built.rules,
        verb_class_used: resolved.info,
        verb_class_source: resolved.source,
    })
}

fn is_strong_verb(resolved: &ResolvedVerb) -> bool {
    matches!(resolved.info.as_ref().map(|i| i.graul_class), Some(6 | 7))
}

fn png_gloss_str(png: PngTag) -> &'static str {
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

fn find_png_entry(
    idx: &VerbIndex,
    png: PngTag,
    tense: Option<TenseTag>,
    negative: bool,
) -> Result<&PngEntry, MorphError> {
    idx.png
        .iter()
        .find(|p| {
            p.png == png
                && !p.analysis_only
                && if negative {
                    p.negative
                } else {
                    match tense {
                        Some(TenseTag::Past) => p.past,
                        Some(TenseTag::Present) => p.present,
                        Some(TenseTag::Future) => p.future,
                        None => false,
                    }
                }
        })
        .ok_or_else(|| {
            MorphError::IncompatibleFeatures(format!(
                "unsupported png {:?} for tense/polarity",
                png
            ))
        })
}

fn append_future_neut_um_pieces(
    lemma: &str,
    resolved: &ResolvedVerb,
    gloss: &str,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    if let Some(irreg) = &resolved.irregular {
        if !irreg.future_neut_um.is_empty() {
            let letters: Vec<&str> = Letters::new(&irreg.future_neut_um).collect();
            if letters.len() >= 2 && letters.last() == Some(&"\u{0BAE}\u{0BCD}") {
                let u_unit = letters[letters.len() - 2];
                if let Ok(parts) = split_uyirmei(u_unit) {
                    if parts.uyir == "\u{0B89}" {
                        let cut =
                            irreg.future_neut_um.len() - "\u{0BAE}\u{0BCD}".len() - u_unit.len();
                        let pre_um = format!("{}{}", &irreg.future_neut_um[..cut], parts.mei);
                        if lemma == "\u{0BA8}\u{0BBF}\u{0BB2}\u{0BCD}"
                            && pre_um == "\u{0BA8}\u{0BBF}\u{0BB1}\u{0BCD}\u{0B95}\u{0BCD}"
                        {
                            pieces.push(PieceSpec::new(
                                MorphemeSlot::Pakuti,
                                lemma,
                                "\u{0BA8}\u{0BBF}\u{0BB1}\u{0BCD}",
                                "stem_l_to_r",
                            ));
                            pieces.push(PieceSpec::new(
                                MorphemeSlot::Sandhi,
                                "\u{0B95}\u{0BCD}",
                                "\u{0B95}\u{0BCD}",
                                "strong_sandhi",
                            ));
                            rules.push("nannool_227_la_lla_stop_mutation".to_string());
                            *joins += 1;
                        } else if lemma == "\u{0B9A}\u{0BCA}\u{0BB2}\u{0BCD}"
                            && pre_um == "\u{0B9A}\u{0BCA}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BCD}"
                        {
                            pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
                            pieces.push(PieceSpec::new(
                                MorphemeSlot::Sandhi,
                                "\u{0BB2}\u{0BCD}",
                                "\u{0BB2}\u{0BCD}",
                                "thanikkuril_otru",
                            ));
                            rules.push("nannool_205_thanikkuril_otru".to_string());
                            *joins += 1;
                        } else if lemma == "\u{0B86}\u{0B95}\u{0BC1}" {
                            pieces.push(PieceSpec::new(
                                MorphemeSlot::Pakuti,
                                lemma,
                                pre_um,
                                "root",
                            ));
                            rules.push("nannool_164_kurriyalugaram_elision".to_string());
                            *joins += 1;
                        } else {
                            let p_gloss = if pre_um == lemma {
                                "root"
                            } else {
                                "root_irregular"
                            };
                            pieces.push(PieceSpec::new(
                                MorphemeSlot::Pakuti,
                                lemma,
                                pre_um,
                                p_gloss,
                            ));
                        }
                        pieces.push(PieceSpec::new(
                            MorphemeSlot::Vikuti,
                            "\u{0B89}\u{0BAE}\u{0BCD}",
                            "\u{0B89}\u{0BAE}\u{0BCD}",
                            gloss,
                        ));
                        return Ok(());
                    }
                }
            }
        }
    }

    let sub = resolved
        .paradigm
        .as_ref()
        .map(|p| p.sub_class)
        .or_else(|| resolved.info.as_ref().and_then(|i| i.sub_class));

    if is_strong_verb(resolved) {
        pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
        pieces.push(PieceSpec::new(
            MorphemeSlot::Sandhi,
            "\u{0B95}\u{0BCD}\u{0B95}\u{0BCD}",
            "\u{0B95}\u{0BCD}\u{0B95}\u{0BCD}",
            "strong_sandhi",
        ));
        pieces.push(PieceSpec::new(
            MorphemeSlot::Vikuti,
            "\u{0B89}\u{0BAE}\u{0BCD}",
            "\u{0B89}\u{0BAE}\u{0BCD}",
            gloss,
        ));
        *joins += 1;
        return Ok(());
    }

    if sub == Some(VerbSubClass::Class5b) {
        let mut_stem = replace_trailing_unit(lemma, "\u{0BB2}\u{0BCD}", "\u{0BB1}\u{0BCD}")
            .unwrap_or_else(|| lemma.to_string());
        pieces.push(PieceSpec::new(
            MorphemeSlot::Pakuti,
            lemma,
            mut_stem,
            "stem_l_to_r",
        ));
        pieces.push(PieceSpec::new(
            MorphemeSlot::Sandhi,
            "\u{0B95}\u{0BCD}",
            "\u{0B95}\u{0BCD}",
            "strong_sandhi",
        ));
        pieces.push(PieceSpec::new(
            MorphemeSlot::Vikuti,
            "\u{0B89}\u{0BAE}\u{0BCD}",
            "\u{0B89}\u{0BAE}\u{0BCD}",
            gloss,
        ));
        rules.push("nannool_227_la_lla_stop_mutation".to_string());
        *joins += 1;
        return Ok(());
    }

    if sub == Some(VerbSubClass::Class5c) {
        let mut_stem = replace_trailing_unit(lemma, "\u{0BB3}\u{0BCD}", "\u{0B9F}\u{0BCD}")
            .unwrap_or_else(|| lemma.to_string());
        pieces.push(PieceSpec::new(
            MorphemeSlot::Pakuti,
            lemma,
            mut_stem,
            "stem_ll_to_t",
        ));
        pieces.push(PieceSpec::new(
            MorphemeSlot::Sandhi,
            "\u{0B95}\u{0BCD}",
            "\u{0B95}\u{0BCD}",
            "strong_sandhi",
        ));
        pieces.push(PieceSpec::new(
            MorphemeSlot::Vikuti,
            "\u{0B89}\u{0BAE}\u{0BCD}",
            "\u{0B89}\u{0BAE}\u{0BCD}",
            gloss,
        ));
        rules.push("nannool_227_la_lla_stop_mutation".to_string());
        *joins += 1;
        return Ok(());
    }

    append_weak_stem_before_vowel(lemma, resolved, verb_index(), pieces, rules, joins)?;
    pieces.push(PieceSpec::new(
        MorphemeSlot::Vikuti,
        "\u{0B89}\u{0BAE}\u{0BCD}",
        "\u{0B89}\u{0BAE}\u{0BCD}",
        gloss,
    ));
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn append_finite_stem_and_png(
    lemma: &str,
    resolved: &ResolvedVerb,
    tense: TenseTag,
    png: PngTag,
    idx: &VerbIndex,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    if tense == TenseTag::Future && png == PngTag::ThirdSgNeut {
        return append_future_neut_um_pieces(
            lemma,
            resolved,
            "third_sg_neut_future",
            pieces,
            rules,
            joins,
        );
    }

    match tense {
        TenseTag::Past => {
            append_past_stem(lemma, resolved, pieces, rules, joins)?;
            let png_entry = find_png_entry(idx, png, Some(TenseTag::Past), false)?;
            pieces.push(PieceSpec::new(
                MorphemeSlot::Vikuti,
                png_entry.form,
                png_entry.form,
                png_gloss_str(png_entry.png),
            ));
        }
        TenseTag::Present => {
            append_present_stem(lemma, resolved, png, pieces, rules, joins)?;
            let png_entry = find_png_entry(idx, png, Some(TenseTag::Present), false)?;
            pieces.push(PieceSpec::new(
                MorphemeSlot::Vikuti,
                png_entry.form,
                png_entry.form,
                png_gloss_str(png_entry.png),
            ));
        }
        TenseTag::Future => {
            append_future_stem(lemma, resolved, true, pieces, rules, joins)?;
            let png_entry = find_png_entry(idx, png, Some(TenseTag::Future), false)?;
            pieces.push(PieceSpec::new(
                MorphemeSlot::Vikuti,
                png_entry.form,
                png_entry.form,
                png_gloss_str(png_entry.png),
            ));
        }
    }
    Ok(())
}

fn split_irregular_past_stem(
    lemma: &str,
    past_stem: &str,
) -> (String, String, &'static str, Option<&'static str>) {
    // Match trailing tense idainilai marker (`ந்த்`, `ன்`, `ற்`, `ட்`, `த்`, `த்த்`, `இன்`).
    if let Some(stem) = past_stem.strip_suffix("\u{0BA8}\u{0BCD}\u{0BA4}\u{0BCD}") {
        let gloss = if stem == lemma {
            "root"
        } else {
            "root_irregular"
        };
        return (
            stem.to_string(),
            "\u{0BA8}\u{0BCD}\u{0BA4}\u{0BCD}".to_string(),
            gloss,
            None,
        );
    }
    if let Some(stem) = past_stem.strip_suffix("\u{0BB1}\u{0BCD}") {
        if lemma.ends_with("\u{0BB2}\u{0BCD}") && stem.ends_with("\u{0BA9}\u{0BCD}") {
            return (
                stem.to_string(),
                "\u{0BB1}\u{0BCD}".to_string(),
                "stem_l_to_n",
                Some("nannool_227_la_lla_nasal_mutation"),
            );
        }
        return (
            stem.to_string(),
            "\u{0BB1}\u{0BCD}".to_string(),
            "root_irregular",
            None,
        );
    }
    if let Some(stem) = past_stem.strip_suffix("\u{0B9F}\u{0BCD}") {
        if lemma.ends_with("\u{0BB3}\u{0BCD}") && stem.ends_with("\u{0BA3}\u{0BCD}") {
            return (
                stem.to_string(),
                "\u{0B9F}\u{0BCD}".to_string(),
                "stem_ll_to_nn",
                Some("nannool_227_la_lla_nasal_mutation"),
            );
        }
        let gloss = if stem == lemma {
            "root"
        } else {
            "root_irregular"
        };
        return (
            stem.to_string(),
            "\u{0B9F}\u{0BCD}".to_string(),
            gloss,
            None,
        );
    }
    if let Some(stem) = past_stem.strip_suffix("\u{0BA9}\u{0BCD}") {
        let gloss = if stem == lemma {
            "root"
        } else {
            "root_irregular"
        };
        return (
            stem.to_string(),
            "\u{0BA9}\u{0BCD}".to_string(),
            gloss,
            None,
        );
    }
    if let Some(stem) = past_stem.strip_suffix("\u{0BA4}\u{0BCD}") {
        let gloss = if stem == lemma {
            "root"
        } else {
            "root_irregular"
        };
        return (
            stem.to_string(),
            "\u{0BA4}\u{0BCD}".to_string(),
            gloss,
            None,
        );
    }
    (past_stem.to_string(), String::new(), "root_irregular", None)
}

fn append_past_stem(
    lemma: &str,
    resolved: &ResolvedVerb,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    if let Some(irreg) = &resolved.irregular {
        if !irreg.past_stem.is_empty() {
            let (pak, id, gloss, mut_rule) = split_irregular_past_stem(lemma, irreg.past_stem);
            pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, pak, gloss));
            if !id.is_empty() {
                pieces.push(PieceSpec::new(MorphemeSlot::Idainilai, &id, &id, "past"));
            }
            if let Some(r) = mut_rule {
                rules.push(r.to_string());
                *joins += 1;
            }
            return Ok(());
        }
    }

    let sub = resolved
        .paradigm
        .as_ref()
        .map(|p| p.sub_class)
        .or_else(|| resolved.info.as_ref().and_then(|i| i.sub_class))
        .ok_or_else(|| {
            MorphError::IncompatibleFeatures(format!("missing verb paradigm for {lemma}"))
        })?;

    match sub {
        VerbSubClass::Class1a => {
            pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                "\u{0BA4}\u{0BCD}",
                "\u{0BA4}\u{0BCD}",
                "past",
            ));
        }
        VerbSubClass::Class1b => {
            let mut_stem = replace_trailing_unit(lemma, "\u{0BB2}\u{0BCD}", "\u{0BA9}\u{0BCD}")
                .unwrap_or_else(|| lemma.to_string());
            pieces.push(PieceSpec::new(
                MorphemeSlot::Pakuti,
                lemma,
                mut_stem,
                "stem_l_to_n",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                "\u{0BB1}\u{0BCD}",
                "\u{0BB1}\u{0BCD}",
                "past",
            ));
            rules.push("nannool_227_la_lla_nasal_mutation".to_string());
            *joins += 1;
        }
        VerbSubClass::Class1c => {
            let mut_stem = replace_trailing_unit(lemma, "\u{0BB3}\u{0BCD}", "\u{0BA3}\u{0BCD}")
                .unwrap_or_else(|| lemma.to_string());
            pieces.push(PieceSpec::new(
                MorphemeSlot::Pakuti,
                lemma,
                mut_stem,
                "stem_ll_to_nn",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                "\u{0B9F}\u{0BCD}",
                "\u{0B9F}\u{0BCD}",
                "past",
            ));
            rules.push("nannool_227_la_lla_nasal_mutation".to_string());
            *joins += 1;
        }
        VerbSubClass::Class2 | VerbSubClass::Class7 => {
            pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Sandhi,
                "\u{0BA8}\u{0BCD}",
                "\u{0BA8}\u{0BCD}",
                "nasal_sandhi",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                "\u{0BA4}\u{0BCD}",
                "\u{0BA4}\u{0BCD}",
                "past",
            ));
        }
        VerbSubClass::Class3 => {
            let mut raw_pak = lemma.to_string();
            if let Some(last) = Letters::new(lemma).last() {
                if let Ok(parts) = split_uyirmei(last) {
                    if parts.uyir == "\u{0B89}" {
                        let keep = lemma.len() - last.len();
                        raw_pak.truncate(keep);
                        raw_pak.push_str(&parts.mei);
                        rules.push("nannool_164_kurriyalugaram_elision".to_string());
                        *joins += 1;
                    }
                }
            }
            pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, raw_pak, "root"));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                "\u{0B87}\u{0BA9}\u{0BCD}",
                "\u{0B87}\u{0BA9}\u{0BCD}",
                "past",
            ));
        }
        VerbSubClass::Class4 => {
            let _ = degeminate_class4_past_stem(lemma);
            if let Some(last) = Letters::new(lemma).last() {
                if let Ok(parts) = split_uyirmei(last) {
                    let keep = lemma.len() - last.len();
                    let raw = format!("{}{}", &lemma[..keep], parts.mei);
                    let id = parts.mei.to_string();
                    pieces.push(PieceSpec::new(
                        MorphemeSlot::Pakuti,
                        lemma,
                        raw,
                        "stem_geminate",
                    ));
                    pieces.push(PieceSpec::new(MorphemeSlot::Idainilai, &id, &id, "past"));
                    rules.push("nannool_164_mutriyalugaram_elision".to_string());
                    *joins += 1;
                }
            }
        }
        VerbSubClass::Class5aNn => {
            pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                "\u{0B9F}\u{0BCD}",
                "\u{0B9F}\u{0BCD}",
                "past",
            ));
        }
        VerbSubClass::Class5aN => {
            pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                "\u{0BB1}\u{0BCD}",
                "\u{0BB1}\u{0BCD}",
                "past",
            ));
        }
        VerbSubClass::Class5b => {
            let mut_stem = replace_trailing_unit(lemma, "\u{0BB2}\u{0BCD}", "\u{0BB1}\u{0BCD}")
                .unwrap_or_else(|| lemma.to_string());
            pieces.push(PieceSpec::new(
                MorphemeSlot::Pakuti,
                lemma,
                mut_stem,
                "stem_l_to_r",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                "\u{0BB1}\u{0BCD}",
                "\u{0BB1}\u{0BCD}",
                "past",
            ));
            rules.push("nannool_227_la_lla_stop_mutation".to_string());
            *joins += 1;
        }
        VerbSubClass::Class5c => {
            let mut_stem = replace_trailing_unit(lemma, "\u{0BB3}\u{0BCD}", "\u{0B9F}\u{0BCD}")
                .unwrap_or_else(|| lemma.to_string());
            pieces.push(PieceSpec::new(
                MorphemeSlot::Pakuti,
                lemma,
                mut_stem,
                "stem_ll_to_t",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                "\u{0B9F}\u{0BCD}",
                "\u{0B9F}\u{0BCD}",
                "past",
            ));
            rules.push("nannool_227_la_lla_stop_mutation".to_string());
            *joins += 1;
        }
        VerbSubClass::Class6 => {
            pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Sandhi,
                "\u{0BA4}\u{0BCD}",
                "\u{0BA4}\u{0BCD}",
                "strong_sandhi",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                "\u{0BA4}\u{0BCD}",
                "\u{0BA4}\u{0BCD}",
                "past",
            ));
        }
    }
    Ok(())
}

fn append_present_stem(
    lemma: &str,
    resolved: &ResolvedVerb,
    png: PngTag,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    let sub = resolved
        .paradigm
        .as_ref()
        .map(|p| p.sub_class)
        .or_else(|| resolved.info.as_ref().and_then(|i| i.sub_class));

    if let Some(irreg) = &resolved.irregular {
        let pres_base = irreg
            .present_stem
            .strip_suffix("\u{0B95}\u{0BBF}\u{0BB1}\u{0BC1}")
            .or_else(|| {
                irreg
                    .present_stem
                    .strip_suffix("\u{0B95}\u{0BCD}\u{0B95}\u{0BBF}\u{0BB1}\u{0BC1}")
            })
            .unwrap_or(lemma);
        pieces.push(PieceSpec::new(
            MorphemeSlot::Pakuti,
            lemma,
            pres_base,
            if pres_base == lemma {
                "root"
            } else {
                "root_irregular"
            },
        ));
    } else if matches!(sub, Some(VerbSubClass::Class5b)) {
        let mut_stem = replace_trailing_unit(lemma, "\u{0BB2}\u{0BCD}", "\u{0BB1}\u{0BCD}")
            .unwrap_or_else(|| lemma.to_string());
        pieces.push(PieceSpec::new(
            MorphemeSlot::Pakuti,
            lemma,
            mut_stem,
            "stem_l_to_r",
        ));
        rules.push("nannool_227_la_lla_stop_mutation".to_string());
        *joins += 1;
    } else if matches!(sub, Some(VerbSubClass::Class5c)) {
        let mut_stem = replace_trailing_unit(lemma, "\u{0BB3}\u{0BCD}", "\u{0B9F}\u{0BCD}")
            .unwrap_or_else(|| lemma.to_string());
        pieces.push(PieceSpec::new(
            MorphemeSlot::Pakuti,
            lemma,
            mut_stem,
            "stem_ll_to_t",
        ));
        rules.push("nannool_227_la_lla_stop_mutation".to_string());
        *joins += 1;
    } else {
        pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
        if is_strong_verb(resolved) {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Sandhi,
                "\u{0B95}\u{0BCD}",
                "\u{0B95}\u{0BCD}",
                "strong_sandhi",
            ));
        }
    }

    let (underlying, raw) = if png == PngTag::ThirdPlNeut {
        (
            "\u{0B95}\u{0BBF}\u{0BA9}\u{0BCD}\u{0BB1}\u{0BC1}",
            "\u{0B95}\u{0BBF}\u{0BA9}\u{0BCD}\u{0BB1}\u{0BCD}",
        )
    } else {
        (
            "\u{0B95}\u{0BBF}\u{0BB1}\u{0BC1}",
            "\u{0B95}\u{0BBF}\u{0BB1}\u{0BCD}",
        )
    };
    pieces.push(PieceSpec::new(
        MorphemeSlot::Idainilai,
        underlying,
        raw,
        "present",
    ));
    rules.push("nannool_164_kurriyalugaram_elision".to_string());
    *joins += 1;
    Ok(())
}

fn append_future_stem(
    lemma: &str,
    resolved: &ResolvedVerb,
    is_finite_personal: bool,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    let sub = resolved
        .paradigm
        .as_ref()
        .map(|p| p.sub_class)
        .or_else(|| resolved.info.as_ref().and_then(|i| i.sub_class));

    if let Some(irreg) = &resolved.irregular {
        let fs = irreg.future_stem;
        if let Some(base) = fs.strip_suffix("\u{0BB5}\u{0BCD}") {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Pakuti,
                lemma,
                base,
                if base == lemma {
                    "root"
                } else {
                    "root_irregular"
                },
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                "\u{0BB5}\u{0BCD}",
                "\u{0BB5}\u{0BCD}",
                "future",
            ));
            return Ok(());
        } else if let Some(base) = fs.strip_suffix("\u{0BAA}\u{0BCD}") {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Pakuti,
                lemma,
                base,
                if base == lemma {
                    "root"
                } else {
                    "root_irregular"
                },
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                "\u{0BAA}\u{0BCD}",
                "\u{0BAA}\u{0BCD}",
                "future",
            ));
            return Ok(());
        }
    }

    match sub {
        Some(VerbSubClass::Class6 | VerbSubClass::Class7) => {
            pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Sandhi,
                "\u{0BAA}\u{0BCD}",
                "\u{0BAA}\u{0BCD}",
                "strong_sandhi",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                "\u{0BAA}\u{0BCD}",
                "\u{0BAA}\u{0BCD}",
                "future",
            ));
        }
        Some(VerbSubClass::Class5aNn | VerbSubClass::Class5aN) => {
            pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                "\u{0BAA}\u{0BCD}",
                "\u{0BAA}\u{0BCD}",
                "future",
            ));
        }
        Some(VerbSubClass::Class5b) => {
            let mut_stem = replace_trailing_unit(lemma, "\u{0BB2}\u{0BCD}", "\u{0BB1}\u{0BCD}")
                .unwrap_or_else(|| lemma.to_string());
            pieces.push(PieceSpec::new(
                MorphemeSlot::Pakuti,
                lemma,
                mut_stem,
                "stem_l_to_r",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                "\u{0BAA}\u{0BCD}",
                "\u{0BAA}\u{0BCD}",
                "future",
            ));
            rules.push("nannool_227_la_lla_stop_mutation".to_string());
            *joins += 1;
        }
        Some(VerbSubClass::Class5c) => {
            let mut_stem = replace_trailing_unit(lemma, "\u{0BB3}\u{0BCD}", "\u{0B9F}\u{0BCD}")
                .unwrap_or_else(|| lemma.to_string());
            pieces.push(PieceSpec::new(
                MorphemeSlot::Pakuti,
                lemma,
                mut_stem,
                "stem_ll_to_t",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                "\u{0BAA}\u{0BCD}",
                "\u{0BAA}\u{0BCD}",
                "future",
            ));
            rules.push("nannool_227_la_lla_stop_mutation".to_string());
            *joins += 1;
        }
        _ => {
            let marker = if !is_finite_personal
                && matches!(
                    sub,
                    Some(VerbSubClass::Class1a | VerbSubClass::Class1b | VerbSubClass::Class1c)
                ) {
                "\u{0BAA}\u{0BCD}"
            } else {
                "\u{0BB5}\u{0BCD}"
            };
            pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                marker,
                marker,
                "future",
            ));
        }
    }
    Ok(())
}

fn append_weak_stem_before_vowel(
    lemma: &str,
    _resolved: &ResolvedVerb,
    _idx: &VerbIndex,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    if let Some(last) = Letters::new(lemma).last() {
        if let Ok(parts) = split_uyirmei(last) {
            if parts.uyir == "\u{0B89}" {
                let keep = lemma.len() - last.len();
                let raw = format!("{}{}", &lemma[..keep], parts.mei);
                pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, raw, "root"));
                rules.push(ugaram_elision_rule_for_word(lemma).to_string());
                *joins += 1;
                return Ok(());
            }
        }
    }
    if is_thanikkuril_otru(lemma) {
        if let Some(last) = Letters::new(lemma).last() {
            let raw = format!("{lemma}{last}");
            pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, raw, "root"));
            rules.push("nannool_205_thanikkuril_otru".to_string());
            *joins += 1;
            return Ok(());
        }
    }
    pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
    if let Some(last) = Letters::new(lemma).last() {
        if let Some((g_mei, g_gloss, g_rule)) = glide_for_vowel_unit(last) {
            pieces.push(PieceSpec::new(MorphemeSlot::Sandhi, g_mei, g_mei, g_gloss));
            rules.push(g_rule.to_string());
            *joins += 1;
        }
    }
    Ok(())
}

fn append_infinitive_pieces(
    lemma: &str,
    resolved: &ResolvedVerb,
    _idx: &VerbIndex,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    if let Some(irreg) = &resolved.irregular {
        if !irreg.infinitive.is_empty() {
            if let Some(base) = irreg.infinitive.strip_suffix("\u{0B95}") {
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Pakuti,
                    lemma,
                    base,
                    if base == lemma {
                        "root"
                    } else {
                        "root_irregular"
                    },
                ));
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Vikuti,
                    "\u{0B95}",
                    "\u{0B95}",
                    "infinitive",
                ));
                return Ok(());
            } else {
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Pakuti,
                    lemma,
                    irreg.infinitive,
                    "root_irregular",
                ));
                return Ok(());
            }
        }
    }

    let p = resolved
        .paradigm
        .as_ref()
        .ok_or_else(|| MorphError::IncompatibleFeatures(format!("missing paradigm for {lemma}")))?;
    let inf = synthesize_regular_infinitive(lemma, p);
    match p.sub_class {
        VerbSubClass::Class6 | VerbSubClass::Class7 => {
            pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
            let suf = p.infinitive_suffix;
            pieces.push(PieceSpec::new(MorphemeSlot::Vikuti, suf, suf, "infinitive"));
        }
        VerbSubClass::Class5b => {
            let base = inf.strip_suffix("\u{0B95}").unwrap_or(&inf);
            pieces.push(PieceSpec::new(
                MorphemeSlot::Pakuti,
                lemma,
                base,
                "stem_l_to_r",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Vikuti,
                "\u{0B95}",
                "\u{0B95}",
                "infinitive",
            ));
            rules.push("nannool_227_la_lla_stop_mutation".to_string());
            *joins += 1;
        }
        VerbSubClass::Class5c => {
            let base = inf.strip_suffix("\u{0B95}").unwrap_or(&inf);
            pieces.push(PieceSpec::new(
                MorphemeSlot::Pakuti,
                lemma,
                base,
                "stem_ll_to_t",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Vikuti,
                "\u{0B95}",
                "\u{0B95}",
                "infinitive",
            ));
            rules.push("nannool_227_la_lla_stop_mutation".to_string());
            *joins += 1;
        }
        _ => {
            if let Some(last) = Letters::new(lemma).last() {
                if let Ok(parts) = split_uyirmei(last) {
                    if parts.uyir == "\u{0B89}" {
                        let keep = lemma.len() - last.len();
                        let raw = format!("{}{}", &lemma[..keep], parts.mei);
                        pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, raw, "root"));
                        pieces.push(PieceSpec::new(
                            MorphemeSlot::Vikuti,
                            "\u{0B85}",
                            "\u{0B85}",
                            "infinitive",
                        ));
                        rules.push("nannool_164_kurriyalugaram_elision".to_string());
                        *joins += 1;
                        return Ok(());
                    }
                }
            }
            if is_thanikkuril_otru(lemma) {
                if let Some(last) = Letters::new(lemma).last() {
                    let raw = format!("{lemma}{last}");
                    pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, raw, "root"));
                    pieces.push(PieceSpec::new(
                        MorphemeSlot::Vikuti,
                        "\u{0B85}",
                        "\u{0B85}",
                        "infinitive",
                    ));
                    rules.push("nannool_205_thanikkuril_otru".to_string());
                    *joins += 1;
                    return Ok(());
                }
            }
            pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
            if let Some(last) = Letters::new(lemma).last() {
                if let Some((g_mei, g_gloss, g_rule)) = glide_for_vowel_unit(last) {
                    pieces.push(PieceSpec::new(MorphemeSlot::Sandhi, g_mei, g_mei, g_gloss));
                    rules.push(g_rule.to_string());
                    *joins += 1;
                }
            }
            pieces.push(PieceSpec::new(
                MorphemeSlot::Vikuti,
                "\u{0B85}",
                "\u{0B85}",
                "infinitive",
            ));
        }
    }
    Ok(())
}

fn append_imperative_plural_pieces(
    lemma: &str,
    resolved: &ResolvedVerb,
    idx: &VerbIndex,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    if let Some(irreg) = &resolved.irregular {
        if !irreg.imperative_pl.is_empty() {
            if let Some(pre_ngkal) = irreg
                .imperative_pl
                .strip_suffix("\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}")
            {
                if let Some(last) = Letters::new(pre_ngkal).last() {
                    if let Ok(parts) = split_uyirmei(last) {
                        if parts.uyir == "\u{0B89}" {
                            let base = format!(
                                "{}{}",
                                &pre_ngkal[..pre_ngkal.len() - last.len()],
                                parts.mei
                            );
                            if is_thanikkuril_otru(lemma) {
                                if let Some(lemma_last) = Letters::new(lemma).last() {
                                    if base.strip_prefix(lemma) == Some(lemma_last) {
                                        pieces.push(PieceSpec::new(
                                            MorphemeSlot::Pakuti,
                                            lemma,
                                            lemma,
                                            "root",
                                        ));
                                        pieces.push(PieceSpec::new(
                                            MorphemeSlot::Sandhi,
                                            lemma_last,
                                            lemma_last,
                                            "thanikkuril_otru",
                                        ));
                                        pieces.push(PieceSpec::new(
                                            MorphemeSlot::Vikuti,
                                            "\u{0B89}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}",
                                            "\u{0B89}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}",
                                            "imperative_pl",
                                        ));
                                        rules.push("nannool_205_thanikkuril_otru".to_string());
                                        *joins += 1;
                                        return Ok(());
                                    }
                                }
                            }
                            let mut gloss = "root_irregular";
                            if base == lemma {
                                gloss = "root";
                            } else if strip_trailing_u_unit(lemma).as_deref() == Some(base.as_str())
                            {
                                gloss = "root";
                                rules.push(ugaram_elision_rule_for_word(lemma).to_string());
                                *joins += 1;
                            }
                            pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, base, gloss));
                            pieces.push(PieceSpec::new(
                                MorphemeSlot::Vikuti,
                                "\u{0B89}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}",
                                "\u{0B89}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}",
                                "imperative_pl",
                            ));
                            return Ok(());
                        }
                    }
                }
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Pakuti,
                    lemma,
                    pre_ngkal,
                    if pre_ngkal == lemma {
                        "root"
                    } else {
                        "root_irregular"
                    },
                ));
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Vikuti,
                    "\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}",
                    "\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}",
                    "imperative_pl",
                ));
                return Ok(());
            }
        }
    }

    let suf = resolved
        .paradigm
        .as_ref()
        .map(|p| p.imperative_pl_suffix)
        .filter(|s| !s.is_empty())
        .unwrap_or("\u{0B89}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}");
    append_weak_stem_before_vowel(lemma, resolved, idx, pieces, rules, joins)?;
    pieces.push(PieceSpec::new(
        MorphemeSlot::Vikuti,
        suf,
        suf,
        "imperative_pl",
    ));
    Ok(())
}

fn append_optative_pieces(
    lemma: &str,
    resolved: &ResolvedVerb,
    idx: &VerbIndex,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    if let Some(irreg) = &resolved.irregular {
        let base = irreg
            .present_stem
            .strip_suffix(idx.present_kiry_form)
            .unwrap_or(lemma);
        if !base.is_empty() {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Pakuti,
                lemma,
                base,
                if base == lemma {
                    "root"
                } else {
                    "root_irregular"
                },
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Vikuti,
                "\u{0B95}",
                "\u{0B95}",
                "optative",
            ));
            return Ok(());
        }
    }

    let sub = resolved
        .paradigm
        .as_ref()
        .map(|p| p.sub_class)
        .or_else(|| resolved.info.as_ref().and_then(|i| i.sub_class));
    if matches!(
        sub,
        Some(
            VerbSubClass::Class5b
                | VerbSubClass::Class5c
                | VerbSubClass::Class6
                | VerbSubClass::Class7
        )
    ) {
        append_infinitive_pieces(lemma, resolved, idx, pieces, rules, joins)?;
        if let Some(last_piece) = pieces.last_mut() {
            if let Some(stripped) = last_piece.raw.strip_suffix("\u{0B95}") {
                last_piece.raw = format!("{stripped}\u{0B95}\u{0BCD}");
            }
        }
        pieces.push(PieceSpec::new(
            MorphemeSlot::Vikuti,
            "\u{0B85}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}\u{0BAE}\u{0BCD}",
            "\u{0B85}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}\u{0BAE}\u{0BCD}",
            "optative",
        ));
        rules.push("nannool_204_udalmel_uyir".to_string());
        *joins += 1;
        return Ok(());
    }

    pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
    pieces.push(PieceSpec::new(
        MorphemeSlot::Vikuti,
        "\u{0B95}",
        "\u{0B95}",
        "optative",
    ));
    Ok(())
}

fn append_negative_stem_pieces(
    lemma: &str,
    resolved: &ResolvedVerb,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    if let Some(irreg) = &resolved.irregular {
        if let Some(last) = Letters::new(irreg.neg_stem).last() {
            if let Ok(parts) = split_uyirmei(last) {
                if parts.uyir == "\u{0B86}" {
                    let pre_aa = format!(
                        "{}{}",
                        &irreg.neg_stem[..irreg.neg_stem.len() - last.len()],
                        parts.mei
                    );
                    if is_thanikkuril_otru(lemma) {
                        if let Some(lemma_last) = Letters::new(lemma).last() {
                            if pre_aa.strip_prefix(lemma) == Some(lemma_last) {
                                pieces.push(PieceSpec::new(
                                    MorphemeSlot::Pakuti,
                                    lemma,
                                    lemma,
                                    "root",
                                ));
                                pieces.push(PieceSpec::new(
                                    MorphemeSlot::Sandhi,
                                    lemma_last,
                                    lemma_last,
                                    "thanikkuril_otru",
                                ));
                                pieces.push(PieceSpec::new(
                                    MorphemeSlot::Idainilai,
                                    "\u{0B86}",
                                    "\u{0B86}",
                                    "negative",
                                ));
                                rules.push("nannool_205_thanikkuril_otru".to_string());
                                *joins += 1;
                                return Ok(());
                            }
                        }
                    }
                    let mut gloss = "root_irregular";
                    if pre_aa == lemma {
                        gloss = "root";
                    } else if strip_trailing_u_unit(lemma).as_deref() == Some(pre_aa.as_str()) {
                        gloss = "root";
                        rules.push(ugaram_elision_rule_for_word(lemma).to_string());
                        *joins += 1;
                    }
                    pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, pre_aa, gloss));
                    pieces.push(PieceSpec::new(
                        MorphemeSlot::Idainilai,
                        "\u{0B86}",
                        "\u{0B86}",
                        "negative",
                    ));
                    return Ok(());
                }
            }
        }
    }

    if is_strong_verb(resolved) {
        pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
        pieces.push(PieceSpec::new(
            MorphemeSlot::Sandhi,
            "\u{0B95}\u{0BCD}\u{0B95}\u{0BCD}",
            "\u{0B95}\u{0BCD}\u{0B95}\u{0BCD}",
            "strong_sandhi",
        ));
    } else if matches!(
        resolved.paradigm.as_ref().map(|p| p.sub_class),
        Some(VerbSubClass::Class5b | VerbSubClass::Class5c)
    ) {
        let p = resolved.paradigm.as_ref().unwrap();
        let inf = synthesize_regular_infinitive(lemma, p);
        let base = format!("{inf}\u{0BCD}");
        pieces.push(PieceSpec::new(
            MorphemeSlot::Pakuti,
            lemma,
            base,
            if p.sub_class == VerbSubClass::Class5b {
                "stem_l_to_r"
            } else {
                "stem_ll_to_t"
            },
        ));
        rules.push("nannool_227_la_lla_stop_mutation".to_string());
        *joins += 1;
    } else {
        append_weak_stem_before_vowel(lemma, resolved, verb_index(), pieces, rules, joins)?;
    }

    pieces.push(PieceSpec::new(
        MorphemeSlot::Idainilai,
        "\u{0B86}",
        "\u{0B86}",
        "negative",
    ));
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn append_nonfinite_pieces(
    lemma: &str,
    resolved: &ResolvedVerb,
    mood: MoodTag,
    tense: Option<TenseTag>,
    polarity: Option<Polarity>,
    idx: &VerbIndex,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    match mood {
        MoodTag::Infinitive => {
            append_infinitive_pieces(lemma, resolved, idx, pieces, rules, joins)?;
        }
        MoodTag::NegativeConditional => {
            append_negative_stem_pieces(lemma, resolved, pieces, rules, joins)?;
            pieces.push(PieceSpec::new(
                MorphemeSlot::Vikuti,
                "\u{0BB5}\u{0BBF}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BBE}\u{0BB2}\u{0BCD}",
                "\u{0BB5}\u{0BBF}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BBE}\u{0BB2}\u{0BCD}",
                "negative_conditional",
            ));
        }
        MoodTag::Vinaiyecham => {
            if matches!(polarity, Some(Polarity::Negative)) {
                append_negative_stem_pieces(lemma, resolved, pieces, rules, joins)?;
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Vikuti,
                    "\u{0BAE}\u{0BB2}\u{0BCD}",
                    "\u{0BAE}\u{0BB2}\u{0BCD}",
                    "neg_vinaiyecham",
                ));
            } else {
                append_avp_pieces(lemma, resolved, idx, pieces, rules, joins)?;
            }
        }
        MoodTag::Conditional => {
            if matches!(polarity, Some(Polarity::Negative)) {
                append_negative_stem_pieces(lemma, resolved, pieces, rules, joins)?;
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Vikuti,
                    "\u{0BB5}\u{0BBF}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BBE}\u{0BB2}\u{0BCD}",
                    "\u{0BB5}\u{0BBF}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BBE}\u{0BB2}\u{0BCD}",
                    "negative_conditional",
                ));
            } else {
                append_past_stem(lemma, resolved, pieces, rules, joins)?;
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Vikuti,
                    "\u{0B86}\u{0BB2}\u{0BCD}",
                    "\u{0B86}\u{0BB2}\u{0BCD}",
                    "conditional",
                ));
            }
        }
        MoodTag::Peyarecham => {
            if matches!(polarity, Some(Polarity::Negative)) {
                append_negative_stem_pieces(lemma, resolved, pieces, rules, joins)?;
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Vikuti,
                    "\u{0BA4}",
                    "\u{0BA4}",
                    "neg_peyarecham",
                ));
            } else {
                let t = tense.unwrap_or(TenseTag::Past);
                if t == TenseTag::Future {
                    append_future_neut_um_pieces(
                        lemma,
                        resolved,
                        "future_peyarecham",
                        pieces,
                        rules,
                        joins,
                    )?;
                } else {
                    append_tense_stem_for_participial(
                        lemma,
                        resolved,
                        t,
                        "\u{0B85}\u{0BB5}\u{0BA9}\u{0BCD}",
                        pieces,
                        rules,
                        joins,
                    )?;
                    pieces.push(PieceSpec::new(
                        MorphemeSlot::Vikuti,
                        "\u{0B85}",
                        "\u{0B85}",
                        "peyarecham",
                    ));
                }
            }
        }
        MoodTag::VerbalNoun => {
            append_verbal_noun_pieces(lemma, resolved, idx, pieces, rules, joins)?;
        }
        _ => {
            return Err(MorphError::IncompatibleFeatures(format!(
                "unsupported non-finite mood {:?}",
                mood
            )));
        }
    }
    Ok(())
}

fn append_verbal_noun_pieces(
    lemma: &str,
    resolved: &ResolvedVerb,
    idx: &VerbIndex,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    if let Some(irreg) = &resolved.irregular {
        if irreg.lemma == "\u{0BA8}\u{0BBF}\u{0BB2}\u{0BCD}" {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Pakuti,
                lemma,
                "\u{0BA8}\u{0BBF}\u{0BB1}\u{0BCD}",
                "stem_l_to_r",
            ));
            rules.push("nannool_227_la_lla_stop_mutation".to_string());
            *joins += 1;
            pieces.push(PieceSpec::new(
                MorphemeSlot::Vikuti,
                "\u{0BA4}\u{0BB2}\u{0BCD}",
                "\u{0BB1}\u{0BB2}\u{0BCD}",
                "verbal_noun",
            ));
            return Ok(());
        }
        let stem = match irreg.lemma {
            "\u{0B9A}\u{0BCA}\u{0BB2}\u{0BCD}" => {
                "\u{0B9A}\u{0BCA}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BC1}"
            }
            "\u{0B95}\u{0BBE}\u{0BA3}\u{0BCD}" => "\u{0B95}\u{0BBE}\u{0BA3}\u{0BC1}",
            "\u{0BB5}\u{0BBE}" | "\u{0BA4}\u{0BBE}" => irreg
                .present_stem
                .strip_suffix(idx.present_kiry_form)
                .unwrap_or(irreg.lemma),
            _ => irreg.lemma,
        };
        pieces.push(PieceSpec::new(
            MorphemeSlot::Pakuti,
            lemma,
            stem,
            if stem == lemma {
                "root"
            } else {
                "root_irregular"
            },
        ));
        pieces.push(PieceSpec::new(
            MorphemeSlot::Vikuti,
            "\u{0BA4}\u{0BB2}\u{0BCD}",
            "\u{0BA4}\u{0BB2}\u{0BCD}",
            "verbal_noun",
        ));
        return Ok(());
    }

    let p = resolved
        .paradigm
        .as_ref()
        .ok_or_else(|| MorphError::IncompatibleFeatures(format!("missing paradigm for {lemma}")))?;
    match p.sub_class {
        VerbSubClass::Class5c => {
            let stem = replace_trailing_unit(lemma, "\u{0BB3}\u{0BCD}", "\u{0B9F}\u{0BCD}")
                .unwrap_or_else(|| lemma.to_string());
            pieces.push(PieceSpec::new(
                MorphemeSlot::Pakuti,
                lemma,
                stem,
                "stem_ll_to_t",
            ));
            rules.push("nannool_227_la_lla_stop_mutation".to_string());
            *joins += 1;
        }
        VerbSubClass::Class5b => {
            let stem = replace_trailing_unit(lemma, "\u{0BB2}\u{0BCD}", "\u{0BB1}\u{0BCD}")
                .unwrap_or_else(|| lemma.to_string());
            pieces.push(PieceSpec::new(
                MorphemeSlot::Pakuti,
                lemma,
                stem,
                "stem_l_to_r",
            ));
            rules.push("nannool_227_la_lla_stop_mutation".to_string());
            *joins += 1;
        }
        _ => {
            pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
        }
    }
    pieces.push(PieceSpec::new(
        MorphemeSlot::Vikuti,
        p.verbal_noun_suffix,
        p.verbal_noun_suffix,
        "verbal_noun",
    ));
    Ok(())
}

fn append_avp_pieces(
    lemma: &str,
    resolved: &ResolvedVerb,
    _idx: &VerbIndex,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    if let Some(irreg) = &resolved.irregular {
        if !irreg.avp.is_empty() {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Pakuti,
                lemma,
                irreg.avp,
                "avp",
            ));
            return Ok(());
        }
    }
    if matches!(
        resolved.paradigm.as_ref().map(|p| p.sub_class),
        Some(VerbSubClass::Class3)
    ) {
        let mut raw = lemma.to_string();
        if let Some(last) = Letters::new(lemma).last() {
            if let Ok(parts) = split_uyirmei(last) {
                if parts.uyir == "\u{0B89}" {
                    let keep = lemma.len() - last.len();
                    raw.truncate(keep);
                    raw.push_str(&parts.mei);
                    rules.push("nannool_164_kurriyalugaram_elision".to_string());
                    *joins += 1;
                }
            }
        }
        pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, raw, "root"));
        pieces.push(PieceSpec::new(
            MorphemeSlot::Vikuti,
            "\u{0B87}",
            "\u{0B87}",
            "avp",
        ));
        return Ok(());
    }
    let p = resolved
        .paradigm
        .as_ref()
        .ok_or_else(|| MorphError::IncompatibleFeatures(format!("missing paradigm for {lemma}")))?;
    let avp = synthesize_regular_avp(lemma, p);
    if let Some(stem) = avp.strip_suffix("\u{0BA4}\u{0BC1}") {
        pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, stem, "root"));
        pieces.push(PieceSpec::new(
            MorphemeSlot::Vikuti,
            "\u{0BA4}\u{0BC1}",
            "\u{0BA4}\u{0BC1}",
            "avp",
        ));
    } else {
        pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, avp, "avp"));
    }
    Ok(())
}

fn append_tense_stem_for_participial(
    lemma: &str,
    resolved: &ResolvedVerb,
    tense: TenseTag,
    nominalizer: &str,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    match tense {
        TenseTag::Past => append_past_stem(lemma, resolved, pieces, rules, joins),
        TenseTag::Present => {
            append_present_stem(lemma, resolved, PngTag::ThirdSgMasc, pieces, rules, joins)
        }
        TenseTag::Future => {
            let is_future_personal = tables::NOMINALIZER_HEAD
                .iter()
                .find(|row| row.text("form") == Some(nominalizer))
                .is_some_and(|row| row.texts("attaches_to").any(|a| a == "future_personal"));
            append_future_participle_stem(lemma, resolved, is_future_personal, pieces, rules, joins)
        }
    }
}

fn append_future_participle_stem(
    lemma: &str,
    resolved: &ResolvedVerb,
    is_future_personal: bool,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    if let Some(irreg) = &resolved.irregular {
        if is_future_personal {
            let expected_base = irreg
                .future_stem
                .strip_suffix("\u{0BB5}\u{0BCD}")
                .or_else(|| irreg.future_stem.strip_suffix("\u{0BAA}\u{0BCD}"))
                .unwrap_or("");
            if !expected_base.is_empty() {
                let (gloss, has_227) = if expected_base == lemma {
                    ("root", false)
                } else if lemma == "\u{0BA8}\u{0BBF}\u{0BB2}\u{0BCD}" {
                    ("stem_l_to_r", true)
                } else {
                    ("root_irregular", false)
                };
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Pakuti,
                    lemma,
                    expected_base,
                    gloss,
                ));
                if has_227 {
                    rules.push("nannool_227_la_lla_stop_mutation".to_string());
                    *joins += 1;
                }
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Idainilai,
                    "\u{0BAA}\u{0BCD}",
                    "\u{0BAA}\u{0BCD}",
                    "future",
                ));
                return Ok(());
            }
        }
        return append_future_stem(lemma, resolved, !is_future_personal, pieces, rules, joins);
    }

    if let Some(p) = &resolved.paradigm {
        let marker = if is_future_personal {
            p.future_personal_participle
        } else {
            p.future_neut_participle
        };
        if matches!(p.sub_class, VerbSubClass::Class6 | VerbSubClass::Class7)
            || marker == "\u{0BAA}\u{0BCD}\u{0BAA}\u{0BCD}"
        {
            pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Sandhi,
                "\u{0BAA}\u{0BCD}",
                "\u{0BAA}\u{0BCD}",
                "strong_sandhi",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                "\u{0BAA}\u{0BCD}",
                "\u{0BAA}\u{0BCD}",
                "future",
            ));
            return Ok(());
        }
        if matches!(
            p.sub_class,
            VerbSubClass::Class5b
                | VerbSubClass::Class5c
                | VerbSubClass::Class5aNn
                | VerbSubClass::Class5aN
        ) {
            return append_future_stem(lemma, resolved, false, pieces, rules, joins);
        }
        if !marker.is_empty() {
            pieces.push(PieceSpec::new(MorphemeSlot::Pakuti, lemma, lemma, "root"));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Idainilai,
                marker,
                marker,
                "future",
            ));
            return Ok(());
        }
    }
    append_future_stem(lemma, resolved, !is_future_personal, pieces, rules, joins)
}

struct NomHeadInfo {
    form: &'static str,
    gloss: &'static str,
    oblique_stem: &'static str,
}

fn nom_png_and_number(png_str: &str) -> Option<(PngTag, &'static str, NumberTag)> {
    match png_str {
        "third_sg_masc" => Some((PngTag::ThirdSgMasc, "third_sg_masc", NumberTag::Singular)),
        "third_sg_fem" => Some((PngTag::ThirdSgFem, "third_sg_fem", NumberTag::Singular)),
        "third_sg_hon" => Some((
            PngTag::ThirdSgHonorific,
            "third_sg_hon",
            NumberTag::Singular,
        )),
        "third_pl_epicene" => Some((
            PngTag::ThirdPlEpicene,
            "third_pl_epicene",
            NumberTag::Plural,
        )),
        "third_sg_neut" => Some((PngTag::ThirdSgNeut, "third_sg_neut", NumberTag::Singular)),
        "third_pl_neut" => Some((PngTag::ThirdPlNeut, "third_pl_neut", NumberTag::Plural)),
        _ => None,
    }
}

fn resolve_participial_nominalizer(f: &GrammaticalFeatures) -> Result<NomHeadInfo, MorphError> {
    let mut matched: Option<NomHeadInfo> = None;

    for row in tables::NOMINALIZER_HEAD {
        let Some(form) = row.text("form") else {
            continue;
        };
        let Some(png_str) = row.text("png") else {
            continue;
        };
        let Some((png, gloss, number)) = nom_png_and_number(png_str) else {
            continue;
        };
        let oblique_stem = row.text("oblique_stem").unwrap_or(form);

        if let Some(req_nom) = &f.nominalizer {
            if form != req_nom {
                continue;
            }
            if let Some(req_png) = f.png {
                if req_png != png {
                    return Err(MorphError::IncompatibleFeatures(format!(
                        "nominalizer {req_nom} conflicts with png {:?}",
                        req_png
                    )));
                }
            }
            if let Some(req_num) = f.number {
                if req_num != number {
                    return Err(MorphError::IncompatibleFeatures(format!(
                        "nominalizer {req_nom} conflicts with number {:?}",
                        req_num
                    )));
                }
            }
            matched = Some(NomHeadInfo {
                form,
                gloss,
                oblique_stem,
            });
            break;
        } else if let Some(req_png) = f.png {
            if png == req_png {
                if let Some(req_num) = f.number {
                    if req_num != number {
                        return Err(MorphError::IncompatibleFeatures(format!(
                            "participial png {:?} conflicts with number {:?}",
                            req_png, req_num
                        )));
                    }
                }
                matched = Some(NomHeadInfo {
                    form,
                    gloss,
                    oblique_stem,
                });
                break;
            }
        }
    }

    if let Some(info) = matched {
        Ok(info)
    } else if let Some(req_nom) = &f.nominalizer {
        Err(MorphError::IncompatibleFeatures(format!(
            "unsupported nominalizer {req_nom}"
        )))
    } else {
        Err(MorphError::IncompatibleFeatures(
            "could not resolve participial nominalizer".to_string(),
        ))
    }
}

fn append_avai_arru_oblique(
    nom: &NomHeadInfo,
    vowel_follows: bool,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) {
    // `NOMINALIZER_HEAD` stores `அவற்று` (`அவ்` + `அற்று`); emit the split `அவ்` + `அற்று`
    // pieces so `build_word` fuses them cleanly without duplicating `அவ`.
    let arru = nom
        .oblique_stem
        .strip_prefix("\u{0B85}\u{0BB5}")
        .map(|tail| format!("\u{0B85}{tail}"))
        .unwrap_or_else(|| "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}".to_string());
    let arru_raw = if vowel_follows {
        strip_trailing_u_unit(&arru)
            .unwrap_or_else(|| "\u{0B85}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BCD}".to_string())
    } else {
        arru.clone()
    };
    pieces.push(PieceSpec::new(
        MorphemeSlot::Nominalizer,
        nom.form,
        "\u{0B85}\u{0BB5}\u{0BCD}",
        nom.gloss,
    ));
    pieces.push(PieceSpec::new(
        MorphemeSlot::Chariyai,
        &arru,
        arru_raw,
        "chariyai_arru",
    ));
    rules.push("nannool_244_chariyai_arru".to_string());
    rules.push("nannool_204_udalmel_uyir".to_string());
    if vowel_follows {
        rules.push("nannool_164_kurriyalugaram_elision".to_string());
        *joins += 1;
    }
}

fn append_nominalizer_case_only(
    nom: &NomHeadInfo,
    case: CaseTag,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    if case == CaseTag::Nominative {
        pieces.push(PieceSpec::new(
            MorphemeSlot::Nominalizer,
            nom.form,
            nom.form,
            nom.gloss,
        ));
        return Ok(());
    }
    if case == CaseTag::Vocative {
        return Err(MorphError::IncompatibleFeatures(
            "vocative case is not supported on participial_noun".to_string(),
        ));
    }

    if nom.form == "\u{0B85}\u{0BB5}\u{0BC8}" {
        if case == CaseTag::Dative {
            append_avai_arru_oblique(nom, false, pieces, rules, joins);
            pieces.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
                "\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
                "dative",
            ));
            return Ok(());
        }
        if case == CaseTag::Genitive {
            append_avai_arru_oblique(nom, true, pieces, rules, joins);
            pieces.push(PieceSpec::new(
                MorphemeSlot::Chariyai,
                "\u{0B87}\u{0BA9}\u{0BCD}",
                "\u{0B87}\u{0BA9}\u{0BCD}",
                "chariyai_in",
            ));
            rules.push("nannool_244_chariyai_in".to_string());
            *joins += 1;
            pieces.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B89}\u{0B9F}\u{0BC8}\u{0BAF}",
                "\u{0B89}\u{0B9F}\u{0BC8}\u{0BAF}",
                "genitive",
            ));
            return Ok(());
        }
        append_avai_arru_oblique(nom, true, pieces, rules, joins);
    } else {
        let raw_nom = if nom.oblique_stem != nom.form {
            rules.push("nannool_164_mutriyalugaram_elision".to_string());
            *joins += 1;
            nom.oblique_stem
        } else {
            nom.form
        };
        pieces.push(PieceSpec::new(
            MorphemeSlot::Nominalizer,
            nom.form,
            raw_nom,
            nom.gloss,
        ));
    }

    let (case_surf, case_gloss) = match case {
        CaseTag::Accusative => ("\u{0B90}", "accusative"),
        CaseTag::Instrumental => ("\u{0B86}\u{0BB2}\u{0BCD}", "instrumental"),
        CaseTag::Sociative => ("\u{0B93}\u{0B9F}\u{0BC1}", "sociative"),
        CaseTag::Dative => ("\u{0B89}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}", "dative"),
        CaseTag::Genitive => ("\u{0B89}\u{0B9F}\u{0BC8}\u{0BAF}", "genitive"),
        CaseTag::Locative => ("\u{0B87}\u{0BB2}\u{0BCD}", "locative"),
        CaseTag::Ablative => {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Case,
                "\u{0B87}\u{0BB2}\u{0BCD}",
                "\u{0B87}\u{0BB2}\u{0BCD}",
                "locative",
            ));
            pieces.push(PieceSpec::new(
                MorphemeSlot::Postposition,
                "\u{0B87}\u{0BB0}\u{0BC1}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}",
                "\u{0B87}\u{0BB0}\u{0BC1}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}",
                "from",
            ));
            return Ok(());
        }
        CaseTag::Nominative | CaseTag::Vocative => unreachable!(),
    };
    pieces.push(PieceSpec::new(
        MorphemeSlot::Case,
        case_surf,
        case_surf,
        case_gloss,
    ));
    Ok(())
}

fn append_nominalizer_and_declension(
    nom: &NomHeadInfo,
    explicit_case: Option<CaseTag>,
    postpositions: &[String],
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    let case = explicit_case.unwrap_or(CaseTag::Nominative);
    if postpositions.len() > 1 {
        return Err(MorphError::IncompatibleFeatures(
            "multiple stacked postpositions are not supported on participial_noun".to_string(),
        ));
    }

    let Some(pp) = postpositions.first() else {
        return append_nominalizer_case_only(nom, case, pieces, rules, joins);
    };

    let (_pp_row, pp_gloss, governs) = validate_postposition_government(pp, case, false)?;
    let vowel_follows = is_independent_uyir(Letters::new(pp).next().unwrap_or(""));

    if governs == "oblique" {
        if case != CaseTag::Nominative {
            return Err(MorphError::IncompatibleFeatures(format!(
                "oblique postposition {pp} on participial_noun does not combine with explicit case {:?}",
                case
            )));
        }
        if nom.form == "\u{0B85}\u{0BA4}\u{0BC1}" {
            if !vowel_follows {
                return Err(MorphError::IncompatibleFeatures(format!(
                    "consonant oblique postposition {pp} is unsupported on {}",
                    nom.form
                )));
            }
            pieces.push(PieceSpec::new(
                MorphemeSlot::Nominalizer,
                nom.form,
                nom.oblique_stem,
                nom.gloss,
            ));
            rules.push("nannool_164_mutriyalugaram_elision".to_string());
            *joins += 1;
            pieces.push(PieceSpec::new(MorphemeSlot::Postposition, pp, pp, pp_gloss));
            return Ok(());
        }
        if nom.form == "\u{0B85}\u{0BB5}\u{0BC8}" {
            append_avai_arru_oblique(nom, vowel_follows, pieces, rules, joins);
            pieces.push(PieceSpec::new(MorphemeSlot::Postposition, pp, pp, pp_gloss));
            return Ok(());
        }
        pieces.push(PieceSpec::new(
            MorphemeSlot::Nominalizer,
            nom.form,
            nom.oblique_stem,
            nom.gloss,
        ));
        pieces.push(PieceSpec::new(MorphemeSlot::Postposition, pp, pp, pp_gloss));
        return Ok(());
    }

    if case == CaseTag::Nominative {
        if vowel_follows
            && matches!(
                nom.form,
                "\u{0B85}\u{0BA4}\u{0BC1}" | "\u{0B85}\u{0BB5}\u{0BC8}"
            )
        {
            return Err(MorphError::IncompatibleFeatures(format!(
                "vowel-initial nominative postposition {pp} is unsupported on {}",
                nom.form
            )));
        }
        pieces.push(PieceSpec::new(
            MorphemeSlot::Nominalizer,
            nom.form,
            nom.form,
            nom.gloss,
        ));
        attach_postposition_pieces(pp, &pp_gloss, false, pieces, rules, joins)?;
        return Ok(());
    }

    append_nominalizer_case_only(nom, case, pieces, rules, joins)?;
    attach_postposition_pieces(
        pp,
        &pp_gloss,
        matches!(case, CaseTag::Accusative | CaseTag::Dative),
        pieces,
        rules,
        joins,
    )
}

fn append_defective_pieces(
    lemma: &str,
    f: &GrammaticalFeatures,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<CliticHost, MorphError> {
    for row in tables::defective_verbs(lemma) {
        let surface = row.text("surface").unwrap_or("");
        let req_pol = row.text("polarity");
        let pol_ok = matches!(
            (f.polarity, req_pol),
            (Some(Polarity::Negative), Some("negative"))
                | (Some(Polarity::Affirmative), Some("affirmative"))
                | (None, _)
        );
        if !pol_ok {
            continue;
        }
        let table_mood = row.text("mood");
        if let Some(req_mood) = f.mood {
            let mood_str = match req_mood {
                MoodTag::Modal => "modal",
                MoodTag::Finite => "finite",
                MoodTag::Peyarecham => "peyarecham",
                MoodTag::Vinaiyecham => "vinaiyecham",
                MoodTag::Conditional => "conditional",
                MoodTag::NegativeConditional => "negative_conditional",
                MoodTag::Imperative => "imperative",
                MoodTag::Optative => "optative",
                MoodTag::Infinitive => "infinitive",
                MoodTag::VerbalNoun => "verbal_noun",
                MoodTag::ParticipialNoun => "participial_noun",
            };
            if table_mood != Some(mood_str) {
                continue;
            }
        }
        if let Some(req_tense) = f.tense {
            let tense_str = match req_tense {
                TenseTag::Past => "past",
                TenseTag::Present => "present",
                TenseTag::Future => "future",
            };
            if row.text("tense") != Some(tense_str) {
                continue;
            }
        }
        if let Some(req_png) = f.png {
            if row.text("png") != Some(png_gloss_str(req_png)) {
                continue;
            }
        }

        let host = if matches!(table_mood, Some("peyarecham" | "vinaiyecham")) {
            CliticHost::VerbNonfinite
        } else {
            CliticHost::VerbFinite
        };

        match (lemma, surface) {
            ("\u{0B89}\u{0BB3}\u{0BCD}", "\u{0B89}\u{0BB3}\u{0BCD}\u{0BB3}\u{0BA4}\u{0BC1}") => {
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Pakuti,
                    lemma,
                    lemma,
                    "root_defective",
                ));
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Sandhi,
                    "\u{0BB3}\u{0BCD}",
                    "\u{0BB3}\u{0BCD}",
                    "thanikkuril_otru",
                ));
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Vikuti,
                    "\u{0B85}\u{0BA4}\u{0BC1}",
                    "\u{0B85}\u{0BA4}\u{0BC1}",
                    "third_sg_neut",
                ));
                rules.push("nannool_205_thanikkuril_otru".to_string());
                rules.push("nannool_204_udalmel_uyir".to_string());
                *joins += 1;
                return Ok(host);
            }
            ("\u{0B89}\u{0BB3}\u{0BCD}", "\u{0B89}\u{0BB3}\u{0BCD}\u{0BB3}\u{0BA9}") => {
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Pakuti,
                    lemma,
                    lemma,
                    "root_defective",
                ));
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Sandhi,
                    "\u{0BB3}\u{0BCD}",
                    "\u{0BB3}\u{0BCD}",
                    "thanikkuril_otru",
                ));
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Vikuti,
                    "\u{0B85}\u{0BA9}",
                    "\u{0B85}\u{0BA9}",
                    "third_pl_neut",
                ));
                rules.push("nannool_205_thanikkuril_otru".to_string());
                rules.push("nannool_204_udalmel_uyir".to_string());
                *joins += 1;
                return Ok(host);
            }
            ("\u{0B89}\u{0BB3}\u{0BCD}", "\u{0B89}\u{0BB3}\u{0BCD}\u{0BB3}") => {
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Pakuti,
                    lemma,
                    lemma,
                    "root_defective",
                ));
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Sandhi,
                    "\u{0BB3}\u{0BCD}",
                    "\u{0BB3}\u{0BCD}",
                    "thanikkuril_otru",
                ));
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Vikuti,
                    "\u{0B85}",
                    "\u{0B85}",
                    "peyarecham",
                ));
                rules.push("nannool_205_thanikkuril_otru".to_string());
                rules.push("nannool_204_udalmel_uyir".to_string());
                *joins += 1;
                return Ok(host);
            }
            (
                "\u{0B87}\u{0BB2}\u{0BCD}" | "\u{0B85}\u{0BB2}\u{0BCD}",
                "\u{0B87}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BC8}"
                | "\u{0B87}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BBE}\u{0BA4}"
                | "\u{0B87}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BBE}\u{0BAE}\u{0BB2}\u{0BCD}"
                | "\u{0B87}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BBE}\u{0BA4}\u{0BC1}"
                | "\u{0B85}\u{0BB2}\u{0BCD}\u{0BB2}"
                | "\u{0B85}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BA4}\u{0BC1}"
                | "\u{0B85}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BBE}\u{0BAE}\u{0BB2}\u{0BCD}",
            ) => {
                let (suf, gloss) = match surface {
                    "\u{0B87}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BC8}" => {
                        ("\u{0B90}", "defective_negative")
                    }
                    "\u{0B87}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BBE}\u{0BA4}" => {
                        ("\u{0B86}\u{0BA4}", "neg_peyarecham")
                    }
                    "\u{0B87}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BBE}\u{0BAE}\u{0BB2}\u{0BCD}"
                    | "\u{0B85}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BBE}\u{0BAE}\u{0BB2}\u{0BCD}" => {
                        ("\u{0B86}\u{0BAE}\u{0BB2}\u{0BCD}", "neg_avp")
                    }
                    "\u{0B87}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BBE}\u{0BA4}\u{0BC1}" => {
                        ("\u{0B86}\u{0BA4}\u{0BC1}", "neg_avp")
                    }
                    "\u{0B85}\u{0BB2}\u{0BCD}\u{0BB2}" => ("\u{0B85}", "defective_negative"),
                    "\u{0B85}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BA4}\u{0BC1}" => {
                        ("\u{0B85}\u{0BA4}\u{0BC1}", "third_sg_neut")
                    }
                    _ => unreachable!(),
                };
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Pakuti,
                    lemma,
                    lemma,
                    "root_defective",
                ));
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Sandhi,
                    "\u{0BB2}\u{0BCD}",
                    "\u{0BB2}\u{0BCD}",
                    "thanikkuril_otru",
                ));
                pieces.push(PieceSpec::new(MorphemeSlot::Vikuti, suf, suf, gloss));
                rules.push("nannool_205_thanikkuril_otru".to_string());
                rules.push("nannool_204_udalmel_uyir".to_string());
                *joins += 1;
                return Ok(host);
            }
            (
                "\u{0BB5}\u{0BC7}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BC1}",
                "\u{0BB5}\u{0BC7}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BC1}\u{0BAE}\u{0BCD}",
            ) => {
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Pakuti,
                    lemma,
                    "\u{0BB5}\u{0BC7}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BCD}",
                    "root_defective",
                ));
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Vikuti,
                    "\u{0B89}\u{0BAE}\u{0BCD}",
                    "\u{0B89}\u{0BAE}\u{0BCD}",
                    "modal",
                ));
                rules.push("nannool_164_kurriyalugaram_elision".to_string());
                *joins += 1;
                return Ok(host);
            }
            (
                "\u{0BB5}\u{0BC7}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BC1}",
                "\u{0BB5}\u{0BC7}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BBE}\u{0BAE}\u{0BCD}",
            ) => {
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Pakuti,
                    lemma,
                    "\u{0BB5}\u{0BC7}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BCD}",
                    "root_defective",
                ));
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Vikuti,
                    "\u{0B86}\u{0BAE}\u{0BCD}",
                    "\u{0B86}\u{0BAE}\u{0BCD}",
                    "defective_negative",
                ));
                rules.push("nannool_164_kurriyalugaram_elision".to_string());
                *joins += 1;
                return Ok(host);
            }
            (
                "\u{0BB5}\u{0BC7}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BC1}",
                "\u{0BB5}\u{0BC7}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BBF}\u{0BAF}",
            ) => {
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Pakuti,
                    lemma,
                    "\u{0BB5}\u{0BC7}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BCD}",
                    "root_defective",
                ));
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Idainilai,
                    "\u{0B87}",
                    "\u{0B87}",
                    "past",
                ));
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Sandhi,
                    "\u{0BAF}\u{0BCD}",
                    "\u{0BAF}\u{0BCD}",
                    "udambadumei_y",
                ));
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Vikuti,
                    "\u{0B85}",
                    "\u{0B85}",
                    "peyarecham",
                ));
                rules.push("nannool_164_kurriyalugaram_elision".to_string());
                rules.push("nannool_162_udambadumei_y".to_string());
                *joins += 2;
                return Ok(host);
            }
            (
                "\u{0BAE}\u{0BBE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}",
                "\u{0BAE}\u{0BBE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BBE}\u{0BA4}\u{0BC1}",
            ) => {
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Pakuti,
                    lemma,
                    "\u{0BAE}\u{0BBE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BCD}",
                    "root_defective",
                ));
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Idainilai,
                    "\u{0B86}",
                    "\u{0B86}",
                    "negative",
                ));
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Vikuti,
                    "\u{0BA4}\u{0BC1}",
                    "\u{0BA4}\u{0BC1}",
                    "third_sg_neut",
                ));
                rules.push("nannool_164_kurriyalugaram_elision".to_string());
                *joins += 1;
                return Ok(host);
            }
            _ if !surface.is_empty() => {
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Pakuti,
                    lemma,
                    surface,
                    "root_defective",
                ));
                return Ok(host);
            }
            _ => {}
        }
    }

    Err(MorphError::IncompatibleFeatures(format!(
        "unsupported defective features for {lemma}"
    )))
}

fn append_auxiliary_chain_pieces(
    lemma: &str,
    resolved: &ResolvedVerb,
    f: &GrammaticalFeatures,
    idx: &VerbIndex,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    let mut resolved_auxes: Vec<&AuxEntry> = Vec::with_capacity(f.auxiliaries.len());
    for aux_name in &f.auxiliaries {
        let entry = idx
            .auxiliaries
            .iter()
            .find(|a| a.lemma == *aux_name)
            .ok_or_else(|| {
                MorphError::IncompatibleFeatures(format!("unknown auxiliary verb {aux_name}"))
            })?;
        resolved_auxes.push(entry);
    }

    if resolved_auxes.len() == 2 {
        let next = resolved_auxes[1];
        if !resolved_auxes[0]
            .allowed_following
            .iter()
            .any(|id| *id == next.id || *id == next.lemma)
        {
            return Err(MorphError::IncompatibleFeatures(format!(
                "auxiliary {} cannot precede {}",
                resolved_auxes[0].lemma, next.lemma
            )));
        }
    }

    let comp0 = resolved_auxes[0].complement;
    append_complement_pieces(lemma, resolved, comp0, idx, pieces, rules, joins)?;

    if resolved_auxes.len() == 2 {
        let aux0 = resolved_auxes[0];
        let comp1 = resolved_auxes[1].complement;
        let aux0_resolved = resolve_aux_as_verb(aux0, idx);
        append_aux_connector_if_needed(aux0, pieces, rules, joins)?;
        append_auxiliary_stem_for_complement(aux0, &aux0_resolved, comp1, pieces, rules, joins)?;
    }

    let last_aux = resolved_auxes[resolved_auxes.len() - 1];
    append_aux_connector_if_needed(last_aux, pieces, rules, joins)?;
    let last_resolved = resolve_aux_as_verb(last_aux, idx);

    let last_tense = f.tense.ok_or_else(|| {
        MorphError::IncompatibleFeatures("auxiliary_chain requires tense".to_string())
    })?;
    let last_png = f.png.ok_or_else(|| {
        MorphError::IncompatibleFeatures("auxiliary_chain requires png".to_string())
    })?;

    let mut aux_pieces = Vec::new();
    append_finite_stem_and_png(
        last_aux.lemma,
        &last_resolved,
        last_tense,
        last_png,
        idx,
        &mut aux_pieces,
        rules,
        joins,
    )?;
    if let Some(first) = aux_pieces.first_mut() {
        first.slot = MorphemeSlot::Auxiliary;
        first.gloss = format!("aux_{}", last_aux.aspect_or_voice);
    }
    pieces.extend(aux_pieces);
    Ok(())
}

fn append_aux_connector_if_needed(
    aux: &AuxEntry,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    let first_u = Letters::new(aux.lemma).next().unwrap_or("");
    if aux.complement == ComplementKind::Infinitive {
        if let Ok(parts) = split_uyirmei(first_u) {
            if is_vallinam_mei(&parts.mei) {
                pieces.push(PieceSpec::new(
                    MorphemeSlot::Sandhi,
                    &parts.mei,
                    &parts.mei,
                    "valimigal",
                ));
                rules.push("nannool_165_valimigal".to_string());
                *joins += 1;
            }
        } else if is_independent_uyir(first_u) {
            pieces.push(PieceSpec::new(
                MorphemeSlot::Sandhi,
                "\u{0BB5}\u{0BCD}",
                "\u{0BB5}\u{0BCD}",
                "udambadumei_v",
            ));
            rules.push("nannool_162_udambadumei_v".to_string());
            *joins += 1;
        }
        return Ok(());
    }

    // `ComplementKind::Vinaiyecham` (AvP boundary sandhi)
    let current_surface = reconstruct_surface(pieces)?;
    if is_independent_uyir(first_u) {
        if !elide_trailing_u_on_last_piece(&current_surface, pieces, rules, joins)? {
            let last_u = Letters::new(&current_surface).last().unwrap_or("");
            if is_mei(last_u) {
                if is_thanikkuril_otru(&current_surface) {
                    pieces.push(PieceSpec::new(
                        MorphemeSlot::Sandhi,
                        last_u,
                        last_u,
                        "thanikkuril_otru",
                    ));
                    rules.push("nannool_205_thanikkuril_otru".to_string());
                    *joins += 1;
                }
            } else if let Some((g_mei, g_gloss, g_rule)) = glide_for_vowel_unit(last_u) {
                pieces.push(PieceSpec::new(MorphemeSlot::Sandhi, g_mei, g_mei, g_gloss));
                rules.push(g_rule.to_string());
                *joins += 1;
            }
        }
        return Ok(());
    }

    if let Ok(parts) = split_uyirmei(first_u) {
        if is_vallinam_mei(&parts.mei) {
            let ctx = PunarchiContext {
                relation: GrammaticalRelation::Alvazhi,
                subtype: Some(ContextSubtype::Vinaiyecham),
                ..Default::default()
            };
            if let Ok(joined) = punarchi_join(&current_surface, aux.lemma, &ctx, PUNARCHI_PROFILE) {
                for step in &joined.steps {
                    if step.rule_id.contains("valimigal") {
                        pieces.push(PieceSpec::new(
                            MorphemeSlot::Sandhi,
                            &parts.mei,
                            &parts.mei,
                            "valimigal",
                        ));
                        rules.push(step.rule_id.clone());
                        *joins += 1;
                        break;
                    }
                }
            }
        }
    }
    Ok(())
}

fn append_complement_pieces(
    lemma: &str,
    resolved: &ResolvedVerb,
    comp: ComplementKind,
    idx: &VerbIndex,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    match comp {
        ComplementKind::Vinaiyecham => {
            append_avp_pieces(lemma, resolved, idx, pieces, rules, joins)
        }
        ComplementKind::Infinitive => {
            append_infinitive_pieces(lemma, resolved, idx, pieces, rules, joins)
        }
    }
}

fn resolve_aux_as_verb(aux: &AuxEntry, idx: &VerbIndex) -> ResolvedVerb {
    ResolvedVerb {
        info: aux.sub_class.and_then(class_from_subclass),
        source: Some(StemSource::CuratedVerbTable),
        paradigm: aux.sub_class.and_then(|s| find_paradigm(idx, s).copied()),
        irregular: aux.irregular.clone(),
    }
}

fn append_auxiliary_stem_for_complement(
    aux: &AuxEntry,
    aux_resolved: &ResolvedVerb,
    comp: ComplementKind,
    pieces: &mut Vec<PieceSpec>,
    rules: &mut Vec<String>,
    joins: &mut usize,
) -> Result<(), MorphError> {
    let mut sub_pieces = Vec::new();
    append_complement_pieces(
        aux.lemma,
        aux_resolved,
        comp,
        verb_index(),
        &mut sub_pieces,
        rules,
        joins,
    )?;
    if let Some(first) = sub_pieces.first_mut() {
        first.slot = MorphemeSlot::Auxiliary;
        first.gloss = format!("aux_{}", aux.aspect_or_voice);
    }
    pieces.extend(sub_pieces);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noun_req(lemma: &str, number: NumberTag, case: CaseTag) -> GenerateRequest {
        GenerateRequest {
            lemma: lemma.to_string(),
            pos: PosTag::Noun,
            verb_class: None,
            features: GrammaticalFeatures {
                number: Some(number),
                case: Some(case),
                ..Default::default()
            },
            profile: MorphProfile::SenthamizhV1,
        }
    }

    fn verb_req(
        lemma: &str,
        verb_class: Option<VerbSubClass>,
        tense: TenseTag,
        png: PngTag,
    ) -> GenerateRequest {
        GenerateRequest {
            lemma: lemma.to_string(),
            pos: PosTag::Verb,
            verb_class,
            features: GrammaticalFeatures {
                construction: Some(VerbalConstruction::SimpleFinite),
                tense: Some(tense),
                polarity: Some(Polarity::Affirmative),
                mood: Some(MoodTag::Finite),
                png: Some(png),
                ..Default::default()
            },
            profile: MorphProfile::SenthamizhV1,
        }
    }

    #[test]
    fn dual_paradigm_curated_verb_requires_disambiguation_and_rejects_incompatible_class() {
        let amb = verb_req(
            "\u{0BA4}\u{0BC0}\u{0BB0}\u{0BCD}",
            None,
            TenseTag::Past,
            PngTag::ThirdSgMasc,
        );
        assert!(matches!(
            morph_generate(&amb, None),
            Err(MorphError::IncompatibleFeatures(_))
        ));

        let c2 = verb_req(
            "\u{0BA4}\u{0BC0}\u{0BB0}\u{0BCD}",
            Some(VerbSubClass::Class2),
            TenseTag::Past,
            PngTag::ThirdSgMasc,
        );
        let res2 = morph_generate(&c2, None).expect("explicit class2 resolves");
        assert_eq!(
            res2.surface,
            "\u{0BA4}\u{0BC0}\u{0BB0}\u{0BCD}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BBE}\u{0BA9}\u{0BCD}"
        );
        assert_eq!(res2.verb_class_source, Some(StemSource::CuratedVerbTable));

        let bad = verb_req(
            "\u{0BA4}\u{0BC0}\u{0BB0}\u{0BCD}",
            Some(VerbSubClass::Class3),
            TenseTag::Past,
            PngTag::ThirdSgMasc,
        );
        assert!(matches!(
            morph_generate(&bad, None),
            Err(MorphError::IncompatibleFeatures(_))
        ));
    }

    #[test]
    fn unlisted_verb_explicit_class_uses_rule_inferred_and_checks_phonology() {
        let ok_req = verb_req(
            "\u{0BA4}\u{0BAF}\u{0BBE}\u{0BB0}\u{0BBF}",
            Some(VerbSubClass::Class6),
            TenseTag::Past,
            PngTag::ThirdSgMasc,
        );
        let res = morph_generate(&ok_req, None).expect("rule-inferred explicit class6");
        assert_eq!(res.verb_class_source, Some(StemSource::RuleInferred));

        let bad_phon = verb_req(
            "\u{0BA4}\u{0BAF}\u{0BBE}\u{0BB0}\u{0BBF}",
            Some(VerbSubClass::Class3),
            TenseTag::Past,
            PngTag::ThirdSgMasc,
        );
        assert!(matches!(
            morph_generate(&bad_phon, None),
            Err(MorphError::IncompatibleFeatures(_))
        ));
    }

    #[test]
    fn dative_and_inanimate_locative_ablative_policies_hold() {
        let sg_strong = morph_generate(
            &noun_req(
                "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}",
                NumberTag::Singular,
                CaseTag::Dative,
            ),
            None,
        )
        .expect("maram sg dat");
        assert_eq!(
            sg_strong.surface,
            "\u{0BAE}\u{0BB0}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BBF}\u{0BB1}\u{0BCD}\u{0B95}\u{0BC1}"
        );
        assert_eq!(
            sg_strong.alternatives,
            vec![
                "\u{0BAE}\u{0BB0}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BC1}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}"
            ]
        );

        let pl_dat = morph_generate(
            &noun_req(
                "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}",
                NumberTag::Plural,
                CaseTag::Dative,
            ),
            None,
        )
        .expect("maram pl dat");
        assert_eq!(pl_dat.surface, "\u{0BAE}\u{0BB0}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BC1}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}");
        assert_eq!(pl_dat.alternatives, vec!["\u{0BAE}\u{0BB0}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BBF}\u{0BB1}\u{0BCD}\u{0B95}\u{0BC1}"]);

        let abl = morph_generate(
            &noun_req(
                "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}",
                NumberTag::Singular,
                CaseTag::Ablative,
            ),
            None,
        )
        .expect("maram sg abl");
        assert_eq!(abl.surface, "\u{0BAE}\u{0BB0}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BBF}\u{0BB2}\u{0BBF}\u{0BB0}\u{0BC1}\u{0BA8}\u{0BCD}\u{0BA4}\u{0BC1}");
        assert!(abl.alternatives.is_empty());
    }

    #[test]
    fn nominal_rejects_irrelevant_verb_class_fields() {
        let mut bad_noun_vc = noun_req(
            "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}",
            NumberTag::Singular,
            CaseTag::Nominative,
        );
        bad_noun_vc.features.verb_class = Some(VerbClassInfo {
            graul_class: 6,
            sub_class: Some(VerbSubClass::Class6),
            madras_class: Some(11),
            irregular: false,
        });
        assert!(matches!(
            morph_generate(&bad_noun_vc, None),
            Err(MorphError::IncompatibleFeatures(_))
        ));

        let mut bad_pron_src = GenerateRequest {
            lemma: "\u{0B85}\u{0BA4}\u{0BC1}".to_string(),
            pos: PosTag::Pronoun,
            verb_class: None,
            features: GrammaticalFeatures {
                number: Some(NumberTag::Singular),
                case: Some(CaseTag::Nominative),
                verb_class_source: Some(StemSource::CuratedVerbTable),
                ..Default::default()
            },
            profile: MorphProfile::SenthamizhV1,
        };
        assert!(matches!(
            morph_generate(&bad_pron_src, None),
            Err(MorphError::IncompatibleFeatures(_))
        ));

        bad_pron_src.features.verb_class_source = None;
        bad_pron_src.features.verb_class = Some(VerbClassInfo {
            graul_class: 1,
            sub_class: Some(VerbSubClass::Class1a),
            madras_class: Some(1),
            irregular: false,
        });
        assert!(matches!(
            morph_generate(&bad_pron_src, None),
            Err(MorphError::IncompatibleFeatures(_))
        ));
    }

    #[test]
    fn participial_noun_validates_number_and_postposition_government() {
        let mut req = GenerateRequest {
            lemma: "\u{0BAA}\u{0B9F}\u{0BBF}".to_string(),
            pos: PosTag::Verb,
            verb_class: None,
            features: GrammaticalFeatures {
                construction: Some(VerbalConstruction::ParticipialNoun),
                tense: Some(TenseTag::Past),
                nominalizer: Some("\u{0B85}\u{0BB5}\u{0BC8}".to_string()),
                number: Some(NumberTag::Singular),
                ..Default::default()
            },
            profile: MorphProfile::SenthamizhV1,
        };
        assert!(matches!(
            morph_generate(&req, None),
            Err(MorphError::IncompatibleFeatures(_))
        ));

        req.features.nominalizer = Some("\u{0B85}\u{0BA4}\u{0BC1}".to_string());
        req.features.number = Some(NumberTag::Plural);
        assert!(matches!(
            morph_generate(&req, None),
            Err(MorphError::IncompatibleFeatures(_))
        ));

        // Consonant oblique postposition (`மேல்`) on `அது` is rejected cleanly.
        req.features.number = Some(NumberTag::Singular);
        req.features.postpositions = vec!["\u{0BAE}\u{0BC7}\u{0BB2}\u{0BCD}".to_string()];
        assert!(matches!(
            morph_generate(&req, None),
            Err(MorphError::IncompatibleFeatures(_))
        ));

        // Unknown postposition and case-government mismatch rejected.
        req.features.nominalizer = Some("\u{0B85}\u{0BB5}\u{0BB0}\u{0BCD}".to_string());
        req.features.postpositions = vec!["\u{0B87}\u{0BB2}\u{0BCD}\u{0BB2}\u{0BBE}".to_string()];
        assert!(matches!(
            morph_generate(&req, None),
            Err(MorphError::IncompatibleFeatures(_))
        ));

        req.features.postpositions = vec!["\u{0BAA}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BBF}".to_string()]; // governs accusative
        req.features.case = Some(CaseTag::Dative);
        assert!(matches!(
            morph_generate(&req, None),
            Err(MorphError::IncompatibleFeatures(_))
        ));
    }

    #[cfg(feature = "analyze")]
    #[test]
    fn roundtrip_fixes_validate_independently_against_analyzer() {
        let opts = crate::types::AnalyzeOptions::default();

        // Future personal participial nouns across Class 2-4 + irregulars + Class 5b/5c/6
        let part_cases = [
            (
                "\u{0B85}\u{0BB1}\u{0BBF}",
                Some(VerbSubClass::Class2),
                TenseTag::Future,
                "\u{0B85}\u{0BB5}\u{0BB0}\u{0BCD}",
                "\u{0B85}\u{0BB1}\u{0BBF}\u{0BAA}\u{0BB5}\u{0BB0}\u{0BCD}",
            ),
            (
                "\u{0B8E}\u{0BB4}\u{0BC1}\u{0BA4}\u{0BC1}",
                Some(VerbSubClass::Class3),
                TenseTag::Future,
                "\u{0B85}\u{0BB5}\u{0BB0}\u{0BCD}",
                "\u{0B8E}\u{0BB4}\u{0BC1}\u{0BA4}\u{0BC1}\u{0BAA}\u{0BB5}\u{0BB0}\u{0BCD}",
            ),
            (
                "\u{0BB5}\u{0BBF}\u{0B9F}\u{0BC1}",
                Some(VerbSubClass::Class4),
                TenseTag::Future,
                "\u{0B85}\u{0BB5}\u{0BB0}\u{0BCD}",
                "\u{0BB5}\u{0BBF}\u{0B9F}\u{0BC1}\u{0BAA}\u{0BB5}\u{0BB0}\u{0BCD}",
            ),
            (
                "\u{0BB5}\u{0BBE}",
                None,
                TenseTag::Future,
                "\u{0B85}\u{0BB5}\u{0BB0}\u{0BCD}",
                "\u{0BB5}\u{0BB0}\u{0BC1}\u{0BAA}\u{0BB5}\u{0BB0}\u{0BCD}",
            ),
            (
                "\u{0BA8}\u{0BBF}\u{0BB2}\u{0BCD}",
                None,
                TenseTag::Future,
                "\u{0B85}\u{0BB5}\u{0BB0}\u{0BCD}",
                "\u{0BA8}\u{0BBF}\u{0BB1}\u{0BCD}\u{0BAA}\u{0BB5}\u{0BB0}\u{0BCD}",
            ),
        ];
        for (lemma, vc, tense, nom, expected) in part_cases {
            let req = GenerateRequest {
                lemma: lemma.to_string(),
                pos: PosTag::Verb,
                verb_class: vc,
                features: GrammaticalFeatures {
                    construction: Some(VerbalConstruction::ParticipialNoun),
                    tense: Some(tense),
                    nominalizer: Some(nom.to_string()),
                    ..Default::default()
                },
                profile: MorphProfile::SenthamizhV1,
            };
            let gen = morph_generate(&req, None).expect(expected);
            assert_eq!(gen.surface, expected);
            let ana = crate::morph_analyze(&gen.surface, &opts, None).expect("analyze");
            assert!(
                ana.analyses.iter().any(|a| a.lemma == lemma
                    && a.features.construction == Some(VerbalConstruction::ParticipialNoun)
                    && a.features.tense == Some(tense)
                    && a.features.nominalizer.as_deref() == Some(nom)),
                "analyzer missed {expected}: {:?}",
                ana.analyses
            );
        }

        // Direct verb surface + analyzer checks: irregulars, 5b/5c, defectives, aux chains
        let verb_checks: &[(&str, GrammaticalFeatures, &str)] = &[
            (
                "\u{0BB5}\u{0BBE}",
                GrammaticalFeatures {
                    construction: Some(VerbalConstruction::Imperative),
                    polarity: Some(Polarity::Affirmative),
                    png: Some(PngTag::SecondPl),
                    ..Default::default()
                },
                "\u{0BB5}\u{0BBE}\u{0BB0}\u{0BC1}\u{0B99}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}",
            ),
            (
                "\u{0BB5}\u{0BBE}",
                GrammaticalFeatures {
                    construction: Some(VerbalConstruction::Optative),
                    polarity: Some(Polarity::Affirmative),
                    ..Default::default()
                },
                "\u{0BB5}\u{0BB0}\u{0BC1}\u{0B95}",
            ),
            (
                "\u{0B95}\u{0BB2}\u{0BCD}",
                GrammaticalFeatures {
                    construction: Some(VerbalConstruction::Optative),
                    polarity: Some(Polarity::Affirmative),
                    ..Default::default()
                },
                "\u{0B95}\u{0BB1}\u{0BCD}\u{0B95}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BC1}\u{0BAE}\u{0BCD}",
            ),
            (
                "\u{0B95}\u{0BC7}\u{0BB3}\u{0BCD}",
                GrammaticalFeatures {
                    construction: Some(VerbalConstruction::SimpleFinite),
                    tense: Some(TenseTag::Future),
                    polarity: Some(Polarity::Affirmative),
                    png: Some(PngTag::ThirdSgNeut),
                    ..Default::default()
                },
                "\u{0B95}\u{0BC7}\u{0B9F}\u{0BCD}\u{0B95}\u{0BC1}\u{0BAE}\u{0BCD}",
            ),
            (
                "\u{0BAA}\u{0B9F}\u{0BBF}",
                GrammaticalFeatures {
                    construction: Some(VerbalConstruction::PeriphrasticNegativeMaattu),
                    tense: Some(TenseTag::Future),
                    polarity: Some(Polarity::Negative),
                    png: Some(PngTag::ThirdSgNeut),
                    ..Default::default()
                },
                "\u{0BAA}\u{0B9F}\u{0BBF}\u{0B95}\u{0BCD}\u{0B95}\u{0BAE}\u{0BBE}\u{0B9F}\u{0BCD}\u{0B9F}\u{0BBE}\u{0BA4}\u{0BC1}",
            ),
            (
                "\u{0BAA}\u{0B9F}\u{0BBF}",
                GrammaticalFeatures {
                    construction: Some(VerbalConstruction::AuxiliaryChain),
                    tense: Some(TenseTag::Present),
                    polarity: Some(Polarity::Affirmative),
                    png: Some(PngTag::ThirdSgMasc),
                    auxiliaries: vec![
                        "\u{0B95}\u{0BCA}\u{0BB3}\u{0BCD}".to_string(),
                        "\u{0B87}\u{0BB0}\u{0BC1}".to_string(),
                    ],
                    ..Default::default()
                },
                "\u{0BAA}\u{0B9F}\u{0BBF}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BC1}\u{0B95}\u{0BCD}\u{0B95}\u{0BCA}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BBF}\u{0BB0}\u{0BC1}\u{0B95}\u{0BCD}\u{0B95}\u{0BBF}\u{0BB1}\u{0BBE}\u{0BA9}\u{0BCD}",
            ),
            (
                "\u{0B8E}\u{0BB4}\u{0BC1}\u{0BA4}\u{0BC1}",
                GrammaticalFeatures {
                    construction: Some(VerbalConstruction::AuxiliaryChain),
                    tense: Some(TenseTag::Present),
                    polarity: Some(Polarity::Affirmative),
                    png: Some(PngTag::ThirdSgMasc),
                    auxiliaries: vec!["\u{0B87}\u{0BB0}\u{0BC1}".to_string()],
                    ..Default::default()
                },
                "\u{0B8E}\u{0BB4}\u{0BC1}\u{0BA4}\u{0BBF}\u{0BAF}\u{0BBF}\u{0BB0}\u{0BC1}\u{0B95}\u{0BCD}\u{0B95}\u{0BBF}\u{0BB1}\u{0BBE}\u{0BA9}\u{0BCD}",
            ),
            (
                "\u{0BB5}\u{0BC7}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BC1}",
                GrammaticalFeatures {
                    construction: Some(VerbalConstruction::Defective),
                    mood: Some(MoodTag::Peyarecham),
                    tense: Some(TenseTag::Past),
                    polarity: Some(Polarity::Affirmative),
                    ..Default::default()
                },
                "\u{0BB5}\u{0BC7}\u{0BA3}\u{0BCD}\u{0B9F}\u{0BBF}\u{0BAF}",
            ),
            (
                "\u{0B89}\u{0BB3}\u{0BCD}",
                GrammaticalFeatures {
                    construction: Some(VerbalConstruction::Defective),
                    mood: Some(MoodTag::Peyarecham),
                    polarity: Some(Polarity::Affirmative),
                    ..Default::default()
                },
                "\u{0B89}\u{0BB3}\u{0BCD}\u{0BB3}",
            ),
        ];
        for (lemma, features, expected) in verb_checks {
            let req = GenerateRequest {
                lemma: (*lemma).to_string(),
                pos: PosTag::Verb,
                verb_class: None,
                features: features.clone(),
                profile: MorphProfile::SenthamizhV1,
            };
            let gen = morph_generate(&req, None).expect(expected);
            assert_eq!(gen.surface, *expected);
            let ana = crate::morph_analyze(&gen.surface, &opts, None).expect("analyze");
            assert!(
                ana.analyses
                    .iter()
                    .any(|a| a.lemma == *lemma && a.features.construction == features.construction),
                "analyzer missed {expected}: {:?}",
                ana.analyses
            );
        }

        // Participial `அவை` oblique, demonstratives, and postposition roundtrips
        let nom_or_pp_checks = [
            (
                "\u{0BAA}\u{0B9F}\u{0BBF}",
                PosTag::Verb,
                GrammaticalFeatures {
                    construction: Some(VerbalConstruction::ParticipialNoun),
                    tense: Some(TenseTag::Past),
                    nominalizer: Some("\u{0B85}\u{0BB5}\u{0BC8}".to_string()),
                    case: Some(CaseTag::Dative),
                    ..Default::default()
                },
                "\u{0BAA}\u{0B9F}\u{0BBF}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BB5}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
            ),
            (
                "\u{0B85}\u{0BA4}\u{0BC1}",
                PosTag::Pronoun,
                GrammaticalFeatures {
                    number: Some(NumberTag::Singular),
                    case: Some(CaseTag::Dative),
                    ..Default::default()
                },
                "\u{0B85}\u{0BA4}\u{0BB1}\u{0BCD}\u{0B95}\u{0BC1}",
            ),
            (
                "\u{0B85}\u{0BB5}\u{0BC8}",
                PosTag::Pronoun,
                GrammaticalFeatures {
                    number: Some(NumberTag::Plural),
                    case: Some(CaseTag::Dative),
                    ..Default::default()
                },
                "\u{0B85}\u{0BB5}\u{0BB1}\u{0BCD}\u{0BB1}\u{0BC1}\u{0B95}\u{0BCD}\u{0B95}\u{0BC1}",
            ),
            (
                "\u{0BAE}\u{0BB0}\u{0BAE}\u{0BCD}",
                PosTag::Noun,
                GrammaticalFeatures {
                    number: Some(NumberTag::Singular),
                    postpositions: vec!["\u{0BAE}\u{0BC7}\u{0BB2}\u{0BCD}".to_string()],
                    ..Default::default()
                },
                "\u{0BAE}\u{0BB0}\u{0BA4}\u{0BCD}\u{0BA4}\u{0BC1}\u{0BAE}\u{0BC7}\u{0BB2}\u{0BCD}",
            ),
        ];
        for (lemma, pos, features, expected) in nom_or_pp_checks {
            let req = GenerateRequest {
                lemma: lemma.to_string(),
                pos,
                verb_class: None,
                features,
                profile: MorphProfile::SenthamizhV1,
            };
            let gen = morph_generate(&req, None).expect(expected);
            assert_eq!(gen.surface, expected);
            let ana = crate::morph_analyze(&gen.surface, &opts, None).expect("analyze");
            assert!(
                ana.analyses.iter().any(|a| a.lemma == lemma),
                "analyzer missed {expected}: {:?}",
                ana.analyses
            );
        }
    }
}
