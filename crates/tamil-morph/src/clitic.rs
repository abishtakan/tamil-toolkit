//! Host- and chain-licensed right-to-left clitic candidate peeling (`senthamizh-v1`).
//!
//! All clitic inventory, host compatibility, and allowed inner chaining rules are
//! compiled from `lexicon/morph-clitics.toml` via `crate::tables`.

use std::sync::OnceLock;

use tamil_core::LetterQuantity;
use tamil_punarchi::phonology::{LEGAL_EETRU_MEI, NATIVE_MEI, VALLINAM_MEI};
use tamil_punarchi::tables::in_closed_class;

use crate::fast_tamil::{
    fast_classify_quantity_nfc, fast_classify_ugaram_units, fast_compose_uyirmei_nfc,
    fast_contains_joiner, fast_is_independent_uyir_nfc, fast_is_native_mei,
    fast_is_thanikkuril_otru_pair, fast_normalize_nfc, fast_split_uyirmei_nfc, fast_unit_vowel_nfc,
    FastLetters,
};
use crate::tables::{self, RuleRow};
use crate::{
    MorphError, HARD_MAX_ANALYSES, MAX_CHART_STATES, MAX_CLITIC_LAYERS, MAX_INVERSE_PROPOSALS,
    MAX_MORPH_INPUT_BYTES,
};

pub(crate) const GRANTHA_MEI: &[&str] = &[
    "\u{0B9C}\u{0BCD}", // ஜ்
    "\u{0BB6}\u{0BCD}", // ஶ்
    "\u{0BB7}\u{0BCD}", // ஷ்
    "\u{0BB8}\u{0BCD}", // ஸ்
    "\u{0BB9}\u{0BCD}", // ஹ்
];

/// Host category supplied by the caller (stemmer / nominal / verbal analyzer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CliticHost {
    Noun,
    Pronoun,
    VerbFinite,
    VerbConditional,
    VerbNonfinite,
    ParticipialNoun,
    Adverb,
    Postposition,
    Numeral,
}

impl CliticHost {
    /// Returns the declarative `allowed_hosts` key in `lexicon/morph-clitics.toml`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Noun => "noun",
            Self::Pronoun => "pronoun",
            Self::VerbFinite => "verb_finite",
            Self::VerbConditional => "verb_conditional",
            Self::VerbNonfinite => "verb_nonfinite",
            Self::ParticipialNoun => "participial_noun",
            Self::Adverb => "adverb",
            Self::Postposition => "postposition",
            Self::Numeral => "numeral",
        }
    }
}

/// Bitmask of [`CliticHost`] licenses preserved across a shared clitic search traversal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HostMask(u16);

impl HostMask {
    pub(crate) const fn empty() -> Self {
        Self(0)
    }

    pub(crate) const fn from_host(host: CliticHost) -> Self {
        Self(1u16 << (host as u16))
    }

    pub(crate) const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub(crate) const fn intersect(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    pub(crate) const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub(crate) const fn contains(self, host: CliticHost) -> bool {
        (self.0 & (1u16 << (host as u16))) != 0
    }
}

/// Bounded search configuration for right-to-left clitic peeling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CliticPeelOptions {
    pub max_clitics: usize,
    pub max_states: usize,
    pub max_candidates: usize,
}

impl Default for CliticPeelOptions {
    fn default() -> Self {
        Self {
            max_clitics: MAX_CLITIC_LAYERS,
            max_states: MAX_CHART_STATES,
            max_candidates: HARD_MAX_ANALYSES,
        }
    }
}

/// Shared bounded work budget for chart state visits and inverse proposals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchBudget {
    max_states: usize,
    states_used: usize,
    max_proposals: usize,
    proposals_used: usize,
    truncated: bool,
}

impl SearchBudget {
    pub(crate) fn new(max_states: usize, max_proposals: usize) -> Self {
        Self {
            max_states: max_states.clamp(1, MAX_CHART_STATES),
            states_used: 0,
            max_proposals: max_proposals.clamp(1, MAX_INVERSE_PROPOSALS),
            proposals_used: 0,
            truncated: false,
        }
    }

    pub(crate) fn try_visit_state(&mut self) -> bool {
        if self.states_used < self.max_states {
            self.states_used += 1;
            true
        } else {
            self.truncated = true;
            false
        }
    }

    pub(crate) fn try_propose(&mut self) -> bool {
        if self.proposals_used < self.max_proposals {
            self.proposals_used += 1;
            true
        } else {
            self.truncated = true;
            false
        }
    }

    pub(crate) fn mark_truncated(&mut self) {
        self.truncated = true;
    }

    pub(crate) fn is_truncated(&self) -> bool {
        self.truncated
    }

