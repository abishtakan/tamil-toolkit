//! Core acyclic 4-stage forward Sandhi pipeline, branch deduplication, canonical ranking, and rule queries.

use crate::closed_class;
use crate::context::{
    AlterationKind, DerivationStep, GrammaticalRelation, JoinAlternative, PunarchiChapter,
    PunarchiContext, PunarchiError, PunarchiJoinResult, PunarchiProfile,
};
use crate::fast_tamil::{
    fast_compose_uyirmei_nfc, fast_first_unit_nfc, fast_is_independent_uyir_nfc, fast_is_mei_nfc,
    fast_is_native_mei, fast_last_unit_nfc, fast_normalize_nfc,
};
use crate::meyyeeru;
use crate::phonology::has_boundary_barrier;
use crate::tables::{self, SutraInventoryEntry};
use crate::urupu::{self, StagedChain};
use crate::uyireeru;
use std::borrow::Cow;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct RelationTrack {
    pub needs_alvazhi: bool,
    pub needs_vetrumai: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct StepMeta {
    pub count: u8,
    pub primary_sutra: u16,
    pub last_sutra: u16,
    pub has_193: bool,
}

impl StepMeta {
    #[inline]
    pub(crate) fn record(&mut self, sutra: u16) {
        self.count = self.count.saturating_add(1);
        self.last_sutra = sutra;
        if sutra == 193 {
            self.has_193 = true;
        }
        if sutra != 204 && sutra != 153 {
            if self.primary_sutra == 0 || self.primary_sutra == 204 || self.primary_sutra == 153 {
                self.primary_sutra = sutra;
            }
        } else if self.primary_sutra == 0 {
            self.primary_sutra = sutra;
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct EvalState {
    pub s: BoundaryState,
    pub meta: StepMeta,
}

impl EvalState {
    #[inline]
    pub(crate) fn from_boundary(s: BoundaryState) -> Self {
        let mut meta = StepMeta::default();
        for st in &s.steps {
            meta.record(st.sutra);
        }
        Self { s, meta }
    }

    #[inline]
    pub(crate) fn new_plain(left: String, right: String) -> Self {
        Self {
            s: BoundaryState::new(left, right),
            meta: StepMeta::default(),
        }
    }

    #[inline]
    pub(crate) fn push_step<const TRACE: bool>(
        &mut self,
        sutra: u16,
        rule_id: &str,
        stage: u8,
        transform: AlterationKind,
        before: impl FnOnce(&str, &str) -> String,
        after: impl FnOnce(&str, &str) -> String,
    ) {
        self.meta.record(sutra);
        if TRACE {
            let b = before(&self.s.left, &self.s.right);
            let a = after(&self.s.left, &self.s.right);
            self.s.steps.push(DerivationStep {
                sutra,
                rule_id: rule_id.to_owned(),
                stage,
                transform,
                before: b,
                after: a,
            });
        }
    }
}

pub(crate) enum SmallStates {
    One(EvalState),
    Two(EvalState, EvalState),
    Many(Vec<EvalState>),
}

impl SmallStates {
    #[inline]
    pub(crate) fn into_boundary_vec(self) -> Vec<BoundaryState> {
        match self {
            Self::One(a) => vec![a.s],
            Self::Two(a, b) => vec![a.s, b.s],
            Self::Many(v) => v.into_iter().map(|e| e.s).collect(),
        }
    }
}

/// Transient per-boundary state preventing downstream general rules from clobbering upstream exceptions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BoundaryFlags {
    /// Marks derived finals (`விதியீறு`) such as `வட்டம்->வட்ட`, `ஆடு->ஆட்டு`.
    pub is_derived_final: bool,
    /// Blocks Sutra 165 Vallinam doubling (`167, 168, 171, 173, 174, 177, 178, 179, 181, 182, 201`).
    pub block_165: bool,
    /// Forces Sutra 165 Vallinam doubling (`165.2` `நொ/து`, `183` `டு/று`, `242.2` `கு`).
    pub force_165: bool,
    /// Suppresses Sutra 205 Thanikkuril doubling (`247.5` pronouns + `250.3` `அவ்/இவ்/உவ்/எவ்`).
    pub suppress_205: bool,
    /// Forces Sutra 205 coda doubling on appended short-vowel Chariyais (`நம்/தம்/நும்` in `எல்லாநம்மை`).
    pub force_205: bool,
    /// Marks appended short-vowel `ம்`-final Chariyai (`நம்/தம்/நும்/அம்`) so `219` assimilates instead of deleting `ம்`.
    pub is_short_chariyai_m: bool,
    /// Blocks Sutra 209 `ன் -> ற்` stop mutation on Chariyai `அன்/இன்/ன்` before content words (`அதன்கோடு`, `நாட்டின்கண்`, `ஆன்கோடு`).
    pub block_209_stop: bool,
    /// Marks `அத்து` Chariyai segment so Sutra 252 fires in Stage 3A before Sutra 162.
    pub is_chariyai_attu: bool,
    /// Records pre-mutation `(left_final, orig_right_initial)` from Stage 3B (`237`) for Stage 3C (`209/210/227/228/229`).
    pub triggered_237: Option<(char, char)>,
    /// Blocks Sutra 229 deletion (e.g. `மேற்கு + திசை -> மேற்றிசை` in Sutra 186).
    pub block_229: bool,
    /// Marks Sutra 186 direction-derived `கீழ்` (`கிழக்கு -> கீழ்`) so Sutra 226 does not demote `கீழ்க்கடல்`/`கீழ்த்திசை`.
    pub is_direction_keezh: bool,
    /// Marks Sutra 136 `-மை` dropped stems (`Panputhogai` *Alvazhi*) so `209` does not emit bogus `Vetrumai` variants.
    pub is_panputhogai_stem: bool,
}

/// Active boundary state threaded through Stages 1 -> 2 -> 3A -> 3B -> 3C -> 3D -> 4.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryState {
    pub left: String,
    pub right: String,
    pub flags: BoundaryFlags,
    pub steps: Vec<DerivationStep>,
    pub required_context: Option<String>,
    pub optional_variant: bool,
    pub poetic: bool,
    pub priority_rank: u32,
}

impl BoundaryState {
    pub fn new(left: String, right: String) -> Self {
        Self {
            left,
            right,
            flags: BoundaryFlags::default(),
            steps: Vec::new(),
            required_context: None,
            optional_variant: false,
            poetic: false,
            priority_rank: 100,
        }
    }
}

/// One segment in a Stage 2 multi-segment chain folded left-to-right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoldSegment {
    pub text: String,
    pub flags: BoundaryFlags,
}

impl FoldSegment {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            flags: BoundaryFlags::default(),
        }
    }

    pub fn with_flags(text: impl Into<String>, flags: BoundaryFlags) -> Self {
        Self {
            text: text.into(),
            flags,
        }
    }
}

