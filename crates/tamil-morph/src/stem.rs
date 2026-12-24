//! Conservative single-reading stemming for the shared literary profile.

mod nominal;
pub(crate) mod verb;

use std::borrow::Cow;
use std::collections::BTreeMap;

use tamil_lexicon::LexiconStore;

use crate::clitic::{
    peel_clitics_for_hosts_with_budget, CliticHost, HostMask, PeeledClitic, SearchBudget,
};
use crate::fast_tamil::{
    fast_contains_joiner, fast_is_tamil_token_nfc, fast_normalize_nfc, fast_strip_suffix_nfc,
};
#[cfg(feature = "compound")]
use crate::fast_tamil::{fast_last_unit_nfc, fast_split_uyirmei_nfc};
use crate::lexicon_bridge::{lookup_headword, LexiconBudget, VerbClassResolution};
use crate::{
    tables, MorphError, MorphProfile, PosTag, StemResult, StemSource, HARD_MAX_ANALYSES,
    MAX_CHART_STATES, MAX_CLITIC_LAYERS, MAX_INVERSE_PROPOSALS, MAX_MORPH_INPUT_BYTES,
};

#[derive(Debug)]
struct Reading {
    lemma: String,
    pos: PosTag,
    source: StemSource,
    suffixes: Vec<&'static str>,
    evidence: Evidence,
    specificity: u8,
    /// A classical ending or oblique that the tables mark `analysis_only`.
    analysis_only: bool,
    /// A bare `-ஐ` match that nothing else supports. It must not displace the surface.
    unproven: bool,
}

/// Comparable structural evidence across parts of speech. Specificity only
/// orders proposals within the same part of speech and evidence level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Evidence {
    Tentative,
    Productive,
    Paradigm,
    /// A case-marked noun that also carries a licensed clitic.
    CaseCliticHost,
    /// A finite or conditional verb form that also carries a licensed clitic.
    VerbCliticHost,
    /// An accusative or dative whose clitic shows the doubling that only those cases trigger.
    DoublingCaseHost,
}

impl Reading {
    fn rank(&self) -> (bool, StemSource, std::cmp::Reverse<Evidence>) {
        (
            self.analysis_only,
            self.source,
            std::cmp::Reverse(self.evidence),
        )
    }

    fn verb(reading: verb::VerbReading) -> Self {
        Self {
            analysis_only: reading.is_analysis_only(),
            lemma: reading.lemma,
            pos: PosTag::Verb,
            source: reading.source,
            evidence: verbal_evidence(reading.specificity, &reading.suffixes),
            suffixes: reading.suffixes,
            specificity: reading.specificity,
            unproven: false,
        }
    }

    /// Attach a peeled clitic chain, which counts as evidence for an inflected host.
    fn with_clitics(mut self, clitics: &[PeeledClitic]) -> Self {
        let mut suffixes: Vec<&'static str> = clitics.iter().rev().map(|c| c.form).collect();
        // `த்`/`க்` doubles before a clitic after these cases, never after a bare noun.
        let doubling = clitics.first().is_some_and(PeeledClitic::has_valimigal);
        let case = self
            .suffixes
            .first()
            .and_then(|form| nominal::case_of(form));
        self.evidence = match (self.pos, self.evidence) {
            (PosTag::Noun, _) if doubling && matches!(case, Some("accusative" | "dative")) => {
                Evidence::DoublingCaseHost
            }
            // The vocative `ஏ` is also a clitic, so it does not show that the host is inflected.
            (PosTag::Noun, _) if case.is_some_and(|case| case != "vocative") => {
                Evidence::CaseCliticHost
            }
            (PosTag::Verb, Evidence::Paradigm) => Evidence::VerbCliticHost,
            (_, evidence) => evidence,
        };
        self.unproven &= !doubling;
        self.analysis_only |= clitics.iter().any(|c| c.analysis_only);
        suffixes.append(&mut self.suffixes);
        self.suffixes = suffixes;
        self
    }

