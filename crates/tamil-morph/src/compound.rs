//! Bounded recursive compound splitting and original-surface break projection (`senthamizh-v1`).
//!
//! Composes `tamil_punarchi::punarchi_split_candidates` with canonical exact
//! `LexiconStore` attestation (`lexicon_bridge`), right-constituent light stemming
//! (`stem`), bounded both-side recursion, deterministic deduplication/ranking, and
//! original NFC byte/written-unit span projection.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use tamil_lexicon::LexiconStore;
use tamil_punarchi::{punarchi_split_candidates, AlterationKind, PunarchiProfile, SplitCandidate};

use crate::clitic::{peel_clitics_for_hosts_with_budget, CliticHost, HostMask, SearchBudget};
use crate::fast_tamil::{
    fast_contains_joiner, fast_is_mei_nfc, fast_is_tamil_token_nfc, fast_last_unit_nfc,
    fast_normalize_nfc, fast_split_uyirmei_nfc, FastLetters,
};
use crate::lexicon_bridge::{lookup_headword, HeadwordMatch, LexiconBudget};
use crate::stem::{light_stem_candidates, strip_suffix, LightStemCandidate, LightStemCandidates};
use crate::{
    tables, CompoundBoundary, CompoundConstituent, CompoundOptions, CompoundSplit,
    CompoundSplitResult, MorphError, PosTag, HARD_MAX_ANALYSES, HARD_MAX_COMPOUND_DEPTH,
    MAX_CHART_STATES, MAX_CLITIC_LAYERS, MAX_INVERSE_PROPOSALS, MAX_LEXICON_LOOKUPS,
    MAX_MORPH_INPUT_BYTES, MAX_PUNARCHI_JOINS,
};

#[derive(Debug, Clone, Copy)]
struct UnitSpan {
    start_byte: usize,
    end_byte: usize,
}

fn collect_units(surface: &str) -> Vec<UnitSpan> {
    let mut out = Vec::with_capacity((surface.len() / 3).max(4));
    let mut offset = 0usize;
    for text in FastLetters::new(surface) {
        let end = offset + text.len();
        out.push(UnitSpan {
            start_byte: offset,
            end_byte: end,
        });
        offset = end;
    }
    out
}

#[inline]
fn with_unit_texts<R>(s: &str, f: impl FnOnce(&[&str]) -> R) -> R {
    let mut stack = [""; 96];
    let mut count = 0usize;
    let mut it = FastLetters::new(s);
    while let Some(u) = it.next() {
        if count < stack.len() {
            stack[count] = u;
            count += 1;
        } else {
            let mut heap = Vec::with_capacity(count + 16);
            heap.extend_from_slice(&stack);
            heap.push(u);
            heap.extend(it);
            return f(&heap);
        }
    }
    f(&stack[..count])
}