/// Candidate derivation branch produced during pipeline evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    pub surface: String,
    pub steps: Vec<DerivationStep>,
    pub required_context: Option<String>,
    pub optional_variant: bool,
    pub poetic: bool,
    pub priority_rank: u32,
}

impl Branch {
    pub fn primary_transform(&self) -> AlterationKind {
        let mut saw_thonral = false;
        let mut saw_thirithal = false;
        let mut saw_keduthal = false;
        for step in &self.steps {
            match step.transform {
                AlterationKind::Iyalbu => {}
                AlterationKind::Thonral => saw_thonral = true,
                AlterationKind::Thirithal => saw_thirithal = true,
                AlterationKind::Keduthal => saw_keduthal = true,
            }
        }
        match (saw_thirithal, saw_keduthal, saw_thonral) {
            (true, _, _) => AlterationKind::Thirithal,
            (false, true, true) => AlterationKind::Thirithal,
            (false, true, false) => AlterationKind::Keduthal,
            (false, false, true) => AlterationKind::Thonral,
            (false, false, false) => AlterationKind::Iyalbu,
        }
    }

    fn rule_signature(&self) -> Vec<&str> {
        self.steps.iter().map(|s| s.rule_id.as_str()).collect()
    }

    pub(crate) fn sort_key(&self) -> (u8, u8, u32, u16, &str) {
        let poetic_key = u8::from(self.poetic);
        let optional_key = u8::from(self.optional_variant || self.required_context.is_some());
        let first_sutra = self
            .steps
            .iter()
            .find(|s| s.sutra != 153 && s.sutra != 204)
            .or_else(|| self.steps.first())
            .map_or(u16::MAX, |s| s.sutra);
        (
            poetic_key,
            optional_key,
            self.priority_rank,
            first_sutra,
            self.surface.as_str(),
        )
    }
}

/// Return the full 117-sutra inventory for `profile`.
pub fn punarchi_rules(profile: PunarchiProfile) -> &'static [SutraInventoryEntry] {
    match profile {
        PunarchiProfile::NannoolV1 => tables::INVENTORY,
    }
}