    fn within_pos(&self) -> (std::cmp::Reverse<u8>, std::cmp::Reverse<usize>) {
        (
            std::cmp::Reverse(self.specificity),
            std::cmp::Reverse(self.suffixes.len()),
        )
    }
}

/// Return the best-supported citation lemma for a single word.
///
/// The same selector runs in every feature configuration. Inputs larger than
/// 256 UTF-8 bytes are rejected before normalization. The returned strings are
/// owned. A token with a joiner is preserved verbatim.
pub fn morph_stem(
    surface: &str,
    profile: MorphProfile,
    lexicon: Option<&dyn LexiconStore>,
) -> Result<StemResult, MorphError> {
    morph_stem_with_budget(surface, profile, lexicon, &mut LexiconBudget::default())
}

pub(crate) fn morph_stem_with_budget(
    surface: &str,
    profile: MorphProfile,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
) -> Result<StemResult, MorphError> {
    if surface.len() > MAX_MORPH_INPUT_BYTES {
        return Err(MorphError::InputTooLong {
            bytes: surface.len(),
            max_bytes: MAX_MORPH_INPUT_BYTES,
        });
    }
    let has_joiner = fast_contains_joiner(surface);
    let surface_cow = if has_joiner {
        Cow::Borrowed(surface)
    } else {
        fast_normalize_nfc(surface)
    };
    let surface_ref: &str = surface_cow.as_ref();
    let mut search_budget = SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS);
    let reading = if has_joiner || surface_ref.is_empty() || !is_tamil_token(surface_ref) {
        None
    } else {
        select_reading(surface_ref, lexicon, budget, &mut search_budget)?
    };
    let truncated = budget.is_truncated() || search_budget.is_truncated();
    let surface = surface_cow.into_owned();
    Ok(match reading {
        Some(reading) => StemResult {
            changed: reading.lemma != surface,
            surface,
            profile,
            lemma: reading.lemma,
            pos: reading.pos,
            stem_source: reading.source,
            stripped_suffixes: reading.suffixes.into_iter().map(str::to_owned).collect(),
            truncated,
        },
        None => StemResult {
            lemma: surface.clone(),
            surface,
            profile,
            pos: PosTag::Unknown,
            stem_source: StemSource::Passthrough,
            stripped_suffixes: Vec::new(),
            changed: false,
            truncated,
        },
    })
}

#[cfg(feature = "compound")]
#[derive(Debug, Clone)]
pub(crate) struct LightStemCandidate {
    pub(crate) lemma: String,
    pub(crate) pos: PosTag,
    pub(crate) stripped_suffixes: Vec<String>,
}

#[cfg(feature = "compound")]
#[derive(Debug, Clone, Default)]
pub(crate) struct LightStemCandidates {
    pub(crate) primary: Option<LightStemCandidate>,
    pub(crate) tied_top: Vec<LightStemCandidate>,
    pub(crate) clitic_only_ai: Vec<LightStemCandidate>,
}

