//! Dictionary-free reverse Sandhi candidate generator (`punarchi_split_candidates`).
//!
//! Covers all 28 reversible surface pattern families from `research/05-precedence-and-inverse-matrix.md` §3,
//! strictly aligned to `tamil_core::Letters` written-unit boundaries and dual-pruned by:
//! 1. Nannool 102-108 *Mozhi-muthal* / *Mozhi-eetru* phonotactics (`phonology.rs`), and
//! 2. Forward-join verification (`pipeline::punarchi_join`).

use crate::context::{
    ContextSubtype, GrammaticalRelation, LexicalClass, PunarchiContext, PunarchiError,
    PunarchiProfile, SplitCandidate, MAX_SPLIT_SURFACE_BYTES,
};
use crate::fast_tamil::{
    fast_classify_quantity_nfc, fast_compose_uyirmei_nfc, fast_contains_joiner,
    fast_is_independent_uyir_nfc, fast_is_mei_nfc, fast_is_native_mei, fast_normalize_nfc,
    fast_split_uyirmei_nfc, fast_unit_mei_nfc, fast_unit_vowel_nfc, FastLetters,
};
use crate::phonology::{
    is_valid_mozhi_eetru_nfc, is_valid_mozhi_muthal_nfc, is_vallinam_initial_unit,
};
use crate::pipeline::{
    collect_branches_after_stage_3a, probe_join_for_split, punarchi_join_nfc_branches_split,
    ProbeOutcome, RelationTrack, SplitScratch,
};
use crate::tables;
use std::collections::HashSet;
use tamil_core::LetterQuantity;

#[derive(Debug, Clone, Copy)]
struct UnitSpan<'a> {
    text: &'a str,
    byte_start: usize,
    byte_end: usize,
}

#[derive(Debug, Clone)]
struct RawProposal {
    first: String,
    second: String,
    split_byte: usize,
    split_unit: usize,
    extra_contexts: &'static [PunarchiContext],
}

/// Generate dual-pruned, forward-verified single-boundary reverse Sandhi split candidates.
pub fn punarchi_split_candidates(
    surface: &str,
    _profile: PunarchiProfile,
    poetic: bool,
) -> Result<Vec<SplitCandidate>, PunarchiError> {
    if surface.len() > MAX_SPLIT_SURFACE_BYTES {
        return Err(PunarchiError::SurfaceTooLong);
    }
    if surface.trim().is_empty() {
        return Ok(Vec::new());
    }
    // Reject explicit joiner / non-Tamil surface strings cleanly with `[]`.
    if fast_contains_joiner(surface) {
        return Ok(Vec::new());
    }

    let surface_cow = fast_normalize_nfc(surface);
    let surface_nfc: &str = surface_cow.as_ref();
    with_unit_spans(surface_nfc, |spans| {
        if spans.len() < 2 {
            return Ok(Vec::new());
        }
        if !spans
            .iter()
            .all(|u| fast_classify_quantity_nfc(u.text) != LetterQuantity::Other)
        {
            return Ok(Vec::new());
        }

        let mut proposals: Vec<RawProposal> = Vec::with_capacity(spans.len() * 4);

        // Families 1-22 & 27-28: structural written-unit boundary inversions.
        propose_structural_splits(surface_nfc, spans, &mut proposals);

        // Families 23-26: Chariyai, case+um, oblique pronouns, closed-class & poetic inversions.
        propose_chariyai_and_closed_class(surface_nfc, spans, poetic, &mut proposals);

        let mut verified = Vec::new();
        let mut seen_out: HashSet<(&str, &str, u16)> = HashSet::with_capacity(spans.len() * 2);
        let mut seen_raw: HashSet<(&str, &str, usize)> = HashSet::with_capacity(proposals.len());
        let mut scratch = SplitScratch::default();
        for prop in &proposals {
            if prop.split_unit == 0 || prop.split_unit >= spans.len() {
                continue;
            }
            let raw_key = (prop.first.as_str(), prop.second.as_str(), prop.split_byte);
            if seen_raw.insert(raw_key) {
                verify_and_collect(
                    surface_nfc,
                    prop,
                    poetic,
                    &mut seen_out,
                    &mut verified,
                    &mut scratch,
                );
            }
        }

        verified.sort_by(|a, b| {
            (a.split_byte, a.sutra, a.first.as_str(), a.second.as_str()).cmp(&(
                b.split_byte,
                b.sutra,
                b.first.as_str(),
                b.second.as_str(),
            ))
        });
        Ok(verified)
    })
}

#[inline]
fn with_unit_spans<'a, R>(s: &'a str, f: impl FnOnce(&[UnitSpan<'a>]) -> R) -> R {
    let mut stack = [UnitSpan {
        text: "",
        byte_start: 0,
        byte_end: 0,
    }; 96];
    let mut count = 0usize;
    let mut offset = 0usize;
    let mut it = FastLetters::new(s);
    while let Some(unit) = it.next() {
        let end = offset + unit.len();
        let span = UnitSpan {
            text: unit,
            byte_start: offset,
            byte_end: end,
        };
        offset = end;
        if count < stack.len() {
            stack[count] = span;
            count += 1;
        } else {
            let mut heap = Vec::with_capacity((s.len() / 3).max(count + 16));
            heap.extend_from_slice(&stack);
            heap.push(span);
            for u in it {
                let e = offset + u.len();
                heap.push(UnitSpan {
                    text: u,
                    byte_start: offset,
                    byte_end: e,
                });
                offset = e;
            }
            return f(&heap);
        }
    }
    f(&stack[..count])
}

#[inline]
fn slice_units_ref<'a>(
    surface: &'a str,
    spans: &[UnitSpan<'a>],
    start: usize,
    end: usize,
) -> &'a str {
    if start >= end {
        return "";
    }
    let b0 = spans[start].byte_start;
    let b1 = spans[end - 1].byte_end;
    &surface[b0..b1]
}

fn passes_phonotactics(first: &str, second: &str) -> bool {
    if !is_valid_mozhi_muthal_nfc(second, Some(first)) {
        return false;
    }
    // Allow root `ந்`-final verbal noun (`பொருந்`, Sutra 207/208) alongside standard `107-108` finals.
    is_valid_mozhi_eetru_nfc(first) || first.ends_with("ந்")
}

const fn ctx_rel(relation: GrammaticalRelation, poetic: bool) -> PunarchiContext {
    PunarchiContext {
        relation,
        subtype: None,
        lexical_class: None,
        poetic,
    }
}

const fn ctx_class(
    relation: GrammaticalRelation,
    lexical_class: LexicalClass,
    poetic: bool,
) -> PunarchiContext {
    PunarchiContext {
        relation,
        subtype: None,
        lexical_class: Some(lexical_class),
        poetic,
    }
}

const fn ctx_sub(
    relation: GrammaticalRelation,
    subtype: ContextSubtype,
    poetic: bool,
) -> PunarchiContext {
    PunarchiContext {
        relation,
        subtype: Some(subtype),
        lexical_class: None,
        poetic,
    }
}

const CTX_VETRUMAI_BRANCH: &[PunarchiContext] = &[ctx_class(
    GrammaticalRelation::Vetrumai,
    LexicalClass::BranchName,
    false,
)];
const CTX_ALVAZHI_VN_DERIVED: &[PunarchiContext] = &[ctx_class(
    GrammaticalRelation::Alvazhi,
    LexicalClass::VerbalNounDerived,
    false,
)];
const CTX_ALVAZHI_DEMO_POETIC: &[PunarchiContext] = &[ctx_class(
    GrammaticalRelation::Alvazhi,
    LexicalClass::Demonstrative,
    true,
)];
const CTX_ALVAZHI_PANPUTHOGAI: &[PunarchiContext] = &[ctx_sub(
    GrammaticalRelation::Alvazhi,
    ContextSubtype::Panputhogai,
    false,
)];
const CTX_VETRUMAI_TASTE_PULI: &[PunarchiContext] = &[ctx_class(
    GrammaticalRelation::Vetrumai,
    LexicalClass::TastePuli,
    false,
)];
const CTX_ALVAZHI_LOCATIVE: &[PunarchiContext] = &[ctx_class(
    GrammaticalRelation::Alvazhi,
    LexicalClass::LocativeParticle,
    false,
)];
const CTX_VETRUMAI_TREE: &[PunarchiContext] = &[ctx_class(
    GrammaticalRelation::Vetrumai,
    LexicalClass::TreeName,
    false,
)];
const CTX_VETRUMAI_TREE_PULI: &[PunarchiContext] = &[
    ctx_class(GrammaticalRelation::Vetrumai, LexicalClass::TreeName, false),
    ctx_class(
        GrammaticalRelation::Vetrumai,
        LexicalClass::TastePuli,
        false,
    ),
];
const CTX_ELLAAM_RAT_NONRAT: &[PunarchiContext] = &[
    ctx_class(
        GrammaticalRelation::Vetrumai,
        LexicalClass::NonRationalNoun,
        false,
    ),
    ctx_class(
        GrammaticalRelation::Vetrumai,
        LexicalClass::RationalNoun,
        false,
    ),
];
const CTX_ALVAZHI_UMMAITHOGAI: &[PunarchiContext] = &[ctx_sub(
    GrammaticalRelation::Alvazhi,
    ContextSubtype::Ummaithogai,
    false,
)];
const CTX_ALVAZHI_DISTRIBUTIVE: &[PunarchiContext] = &[ctx_sub(
    GrammaticalRelation::Alvazhi,
    ContextSubtype::Distributive,
    false,
)];