/// Filter the 117-sutra inventory by optional chapter and/or exact sutra number.
pub fn punarchi_rules_filtered(
    profile: PunarchiProfile,
    chapter: Option<PunarchiChapter>,
    sutra: Option<u16>,
) -> Result<Vec<SutraInventoryEntry>, PunarchiError> {
    let entries = punarchi_rules(profile);
    if let Some(num) = sutra {
        let Some(entry) = tables::inventory_entry(num) else {
            return Err(PunarchiError::SutraOutOfRange);
        };
        if let Some(ch) = chapter {
            if entry.chapter != ch.as_str() {
                return Ok(Vec::new());
            }
        }
        return Ok(vec![*entry]);
    }

    let out = match chapter {
        Some(ch) => entries
            .iter()
            .copied()
            .filter(|e| e.chapter == ch.as_str())
            .collect(),
        None => entries.to_vec(),
    };
    Ok(out)
}

/// Stage 4: Orthographic fusion (Sutra 204 *Udalmel Uyir*) + canonical NFC normalization.
pub fn apply_stage_4_fusion(left: &str, right: &str, steps: &mut Vec<DerivationStep>) -> String {
    let left_cow = fast_normalize_nfc(left);
    let right_cow = fast_normalize_nfc(right);
    let left_nfc = left_cow.as_ref();
    let right_nfc = right_cow.as_ref();

    if let (Some(last_l), Some(first_r)) =
        (fast_last_unit_nfc(left_nfc), fast_first_unit_nfc(right_nfc))
    {
        if fast_is_mei_nfc(last_l)
            && fast_is_native_mei(last_l)
            && fast_is_independent_uyir_nfc(first_r)
        {
            if let Some(fused) = fast_compose_uyirmei_nfc(last_l, first_r) {
                let prefix = &left_nfc[..left_nfc.len() - last_l.len()];
                let suffix = &right_nfc[first_r.len()..];
                let mut joined = String::with_capacity(prefix.len() + fused.len() + suffix.len());
                joined.push_str(prefix);
                joined.push_str(fused);
                joined.push_str(suffix);
                let after = match fast_normalize_nfc(&joined) {
                    Cow::Borrowed(_) => joined,
                    Cow::Owned(norm) => norm,
                };
                let mut before = String::with_capacity(left_nfc.len() + 3 + right_nfc.len());
                before.push_str(left_nfc);
                before.push_str(" + ");
                before.push_str(right_nfc);
                steps.push(DerivationStep {
                    sutra: 204,
                    rule_id: "nannool_204_udalmel_uyir".to_owned(),
                    stage: 4,
                    transform: AlterationKind::Iyalbu,
                    before,
                    after: after.clone(),
                });
                return after;
            }
        }
    }

    let mut joined = String::with_capacity(left_nfc.len() + right_nfc.len());
    joined.push_str(left_nfc);
    joined.push_str(right_nfc);
    match fast_normalize_nfc(&joined) {
        Cow::Borrowed(_) => joined,
        Cow::Owned(norm) => norm,
    }
}