/// Derive ranked light-stem candidates without performing any `LexiconStore` lookups,
/// sharing `search_budget` across the caller's request.
///
/// Returns `primary` when pack-free resolution is unambiguous, or `tied_top` when
/// `RuleInferred` candidates tie at the top rank and require exact lexicon disambiguation.
#[cfg(feature = "compound")]
pub(crate) fn light_stem_candidates(
    surface: &str,
    search_budget: &mut SearchBudget,
) -> Result<LightStemCandidates, MorphError> {
    if surface.len() > MAX_MORPH_INPUT_BYTES {
        return Err(MorphError::InputTooLong {
            bytes: surface.len(),
            max_bytes: MAX_MORPH_INPUT_BYTES,
        });
    }
    let has_joiner = fast_contains_joiner(surface);
    let normalized_cow = if has_joiner {
        Cow::Borrowed(surface)
    } else {
        fast_normalize_nfc(surface)
    };
    let normalized: &str = normalized_cow.as_ref();
    if has_joiner || normalized.is_empty() || !is_tamil_token(normalized) {
        return Ok(LightStemCandidates::default());
    }
    let mut no_lex_budget = LexiconBudget::default();
    let (candidates, clitic_only_ai) =
        collect_sorted_readings(normalized, None, &mut no_lex_budget, search_budget)?;
    let Some(best) = candidates.first() else {
        return Ok(LightStemCandidates {
            primary: None,
            tied_top: Vec::new(),
            clitic_only_ai,
        });
    };
    let best_rank = best.rank();
    let has_tie = best.source == StemSource::RuleInferred
        && candidates
            .iter()
            .skip(1)
            .take_while(|other| other.rank() == best_rank)
            .any(|other| {
                other.lemma != best.lemma
                    && (other.pos != best.pos || other.within_pos() == best.within_pos())
            });
    let to_candidate = |reading: &Reading| -> Option<LightStemCandidate> {
        if reading.lemma == normalized || reading.suffixes.is_empty() {
            return None;
        }
        Some(LightStemCandidate {
            lemma: reading.lemma.clone(),
            pos: reading.pos,
            stripped_suffixes: reading
                .suffixes
                .iter()
                .copied()
                .map(str::to_owned)
                .collect(),
        })
    };
    if !has_tie {
        return Ok(LightStemCandidates {
            primary: to_candidate(best),
            tied_top: Vec::new(),
            clitic_only_ai,
        });
    }
    let mut tied_top = Vec::new();
    for reading in candidates
        .iter()
        .take_while(|other| other.rank() == best_rank)
    {
        if let Some(cand) = to_candidate(reading) {
            if !tied_top
                .iter()
                .any(|existing: &LightStemCandidate| existing.lemma == cand.lemma)
            {
                tied_top.push(cand);
            }
        }
    }
    Ok(LightStemCandidates {
        primary: None,
        tied_top,
        clitic_only_ai,
    })
}

pub(crate) fn is_tamil_token(surface: &str) -> bool {
    fast_is_tamil_token_nfc(surface)
}

#[cfg(feature = "compound")]
fn ends_with_ai(word: &str) -> bool {
    let Some(last) = fast_last_unit_nfc(word) else {
        return false;
    };
    if last == "\u{0B90}" {
        return true;
    }
    fast_split_uyirmei_nfc(last).is_some_and(|(_, uyir)| uyir == "\u{0B90}")
}

#[cfg(feature = "compound")]
type CliticOnlyAiList = Vec<LightStemCandidate>;
#[cfg(not(feature = "compound"))]
type CliticOnlyAiList = ();