fn is_vallinam_mei(unit: &str) -> bool {
    matches!(
        unit,
        "\u{0B95}\u{0BCD}" | "\u{0B9A}\u{0BCD}" | "\u{0BA4}\u{0BCD}" | "\u{0BAA}\u{0BCD}"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LeftProjection {
    Exact,
    FinalFusion,
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RightProjection {
    Exact,
    ValimigalPrefix,
    InitialFusion,
    Blocked,
}

#[derive(Debug, Clone)]
struct BoundaryAlignment {
    left_end_unit: usize,
    right_start_unit: usize,
    projectable_break: bool,
    break_unit: Option<usize>,
    left_proj: LeftProjection,
    right_proj: RightProjection,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct RawConstituent {
    lemma: Rc<str>,
    pos: Option<PosTag>,
    lexicon_verified: bool,
    inflection_stripped: Rc<[String]>,
    start_unit: usize,
    end_unit: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct RawBoundary {
    rule_id: Rc<str>,
    sutra: u16,
    is_poetic: bool,
    projectable_break: bool,
    break_unit: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct RawSplit {
    constituents: Vec<RawConstituent>,
    boundaries: Vec<RawBoundary>,
}

impl RawSplit {
    #[inline]
    fn all_verified(&self) -> bool {
        self.constituents.iter().all(|c| c.lexicon_verified)
    }

    #[inline]
    fn is_valid_for_units(&self, units: &[UnitSpan], surface: &str) -> bool {
        for part in &self.constituents {
            if part.start_unit >= part.end_unit || part.end_unit > units.len() {
                return false;
            }
            let start_byte = units[part.start_unit].start_byte;
            let end_byte = units[part.end_unit - 1].end_byte;
            if surface.get(start_byte..end_byte).is_none() {
                return false;
            }
        }
        for b in &self.boundaries {
            if b.projectable_break {
                let Some(unit) = b.break_unit else {
                    return false;
                };
                if units.get(unit).is_none() {
                    return false;
                }
            }
        }
        true
    }

    fn to_public(&self, units: &[UnitSpan], surface: &str) -> Option<CompoundSplit> {
        let mut constituents = Vec::with_capacity(self.constituents.len());
        for part in &self.constituents {
            if part.start_unit >= part.end_unit || part.end_unit > units.len() {
                return None;
            }
            let start_byte = units[part.start_unit].start_byte;
            let end_byte = units[part.end_unit - 1].end_byte;
            let slice = surface.get(start_byte..end_byte)?;
            constituents.push(CompoundConstituent {
                lemma: part.lemma.as_ref().to_owned(),
                surface: slice.to_owned(),
                pos: part.pos,
                lexicon_verified: part.lexicon_verified,
                inflection_stripped: part.inflection_stripped.as_ref().to_vec(),
                start_byte,
                end_byte,
                start_unit: part.start_unit,
                end_unit: part.end_unit,
            });
        }

        let mut boundaries = Vec::with_capacity(self.boundaries.len());
        for (idx, b) in self.boundaries.iter().enumerate() {
            let (projectable_break, break_byte, break_unit) = if b.projectable_break {
                let unit = b.break_unit?;
                let left = &constituents[idx];
                let right = &constituents[idx + 1];
                let span = units.get(unit)?;
                if left.end_unit != unit || right.start_unit != unit {
                    (false, None, None)
                } else {
                    (true, Some(span.start_byte), Some(unit))
                }
            } else {
                (false, None, None)
            };
            boundaries.push(CompoundBoundary {
                rule_id: b.rule_id.as_ref().to_owned(),
                sutra: b.sutra,
                projectable_break,
                break_byte,
                break_unit,
            });
        }

        let all_lexicon_verified = constituents.iter().all(|c| c.lexicon_verified);
        Some(CompoundSplit {
            constituents,
            boundaries,
            all_lexicon_verified,
        })
    }
}

type ResolvedLeft = (Rc<str>, Option<PosTag>, bool);
type ResolvedRight = (Rc<str>, Option<PosTag>, bool, Rc<[String]>);

#[derive(Debug, Clone)]
struct PreparedCandidate {
    first_rc: Rc<str>,
    second_rc: Rc<str>,
    rule_id_rc: Rc<str>,
    sutra: u16,
    is_poetic: bool,
    align: BoundaryAlignment,
    l_units_len: usize,
    r_units_len: usize,
    can_left: bool,
    can_right: bool,
    left: Option<ResolvedLeft>,
    right: Option<ResolvedRight>,
}

fn projection_penalty(align: &BoundaryAlignment) -> u8 {
    let l_pen = u8::from(align.left_proj != LeftProjection::Exact);
    let r_pen = u8::from(!matches!(
        align.right_proj,
        RightProjection::Exact | RightProjection::ValimigalPrefix
    ));
    l_pen + r_pen
}

fn is_bare_accusative_like_on_host(host: &str, lemma: &str) -> bool {
    let Some(last_unit) = fast_last_unit_nfc(host) else {
        return false;
    };
    if last_unit == "\u{0B90}" {
        return host.strip_suffix("\u{0B90}") == Some(lemma);
    }
    let Some((mei, uyir)) = fast_split_uyirmei_nfc(last_unit) else {
        return false;
    };
    if uyir != "\u{0B90}" {
        return false;
    }
    let prefix = &host[..host.len() - last_unit.len()];
    // Direct `mei + ஐ` fusion with no oblique doubling, glide insertion, or stem restoration.
    lemma.len() == prefix.len() + mei.len() && lemma.starts_with(prefix) && lemma.ends_with(&mei)
}

fn is_bare_accusative_like(underlying: &str, cand: &LightStemCandidate) -> bool {
    cand.stripped_suffixes.as_slice() == ["\u{0B90}"]
        && is_bare_accusative_like_on_host(underlying, &cand.lemma)
}

fn matching_bare_accusative_clitic_host<'b>(
    cand: &LightStemCandidate,
    clitic_only_ai: &'b [LightStemCandidate],
) -> Option<&'b LightStemCandidate> {
    if cand.stripped_suffixes.len() < 2
        || cand.stripped_suffixes.last().map(String::as_str) != Some("\u{0B90}")
    {
        return None;
    }
    let outer = &cand.stripped_suffixes[..cand.stripped_suffixes.len() - 1];
    let clitic_cand = clitic_only_ai
        .iter()
        .find(|c| c.stripped_suffixes.as_slice() == outer)?;
    is_bare_accusative_like_on_host(&clitic_cand.lemma, &cand.lemma).then_some(clitic_cand)
}

fn looks_like_kal_or_kkal_inflected(s: &str) -> bool {
    s.starts_with("\u{0B95}\u{0BB3}") || s.starts_with("\u{0B95}\u{0BCD}\u{0B95}\u{0BB3}")
}

fn is_clitic_form(form: &str) -> bool {
    tables::CLITIC
        .iter()
        .any(|row| row.text("form") == Some(form))
}

type SharedRawSplits = Rc<Vec<RawSplit>>;
type NodeDepthSlots = [Option<SharedRawSplits>; 3];

struct CompoundEngine<'a> {
    poetic: bool,
    lexicon: Option<&'a dyn LexiconStore>,
    lexicon_budget: LexiconBudget,
    search_budget: SearchBudget,
    punarchi_calls: usize,
    punarchi_truncated: bool,
    lexicon_cache: HashMap<String, HeadwordMatch>,
    split_cache: HashMap<String, Rc<Vec<SplitCandidate>>>,
    stem_cache: HashMap<String, Rc<LightStemCandidates>>,
    prepared_cache: [HashMap<String, Rc<Vec<PreparedCandidate>>>; 2],
    node_cache: [HashMap<String, NodeDepthSlots>; 4],
    empty_splits: Rc<Vec<SplitCandidate>>,
    empty_raw_splits: SharedRawSplits,
    empty_infl: Rc<[String]>,
}

impl<'a> CompoundEngine<'a> {
    fn new(poetic: bool, lexicon: Option<&'a dyn LexiconStore>) -> Self {
        Self {
            poetic,
            lexicon,
            lexicon_budget: LexiconBudget::new(MAX_LEXICON_LOOKUPS),
            search_budget: SearchBudget::new(MAX_CHART_STATES, MAX_INVERSE_PROPOSALS),
            punarchi_calls: 0,
            punarchi_truncated: false,
            lexicon_cache: HashMap::new(),
            split_cache: HashMap::new(),
            stem_cache: HashMap::new(),
            prepared_cache: [HashMap::new(), HashMap::new()],
            node_cache: [
                HashMap::new(),
                HashMap::new(),
                HashMap::new(),
                HashMap::new(),
            ],
            empty_splits: Rc::new(Vec::new()),
            empty_raw_splits: Rc::new(Vec::new()),
            empty_infl: Rc::from([]),
        }
    }

    #[inline]
    fn node_cache_get(
        &self,
        surface: &str,
        is_rightmost: bool,
        max_parts: usize,
        verified_only: bool,
    ) -> Option<&Rc<Vec<RawSplit>>> {
        let bucket = usize::from(is_rightmost) * 2 + usize::from(verified_only);
        let slot = max_parts.checked_sub(2)?;
        self.node_cache[bucket]
            .get(surface)
            .and_then(|arr| arr.get(slot))
            .and_then(Option::as_ref)
    }

    #[inline]
    fn node_cache_insert(
        &mut self,
        surface: &str,
        is_rightmost: bool,
        max_parts: usize,
        verified_only: bool,
        val: Rc<Vec<RawSplit>>,
    ) {
        let bucket = usize::from(is_rightmost) * 2 + usize::from(verified_only);
        if let Some(slot) = max_parts.checked_sub(2) {
            if slot < 3 {
                if let Some(arr) = self.node_cache[bucket].get_mut(surface) {
                    arr[slot] = Some(val);
                } else {
                    let mut arr = [None, None, None];
                    arr[slot] = Some(val);
                    self.node_cache[bucket].insert(surface.to_owned(), arr);
                }
            }
        }
    }

    fn is_budget_truncated(&self) -> bool {
        self.punarchi_truncated
            || self.lexicon_budget.is_truncated()
            || self.search_budget.is_truncated()
    }

    fn lookup_canonical(&mut self, word: &str) -> (bool, Option<PosTag>) {
        if self.lexicon.is_none() {
            return (false, None);
        }
        if let Some(hit) = self.lexicon_cache.get(word) {
            let verified = hit.attested && hit.canonical_match;
            let pos = if verified {
                hit.pos_tags.first().copied()
            } else {
                None
            };
            return (verified, pos);
        }
        let hit = lookup_headword(word, None, self.lexicon, &mut self.lexicon_budget);
        let verified = hit.attested && hit.canonical_match;
        let pos = if verified {
            hit.pos_tags.first().copied()
        } else {
            None
        };
        self.lexicon_cache.insert(word.to_owned(), hit);
        (verified, pos)
    }

    fn stem_word_light(&mut self, word: &str) -> Result<Rc<LightStemCandidates>, MorphError> {
        if let Some(cached) = self.stem_cache.get(word) {
            return Ok(Rc::clone(cached));
        }
        let res = Rc::new(light_stem_candidates(word, &mut self.search_budget)?);
        self.stem_cache.insert(word.to_owned(), Rc::clone(&res));
        Ok(res)
    }

    fn split_candidates(&mut self, word: &str) -> Rc<Vec<SplitCandidate>> {
        if let Some(cached) = self.split_cache.get(word) {
            return Rc::clone(cached);
        }
        let mut it = FastLetters::new(word);
        if it.next().is_none() || it.next().is_none() {
            return Rc::clone(&self.empty_splits);
        }
        if self.punarchi_calls >= MAX_PUNARCHI_JOINS {
            self.punarchi_truncated = true;
            return Rc::clone(&self.empty_splits);
        }
        self.punarchi_calls += 1;
        let cands = Rc::new(
            punarchi_split_candidates(word, PunarchiProfile::NannoolV1, self.poetic)
                .unwrap_or_default(),
        );
        self.split_cache.insert(word.to_owned(), Rc::clone(&cands));
        cands
    }

    fn strip_outer_suffixes_to_kal(
        &mut self,
        second: &str,
        outer_suffixes: &[String],
        plural_suffix: &str,
    ) -> Result<bool, MorphError> {
        let is_kal_base = |rem: &str| {
            rem == "\u{0B95}\u{0BB3}\u{0BCD}"
                || (plural_suffix == "\u{0B95}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}"
                    && rem == "\u{0B95}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}")
        };
        if outer_suffixes.is_empty() {
            return Ok(is_kal_base(second));
        }

        let clitic_prefix_len = outer_suffixes
            .iter()
            .take_while(|s| is_clitic_form(s.as_str()))
            .count()
            .min(MAX_CLITIC_LAYERS);
        let mut rem = if clitic_prefix_len > 0 {
            let peeled = peel_clitics_for_hosts_with_budget(
                second,
                HostMask::from_host(CliticHost::Noun),
                clitic_prefix_len,
                HARD_MAX_ANALYSES,
                &mut self.search_budget,
            )?;
            let expected_clitics: Vec<&str> = outer_suffixes[..clitic_prefix_len]
                .iter()
                .map(String::as_str)
                .collect();
            let Some(matched) = peeled.candidates.into_iter().find(|entry| {
                entry.candidate.clitics.len() == expected_clitics.len()
                    && entry
                        .candidate
                        .clitics
                        .iter()
                        .rev()
                        .map(|c| c.form)
                        .eq(expected_clitics.iter().copied())
            }) else {
                return Ok(false);
            };
            matched.candidate.host
        } else {
            second.to_owned()
        };

        for suffix in &outer_suffixes[clitic_prefix_len..] {
            let Some(next) = strip_suffix(&rem, suffix) else {
                return Ok(false);
            };
            rem = next;
        }
        Ok(is_kal_base(&rem))
    }

    /// Resolve `-கள்`/`-க்கள்` (+ optional case/clitic) plural suffix vs seeded noun `கள்` at the
    /// full-word or rightmost boundary.
    fn is_licensed_kal_plural_boundary(
        &mut self,
        full_or_rightmost: &str,
        units: &[&str],
        cand: &SplitCandidate,
    ) -> Result<bool, MorphError> {
        if !looks_like_kal_or_kkal_inflected(&cand.second) {
            return Ok(false);
        }
        let stem_cands = self.stem_word_light(full_or_rightmost)?;
        let boundary_at_plural = with_unit_texts(&cand.second, |tail_units| {
            let matches_surface_tail = |start_idx: usize| -> bool {
                start_idx + tail_units.len() == units.len() && units[start_idx..] == *tail_units
            };
            if let Some(exact_start) = units.len().checked_sub(tail_units.len()) {
                (cand.split_unit == exact_start && matches_surface_tail(exact_start))
                    || exact_start.checked_sub(1).is_some_and(|pre_start| {
                        cand.split_unit == pre_start
                            && matches!(units[pre_start], "\u{0B99}\u{0BCD}" | "\u{0B95}\u{0BCD}")
                            && matches_surface_tail(exact_start)
                    })
            } else {
                false
            }
        });

        let check_one = |engine: &mut Self,
                         stem: &LightStemCandidate,
                         allow_surface_boundary: bool|
         -> Result<bool, MorphError> {
            if stem.pos != PosTag::Noun {
                return Ok(false);
            }
            let Some((plural_suffix, outer_suffixes)) = stem.stripped_suffixes.split_last() else {
                return Ok(false);
            };
            if plural_suffix != "\u{0B95}\u{0BB3}\u{0BCD}"
                && plural_suffix != "\u{0B95}\u{0BCD}\u{0B95}\u{0BB3}\u{0BCD}"
            {
                return Ok(false);
            }
            if !engine.strip_outer_suffixes_to_kal(&cand.second, outer_suffixes, plural_suffix)? {
                return Ok(false);
            }
            Ok(cand.first == stem.lemma || (allow_surface_boundary && boundary_at_plural))
        };

        if let Some(ref primary) = stem_cands.primary {
            return check_one(self, primary, true);
        }
        for tied in &stem_cands.tied_top {
            if check_one(self, tied, false)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn resolve_leaf_left(&mut self, lemma_rc: &Rc<str>) -> ResolvedLeft {
        if self.lexicon.is_none() {
            return (Rc::clone(lemma_rc), None, false);
        }
        let (verified, pos) = self.lookup_canonical(lemma_rc);
        (Rc::clone(lemma_rc), pos, verified)
    }

    fn resolve_leaf_right(
        &mut self,
        underlying_rc: &Rc<str>,
        allow_light_stem: bool,
    ) -> Result<ResolvedRight, MorphError> {
        let underlying: &str = underlying_rc;
        let (verified, pos) = self.lookup_canonical(underlying);
        if verified || !allow_light_stem {
            return Ok((
                Rc::clone(underlying_rc),
                pos,
                verified,
                Rc::clone(&self.empty_infl),
            ));
        }
        let stem = self.stem_word_light(underlying)?;
        if self.lexicon.is_some() {
            // Prefer exact canonical attested noun + outer clitic over any inner accusative
            // or unattested stem (matching standalone `morph_stem` Paradigm precedence).
            for clitic_cand in &stem.clitic_only_ai {
                let (clitic_verified, clitic_pos) = self.lookup_canonical(&clitic_cand.lemma);
                if clitic_verified {
                    return Ok((
                        Rc::from(clitic_cand.lemma.as_str()),
                        clitic_pos,
                        true,
                        Rc::from(clitic_cand.stripped_suffixes.as_slice()),
                    ));
                }
            }
            if let Some(ref cand) = stem.primary {
                let (stem_verified, stem_pos) = self.lookup_canonical(&cand.lemma);
                if !stem_verified {
                    if let Some(clitic_cand) =
                        matching_bare_accusative_clitic_host(cand, &stem.clitic_only_ai)
                    {
                        return Ok((
                            Rc::from(clitic_cand.lemma.as_str()),
                            None,
                            false,
                            Rc::from(clitic_cand.stripped_suffixes.as_slice()),
                        ));
                    }
                    if is_bare_accusative_like(underlying, cand) {
                        return Ok((
                            Rc::clone(underlying_rc),
                            None,
                            false,
                            Rc::clone(&self.empty_infl),
                        ));
                    }
                }
                return Ok((
                    Rc::from(cand.lemma.as_str()),
                    stem_pos,
                    stem_verified,
                    Rc::from(cand.stripped_suffixes.as_slice()),
                ));
            }
            for cand in &stem.tied_top {
                let (stem_verified, stem_pos) = self.lookup_canonical(&cand.lemma);
                if stem_verified {
                    return Ok((
                        Rc::from(cand.lemma.as_str()),
                        stem_pos,
                        true,
                        Rc::from(cand.stripped_suffixes.as_slice()),
                    ));
                }
            }
            if let Some(clitic_cand) = stem.clitic_only_ai.first() {
                return Ok((
                    Rc::from(clitic_cand.lemma.as_str()),
                    None,
                    false,
                    Rc::from(clitic_cand.stripped_suffixes.as_slice()),
                ));
            }
            return Ok((
                Rc::clone(underlying_rc),
                None,
                false,
                Rc::clone(&self.empty_infl),
            ));
        }

        if let Some(ref cand) = stem.primary {
            if let Some(clitic_cand) =
                matching_bare_accusative_clitic_host(cand, &stem.clitic_only_ai)
            {
                return Ok((
                    Rc::from(clitic_cand.lemma.as_str()),
                    None,
                    false,
                    Rc::from(clitic_cand.stripped_suffixes.as_slice()),
                ));
            }
            if is_bare_accusative_like(underlying, cand) {
                return Ok((
                    Rc::clone(underlying_rc),
                    None,
                    false,
                    Rc::clone(&self.empty_infl),
                ));
            }
            return Ok((
                Rc::from(cand.lemma.as_str()),
                None,
                false,
                Rc::from(cand.stripped_suffixes.as_slice()),
            ));
        }
        if stem.tied_top.is_empty() {
            if let Some(clitic_cand) = stem.clitic_only_ai.first() {
                return Ok((
                    Rc::from(clitic_cand.lemma.as_str()),
                    None,
                    false,
                    Rc::from(clitic_cand.stripped_suffixes.as_slice()),
                ));
            }
        }
        Ok((
            Rc::clone(underlying_rc),
            None,
            false,
            Rc::clone(&self.empty_infl),
        ))
    }

    fn split_node(
        &mut self,
        surface: &str,
        is_rightmost: bool,
        max_parts: usize,
        verified_only: bool,
    ) -> Result<Rc<Vec<RawSplit>>, MorphError> {
        if max_parts < 2 {
            return Ok(Rc::clone(&self.empty_raw_splits));
        }
        if let Some(cached) = self.node_cache_get(surface, is_rightmost, max_parts, verified_only) {
            return Ok(Rc::clone(cached));
        }
        if !self.search_budget.try_visit_state() {
            return Ok(Rc::clone(&self.empty_raw_splits));
        }
        let n = FastLetters::new(surface).count();
        if n < 2 {
            return Ok(Rc::clone(&self.empty_raw_splits));
        }

        // Cache level-1 split candidates, alignments, and resolved leaves per `(surface, is_rightmost)`
        // so fallback search shares both proposal budget and already-evaluated candidate work.
        let prep_bucket = usize::from(is_rightmost);
        let mut needs_insert = false;
        let mut prepared = if let Some(cached) = self.prepared_cache[prep_bucket].get(surface) {
            if cached.is_empty()
                || cached
                    .iter()
                    .all(|item| item.left.is_some() && item.right.is_some())
            {
                Rc::clone(cached)
            } else {
                needs_insert = true;
                self.prepared_cache[prep_bucket]
                    .remove(surface)
                    .expect("just checked key exists")
            }
        } else {
            needs_insert = true;
            let candidates = self.split_candidates(surface);
            if candidates.is_empty() {
                let empty_prep = Rc::new(Vec::new());
                self.prepared_cache[prep_bucket].insert(surface.to_owned(), empty_prep);
                self.node_cache_insert(
                    surface,
                    is_rightmost,
                    max_parts,
                    verified_only,
                    Rc::clone(&self.empty_raw_splits),
                );
                return Ok(Rc::clone(&self.empty_raw_splits));
            }
            with_unit_texts(
                surface,
                |units| -> Result<Rc<Vec<PreparedCandidate>>, MorphError> {
                    let mut built = Vec::with_capacity(candidates.len());
                    let mut seen_pairs: HashSet<(&str, &str)> =
                        HashSet::with_capacity(candidates.len());
                    for cand in candidates.iter() {
                        if seen_pairs.insert((cand.first.as_str(), cand.second.as_str()))
                            && !self.search_budget.try_propose()
                        {
                            break;
                        }
                        if is_rightmost
                            && self.is_licensed_kal_plural_boundary(surface, units, cand)?
                        {
                            continue;
                        }
                        let (align, l_units_len, r_units_len) =
                            align_boundary(surface, units, cand);
                        let can_left =
                            align.left_proj != LeftProjection::Blocked && l_units_len >= 2;
                        let can_right =
                            align.right_proj != RightProjection::Blocked && r_units_len >= 2;
                        let first_rc: Rc<str> = Rc::from(cand.first.as_str());
                        let second_rc: Rc<str> = Rc::from(cand.second.as_str());
                        let rule_id_rc: Rc<str> = Rc::from(cand.rule_id.as_str());
                        let is_poetic = tamil_punarchi::tables::rule_by_id(&cand.rule_id)
                            .is_some_and(|r| r.poetic);
                        built.push(PreparedCandidate {
                            first_rc,
                            second_rc,
                            rule_id_rc,
                            sutra: cand.sutra,
                            is_poetic,
                            align,
                            l_units_len,
                            r_units_len,
                            can_left,
                            can_right,
                            left: None,
                            right: None,
                        });
                    }
                    Ok(Rc::new(built))
                },
            )?
        };

        if prepared.is_empty() {
            if needs_insert {
                self.prepared_cache[prep_bucket].insert(surface.to_owned(), prepared);
            }
            self.node_cache_insert(
                surface,
                is_rightmost,
                max_parts,
                verified_only,
                Rc::clone(&self.empty_raw_splits),
            );
            return Ok(Rc::clone(&self.empty_raw_splits));
        }

        struct ActiveCandidate {
            index: usize,
            unverified_sides: usize,
            proj_penalty: u8,
        }

        let mut active = Vec::with_capacity(prepared.len());
        if !needs_insert {
            for (idx, item) in prepared.iter().enumerate() {
                let l_verified = item.left.as_ref().expect("left leaf resolved").2;
                if verified_only && !l_verified && (max_parts == 2 || !item.can_left) {
                    continue;
                }
                let r_verified = item.right.as_ref().expect("right leaf resolved").2;
                let unverified_sides = usize::from(!l_verified) + usize::from(!r_verified);
                if verified_only {
                    if max_parts == 2 && unverified_sides > 0 {
                        continue;
                    }
                    if max_parts == 3 && unverified_sides >= 2 {
                        continue;
                    }
                    if unverified_sides == 2 && (!item.can_left || !item.can_right) {
                        continue;
                    }
                    if !l_verified && !item.can_left {
                        continue;
                    }
                    if !r_verified && !item.can_right {
                        continue;
                    }
                }
                active.push(ActiveCandidate {
                    index: idx,
                    unverified_sides,
                    proj_penalty: projection_penalty(&item.align),
                });
            }
        } else {
            let prep_mut = Rc::make_mut(&mut prepared);
            for (idx, item) in prep_mut.iter_mut().enumerate() {
                if item.left.is_none() {
                    item.left = Some(self.resolve_leaf_left(&item.first_rc));
                }
                let l_verified = item.left.as_ref().expect("left leaf resolved").2;

                if verified_only && !l_verified && (max_parts == 2 || !item.can_left) {
                    continue;
                }

                if item.right.is_none() {
                    item.right = Some(self.resolve_leaf_right(&item.second_rc, is_rightmost)?);
                }
                let r_verified = item.right.as_ref().expect("right leaf resolved").2;
                let unverified_sides = usize::from(!l_verified) + usize::from(!r_verified);

                if verified_only {
                    if max_parts == 2 && unverified_sides > 0 {
                        continue;
                    }
                    if max_parts == 3 && unverified_sides >= 2 {
                        continue;
                    }
                    if unverified_sides == 2 && (!item.can_left || !item.can_right) {
                        continue;
                    }
                    if !l_verified && !item.can_left {
                        continue;
                    }
                    if !r_verified && !item.can_right {
                        continue;
                    }
                }

                active.push(ActiveCandidate {
                    index: idx,
                    unverified_sides,
                    proj_penalty: projection_penalty(&item.align),
                });
            }
            self.prepared_cache[prep_bucket].insert(surface.to_owned(), Rc::clone(&prepared));
        }

        if verified_only || self.lexicon.is_some() {
            active.sort_by_key(|entry| (entry.unverified_sides, entry.proj_penalty));
        }

        let mut results: Vec<RawSplit> = Vec::new();
        let mut seen_splits: HashMap<u64, usize> = if max_parts >= 3 {
            HashMap::with_capacity(prepared.len() * 2)
        } else {
            HashMap::new()
        };

        for entry in active {
            let item = &prepared[entry.index];
            let (ref l_lemma, l_pos, l_verified) = *item.left.as_ref().expect("left leaf resolved");
            let (ref r_lemma, r_pos, r_verified, ref r_infl) =
                *item.right.as_ref().expect("right leaf resolved");

            let two_part = RawSplit {
                constituents: vec![
                    RawConstituent {
                        lemma: Rc::clone(l_lemma),
                        pos: l_pos,
                        lexicon_verified: l_verified,
                        inflection_stripped: Rc::clone(&self.empty_infl),
                        start_unit: 0,
                        end_unit: item.align.left_end_unit,
                    },
                    RawConstituent {
                        lemma: Rc::clone(r_lemma),
                        pos: r_pos,
                        lexicon_verified: r_verified,
                        inflection_stripped: Rc::clone(r_infl),
                        start_unit: item.align.right_start_unit,
                        end_unit: n,
                    },
                ],
                boundaries: vec![RawBoundary {
                    rule_id: Rc::clone(&item.rule_id_rc),
                    sutra: item.sutra,
                    is_poetic: item.is_poetic,
                    projectable_break: item.align.projectable_break,
                    break_unit: item.align.break_unit,
                }],
            };

            if !verified_only || two_part.all_verified() {
                if max_parts >= 3 {
                    push_unique_raw_split(&mut results, &mut seen_splits, two_part);
                } else {
                    results.push(two_part);
                }
            }

            if max_parts < 3 {
                continue;
            }

            let mut left_splits: Vec<RawSplit> = Vec::new();
            let mut right_splits: Vec<RawSplit> = Vec::new();

            if verified_only {
                match (l_verified, r_verified) {
                    (true, true) => {
                        if item.can_left {
                            for ls in self
                                .split_node(&item.first_rc, false, max_parts - 1, true)?
                                .iter()
                            {
                                if let Some(proj) = project_left_split(
                                    ls,
                                    item.align.left_proj,
                                    item.l_units_len,
                                    item.align.left_end_unit,
                                ) {
                                    left_splits.push(proj);
                                }
                            }
                        }
                        if item.can_right {
                            for rs in self
                                .split_node(&item.second_rc, is_rightmost, max_parts - 1, true)?
                                .iter()
                            {
                                if let Some(proj) = project_right_split(
                                    rs,
                                    item.align.right_proj,
                                    item.align.right_start_unit,
                                    item.align.left_end_unit,
                                ) {
                                    right_splits.push(proj);
                                }
                            }
                        }
                    }
                    (true, false) => {
                        if item.can_right {
                            for rs in self
                                .split_node(&item.second_rc, is_rightmost, max_parts - 1, true)?
                                .iter()
                            {
                                if let Some(proj) = project_right_split(
                                    rs,
                                    item.align.right_proj,
                                    item.align.right_start_unit,
                                    item.align.left_end_unit,
                                ) {
                                    right_splits.push(proj);
                                }
                            }
                        }
                        if item.can_left && max_parts >= 4 && !right_splits.is_empty() {
                            for ls in self
                                .split_node(&item.first_rc, false, max_parts - 2, true)?
                                .iter()
                            {
                                if let Some(proj) = project_left_split(
                                    ls,
                                    item.align.left_proj,
                                    item.l_units_len,
                                    item.align.left_end_unit,
                                ) {
                                    left_splits.push(proj);
                                }
                            }
                        }
                    }
                    (false, true) => {
                        if item.can_left {
                            for ls in self
                                .split_node(&item.first_rc, false, max_parts - 1, true)?
                                .iter()
                            {
                                if let Some(proj) = project_left_split(
                                    ls,
                                    item.align.left_proj,
                                    item.l_units_len,
                                    item.align.left_end_unit,
                                ) {
                                    left_splits.push(proj);
                                }
                            }
                        }
                        if item.can_right && max_parts >= 4 && !left_splits.is_empty() {
                            for rs in self
                                .split_node(&item.second_rc, is_rightmost, max_parts - 2, true)?
                                .iter()
                            {
                                if let Some(proj) = project_right_split(
                                    rs,
                                    item.align.right_proj,
                                    item.align.right_start_unit,
                                    item.align.left_end_unit,
                                ) {
                                    right_splits.push(proj);
                                }
                            }
                        }
                    }
                    (false, false) => {
                        // max_parts == 4 and both can_left && can_right are true.
                        if item.l_units_len <= item.r_units_len {
                            for ls in self.split_node(&item.first_rc, false, 2, true)?.iter() {
                                if let Some(proj) = project_left_split(
                                    ls,
                                    item.align.left_proj,
                                    item.l_units_len,
                                    item.align.left_end_unit,
                                ) {
                                    left_splits.push(proj);
                                }
                            }
                            if !left_splits.is_empty() {
                                for rs in self
                                    .split_node(&item.second_rc, is_rightmost, 2, true)?
                                    .iter()
                                {
                                    if let Some(proj) = project_right_split(
                                        rs,
                                        item.align.right_proj,
                                        item.align.right_start_unit,
                                        item.align.left_end_unit,
                                    ) {
                                        right_splits.push(proj);
                                    }
                                }
                            }
                        } else {
                            for rs in self
                                .split_node(&item.second_rc, is_rightmost, 2, true)?
                                .iter()
                            {
                                if let Some(proj) = project_right_split(
                                    rs,
                                    item.align.right_proj,
                                    item.align.right_start_unit,
                                    item.align.left_end_unit,
                                ) {
                                    right_splits.push(proj);
                                }
                            }
                            if !right_splits.is_empty() {
                                for ls in self.split_node(&item.first_rc, false, 2, true)?.iter() {
                                    if let Some(proj) = project_left_split(
                                        ls,
                                        item.align.left_proj,
                                        item.l_units_len,
                                        item.align.left_end_unit,
                                    ) {
                                        left_splits.push(proj);
                                    }
                                }
                            }
                        }
                    }
                }
            } else {
                if item.can_left {
                    for ls in self
                        .split_node(&item.first_rc, false, max_parts - 1, false)?
                        .iter()
                    {
                        if let Some(proj) = project_left_split(
                            ls,
                            item.align.left_proj,
                            item.l_units_len,
                            item.align.left_end_unit,
                        ) {
                            left_splits.push(proj);
                        }
                    }
                }
                if item.can_right {
                    for rs in self
                        .split_node(&item.second_rc, is_rightmost, max_parts - 1, false)?
                        .iter()
                    {
                        if let Some(proj) = project_right_split(
                            rs,
                            item.align.right_proj,
                            item.align.right_start_unit,
                            item.align.left_end_unit,
                        ) {
                            right_splits.push(proj);
                        }
                    }
                }
            }

            // Combine left_splits x leaf_right
            for ls in &left_splits {
                if ls.constituents.len() + 1 > max_parts {
                    continue;
                }
                if verified_only && (!ls.all_verified() || !r_verified) {
                    continue;
                }
                let mut constituents = ls.constituents.clone();
                constituents.push(RawConstituent {
                    lemma: Rc::clone(r_lemma),
                    pos: r_pos,
                    lexicon_verified: r_verified,
                    inflection_stripped: Rc::clone(r_infl),
                    start_unit: item.align.right_start_unit,
                    end_unit: n,
                });
                let mut boundaries = ls.boundaries.clone();
                boundaries.push(RawBoundary {
                    rule_id: Rc::clone(&item.rule_id_rc),
                    sutra: item.sutra,
                    is_poetic: item.is_poetic,
                    projectable_break: item.align.projectable_break,
                    break_unit: item.align.break_unit,
                });
                push_unique_raw_split(
                    &mut results,
                    &mut seen_splits,
                    RawSplit {
                        constituents,
                        boundaries,
                    },
                );
            }

            // Combine leaf_left x right_splits
            for rs in &right_splits {
                if 1 + rs.constituents.len() > max_parts {
                    continue;
                }
                if verified_only && (!l_verified || !rs.all_verified()) {
                    continue;
                }
                let mut constituents = Vec::with_capacity(1 + rs.constituents.len());
                constituents.push(RawConstituent {
                    lemma: Rc::clone(l_lemma),
                    pos: l_pos,
                    lexicon_verified: l_verified,
                    inflection_stripped: Rc::clone(&self.empty_infl),
                    start_unit: 0,
                    end_unit: item.align.left_end_unit,
                });
                constituents.extend(rs.constituents.iter().cloned());
                let mut boundaries = Vec::with_capacity(1 + rs.boundaries.len());
                boundaries.push(RawBoundary {
                    rule_id: Rc::clone(&item.rule_id_rc),
                    sutra: item.sutra,
                    is_poetic: item.is_poetic,
                    projectable_break: item.align.projectable_break,
                    break_unit: item.align.break_unit,
                });
                boundaries.extend(rs.boundaries.iter().cloned());
                push_unique_raw_split(
                    &mut results,
                    &mut seen_splits,
                    RawSplit {
                        constituents,
                        boundaries,
                    },
                );
            }

            // Combine left_splits x right_splits when max_parts >= 4
            if max_parts >= 4 {
                for ls in &left_splits {
                    for rs in &right_splits {
                        if ls.constituents.len() + rs.constituents.len() > max_parts {
                            continue;
                        }
                        if verified_only && (!ls.all_verified() || !rs.all_verified()) {
                            continue;
                        }
                        let mut constituents =
                            Vec::with_capacity(ls.constituents.len() + rs.constituents.len());
                        constituents.extend(ls.constituents.iter().cloned());
                        constituents.extend(rs.constituents.iter().cloned());
                        let mut boundaries =
                            Vec::with_capacity(ls.boundaries.len() + 1 + rs.boundaries.len());
                        boundaries.extend(ls.boundaries.iter().cloned());
                        boundaries.push(RawBoundary {
                            rule_id: Rc::clone(&item.rule_id_rc),
                            sutra: item.sutra,
                            is_poetic: item.is_poetic,
                            projectable_break: item.align.projectable_break,
                            break_unit: item.align.break_unit,
                        });
                        boundaries.extend(rs.boundaries.iter().cloned());
                        push_unique_raw_split(
                            &mut results,
                            &mut seen_splits,
                            RawSplit {
                                constituents,
                                boundaries,
                            },
                        );
                    }
                }
            }
        }

        let results = Rc::new(results);
        self.node_cache_insert(
            surface,
            is_rightmost,
            max_parts,
            verified_only,
            Rc::clone(&results),
        );
        Ok(results)
    }
}

fn align_boundary(
    surface: &str,
    units: &[&str],
    cand: &SplitCandidate,
) -> (BoundaryAlignment, usize, usize) {
    with_unit_texts(&cand.first, |first_units| {
        with_unit_texts(&cand.second, |second_units| {
            let n = units.len();
            let lu_orig = first_units.len();
            let ru_orig = second_units.len();

            let mut has_205 = false;
            let mut has_204 = false;
            let mut has_164 = false;
            let mut has_229 = false;
            let mut has_219_elision = false;
            let mut has_thonral = false;
            let mut last_plus: Option<(&str, &str)> = None;
            for step in &cand.steps {
                match step.sutra {
                    205 => has_205 = true,
                    204 => has_204 = true,
                    164 => has_164 = true,
                    229 => has_229 = true,
                    219 if step.transform == AlterationKind::Keduthal => has_219_elision = true,
                    _ => {}
                }
                if step.transform == AlterationKind::Thonral {
                    has_thonral = true;
                }
                if let Some(pair) = step.before.split_once(" + ") {
                    last_plus = Some(pair);
                }
            }

            let (left_end_unit, right_start_unit, mut projectable_break) =
                if let Some((left_pre, right_pre)) = last_plus {
                    let lpu = FastLetters::new(left_pre).count();
                    let rpu = FastLetters::new(right_pre).count();

                    if lpu + rpu == n && lpu > 0 && rpu > 0 {
                        let exact_concat = surface.len() == left_pre.len() + right_pre.len()
                            && surface.starts_with(left_pre)
                            && surface.ends_with(right_pre);
                        (lpu, lpu, exact_concat)
                    } else if lpu + rpu + 1 == n
                        && lpu > 0
                        && rpu > 0
                        && is_vallinam_mei(units[lpu])
                        && surface.starts_with(left_pre)
                        && surface.ends_with(right_pre)
                        && has_thonral
                    {
                        (lpu, lpu, true)
                    } else if lpu + rpu == n + 1
                        && has_219_elision
                        && lpu >= 2
                        && rpu >= 1
                        && left_pre
                            .strip_suffix("\u{0BAE}\u{0BCD}")
                            .is_some_and(|trimmed| {
                                surface.len() == trimmed.len() + right_pre.len()
                                    && surface.starts_with(trimmed)
                                    && surface.ends_with(right_pre)
                            })
                    {
                        (lpu - 1, lpu - 1, true)
                    } else if lpu + rpu == n + 1 && has_204 && lpu >= 1 && rpu >= 1 {
                        if has_205 && lpu >= 2 && lu_orig + 1 == lpu {
                            // Sutra 205 geminate exception: left already completed before the fused unit.
                            (lpu - 1, lpu - 1, false)
                        } else {
                            (lpu, lpu - 1, false)
                        }
                    } else if lpu + rpu == n + 1 && has_229 && lpu >= 2 && rpu >= 1 {
                        (lpu - 1, lpu - 1, false)
                    } else {
                        (cand.split_unit, cand.split_unit, false)
                    }
                } else {
                    (cand.split_unit, cand.split_unit, false)
                };

            let left_end_unit = left_end_unit.clamp(1, n);
            let right_start_unit = right_start_unit.min(n.saturating_sub(1));

            if left_end_unit != right_start_unit {
                projectable_break = false;
            }

            // Verify clean unit match on both sides if claiming projectable_break.
            if projectable_break && units.get(right_start_unit).is_none() {
                projectable_break = false;
            }

            let left_proj = if left_end_unit == lu_orig && units[0..lu_orig] == first_units[..] {
                LeftProjection::Exact
            } else if lu_orig >= 2
                && left_end_unit == lu_orig
                && !has_205
                && has_204
                && units[0..(lu_orig - 1)] == first_units[0..(lu_orig - 1)]
                && (fast_is_mei_nfc(first_units[lu_orig - 1]) || has_164)
            {
                LeftProjection::FinalFusion
            } else {
                LeftProjection::Blocked
            };

            let r_len = n - right_start_unit;
            let right_proj = if r_len == ru_orig && units[right_start_unit..n] == second_units[..] {
                RightProjection::Exact
            } else if r_len == ru_orig + 1
                && is_vallinam_mei(units[right_start_unit])
                && units[(right_start_unit + 1)..n] == second_units[..]
            {
                RightProjection::ValimigalPrefix
            } else if ru_orig >= 2
                && r_len == ru_orig
                && units[(right_start_unit + 1)..n] == second_units[1..ru_orig]
            {
                RightProjection::InitialFusion
            } else {
                RightProjection::Blocked
            };

            (
                BoundaryAlignment {
                    left_end_unit,
                    right_start_unit,
                    projectable_break,
                    break_unit: projectable_break.then_some(right_start_unit),
                    left_proj,
                    right_proj,
                },
                lu_orig,
                ru_orig,
            )
        })
    })
}

fn push_unique_raw_split(
    results: &mut Vec<RawSplit>,
    seen: &mut HashMap<u64, usize>,
    split: RawSplit,
) {
    let mut hasher = DefaultHasher::new();
    split.hash(&mut hasher);
    let hash = hasher.finish();
    if let Some(&idx) = seen.get(&hash) {
        if results[idx] == split {
            return;
        }
        results.push(split);
    } else {
        seen.insert(hash, results.len());
        results.push(split);
    }
}

fn project_left_split(
    child: &RawSplit,
    proj: LeftProjection,
    child_unit_len: usize,
    parent_left_end: usize,
) -> Option<RawSplit> {
    if proj == LeftProjection::Blocked || child_unit_len != parent_left_end {
        return None;
    }
    let mut constituents = Vec::with_capacity(child.constituents.len());
    for part in &child.constituents {
        if part.start_unit >= part.end_unit || part.end_unit > child_unit_len {
            return None;
        }
        constituents.push(RawConstituent {
            lemma: Rc::clone(&part.lemma),
            pos: part.pos,
            lexicon_verified: part.lexicon_verified,
            inflection_stripped: Rc::clone(&part.inflection_stripped),
            start_unit: part.start_unit,
            end_unit: part.end_unit,
        });
    }
    let mut boundaries = Vec::with_capacity(child.boundaries.len());
    for b in &child.boundaries {
        let keep_proj = match proj {
            LeftProjection::Exact => b.projectable_break,
            LeftProjection::FinalFusion => {
                b.projectable_break && b.break_unit.is_some_and(|u| u + 1 < child_unit_len)
            }
            LeftProjection::Blocked => false,
        };
        boundaries.push(RawBoundary {
            rule_id: Rc::clone(&b.rule_id),
            sutra: b.sutra,
            is_poetic: b.is_poetic,
            projectable_break: keep_proj,
            break_unit: if keep_proj { b.break_unit } else { None },
        });
    }
    Some(RawSplit {
        constituents,
        boundaries,
    })
}

fn project_right_split(
    child: &RawSplit,
    proj: RightProjection,
    parent_right_start: usize,
    parent_left_end: usize,
) -> Option<RawSplit> {
    let parent_shared_first = parent_right_start < parent_left_end;
    let map_start = |u: usize| -> usize {
        match proj {
            RightProjection::Exact | RightProjection::InitialFusion => parent_right_start + u,
            RightProjection::ValimigalPrefix => {
                if u == 0 {
                    parent_right_start
                } else {
                    parent_right_start + 1 + u
                }
            }
            RightProjection::Blocked => parent_right_start + u,
        }
    };
    let map_end = |u: usize| -> usize {
        match proj {
            RightProjection::Exact | RightProjection::InitialFusion => parent_right_start + u,
            RightProjection::ValimigalPrefix => parent_right_start + 1 + u,
            RightProjection::Blocked => parent_right_start + u,
        }
    };
    if proj == RightProjection::Blocked {
        return None;
    }

    let mut constituents = Vec::with_capacity(child.constituents.len());
    for part in &child.constituents {
        let start_unit = map_start(part.start_unit);
        let end_unit = map_end(part.end_unit);
        if start_unit >= end_unit {
            return None;
        }
        constituents.push(RawConstituent {
            lemma: Rc::clone(&part.lemma),
            pos: part.pos,
            lexicon_verified: part.lexicon_verified,
            inflection_stripped: Rc::clone(&part.inflection_stripped),
            start_unit,
            end_unit,
        });
    }
    let mut boundaries = Vec::with_capacity(child.boundaries.len());
    for b in &child.boundaries {
        let mapped_unit = b.break_unit.map(|u| match proj {
            RightProjection::Exact | RightProjection::InitialFusion => parent_right_start + u,
            RightProjection::ValimigalPrefix => parent_right_start + 1 + u,
            RightProjection::Blocked => unreachable!(),
        });
        let keep_proj = b.projectable_break
            && match proj {
                RightProjection::Exact | RightProjection::ValimigalPrefix => true,
                RightProjection::InitialFusion => {
                    !parent_shared_first || b.break_unit.is_some_and(|u| u > 1)
                }
                RightProjection::Blocked => false,
            };
        boundaries.push(RawBoundary {
            rule_id: Rc::clone(&b.rule_id),
            sutra: b.sutra,
            is_poetic: b.is_poetic,
            projectable_break: keep_proj,
            break_unit: if keep_proj { mapped_unit } else { None },
        });
    }
    Some(RawSplit {
        constituents,
        boundaries,
    })
}

#[inline]
fn effective_break(
    raw: &RawSplit,
    idx: usize,
    units: &[UnitSpan],
) -> (bool, Option<usize>, Option<usize>) {
    let b = &raw.boundaries[idx];
    if b.projectable_break {
        if let Some(unit) = b.break_unit {
            let left = &raw.constituents[idx];
            let right = &raw.constituents[idx + 1];
            if left.end_unit == unit && right.start_unit == unit {
                return (true, Some(units[unit].start_byte), Some(unit));
            }
        }
    }
    (false, None, None)
}

#[inline]
fn raw_evidence(raw: &RawSplit) -> (bool, bool, usize) {
    let mut all = true;
    let mut any = false;
    let mut content_words = 0usize;
    for part in &raw.constituents {
        if part.lexicon_verified {
            any = true;
            if matches!(
                part.pos,
                Some(
                    PosTag::Noun
                        | PosTag::Verb
                        | PosTag::Adjective
                        | PosTag::Adverb
                        | PosTag::Numeral
                )
            ) {
                content_words += 1;
            }
        } else {
            all = false;
        }
    }
    (all, any, content_words)
}

struct RankedSplit<'a> {
    raw: &'a RawSplit,
    np: usize,
    proj: usize,
    verified: usize,
}

#[inline]
fn compare_rank_raw(
    a: &RankedSplit<'_>,
    b: &RankedSplit<'_>,
    units: &[UnitSpan],
    surface: &str,
) -> Ordering {
    let ar = a.raw;
    let br = b.raw;
    raw_evidence(br)
        .cmp(&raw_evidence(ar))
        .then_with(|| ar.constituents.len().cmp(&br.constituents.len()))
        .then_with(|| b.proj.cmp(&a.proj))
        .then_with(|| b.np.cmp(&a.np))
        .then_with(|| {
            (0..ar.boundaries.len())
                .map(|i| effective_break(ar, i, units).1)
                .cmp((0..br.boundaries.len()).map(|i| effective_break(br, i, units).1))
        })
        .then_with(|| {
            ar.constituents
                .iter()
                .map(|c| c.lemma.as_ref())
                .cmp(br.constituents.iter().map(|c| c.lemma.as_ref()))
        })
        .then_with(|| {
            for (ca, cb) in ar.constituents.iter().zip(&br.constituents) {
                let sa_b = units[ca.start_unit].start_byte;
                let ea_b = units[ca.end_unit - 1].end_byte;
                let sb_b = units[cb.start_unit].start_byte;
                let eb_b = units[cb.end_unit - 1].end_byte;
                let ord = ca
                    .lemma
                    .as_ref()
                    .cmp(cb.lemma.as_ref())
                    .then_with(|| surface[sa_b..ea_b].cmp(&surface[sb_b..eb_b]))
                    .then_with(|| ca.pos.cmp(&cb.pos))
                    .then_with(|| ca.lexicon_verified.cmp(&cb.lexicon_verified))
                    .then_with(|| {
                        ca.inflection_stripped
                            .as_ref()
                            .cmp(cb.inflection_stripped.as_ref())
                    })
                    .then_with(|| sa_b.cmp(&sb_b))
                    .then_with(|| ea_b.cmp(&eb_b))
                    .then_with(|| ca.start_unit.cmp(&cb.start_unit))
                    .then_with(|| ca.end_unit.cmp(&cb.end_unit));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            Ordering::Equal
        })
        .then_with(|| {
            for idx in 0..ar.boundaries.len() {
                let ba = &ar.boundaries[idx];
                let bb = &br.boundaries[idx];
                let ord = ba
                    .rule_id
                    .as_ref()
                    .cmp(bb.rule_id.as_ref())
                    .then_with(|| ba.sutra.cmp(&bb.sutra))
                    .then_with(|| {
                        effective_break(ar, idx, units).cmp(&effective_break(br, idx, units))
                    });
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            Ordering::Equal
        })
}

fn dedup_preference_raw(
    a: &RankedSplit<'_>,
    b: &RankedSplit<'_>,
    units: &[UnitSpan],
    surface: &str,
) -> Ordering {
    b.raw
        .all_verified()
        .cmp(&a.raw.all_verified())
        .then_with(|| b.verified.cmp(&a.verified))
        .then_with(|| b.proj.cmp(&a.proj))
        .then_with(|| b.np.cmp(&a.np))
        .then_with(|| {
            a.raw
                .boundaries
                .iter()
                .map(|x| x.sutra)
                .cmp(b.raw.boundaries.iter().map(|x| x.sutra))
        })
        .then_with(|| compare_rank_raw(a, b, units, surface))
}

#[derive(PartialEq, Eq, Hash)]
enum SplitIdentityKey<'a> {
    Inline {
        len: u8,
        items: [(&'a str, &'a [String]); 4],
    },
    Spill(Vec<(&'a str, &'a [String])>),
}

impl<'a> SplitIdentityKey<'a> {
    fn from_raw(raw: &'a RawSplit) -> Self {
        let len = raw.constituents.len();
        if len <= 4 {
            let mut items: [(&'a str, &'a [String]); 4] = [("", &[]); 4];
            for (i, c) in raw.constituents.iter().enumerate() {
                items[i] = (c.lemma.as_ref(), c.inflection_stripped.as_ref());
            }
            Self::Inline {
                len: len as u8,
                items,
            }
        } else {
            Self::Spill(
                raw.constituents
                    .iter()
                    .map(|c| (c.lemma.as_ref(), c.inflection_stripped.as_ref()))
                    .collect(),
            )
        }
    }
}

fn dedup_and_rank(
    raw_splits: &[RawSplit],
    units: &[UnitSpan],
    surface: &str,
) -> Vec<CompoundSplit> {
    let mut best_by_identity: HashMap<SplitIdentityKey<'_>, RankedSplit<'_>> =
        HashMap::with_capacity(raw_splits.len().min(64));

    for raw in raw_splits {
        if !raw.is_valid_for_units(units, surface) {
            continue;
        }
        let candidate = RankedSplit {
            raw,
            np: raw.boundaries.iter().filter(|b| !b.is_poetic).count(),
            proj: (0..raw.boundaries.len())
                .filter(|&i| effective_break(raw, i, units).0)
                .count(),
            verified: raw
                .constituents
                .iter()
                .filter(|c| c.lexicon_verified)
                .count(),
        };

        let key = SplitIdentityKey::from_raw(raw);
        match best_by_identity.get_mut(&key) {
            Some(existing) => {
                if dedup_preference_raw(&candidate, existing, units, surface) == Ordering::Less {
                    *existing = candidate;
                }
            }
            None => {
                best_by_identity.insert(key, candidate);
            }
        }
    }

    let has_all_verified = best_by_identity.values().any(|w| w.raw.all_verified());
    let mut winners: Vec<RankedSplit<'_>> = best_by_identity
        .into_values()
        .filter(|w| !has_all_verified || w.raw.all_verified())
        .collect();

    winners.sort_by(|a, b| compare_rank_raw(a, b, units, surface));

    winners
        .into_iter()
        .filter_map(|w| w.raw.to_public(units, surface))
        .collect()
}

/// Decompose a literary Tamil compound word into ranked, optionally lexicon-validated
/// constituents with original-surface byte and written-unit projections.
pub fn morph_split_compound(
    surface: &str,
    options: &CompoundOptions,
    lexicon: Option<&dyn LexiconStore>,
) -> Result<CompoundSplitResult, MorphError> {
    if surface.len() > MAX_MORPH_INPUT_BYTES {
        return Err(MorphError::InputTooLong {
            bytes: surface.len(),
            max_bytes: MAX_MORPH_INPUT_BYTES,
        });
    }

    let has_joiner = fast_contains_joiner(surface);
    let normalized = if has_joiner {
        Cow::Borrowed(surface)
    } else {
        fast_normalize_nfc(surface)
    };

    if normalized.len() > MAX_MORPH_INPUT_BYTES {
        return Err(MorphError::InputTooLong {
            bytes: normalized.len(),
            max_bytes: MAX_MORPH_INPUT_BYTES,
        });
    }

    if normalized.trim().is_empty() || has_joiner || !fast_is_tamil_token_nfc(&normalized) {
        return Ok(CompoundSplitResult {
            profile: options.profile,
            surface: normalized.into_owned(),
            whole_word_attested: None,
            truncated: false,
            splits: Vec::new(),
        });
    }

    let max_parts = (options.max_depth as usize).min(HARD_MAX_COMPOUND_DEPTH as usize);
    let max_splits = options.max_splits.clamp(1, HARD_MAX_ANALYSES);

    let mut engine = CompoundEngine::new(options.poetic, lexicon);
    let whole_word_attested = if lexicon.is_some() {
        Some(engine.lookup_canonical(&normalized).0)
    } else {
        None
    };

    if max_parts < 2 {
        return Ok(CompoundSplitResult {
            profile: options.profile,
            surface: normalized.into_owned(),
            whole_word_attested,
            truncated: engine.is_budget_truncated(),
            splits: Vec::new(),
        });
    }

    let units = collect_units(&normalized);
    let raw_splits = if lexicon.is_some() {
        let verified = engine.split_node(&normalized, true, max_parts, true)?;
        if verified.is_empty() {
            // Fall back to speculative partials only when no all-verified split exists,
            // sharing total SearchBudget/LexiconBudget/punarchi caps and prepared_cache.
            engine.split_node(&normalized, true, max_parts, false)?
        } else {
            verified
        }
    } else {
        engine.split_node(&normalized, true, max_parts, false)?
    };

    // Deduplicate and suppress speculative partials when all-verified splits exist.
    let mut splits = dedup_and_rank(&raw_splits, &units, &normalized);
    let mut truncated = engine.is_budget_truncated();
    if splits.len() > max_splits {
        splits.truncate(max_splits);
        truncated = true;
    }

    Ok(CompoundSplitResult {
        profile: options.profile,
        surface: normalized.into_owned(),
        whole_word_attested,
        truncated,
        splits,
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use serde_json::Value;
    use tamil_core::Letters;
    use tamil_lexicon::{CompactEntry, LexiconStore, PackRegistry};
    use tamil_norm::normalize_nfc;
    use tamil_punarchi::phonology::contains_joiner;

    use super::morph_split_compound;
    use crate::{
        CompoundOptions, CompoundSplitResult, MorphError, MorphProfile, HARD_MAX_ANALYSES,
        MAX_MORPH_INPUT_BYTES,
    };

    fn synthetic_pack() -> PackRegistry {
        let entries: Vec<CompactEntry> = [
            "அகம்",
            "அடி",
            "அதிகாரம்",
            "ஆட்சி",
            "இலை",
            "உறுதி",
            "ஊர்",
            "எருமை",
            "எழுத்து",
            "ஓட்டம்",
            "கண்",
            "கறி",
            "கலம்",
            "கலை",
            "கல்",
            "கள்",
            "கழகம்",
            "காடு",
            "காட்டி",
            "காப்பு",
            "குளம்",
            "கொத்து",
            "சிறுமை",
            "சிலை",
            "செம்மை",
            "செவி",
            "தமிழ்",
            "தாமரை",
            "நகர்",
            "நன்மை",
            "நாடு",
            "நுணுக்கு",
            "நூல்",
            "பல்",
            "பழம்",
            "பெருமை",
            "பொன்",
            "பொருள்",
            "மரம்",
            "மலர்",
            "வயிறு",
            "வாசனை",
            "வாடை",
            "வாழை",
            "வெறுமை",
            "வேர்",
            "நல்",
            "நெடு",
            "மா",
            "ஊராட்சி",
            "எழுத்துவாசனை",
            "காட்டெருமை",
            "காப்புறுதி",
            "சிற்றூர்",
            "தமிழ்நாடு",
            "நுணுக்குக்காட்டி",
            "நூலகம்",
            "பல்கலைக்கழகம்",
            "பேரூராட்சி",
            "மரக்கறி",
            "மரக்கலம்",
            "மாநகராட்சி",
            "வயிற்றோட்டம்",
            "வாழைப்பழம்",
            "வெற்றிலை",
        ]
        .into_iter()
        .enumerate()
        .map(|(index, headword)| CompactEntry {
            entry_id: format!("t027_{index}"),
            headword: headword.to_owned(),
            pos: Some(
                if ["நல்", "நெடு", "மா"].contains(&headword) {
                    "ADJ"
                } else {
                    "NOUN"
                }
                .to_owned(),
            ),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        })
        .collect();
        let bytes = tamil_lexicon::build_compact_pack(&tamil_lexicon::CompactPackInput {
            pack_id: "morph_split_compound_t027".to_owned(),
            pack_tier: tamil_lexicon::PackTier::VerifiedOpen,
            rights_status: "test-fixture".to_owned(),
            license: "Apache-2.0".to_owned(),
            dataset_version: "test-fixture-1".to_owned(),
            description: "Synthetic tamil-morph test fixture".to_owned(),
            source_ids: vec!["tamil-morph-test-fixture".to_owned()],
            attribution_notice: "Synthetic data supplied by the test".to_owned(),
            entries,
            relations: Vec::new(),
            build_folded_index: false,
        })
        .unwrap();
        let mut reg = PackRegistry::new();
        reg.load_pack_bytes(bytes).unwrap();
        reg
    }

    #[test]
    fn direct_golden_compound_rows_match() {
        let reg = synthetic_pack();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/golden/morph_v01.jsonl");
        let raw = std::fs::read_to_string(&path).unwrap();
        let rows: Vec<Value> = raw
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .filter(|r: &Value| r["op"] == "morph_split_compound")
            .collect();
        assert!(rows.len() >= 40);

        let mut mismatches = Vec::new();
        for row in &rows {
            let id = row["id"].as_str().unwrap();
            let input = &row["input"];
            if input.get("profile").and_then(Value::as_str) == Some("koduntamizh-v1") {
                continue;
            }
            let word = input["word"].as_str().unwrap();
            let mut opts = CompoundOptions {
                profile: MorphProfile::SenthamizhV1,
                ..CompoundOptions::default()
            };
            if let Some(d) = input.get("max_depth").and_then(Value::as_u64) {
                opts.max_depth = d as u8;
            }
            if let Some(s) = input.get("max_splits").and_then(Value::as_u64) {
                opts.max_splits = s as usize;
            }
            if let Some(p) = input.get("poetic").and_then(Value::as_bool) {
                opts.poetic = p;
            }
            let use_lex = input
                .get("use_lexicon")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let lex = use_lex.then_some(&reg as &dyn LexiconStore);

            let res = morph_split_compound(word, &opts, lex);
            if let Some(err_msg) = row.get("expected_error").and_then(Value::as_str) {
                match res {
                    Err(e) if e.to_string() == err_msg => {}
                    other => {
                        mismatches.push(format!("{id}: expected err `{err_msg}`, got {other:?}"))
                    }
                }
            } else {
                let expected: CompoundSplitResult =
                    serde_json::from_value(row["expected"].clone()).unwrap();
                match res {
                    Ok(actual) if actual == expected => {}
                    Ok(actual) => mismatches.push(format!(
                        "{id} ({word}):\n  ACTUAL:   {}\n  EXPECTED: {}",
                        serde_json::to_string(&actual).unwrap(),
                        serde_json::to_string(&expected).unwrap(),
                    )),
                    Err(e) => mismatches.push(format!("{id}: unexpected error {e}")),
                }
            }
        }
        assert!(
            mismatches.is_empty(),
            "{} mismatches:\n{}",
            mismatches.len(),
            mismatches.join("\n\n")
        );
    }

    fn verify_structural_contract(result: &CompoundSplitResult) {
        let surface = &result.surface;
        let mut offsets = vec![0usize];
        offsets.extend(Letters::new(surface).scan(0, |offset, unit| {
            *offset += unit.len();
            Some(*offset)
        }));

        for split in &result.splits {
            assert!(split.constituents.len() >= 2);
            assert_eq!(split.boundaries.len() + 1, split.constituents.len());
            assert_eq!(
                split.all_lexicon_verified,
                split.constituents.iter().all(|p| p.lexicon_verified)
            );
            for part in &split.constituents {
                assert!(!part.lemma.is_empty());
                assert!(!part.surface.is_empty());
                assert_eq!(offsets.get(part.start_unit).copied(), Some(part.start_byte));
                assert_eq!(offsets.get(part.end_unit).copied(), Some(part.end_byte));
                assert!(part.start_byte < part.end_byte);
                assert!(part.end_byte <= surface.len());
                assert_eq!(
                    surface.get(part.start_byte..part.end_byte),
                    Some(part.surface.as_str())
                );
                assert!(part.start_unit < part.end_unit);
                assert!(!part.inflection_stripped.iter().any(String::is_empty));
            }
            for (idx, boundary) in split.boundaries.iter().enumerate() {
                assert!(!boundary.rule_id.is_empty());
                assert!(boundary.sutra > 0);
                let left = &split.constituents[idx];
                let right = &split.constituents[idx + 1];
                match (
                    boundary.projectable_break,
                    boundary.break_byte,
                    boundary.break_unit,
                ) {
                    (true, Some(byte), Some(unit)) => {
                        assert_eq!(offsets.get(unit).copied(), Some(byte));
                        assert_eq!(left.end_unit, unit);
                        assert_eq!(right.start_unit, unit);
                    }
                    (false, None, None) => {}
                    other => panic!("inconsistent boundary projection: {other:?}"),
                }
            }
        }
    }

    #[test]
    fn depth_cap_and_truncation_policies() {
        let reg = synthetic_pack();

        // max_depth = 1 counts constituents: no 2-part split fits, not truncated.
        let d1 = morph_split_compound(
            "பல்கலைக்கழகம்",
            &CompoundOptions {
                max_depth: 1,
                ..CompoundOptions::default()
            },
            Some(&reg),
        )
        .unwrap();
        assert!(d1.splits.is_empty());
        assert!(!d1.truncated);
        assert_eq!(d1.whole_word_attested, Some(true));

        // max_depth = 2 stops before 3-part splits without setting truncated. The widest
        // `max_splits` keeps the split cap out of this check.
        let depth_two = |max_splits| {
            morph_split_compound(
                "பல்கலைக்கழகம்",
                &CompoundOptions {
                    max_depth: 2,
                    max_splits,
                    ..CompoundOptions::default()
                },
                Some(&reg),
            )
            .unwrap()
        };
        let d2 = depth_two(HARD_MAX_ANALYSES);
        assert!(!d2.truncated);
        assert!(d2.splits.iter().all(|s| s.constituents.len() == 2));

        // The `max_splits` cap drops the same word's lower-ranked splits and says so.
        let capped = depth_two(d2.splits.len() - 1);
        assert!(capped.truncated);
        assert_eq!(capped.splits, d2.splits[..d2.splits.len() - 1]);

        // 4-part compound splits cleanly within HARD_MAX_COMPOUND_DEPTH = 4.
        let d4 = morph_split_compound(
            "மாநெடுமலர்க்கொத்து",
            &CompoundOptions {
                max_depth: 4,
                ..CompoundOptions::default()
            },
            Some(&reg),
        )
        .unwrap();
        verify_structural_contract(&d4);
        assert_eq!(
            d4.splits[0]
                .constituents
                .iter()
                .map(|c| c.lemma.as_str())
                .collect::<Vec<_>>(),
            vec!["மா", "நெடு", "மலர்", "கொத்து"]
        );
        assert!(d4.splits[0].all_lexicon_verified);
        assert!(!d4.truncated);

        // Adversarial 255-byte Tamil word exhausts internal budgets cleanly with truncated = true.
        let long_tamil = "\u{0BAE}\u{0BB2}\u{0BB0}\u{0BCD}".repeat(21); // 252 bytes
        assert!(long_tamil.len() <= MAX_MORPH_INPUT_BYTES);
        let adv =
            morph_split_compound(&long_tamil, &CompoundOptions::default(), Some(&reg)).unwrap();
        assert!(adv.truncated);
        verify_structural_contract(&adv);
    }

    #[test]
    fn kal_plural_vs_seeded_noun_kal_disambiguation() {
        let reg = synthetic_pack();

        // Inflected plural compounds treat -கள் as inflection, never as noun கள்.
        for (word, expected_lemmas) in [
            ("மலர்க்கொத்துகள்", vec!["மலர்", "கொத்து"]),
            ("மரக்கலங்கள்", vec!["மரம்", "கலம்"]),
        ] {
            let res = morph_split_compound(word, &CompoundOptions::default(), Some(&reg)).unwrap();
            assert!(!res.splits.is_empty());
            assert_eq!(res.splits.len(), 1);
            let lemmas: Vec<_> = res.splits[0]
                .constituents
                .iter()
                .map(|c| c.lemma.as_str())
                .collect();
            assert_eq!(lemmas, expected_lemmas);
            assert_eq!(
                res.splits[0]
                    .constituents
                    .last()
                    .unwrap()
                    .inflection_stripped,
                vec!["கள்"]
            );
        }

        // Genuine compound கட்செவி preserves noun கள் lexical evidence.
        let katsevi =
            morph_split_compound("கட்செவி", &CompoundOptions::default(), Some(&reg)).unwrap();
        assert!(katsevi.splits.iter().any(|s| {
            s.all_lexicon_verified
                && s.constituents
                    .iter()
                    .map(|c| c.lemma.as_str())
                    .collect::<Vec<_>>()
                    == vec!["கள்", "செவி"]
        }));
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(256))]

        #[test]
        fn arbitrary_unicode_never_panics_and_respects_caps(s in "\\PC{0,300}") {
            let res = morph_split_compound(&s, &CompoundOptions::default(), None);
            if s.len() > MAX_MORPH_INPUT_BYTES {
                prop_assert_eq!(
                    res,
                    Err(MorphError::InputTooLong {
                        bytes: s.len(),
                        max_bytes: MAX_MORPH_INPUT_BYTES,
                    })
                );
            } else {
                let normalized = if contains_joiner(&s) {
                    s.clone()
                } else {
                    normalize_nfc(&s)
                };
                if normalized.len() > MAX_MORPH_INPUT_BYTES {
                    let is_too_long = matches!(res, Err(MorphError::InputTooLong { .. }));
                    prop_assert!(is_too_long);
                } else {
                    let out = res.unwrap();
                    prop_assert_eq!(&out.surface, &normalized);
                    prop_assert_eq!(out.whole_word_attested, None);
                    if contains_joiner(&s) {
                        prop_assert!(out.splits.is_empty());
                    }
                    verify_structural_contract(&out);
                }
            }
        }

        #[test]
        fn tamil_sequences_preserve_structural_contract(
            parts in proptest::collection::vec(
                prop::sample::select(&[
                    "மலர்", "கொத்து", "பல்", "கலை", "கழகம்", "நெடு", "நல்", "வாடை",
                    "தமிழ்", "நாடு", "கல்", "அடி", "மரம்", "கலம்", "மா", "ஊர்", "ஆட்சி",
                ][..]),
                1..=4,
            ),
            max_depth in 1u8..=5u8,
            poetic in any::<bool>(),
        ) {
            let joined = parts.concat();
            if joined.len() <= MAX_MORPH_INPUT_BYTES {
                let reg = synthetic_pack();
                let opts = CompoundOptions {
                    profile: MorphProfile::SenthamizhV1,
                    max_depth,
                    max_splits: 8,
                    poetic,
                };
                let out_lex = morph_split_compound(&joined, &opts, Some(&reg)).unwrap();
                verify_structural_contract(&out_lex);
                prop_assert!(out_lex.splits.len() <= 8);
                prop_assert!(out_lex.splits.iter().all(|s| s.constituents.len() <= (max_depth.min(4) as usize)));

                let out_none = morph_split_compound(&joined, &opts, None).unwrap();
                verify_structural_contract(&out_none);
                prop_assert!(out_none.splits.len() <= 8);
            }
        }
    }

    struct CountingLexicon<'a> {
        inner: &'a PackRegistry,
        lookups: std::sync::atomic::AtomicUsize,
    }

    impl<'a> CountingLexicon<'a> {
        fn new(inner: &'a PackRegistry) -> Self {
            Self {
                inner,
                lookups: std::sync::atomic::AtomicUsize::new(0),
            }
        }

        fn count(&self) -> usize {
            self.lookups.load(std::sync::atomic::Ordering::SeqCst)
        }

        fn reset(&self) {
            self.lookups.store(0, std::sync::atomic::Ordering::SeqCst);
        }
    }

    impl LexiconStore for CountingLexicon<'_> {
        fn list_packs(&self) -> Vec<tamil_lexicon::CompactPackSummary> {
            self.inner.list_packs()
        }

        fn search_english(
            &self,
            query: &str,
            options: &tamil_lexicon::PrefixSearchOptions,
        ) -> Result<tamil_lexicon::PrefixSearchResult, String> {
            self.inner.search_english(query, options)
        }

        fn contains_word(&self, word: &str, scope: &tamil_lexicon::QueryScope) -> bool {
            self.inner.contains_word(word, scope)
        }

        fn lookup_compact(
            &self,
            query: &str,
            scope: &tamil_lexicon::QueryScope,
        ) -> Result<tamil_lexicon::CompactLookupResult, String> {
            self.lookups
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.inner.lookup_compact(query, scope)
        }

        fn prefix_search(
            &self,
            prefix: &str,
            options: &tamil_lexicon::PrefixSearchOptions,
        ) -> Result<tamil_lexicon::PrefixSearchResult, String> {
            self.inner.prefix_search(prefix, options)
        }

        fn lookup_relations(
            &self,
            word: &str,
            scope: &tamil_lexicon::QueryScope,
        ) -> Result<tamil_lexicon::RelationsResult, String> {
            self.inner.lookup_relations(word, scope)
        }

        fn fuzzy_search(
            &self,
            word: &str,
            max_distance: u32,
            options: &tamil_lexicon::PrefixSearchOptions,
        ) -> Result<tamil_lexicon::FuzzySearchResult, String> {
            self.inner.fuzzy_search(word, max_distance, options)
        }

        fn longest_prefix_matches(
            &self,
            word: &str,
            scope: &tamil_lexicon::QueryScope,
        ) -> Result<Vec<String>, String> {
            self.inner.longest_prefix_matches(word, scope)
        }
    }

    #[test]
    fn shared_lexicon_lookup_cap_bounds_nested_and_adversarial_compounds() {
        let reg = synthetic_pack();
        let counting = CountingLexicon::new(&reg);

        let nested = morph_split_compound(
            "பல்கலைக்கழகத்தில்",
            &CompoundOptions {
                max_depth: 3,
                ..CompoundOptions::default()
            },
            Some(&counting),
        )
        .unwrap();
        assert!(!nested.truncated);
        assert!(counting.count() <= crate::MAX_LEXICON_LOOKUPS);
        assert_eq!(
            nested.splits[0]
                .constituents
                .iter()
                .map(|c| c.lemma.as_str())
                .collect::<Vec<_>>(),
            vec!["பல்", "கலை", "கழகம்"]
        );

        counting.reset();
        let four_part = morph_split_compound(
            "மாநெடுமலர்க்கொத்து",
            &CompoundOptions {
                max_depth: 4,
                ..CompoundOptions::default()
            },
            Some(&counting),
        )
        .unwrap();
        assert!(!four_part.truncated);
        assert!(counting.count() <= crate::MAX_LEXICON_LOOKUPS);
        assert_eq!(
            four_part.splits[0]
                .constituents
                .iter()
                .map(|c| c.lemma.as_str())
                .collect::<Vec<_>>(),
            vec!["மா", "நெடு", "மலர்", "கொத்து"]
        );

        counting.reset();
        let long_tamil = "\u{0BAE}\u{0BB2}\u{0BB0}\u{0BCD}".repeat(21);
        let adv = morph_split_compound(&long_tamil, &CompoundOptions::default(), Some(&counting))
            .unwrap();
        assert!(adv.truncated);
        assert!(counting.count() <= crate::MAX_LEXICON_LOOKUPS);

        counting.reset();
        let mut tight_engine = super::CompoundEngine::new(false, Some(&counting));
        tight_engine.lexicon_budget = crate::lexicon_bridge::LexiconBudget::new(4);
        let _ = tight_engine
            .split_node("பல்கலைக்கழகத்தில்", true, 3, true)
            .unwrap();
        assert!(tight_engine.lexicon_budget.is_truncated());
        assert!(tight_engine.is_budget_truncated());
        assert_eq!(counting.count(), 4);
    }

    #[test]
    fn fallback_shares_search_budget_without_reset_and_reuses_prepared_work() {
        let reg = synthetic_pack();
        let word = "பல்கலைப்புத்தகம்";

        // At max_parts = 2, prepared_cache reuses the root's split and proposals with 0 extra
        // punarchi calls or proposal charges across verified-only and fallback passes.
        let mut two_part_engine = super::CompoundEngine::new(false, Some(&reg));
        two_part_engine.search_budget =
            crate::clitic::SearchBudget::new(crate::MAX_CHART_STATES, 3);
        let verified_two = two_part_engine.split_node(word, true, 2, true).unwrap();
        assert!(verified_two.is_empty());
        assert!(two_part_engine.search_budget.is_truncated());
        assert_eq!(two_part_engine.search_budget.proposals_used(), 3);
        assert_eq!(two_part_engine.punarchi_calls, 1);

        let partials_two = two_part_engine.split_node(word, true, 2, false).unwrap();
        assert!(two_part_engine.search_budget.is_truncated());
        assert_eq!(two_part_engine.search_budget.proposals_used(), 3);
        assert_eq!(two_part_engine.punarchi_calls, 1);
        assert!(!partials_two.is_empty());

        // Tight proposal cap is shared across verified-only pass and fallback pass at depth 3.
        let mut engine = super::CompoundEngine::new(false, Some(&reg));
        engine.search_budget = crate::clitic::SearchBudget::new(crate::MAX_CHART_STATES, 3);
        let verified = engine.split_node(word, true, 3, true).unwrap();
        assert!(verified.is_empty());
        assert!(engine.search_budget.is_truncated());
        assert_eq!(engine.search_budget.proposals_used(), 3);
        let states_after_verified = engine.search_budget.states_used();

        let partials = engine.split_node(word, true, 3, false).unwrap();
        assert!(engine.search_budget.is_truncated());
        assert_eq!(engine.search_budget.proposals_used(), 3);
        assert!(engine.search_budget.states_used() > states_after_verified);
        assert!(!partials.is_empty());

        // Tight chart state cap is likewise shared without reset across fallback.
        let mut state_engine = super::CompoundEngine::new(false, Some(&reg));
        state_engine.search_budget =
            crate::clitic::SearchBudget::new(2, crate::MAX_INVERSE_PROPOSALS);
        let verified_state = state_engine.split_node(word, true, 3, true).unwrap();
        assert!(verified_state.is_empty());
        assert!(state_engine.search_budget.is_truncated());
        assert_eq!(state_engine.search_budget.states_used(), 2);
        let fallback_state = state_engine.split_node(word, true, 3, false).unwrap();
        assert!(fallback_state.is_empty());
        assert!(state_engine.search_budget.is_truncated());
        assert_eq!(state_engine.search_budget.states_used(), 2);
    }

    #[test]
    fn pack_free_bare_accusative_is_conservative_and_preserves_oblique_or_verified() {
        let reg = synthetic_pack();
        let opts = CompoundOptions::default();

        // Pack-free bare consonant + -ஐ endings on bare -ஐ nouns must not strip -ஐ.
        let vetrilai = morph_split_compound("வெற்றிலை", &opts, None).unwrap();
        assert!(vetrilai.splits.iter().any(|s| {
            s.constituents
                .iter()
                .map(|c| {
                    (
                        c.lemma.as_str(),
                        c.inflection_stripped
                            .iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>()
                == vec![("வெறுமை", vec![]), ("இலை", vec![])]
        }));
        assert!(!vetrilai.splits.iter().any(|s| {
            s.constituents
                .last()
                .is_some_and(|c| c.lemma == "இல்" && c.inflection_stripped == ["ஐ"])
        }));

        let palkalai = morph_split_compound("பல்கலை", &opts, None).unwrap();
        assert!(palkalai.splits.iter().any(|s| {
            s.constituents
                .iter()
                .map(|c| {
                    (
                        c.lemma.as_str(),
                        c.inflection_stripped
                            .iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>()
                == vec![("பல்", vec![]), ("கலை", vec![])]
        }));
        assert!(!palkalai.splits.iter().any(|s| {
            s.constituents
                .last()
                .is_some_and(|c| c.lemma == "கல்" && c.inflection_stripped == ["ஐ"])
        }));

        // Pack-free oblique accusative (kurriyalugaram_drop) still strips -ஐ.
        let kottai = morph_split_compound("மலர்க்கொத்தை", &opts, None).unwrap();
        assert!(kottai.splits.iter().any(|s| {
            s.constituents
                .iter()
                .map(|c| {
                    (
                        c.lemma.as_str(),
                        c.inflection_stripped
                            .iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>()
                == vec![("மலர்", vec![]), ("கொத்து", vec!["ஐ"])]
        }));

        // Pack-backed bare -ஐ with canonical root attestation recovers the stem.
        let ponmalarai = morph_split_compound("பொன்மலரை", &opts, Some(&reg)).unwrap();
        assert_eq!(ponmalarai.splits.len(), 1);
        assert!(ponmalarai.splits[0].all_lexicon_verified);
        assert_eq!(
            ponmalarai.splits[0]
                .constituents
                .iter()
                .map(|c| {
                    (
                        c.lemma.as_str(),
                        c.inflection_stripped
                            .iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>(),
            vec![("பொன்", vec![]), ("மலர்", vec!["ஐ"])]
        );
    }

    #[test]
    fn clitic_outer_ai_noun_preservation_and_precedence() {
        let reg = synthetic_pack();
        let opts = CompoundOptions::default();

        // வெற்றிலையும் recovers இலை with ["உம்"] both pack-backed and pack-free.
        for lex in [Some(&reg as &dyn LexiconStore), None] {
            let vetrilaiyum = morph_split_compound("வெற்றிலையும்", &opts, lex).unwrap();
            assert!(
                vetrilaiyum.splits.iter().any(|s| {
                    s.constituents.iter().any(|c| {
                        c.lemma == "இலை"
                            && c.lexicon_verified == lex.is_some()
                            && c.inflection_stripped == ["உம்"]
                    })
                }),
                "வெற்றிலையும் (lex={}) should recover இலை with ['உம்']: {:?}",
                lex.is_some(),
                vetrilaiyum.splits
            );
            assert!(
                !vetrilaiyum.splits.iter().any(|s| {
                    s.constituents
                        .iter()
                        .any(|c| c.lemma == "இல்" && c.inflection_stripped == ["உம்", "ஐ"])
                }),
                "வெற்றிலையும் must not strip unverified bare accusative to இல்"
            );
        }

        // பல்கலையும் has both கல் and கலை attested in synthetic_pack: honor bare noun + clitic
        // precedence when pack-backed, and preserve கலை + ['உம்'] when pack-free.
        let palkalaiyum_lex = morph_split_compound("பல்கலையும்", &opts, Some(&reg)).unwrap();
        assert_eq!(palkalaiyum_lex.splits.len(), 1);
        assert!(palkalaiyum_lex.splits[0].all_lexicon_verified);
        assert_eq!(
            palkalaiyum_lex.splits[0]
                .constituents
                .iter()
                .map(|c| {
                    (
                        c.lemma.as_str(),
                        c.inflection_stripped
                            .iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>(),
            vec![("பல்", vec![]), ("கலை", vec!["உம்"])]
        );

        let palkalaiyum_free = morph_split_compound("பல்கலையும்", &opts, None).unwrap();
        assert!(palkalaiyum_free.splits.iter().any(|s| {
            s.constituents
                .iter()
                .map(|c| {
                    (
                        c.lemma.as_str(),
                        c.inflection_stripped
                            .iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>()
                == vec![("பல்", vec![]), ("கலை", vec!["உம்"])]
        }));
        assert!(!palkalaiyum_free.splits.iter().any(|s| {
            s.constituents
                .iter()
                .any(|c| c.lemma == "கல்" && c.inflection_stripped == ["உம்", "ஐ"])
        }));

        // Pack-backed attested inner root (மலர் attested, மலரை not attested) recovers மலர் + ['உம்', 'ஐ'].
        let ponmalaraiyum_lex = morph_split_compound("பொன்மலரையும்", &opts, Some(&reg)).unwrap();
        assert_eq!(ponmalaraiyum_lex.splits.len(), 1);
        assert!(ponmalaraiyum_lex.splits[0].all_lexicon_verified);
        assert_eq!(
            ponmalaraiyum_lex.splits[0]
                .constituents
                .iter()
                .map(|c| {
                    (
                        c.lemma.as_str(),
                        c.inflection_stripped
                            .iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>(),
            vec![("பொன்", vec![]), ("மலர்", vec!["உம்", "ஐ"])]
        );

        // Pack-free unverified bare accusative on மலரையும் preserves மலரை + ['உம்'].
        let ponmalaraiyum_free = morph_split_compound("பொன்மலரையும்", &opts, None).unwrap();
        assert!(ponmalaraiyum_free.splits.iter().any(|s| {
            s.constituents
                .iter()
                .map(|c| {
                    (
                        c.lemma.as_str(),
                        c.inflection_stripped
                            .iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>()
                == vec![("பொன்", vec![]), ("மலரை", vec!["உம்"])]
        }));

        // Pack-free reviewed oblique accusative + clitic (kurriyalugaram_drop) retains கொத்து + ['உம்', 'ஐ'].
        let kottaiyum_free = morph_split_compound("மலர்க்கொத்தையும்", &opts, None).unwrap();
        assert!(kottaiyum_free.splits.iter().any(|s| {
            s.constituents
                .iter()
                .map(|c| {
                    (
                        c.lemma.as_str(),
                        c.inflection_stripped
                            .iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>()
                == vec![("மலர்", vec![]), ("கொத்து", vec!["உம்", "ஐ"])]
        }));
    }

    #[test]
    fn plural_kal_and_kkal_with_case_and_clitic_boundary_disambiguation() {
        let reg = synthetic_pack();
        let mut entries: Vec<CompactEntry> = ["வாழை", "பூ", "வாழைப்பூ", "கள்"]
            .into_iter()
            .enumerate()
            .map(|(idx, hw)| CompactEntry {
                entry_id: format!("t028_kal_{idx}"),
                headword: hw.to_owned(),
                pos: Some("NOUN".to_owned()),
                source_id: "tamil-morph-test-fixture".to_owned(),
                ..CompactEntry::default()
            })
            .collect();
        entries.push(CompactEntry {
            entry_id: "t028_kal_extra".to_owned(),
            headword: "மலர்க்கொத்து".to_owned(),
            pos: Some("NOUN".to_owned()),
            source_id: "tamil-morph-test-fixture".to_owned(),
            ..CompactEntry::default()
        });
        let poo_bytes = tamil_lexicon::build_compact_pack(&tamil_lexicon::CompactPackInput {
            pack_id: "morph_split_compound_kal_kkal".to_owned(),
            pack_tier: tamil_lexicon::PackTier::VerifiedOpen,
            rights_status: "test-fixture".to_owned(),
            license: "Apache-2.0".to_owned(),
            dataset_version: "test-fixture-1".to_owned(),
            description: "Synthetic plural கள்/க்கள் disambiguation fixture".to_owned(),
            source_ids: vec!["tamil-morph-test-fixture".to_owned()],
            attribution_notice: "Synthetic data supplied by the test".to_owned(),
            entries,
            relations: Vec::new(),
            build_folded_index: false,
        })
        .unwrap();
        let mut poo_reg = PackRegistry::new();
        poo_reg.load_pack_bytes(poo_bytes).unwrap();

        let opts = CompoundOptions::default();

        for (word, expected_lemmas, expected_infl) in [
            ("மலர்க்கொத்துகளில்", vec!["மலர்", "கொத்து"], vec!["இல்", "கள்"]),
            ("மரக்கலங்களில்", vec!["மரம்", "கலம்"], vec!["இல்", "கள்"]),
            ("மரக்கலங்களிலும்", vec!["மரம்", "கலம்"], vec!["உம்", "இல்", "கள்"]),
            (
                "மலர்க்கொத்துகளையும்",
                vec!["மலர்", "கொத்து"],
                vec!["உம்", "ஐ", "கள்"],
            ),
        ] {
            for lex in [Some(&reg as &dyn LexiconStore), None] {
                let res = morph_split_compound(word, &opts, lex).unwrap();
                assert!(
                    res.splits
                        .iter()
                        .all(|s| s.constituents.iter().all(|c| c.lemma != "கள்")),
                    "{word} (lex={}) must not promote false lexical கள்: {:?}",
                    lex.is_some(),
                    res.splits
                );
                assert!(
                    res.splits.iter().any(|s| {
                        s.constituents
                            .iter()
                            .map(|c| c.lemma.as_str())
                            .collect::<Vec<_>>()
                            == expected_lemmas
                            && s.constituents.last().unwrap().inflection_stripped == expected_infl
                    }),
                    "{word} (lex={}) missing expected split {:?} + {:?}: {:?}",
                    lex.is_some(),
                    expected_lemmas,
                    expected_infl,
                    res.splits
                );
            }
        }

        // வாழைப்பூக்கள் and வாழைப்பூக்களில் must recover வாழை + பூ (never வாழைப்பூ + கள்).
        for (word, expected_infl) in [
            ("வாழைப்பூக்கள்", vec!["க்கள்"]),
            ("வாழைப்பூக்களில்", vec!["இல்", "க்கள்"]),
        ] {
            for lex in [Some(&poo_reg as &dyn LexiconStore), None] {
                let res = morph_split_compound(word, &opts, lex).unwrap();
                assert!(
                    res.splits
                        .iter()
                        .all(|s| s.constituents.iter().all(|c| c.lemma != "கள்")),
                    "{word} (lex={}) must not promote false lexical கள்: {:?}",
                    lex.is_some(),
                    res.splits
                );
                assert!(
                    res.splits.iter().any(|s| {
                        s.constituents
                            .iter()
                            .map(|c| c.lemma.as_str())
                            .collect::<Vec<_>>()
                            == vec!["வாழை", "பூ"]
                            && s.constituents.last().unwrap().inflection_stripped == expected_infl
                    }),
                    "{word} (lex={}) missing வாழை + பூ {:?}: {:?}",
                    lex.is_some(),
                    expected_infl,
                    res.splits
                );
            }
        }

        // Genuine lexical கள் in கட்செவி remains intact.
        let katsevi = morph_split_compound("கட்செவி", &opts, Some(&reg)).unwrap();
        assert!(katsevi.splits.iter().any(|s| {
            s.all_lexicon_verified
                && s.constituents
                    .iter()
                    .map(|c| c.lemma.as_str())
                    .collect::<Vec<_>>()
                    == vec!["கள்", "செவி"]
        }));
    }

    #[test]
    fn nested_compound_and_light_stem_share_max64_budget_without_false_truncation() {
        let reg = synthetic_pack();
        let mut engine = super::CompoundEngine::new(false, Some(&reg));
        let splits = engine.split_node("பல்கலைக்கழகத்தில்", true, 3, true).unwrap();
        assert!(!splits.is_empty());
        assert!(!engine.is_budget_truncated());
        assert!(engine.search_budget.proposals_used() <= crate::MAX_INVERSE_PROPOSALS);
        assert!(engine.search_budget.states_used() <= crate::MAX_CHART_STATES);
    }
}