#[inline]
pub(crate) fn stage_4_matches_target_nfc(
    left_nfc: &str,
    right_nfc: &str,
    target: &str,
) -> (bool, bool) {
    if let (Some(last_l), Some(first_r)) =
        (fast_last_unit_nfc(left_nfc), fast_first_unit_nfc(right_nfc))
    {
        if fast_is_mei_nfc(last_l)
            && fast_is_native_mei(last_l)
            && fast_is_independent_uyir_nfc(first_r)
        {
            if let Some(fused) = fast_compose_uyirmei_nfc(last_l, first_r) {
                let prefix = &left_nfc[..left_nfc.len() - last_l.len()];
                let suffix = &right_nfc[first_r.len()..];
                let expected_len = prefix.len() + fused.len() + suffix.len();
                let matched = target.len() == expected_len
                    && target.starts_with(prefix)
                    && target[prefix.len()..].starts_with(fused)
                    && target.ends_with(suffix);
                return (matched, true);
            }
        }
    }

    let decomposable_seam = matches!(
        (left_nfc.chars().next_back(), right_nfc.chars().next()),
        (Some('\u{0BC6}'), Some('\u{0BBE}' | '\u{0BD7}'))
            | (Some('\u{0BC7}'), Some('\u{0BBE}'))
            | (Some('\u{0B92}'), Some('\u{0BD7}'))
    );
    if !decomposable_seam {
        let matched = target.len() == left_nfc.len() + right_nfc.len()
            && target.starts_with(left_nfc)
            && target.ends_with(right_nfc);
        return (matched, false);
    }

    let mut joined = String::with_capacity(left_nfc.len() + right_nfc.len());
    joined.push_str(left_nfc);
    joined.push_str(right_nfc);
    let norm = fast_normalize_nfc(&joined);
    (norm.as_ref() == target, false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProbeOutcome {
    NoMatch,
    MatchedDirect,
    NeedsFull { s1: bool, s2: bool },
}

#[derive(Default)]
pub(crate) struct SplitScratch {
    left: String,
    right: String,
}

/// Evaluate Stages `3A -> 3B -> 3C -> 3D -> 4` across a single boundary state.
pub fn evaluate_boundary(
    state: BoundaryState,
    context: &PunarchiContext,
    emit_passthrough_if_empty: bool,
) -> Vec<Branch> {
    evaluate_boundary_filtered(state, context, emit_passthrough_if_empty, None)
}

fn boundary_matches_target_no_trace(
    state: &BoundaryState,
    context: &PunarchiContext,
    target_surface: &str,
    poetic: bool,
) -> bool {
    let mut es = EvalState::new_plain(state.left.clone(), state.right.clone());
    es.s.flags = state.flags;
    es.s.poetic = state.poetic;
    let es_3b = meyyeeru::apply_stage_3b_eval::<false>(es);
    let is_cons_final = fast_last_unit_nfc(&es_3b.s.left)
        .is_some_and(|u| fast_is_mei_nfc(u) && fast_is_native_mei(u));
    let mut dummy_track = RelationTrack::default();
    let s_3c_list = if is_cons_final {
        meyyeeru::apply_stage_3c_consonant_final_eval::<false>(es_3b, context, &mut dummy_track)
    } else {
        uyireeru::apply_stage_3c_vowel_final_eval::<false>(es_3b, context, &mut dummy_track)
    };
    let check_one = |es_3c: EvalState| -> bool {
        if es_3c.s.poetic && !poetic {
            return false;
        }
        let es_3d = meyyeeru::apply_stage_3d_eval::<false>(es_3c);
        if es_3d.s.poetic && !poetic {
            return false;
        }
        stage_4_matches_target_nfc(&es_3d.s.left, &es_3d.s.right, target_surface).0
    };
    match s_3c_list {
        SmallStates::One(a) => check_one(a),
        SmallStates::Two(a, b) => check_one(a) || check_one(b),
        SmallStates::Many(v) => v.into_iter().any(check_one),
    }
}

fn evaluate_boundary_filtered(
    state: BoundaryState,
    context: &PunarchiContext,
    emit_passthrough_if_empty: bool,
    target_filter: Option<(&str, bool)>,
) -> Vec<Branch> {
    let steps_before_fold = state.steps.len();

    // Stage 3A: Pre-glide boundary overrides (`252`, `163`, `106`, `R163.4`).
    // When Stage 3A fires (`Some`), it bypasses Stage 3B/3C and proceeds directly to Stage 3D -> Stage 4.
    let s_3c_list = match uyireeru::apply_stage_3a_inner(state, context) {
        Ok(override_states) => SmallStates::Many(
            override_states
                .into_iter()
                .map(EvalState::from_boundary)
                .collect(),
        ),
        Err(state) => {
            if let Some((target_surface, poetic)) = target_filter {
                if !boundary_matches_target_no_trace(&state, context, target_surface, poetic) {
                    return Vec::new();
                }
            }
            run_stage_3bc_eval(EvalState::from_boundary(state), context)
        }
    };

    finish_stage_3d_4(
        s_3c_list,
        steps_before_fold,
        emit_passthrough_if_empty,
        target_filter,
    )
}

#[inline]
fn run_stage_3bc_eval(es: EvalState, context: &PunarchiContext) -> SmallStates {
    let es_3b = meyyeeru::apply_stage_3b_eval::<true>(es);
    let is_cons_final = fast_last_unit_nfc(&es_3b.s.left)
        .is_some_and(|u| fast_is_mei_nfc(u) && fast_is_native_mei(u));
    let mut dummy_track = RelationTrack::default();
    if is_cons_final {
        meyyeeru::apply_stage_3c_consonant_final_eval::<true>(es_3b, context, &mut dummy_track)
    } else {
        uyireeru::apply_stage_3c_vowel_final_eval::<true>(es_3b, context, &mut dummy_track)
    }
}

fn finish_stage_3d_4(
    s_3c_list: SmallStates,
    steps_before_fold: usize,
    emit_passthrough_if_empty: bool,
    target_filter: Option<(&str, bool)>,
) -> Vec<Branch> {
    let cap = match &s_3c_list {
        SmallStates::One(_) => 1,
        SmallStates::Two(_, _) => 2,
        SmallStates::Many(v) => v.len(),
    };
    let mut branches = Vec::with_capacity(cap);
    let mut push_one = |es_3c: EvalState| {
        if let Some((_, poetic)) = target_filter {
            if es_3c.s.poetic && !poetic {
                return;
            }
        }
        let mut s_3d = meyyeeru::apply_stage_3d_eval::<true>(es_3c).s;
        let mut matched_204 = None;
        if let Some((target_surface, poetic)) = target_filter {
            if s_3d.poetic && !poetic {
                return;
            }
            let (matched, used_204) =
                stage_4_matches_target_nfc(&s_3d.left, &s_3d.right, target_surface);
            if !matched {
                return;
            }
            matched_204 = Some((target_surface, used_204));
        }
        let steps_before_s4 = s_3d.steps.len();
        let need_fallback = s_3d.steps.is_empty() && emit_passthrough_if_empty;
        let before_fallback = if need_fallback {
            let mut b = String::with_capacity(s_3d.left.len() + 3 + s_3d.right.len());
            b.push_str(&s_3d.left);
            b.push_str(" + ");
            b.push_str(&s_3d.right);
            Some(b)
        } else {
            None
        };
        let surface = if let Some((target_surface, used_204)) = matched_204 {
            let out = target_surface.to_owned();
            if used_204 {
                let mut before = String::with_capacity(s_3d.left.len() + 3 + s_3d.right.len());
                before.push_str(&s_3d.left);
                before.push_str(" + ");
                before.push_str(&s_3d.right);
                s_3d.steps.push(DerivationStep {
                    sutra: 204,
                    rule_id: "nannool_204_udalmel_uyir".to_owned(),
                    stage: 4,
                    transform: AlterationKind::Iyalbu,
                    before,
                    after: out.clone(),
                });
            }
            out
        } else {
            apply_stage_4_fusion(&s_3d.left, &s_3d.right, &mut s_3d.steps)
        };
        if let Some(before) = before_fallback {
            if s_3d.steps.is_empty() {
                s_3d.steps.push(DerivationStep {
                    sutra: 153,
                    rule_id: "nannool_153_iyalbu_passthrough".to_owned(),
                    stage: 4,
                    transform: AlterationKind::Iyalbu,
                    before,
                    after: surface.clone(),
                });
            }
        }
        if s_3d.steps.len() == steps_before_s4 && s_3d.steps.len() > steps_before_fold {
            // Final Stage 3 step completes this boundary directly without a Stage 4 `204` fusion step.
            if let Some(last_step) = s_3d.steps.last_mut() {
                last_step.after = surface.clone();
            }
        } else if emit_passthrough_if_empty
            && s_3d.steps.len() == steps_before_s4
            && s_3d.steps.last().is_some_and(|st| st.after.contains(" + "))
        {
            if let Some(last_step) = s_3d.steps.last_mut() {
                last_step.after = surface.clone();
            }
        }
        branches.push(Branch {
            surface,
            steps: s_3d.steps,
            required_context: s_3d.required_context,
            optional_variant: s_3d.optional_variant,
            poetic: s_3d.poetic,
            priority_rank: s_3d.priority_rank,
        });
    };

    match s_3c_list {
        SmallStates::One(a) => push_one(a),
        SmallStates::Two(a, b) => {
            push_one(a);
            push_one(b);
        }
        SmallStates::Many(v) => {
            for a in v {
                push_one(a);
            }
        }
    }
    branches
}

/// Fold a Stage 2 multi-segment chain strictly left-to-right through Stages 3A -> 4.
fn fold_chain(chain: StagedChain, context: &PunarchiContext) -> Vec<Branch> {
    fold_chain_filtered(chain, context, None)
}

fn fold_chain_filtered(
    chain: StagedChain,
    context: &PunarchiContext,
    target_filter: Option<(&str, bool)>,
) -> Vec<Branch> {
    if chain.segments.is_empty() {
        return Vec::new();
    }
    if chain.segments.len() == 1 {
        let b = Branch {
            surface: fast_normalize_nfc(&chain.segments[0].text).into_owned(),
            steps: chain.steps,
            required_context: chain.required_context,
            optional_variant: chain.optional_variant,
            poetic: chain.poetic,
            priority_rank: chain.priority_rank,
        };
        if let Some((target_surface, poetic)) = target_filter {
            if (b.poetic && !poetic) || b.surface != target_surface {
                return Vec::new();
            }
        }
        return vec![b];
    }
    if chain.segments.len() == 2 {
        let mut segs = chain.segments.into_iter();
        let first_seg = segs.next().expect("len == 2");
        let second_seg = segs.next().expect("len == 2");
        let mut flags = first_seg.flags;
        flags.is_chariyai_attu = second_seg.flags.is_chariyai_attu;
        let state = BoundaryState {
            left: first_seg.text,
            right: second_seg.text,
            flags,
            steps: chain.steps,
            required_context: chain.required_context,
            optional_variant: chain.optional_variant,
            poetic: chain.poetic,
            priority_rank: chain.priority_rank,
        };
        return evaluate_boundary_filtered(state, context, true, target_filter);
    }

    let mut active: Vec<(Branch, BoundaryFlags)> = vec![(
        Branch {
            surface: chain.segments[0].text.clone(),
            steps: chain.steps,
            required_context: chain.required_context,
            optional_variant: chain.optional_variant,
            poetic: chain.poetic,
            priority_rank: chain.priority_rank,
        },
        chain.segments[0].flags,
    )];

    let last_idx = chain.segments.len() - 1;
    for (idx, next_seg) in chain.segments.iter().enumerate().skip(1) {
        let is_final_fold = idx == last_idx;
        let fold_filter = if is_final_fold { target_filter } else { None };
        let mut next_active = Vec::new();
        for (acc_branch, acc_flags) in active {
            let mut fold_flags = acc_flags;
            fold_flags.is_chariyai_attu = next_seg.flags.is_chariyai_attu;
            let state = BoundaryState {
                left: acc_branch.surface,
                right: next_seg.text.clone(),
                flags: fold_flags,
                steps: acc_branch.steps,
                required_context: acc_branch.required_context,
                optional_variant: acc_branch.optional_variant,
                poetic: acc_branch.poetic,
                priority_rank: acc_branch.priority_rank,
            };
            let mut outgoing_flags = next_seg.flags;
            outgoing_flags.is_chariyai_attu = false;
            for b in evaluate_boundary_filtered(state, context, is_final_fold, fold_filter) {
                next_active.push((b, outgoing_flags));
            }
        }
        active = next_active;
    }

    active.into_iter().map(|(b, _)| b).collect()
}

/// Join two words through the acyclic 4-stage pipeline.
pub fn punarchi_join(
    first: &str,
    second: &str,
    context: &PunarchiContext,
    profile: PunarchiProfile,
) -> Result<PunarchiJoinResult, PunarchiError> {
    if first.trim().is_empty() || second.trim().is_empty() {
        return Err(PunarchiError::EmptyInput);
    }
    context.validate()?;

    // Stage 0: Non-Tamil / ZWJ / ZWNJ boundary barrier -> verbatim Iyalbu passthrough.
    if has_boundary_barrier(first, second) {
        let surface = format!("{first}{second}");
        return Ok(PunarchiJoinResult {
            profile,
            surface: surface.clone(),
            transform: AlterationKind::Iyalbu,
            steps: vec![DerivationStep {
                sutra: 153,
                rule_id: "nannool_153_iyalbu_passthrough".to_owned(),
                stage: 4,
                transform: AlterationKind::Iyalbu,
                before: format!("{first} + {second}"),
                after: surface,
            }],
            alternatives: Vec::new(),
        });
    }

    let first_cow = fast_normalize_nfc(first);
    let second_cow = fast_normalize_nfc(second);
    let branches = punarchi_join_nfc_branches(first_cow.as_ref(), second_cow.as_ref(), context);
    finalize_branches(profile, branches)
}

/// Internal zero-overhead branch evaluation for pre-validated NFC Tamil inputs.
pub(crate) fn punarchi_join_nfc_branches(
    first_nfc: &str,
    second_nfc: &str,
    context: &PunarchiContext,
) -> Vec<Branch> {
    // Promote Unspecified relation to Vetrumai for unambiguous overt case suffixes.
    let mut effective_ctx = context.clone();
    if effective_ctx.relation == GrammaticalRelation::Unspecified
        && effective_ctx.subtype.is_none()
        && matches!(
            second_nfc,
            "ஐ" | "ஆல்" | "ஆன்" | "ஒடு" | "ஓடு" | "கு" | "இன்" | "ஆது"
        )
    {
        effective_ctx.relation = GrammaticalRelation::Vetrumai;
    }

    // Stage 1: Panpuppeyar (136) -> Closed-class (186-199, 247, named) -> Pre-elision Kurriyalugaram (183-185).
    let stage1_outputs = closed_class::apply_stage_1(first_nfc, second_nfc, &effective_ctx);

    let mut branches = Vec::new();
    for item in stage1_outputs {
        if item.finalized {
            let s = item.state;
            let surface = match fast_normalize_nfc(&s.left) {
                Cow::Borrowed(_) => s.left,
                Cow::Owned(norm) => norm,
            };
            branches.push(Branch {
                surface,
                steps: s.steps,
                required_context: s.required_context,
                optional_variant: s.optional_variant,
                poetic: s.poetic,
                priority_rank: s.priority_rank,
            });
            continue;
        }
        // Stage 2: Urupu & Chariyai staging -> multi-segment left-to-right fold (Stages 3A -> 4).
        let chains = urupu::apply_stage_2(item.state, &effective_ctx);
        for chain in chains {
            branches.extend(fold_chain(chain, &effective_ctx));
        }
    }
    branches
}

/// Direct Stage 3B -> 4 evaluation (when Stage 1, 2, 3A are known inapplicable) filtered to `surface_nfc`.
pub(crate) fn collect_branches_after_stage_3a(
    first_nfc: &str,
    second_nfc: &str,
    context: &PunarchiContext,
    surface_nfc: &str,
    poetic: bool,
) -> Vec<Branch> {
    let effective_ctx = effective_split_context(second_nfc, context);
    let mut es = EvalState::new_plain(first_nfc.to_owned(), second_nfc.to_owned());
    if second_nfc == "கு" {
        es.s.flags.force_165 = true;
    }
    let s_3c_list = run_stage_3bc_eval(es, effective_ctx.as_ref());
    finish_stage_3d_4(s_3c_list, 0, true, Some((surface_nfc, poetic)))
}

#[inline]
fn effective_split_context<'a>(
    second_nfc: &str,
    context: &'a PunarchiContext,
) -> Cow<'a, PunarchiContext> {
    if context.relation == GrammaticalRelation::Unspecified
        && context.subtype.is_none()
        && matches!(
            second_nfc,
            "ஐ" | "ஆல்" | "ஆன்" | "ஒடு" | "ஓடு" | "கு" | "இன்" | "ஆது"
        )
    {
        let mut c = context.clone();
        c.relation = GrammaticalRelation::Vetrumai;
        Cow::Owned(c)
    } else {
        Cow::Borrowed(context)
    }
}