// Pattern 1 pruned vowel+Vallinam context slices (matching `uyireeru::apply_vowel_plus_vallinam` exact reachable sutras):
const P1_A: &[PunarchiContext] = &[
    ctx_class(
        GrammaticalRelation::Vetrumai,
        LexicalClass::RationalNoun,
        false,
    ),
    ctx_sub(
        GrammaticalRelation::Alvazhi,
        ContextSubtype::SecondPersonVerb,
        false,
    ),
    ctx_class(
        GrammaticalRelation::Alvazhi,
        LexicalClass::NonRationalNoun,
        false,
    ),
];
const P1_AA: &[PunarchiContext] = &[
    ctx_class(
        GrammaticalRelation::Vetrumai,
        LexicalClass::RationalNoun,
        false,
    ),
    ctx_sub(
        GrammaticalRelation::Alvazhi,
        ContextSubtype::SecondPersonVerb,
        false,
    ),
    ctx_class(
        GrammaticalRelation::Alvazhi,
        LexicalClass::Interrogative,
        false,
    ),
    ctx_class(
        GrammaticalRelation::Alvazhi,
        LexicalClass::NegativePluralVerb,
        false,
    ),
];
const P1_I_AI: &[PunarchiContext] = &[
    ctx_class(
        GrammaticalRelation::Vetrumai,
        LexicalClass::RationalNoun,
        false,
    ),
    ctx_sub(
        GrammaticalRelation::Alvazhi,
        ContextSubtype::SecondPersonVerb,
        false,
    ),
    ctx_class(
        GrammaticalRelation::Alvazhi,
        LexicalClass::NonRationalNoun,
        false,
    ),
];
const P1_EE_OO: &[PunarchiContext] = &[
    ctx_class(
        GrammaticalRelation::Vetrumai,
        LexicalClass::RationalNoun,
        false,
    ),
    ctx_sub(
        GrammaticalRelation::Alvazhi,
        ContextSubtype::SecondPersonVerb,
        false,
    ),
    ctx_class(
        GrammaticalRelation::Alvazhi,
        LexicalClass::Interrogative,
        false,
    ),
    ctx_class(
        GrammaticalRelation::Alvazhi,
        LexicalClass::CliticParticle,
        false,
    ),
    ctx_sub(
        GrammaticalRelation::Alvazhi,
        ContextSubtype::Vinaithogai,
        false,
    ),
];
const P1_U: &[PunarchiContext] = &[
    ctx_class(
        GrammaticalRelation::Vetrumai,
        LexicalClass::RationalNoun,
        false,
    ),
    ctx_sub(
        GrammaticalRelation::Alvazhi,
        ContextSubtype::SecondPersonVerb,
        false,
    ),
    ctx_sub(
        GrammaticalRelation::Alvazhi,
        ContextSubtype::Vinaithogai,
        false,
    ),
];
const P1_AARU_VALLINAM: &[PunarchiContext] = &[
    ctx_class(
        GrammaticalRelation::Alvazhi,
        LexicalClass::NonRationalNoun,
        false,
    ),
    ctx_class(
        GrammaticalRelation::Vetrumai,
        LexicalClass::RationalNoun,
        false,
    ),
    ctx_sub(
        GrammaticalRelation::Alvazhi,
        ContextSubtype::SecondPersonVerb,
        false,
    ),
    ctx_sub(
        GrammaticalRelation::Alvazhi,
        ContextSubtype::Vinaithogai,
        false,
    ),
];

// Pattern 27 static slices:
const INC_VN_ONLY: &[PunarchiContext] = &[ctx_class(
    GrammaticalRelation::Alvazhi,
    LexicalClass::VerbalNounRoot,
    false,
)];
const INC_VN_BOTH: &[PunarchiContext] = &[
    ctx_class(
        GrammaticalRelation::Alvazhi,
        LexicalClass::VerbalNounRoot,
        false,
    ),
    ctx_class(
        GrammaticalRelation::Vetrumai,
        LexicalClass::VerbalNounRoot,
        false,
    ),
];
const INC_VN_BRANCH: &[PunarchiContext] = &[
    ctx_class(
        GrammaticalRelation::Alvazhi,
        LexicalClass::VerbalNounRoot,
        false,
    ),
    ctx_class(
        GrammaticalRelation::Vetrumai,
        LexicalClass::BranchName,
        false,
    ),
];
const INC_VAL: &[PunarchiContext] = &[
    ctx_class(
        GrammaticalRelation::Alvazhi,
        LexicalClass::VerbalNounRoot,
        false,
    ),
    ctx_class(GrammaticalRelation::Alvazhi, LexicalClass::DiceVal, false),
    ctx_class(GrammaticalRelation::Vetrumai, LexicalClass::DiceVal, false),
];
const INC_EKIN: &[PunarchiContext] = &[
    ctx_class(
        GrammaticalRelation::Alvazhi,
        LexicalClass::VerbalNounRoot,
        false,
    ),
    ctx_class(
        GrammaticalRelation::Vetrumai,
        LexicalClass::BranchName,
        false,
    ),
    ctx_class(GrammaticalRelation::Vetrumai, LexicalClass::SwanEkin, false),
];

fn verify_and_collect<'a>(
    surface_nfc: &str,
    prop: &'a RawProposal,
    poetic: bool,
    seen_out: &mut HashSet<(&'a str, &'a str, u16)>,
    verified: &mut Vec<SplitCandidate>,
    scratch: &mut SplitScratch,
) {
    let mut local_sutras = [0u16; 16];
    let mut local_len = 0usize;

    let mut run_ctx = |ctx: &PunarchiContext, track: &mut RelationTrack| {
        let eval_ctx;
        let ctx_ref = if ctx.poetic == poetic {
            ctx
        } else {
            eval_ctx = PunarchiContext {
                poetic,
                ..ctx.clone()
            };
            &eval_ctx
        };
        let mut branches = match probe_join_for_split(
            &prop.first,
            &prop.second,
            ctx_ref,
            surface_nfc,
            poetic,
            track,
            &local_sutras[..local_len],
            scratch,
        ) {
            ProbeOutcome::NoMatch => return,
            ProbeOutcome::MatchedDirect => collect_branches_after_stage_3a(
                &prop.first,
                &prop.second,
                ctx_ref,
                surface_nfc,
                poetic,
            ),
            ProbeOutcome::NeedsFull { s1, s2 } => punarchi_join_nfc_branches_split(
                &prop.first,
                &prop.second,
                ctx_ref,
                surface_nfc,
                poetic,
                s1,
                s2,
            ),
        };
        if branches.is_empty() {
            return;
        }
        branches.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
        for branch in branches {
            let transform = branch.primary_transform();
            if let Some(sutra) =
                push_verified_candidate(prop, transform, branch.steps, seen_out, verified)
            {
                if local_len < local_sutras.len() && !local_sutras[..local_len].contains(&sutra) {
                    local_sutras[local_len] = sutra;
                    local_len += 1;
                }
            }
        }
    };

    let mut track = RelationTrack::default();
    let ctx_unspec = ctx_rel(GrammaticalRelation::Unspecified, poetic);
    run_ctx(&ctx_unspec, &mut track);

    if track.needs_alvazhi {
        let mut dummy = RelationTrack::default();
        let ctx_alv = ctx_rel(GrammaticalRelation::Alvazhi, poetic);
        run_ctx(&ctx_alv, &mut dummy);
    }
    if track.needs_vetrumai {
        let mut dummy = RelationTrack::default();
        let ctx_vet = ctx_rel(GrammaticalRelation::Vetrumai, poetic);
        run_ctx(&ctx_vet, &mut dummy);
    }
    for ctx in prop.extra_contexts {
        let mut dummy = RelationTrack::default();
        run_ctx(ctx, &mut dummy);
    }
}

fn push_verified_candidate<'a>(
    prop: &'a RawProposal,
    transform: crate::context::AlterationKind,
    steps: Vec<crate::context::DerivationStep>,
    seen_out: &mut HashSet<(&'a str, &'a str, u16)>,
    verified: &mut Vec<SplitCandidate>,
) -> Option<u16> {
    let primary_step = steps
        .iter()
        .find(|s| s.sutra != 204 && s.sutra != 153)
        .or_else(|| steps.first())?;
    let sutra = primary_step.sutra;
    let rule_id = primary_step.rule_id.clone();
    let key = (prop.first.as_str(), prop.second.as_str(), sutra);
    if !seen_out.insert(key) {
        return Some(sutra);
    }
    verified.push(SplitCandidate {
        first: prop.first.clone(),
        second: prop.second.clone(),
        sutra,
        rule_id,
        transform,
        steps,
        split_byte: prop.split_byte,
        split_unit: prop.split_unit,
    });
    Some(sutra)
}

#[inline]
fn push_plain(
    proposals: &mut Vec<RawProposal>,
    first: String,
    second: String,
    split_byte: usize,
    split_unit: usize,
) {
    push_with_ctx(proposals, first, second, split_byte, split_unit, &[]);
}

#[inline]
fn push_with_ctx(
    proposals: &mut Vec<RawProposal>,
    first: String,
    second: String,
    split_byte: usize,
    split_unit: usize,
    extra_contexts: &'static [PunarchiContext],
) {
    if !first.is_empty() && !second.is_empty() && passes_phonotactics(&first, &second) {
        proposals.push(RawProposal {
            first,
            second,
            split_byte,
            split_unit,
            extra_contexts,
        });
    }
}

fn replace_first_mei(unit: &str, new_mei: &str) -> Option<&'static str> {
    let (_, uyir) = fast_split_uyirmei_nfc(unit)?;
    fast_compose_uyirmei_nfc(new_mei, uyir)
}