    pub(crate) fn has_state_budget(&self) -> bool {
        self.states_used < self.max_states
    }

    pub(crate) fn has_proposal_budget(&self) -> bool {
        self.proposals_used < self.max_proposals
    }

    #[cfg(test)]
    pub(crate) fn states_used(&self) -> usize {
        self.states_used
    }

    #[cfg(test)]
    pub(crate) fn proposals_used(&self) -> usize {
        self.proposals_used
    }
}

/// Leading sandhi (`த்`/`க்` *valimigal*, `ய்`/`வ்` glide, or doubled coda) preceding a peeled clitic.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CliticSandhi {
    pub form: &'static str,
    pub rule_id: &'static str,
    pub start_byte: usize,
    pub end_byte: usize,
    pub start_unit: usize,
    pub end_unit: usize,
    pub fused_right: bool,
}

/// One peeled clitic aligned to half-open byte and written-unit spans in the NFC surface.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PeeledClitic {
    pub id: &'static str,
    pub form: &'static str,
    pub tag: &'static str,
    pub analysis_only: bool,
    pub start_byte: usize,
    pub end_byte: usize,
    pub start_unit: usize,
    pub end_unit: usize,
    pub fused_left: bool,
    pub fused_right: bool,
    pub punarchi_rule: Option<&'static str>,
    pub leading_sandhi: Option<CliticSandhi>,
}

impl PeeledClitic {
    /// True for the `த்`/`க்` that doubles before `தான்`/`கூட`, not for a glide or a doubled coda.
    pub(crate) fn has_valimigal(&self) -> bool {
        self.leading_sandhi
            .as_ref()
            .is_some_and(|sandhi| VALLINAM_MEI.contains(&sandhi.form))
    }
}

/// One valid candidate host and left-to-right (inner-to-outer) clitic sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliticCandidate {
    /// Reconstructed host surface in NFC.
    pub host: String,
    /// Peeled clitics ordered inner-to-outer (matching `GrammaticalFeatures::clitics`).
    pub clitics: Vec<PeeledClitic>,
    /// Half-open byte end of `host` in the NFC surface.
    pub host_end_byte: usize,
    /// Half-open written-unit end of `host` in the NFC surface.
    pub host_end_unit: usize,
    /// True if the trailing written unit of `host` is fused with the innermost clitic.
    pub host_fused_right: bool,
}

impl CliticCandidate {
    /// Clitic underlying forms ordered inner-to-outer (`GrammaticalFeatures::clitics`).
    pub fn clitic_forms(&self) -> Vec<String> {
        self.clitics.iter().map(|c| c.form.to_owned()).collect()
    }

    /// Clitic underlying forms ordered outer-to-inner (`StemResult::stripped_suffixes`).
    pub fn stripped_forms(&self) -> Vec<String> {
        self.clitics
            .iter()
            .rev()
            .map(|c| c.form.to_owned())
            .collect()
    }

    /// Clitic IDs ordered inner-to-outer.
    pub fn clitic_ids(&self) -> Vec<&'static str> {
        self.clitics.iter().map(|c| c.id).collect()
    }
}

/// Output of bounded right-to-left clitic candidate peeling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliticPeelResult {
    pub surface: String,
    pub truncated: bool,
    pub candidates: Vec<CliticCandidate>,
}

/// One clitic peel candidate paired with the subset of requested hosts licensing its full chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LicensedCliticCandidate {
    pub candidate: CliticCandidate,
    pub hosts: HostMask,
}

/// Output of single-traversal multi-host clitic peeling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MultiHostCliticPeelResult {
    pub surface: String,
    pub truncated: bool,
    pub candidates: Vec<LicensedCliticCandidate>,
}

#[derive(Debug, Clone, Copy)]
struct UnitNode<'a> {
    text: &'a str,
    start_byte: usize,
    end_byte: usize,
    orig_unit: usize,
    fused_right: bool,
}

#[derive(Debug, Clone)]
struct SearchState<'a> {
    units: Vec<UnitNode<'a>>,
    /// Peeled clitics accumulated outer-to-inner (reversed when finalizing).
    clitics_rev: Vec<PeeledClitic>,
    /// Index of the most recently peeled (outermost-of-remaining) clitic in `CLITIC_INDEX`.
    outer_idx: Option<usize>,
    /// Requested hosts that license every clitic in `clitics_rev`.
    allowed_hosts: HostMask,
}

struct CliticEntry {
    id: &'static str,
    form: &'static str,
    tag: &'static str,
    takes_glide: bool,
    analysis_only: bool,
    allowed_hosts: HostMask,
    allowed_inner_mask: u32,
    c_units: Vec<&'static str>,
    is_vowel_initial: bool,
}