fn collect_sorted_readings(
    surface: &str,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    search_budget: &mut SearchBudget,
) -> Result<(Vec<Reading>, CliticOnlyAiList), MorphError> {
    #[cfg(feature = "compound")]
    let empty_clitic_ai = || Vec::new();
    #[cfg(not(feature = "compound"))]
    let empty_clitic_ai = || ();

    if let Some(reading) = bare_reading(surface, None, lexicon, budget) {
        return Ok((vec![reading], empty_clitic_ai()));
    }
    if tables::protected_root(surface).is_some() {
        return Ok((Vec::new(), empty_clitic_ai()));
    }
    if !search_budget.has_state_budget() {
        search_budget.mark_truncated();
        return Ok((Vec::new(), empty_clitic_ai()));
    }

    const STEM_HOSTS: [CliticHost; 5] = [
        CliticHost::Pronoun,
        CliticHost::VerbConditional,
        CliticHost::VerbFinite,
        CliticHost::VerbNonfinite,
        CliticHost::Noun,
    ];
    let host_mask = HostMask::from_host(CliticHost::Pronoun)
        .union(HostMask::from_host(CliticHost::VerbConditional))
        .union(HostMask::from_host(CliticHost::VerbFinite))
        .union(HostMask::from_host(CliticHost::VerbNonfinite))
        .union(HostMask::from_host(CliticHost::Noun));
    let peeled = peel_clitics_for_hosts_with_budget(
        surface,
        host_mask,
        MAX_CLITIC_LAYERS,
        HARD_MAX_ANALYSES,
        search_budget,
    )?;

    let mut verb_cache: BTreeMap<String, VerbClassResolution> = BTreeMap::new();
    let mut candidates = Vec::new();
    let mut proposal_exhausted = false;
    for reading in readings_for_mask(
        surface,
        None,
        lexicon,
        budget,
        &mut verb_cache,
        search_budget,
    ) {
        if !search_budget.try_propose() {
            proposal_exhausted = true;
            break;
        }
        candidates.push(reading);
    }

    #[cfg(feature = "compound")]
    let mut clitic_only_ai: Vec<LightStemCandidate> = Vec::new();

    if !proposal_exhausted && search_budget.has_proposal_budget() {
        'peels: for entry in peeled
            .candidates
            .into_iter()
            .filter(|entry| !entry.candidate.clitics.is_empty())
        {
            if !search_budget.try_visit_state() {
                break 'peels;
            }
            let split = &entry.candidate;

            #[cfg(feature = "compound")]
            if entry.hosts.contains(CliticHost::Noun) && ends_with_ai(&split.host) {
                let stripped = split.stripped_forms();
                if !clitic_only_ai
                    .iter()
                    .any(|c| c.lemma == split.host && c.stripped_suffixes == stripped)
                {
                    clitic_only_ai.push(LightStemCandidate {
                        lemma: split.host.clone(),
                        pos: PosTag::Noun,
                        stripped_suffixes: stripped,
                    });
                }
            }

            // Run pronoun, noun, and combined verb hosts while preserving exact per-host ordering
            // and bare reading checks.
            let verb_mask = entry.hosts.intersect(
                HostMask::from_host(CliticHost::VerbConditional)
                    .union(HostMask::from_host(CliticHost::VerbFinite))
                    .union(HostMask::from_host(CliticHost::VerbNonfinite)),
            );
            let mut verb_collected = false;

            for host in STEM_HOSTS {
                if !entry.hosts.contains(host) {
                    continue;
                }
                let host_readings = match host {
                    CliticHost::Pronoun => {
                        let mut r = nominal::pronouns(&split.host);
                        if let Some(bare) =
                            bare_reading(&split.host, Some(PosTag::Pronoun), lexicon, budget)
                        {
                            r.push(bare);
                        }
                        r
                    }
                    CliticHost::Noun => {
                        let mut r = nominal::nouns(&split.host, lexicon, budget, search_budget);
                        if let Some(bare) =
                            bare_reading(&split.host, Some(PosTag::Noun), lexicon, budget)
                        {
                            r.push(bare);
                        }
                        r
                    }
                    CliticHost::VerbConditional
                    | CliticHost::VerbFinite
                    | CliticHost::VerbNonfinite => {
                        if verb_collected {
                            continue;
                        }
                        verb_collected = true;
                        verb::readings_for_host_mask(
                            &split.host,
                            verb_mask,
                            lexicon,
                            budget,
                            &mut verb_cache,
                            search_budget,
                        )
                        .into_iter()
                        .map(Reading::verb)
                        .collect()
                    }
                    _ => Vec::new(),
                };
                for reading in host_readings {
                    if !search_budget.try_propose() {
                        break 'peels;
                    }
                    candidates.push(reading.with_clitics(&split.clitics));
                }
            }
        }
    }
    candidates.sort_unstable_by(|left, right| {
        left.rank()
            .cmp(&right.rank())
            .then_with(|| left.pos.cmp(&right.pos))
            .then_with(|| left.within_pos().cmp(&right.within_pos()))
            .then_with(|| left.lemma.cmp(&right.lemma))
            .then_with(|| left.suffixes.cmp(&right.suffixes))
    });
    #[cfg(feature = "compound")]
    return Ok((candidates, clitic_only_ai));
    #[cfg(not(feature = "compound"))]
    Ok((candidates, ()))
}