pub(crate) fn punarchi_join_nfc_branches_split(
    first_nfc: &str,
    second_nfc: &str,
    context: &PunarchiContext,
    surface_nfc: &str,
    poetic: bool,
    run_s1: bool,
    run_s2: bool,
) -> Vec<Branch> {
    let effective_ctx = effective_split_context(second_nfc, context);
    let ctx_ref = effective_ctx.as_ref();
    let filter = Some((surface_nfc, poetic));

    if !run_s1 {
        let mut initial = BoundaryState::new(first_nfc.to_owned(), second_nfc.to_owned());
        if !run_s2 {
            if initial.right == "கு" {
                initial.flags.force_165 = true;
            }
            return evaluate_boundary_filtered(initial, ctx_ref, true, filter);
        }
        let chains = urupu::apply_stage_2(initial, ctx_ref);
        let mut branches = Vec::new();
        for chain in chains {
            branches.extend(fold_chain_filtered(chain, ctx_ref, filter));
        }
        return branches;
    }

    let stage1_outputs = closed_class::apply_stage_1(first_nfc, second_nfc, ctx_ref);
    let mut branches = Vec::new();
    for item in stage1_outputs {
        if item.finalized {
            let s = item.state;
            if s.poetic && !poetic {
                continue;
            }
            let surface = match fast_normalize_nfc(&s.left) {
                Cow::Borrowed(_) => s.left,
                Cow::Owned(norm) => norm,
            };
            if surface != surface_nfc {
                continue;
            }
            branches.push(Branch {
                surface,
                steps: s.steps,
                required_context: s.required_context,
                optional_variant: s.optional_variant,
                poetic: s.poetic,
                priority_rank: s.priority_rank,
            });
            continue;
        }
        // Stage 1 can produce a stem that licenses a Stage 2 increment.
        for chain in urupu::apply_stage_2(item.state, ctx_ref) {
            branches.extend(fold_chain_filtered(chain, ctx_ref, filter));
        }
    }
    branches
}