static CLITIC_INDEX: OnceLock<Vec<CliticEntry>> = OnceLock::new();

fn clitic_index() -> &'static [CliticEntry] {
    CLITIC_INDEX.get_or_init(|| {
        let mut entries: Vec<CliticEntry> = Vec::with_capacity(tables::CLITIC.len());
        for row in tables::CLITIC {
            let (Some(id), Some(form), Some(tag)) =
                (row.text("id"), row.text("form"), row.text("tag"))
            else {
                continue;
            };
            let c_units: Vec<&'static str> = FastLetters::new(form).collect();
            if c_units.is_empty() {
                continue;
            }
            let is_vowel_initial = fast_is_independent_uyir_nfc(c_units[0]);
            entries.push(CliticEntry {
                id,
                form,
                tag,
                takes_glide: row.flag("takes_glide").unwrap_or(false),
                analysis_only: row.flag("analysis_only").unwrap_or(false),
                allowed_hosts: row_host_mask(*row, HostMask(u16::MAX)),
                allowed_inner_mask: 0,
                c_units,
                is_vowel_initial,
            });
        }
        assert!(
            entries.len() <= 32,
            "CLITIC_INDEX exceeded 32-bit inner-license mask"
        );
        for outer_i in 0..entries.len() {
            let outer_id = entries[outer_i].id;
            let mut mask = 0u32;
            for (inner_i, inner) in entries.iter().enumerate() {
                if tables::clitic_allows_inner(outer_id, inner.id) {
                    mask |= 1u32 << inner_i;
                }
            }
            entries[outer_i].allowed_inner_mask = mask;
        }
        entries
    })
}

/// Peel up to `MAX_CLITIC_LAYERS` (3) right-to-left clitics for `host` under default budgets.
pub fn peel_clitics(surface: &str, host: CliticHost) -> Result<CliticPeelResult, MorphError> {
    peel_clitics_with_options(surface, host, CliticPeelOptions::default())
}

/// Peel right-to-left clitics with explicit bounded search options.
pub fn peel_clitics_with_options(
    surface: &str,
    host: CliticHost,
    options: CliticPeelOptions,
) -> Result<CliticPeelResult, MorphError> {
    let mut budget = SearchBudget::new(options.max_states, MAX_INVERSE_PROPOSALS);
    peel_clitics_with_budget(
        surface,
        host,
        options.max_clitics,
        options.max_candidates,
        &mut budget,
    )
}

/// Peel right-to-left clitics while sharing state and inverse-proposal budgets with callers.
pub(crate) fn peel_clitics_with_budget(
    surface: &str,
    host: CliticHost,
    max_clitics: usize,
    max_candidates: usize,
    budget: &mut SearchBudget,
) -> Result<CliticPeelResult, MorphError> {
    let result = peel_clitics_for_hosts_with_budget(
        surface,
        HostMask::from_host(host),
        max_clitics,
        max_candidates,
        budget,
    )?;
    Ok(CliticPeelResult {
        surface: result.surface,
        truncated: result.truncated,
        candidates: result.candidates.into_iter().map(|c| c.candidate).collect(),
    })
}