fn select_reading(
    surface: &str,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    search_budget: &mut SearchBudget,
) -> Result<Option<Reading>, MorphError> {
    let (sorted, _) = collect_sorted_readings(surface, lexicon, budget, search_budget)?;
    let mut candidates = sorted.into_iter();
    let Some(best) = candidates.next() else {
        return Ok(None);
    };
    if best.unproven {
        return Ok(None);
    }
    if best.source == StemSource::RuleInferred
        && candidates
            .take_while(|other| other.rank() == best.rank())
            .any(|other| {
                other.lemma != best.lemma
                    && (other.pos != best.pos || other.within_pos() == best.within_pos())
            })
    {
        return Ok(None);
    }
    Ok(Some(best))
}

fn bare_reading(
    surface: &str,
    expected_pos: Option<PosTag>,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
) -> Option<Reading> {
    if lexicon.is_some() {
        let hit = lookup_headword(surface, expected_pos, lexicon, budget);
        if hit.attested && hit.canonical_match {
            // A pack part of speech without a `PosTag` (such as `DET`) stays `Unknown`.
            return Some(Reading {
                lemma: surface.to_owned(),
                pos: hit.pos_tags.first().copied().unwrap_or(PosTag::Unknown),
                source: StemSource::LexiconVerified,
                suffixes: Vec::new(),
                evidence: Evidence::Paradigm,
                specificity: 0,
                analysis_only: false,
                unproven: false,
            });
        }
    }
    if expected_pos == Some(PosTag::Noun)
        && tables::protected_root(surface).is_some_and(|row| row.text("pos") == Some("noun"))
    {
        return Some(Reading {
            lemma: surface.to_owned(),
            pos: PosTag::Noun,
            source: StemSource::RuleInferred,
            suffixes: Vec::new(),
            evidence: Evidence::Paradigm,
            specificity: 0,
            analysis_only: false,
            unproven: false,
        });
    }
    let (pos, source) = if tables::pronoun(surface).is_some() {
        (PosTag::Pronoun, StemSource::ClosedClass)
    } else if tables::curated_verbs(surface).next().is_some()
        || tables::defective_verbs(surface).next().is_some()
    {
        (PosTag::Verb, StemSource::CuratedVerbTable)
    } else {
        return None;
    };
    if expected_pos.is_some_and(|expected| expected != pos) {
        return None;
    }
    Some(Reading {
        lemma: surface.to_owned(),
        pos,
        source,
        suffixes: Vec::new(),
        evidence: Evidence::Paradigm,
        specificity: 0,
        analysis_only: false,
        unproven: false,
    })
}

fn readings_for_mask(
    surface: &str,
    host: Option<CliticHost>,
    lexicon: Option<&dyn LexiconStore>,
    budget: &mut LexiconBudget,
    verb_cache: &mut BTreeMap<String, VerbClassResolution>,
    search_budget: &mut SearchBudget,
) -> Vec<Reading> {
    let mut matches = Vec::new();
    if host.is_none() || host == Some(CliticHost::Pronoun) {
        matches.extend(nominal::pronouns(surface));
    }
    if host.is_none() || host == Some(CliticHost::Noun) {
        matches.extend(nominal::nouns(surface, lexicon, budget, search_budget));
    }
    let verb_mask = match host {
        None => HostMask::from_host(CliticHost::VerbFinite)
            .union(HostMask::from_host(CliticHost::VerbConditional))
            .union(HostMask::from_host(CliticHost::VerbNonfinite)),
        Some(
            h @ (CliticHost::VerbFinite | CliticHost::VerbConditional | CliticHost::VerbNonfinite),
        ) => HostMask::from_host(h),
        Some(_) => HostMask::empty(),
    };
    if !verb_mask.is_empty() {
        matches.extend(
            verb::readings_for_host_mask(
                surface,
                verb_mask,
                lexicon,
                budget,
                verb_cache,
                search_budget,
            )
            .into_iter()
            .map(Reading::verb),
        );
    }
    matches
}