/// Fast split-verification probe that avoids Stage 1/2/3A/step/surface allocations when
/// `(first_nfc, second_nfc)` neither triggers Stage 1/2/3A nor yields an unseen target match.
#[allow(clippy::too_many_arguments)]
pub(crate) fn probe_join_for_split(
    first_nfc: &str,
    second_nfc: &str,
    context: &PunarchiContext,
    surface_nfc: &str,
    poetic: bool,
    track: &mut RelationTrack,
    local_seen_sutras: &[u16],
    scratch: &mut SplitScratch,
) -> ProbeOutcome {
    let mut effective_ctx = context.clone();
    if effective_ctx.relation == GrammaticalRelation::Unspecified
        && effective_ctx.subtype.is_none()
        && matches!(
            second_nfc,
            "ஐ" | "ஆல்" | "ஆன்" | "ஒடு" | "ஓடு" | "கு" | "இன்" | "ஆது"
        )
    {
        effective_ctx.relation = GrammaticalRelation::Vetrumai;
        track.needs_alvazhi = true;
    }

    let s1 =
        closed_class::stage_1_might_apply_and_track(first_nfc, second_nfc, &effective_ctx, track);
    let s2 = urupu::stage_2_might_apply_and_track(first_nfc, second_nfc, &effective_ctx, track);
    let s3a = uyireeru::stage_3a_might_apply(first_nfc, second_nfc, &effective_ctx);
    if s1 || s2 || s3a {
        return ProbeOutcome::NeedsFull { s1, s2 };
    }

    // Fast direct Stage 3B -> 3C -> 3D -> 4 evaluation with `TRACE = false`, reusing scratch buffers.
    let mut left_buf = std::mem::take(&mut scratch.left);
    left_buf.clear();
    left_buf.push_str(first_nfc);
    let mut right_buf = std::mem::take(&mut scratch.right);
    right_buf.clear();
    right_buf.push_str(second_nfc);

    let mut initial_es = EvalState::new_plain(left_buf, right_buf);
    if second_nfc == "கு" {
        initial_es.s.flags.force_165 = true;
    }
    let es_3b = meyyeeru::apply_stage_3b_eval::<false>(initial_es);
    let is_cons_final = fast_last_unit_nfc(&es_3b.s.left)
        .is_some_and(|u| fast_is_mei_nfc(u) && fast_is_native_mei(u));

    let s_3c = if is_cons_final {
        meyyeeru::apply_stage_3c_consonant_final_eval::<false>(es_3b, &effective_ctx, track)
    } else {
        uyireeru::apply_stage_3c_vowel_final_eval::<false>(es_3b, &effective_ctx, track)
    };

    let mut check_one = |es_3c: EvalState| -> bool {
        if es_3c.s.poetic && !poetic {
            if scratch.left.capacity() == 0 {
                scratch.left = es_3c.s.left;
                scratch.right = es_3c.s.right;
            }
            return false;
        }
        let mut es_3d = meyyeeru::apply_stage_3d_eval::<false>(es_3c);
        if es_3d.s.poetic && !poetic {
            if scratch.left.capacity() == 0 {
                scratch.left = es_3d.s.left;
                scratch.right = es_3d.s.right;
            }
            return false;
        }
        let (matched, used_204) =
            stage_4_matches_target_nfc(&es_3d.s.left, &es_3d.s.right, surface_nfc);
        if scratch.left.capacity() == 0 {
            scratch.left = es_3d.s.left;
            scratch.right = es_3d.s.right;
        }
        if !matched {
            return false;
        }
        if used_204 {
            es_3d.meta.record(204);
        } else if es_3d.meta.count == 0 {
            es_3d.meta.record(153);
        }
        !local_seen_sutras.contains(&es_3d.meta.primary_sutra)
    };

    let hit = match s_3c {
        SmallStates::One(a) => check_one(a),
        SmallStates::Two(a, b) => check_one(a) || check_one(b),
        SmallStates::Many(v) => v.into_iter().any(check_one),
    };
    if hit {
        ProbeOutcome::MatchedDirect
    } else {
        ProbeOutcome::NoMatch
    }
}