/// Peel right-to-left clitics once across a set of requested host categories while tracking
/// per-host chain licenses for every candidate.
pub(crate) fn peel_clitics_for_hosts_with_budget(
    surface: &str,
    hosts: HostMask,
    max_clitics: usize,
    max_candidates: usize,
    budget: &mut SearchBudget,
) -> Result<MultiHostCliticPeelResult, MorphError> {
    if surface.len() > MAX_MORPH_INPUT_BYTES {
        return Err(MorphError::InputTooLong {
            bytes: surface.len(),
            max_bytes: MAX_MORPH_INPUT_BYTES,
        });
    }

    let nfc_cow = fast_normalize_nfc(surface);
    let nfc_ref: &str = nfc_cow.as_ref();
    if nfc_ref.trim().is_empty() {
        return Ok(MultiHostCliticPeelResult {
            surface: nfc_cow.into_owned(),
            truncated: false,
            candidates: Vec::new(),
        });
    }

    if nfc_ref.len() > MAX_MORPH_INPUT_BYTES {
        return Err(MorphError::InputTooLong {
            bytes: nfc_ref.len(),
            max_bytes: MAX_MORPH_INPUT_BYTES,
        });
    }

    let units = collect_units(nfc_ref);
    if units.is_empty() || hosts.is_empty() {
        return Ok(MultiHostCliticPeelResult {
            surface: nfc_cow.into_owned(),
            truncated: false,
            candidates: Vec::new(),
        });
    }

    let bare_candidate = LicensedCliticCandidate {
        candidate: CliticCandidate {
            host: nfc_ref.to_owned(),
            clitics: Vec::new(),
            host_end_byte: nfc_ref.len(),
            host_end_unit: units.len(),
            host_fused_right: false,
        },
        hosts,
    };

    // Never strip across joiners, whitespace, or non-Tamil / mixed-script tokens,
    // and always preserve bare pronouns from `lexicon/morph-nouns.toml`.
    if has_non_tamil_or_barrier(nfc_ref, &units) || tables::pronoun(nfc_ref).is_some() {
        return Ok(MultiHostCliticPeelResult {
            surface: nfc_cow.into_owned(),
            truncated: false,
            candidates: vec![bare_candidate],
        });
    }

    let max_clitics = max_clitics.min(MAX_CLITIC_LAYERS);
    let max_candidates = max_candidates.clamp(1, HARD_MAX_ANALYSES);

    let index = clitic_index();
    let mut queue = vec![SearchState {
        units,
        clitics_rev: Vec::new(),
        outer_idx: None,
        allowed_hosts: hosts,
    }];
    let mut truncated = false;
    let mut candidates = vec![bare_candidate];

    'search: while let Some(state) = queue.pop() {
        if !budget.try_visit_state() {
            truncated = true;
            break 'search;
        }

        let outer_mask = state
            .outer_idx
            .map_or(u32::MAX, |idx| index[idx].allowed_inner_mask);
        let at_layer_cap = state.clitics_rev.len() >= max_clitics;

        for (clitic_idx, entry) in index.iter().enumerate() {
            if (outer_mask & (1u32 << clitic_idx)) == 0 {
                continue;
            }
            let next_hosts = entry.allowed_hosts.intersect(state.allowed_hosts);
            if next_hosts.is_empty() {
                continue;
            }

            let steps = peel_one_clitic(&state.units, entry);
            if steps.is_empty() {
                continue;
            }

            if at_layer_cap {
                if steps
                    .iter()
                    .any(|step| is_valid_host_units(&step.remaining))
                {
                    budget.mark_truncated();
                    truncated = true;
                    break;
                }
                continue;
            }

            for step in steps {
                if !is_valid_host_units(&step.remaining) {
                    continue;
                }
                let mut clitics_rev = state.clitics_rev.clone();
                clitics_rev.push(step.peeled);

                let mut clitics = clitics_rev.clone();
                clitics.reverse();

                let host_text = join_units(&step.remaining);
                let already_seen =
                    candidates.iter().any(|existing| {
                        existing.candidate.host == host_text
                            && existing.candidate.clitics.len() == clitics.len()
                            && existing.candidate.clitics.iter().zip(clitics.iter()).all(
                                |(a, b)| {
                                    a.id == b.id
                                        && a.leading_sandhi.as_ref().map(|s| s.form)
                                            == b.leading_sandhi.as_ref().map(|s| s.form)
                                },
                            )
                    });
                if already_seen {
                    continue;
                }
                if candidates.len() >= max_candidates {
                    budget.mark_truncated();
                    truncated = true;
                    break 'search;
                }
                if !budget.try_propose() {
                    truncated = true;
                    break 'search;
                }

                let host_end_byte = step.remaining.last().map_or(0, |u| u.end_byte);
                let host_end_unit = step.remaining.last().map_or(0, |u| u.orig_unit + 1);
                let host_fused_right = step.remaining.last().is_some_and(|u| u.fused_right);
                let further = step.allow_further_peeling && tables::pronoun(&host_text).is_none();
                candidates.push(LicensedCliticCandidate {
                    candidate: CliticCandidate {
                        host: host_text,
                        clitics,
                        host_end_byte,
                        host_end_unit,
                        host_fused_right,
                    },
                    hosts: next_hosts,
                });

                // Stop peeling further inner clitics once a bare pronoun lemma is reached,
                // and do not continue past an inner sandhi boundary (`தான்`/`கூட` valimigal).
                if further {
                    queue.push(SearchState {
                        units: step.remaining,
                        clitics_rev,
                        outer_idx: Some(clitic_idx),
                        allowed_hosts: next_hosts,
                    });
                }
            }
        }
    }

    candidates.sort_by(|a, b| {
        let a = &a.candidate;
        let b = &b.candidate;
        (a.clitics.len(), a.host.len(), &a.host)
            .cmp(&(b.clitics.len(), b.host.len(), &b.host))
            .then_with(|| {
                a.clitics
                    .iter()
                    .map(|c| c.id)
                    .cmp(b.clitics.iter().map(|c| c.id))
            })
            .then_with(|| {
                let sandhi_form = |c: &PeeledClitic| c.leading_sandhi.as_ref().map(|s| s.form);
                a.clitics
                    .iter()
                    .map(sandhi_form)
                    .cmp(b.clitics.iter().map(sandhi_form))
            })
    });

    Ok(MultiHostCliticPeelResult {
        surface: nfc_cow.into_owned(),
        truncated: truncated || budget.is_truncated(),
        candidates,
    })
}