fn verbal_evidence(specificity: u8, suffixes: &[&str]) -> Evidence {
    // An affirmative imperative ending can also look like a noun plural.
    let bare_imperative = suffixes.first().is_some_and(|suffix| {
        suffixes.len() == 1
            && verb::verb_index()
                .constructions
                .imp_pl_forms
                .contains(suffix)
    });
    if specificity >= 5 && !bare_imperative {
        Evidence::Paradigm
    } else {
        Evidence::Tentative
    }
}

/// Invert a direct suffix boundary or a suffix-initial vowel fused onto the host's mei.
pub(crate) fn strip_suffix(surface: &str, suffix: &str) -> Option<String> {
    fast_strip_suffix_nfc(surface, suffix).map(Cow::into_owned)
}

#[cfg(all(test, feature = "compound"))]
mod tests {
    use super::*;
    use crate::MAX_INVERSE_PROPOSALS;

    #[test]
    fn light_stem_shares_search_budget_and_avoids_overcharging_trivial_inputs() {
        // Trivial closed-class / protected / non-Tamil inputs consume zero states and proposals.
        let mut trivial_budget = SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS);
        assert!(light_stem_candidates("தான்", &mut trivial_budget)
            .unwrap()
            .primary
            .is_none());
        assert!(light_stem_candidates("பூ", &mut trivial_budget)
            .unwrap()
            .primary
            .is_none());
        assert!(light_stem_candidates("hello", &mut trivial_budget)
            .unwrap()
            .primary
            .is_none());
        assert_eq!(trivial_budget.states_used(), 0);
        assert_eq!(trivial_budget.proposals_used(), 0);
        assert!(!trivial_budget.is_truncated());

        // Single multi-host peel avoids repeating clitic traversal per host.
        let mut clitic_budget = SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS);
        let peeled = light_stem_candidates("வீட்டிலுமா", &mut clitic_budget).unwrap();
        assert_eq!(peeled.primary.as_ref().unwrap().lemma, "வீடு");
        assert!(clitic_budget.states_used() <= 6);
        assert!(clitic_budget.proposals_used() <= 6);
        assert!(!clitic_budget.is_truncated());

        // Exhausted state budget propagates truncation cleanly without running extra work.
        let mut exhausted_states = SearchBudget::new(1, MAX_INVERSE_PROPOSALS);
        assert!(exhausted_states.try_visit_state());
        let capped = light_stem_candidates("வீட்டிலுமா", &mut exhausted_states).unwrap();
        assert!(capped.primary.is_none());
        assert!(exhausted_states.is_truncated());
        assert_eq!(exhausted_states.states_used(), 1);

        // Tight proposal cap propagates truncation across multi-host clitic peeling.
        let mut tight_proposals = SearchBudget::new(MAX_CHART_STATES, 1);
        let _ = light_stem_candidates("வீட்டிலுமா", &mut tight_proposals).unwrap();
        assert!(tight_proposals.is_truncated());
        assert_eq!(tight_proposals.proposals_used(), 1);
    }
}

#[cfg(test)]
mod budget_tests {
    use tamil_lexicon::PackRegistry;

    use super::*;

    #[test]
    fn an_exhausted_lookup_budget_is_reported() {
        let registry = PackRegistry::new();
        let profile = MorphProfile::default();
        let word = "வீட்டில்";
        let mut empty = LexiconBudget::new(0);
        let capped = morph_stem_with_budget(word, profile, Some(&registry), &mut empty).unwrap();
        assert!(capped.truncated);
        assert!(
            !morph_stem(word, profile, Some(&registry))
                .unwrap()
                .truncated
        );
    }
}