/// Patterns 1-22 & 27-28: iterate every internal written-unit boundary `1 <= i < n`.
fn propose_structural_splits(
    surface_nfc: &str,
    spans: &[UnitSpan<'_>],
    proposals: &mut Vec<RawProposal>,
) {
    let n = spans.len();

    for i in 1..n {
        let split_byte = spans[i].byte_start;
        let split_unit = i;
        let prefix = slice_units_ref(surface_nfc, spans, 0, i);
        let suffix = slice_units_ref(surface_nfc, spans, i, n);
        let cur = spans[i].text;
        let prev = spans[i - 1].text;

        // Pattern 1: Direct written-unit boundary (`153, 158-161, 167, 171, 176, 178-179, 181-182, 201, 209, 211-216, 224, 226-227, 230, 235`).
        if !prefix.is_empty() && !suffix.is_empty() && passes_phonotactics(prefix, suffix) {
            let p1_extra: &'static [PunarchiContext] = if prev == "ண்" || prev == "ன்" {
                CTX_VETRUMAI_BRANCH
            } else if (prev == "ல்" || prev == "ள்")
                && matches!(fast_unit_mei_nfc(cur), Some("க்" | "ச்" | "ப்"))
            {
                CTX_ALVAZHI_VN_DERIVED
            } else if is_vallinam_initial_unit(cur) {
                match fast_unit_vowel_nfc(prev) {
                    Some("அ") => P1_A,
                    Some("ஆ") => P1_AA,
                    Some("இ" | "ஐ") => P1_I_AI,
                    Some("ஏ" | "ஓ") => P1_EE_OO,
                    Some("உ") => {
                        if prefix == "ஆறு" {
                            P1_AARU_VALLINAM
                        } else {
                            P1_U
                        }
                    }
                    _ => &[],
                }
            } else {
                &[]
            };
            proposals.push(RawProposal {
                first: prefix.to_owned(),
                second: suffix.to_owned(),
                split_byte,
                split_unit,
                extra_contexts: p1_extra,
            });
        }
        // Sutra 183 doubled `ட்டு`/`ற்று` before non-Vallinam consonants (`ஆட்டுநன்று -> ஆடு + நன்று`, `ஆற்றுநீர் -> ஆறு + நீர்`):
        if let Some(base) = prefix.strip_suffix("ட்டு") {
            push_plain(
                proposals,
                format!("{base}டு"),
                suffix.to_owned(),
                split_byte,
                split_unit,
            );
        } else if let Some(base) = prefix.strip_suffix("ற்று") {
            push_plain(
                proposals,
                format!("{base}று"),
                suffix.to_owned(),
                split_byte,
                split_unit,
            );
        }

        // Uyirmei-splitting inversions at `cur` (Patterns 2, 3, 4, 5, 16, 17, 22).
        if !fast_is_mei_nfc(cur) && !fast_is_independent_uyir_nfc(cur) {
            if let Some((mei, uyir)) = fast_split_uyirmei_nfc(cur) {
                let rest = slice_units_ref(surface_nfc, spans, i + 1, n);
                let is_p2_mei = matches!(
                    mei,
                    "ஞ்" | "ண்"
                        | "ந்"
                        | "ம்"
                        | "ன்"
                        | "ய்"
                        | "ர்"
                        | "ல்"
                        | "வ்"
                        | "ழ்"
                        | "ள்"
                );
                let is_p3_mei = prev == mei && fast_is_native_mei(mei);
                let is_p4_mei = matches!(mei, "ய்" | "வ்");
                let is_p5_mei = (!rest.is_empty() || uyir != "உ")
                    && matches!(mei, "க்" | "ச்" | "ட்" | "த்" | "ப்" | "ற்" | "வ்");
                if is_p2_mei || is_p3_mei || is_p4_mei || is_p5_mei {
                    let prefix_eetru_ok = (is_p3_mei || is_p4_mei)
                        && (is_valid_mozhi_eetru_nfc(prefix) || prefix.ends_with("ந்"));
                    let need_second_v = is_p2_mei
                        || prefix_eetru_ok
                        || is_p5_mei
                        || (is_p4_mei
                            && mei == "வ்"
                            && (prev == "வ்" && i >= 2 || fast_unit_vowel_nfc(prev) == Some("அ")));
                    if need_second_v {
                        let second_v = format!("{uyir}{rest}");

                        // Pattern 2 (`204` Udalmel Uyir): `(prefix + C், V + rest)`.
                        // Nannool 107 allows only nasal/approximant/liquid finals before vowel fusion.
                        if is_p2_mei {
                            push_plain(
                                proposals,
                                format!("{prefix}{mei}"),
                                second_v.clone(),
                                split_byte,
                                split_unit,
                            );
                        }

                        // Pattern 3 (`205 + 204` Thanikkuril geminate): `prev == C்` and `cur == C + V`.
                        if is_p3_mei && prefix_eetru_ok {
                            push_plain(
                                proposals,
                                prefix.to_owned(),
                                second_v.clone(),
                                split_byte,
                                split_unit,
                            );
                        }

                        // Pattern 4 (`162`, `163`, `190`, `192` Udambadumei glides):
                        if is_p4_mei {
                            if prefix_eetru_ok {
                                let p4_extra: &'static [PunarchiContext] =
                                    if prefix == "ஆ" && mei == "ய்" {
                                        CTX_ALVAZHI_DEMO_POETIC
                                    } else {
                                        &[]
                                    };
                                push_with_ctx(
                                    proposals,
                                    prefix.to_owned(),
                                    second_v.clone(),
                                    split_byte,
                                    split_unit,
                                    p4_extra,
                                );
                            }
                            // Geminate `வ்வ்` (`அவ்வணி -> அ + அணி`, `நொவ்வழகிது -> நொ + அழகிது`).
                            if mei == "வ்" && prev == "வ்" && i >= 2 {
                                let pre2 = slice_units_ref(surface_nfc, spans, 0, i - 1);
                                push_plain(
                                    proposals,
                                    pre2.to_owned(),
                                    second_v.clone(),
                                    spans[i - 1].byte_start,
                                    i - 1,
                                );
                            }
                            // Pattern 22 (`219` `மரம் + அடி -> மரவடி`): `prefix + ம்` before `வ + V`.
                            if mei == "வ்" && fast_unit_vowel_nfc(prev) == Some("அ") {
                                push_plain(
                                    proposals,
                                    format!("{prefix}ம்"),
                                    second_v.clone(),
                                    split_byte,
                                    split_unit,
                                );
                            }
                        }

                        // Pattern 5 (`164` Kurriyalugaram + `183` pre-elision doubling + `164.3` Mutriyalugaram):
                        if is_p5_mei {
                            if let Some(cu) = fast_compose_uyirmei_nfc(mei, "உ") {
                                push_plain(
                                    proposals,
                                    format!("{prefix}{cu}"),
                                    second_v.clone(),
                                    split_byte,
                                    split_unit,
                                );
                                // Sutra 183 (`காட்டெருமை -> காடு + எருமை`, `ஆற்றூர் -> ஆறு + ஊர்`).
                                if matches!(mei, "ட்" | "ற்") && prev == mei && i >= 2 {
                                    let pre2 = slice_units_ref(surface_nfc, spans, 0, i - 1);
                                    push_plain(
                                        proposals,
                                        format!("{pre2}{cu}"),
                                        second_v,
                                        split_byte,
                                        split_unit,
                                    );
                                }
                            }
                        }
                    }
                }

                // Pattern 16 (Single `ற` / `ட`, `229 + 237` non-Thanikkuril `ல்/ள் + த`):
                if mei == "ற்" && !matches!(prev, "ற்" | "ன்" | "ஃ") {
                    if let Some(t_unit) = replace_first_mei(cur, "த்") {
                        push_plain(
                            proposals,
                            format!("{prefix}ல்"),
                            format!("{t_unit}{rest}"),
                            split_byte,
                            split_unit,
                        );
                    }
                }
                if mei == "ட்" && !matches!(prev, "ட்" | "ண்" | "ஃ") {
                    if let Some(t_unit) = replace_first_mei(cur, "த்") {
                        push_plain(
                            proposals,
                            format!("{prefix}ள்"),
                            format!("{t_unit}{rest}"),
                            split_byte,
                            split_unit,
                        );
                    }
                }

                // Pattern 17 (Single `ன` / `ண`, `210/229 + 237` non-Thanikkuril `ன்/ல்/ண்/ள் + ந`):
                if mei == "ன்" && prev != "ன்" {
                    if let Some(n_unit) = replace_first_mei(cur, "ந்") {
                        let n_second = format!("{n_unit}{rest}");
                        push_plain(
                            proposals,
                            format!("{prefix}ன்"),
                            n_second.clone(),
                            split_byte,
                            split_unit,
                        );
                        push_plain(
                            proposals,
                            format!("{prefix}ல்"),
                            n_second.clone(),
                            split_byte,
                            split_unit,
                        );
                        if prefix == "மே" {
                            push_plain(
                                proposals,
                                "மேற்கு".to_owned(),
                                n_second.clone(),
                                split_byte,
                                split_unit,
                            );
                        }
                        if prefix == "தெ" {
                            push_plain(
                                proposals,
                                "தெற்கு".to_owned(),
                                n_second,
                                split_byte,
                                split_unit,
                            );
                        }
                    }
                }
                if mei == "ண்" && prev != "ண்" {
                    if let Some(n_unit) = replace_first_mei(cur, "ந்") {
                        let n_second = format!("{n_unit}{rest}");
                        push_plain(
                            proposals,
                            format!("{prefix}ண்"),
                            n_second.clone(),
                            split_byte,
                            split_unit,
                        );
                        push_plain(
                            proposals,
                            format!("{prefix}ள்"),
                            n_second,
                            split_byte,
                            split_unit,
                        );
                    }
                }

                // Pattern 6 (`93` Kurriyaligaram & `206` minority `இ` before `ய`) & Pattern 28 (`224` `ய்` deletion before `ய`):
                if mei == "ய்" {
                    // Pattern 28: `காயாது -> காய் + யாது`.
                    if !fast_is_mei_nfc(prev) {
                        push_plain(
                            proposals,
                            format!("{prefix}ய்"),
                            suffix.to_owned(),
                            split_byte,
                            split_unit,
                        );
                    }
                    // Pattern 6: `prev` ends in vowel `"இ"`.
                    if let Some((pm, prev_uyir)) = fast_split_uyirmei_nfc(prev) {
                        if prev_uyir == "இ" {
                            let pre_prev = slice_units_ref(surface_nfc, spans, 0, i - 1);
                            // 6a (`93`): `கி/சி/டி/தி/பி/றி` -> `கு/சு/டு/து/பு/று` (plus `183` doubled `ட்டி/ற்றி -> டு/று`).
                            if matches!(pm, "க்" | "ச்" | "ட்" | "த்" | "ப்" | "ற்")
                            {
                                if let Some(pu) = fast_compose_uyirmei_nfc(pm, "உ") {
                                    push_plain(
                                        proposals,
                                        format!("{pre_prev}{pu}"),
                                        suffix.to_owned(),
                                        split_byte,
                                        split_unit,
                                    );
                                    if matches!(pm, "ட்" | "ற்") && i >= 2 && spans[i - 2].text == pm
                                    {
                                        let pre_prev2 =
                                            slice_units_ref(surface_nfc, spans, 0, i - 2);
                                        push_plain(
                                            proposals,
                                            format!("{pre_prev2}{pu}"),
                                            suffix.to_owned(),
                                            split_byte,
                                            split_unit,
                                        );
                                    }
                                }
                            }
                            // 6b (`206`): non-`ய்` consonant + `இ` before `ய` (`வேளியாவன்`, `மண்ணியாது`, `கல்லியாது`).
                            if pm != "ய்" && fast_is_native_mei(pm) {
                                push_plain(
                                    proposals,
                                    format!("{pre_prev}{pm}"),
                                    suffix.to_owned(),
                                    split_byte,
                                    split_unit,
                                );
                                if i >= 2 && spans[i - 2].text == pm {
                                    let pre_prev2 = slice_units_ref(surface_nfc, spans, 0, i - 2);
                                    push_plain(
                                        proposals,
                                        format!("{pre_prev2}{pm}"),
                                        suffix.to_owned(),
                                        split_byte,
                                        split_unit,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        // Pattern 22 (`219` post-`ம்` deletion before Mellinam / Idaiyinam: `மரவேர் -> மரம் + வேர்`).
        if fast_unit_vowel_nfc(prev) == Some("அ") {
            if let Some(rm) = fast_unit_mei_nfc(cur) {
                if matches!(rm, "வ்" | "ந்" | "ம்" | "ஞ்" | "ய்" | "ர்" | "ல்" | "ழ்" | "ள்")
                {
                    push_plain(
                        proposals,
                        format!("{prefix}ம்"),
                        suffix.to_owned(),
                        split_byte,
                        split_unit,
                    );
                }
            }
        }

        // Pattern 27 (`207, 208, 212, 215, 217, 223, 225, 231, 234, 236` `-Cஉ / -CCஉ / -Cஅ` increments):
        if let Some((pm, prev_uyir)) = fast_split_uyirmei_nfc(prev) {
            if matches!(prev_uyir, "உ" | "அ")
                && matches!(
                    pm,
                    "ஞ்" | "ண்"
                        | "ந்"
                        | "ம்"
                        | "ன்"
                        | "ய்"
                        | "ர்"
                        | "ல்"
                        | "வ்"
                        | "ழ்"
                        | "ள்"
                )
            {
                let suffix_ok = is_valid_mozhi_muthal_nfc(suffix, None);
                let next_second = if i + 1 < n
                    && fast_is_mei_nfc(cur)
                    && matches!(cur, "க்" | "ச்" | "த்" | "ப்")
                    && fast_unit_mei_nfc(spans[i + 1].text) == Some(cur)
                {
                    let sec = slice_units_ref(surface_nfc, spans, i + 1, n);
                    if !sec.is_empty() && is_valid_mozhi_muthal_nfc(sec, None) {
                        Some(sec)
                    } else {
                        None
                    }
                } else {
                    None
                };
                if suffix_ok || next_second.is_some() {
                    let pre_prev = slice_units_ref(surface_nfc, spans, 0, i - 1);
                    let s0 = format!("{pre_prev}{pm}");
                    let s1 = if i >= 2 && spans[i - 2].text == pm {
                        let pre_prev2 = slice_units_ref(surface_nfc, spans, 0, i - 2);
                        Some(format!("{pre_prev2}{pm}"))
                    } else {
                        None
                    };
                    for stem in [Some(s0), s1].into_iter().flatten() {
                        let inc_extra: &'static [PunarchiContext] = if stem == "வல்" {
                            INC_VAL
                        } else if stem == "எகின்" {
                            INC_EKIN
                        } else if pm == "ந்" {
                            INC_VN_BOTH
                        } else if matches!(pm, "ண்" | "ன்") {
                            INC_VN_BRANCH
                        } else if matches!(pm, "ஞ்" | "ம்" | "ல்" | "வ்" | "ள்")
                        {
                            INC_VN_ONLY
                        } else {
                            &[]
                        };
                        if let Some(sec) = next_second {
                            push_with_ctx(
                                proposals,
                                stem.clone(),
                                sec.to_owned(),
                                split_byte,
                                split_unit,
                                inc_extra,
                            );
                        }
                        if suffix_ok {
                            push_with_ctx(
                                proposals,
                                stem,
                                suffix.to_owned(),
                                split_byte,
                                split_unit,
                                inc_extra,
                            );
                        }
                    }
                }
            }
        }

        // Consonantal cluster boundaries where `cur` is a pure Mei or Aytham (`i + 1 < n`).
        if i + 1 >= n {
            continue;
        }
        let next = spans[i + 1].text;
        let next_mei = fast_unit_mei_nfc(next);
        let after_cur = slice_units_ref(surface_nfc, spans, i + 1, n);
        let after_next = slice_units_ref(surface_nfc, spans, i + 2, n);

        // Pattern 7 & 8 (Doubled Vallinam stop `க்க / ச்ச / த்த / ப்ப`):
        if matches!(cur, "க்" | "ச்" | "த்" | "ப்") && next_mei == Some(cur) {
            if passes_phonotactics(prefix, after_cur) {
                let p7_extra: &'static [PunarchiContext] = if prefix == "புளி" {
                    CTX_VETRUMAI_TASTE_PULI
                } else if tables::in_closed_class("locative_particles_181", prefix) {
                    CTX_ALVAZHI_LOCATIVE
                } else {
                    &[]
                };
                push_with_ctx(
                    proposals,
                    prefix.to_owned(),
                    after_cur.to_owned(),
                    split_byte,
                    split_unit,
                    p7_extra,
                );
            }
            // 219 `ம்`-elision + 165 (`மரக்கால் -> மரம் + கால்`).
            if fast_unit_vowel_nfc(prev) == Some("அ") {
                push_plain(
                    proposals,
                    format!("{prefix}ம்"),
                    after_cur.to_owned(),
                    split_byte,
                    split_unit,
                );
            }
            // 183 doubled `ட்டு/ற்று` + 165 (`ஆட்டுக்கால் -> ஆடு + கால்`, `ஆற்றுப்பாலம் -> ஆறு + பாலம்`).
            if let Some(base) = prefix.strip_suffix("ட்டு") {
                push_plain(
                    proposals,
                    format!("{base}டு"),
                    after_cur.to_owned(),
                    split_byte,
                    split_unit,
                );
            } else if let Some(base) = prefix.strip_suffix("ற்று") {
                push_plain(
                    proposals,
                    format!("{base}று"),
                    after_cur.to_owned(),
                    split_byte,
                    split_unit,
                );
            }
            // 184 Menthodar->Vanthodar reverse (`மருத்துப்பை -> மருந்து + பை`).
            for (van, men) in [
                ("மருத்து", "மருந்து"),
                ("சுருப்பு", "சுரும்பு"),
                ("கருப்பு", "கரும்பு"),
                ("கற்று", "கன்று"),
                ("எற்பு", "என்பு"),
                ("அற்பு", "அன்பு"),
                ("குரக்கு", "குரங்கு"),
            ] {
                if prefix == van {
                    push_plain(
                        proposals,
                        men.to_owned(),
                        after_cur.to_owned(),
                        split_byte,
                        split_unit,
                    );
                }
            }
            // 185 `-ஐ` increment reverse (`பண்டைக்காலம் -> பண்டு + காலம்`).
            for (ai_s, u_s) in [
                ("பண்டை", "பண்டு"),
                ("இற்றை", "இன்று"),
                ("அற்றை", "அன்று"),
                ("நேற்றை", "நேற்று"),
            ] {
                if prefix == ai_s {
                    push_plain(
                        proposals,
                        u_s.to_owned(),
                        after_cur.to_owned(),
                        split_byte,
                        split_unit,
                    );
                }
            }
        }

        // Pattern 9 (Doubled nasal/approximant `ஞ்ஞ / ந்ந / ம்ம / ய்ய / வ்வ / ங்ங` + Sutra 163 `அ/இ/உ/எ + ய -> வ்ய`):
        if cur == "வ்" && next_mei == Some("ய்") {
            push_plain(
                proposals,
                prefix.to_owned(),
                after_cur.to_owned(),
                split_byte,
                split_unit,
            );
        }
        if matches!(cur, "ங்" | "ஞ்" | "ந்" | "ம்" | "ய்" | "வ்") && next_mei == Some(cur)
        {
            push_plain(
                proposals,
                prefix.to_owned(),
                after_cur.to_owned(),
                split_byte,
                split_unit,
            );
            // 221 (`நுந்நூல் -> நும் + நூல்`).
            if matches!(cur, "ஞ்" | "ந்") {
                push_plain(
                    proposals,
                    format!("{prefix}ம்"),
                    after_cur.to_owned(),
                    split_byte,
                    split_unit,
                );
            }
            // 235 (`அஞ்ஞானம் -> அவ் + ஞானம்`).
            if matches!(cur, "ஞ்" | "ந்" | "ம்") {
                push_plain(
                    proposals,
                    format!("{prefix}வ்"),
                    after_cur.to_owned(),
                    split_byte,
                    split_unit,
                );
            }
        }

        // Pattern 10 (Nasal `ங்/ஞ்/ந்/ம்` before homorganic Vallinam stop `க/ச/த/ப`):
        let homorganic_pair = matches!(
            (cur, next_mei),
            ("ங்", Some("க்")) | ("ஞ்", Some("ச்")) | ("ந்", Some("த்")) | ("ம்", Some("ப்"))
        );
        if homorganic_pair && is_valid_mozhi_muthal_nfc(after_cur, None) {
            if passes_phonotactics(prefix, after_cur) {
                let p10_extra: &'static [PunarchiContext] = if prefix == "புளி" {
                    CTX_VETRUMAI_TREE_PULI
                } else {
                    CTX_VETRUMAI_TREE
                };
                push_with_ctx(
                    proposals,
                    prefix.to_owned(),
                    after_cur.to_owned(),
                    split_byte,
                    split_unit,
                    p10_extra,
                );
            }
            push_plain(
                proposals,
                format!("{prefix}ம்"),
                after_cur.to_owned(),
                split_byte,
                split_unit,
            );
            // 136 Panpuppeyar (`செந்தாமரை -> செம்மை + தாமரை`, `பைந்தமிழ் -> பசுமை + தமிழ்`, `கருங்குதிரை -> கருமை + குதிரை`).
            push_with_ctx(
                proposals,
                format!("{prefix}மை"),
                after_cur.to_owned(),
                split_byte,
                split_unit,
                CTX_ALVAZHI_PANPUTHOGAI,
            );
            push_with_ctx(
                proposals,
                format!("{prefix}ம்மை"),
                after_cur.to_owned(),
                split_byte,
                split_unit,
                CTX_ALVAZHI_PANPUTHOGAI,
            );
            if prefix == "பை" {
                push_with_ctx(
                    proposals,
                    "பசுமை".to_owned(),
                    after_cur.to_owned(),
                    split_byte,
                    split_unit,
                    CTX_ALVAZHI_PANPUTHOGAI,
                );
            }
            if prefix == "பன" {
                push_plain(
                    proposals,
                    "பனை".to_owned(),
                    after_cur.to_owned(),
                    split_byte,
                    split_unit,
                );
            }
            if prefix == "தே" {
                push_plain(
                    proposals,
                    "தேன்".to_owned(),
                    after_cur.to_owned(),
                    split_byte,
                    split_unit,
                );
            }
            if prefix == "புன்னைய" {
                push_plain(
                    proposals,
                    "புன்னை".to_owned(),
                    after_cur.to_owned(),
                    split_byte,
                    split_unit,
                );
            }
            if prefix == "தாழ" {
                push_plain(
                    proposals,
                    "தாழை".to_owned(),
                    after_cur.to_owned(),
                    split_byte,
                    split_unit,
                );
            }
        }

        // Pattern 11 (`ற்ற` -> `ல்/ன் + த` & `மேற்கு + திசை`):
        if cur == "ற்" && next_mei == Some("ற்") {
            if let Some(t_unit) = replace_first_mei(next, "த்") {
                let t_sec = format!("{t_unit}{after_next}");
                push_plain(
                    proposals,
                    format!("{prefix}ல்"),
                    t_sec.clone(),
                    split_byte,
                    split_unit,
                );
                push_plain(
                    proposals,
                    format!("{prefix}ன்"),
                    t_sec.clone(),
                    split_byte,
                    split_unit,
                );
                if prefix == "மே" {
                    push_plain(proposals, "மேற்கு".to_owned(), t_sec, split_byte, split_unit);
                }
            }
        }

        // Pattern 12 (`ட்ட` -> `ள்/ண் + த`):
        if cur == "ட்" && next_mei == Some("ட்") {
            if let Some(t_unit) = replace_first_mei(next, "த்") {
                let t_sec = format!("{t_unit}{after_next}");
                push_plain(
                    proposals,
                    format!("{prefix}ள்"),
                    t_sec.clone(),
                    split_byte,
                    split_unit,
                );
                push_plain(
                    proposals,
                    format!("{prefix}ண்"),
                    t_sec,
                    split_byte,
                    split_unit,
                );
            }
        }

        // Pattern 13 (`ன்ற` -> `ன் + த`):
        if cur == "ன்" && next_mei == Some("ற்") {
            if let Some(t_unit) = replace_first_mei(next, "த்") {
                let t_sec = format!("{t_unit}{after_next}");
                push_plain(
                    proposals,
                    format!("{prefix}ன்"),
                    t_sec.clone(),
                    split_byte,
                    split_unit,
                );
                if prefix == "தெ" {
                    push_plain(proposals, "தெற்கு".to_owned(), t_sec, split_byte, split_unit);
                }
            }
        }

        // Pattern 14 (`ண்ட` -> `ண் + த`):
        if cur == "ண்" && next_mei == Some("ட்") {
            if let Some(t_unit) = replace_first_mei(next, "த்") {
                push_plain(
                    proposals,
                    format!("{prefix}ண்"),
                    format!("{t_unit}{after_next}"),
                    split_byte,
                    split_unit,
                );
            }
        }

        // Pattern 15 (`ன்ன` / `ண்ண` -> `ன்/ல் + ந` & `ண்/ள் + ந`):
        if cur == "ன்" && next_mei == Some("ன்") {
            if let Some(n_unit) = replace_first_mei(next, "ந்") {
                let n_sec = format!("{n_unit}{after_next}");
                push_plain(
                    proposals,
                    format!("{prefix}ன்"),
                    n_sec.clone(),
                    split_byte,
                    split_unit,
                );
                push_plain(
                    proposals,
                    format!("{prefix}ல்"),
                    n_sec.clone(),
                    split_byte,
                    split_unit,
                );
                if prefix == "தெ" {
                    push_plain(proposals, "தெற்கு".to_owned(), n_sec, split_byte, split_unit);
                }
            }
        }
        if cur == "ண்" && next_mei == Some("ண்") {
            if let Some(n_unit) = replace_first_mei(next, "ந்") {
                let n_sec = format!("{n_unit}{after_next}");
                push_plain(
                    proposals,
                    format!("{prefix}ண்"),
                    n_sec.clone(),
                    split_byte,
                    split_unit,
                );
                push_plain(
                    proposals,
                    format!("{prefix}ள்"),
                    n_sec,
                    split_byte,
                    split_unit,
                );
            }
        }

        // Pattern 18 (`ற்(க/ச/ப)` / `ட்(க/ச/ப)`):
        if cur == "ற்"
            && matches!(next_mei, Some("க்" | "ச்" | "ப்"))
            && is_valid_mozhi_muthal_nfc(after_cur, None)
        {
            push_plain(
                proposals,
                format!("{prefix}ல்"),
                after_cur.to_owned(),
                split_byte,
                split_unit,
            );
            push_plain(
                proposals,
                format!("{prefix}ன்"),
                after_cur.to_owned(),
                split_byte,
                split_unit,
            );
            if prefix == "நா" {
                push_plain(
                    proposals,
                    "நான்கு".to_owned(),
                    after_cur.to_owned(),
                    split_byte,
                    split_unit,
                );
            }
        }
        if cur == "ட்"
            && matches!(next_mei, Some("க்" | "ச்" | "ப்"))
            && is_valid_mozhi_muthal_nfc(after_cur, None)
        {
            push_plain(
                proposals,
                format!("{prefix}ள்"),
                after_cur.to_owned(),
                split_byte,
                split_unit,
            );
            push_plain(
                proposals,
                format!("{prefix}ண்"),
                after_cur.to_owned(),
                split_byte,
                split_unit,
            );
        }

        // Pattern 19 (`ன்(ஞ/ம)` / `ண்(ஞ/ம)` -> `ல்/ள் + ஞ/ம`):
        if cur == "ன்"
            && matches!(next_mei, Some("ஞ்" | "ம்"))
            && is_valid_mozhi_muthal_nfc(after_cur, None)
        {
            push_plain(
                proposals,
                format!("{prefix}ல்"),
                after_cur.to_owned(),
                split_byte,
                split_unit,
            );
        }
        if cur == "ண்"
            && matches!(next_mei, Some("ஞ்" | "ம்"))
            && is_valid_mozhi_muthal_nfc(after_cur, None)
        {
            push_plain(
                proposals,
                format!("{prefix}ள்"),
                after_cur.to_owned(),
                split_byte,
                split_unit,
            );
        }

        // Pattern 20 (`ஃற` / `ஃட`, `228 + 237`) & Pattern 21 (`ஃ(க/ச/த/ப)`, `235`):
        if cur == "ஃ" {
            if next_mei == Some("ற்") {
                if let Some(t_unit) = replace_first_mei(next, "த்") {
                    push_plain(
                        proposals,
                        format!("{prefix}ல்"),
                        format!("{t_unit}{after_next}"),
                        split_byte,
                        split_unit,
                    );
                }
            } else if next_mei == Some("ட்") {
                if let Some(t_unit) = replace_first_mei(next, "த்") {
                    push_plain(
                        proposals,
                        format!("{prefix}ள்"),
                        format!("{t_unit}{after_next}"),
                        split_byte,
                        split_unit,
                    );
                }
            }
            if is_vallinam_initial_unit(next) {
                push_plain(
                    proposals,
                    format!("{prefix}வ்"),
                    after_cur.to_owned(),
                    split_byte,
                    split_unit,
                );
            }
        }
    }
}

/// Patterns 23-26: Chariyai + case + `உம்`, oblique pronouns, and closed-class/poetic stems.
fn propose_chariyai_and_closed_class(
    surface: &str,
    spans: &[UnitSpan<'_>],
    _poetic: bool,
    proposals: &mut Vec<RawProposal>,
) {
    let n = spans.len();
    let last_internal = n - 1;
    let last_byte = spans[last_internal].byte_start;

    // Pattern 23 (`219 + 244 + 252` `-த்து-` / `-த்த்-` + case/word):
    if surface.contains("த்த") || surface.contains("த்து") {
        for i in 1..n {
            let rest = slice_units_ref(surface, spans, i, n);
            if rest.starts_with("த்த") || rest.starts_with("த்து") {
                let prefix = slice_units_ref(surface, spans, 0, i);
                let split_byte = spans[i].byte_start;
                let stem_m = format!("{prefix}ம்");
                let mut bases = vec![stem_m];
                if prefix == "மக" {
                    bases.push("மக".to_owned());
                }
                for base in bases {
                    for case_sfx in ["ஐ", "ஆல்", "ஆன்", "ஒடு", "ஓடு", "கு", "இன்", "இல்", "அது", "கண்"]
                    {
                        if case_suffix_could_match_rest(rest, case_sfx) {
                            push_plain(proposals, base.clone(), case_sfx.to_owned(), split_byte, i);
                        }
                    }
                    if let Some(after_ttu) = rest.strip_prefix("த்து") {
                        if let Some(after_stop) = after_ttu
                            .strip_prefix("க்")
                            .or_else(|| after_ttu.strip_prefix("ச்"))
                            .or_else(|| after_ttu.strip_prefix("த்"))
                            .or_else(|| after_ttu.strip_prefix("ப்"))
                        {
                            if !after_stop.is_empty() {
                                push_plain(
                                    proposals,
                                    base.clone(),
                                    after_stop.to_owned(),
                                    split_byte,
                                    i,
                                );
                            }
                        } else if !after_ttu.is_empty() {
                            push_plain(
                                proposals,
                                base.clone(),
                                after_ttu.to_owned(),
                                split_byte,
                                i,
                            );
                        }
                    } else if i + 1 < n {
                        if let Some((mei, uyir)) = fast_split_uyirmei_nfc(spans[i + 1].text) {
                            if mei == "த்" && uyir != "உ" {
                                let tail = slice_units_ref(surface, spans, i + 2, n);
                                push_plain(
                                    proposals,
                                    base.clone(),
                                    format!("{uyir}{tail}"),
                                    split_byte,
                                    i,
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    // Pattern 24 (`243-253, 257` Chariyai + case + `உம்` post-positioning):
    let case_suffixes = [
        "ஐ",
        "ஆல்",
        "ஆன்",
        "ஒடு",
        "ஓடு",
        "கு",
        "இன்",
        "இல்",
        "அது",
        "ஆது",
        "கண்",
    ];
    // `எல்லாம்` (`245`), `எல்லாரும்` / `எல்லீரும்` (`246`):
    if surface.starts_with("எல்லா") && surface.ends_with("உம்")
        || surface.starts_with("எல்லா") && surface.ends_with("ம்")
    {
        let sb = spans[2.min(last_internal)].byte_start;
        let su = 2.min(last_internal);
        for &cs in &case_suffixes {
            push_with_ctx(
                proposals,
                "எல்லாம்".to_owned(),
                cs.to_owned(),
                sb,
                su,
                CTX_ELLAAM_RAT_NONRAT,
            );
            push_plain(proposals, "எல்லாரும்".to_owned(), cs.to_owned(), sb, su);
        }
    }
    if surface.starts_with("எல்லீர்") {
        let sb = spans[2.min(last_internal)].byte_start;
        let su = 2.min(last_internal);
        for &cs in &case_suffixes {
            push_plain(proposals, "எல்லீரும்".to_owned(), cs.to_owned(), sb, su);
        }
    }
    // `பல/சில` (`244`), `அவ்/இவ்/உவ்/எவ்` (`250, 257`), `அஃது/இஃது/உஃது/அது/இது/உது` (`251`), `ஆ/மா/கோ` (`248`):
    let stem_prefixes: &[(&str, &[&str])] = &[
        ("பலவற்", &["பல"]),
        ("சிலவற்", &["சில"]),
        ("அவற்", &["அவ்"]),
        ("இவற்", &["இவ்"]),
        ("உவற்", &["உவ்"]),
        ("எவற்", &["எவ்"]),
        ("அத", &["அஃது", "அது"]),
        ("அஃத", &["அஃது"]),
        ("இத", &["இஃது", "இது"]),
        ("உத", &["உஃது", "உது"]),
        ("ஆன", &["ஆ"]),
        ("ஆவ", &["ஆ"]),
        ("மான", &["மா"]),
        ("மாவ", &["மா"]),
        ("கோன", &["கோ"]),
        ("கோவ", &["கோ"]),
    ];
    for &(pfx, stems) in stem_prefixes {
        if surface.starts_with(pfx) {
            let su = 1.min(last_internal);
            let sb = spans[su].byte_start;
            for &st in stems {
                for &cs in &case_suffixes {
                    push_plain(proposals, st.to_owned(), cs.to_owned(), sb, su);
                }
            }
            // General Sutra 238 content-word delegation after `அவற்று/அவற்றி..எவற்று/எவற்றி` (+ optional doubled stop):
            for &(arru_stem, orig_stem) in &[
                ("அவற்று", "அவ்"),
                ("அவற்றி", "அவ்"),
                ("இவற்று", "இவ்"),
                ("இவற்றி", "இவ்"),
                ("உவற்று", "உவ்"),
                ("உவற்றி", "உவ்"),
                ("எவற்று", "எவ்"),
                ("எவற்றி", "எவ்"),
            ] {
                if let Some(after_arru) = surface.strip_prefix(arru_stem) {
                    if !after_arru.is_empty() {
                        push_plain(
                            proposals,
                            orig_stem.to_owned(),
                            after_arru.to_owned(),
                            sb,
                            su,
                        );
                        if let Some(after_stop) = after_arru
                            .strip_prefix("க்")
                            .or_else(|| after_arru.strip_prefix("ச்"))
                            .or_else(|| after_arru.strip_prefix("த்"))
                            .or_else(|| after_arru.strip_prefix("ப்"))
                        {
                            if !after_stop.is_empty() {
                                push_plain(
                                    proposals,
                                    orig_stem.to_owned(),
                                    after_stop.to_owned(),
                                    sb,
                                    su,
                                );
                            }
                        }
                    }
                }
            }
            // Vowel-initial Sutra 238 after `அவற்ற்/இவற்ற்/உவற்ற்/எவற்ற்` (`அவற்றடி -> அவ் + அடி`):
            for &(arru_cut, orig_stem) in
                &[("அவற்", "அவ்"), ("இவற்", "இவ்"), ("உவற்", "உவ்"), ("எவற்", "எவ்")]
            {
                if let Some(after_cut) = surface.strip_prefix(arru_cut) {
                    let mut rem_units = FastLetters::new(after_cut);
                    if let Some(first_u) = rem_units.next() {
                        if let Some((mei, uyir)) = fast_split_uyirmei_nfc(first_u) {
                            if mei == "ற்" {
                                let tail = &after_cut[first_u.len()..];
                                push_plain(
                                    proposals,
                                    orig_stem.to_owned(),
                                    format!("{uyir}{tail}"),
                                    sb,
                                    su,
                                );
                            }
                        }
                    }
                }
            }
            // Content-word delegation after `அதன்/இதன்/உதன்` & `ஆன்/மான்/கோன்` (+ vowel-fused `கோனடி` & 237 `கோன்றீது`/`கோனன்று`):
            for &(n_stem, orig_stem) in &[
                ("அதன்", "அது"),
                ("அதன்", "அஃது"),
                ("இதன்", "இது"),
                ("இதன்", "இஃது"),
                ("உதன்", "உது"),
                ("உதன்", "உஃது"),
                ("ஆன்", "ஆ"),
                ("மான்", "மா"),
                ("கோன்", "கோ"),
            ] {
                if let Some(after_n) = surface.strip_prefix(n_stem) {
                    if !after_n.is_empty() {
                        push_plain(proposals, orig_stem.to_owned(), after_n.to_owned(), sb, su);
                        if let Some(first_u) = FastLetters::new(after_n).next() {
                            if let Some((mei, uyir)) = fast_split_uyirmei_nfc(first_u) {
                                if mei == "ற்" {
                                    if let Some(t_u) = fast_compose_uyirmei_nfc("த்", uyir) {
                                        let tail = &after_n[first_u.len()..];
                                        push_plain(
                                            proposals,
                                            orig_stem.to_owned(),
                                            format!("{t_u}{tail}"),
                                            sb,
                                            su,
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(pre_no_n) = n_stem.strip_suffix("ன்") {
                    let pre_units = FastLetters::new(pre_no_n).count();
                    if n > pre_units && slice_units_ref(surface, spans, 0, pre_units) == pre_no_n {
                        if let Some((mei, uyir)) = fast_split_uyirmei_nfc(spans[pre_units].text) {
                            let tail = slice_units_ref(surface, spans, pre_units + 1, n);
                            let sb_n = spans[pre_units].byte_start;
                            if mei == "ன்" {
                                push_plain(
                                    proposals,
                                    orig_stem.to_owned(),
                                    format!("{uyir}{tail}"),
                                    sb_n,
                                    pre_units,
                                );
                                if let Some(n_u) = fast_compose_uyirmei_nfc("ந்", uyir) {
                                    push_plain(
                                        proposals,
                                        orig_stem.to_owned(),
                                        format!("{n_u}{tail}"),
                                        sb_n,
                                        pre_units,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    // Decade `249` (`ஒருபானை`..`ஒன்பானை`):
    for (pfx, decade) in [
        ("ஒருபா", "ஒருபது"),
        ("இருபா", "இருபது"),
        ("முப்பா", "முப்பது"),
        ("நாற்பா", "நாற்பது"),
        ("ஐம்பா", "ஐம்பது"),
        ("அறுபா", "அறுபது"),
        ("எழுபா", "எழுபது"),
        ("எண்பா", "எண்பது"),
        ("ஒன்பா", "ஒன்பது"),
    ] {
        if surface.starts_with(pfx) {
            let su = last_internal;
            for &cs in &case_suffixes {
                push_plain(proposals, decade.to_owned(), cs.to_owned(), last_byte, su);
            }
        }
    }
    // Kurriyalugaram + `இன்` + `கண்` (`254` `நாட்டின்கண்`, `ஆற்றின்கண்`, `மருந்தின்கண்`), consonant + `உ` + `கு` (`சாத்தனுக்கு`):
    if let Some(pre) = surface.strip_suffix("ின்கண்") {
        let su = (n - 2).max(1);
        let sb = spans[su].byte_start;
        if let Some(stem) = pre.strip_suffix("ட்ட") {
            push_plain(proposals, format!("{stem}டு"), "கண்".to_owned(), sb, su);
        } else if let Some(stem) = pre.strip_suffix("ற்ற") {
            push_plain(proposals, format!("{stem}று"), "கண்".to_owned(), sb, su);
        } else {
            for (tail_base, u_unit) in [
                ("க", "கு"),
                ("ச", "சு"),
                ("ட", "டு"),
                ("த", "து"),
                ("ப", "பு"),
                ("ற", "று"),
            ] {
                if let Some(stem) = pre.strip_suffix(tail_base) {
                    push_plain(
                        proposals,
                        format!("{stem}{u_unit}"),
                        "கண்".to_owned(),
                        sb,
                        su,
                    );
                }
            }
        }
    }
    if surface.ends_with("க்கு") {
        let su = n - 1;
        // `rest == "க்கு"` can only happen when `spans[i..n]` is `["க்", "கு"]` (i.e. `i = n - 2`).
        if n >= 3 && spans[n - 2].text == "க்" && spans[n - 1].text == "கு" {
            let i = n - 2;
            let prefix = slice_units_ref(surface, spans, 0, i);
            let sb = spans[i].byte_start;
            push_plain(proposals, prefix.to_owned(), "கு".to_owned(), sb, i);
            if let Some(base) = prefix.strip_suffix("மாட") {
                push_plain(proposals, format!("{base}மாடம்"), "கு".to_owned(), sb, i);
            }
        }
        let _ = su;
    }

    // Pattern 25 (`247, 238` Oblique pronouns):
    let pronoun_inverses: &[(&str, &[&str])] = &[
        ("என", &["யான்", "நான்"]),
        ("என்", &["யான்", "நான்"]),
        ("தன", &["தான்"]),
        ("தன்", &["தான்"]),
        ("நின", &["நீ"]),
        ("நின்", &["நீ"]),
        ("உன", &["நீ"]),
        ("உன்", &["நீ"]),
        ("எம", &["யாம்"]),
        ("எம்", &["யாம்"]),
        ("தம", &["தாம்"]),
        ("தம்", &["தாம்"]),
        ("நம", &["நாம்"]),
        ("நம்", &["நாம்"]),
        ("நும", &["நீர்"]),
        ("நும்", &["நீர்"]),
        ("உம", &["நீர்"]),
        ("உம்", &["நீர்"]),
    ];
    for &(ob, noms) in pronoun_inverses {
        if let Some(rem) = surface.strip_prefix(ob) {
            let su = 2.min(last_internal);
            let sb = spans[su].byte_start;
            for &nom in noms {
                for &cs in &case_suffixes {
                    push_plain(proposals, nom.to_owned(), cs.to_owned(), sb, su);
                }
                if !rem.is_empty() && !rem.starts_with('\u{0BCD}') {
                    push_plain(proposals, nom.to_owned(), rem.to_owned(), sb, su);
                }
            }
        }
    }

    // Pattern 26 (Closed-class exact & prefix-mapped compounds: `136, 168-174, 180, 186-199, 203, 222, 233`):
    let exact_match: Option<(&str, &str, &'static [PunarchiContext])> = match surface {
        "தொண்ணூறு" => Some(("ஒன்பது", "பத்து", &[])),
        "தொள்ளாயிரம்" => Some(("ஒன்பது", "நூறு", &[])),
        "பன்னிரண்டு" => Some(("பத்து", "இரண்டு", CTX_ALVAZHI_UMMAITHOGAI)),
        "தேங்காய்" => Some(("தெங்கு", "காய்", &[])),
        "தெங்கங்காய்" => Some(("தெங்கு", "காய்", &[])),
        "நாடுரி" => Some(("நாழி", "உரி", &[])),
        "பனாட்டு" => Some(("பனை", "அட்டு", &[])),
        "அங்கை" => Some(("அகம்", "கை", &[])),
        "அஞ்செவி" => Some(("அகம்", "செவி", &[])),
        "அஞ்சிறை" => Some(("அகம்", "சிறை", &[])),
        "அதான்று" => Some(("அது", "அன்று", &[])),
        "பலபல" | "பலப்பல" | "பற்பல" | "பல்பல" => {
            Some(("பல", "பல", &[]))
        }
        "சிலசில" | "சிலச்சில" | "சிற்சில" | "சில்சில" => {
            Some(("சில", "சில", &[]))
        }
        "ஒவ்வொன்று" => Some(("ஒன்று", "ஒன்று", CTX_ALVAZHI_DISTRIBUTIVE)),
        "இவ்விரண்டு" => Some(("இரண்டு", "இரண்டு", CTX_ALVAZHI_DISTRIBUTIVE)),
        "மும்மூன்று" => Some(("மூன்று", "மூன்று", CTX_ALVAZHI_DISTRIBUTIVE)),
        "நந்நான்கு" => Some(("நான்கு", "நான்கு", CTX_ALVAZHI_DISTRIBUTIVE)),
        "ஐவைந்து" => Some(("ஐந்து", "ஐந்து", CTX_ALVAZHI_DISTRIBUTIVE)),
        "அவ்வாறு" => Some(("ஆறு", "ஆறு", CTX_ALVAZHI_DISTRIBUTIVE)),
        "எவ்வேழு" => Some(("ஏழு", "ஏழு", CTX_ALVAZHI_DISTRIBUTIVE)),
        "எவ்வெட்டு" => Some(("எட்டு", "எட்டு", CTX_ALVAZHI_DISTRIBUTIVE)),
        "பப்பத்து" => Some(("பத்து", "பத்து", CTX_ALVAZHI_DISTRIBUTIVE)),
        "ஒருபது" | "ஒருபஃது" => Some(("ஒன்று", "பத்து", &[])),
        "இருபது" | "இருபஃது" => Some(("இரண்டு", "பத்து", &[])),
        "முப்பது" => Some(("மூன்று", "பத்து", &[])),
        "நாற்பது" => Some(("நான்கு", "பத்து", &[])),
        "ஐம்பது" => Some(("ஐந்து", "பத்து", &[])),
        "அறுபது" => Some(("ஆறு", "பத்து", &[])),
        "எழுபது" => Some(("ஏழு", "பத்து", &[])),
        "எண்பது" => Some(("எட்டு", "பத்து", &[])),
        "சிற்றூர்" => Some(("சிறுமை", "ஊர்", CTX_ALVAZHI_PANPUTHOGAI)),
        "வெற்றிலை" => Some(("வெறுமை", "இலை", CTX_ALVAZHI_PANPUTHOGAI)),
        "கரியன்" => Some(("கருமை", "அன்", CTX_ALVAZHI_PANPUTHOGAI)),
        "பெரியன்" => Some(("பெருமை", "அன்", CTX_ALVAZHI_PANPUTHOGAI)),
        "சேதாம்பல்" => Some(("செம்மை", "ஆம்பல்", CTX_ALVAZHI_PANPUTHOGAI)),
        "பாசடை" => Some(("பசுமை", "அடை", CTX_ALVAZHI_PANPUTHOGAI)),
        "நல்லன்" => Some(("நன்மை", "அன்", CTX_ALVAZHI_PANPUTHOGAI)),
        "வல்லன்" => Some(("வன்மை", "அன்", CTX_ALVAZHI_PANPUTHOGAI)),
        "மூதூர்" => Some(("முதுமை", "ஊர்", CTX_ALVAZHI_PANPUTHOGAI)),
        "புத்தூர்" => Some(("புதுமை", "ஊர்", CTX_ALVAZHI_PANPUTHOGAI)),
        "செம்மலர்" => Some(("செம்மை", "மலர்", CTX_ALVAZHI_PANPUTHOGAI)),
        "செந்நீர்" => Some(("செம்மை", "நீர்", CTX_ALVAZHI_PANPUTHOGAI)),
        "வெம்மதி" => Some(("வெம்மை", "மதி", CTX_ALVAZHI_PANPUTHOGAI)),
        "பழந்தமிழ்" => Some(("பழமை", "தமிழ்", CTX_ALVAZHI_PANPUTHOGAI)),
        "அருங்கடல்" => Some(("அருமை", "கடல்", CTX_ALVAZHI_PANPUTHOGAI)),
        "இளந்தமிழ்" => Some(("இளமை", "தமிழ்", CTX_ALVAZHI_PANPUTHOGAI)),
        "கடுஞ்சொல்" => Some(("கடுமை", "சொல்", CTX_ALVAZHI_PANPUTHOGAI)),
        "நற்றமிழ்" => Some(("நன்மை", "தமிழ்", CTX_ALVAZHI_PANPUTHOGAI)),
        "நற்குணம்" => Some(("நன்மை", "குணம்", CTX_ALVAZHI_PANPUTHOGAI)),
        "தண்டமிழ்" => Some(("தண்மை", "தமிழ்", CTX_ALVAZHI_PANPUTHOGAI)),
        "மென்பூ" => Some(("மென்மை", "பூ", CTX_ALVAZHI_PANPUTHOGAI)),
        "பேரூர்" => Some(("பெருமை", "ஊர்", CTX_ALVAZHI_PANPUTHOGAI)),
        _ => None,
    };
    if let Some((f, s, extra)) = exact_match {
        let su = (n / 2).max(1).min(last_internal);
        let sb = spans[su].byte_start;
        push_with_ctx(proposals, f.to_owned(), s.to_owned(), sb, su, extra);
    }

    // Prefix-based closed-class stems (Directions `186`, Numerals `188-197`, `168-174`, `233`):
    let prefix_maps: &[(&str, &str)] = &[
        ("வட", "வடக்கு"),
        ("குட", "குடக்கு"),
        ("குண", "குணக்கு"),
        ("தென்", "தெற்கு"),
        ("மேல்", "மேற்கு"),
        ("கீழ்", "கிழக்கு"),
        ("உரிய", "உரி"),
        ("வாழி", "வாழிய"),
        ("நிலவு", "நிலா"),
        ("நில", "நிலா"),
        ("அன்று", "அன்றி"),
        ("இன்று", "இன்றி"),
        ("ஒருபத்த", "ஒருபஃது"),
        ("ஒருபத்த", "ஒருபது"),
        ("இருபத்த", "இருபஃது"),
        ("இருபத்த", "இருபது"),
        ("முப்பத்த", "முப்பஃது"),
        ("முப்பத்த", "முப்பது"),
        ("நாற்பத்த", "நாற்பஃது"),
        ("நாற்பத்த", "நாற்பது"),
        ("ஐம்பத்த", "ஐம்பஃது"),
        ("ஐம்பத்த", "ஐம்பது"),
        ("அறுபத்த", "அறுபஃது"),
        ("அறுபத்த", "அறுபது"),
        ("எழுபத்த", "எழுபஃது"),
        ("எழுபத்த", "எழுபது"),
        ("எண்பத்த", "எண்பஃது"),
        ("எண்பத்த", "எண்பது"),
        ("ஒருபத்து", "ஒருபஃது"),
        ("ஒருபத்து", "ஒருபது"),
        ("இருபத்து", "இருபஃது"),
        ("இருபத்து", "இருபது"),
        ("முப்பத்து", "முப்பஃது"),
        ("முப்பத்து", "முப்பது"),
        ("நாற்பத்து", "நாற்பஃது"),
        ("நாற்பத்து", "நாற்பது"),
        ("ஐம்பத்து", "ஐம்பஃது"),
        ("ஐம்பத்து", "ஐம்பது"),
        ("அறுபத்து", "அறுபஃது"),
        ("அறுபத்து", "அறுபது"),
        ("எழுபத்து", "எழுபஃது"),
        ("எழுபத்து", "எழுபது"),
        ("எண்பத்து", "எண்பஃது"),
        ("எண்பத்து", "எண்பது"),
        ("பதின்", "பத்து"),
        ("பதிற்ற", "பத்து"),
        ("பதின", "பத்து"),
        ("நால்", "நான்கு"),
        ("நான்", "நான்கு"),
        ("ஒரு", "ஒன்று"),
        ("இரு", "இரண்டு"),
        ("அறு", "ஆறு"),
        ("எழு", "ஏழு"),
        ("எண்", "எட்டு"),
    ];
    for &(pfx, orig) in prefix_maps {
        if surface.starts_with(pfx) {
            let pfx_units = FastLetters::new(pfx).count();
            if pfx_units >= 1 && pfx_units < n {
                let sb = spans[pfx_units].byte_start;
                let rem = slice_units_ref(surface, spans, pfx_units, n);
                push_plain(proposals, orig.to_owned(), rem.to_owned(), sb, pfx_units);
                if pfx == "கீழ்" {
                    if let Some(rem_after_stop) = rem
                        .strip_prefix("க்")
                        .or_else(|| rem.strip_prefix("ச்"))
                        .or_else(|| rem.strip_prefix("த்"))
                        .or_else(|| rem.strip_prefix("ப்"))
                    {
                        if !rem_after_stop.is_empty() {
                            push_plain(
                                proposals,
                                orig.to_owned(),
                                rem_after_stop.to_owned(),
                                sb,
                                pfx_units,
                            );
                        }
                    }
                }
                // Handle fused vowel right after `பதின்`/`ஒருபத்த`..`எண்பத்த`/`பதிற்ற` (`பதினொன்று`, `இருபத்தொன்று`, `முப்பத்தைந்து`).
                if matches!(
                    pfx,
                    "ஒருபத்த"
                        | "இருபத்த"
                        | "முப்பத்த"
                        | "நாற்பத்த"
                        | "ஐம்பத்த"
                        | "அறுபத்த"
                        | "எழுபத்த"
                        | "எண்பத்த"
                        | "பதிற்ற"
                        | "பதின"
                ) {
                    for num_u in [
                        "ஒன்று",
                        "இரண்டு",
                        "மூன்று",
                        "நான்கு",
                        "ஐந்து",
                        "ஆறு",
                        "ஏழு",
                        "எட்டு",
                        "ஒன்பது",
                        "ஆயிரம்",
                    ] {
                        push_plain(proposals, orig.to_owned(), num_u.to_owned(), sb, pfx_units);
                    }
                }
            }
        }
    }
    // Fused `நால் + V` (`நாலடி -> நான்கு + அடி`), `நான் + ந்` (`நானாழி -> நான்கு + நாழி`), `ஏழ் + V` (`ஏழாயிரம் -> ஏழு + ஆயிரம்`):
    if n >= 2 {
        if spans[0].text == "நா" {
            if let Some((mei, uyir)) = fast_split_uyirmei_nfc(spans[1].text) {
                if matches!(mei, "ல்" | "ன்") {
                    let tail = slice_units_ref(surface, spans, 2, n);
                    let sb = spans[1].byte_start;
                    let second = if mei == "ல்" {
                        format!("{uyir}{tail}")
                    } else if let Some(na_u) = fast_compose_uyirmei_nfc("ந்", uyir) {
                        format!("{na_u}{tail}")
                    } else {
                        String::new()
                    };
                    if !second.is_empty() {
                        push_plain(proposals, "நான்கு".to_owned(), second, sb, 1);
                    }
                }
            }
        } else if spans[0].text == "ஏ" {
            if let Some((mei, uyir)) = fast_split_uyirmei_nfc(spans[1].text) {
                if mei == "ழ்" {
                    let tail = slice_units_ref(surface, spans, 2, n);
                    let sb = spans[1].byte_start;
                    push_plain(proposals, "ஏழு".to_owned(), format!("{uyir}{tail}"), sb, 1);
                }
            }
        }
    }
}

#[inline]
fn case_suffix_could_match_rest(rest: &str, case_sfx: &str) -> bool {
    if rest.len() <= "த்து".len() {
        return false;
    }
    match case_sfx {
        "ஐ" => rest.ends_with('\u{0BC8}'),
        "ஆல்" => rest.ends_with("ால்"),
        "ஆன்" => rest.ends_with("ான்"),
        "ஒடு" => rest.ends_with("ொடு"),
        "ஓடு" => rest.ends_with("ோடு"),
        "கு" => rest.ends_with("கு"),
        "இன்" => rest.ends_with("ின்"),
        "இல்" => rest.ends_with("ில்"),
        "அது" => rest.ends_with("து"),
        "கண்" => rest.ends_with("கண்"),
        _ => false,
    }
}