struct PeelStep<'a> {
    remaining: Vec<UnitNode<'a>>,
    peeled: PeeledClitic,
    allow_further_peeling: bool,
}

fn collect_units(nfc: &str) -> Vec<UnitNode<'_>> {
    let mut out = Vec::with_capacity((nfc.len() / 3).max(4));
    let mut offset = 0usize;
    for (idx, text) in FastLetters::new(nfc).enumerate() {
        let len = text.len();
        out.push(UnitNode {
            text,
            start_byte: offset,
            end_byte: offset + len,
            orig_unit: idx,
            fused_right: false,
        });
        offset += len;
    }
    out
}

fn join_units(units: &[UnitNode<'_>]) -> String {
    let total_len: usize = units.iter().map(|u| u.text.len()).sum();
    let mut out = String::with_capacity(total_len);
    for unit in units {
        out.push_str(unit.text);
    }
    out
}

fn has_non_tamil_or_barrier(nfc: &str, units: &[UnitNode<'_>]) -> bool {
    if fast_contains_joiner(nfc) || nfc.chars().any(char::is_whitespace) {
        return true;
    }
    units
        .iter()
        .any(|u| fast_classify_quantity_nfc(u.text) == LetterQuantity::Other)
}

fn row_host_mask(row: RuleRow, requested: HostMask) -> HostMask {
    let mut mask = HostMask::empty();
    for allowed in row.texts("allowed_hosts") {
        let host_bit = match allowed {
            "noun" => HostMask::from_host(CliticHost::Noun),
            "pronoun" => HostMask::from_host(CliticHost::Pronoun),
            "verb_finite" => HostMask::from_host(CliticHost::VerbFinite),
            "verb_conditional" => HostMask::from_host(CliticHost::VerbConditional),
            "verb_nonfinite" => HostMask::from_host(CliticHost::VerbNonfinite),
            "participial_noun" => HostMask::from_host(CliticHost::ParticipialNoun),
            "adverb" => HostMask::from_host(CliticHost::Adverb),
            "postposition" => HostMask::from_host(CliticHost::Postposition),
            "numeral" => HostMask::from_host(CliticHost::Numeral),
            _ => HostMask::empty(),
        };
        mask = mask.union(host_bit);
    }
    mask.intersect(requested)
}

fn is_legal_coda_mei(unit: &str) -> bool {
    LEGAL_EETRU_MEI.contains(&unit) || GRANTHA_MEI.contains(&unit)
}

fn has_vowel_bearing_unit(units: &[UnitNode<'_>]) -> bool {
    units.iter().any(|u| {
        !matches!(
            fast_classify_quantity_nfc(u.text),
            LetterQuantity::Mei | LetterQuantity::Other
        )
    })
}

fn is_valid_host_units(units: &[UnitNode<'_>]) -> bool {
    let Some(last) = units.last() else {
        return false;
    };
    if !has_vowel_bearing_unit(units) {
        return false;
    }
    if fast_classify_quantity_nfc(last.text) == LetterQuantity::Mei {
        return is_legal_coda_mei(last.text);
    }
    true
}

fn peel_one_clitic<'a>(units: &[UnitNode<'a>], entry: &CliticEntry) -> Vec<PeelStep<'a>> {
    if entry.is_vowel_initial {
        peel_vowel_initial(
            units,
            entry.id,
            entry.form,
            entry.tag,
            entry.analysis_only,
            entry.takes_glide,
            &entry.c_units,
        )
    } else {
        peel_consonant_initial(
            units,
            entry.id,
            entry.form,
            entry.tag,
            entry.analysis_only,
            &entry.c_units,
        )
    }
}

fn peel_consonant_initial<'a>(
    units: &[UnitNode<'a>],
    id: &'static str,
    form: &'static str,
    tag: &'static str,
    analysis_only: bool,
    c_units: &[&'static str],
) -> Vec<PeelStep<'a>> {
    let m = c_units.len();
    if units.len() <= m {
        return Vec::new();
    }
    let split_idx = units.len() - m;
    if !units[split_idx..]
        .iter()
        .zip(c_units.iter())
        .all(|(u, expected)| u.text == *expected)
    {
        return Vec::new();
    }

    let prefix = &units[..split_idx];
    let first_c = &units[split_idx];
    let last_c = &units[units.len() - 1];
    let peeled = PeeledClitic {
        id,
        form,
        tag,
        analysis_only,
        start_byte: first_c.start_byte,
        end_byte: last_c.end_byte,
        start_unit: first_c.orig_unit,
        end_unit: last_c.orig_unit + 1,
        fused_left: false,
        fused_right: last_c.fused_right,
        punarchi_rule: None,
        leading_sandhi: None,
    };

    let mut out = Vec::new();
    if is_valid_host_units(prefix) {
        out.push(PeelStep {
            remaining: prefix.to_vec(),
            peeled: peeled.clone(),
            allow_further_peeling: true,
        });
    }

    // Documented *valimigal* sandhi (`த்` before `தான்`, `க்` before `கூட`) after
    // a vowel-bearing unit or `ய்`/`ர்`/`ழ்` (Nannool 165 / 224 / 242).
    if prefix.len() >= 2 {
        if let Some((c_mei, _)) = fast_split_uyirmei_nfc(c_units[0]) {
            let sandhi_node = &prefix[prefix.len() - 1];
            if let Some(&sandhi_form) = VALLINAM_MEI
                .iter()
                .find(|&&mei| mei == c_mei && mei == sandhi_node.text)
            {
                let before_sandhi = &prefix[..prefix.len() - 1];
                if let Some(stem_last) = before_sandhi.last() {
                    let triggers_valimigal = fast_unit_vowel_nfc(stem_last.text).is_some()
                        || matches!(stem_last.text, "ய்" | "ர்" | "ழ்");
                    if triggers_valimigal && is_valid_host_units(before_sandhi) {
                        let rule_id = if matches!(stem_last.text, "ய்" | "ர்" | "ழ்") {
                            "nannool_224_ya_ra_zha_valimigal"
                        } else {
                            "nannool_165_valimigal"
                        };
                        let mut sandhi_peeled = peeled;
                        sandhi_peeled.punarchi_rule = Some(rule_id);
                        sandhi_peeled.leading_sandhi = Some(CliticSandhi {
                            form: sandhi_form,
                            rule_id,
                            start_byte: sandhi_node.start_byte,
                            end_byte: sandhi_node.end_byte,
                            start_unit: sandhi_node.orig_unit,
                            end_unit: sandhi_node.orig_unit + 1,
                            fused_right: sandhi_node.fused_right,
                        });
                        out.push(PeelStep {
                            remaining: before_sandhi.to_vec(),
                            peeled: sandhi_peeled,
                            allow_further_peeling: false,
                        });
                    }
                }
            }
        }
    }

    out
}

fn peel_vowel_initial<'a>(
    units: &[UnitNode<'a>],
    id: &'static str,
    form: &'static str,
    tag: &'static str,
    analysis_only: bool,
    takes_glide: bool,
    c_units: &[&'static str],
) -> Vec<PeelStep<'a>> {
    let initial_uyir = c_units[0];
    let tail = &c_units[1..];
    let t = tail.len();
    if units.len() <= t + 1 {
        return Vec::new();
    }

    let joint_idx = units.len() - t - 1;
    if !units[joint_idx + 1..]
        .iter()
        .zip(tail.iter())
        .all(|(u, expected)| u.text == *expected)
    {
        return Vec::new();
    }

    let joint = &units[joint_idx];
    let end_node = &units[units.len() - 1];
    let stem_prefix = &units[..joint_idx];
    if stem_prefix.is_empty() && joint.text == initial_uyir {
        return Vec::new();
    }

    // Unfused independent vowel (rare hiatus path).
    if joint.text == initial_uyir {
        let mut out = Vec::new();
        let peeled = PeeledClitic {
            id,
            form,
            tag,
            analysis_only,
            start_byte: joint.start_byte,
            end_byte: end_node.end_byte,
            start_unit: joint.orig_unit,
            end_unit: end_node.orig_unit + 1,
            fused_left: false,
            fused_right: end_node.fused_right,
            punarchi_rule: None,
            leading_sandhi: None,
        };
        if is_valid_host_units(stem_prefix) {
            out.push(PeelStep {
                remaining: stem_prefix.to_vec(),
                peeled,
                allow_further_peeling: true,
            });
        }
        return out;
    }

    // Fused Uyirmei (`mei` + `initial_uyir` via Nannool 204 or glide/elision).
    let Some((mei, uyir)) = fast_split_uyirmei_nfc(joint.text) else {
        return Vec::new();
    };
    if uyir != initial_uyir {
        return Vec::new();
    }

    let mut out = Vec::new();
    let base_peeled = PeeledClitic {
        id,
        form,
        tag,
        analysis_only,
        start_byte: joint.start_byte,
        end_byte: end_node.end_byte,
        start_unit: joint.orig_unit,
        end_unit: end_node.orig_unit + 1,
        fused_left: true,
        fused_right: end_node.fused_right,
        punarchi_rule: Some("nannool_204_udalmel_uyir"),
        leading_sandhi: None,
    };

    // Path 1: Direct consonant-final host (Nannool 204 *Udalmel Uyir*), excluding
    // doubled coda `C + C` which belongs to Path 4 (*Thanikkuril Otru*).
    let doubles_preceding_mei = stem_prefix.last().is_some_and(|prev| prev.text == mei);
    if is_legal_coda_mei(mei) && !doubles_preceding_mei {
        let mut remaining = Vec::with_capacity(stem_prefix.len() + 1);
        remaining.extend_from_slice(stem_prefix);
        remaining.push(UnitNode {
            text: mei,
            start_byte: joint.start_byte,
            end_byte: joint.end_byte,
            orig_unit: joint.orig_unit,
            fused_right: true,
        });
        if is_valid_host_units(&remaining) {
            out.push(PeelStep {
                remaining,
                peeled: base_peeled.clone(),
                allow_further_peeling: true,
            });
        }
    }

    // Path 2: *Kurriyalugaram* & attested *Mutriyalugaram* `உ` restoration (Nannool 164).
    if fast_is_native_mei(mei) {
        if let Some(u_unit) = fast_compose_uyirmei_nfc(mei, "\u{0B89}") {
            let mut unit_texts: Vec<&str> = Vec::with_capacity(stem_prefix.len() + 1);
            for u in stem_prefix {
                unit_texts.push(u.text);
            }
            unit_texts.push(u_unit);
            let is_kurriyal = fast_classify_ugaram_units(&unit_texts).is_kurriyalugaram();
            let mut remaining = Vec::with_capacity(stem_prefix.len() + 1);
            remaining.extend_from_slice(stem_prefix);
            remaining.push(UnitNode {
                text: u_unit,
                start_byte: joint.start_byte,
                end_byte: joint.end_byte,
                orig_unit: joint.orig_unit,
                fused_right: true,
            });
            let is_mutriyal_elision = if is_kurriyal {
                false
            } else {
                let candidate_text = join_units(&remaining);
                in_closed_class("mutriyalugaram_elision_stems", &candidate_text)
            };
            if is_kurriyal || is_mutriyal_elision {
                let mut peeled = base_peeled.clone();
                peeled.punarchi_rule = Some(if is_kurriyal {
                    "nannool_164_kurriyalugaram_elision"
                } else {
                    "nannool_164_mutriyalugaram_elision"
                });
                out.push(PeelStep {
                    remaining,
                    peeled,
                    allow_further_peeling: true,
                });
            }
        }
    }

    // Path 3: *Udambadumei* glide `ய்`/`வ்` restoration (Nannool 162).
    if takes_glide {
        if let Some(prev_unit) = stem_prefix.last() {
            if let Some(prev_vowel) = fast_unit_vowel_nfc(prev_unit.text) {
                let glide = match (mei, prev_vowel) {
                    ("ய்", "இ" | "ஈ" | "ஐ" | "ஏ") => {
                        Some(("\u{0BAF}\u{0BCD}", "nannool_162_udambadumei_y"))
                    }
                    ("வ்", "அ" | "ஆ" | "உ" | "ஊ" | "எ" | "ஒ" | "ஓ" | "ஔ" | "ஏ") => {
                        Some(("\u{0BB5}\u{0BCD}", "nannool_162_udambadumei_v"))
                    }
                    _ => None,
                };
                if let Some((glide_form, rule)) = glide {
                    if is_valid_host_units(stem_prefix) {
                        let mut peeled = base_peeled.clone();
                        peeled.punarchi_rule = Some(rule);
                        peeled.leading_sandhi = Some(CliticSandhi {
                            form: glide_form,
                            rule_id: rule,
                            start_byte: joint.start_byte,
                            end_byte: joint.end_byte,
                            start_unit: joint.orig_unit,
                            end_unit: joint.orig_unit + 1,
                            fused_right: true,
                        });
                        out.push(PeelStep {
                            remaining: stem_prefix.to_vec(),
                            peeled,
                            allow_further_peeling: true,
                        });
                    }
                }
            }
        }
    }

    // Path 4: *Thanikkuril Otru* coda doubling restoration (Nannool 205).
    if doubles_preceding_mei
        && stem_prefix.len() == 2
        && fast_is_thanikkuril_otru_pair(stem_prefix[0].text, stem_prefix[1].text)
        && is_valid_host_units(stem_prefix)
    {
        if let Some(coda_form) = NATIVE_MEI.iter().copied().find(|&m| m == mei) {
            let mut peeled = base_peeled;
            peeled.punarchi_rule = Some("nannool_205_thanikkuril_otru");
            peeled.leading_sandhi = Some(CliticSandhi {
                form: coda_form,
                rule_id: "nannool_205_thanikkuril_otru",
                start_byte: joint.start_byte,
                end_byte: joint.end_byte,
                start_unit: joint.orig_unit,
                end_unit: joint.orig_unit + 1,
                fused_right: true,
            });
            out.push(PeelStep {
                remaining: stem_prefix.to_vec(),
                peeled,
                allow_further_peeling: true,
            });
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_host_traversal_charges_distinct_peels_once_and_matches_standalone() {
        let mut budget = SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS);
        let hosts =
            HostMask::from_host(CliticHost::Pronoun).union(HostMask::from_host(CliticHost::Noun));
        let multi = peel_clitics_for_hosts_with_budget(
            "வீட்டிலுமா",
            hosts,
            MAX_CLITIC_LAYERS,
            HARD_MAX_ANALYSES,
            &mut budget,
        )
        .unwrap();

        assert!(!multi.truncated);
        assert_eq!(budget.proposals_used(), 2);
        assert_eq!(budget.states_used(), 3);
        assert_eq!(multi.candidates.len(), 3);
        for entry in &multi.candidates {
            assert!(entry.hosts.contains(CliticHost::Pronoun));
            assert!(entry.hosts.contains(CliticHost::Noun));
        }

        let standalone_pronoun = peel_clitics("வீட்டிலுமா", CliticHost::Pronoun).unwrap();
        let standalone_noun = peel_clitics("வீட்டிலுமா", CliticHost::Noun).unwrap();
        let multi_candidates: Vec<_> = multi.candidates.into_iter().map(|c| c.candidate).collect();
        assert_eq!(multi_candidates, standalone_pronoun.candidates);
        assert_eq!(multi_candidates, standalone_noun.candidates);
    }

    #[test]
    fn multi_host_traversal_preserves_per_host_chain_licensing() {
        // `clitic_oo` licenses both `verb_finite` and `verb_conditional`, whereas inner
        // `clitic_um` licenses `verb_conditional` without `verb_finite`.
        let mut budget = SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS);
        let hosts = HostMask::from_host(CliticHost::VerbFinite)
            .union(HostMask::from_host(CliticHost::VerbConditional));
        let multi = peel_clitics_for_hosts_with_budget(
            "வந்தாலுமோ",
            hosts,
            MAX_CLITIC_LAYERS,
            HARD_MAX_ANALYSES,
            &mut budget,
        )
        .unwrap();

        let one_layer = multi
            .candidates
            .iter()
            .find(|c| c.candidate.clitic_ids() == ["clitic_oo"])
            .expect("expected outer clitic_oo peel");
        assert!(one_layer.hosts.contains(CliticHost::VerbFinite));
        assert!(one_layer.hosts.contains(CliticHost::VerbConditional));

        let two_layers = multi
            .candidates
            .iter()
            .find(|c| c.candidate.clitic_ids() == ["clitic_um", "clitic_oo"])
            .expect("expected inner clitic_um + clitic_oo peel");
        assert!(!two_layers.hosts.contains(CliticHost::VerbFinite));
        assert!(two_layers.hosts.contains(CliticHost::VerbConditional));

        let finite_only = peel_clitics("வந்தாலுமோ", CliticHost::VerbFinite).unwrap();
        assert!(!finite_only
            .candidates
            .iter()
            .any(|c| c.clitic_ids() == ["clitic_um", "clitic_oo"]));
    }

    #[test]
    fn max_candidates_cap_does_not_overcharge_proposal_budget() {
        let mut cap_one = SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS);
        let res_one = peel_clitics_with_budget(
            "வீட்டிலுமா",
            CliticHost::Noun,
            MAX_CLITIC_LAYERS,
            1,
            &mut cap_one,
        )
        .unwrap();
        assert!(res_one.truncated);
        assert_eq!(res_one.candidates.len(), 1);
        assert_eq!(cap_one.proposals_used(), 0);

        let mut cap_two = SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS);
        let res_two = peel_clitics_with_budget(
            "வீட்டிலுமா",
            CliticHost::Noun,
            MAX_CLITIC_LAYERS,
            2,
            &mut cap_two,
        )
        .unwrap();
        assert!(res_two.truncated);
        assert_eq!(res_two.candidates.len(), 2);
        assert_eq!(cap_two.proposals_used(), 1);
    }
}