/// Deduplicate branches by `(surface, rule_ids)`, sort canonically, and construct `PunarchiJoinResult`.
pub fn finalize_branches(
    profile: PunarchiProfile,
    mut branches: Vec<Branch>,
) -> Result<PunarchiJoinResult, PunarchiError> {
    branches.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));

    let mut seen: HashSet<(String, Vec<String>)> = HashSet::new();
    let mut unique: Vec<Branch> = Vec::with_capacity(branches.len());
    for branch in branches {
        let sig: Vec<String> = branch
            .rule_signature()
            .into_iter()
            .map(str::to_owned)
            .collect();
        if seen.insert((branch.surface.clone(), sig)) {
            unique.push(branch);
        }
    }

    let primary = unique.remove(0);
    let primary_transform = primary.primary_transform();
    let alternatives = unique
        .into_iter()
        .map(|b| {
            let transform = b.primary_transform();
            JoinAlternative {
                surface: b.surface,
                transform,
                steps: b.steps,
                required_context: b.required_context,
                optional_variant: b.optional_variant,
                poetic: b.poetic,
            }
        })
        .collect();

    Ok(PunarchiJoinResult {
        profile,
        surface: primary.surface,
        transform: primary_transform,
        steps: primary.steps,
        alternatives,
    })
}
