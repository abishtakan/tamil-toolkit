//! Shared morphology types and deterministic candidate ordering.

use std::cmp::Ordering;
use std::fmt;

use serde::{Deserialize, Serialize};

pub const MAX_MORPH_INPUT_BYTES: usize = 256;
pub const MAX_CHART_STATES: usize = 512;
pub const MAX_INVERSE_PROPOSALS: usize = 64;
pub const MAX_PUNARCHI_JOINS: usize = 64;
pub const MAX_LEXICON_LOOKUPS: usize = 64;
pub const MAX_CLITIC_LAYERS: usize = 3;
pub const MAX_AUXILIARY_LAYERS: usize = 2;
pub const DEFAULT_COMPOUND_DEPTH: u8 = 3;
pub const HARD_MAX_COMPOUND_DEPTH: u8 = 4;
pub const DEFAULT_MAX_ANALYSES: usize = 8;
pub const HARD_MAX_ANALYSES: usize = 32;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MorphProfile {
    #[default]
    SenthamizhV1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PosTag {
    Noun,
    Verb,
    Pronoun,
    Adjective,
    Adverb,
    Numeral,
    Postposition,
    Particle,
    Conjunction,
    Interjection,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StemSource {
    LexiconVerified,
    ClosedClass,
    CuratedVerbTable,
    RuleInferred,
    Passthrough,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerbSubClass {
    Class1a,
    Class1b,
    Class1c,
    Class2,
    Class3,
    Class4,
    #[serde(rename = "class5a_nn")]
    Class5aNn,
    #[serde(rename = "class5a_n")]
    Class5aN,
    Class5b,
    Class5c,
    Class6,
    Class7,
}

impl std::str::FromStr for VerbSubClass {
    type Err = MorphError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "class1a" => Ok(Self::Class1a),
            "class1b" => Ok(Self::Class1b),
            "class1c" => Ok(Self::Class1c),
            "class2" => Ok(Self::Class2),
            "class3" => Ok(Self::Class3),
            "class4" => Ok(Self::Class4),
            "class5a_nn" => Ok(Self::Class5aNn),
            "class5a_n" => Ok(Self::Class5aN),
            "class5b" => Ok(Self::Class5b),
            "class5c" => Ok(Self::Class5c),
            "class6" => Ok(Self::Class6),
            "class7" => Ok(Self::Class7),
            _ => Err(MorphError::InvalidVerbClass(value.to_owned())),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct VerbClassInfo {
    pub graul_class: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_class: Option<VerbSubClass>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub madras_class: Option<u8>,
    #[serde(default)]
    pub irregular: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerbalConstruction {
    SimpleFinite,
    PeriphrasticNegativeVillai,
    PeriphrasticNegativeMaattu,
    NeuterNegativeAatu,
    NonFinite,
    ParticipialNoun,
    Imperative,
    Optative,
    ModalAaku,
    Defective,
    AuxiliaryChain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseTag {
    Nominative,
    Accusative,
    Instrumental,
    Sociative,
    Dative,
    Ablative,
    Genitive,
    Locative,
    Vocative,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoodTag {
    Finite,
    Infinitive,
    Vinaiyecham,
    Peyarecham,
    Conditional,
    NegativeConditional,
    Imperative,
    Optative,
    VerbalNoun,
    ParticipialNoun,
    Modal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumberTag {
    Singular,
    Plural,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TenseTag {
    Past,
    Present,
    Future,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Polarity {
    Affirmative,
    Negative,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PngTag {
    FirstSg,
    FirstPl,
    SecondSg,
    SecondPl,
    ThirdSgMasc,
    ThirdSgFem,
    #[serde(rename = "third_sg_hon")]
    ThirdSgHonorific,
    ThirdSgNeut,
    ThirdPlEpicene,
    ThirdPlNeut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MorphemeSlot {
    Pakuti,
    Vikaram,
    Oblique,
    Plural,
    Chariyai,
    Sandhi,
    Idainilai,
    Auxiliary,
    Nominalizer,
    Vikuti,
    Case,
    Postposition,
    Clitic,
}

/// Half-open byte and written-unit coordinates over the returned NFC surface.
/// Adjacent morphemes can share one fused unit. An elision has zero width.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MorphemeSegment {
    pub slot: MorphemeSlot,
    pub underlying: String,
    pub surface: String,
    pub gloss: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub start_unit: usize,
    pub end_unit: usize,
    pub fused_left: bool,
    pub fused_right: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrammaticalFeatures {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub construction: Option<VerbalConstruction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verb_class: Option<VerbClassInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verb_class_source: Option<StemSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<NumberTag>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case_number: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case: Option<CaseTag>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tense: Option<TenseTag>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub polarity: Option<Polarity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mood: Option<MoodTag>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub png: Option<PngTag>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nominalizer: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub auxiliaries: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub postpositions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clitics: Vec<String>,
}

impl GrammaticalFeatures {
    fn compare_identity(&self, other: &Self) -> Ordering {
        (
            self.construction,
            self.verb_class,
            self.number,
            self.case_number,
            self.case,
            self.tense,
            self.polarity,
            self.mood,
            self.png,
            &self.nominalizer,
            &self.auxiliaries,
            (&self.postpositions, &self.clitics),
        )
            .cmp(&(
                other.construction,
                other.verb_class,
                other.number,
                other.case_number,
                other.case,
                other.tense,
                other.polarity,
                other.mood,
                other.png,
                &other.nominalizer,
                &other.auxiliaries,
                (&other.postpositions, &other.clitics),
            ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MorphAnalysis {
    pub lemma: String,
    pub pos: PosTag,
    pub stem_source: StemSource,
    pub features: GrammaticalFeatures,
    pub segments: Vec<MorphemeSegment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub punarchi_rules: Vec<String>,
}

impl MorphAnalysis {
    /// Compare the grammatical identity, ignoring the evidence and alignment.
    pub fn compare_identity(&self, other: &Self) -> Ordering {
        (&self.lemma, self.pos)
            .cmp(&(&other.lemma, other.pos))
            .then_with(|| self.features.compare_identity(&other.features))
    }
}

/// Non-serialized derivation metadata used to rank analyses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AnalysisEvidence {
    pub exact_pos_match: bool,
    pub analysis_only: bool,
    pub exact_construction: bool,
    pub affix_layers: usize,
}

fn source_rank(source: StemSource, exact_pos_match: bool) -> u8 {
    match source {
        StemSource::LexiconVerified if exact_pos_match => 0,
        StemSource::ClosedClass => 1,
        StemSource::CuratedVerbTable => 2,
        StemSource::LexiconVerified => 3,
        StemSource::RuleInferred => 4,
        StemSource::Passthrough => 5,
    }
}

impl AnalysisEvidence {
    /// Order preferred analyses first, with deterministic tie-breaking across derivations.
    pub fn compare(
        self,
        analysis: &MorphAnalysis,
        other: Self,
        candidate: &MorphAnalysis,
    ) -> Ordering {
        let key = |evidence: Self, form: &MorphAnalysis| {
            (
                evidence.analysis_only,
                source_rank(form.stem_source, evidence.exact_pos_match),
                !evidence.exact_construction,
                evidence.affix_layers,
            )
        };
        key(self, analysis)
            .cmp(&key(other, candidate))
            .then_with(|| analysis.compare_identity(candidate))
            .then_with(|| self.compare_duplicate(analysis, other, candidate))
    }

    /// Order readings by the leading ranking keys: classical forms last, then `stem_source`.
    #[cfg(feature = "analyze")]
    pub(crate) fn compare_source(
        self,
        analysis: &MorphAnalysis,
        other: Self,
        candidate: &MorphAnalysis,
    ) -> Ordering {
        let key = |evidence: Self, form: &MorphAnalysis| {
            (
                evidence.analysis_only,
                source_rank(form.stem_source, evidence.exact_pos_match),
            )
        };
        key(self, analysis).cmp(&key(other, candidate))
    }

    /// Order derivations with identical grammatical identity by evidence and segment count.
    pub fn compare_duplicate(
        self,
        analysis: &MorphAnalysis,
        other: Self,
        candidate: &MorphAnalysis,
    ) -> Ordering {
        source_rank(analysis.stem_source, self.exact_pos_match)
            .cmp(&source_rank(candidate.stem_source, other.exact_pos_match))
            .then_with(|| analysis.segments.len().cmp(&candidate.segments.len()))
            .then_with(|| analysis.segments.cmp(&candidate.segments))
            .then_with(|| analysis.punarchi_rules.cmp(&candidate.punarchi_rules))
            .then_with(|| {
                analysis
                    .features
                    .verb_class_source
                    .cmp(&candidate.features.verb_class_source)
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalyzeResult {
    pub profile: MorphProfile,
    pub surface: String,
    pub truncated: bool,
    pub analyses: Vec<MorphAnalysis>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StemResult {
    pub profile: MorphProfile,
    pub surface: String,
    pub lemma: String,
    pub pos: PosTag,
    pub stem_source: StemSource,
    pub stripped_suffixes: Vec<String>,
    pub changed: bool,
    /// True when a search or lookup budget ended before every reading was checked.
    #[serde(default)]
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CompoundConstituent {
    pub lemma: String,
    pub surface: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos: Option<PosTag>,
    pub lexicon_verified: bool,
    pub inflection_stripped: Vec<String>,
    pub start_byte: usize,
    pub end_byte: usize,
    pub start_unit: usize,
    pub end_unit: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CompoundBoundary {
    pub rule_id: String,
    pub sutra: u16,
    pub projectable_break: bool,
    pub break_byte: Option<usize>,
    pub break_unit: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompoundSplit {
    pub constituents: Vec<CompoundConstituent>,
    pub boundaries: Vec<CompoundBoundary>,
    pub all_lexicon_verified: bool,
}

impl CompoundSplit {
    /// Order preferred splits first. The caller supplies the rule profile's non-poetic count.
    pub fn compare_rank(
        &self,
        other: &Self,
        non_poetic: usize,
        other_non_poetic: usize,
    ) -> Ordering {
        let evidence = |split: &Self| {
            let attested = split
                .constituents
                .iter()
                .filter(|part| part.lexicon_verified);
            let any = attested.clone().next().is_some();
            let content_words = attested
                .filter(|part| {
                    matches!(
                        part.pos,
                        Some(
                            PosTag::Noun
                                | PosTag::Verb
                                | PosTag::Adjective
                                | PosTag::Adverb
                                | PosTag::Numeral
                        )
                    )
                })
                .count();
            (split.all_lexicon_verified, any, content_words)
        };
        let projectable = |split: &Self| {
            split
                .boundaries
                .iter()
                .filter(|boundary| boundary.projectable_break)
                .count()
        };
        evidence(other)
            .cmp(&evidence(self))
            .then_with(|| self.constituents.len().cmp(&other.constituents.len()))
            .then_with(|| projectable(other).cmp(&projectable(self)))
            .then_with(|| other_non_poetic.cmp(&non_poetic))
            .then_with(|| {
                self.boundaries
                    .iter()
                    .map(|item| item.break_byte)
                    .cmp(other.boundaries.iter().map(|item| item.break_byte))
            })
            .then_with(|| {
                self.constituents
                    .iter()
                    .map(|item| &item.lemma)
                    .cmp(other.constituents.iter().map(|item| &item.lemma))
            })
            .then_with(|| self.constituents.cmp(&other.constituents))
            .then_with(|| self.boundaries.cmp(&other.boundaries))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompoundSplitResult {
    pub profile: MorphProfile,
    pub surface: String,
    pub whole_word_attested: Option<bool>,
    pub truncated: bool,
    pub splits: Vec<CompoundSplit>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenerateRequest {
    pub lemma: String,
    pub pos: PosTag,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verb_class: Option<VerbSubClass>,
    pub features: GrammaticalFeatures,
    #[serde(default)]
    pub profile: MorphProfile,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenerateResult {
    pub profile: MorphProfile,
    pub surface: String,
    pub alternatives: Vec<String>,
    /// True when an alternative was dropped at the join limit.
    #[serde(default)]
    pub truncated: bool,
    pub segments: Vec<MorphemeSegment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub punarchi_rules: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verb_class_used: Option<VerbClassInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verb_class_source: Option<StemSource>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnalyzeOptions {
    pub profile: MorphProfile,
    pub max_analyses: usize,
}

impl Default for AnalyzeOptions {
    fn default() -> Self {
        Self {
            profile: MorphProfile::default(),
            max_analyses: DEFAULT_MAX_ANALYSES,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompoundOptions {
    pub profile: MorphProfile,
    pub max_depth: u8,
    pub max_splits: usize,
    pub poetic: bool,
}

impl Default for CompoundOptions {
    fn default() -> Self {
        Self {
            profile: MorphProfile::default(),
            max_depth: DEFAULT_COMPOUND_DEPTH,
            max_splits: DEFAULT_MAX_ANALYSES,
            poetic: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MorphError {
    UnknownProfile(String),
    InputTooLong { bytes: usize, max_bytes: usize },
    EmptyInput,
    IncompatibleFeatures(String),
    InvalidVerbClass(String),
    UnsupportedInflection(String),
}

impl fmt::Display for MorphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownProfile(profile) => write!(f, "unknown morphology profile: {profile}"),
            Self::InputTooLong { bytes, max_bytes } => write!(
                f,
                "morphology input is {bytes} bytes, maximum is {max_bytes}"
            ),
            Self::EmptyInput => f.write_str("empty morphology input"),
            Self::IncompatibleFeatures(detail) => {
                write!(f, "incompatible morphology features: {detail}")
            }
            Self::InvalidVerbClass(class) => write!(f, "invalid verb class: {class}"),
            Self::UnsupportedInflection(detail) => write!(f, "unsupported inflection: {detail}"),
        }
    }
}

impl std::error::Error for MorphError {}
