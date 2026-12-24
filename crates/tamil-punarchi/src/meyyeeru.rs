//! Chapter 2 (*Meyyeerrup Punariyal*, Sutras 204-239) Stage 3B, 3C, and 3D consonant-final rules.

use crate::context::{
    AlterationKind, ContextSubtype, GrammaticalRelation, LexicalClass, PunarchiContext,
};
use crate::fast_tamil::{
    fast_compose_uyirmei_nfc, fast_first_unit_nfc, fast_is_independent_uyir_nfc, fast_is_mei_nfc,
    fast_is_native_mei, fast_is_thanikkuril_otru_nfc, fast_last_unit_nfc, fast_split_uyirmei_nfc,
    fast_unit_mei_nfc, fast_unit_vowel_nfc,
};
use crate::phonology::{homorganic_nasal, is_vallinam_initial_unit};
use crate::pipeline::{BoundaryState, EvalState, RelationTrack, SmallStates};
use crate::tables;
use crate::uyireeru;

/// Stage 3B (Sutra 237): Pre-mutation of `த`/`ந` after `ன்/ல்/ண்/ள்` BEFORE Stage 3C mutates the left final.
///
/// Sets `flags.triggered_237 = Some((left_final_char, orig_right_char))` so Stage 3C (`209/210/227/228/229`)
/// produces all 12 attested surface clusters/singletons and enforces Sutra 117 (`*ல்த`/`*ள்த` ban).
pub fn apply_stage_3b(state: BoundaryState) -> BoundaryState {
    apply_stage_3b_eval::<true>(EvalState::from_boundary(state)).s
}

pub(crate) fn apply_stage_3b_eval<const TRACE: bool>(mut es: EvalState) -> EvalState {
    let Some(last_l) = fast_last_unit_nfc(&es.s.left) else {
        return es;
    };
    let left_tag = match last_l {
        "ன்" => 'ன',
        "ல்" => 'ல',
        "ண்" => 'ண',
        "ள்" => 'ள',
        _ => return es,
    };

    let Some(first_r) = fast_first_unit_nfc(&es.s.right) else {
        return es;
    };
    let first_r_len = first_r.len();
    let Some((r_mei, r_uyir)) = fast_split_uyirmei_nfc(first_r) else {
        return es;
    };

    let (orig_r_tag, new_r_mei) = match (left_tag, r_mei) {
        ('ன' | 'ல', "த்") => ('த', "ற்"),
        ('ன' | 'ல', "ந்") => ('ந', "ன்"),
        ('ண' | 'ள', "த்") => ('த', "ட்"),
        ('ண' | 'ள', "ந்") => ('ந', "ண்"),
        _ => return es,
    };

    if let Some(mutated_first) = fast_compose_uyirmei_nfc(new_r_mei, r_uyir) {
        let rest = &es.s.right[first_r_len..];
        let mut new_right = String::with_capacity(mutated_first.len() + rest.len());
        new_right.push_str(mutated_first);
        new_right.push_str(rest);
        es.push_step::<TRACE>(
            237,
            "nannool_237_ta_na_mutation",
            3,
            AlterationKind::Thirithal,
            |l, r| format!("{l} + {r}"),
            |l, _| format!("{l} + {new_right}"),
        );
        es.s.right = new_right;
        es.s.flags.triggered_237 = Some((left_tag, orig_r_tag));
    }

    es
}

/// Stage 3C core consonant-final morphophonemics (`209-210`, `219-220`, `224`, `227-229`, `158`).
pub fn apply_stage_3c_consonant_final(
    state: BoundaryState,
    context: &PunarchiContext,
) -> Vec<BoundaryState> {
    let mut track = RelationTrack::default();
    apply_stage_3c_consonant_final_eval::<true>(
        EvalState::from_boundary(state),
        context,
        &mut track,
    )
    .into_boundary_vec()
}

pub(crate) fn apply_stage_3c_consonant_final_eval<const TRACE: bool>(
    es: EvalState,
    context: &PunarchiContext,
    track: &mut RelationTrack,
) -> SmallStates {
    let Some(last_l_slice) = fast_last_unit_nfc(&es.s.left) else {
        return SmallStates::One(es);
    };
    let last_l_len = last_l_slice.len();
    let Some(last_l) = fast_unit_mei_nfc(last_l_slice) else {
        return SmallStates::One(es);
    };
    if !fast_is_mei_nfc(last_l_slice) || !fast_is_native_mei(last_l) {
        return SmallStates::One(es);
    }

    let Some(first_r) = fast_first_unit_nfc(&es.s.right) else {
        return SmallStates::One(es);
    };
    let first_r_is_uyir = fast_is_independent_uyir_nfc(first_r);
    let first_r_mei = fast_unit_mei_nfc(first_r);
    let first_r_is_vallinam = is_vallinam_initial_unit(first_r);

    match last_l {
        "ண்" | "ன்" => apply_nna_na::<TRACE>(
            es,
            context,
            last_l_len,
            last_l,
            first_r_is_uyir,
            first_r_mei,
            first_r_is_vallinam,
            track,
        ),
        "ம்" => apply_magaram::<TRACE>(
            es,
            context,
            last_l_len,
            first_r_is_uyir,
            first_r_mei,
            first_r_is_vallinam,
            track,
        ),
        "ய்" | "ர்" | "ழ்" => apply_ya_ra_zha::<TRACE>(
            es,
            context,
            last_l_len,
            last_l,
            first_r_is_uyir,
            first_r_mei,
            first_r_is_vallinam,
        ),
        "ல்" | "ள்" => apply_la_lla::<TRACE>(
            es,
            context,
            last_l_len,
            last_l,
            first_r_is_uyir,
            first_r_mei,
            track,
        ),
        "வ்" => apply_vagaram::<TRACE>(
            es,
            context,
            last_l_len,
            first_r_is_uyir,
            first_r_mei,
            first_r_is_vallinam,
            track,
        ),
        _ => SmallStates::One(es),
    }
}

/// Stage 3D (Sutra 205): *Thanikkuril Otru* doubling before independent vowels (unless `suppress_205`).
pub fn apply_stage_3d(state: BoundaryState) -> BoundaryState {
    apply_stage_3d_eval::<true>(EvalState::from_boundary(state)).s
}

pub(crate) fn apply_stage_3d_eval<const TRACE: bool>(mut es: EvalState) -> EvalState {
    if es.s.flags.suppress_205 {
        return es;
    }
    let Some(first_r) = fast_first_unit_nfc(&es.s.right) else {
        return es;
    };
    if !fast_is_independent_uyir_nfc(first_r)
        || (!fast_is_thanikkuril_otru_nfc(&es.s.left) && !es.s.flags.force_205)
    {
        return es;
    }

    let Some(last_l) = fast_last_unit_nfc(&es.s.left) else {
        return es;
    };
    let mut new_left = String::with_capacity(es.s.left.len() + last_l.len());
    new_left.push_str(&es.s.left);
    new_left.push_str(last_l);
    es.push_step::<TRACE>(
        205,
        "nannool_205_thanikkuril_otru",
        3,
        AlterationKind::Thonral,
        |l, r| format!("{l} + {r}"),
        |_, r| format!("{new_left} + {r}"),
    );
    es.s.left = new_left;
    es
}

fn restore_237_t_right(right: &str) -> String {
    if let Some(first_r) = fast_first_unit_nfc(right) {
        if let Some((_, uyir)) = fast_split_uyirmei_nfc(first_r) {
            if let Some(t_unit) = fast_compose_uyirmei_nfc("த்", uyir) {
                let tail = &right[first_r.len()..];
                let mut out = String::with_capacity(t_unit.len() + tail.len());
                out.push_str(t_unit);
                out.push_str(tail);
                return out;
            }
        }
    }
    right.to_owned()
}

#[inline]
fn replace_last_unit_str(left: &str, last_l_len: usize, replacement: &str) -> String {
    let prefix_len = left.len() - last_l_len;
    let mut out = String::with_capacity(prefix_len + replacement.len());
    out.push_str(&left[..prefix_len]);
    out.push_str(replacement);
    out
}

#[inline]
fn drop_last_unit_str(left: &str, last_l_len: usize) -> String {
    left[..left.len() - last_l_len].to_owned()
}

#[allow(clippy::too_many_arguments)]
fn apply_nna_na<const TRACE: bool>(
    mut es: EvalState,
    context: &PunarchiContext,
    last_l_len: usize,
    last_l: &str,
    first_r_is_uyir: bool,
    first_r_mei: Option<&'static str>,
    first_r_is_vallinam: bool,
    track: &mut RelationTrack,
) -> SmallStates {
    if first_r_is_uyir {
        return SmallStates::One(es);
    }

    let thanikkuril = fast_is_thanikkuril_otru_nfc(&es.s.left);

    // Sutra 210: Non-Thanikkuril `ண்`/`ன்` deletes before 237-mutated `ந` in both Alvazhi and Vetrumai.
    if matches!(es.s.flags.triggered_237, Some((_, 'ந'))) {
        if !thanikkuril {
            let new_left = drop_last_unit_str(&es.s.left, last_l_len);
            es.push_step::<TRACE>(
                210,
                "nannool_210_nna_na_elision_before_mutated_na",
                3,
                AlterationKind::Keduthal,
                |l, r| format!("{l} + {r}"),
                |_, r| format!("{new_left} + {r}"),
            );
            es.s.left = new_left;
            return SmallStates::One(es);
        }
        // Thanikkuril `பொன் + நன்று -> பொன்னன்று`, `மண் + நன்று -> மண்ணன்று` (237 already applied; 209 natural).
        return SmallStates::One(emit_209_iyalbu::<TRACE>(es, None, 40));
    }

    let is_stop = first_r_is_vallinam || matches!(es.s.flags.triggered_237, Some((_, 'த')));

    // Sutra 218: `நின்` natural in Vetrumai; `தன்`/`என்` optional (`தன்பகை`/`தற்பகை`, `என்பகை`/`எற்பகை`).
    // Evaluated before `block_209_stop` so `தான்`/`யான்` pronouns retain Sutra 218 alternation.
    if is_stop && matches!(es.s.left.as_str(), "நின்" | "தன்" | "என்") && es.s.right != "கு"
    {
        track.needs_vetrumai = true;
    }
    if is_stop
        && context.effective_relation() == GrammaticalRelation::Vetrumai
        && matches!(es.s.left.as_str(), "நின்" | "தன்" | "என்")
        && es.s.right != "கு"
    {
        if es.s.left == "நின்" {
            es.push_step::<TRACE>(
                218,
                "nannool_218_than_en_nin",
                3,
                AlterationKind::Iyalbu,
                |l, r| format!("{l} + {r}"),
                |l, r| format!("{l}{r}"),
            );
            return SmallStates::One(es);
        }
        let mut es_nat = es.clone();
        es_nat.push_step::<TRACE>(
            218,
            "nannool_218_than_en_nin",
            3,
            AlterationKind::Iyalbu,
            |l, r| format!("{l} + {r}"),
            |l, r| format!("{l}{r}"),
        );
        es_nat.s.priority_rank = 25;

        let new_left = replace_last_unit_str(&es.s.left, last_l_len, "ற்");
        es.push_step::<TRACE>(
            218,
            "nannool_218_than_en_nin",
            3,
            AlterationKind::Thirithal,
            |l, r| format!("{l} + {r}"),
            |_, r| format!("{new_left} + {r}"),
        );
        es.s.left = new_left;
        es.s.optional_variant = true;
        es.s.priority_rank = 40;
        return SmallStates::Two(es_nat, es);
    }

    if es.s.flags.block_209_stop {
        if es.meta.has_193 {
            return SmallStates::One(emit_209_iyalbu::<TRACE>(es, None, 25));
        }
        return SmallStates::One(es);
    }

    // Sutra 211: `ண்`-final branch/group names, `பரண்`, `கவண்` stay natural in Vetrumai; edible `எண்`/`சாண்` optional `ட்` in Alvazhi.
    if last_l == "ண்" && is_stop {
        if tables::in_closed_class("paran_kavan_211_stems", &es.s.left) {
            track.needs_vetrumai = true;
        }
        let rel = if es.s.flags.is_panputhogai_stem
            && context.relation == GrammaticalRelation::Unspecified
        {
            GrammaticalRelation::Alvazhi
        } else {
            context.effective_relation()
        };
        if rel == GrammaticalRelation::Vetrumai
            && (tables::in_closed_class("paran_kavan_211_stems", &es.s.left)
                || context.lexical_class == Some(LexicalClass::BranchName))
        {
            es.push_step::<TRACE>(
                211,
                "nannool_211_nna_branch_and_measure",
                3,
                AlterationKind::Iyalbu,
                |l, r| format!("{l} + {r}"),
                |l, r| format!("{l}{r}"),
            );
            return SmallStates::One(es);
        }
        if rel == GrammaticalRelation::Alvazhi
            && (context.lexical_class == Some(LexicalClass::FoodSesame)
                || (es.s.left == "சாண்" && context.lexical_class == Some(LexicalClass::MeasureWord)))
        {
            let mut es_nat = es.clone();
            es_nat.push_step::<TRACE>(
                211,
                "nannool_211_nna_branch_and_measure",
                3,
                AlterationKind::Iyalbu,
                |l, r| format!("{l} + {r}"),
                |l, r| format!("{l}{r}"),
            );
            es_nat.s.priority_rank = 25;

            let new_left = replace_last_unit_str(&es.s.left, last_l_len, "ட்");
            es.push_step::<TRACE>(
                211,
                "nannool_211_nna_branch_and_measure",
                3,
                AlterationKind::Thirithal,
                |l, r| format!("{l} + {r}"),
                |_, r| format!("{new_left} + {r}"),
            );
            es.s.left = new_left;
            es.s.optional_variant = true;
            es.s.priority_rank = 40;
            return SmallStates::Two(es_nat, es);
        }
    }

    // Sutra 216: `குயின்`, `ஊன்` stay natural in Vetrumai.
    if is_stop && tables::in_closed_class("kuyin_oon_stems", &es.s.left) {
        es.push_step::<TRACE>(
            216,
            "nannool_216_kuyin_oon_iyalbu",
            3,
            AlterationKind::Iyalbu,
            |l, r| format!("{l} + {r}"),
            |l, r| format!("{l}{r}"),
        );
        return SmallStates::One(es);
    }

    // Sutra 218: `நின்` natural in Vetrumai; `தன்`/`என்` optional (`தன்பகை`/`தற்பகை`).
    if is_stop && context.effective_relation() == GrammaticalRelation::Vetrumai {
        if es.s.left == "நின்" {
            es.push_step::<TRACE>(
                218,
                "nannool_218_than_en_nin",
                3,
                AlterationKind::Iyalbu,
                |l, r| format!("{l} + {r}"),
                |l, r| format!("{l}{r}"),
            );
            return SmallStates::One(es);
        }
        if matches!(es.s.left.as_str(), "தன்" | "என்") && es.s.right != "கு" {
            let mut es_nat = es.clone();
            es_nat.push_step::<TRACE>(
                218,
                "nannool_218_than_en_nin",
                3,
                AlterationKind::Iyalbu,
                |l, r| format!("{l} + {r}"),
                |l, r| format!("{l}{r}"),
            );
            es_nat.s.priority_rank = 25;

            let new_left = replace_last_unit_str(&es.s.left, last_l_len, "ற்");
            es.push_step::<TRACE>(
                218,
                "nannool_218_than_en_nin",
                3,
                AlterationKind::Thirithal,
                |l, r| format!("{l} + {r}"),
                |_, r| format!("{new_left} + {r}"),
            );
            es.s.left = new_left;
            es.s.optional_variant = true;
            es.s.priority_rank = 40;
            return SmallStates::Two(es_nat, es);
        }
        // Sutra 213: `மீன்` optional (`மீன்கண்` / `மீற்கண்`).
        if es.s.left == "மீன்" {
            let mut es_nat = es.clone();
            es_nat.push_step::<TRACE>(
                213,
                "nannool_213_meen_vetrumai",
                3,
                AlterationKind::Iyalbu,
                |l, r| format!("{l} + {r}"),
                |l, r| format!("{l}{r}"),
            );
            es_nat.s.priority_rank = 30;
            let new_left = replace_last_unit_str(&es.s.left, last_l_len, "ற்");
            es.push_step::<TRACE>(
                213,
                "nannool_213_meen_vetrumai",
                3,
                AlterationKind::Thirithal,
                |l, r| format!("{l} + {r}"),
                |_, r| format!("{new_left} + {r}"),
            );
            es.s.left = new_left;
            es.s.optional_variant = true;
            es.s.priority_rank = 40;
            return SmallStates::Two(es_nat, es);
        }
    }
    if is_stop && es.s.left == "மீன்" {
        track.needs_vetrumai = true;
    }

    // Sutra 214: `தேன்` special optionality (natural / `ன்`-drop before Mellinam / stop + nasal before Vallinam, plus `209` `தேற்றுளி`).
    if es.s.left == "தேன்" {
        let rm_cur = first_r_mei.unwrap_or("");
        let is_mutated_t = matches!(es.s.flags.triggered_237, Some((_, 'த')));
        if matches!(rm_cur, "ஞ்" | "ம்") {
            let mut es_nat = es.clone();
            es_nat.push_step::<TRACE>(
                214,
                "nannool_214_then_special",
                3,
                AlterationKind::Iyalbu,
                |_, r| format!("தேன் + {r}"),
                |_, r| format!("தேன்{r}"),
            );
            es_nat.s.priority_rank = 25;
            es.push_step::<TRACE>(
                214,
                "nannool_214_then_special",
                3,
                AlterationKind::Keduthal,
                |_, r| format!("தேன் + {r}"),
                |_, r| format!("தே + {r}"),
            );
            es.s.left = "தே".to_owned();
            es.s.optional_variant = true;
            es.s.priority_rank = 40;
            return SmallStates::Two(es_nat, es);
        }
        if is_stop {
            let mut out = Vec::new();
            if is_mutated_t {
                track.needs_vetrumai = true;
            }
            let vetrumai_237 =
                is_mutated_t && context.effective_relation() == GrammaticalRelation::Vetrumai;
            if vetrumai_237 {
                let mut es_209 = es.clone();
                let new_left = replace_last_unit_str(&es_209.s.left, last_l_len, "ற்");
                es_209.push_step::<TRACE>(
                    209,
                    "nannool_209_nna_na_vetrumai_stop",
                    3,
                    AlterationKind::Thirithal,
                    |l, r| format!("{l} + {r}"),
                    |_, r| format!("{new_left} + {r}"),
                );
                es_209.s.left = new_left;
                es_209.s.priority_rank = 20;
                out.push(es_209);
            }
            let mut es_nat = es.clone();
            es_nat.push_step::<TRACE>(
                214,
                "nannool_214_then_special",
                3,
                AlterationKind::Iyalbu,
                |_, r| format!("தேன் + {r}"),
                |_, r| format!("தேன்{r}"),
            );
            es_nat.s.optional_variant = vetrumai_237;
            es_nat.s.priority_rank = if vetrumai_237 { 35 } else { 25 };
            out.push(es_nat);

            let (orig_right, rm) = if is_mutated_t {
                (restore_237_t_right(&es.s.right), "த்")
            } else {
                (es.s.right.clone(), rm_cur)
            };
            let mut es_stop = es.clone();
            es_stop.s.right = orig_right.clone();
            es_stop.push_step::<TRACE>(
                214,
                "nannool_214_then_special",
                3,
                AlterationKind::Thirithal,
                |_, _| format!("தேன் + {orig_right}"),
                |_, _| format!("தே{rm} + {orig_right}"),
            );
            es_stop.s.left = format!("தே{rm}");
            es_stop.s.optional_variant = true;
            es_stop.s.priority_rank = 40;
            out.push(es_stop);
            if let Some(nasal) = homorganic_nasal(rm) {
                es.s.right = orig_right.clone();
                es.push_step::<TRACE>(
                    214,
                    "nannool_214_then_special",
                    3,
                    AlterationKind::Thirithal,
                    |_, _| format!("தேன் + {orig_right}"),
                    |_, _| format!("தே{nasal} + {orig_right}"),
                );
                es.s.left = format!("தே{nasal}");
                es.s.optional_variant = true;
                es.s.priority_rank = 45;
                out.push(es);
            }
            return SmallStates::Many(out);
        }
    }

    // Sutra 215: `எகின்` (SwanEkin) stays natural or takes `+ அ` + stop/nasal (restoring 237-mutated `த` after `அ`).
    if es.s.left == "எகின்" && context.lexical_class == Some(LexicalClass::SwanEkin) && is_stop
    {
        let mut es_nat = es.clone();
        es_nat.push_step::<TRACE>(
            215,
            "nannool_215_ekin_swan",
            3,
            AlterationKind::Iyalbu,
            |_, r| format!("எகின் + {r}"),
            |_, r| format!("எகின்{r}"),
        );
        es_nat.s.priority_rank = 25;

        let (orig_right, rm) = if matches!(es.s.flags.triggered_237, Some((_, 'த'))) {
            (restore_237_t_right(&es.s.right), "த்")
        } else {
            (es.s.right.clone(), first_r_mei.unwrap_or(""))
        };
        let mut es_stop = es.clone();
        es_stop.s.right = orig_right.clone();
        es_stop.push_step::<TRACE>(
            215,
            "nannool_215_ekin_swan",
            3,
            AlterationKind::Thonral,
            |_, _| format!("எகின் + {orig_right}"),
            |_, _| format!("எகின{rm} + {orig_right}"),
        );
        es_stop.s.left = format!("எகின{rm}");
        es_stop.s.optional_variant = true;
        es_stop.s.priority_rank = 40;
        if let Some(nasal) = homorganic_nasal(rm) {
            es.s.right = orig_right.clone();
            es.push_step::<TRACE>(
                215,
                "nannool_215_ekin_swan",
                3,
                AlterationKind::Thonral,
                |_, _| format!("எகின் + {orig_right}"),
                |_, _| format!("எகின{nasal} + {orig_right}"),
            );
            es.s.left = format!("எகின{nasal}");
            es.s.optional_variant = true;
            es.s.priority_rank = 45;
            return SmallStates::Many(vec![es_nat, es_stop, es]);
        }
        return SmallStates::Two(es_nat, es_stop);
    }

    if is_stop {
        let stop_repl = if last_l == "ண்" {
            "ட்"
        } else {
            "ற்"
        };
        let make_stop = |mut s: EvalState, req_ctx: Option<String>, rank: u32| {
            let new_left = replace_last_unit_str(&s.s.left, last_l_len, stop_repl);
            s.push_step::<TRACE>(
                209,
                "nannool_209_nna_na_vetrumai_stop",
                3,
                AlterationKind::Thirithal,
                |l, r| format!("{l} + {r}"),
                |_, r| format!("{new_left} + {r}"),
            );
            s.s.left = new_left;
            if req_ctx.is_some() {
                s.s.required_context = req_ctx;
            }
            s.s.priority_rank = s.s.priority_rank.min(rank);
            s
        };

        let eff_rel = if es.s.flags.is_panputhogai_stem
            && context.relation == GrammaticalRelation::Unspecified
        {
            GrammaticalRelation::Alvazhi
        } else {
            context.effective_relation()
        };
        return match eff_rel {
            GrammaticalRelation::Vetrumai => SmallStates::One(make_stop(es, None, 35)),
            GrammaticalRelation::Alvazhi => {
                SmallStates::One(emit_209_iyalbu::<TRACE>(es, None, 40))
            }
            GrammaticalRelation::Unspecified => SmallStates::Two(
                emit_209_iyalbu::<TRACE>(es.clone(), None, 40),
                make_stop(es, Some("vetrumai".to_owned()), 50),
            ),
        };
    }

    if first_r_mei == Some("ய்") {
        let primary = emit_209_iyalbu::<TRACE>(es.clone(), None, 45);
        if let Some(alt_206) = make_206_minority_i::<TRACE>(es, last_l_len, last_l) {
            return SmallStates::Two(primary, alt_206);
        }
        return SmallStates::One(primary);
    }
    SmallStates::One(emit_209_iyalbu::<TRACE>(es, None, 45))
}

/// Sutra 206: Contested minority `இ`-insertion after non-`ய்` consonants before `ய` (`வேளியாவன்`, `மண்ணியாது`).
fn make_206_minority_i<const TRACE: bool>(
    mut es: EvalState,
    last_l_len: usize,
    last_l: &str,
) -> Option<EvalState> {
    if last_l == "ய்" {
        return None;
    }
    let fused_i = fast_compose_uyirmei_nfc(last_l, "இ")?;
    let new_left = if fast_is_thanikkuril_otru_nfc(&es.s.left) {
        let mut s = String::with_capacity(es.s.left.len() + fused_i.len());
        s.push_str(&es.s.left);
        s.push_str(fused_i);
        s
    } else {
        replace_last_unit_str(&es.s.left, last_l_len, fused_i)
    };
    es.push_step::<TRACE>(
        206,
        "nannool_206_minority_i_before_ya",
        3,
        AlterationKind::Thonral,
        |l, r| format!("{l} + {r}"),
        |_, r| format!("{new_left}{r}"),
    );
    es.s.left = new_left;
    es.s.optional_variant = true;
    es.s.poetic = false;
    es.s.priority_rank = 50;
    Some(es)
}

fn emit_209_iyalbu<const TRACE: bool>(
    mut es: EvalState,
    req_ctx: Option<String>,
    rank: u32,
) -> EvalState {
    es.push_step::<TRACE>(
        209,
        "nannool_209_nna_na_iyalbu",
        3,
        AlterationKind::Iyalbu,
        |l, r| format!("{l} + {r}"),
        |l, r| format!("{l}{r}"),
    );
    if req_ctx.is_some() {
        es.s.required_context = req_ctx;
    }
    es.s.priority_rank = es.s.priority_rank.min(rank);
    es
}

fn apply_magaram<const TRACE: bool>(
    mut es: EvalState,
    context: &PunarchiContext,
    last_l_len: usize,
    is_vowel: bool,
    right_mei: Option<&'static str>,
    right_is_vallinam: bool,
    track: &mut RelationTrack,
) -> SmallStates {
    let rel =
        if es.s.flags.is_panputhogai_stem && context.relation == GrammaticalRelation::Unspecified {
            GrammaticalRelation::Alvazhi
        } else {
            context.effective_relation()
        };
    let is_compound_alvazhi = matches!(
        context.subtype,
        Some(ContextSubtype::Panputhogai | ContextSubtype::Uvamaithogai)
    );
    let ends_akara_m = es.s.left.len() > last_l_len
        && fast_last_unit_nfc(&es.s.left[..es.s.left.len() - last_l_len])
            .and_then(fast_unit_vowel_nfc)
            == Some("அ");

    let make_elision_chain =
        |mut s: EvalState, req_ctx: Option<String>, rank: u32, track: &mut RelationTrack| {
            let new_left = drop_last_unit_str(&s.s.left, last_l_len);
            s.push_step::<TRACE>(
                219,
                "nannool_219_magara_elision",
                3,
                AlterationKind::Keduthal,
                |l, r| format!("{l} + {r}"),
                |_, r| format!("{new_left} + {r}"),
            );
            s.s.left = new_left;
            s.s.flags.is_derived_final = true;
            if req_ctx.is_some() {
                s.s.required_context = req_ctx;
            }
            s.s.priority_rank = s.s.priority_rank.min(rank);
            // After deleting `ம்`, apply vowel-final rules (162 before V, 165 before stops).
            if is_vowel || right_is_vallinam {
                uyireeru::apply_stage_3c_vowel_final_eval::<TRACE>(s, context, track)
            } else {
                SmallStates::One(s)
            }
        };

    let make_nasal_assim = |mut s: EvalState, nasal: &str, req_ctx: Option<String>, rank: u32| {
        let new_left = replace_last_unit_str(&s.s.left, last_l_len, nasal);
        s.push_step::<TRACE>(
            219,
            "nannool_219_magara_nasal_assimilation",
            3,
            AlterationKind::Thirithal,
            |l, r| format!("{l} + {r}"),
            |_, r| format!("{new_left} + {r}"),
        );
        s.s.left = new_left;
        if req_ctx.is_some() {
            s.s.required_context = req_ctx;
        }
        s.s.priority_rank = s.s.priority_rank.min(rank);
        s
    };

    let make_220_iyalbu = |mut s: EvalState, req_ctx: Option<String>, rank: u32| {
        if !is_vowel && s.meta.count == 0 {
            s.push_step::<TRACE>(
                220,
                "nannool_220_magara_alvazhi_iyalbu",
                3,
                AlterationKind::Iyalbu,
                |l, r| format!("{l} + {r}"),
                |l, r| format!("{l}{r}"),
            );
        } else if is_vowel {
            s.push_step::<TRACE>(
                220,
                "nannool_220_magara_alvazhi_iyalbu",
                3,
                AlterationKind::Iyalbu,
                |l, r| format!("{l} + {r}"),
                |l, r| format!("{l} + {r}"),
            );
        }
        if req_ctx.is_some() {
            s.s.required_context = req_ctx;
        }
        s.s.priority_rank = s.s.priority_rank.min(rank);
        s
    };

    // Sutra 221: `நும், தம், எம், நம்` + `ஞ`/`ந` -> `ஞ்`/`ந்` (before `ம` stays natural).
    if tables::in_closed_class("num_tham_em_nam_stems", &es.s.left) {
        if let Some(rm) = right_mei {
            if matches!(rm, "ஞ்" | "ந்") {
                let new_left = replace_last_unit_str(&es.s.left, last_l_len, rm);
                es.push_step::<TRACE>(
                    221,
                    "nannool_221_num_tham_em_nam",
                    3,
                    AlterationKind::Thirithal,
                    |l, r| format!("{l} + {r}"),
                    |_, r| format!("{new_left} + {r}"),
                );
                es.s.left = new_left;
                return SmallStates::One(es);
            }
            if rm == "ம்" {
                return SmallStates::One(es);
            }
        }
    }

    // Case 1: Before Vallinam `{க, ச, த, ப}`.
    if let Some(rm) = right_mei {
        if matches!(rm, "க்" | "ச்" | "த்" | "ப்") {
            let thanikkuril_m =
                fast_is_thanikkuril_otru_nfc(&es.s.left) || es.s.flags.is_short_chariyai_m;
            if thanikkuril_m {
                // `நம் + கை -> நங்கை`, `நம் + பண்பு -> நம்பண்பு`.
                if let Some(nasal) = homorganic_nasal(rm) {
                    if rm != "ப்" {
                        return SmallStates::One(make_nasal_assim(es, nasal, None, 25));
                    }
                }
                return SmallStates::One(es);
            }

            track.needs_vetrumai = true;
            return match rel {
                GrammaticalRelation::Vetrumai => {
                    let mut out = match make_elision_chain(es.clone(), None, 35, track) {
                        SmallStates::One(a) => vec![a],
                        SmallStates::Two(a, b) => vec![a, b],
                        SmallStates::Many(v) => v,
                    };
                    // Sutra 220 (`வேற்றுமை மப்போய் வலிமெலி உறழ்வும்`): optional homorganic nasal (`குளங்கரை`, `நிலங்கடந்தான்`).
                    // Skip for Case2 (`255`) where `255` already handles nasal forms like `மரங்குறைத்தான்`.
                    if matches!(rm, "க்" | "ச்" | "த்")
                        && context.subtype != Some(ContextSubtype::Case2)
                    {
                        if let Some(nasal) = homorganic_nasal(rm) {
                            let new_left = replace_last_unit_str(&es.s.left, last_l_len, nasal);
                            es.push_step::<TRACE>(
                                220,
                                "nannool_220_magara_vetrumai_nasal",
                                3,
                                AlterationKind::Thirithal,
                                |l, r| format!("{l} + {r}"),
                                |_, r| format!("{new_left} + {r}"),
                            );
                            es.s.left = new_left;
                            es.s.optional_variant = true;
                            es.s.priority_rank = 50;
                            out.push(es);
                        }
                    }
                    SmallStates::Many(out)
                }
                GrammaticalRelation::Alvazhi if is_compound_alvazhi => {
                    make_elision_chain(es, None, 35, track)
                }
                GrammaticalRelation::Alvazhi => {
                    if rm == "ப்" {
                        SmallStates::One(es)
                    } else if let Some(nasal) = homorganic_nasal(rm) {
                        SmallStates::One(make_nasal_assim(es, nasal, None, 35))
                    } else {
                        SmallStates::One(es)
                    }
                }
                GrammaticalRelation::Unspecified => {
                    let first_branch = if rm == "ப்" {
                        Some(es.clone())
                    } else {
                        homorganic_nasal(rm)
                            .map(|nasal| make_nasal_assim(es.clone(), nasal, None, 35))
                    };
                    let elided = make_elision_chain(es, Some("vetrumai".to_owned()), 50, track);
                    match (first_branch, elided) {
                        (None, other) => other,
                        (Some(a), SmallStates::One(b)) => SmallStates::Two(a, b),
                        (Some(a), SmallStates::Two(b, c)) => SmallStates::Many(vec![a, b, c]),
                        (Some(a), SmallStates::Many(mut v)) => {
                            v.insert(0, a);
                            SmallStates::Many(v)
                        }
                    }
                }
            };
        }

        // Case 2: Before Mellinam (`ஞ, ந, ம`): Sutra 219 deletes `ம்` in both Alvazhi and Vetrumai.
        if matches!(rm, "ஞ்" | "ந்" | "ம்") {
            return make_elision_chain(es, None, 35, track);
        }
    }

    // Case 3: Before Vowel or Idaiyinam (`ய, ர, ல, வ, ழ, ள`).
    // Sutra 219 `ம்`-elision applies only to multisyllabic `-அம்` stems (`மரம்`), never `ஈம்`/`உரும்`/`ராம்`/`கம்` or short Chariyai `ம்`.
    if is_vowel
        && (!ends_akara_m
            || fast_is_thanikkuril_otru_nfc(&es.s.left)
            || es.s.flags.is_short_chariyai_m)
    {
        return SmallStates::One(es);
    }
    if !is_vowel && (!ends_akara_m || fast_is_thanikkuril_otru_nfc(&es.s.left)) {
        track.needs_vetrumai = true;
    }
    match rel {
        GrammaticalRelation::Vetrumai => {
            if ends_akara_m && !fast_is_thanikkuril_otru_nfc(&es.s.left) {
                make_elision_chain(es, None, 35, track)
            } else {
                SmallStates::One(es)
            }
        }
        GrammaticalRelation::Alvazhi if is_compound_alvazhi => {
            if ends_akara_m && !fast_is_thanikkuril_otru_nfc(&es.s.left) {
                make_elision_chain(es, None, 35, track)
            } else {
                SmallStates::One(es)
            }
        }
        GrammaticalRelation::Alvazhi => SmallStates::One(make_220_iyalbu(es, None, 30)),
        GrammaticalRelation::Unspecified => {
            if !ends_akara_m || fast_is_thanikkuril_otru_nfc(&es.s.left) {
                return SmallStates::One(make_220_iyalbu(es, None, 30));
            }
            let elided = if is_vowel {
                make_elision_chain(es.clone(), Some("vetrumai".to_owned()), 45, track)
            } else {
                make_elision_chain(es.clone(), None, 35, track)
            };
            let iyalbu = make_220_iyalbu(es, Some("alvazhi".to_owned()), 50);
            match elided {
                SmallStates::One(a) => SmallStates::Two(a, iyalbu),
                SmallStates::Two(a, b) => SmallStates::Many(vec![a, b, iyalbu]),
                SmallStates::Many(mut v) => {
                    v.push(iyalbu);
                    SmallStates::Many(v)
                }
            }
        }
    }
}

fn apply_ya_ra_zha<const TRACE: bool>(
    mut es: EvalState,
    context: &PunarchiContext,
    last_l_len: usize,
    last_l: &str,
    first_r_is_uyir: bool,
    first_r_mei: Option<&'static str>,
    first_r_is_vallinam: bool,
) -> SmallStates {
    if first_r_is_uyir {
        return SmallStates::One(es);
    }
    let Some(rm) = first_r_mei else {
        return SmallStates::One(es);
    };

    // Sutra 158: `குறில் + ய்` before `{ஞ, ந, ம}` doubles the nasal (`மெய் + ஞான்றது -> மெய்ஞ்ஞான்றது`).
    if last_l == "ய்" && fast_is_thanikkuril_otru_nfc(&es.s.left) && matches!(rm, "ஞ்" | "ந்" | "ம்")
    {
        let mut new_left = String::with_capacity(es.s.left.len() + rm.len());
        new_left.push_str(&es.s.left);
        new_left.push_str(rm);
        es.push_step::<TRACE>(
            158,
            "nannool_158_kuril_y_ai_no_tu_nasal_double",
            3,
            AlterationKind::Thonral,
            |l, r| format!("{l} + {r}"),
            |_, r| format!("{new_left} + {r}"),
        );
        es.s.left = new_left;
        return SmallStates::One(es);
    }

    // Sutra 224 (`மேல்`): non-Thanikkuril `ய்` deletes before `ய` (`காய் + யாது -> காயாது`).
    if last_l == "ய்" && !fast_is_thanikkuril_otru_nfc(&es.s.left) && rm == "ய்" {
        let new_left = drop_last_unit_str(&es.s.left, last_l_len);
        es.push_step::<TRACE>(
            224,
            "nannool_224_ya_elision_before_ya",
            3,
            AlterationKind::Keduthal,
            |l, r| format!("{l} + {r}"),
            |_, r| format!("{new_left} + {r}"),
        );
        es.s.left = new_left;
        return SmallStates::One(es);
    }

    if first_r_is_vallinam {
        // Direction `கிழக்கு -> கீழ்` (Sutra 186): primary doubled (`கீழ்க்கடல்`, `கீழ்த்திசை`), optional natural (`கீழ்கரை`).
        if es.s.left == "கீழ்" && es.s.flags.is_direction_keezh {
            let mut es_dbl = es.clone();
            let mut new_left = String::with_capacity("கீழ்".len() + rm.len());
            new_left.push_str("கீழ்");
            new_left.push_str(rm);
            es_dbl.push_step::<TRACE>(
                224,
                "nannool_224_ya_ra_zha_valimigal",
                3,
                AlterationKind::Thonral,
                |_, r| format!("கீழ் + {r}"),
                |_, r| format!("{new_left} + {r}"),
            );
            es_dbl.s.left = new_left;
            es_dbl.s.optional_variant = false;
            es_dbl.s.priority_rank = 25;

            es.s.optional_variant = true;
            es.s.priority_rank = 45;
            return SmallStates::Two(es_dbl, es);
        }
        // Sutra 226: lexical `கீழ்` ("below") + stop -> primary natural (`கீழ்குலம்`), optional doubled (`கீழ்க்குலம்`).
        if es.s.left == "கீழ்" {
            let mut es_nat = es.clone();
            es_nat.push_step::<TRACE>(
                226,
                "nannool_226_keezh_vikalpam",
                3,
                AlterationKind::Iyalbu,
                |_, r| format!("கீழ் + {r}"),
                |_, r| format!("கீழ்{r}"),
            );
            es_nat.s.priority_rank = 25;

            let mut new_left = String::with_capacity("கீழ்".len() + rm.len());
            new_left.push_str("கீழ்");
            new_left.push_str(rm);
            es.push_step::<TRACE>(
                226,
                "nannool_226_keezh_vikalpam",
                3,
                AlterationKind::Thonral,
                |_, r| format!("கீழ் + {r}"),
                |_, r| format!("{new_left} + {r}"),
            );
            es.s.left = new_left;
            es.s.optional_variant = true;
            es.s.priority_rank = 45;
            return SmallStates::Two(es_nat, es);
        }

        let make_double = |mut s: EvalState, req_ctx: Option<String>, rank: u32| {
            let mut new_left = String::with_capacity(s.s.left.len() + rm.len());
            new_left.push_str(&s.s.left);
            new_left.push_str(rm);
            s.push_step::<TRACE>(
                224,
                "nannool_224_ya_ra_zha_valimigal",
                3,
                AlterationKind::Thonral,
                |l, r| format!("{l} + {r}"),
                |_, r| format!("{new_left} + {r}"),
            );
            s.s.left = new_left;
            if req_ctx.is_some() {
                s.s.required_context = req_ctx;
            }
            s.s.priority_rank = s.s.priority_rank.min(rank);
            s
        };
        let make_iyalbu = |mut s: EvalState, rank: u32| {
            if s.meta.count == 0 {
                s.push_step::<TRACE>(
                    224,
                    "nannool_224_ya_ra_zha_iyalbu",
                    3,
                    AlterationKind::Iyalbu,
                    |l, r| format!("{l} + {r}"),
                    |l, r| format!("{l}{r}"),
                );
            }
            s.s.priority_rank = s.s.priority_rank.min(rank);
            s
        };

        if es.s.flags.block_165 && !es.s.flags.force_165 {
            return SmallStates::One(make_iyalbu(es, 40));
        }

        let alvazhi_doubles = matches!(
            context.subtype,
            Some(ContextSubtype::Panputhogai | ContextSubtype::Uvamaithogai)
        ) || (last_l == "ய்"
            && context.subtype == Some(ContextSubtype::Vinaiyecham));

        // Attested stems also take the homorganic nasal where they double (`வேய்ங்குழல்`, `பாழ்ங்கிணறு`).
        let relation = context.effective_relation();
        let nasal_context = if tables::in_closed_class("ya_ra_zha_nasal_224_vetrumai", &es.s.left) {
            (relation != GrammaticalRelation::Alvazhi).then_some("vetrumai")
        } else if tables::in_closed_class("ya_ra_zha_nasal_224_panputhogai", &es.s.left) {
            (relation == GrammaticalRelation::Unspecified
                || context.subtype == Some(ContextSubtype::Panputhogai))
            .then_some("panputhogai")
        } else {
            None
        };
        if let Some((label, nasal)) = nasal_context.zip(homorganic_nasal(rm)) {
            let mut alternant = es.clone();
            let mut new_left = String::with_capacity(es.s.left.len() + nasal.len());
            new_left.push_str(&es.s.left);
            new_left.push_str(nasal);
            alternant.push_step::<TRACE>(
                224,
                "nannool_224_ya_ra_zha_nasal",
                3,
                AlterationKind::Thonral,
                |l, r| format!("{l} + {r}"),
                |_, r| format!("{new_left} + {r}"),
            );
            alternant.s.left = new_left;
            alternant.s.optional_variant = true;
            alternant.s.priority_rank = 55;
            if relation != GrammaticalRelation::Unspecified {
                return SmallStates::Two(make_double(es, None, 35), alternant);
            }
            alternant.s.required_context = Some(label.to_owned());
            return SmallStates::Many(vec![
                make_iyalbu(es.clone(), 40),
                make_double(es, Some("vetrumai".to_owned()), 50),
                alternant,
            ]);
        }

        return match relation {
            GrammaticalRelation::Vetrumai => SmallStates::One(make_double(es, None, 35)),
            GrammaticalRelation::Alvazhi if alvazhi_doubles => {
                SmallStates::One(make_double(es, None, 35))
            }
            GrammaticalRelation::Alvazhi => SmallStates::One(make_iyalbu(es, 40)),
            GrammaticalRelation::Unspecified => SmallStates::Two(
                make_iyalbu(es.clone(), 40),
                make_double(es, Some("vetrumai".to_owned()), 50),
            ),
        };
    }

    SmallStates::One(es)
}

fn apply_la_lla<const TRACE: bool>(
    mut es: EvalState,
    context: &PunarchiContext,
    last_l_len: usize,
    last_l: &str,
    first_r_is_uyir: bool,
    first_r_mei: Option<&'static str>,
    track: &mut RelationTrack,
) -> SmallStates {
    if first_r_is_uyir {
        return SmallStates::One(es);
    }

    let thanikkuril = fast_is_thanikkuril_otru_nfc(&es.s.left);
    let stop_repl = if last_l == "ல்" {
        "ற்"
    } else {
        "ட்"
    };
    let nasal_repl = if last_l == "ல்" {
        "ன்"
    } else {
        "ண்"
    };
    let rel =
        if es.s.flags.is_panputhogai_stem && context.relation == GrammaticalRelation::Unspecified {
            GrammaticalRelation::Alvazhi
        } else {
            context.effective_relation()
        };

    // Case 1: 237-mutated `ந` -> non-Thanikkuril deletes (229), Thanikkuril becomes nasal `ன்`/`ண்` (227).
    if matches!(es.s.flags.triggered_237, Some((_, 'ந'))) {
        if !thanikkuril && !es.s.flags.block_229 {
            return SmallStates::One(emit_229_elision::<TRACE>(es, last_l_len, None, 20));
        }
        return SmallStates::One(emit_227_nasal::<TRACE>(es, last_l_len, nasal_repl, 35));
    }

    // Case 2: 237-mutated `த` -> NEVER emit `*ல்த`/`*ள்த` (Sutra 117).
    if matches!(es.s.flags.triggered_237, Some((_, 'த'))) {
        if es.s.flags.block_229 {
            return SmallStates::One(emit_227_stop::<TRACE>(
                es, last_l_len, stop_repl, None, false, 35,
            ));
        }
        if !thanikkuril {
            return match rel {
                GrammaticalRelation::Vetrumai => SmallStates::One(emit_227_stop::<TRACE>(
                    es, last_l_len, stop_repl, None, false, 35,
                )),
                GrammaticalRelation::Alvazhi => {
                    SmallStates::One(emit_229_elision::<TRACE>(es, last_l_len, None, 20))
                }
                GrammaticalRelation::Unspecified => SmallStates::Two(
                    emit_229_elision::<TRACE>(es.clone(), last_l_len, None, 20),
                    emit_227_stop::<TRACE>(
                        es,
                        last_l_len,
                        stop_repl,
                        Some("vetrumai".to_owned()),
                        false,
                        50,
                    ),
                ),
            };
        }

        // Thanikkuril `ல்/ள் + த`: Vetrumai -> 227; Alvazhi/Unspecified -> 227 + optional 228 (`ஃற/ஃட`).
        if rel == GrammaticalRelation::Vetrumai {
            return SmallStates::One(emit_227_stop::<TRACE>(
                es, last_l_len, stop_repl, None, false, 35,
            ));
        }
        // Canonical grammatical term `அல் + திணை -> அஃறிணை` uses Sutra 228 directly.
        if es.s.left == "அல்" && es.s.right == "றிணை" {
            return SmallStates::One(emit_228_aytham::<TRACE>(es, last_l_len, false, 25));
        }
        return SmallStates::Two(
            emit_227_stop::<TRACE>(es.clone(), last_l_len, stop_repl, None, false, 30),
            emit_228_aytham::<TRACE>(es, last_l_len, true, 45),
        );
    }

    let Some(rm) = first_r_mei else {
        return SmallStates::One(es);
    };

    // Case 3: `{க, ச, ப}` stops.
    if matches!(rm, "க்" | "ச்" | "ப்") {
        // Sutra 230: Derived `ல்`/`ள்`-final verbal nouns (`ஆடல் + கடிது -> ஆடல்கடிது`) stay natural before `{க, ச, ப}` in Alvazhi.
        if rel == GrammaticalRelation::Alvazhi
            && context.lexical_class == Some(LexicalClass::VerbalNounDerived)
        {
            es.push_step::<TRACE>(
                230,
                "nannool_230_derived_verbal_noun_iyalbu",
                3,
                AlterationKind::Iyalbu,
                |l, r| format!("{l} + {r}"),
                |l, r| format!("{l}{r}"),
            );
            return SmallStates::One(es);
        }
        // Sutra 232: `நெல், செல், கொல், சொல்` in Alvazhi obligatorily mutate `ல் -> ற்` (`நெற்கடிது`).
        if tables::in_closed_class("nel_sel_kol_sol_stems", &es.s.left) {
            track.needs_alvazhi = true;
            if rel == GrammaticalRelation::Alvazhi {
                let new_left = replace_last_unit_str(&es.s.left, last_l_len, "ற்");
                es.push_step::<TRACE>(
                    232,
                    "nannool_232_nel_sel_kol_sol",
                    3,
                    AlterationKind::Thirithal,
                    |l, r| format!("{l} + {r}"),
                    |_, r| format!("{new_left} + {r}"),
                );
                es.s.left = new_left;
                return SmallStates::One(es);
            }
        }

        let fixed_alvazhi_mut = es.s.flags.is_panputhogai_stem
            || matches!(
                context.subtype,
                Some(
                    ContextSubtype::Panputhogai
                        | ContextSubtype::Uvamaithogai
                        | ContextSubtype::Vinaiyecham
                )
            );
        let fixed_alvazhi_nat = matches!(
            context.subtype,
            Some(
                ContextSubtype::Ezhuvai
                    | ContextSubtype::Ummaithogai
                    | ContextSubtype::Vili
                    | ContextSubtype::VinaiMutru
                    | ContextSubtype::Vinaithogai
            )
        );

        return match rel {
            GrammaticalRelation::Vetrumai => SmallStates::One(emit_227_stop::<TRACE>(
                es, last_l_len, stop_repl, None, false, 35,
            )),
            GrammaticalRelation::Alvazhi if fixed_alvazhi_mut => {
                SmallStates::One(emit_227_stop::<TRACE>(
                    es, last_l_len, stop_repl, None, false, 35,
                ))
            }
            GrammaticalRelation::Alvazhi if fixed_alvazhi_nat => {
                SmallStates::One(emit_227_iyalbu::<TRACE>(es, 40))
            }
            GrammaticalRelation::Alvazhi | GrammaticalRelation::Unspecified => SmallStates::Two(
                emit_227_iyalbu::<TRACE>(es.clone(), 40),
                emit_227_stop::<TRACE>(es, last_l_len, stop_repl, None, true, 45),
            ),
        };
    }

    // Case 4: Mellinam (`ஞ, ம`) -> mandatory `ல் -> ன்`, `ள் -> ண்` (227).
    if matches!(rm, "ஞ்" | "ம்") {
        return SmallStates::One(emit_227_nasal::<TRACE>(es, last_l_len, nasal_repl, 35));
    }

    // Case 5: Idaiyinam -> natural (227); before `ய`, also emit contested minority Sutra 206 (`வேளியாவன்`).
    if rm == "ய்" {
        let primary = emit_227_iyalbu::<TRACE>(es.clone(), 45);
        if let Some(alt_206) = make_206_minority_i::<TRACE>(es, last_l_len, last_l) {
            return SmallStates::Two(primary, alt_206);
        }
        return SmallStates::One(primary);
    }
    SmallStates::One(emit_227_iyalbu::<TRACE>(es, 45))
}

fn emit_227_stop<const TRACE: bool>(
    mut es: EvalState,
    last_l_len: usize,
    stop_repl: &str,
    req_ctx: Option<String>,
    optional: bool,
    rank: u32,
) -> EvalState {
    let new_left = replace_last_unit_str(&es.s.left, last_l_len, stop_repl);
    es.push_step::<TRACE>(
        227,
        "nannool_227_la_lla_stop_mutation",
        3,
        AlterationKind::Thirithal,
        |l, r| format!("{l} + {r}"),
        |_, r| format!("{new_left} + {r}"),
    );
    es.s.left = new_left;
    if req_ctx.is_some() {
        es.s.required_context = req_ctx;
    }
    if optional {
        es.s.optional_variant = true;
    }
    es.s.priority_rank = es.s.priority_rank.min(rank);
    es
}

fn emit_227_nasal<const TRACE: bool>(
    mut es: EvalState,
    last_l_len: usize,
    nasal_repl: &str,
    rank: u32,
) -> EvalState {
    let new_left = replace_last_unit_str(&es.s.left, last_l_len, nasal_repl);
    es.push_step::<TRACE>(
        227,
        "nannool_227_la_lla_nasal_mutation",
        3,
        AlterationKind::Thirithal,
        |l, r| format!("{l} + {r}"),
        |_, r| format!("{new_left} + {r}"),
    );
    es.s.left = new_left;
    es.s.priority_rank = es.s.priority_rank.min(rank);
    es
}

fn emit_227_iyalbu<const TRACE: bool>(mut es: EvalState, rank: u32) -> EvalState {
    if es.meta.count == 0 {
        es.push_step::<TRACE>(
            227,
            "nannool_227_la_lla_iyalbu",
            3,
            AlterationKind::Iyalbu,
            |l, r| format!("{l} + {r}"),
            |l, r| format!("{l}{r}"),
        );
    }
    es.s.priority_rank = es.s.priority_rank.min(rank);
    es
}

fn emit_228_aytham<const TRACE: bool>(
    mut es: EvalState,
    last_l_len: usize,
    optional: bool,
    rank: u32,
) -> EvalState {
    let new_left = replace_last_unit_str(&es.s.left, last_l_len, "ஃ");
    es.push_step::<TRACE>(
        228,
        "nannool_228_la_lla_aytham",
        3,
        AlterationKind::Thirithal,
        |l, r| format!("{l} + {r}"),
        |_, r| format!("{new_left} + {r}"),
    );
    es.s.left = new_left;
    if optional {
        es.s.optional_variant = true;
    }
    es.s.priority_rank = es.s.priority_rank.min(rank);
    es
}

fn emit_229_elision<const TRACE: bool>(
    mut es: EvalState,
    last_l_len: usize,
    req_ctx: Option<String>,
    rank: u32,
) -> EvalState {
    let new_left = drop_last_unit_str(&es.s.left, last_l_len);
    es.push_step::<TRACE>(
        229,
        "nannool_229_la_lla_elision",
        3,
        AlterationKind::Keduthal,
        |l, r| format!("{l} + {r}"),
        |_, r| format!("{new_left} + {r}"),
    );
    es.s.left = new_left;
    if req_ctx.is_some() {
        es.s.required_context = req_ctx;
    }
    es.s.priority_rank = es.s.priority_rank.min(rank);
    es
}

/// Sutra 235: `அவ், இவ், உவ்` in Alvazhi (+ Vallinam -> `ஃ`, + Mellinam -> nasal, + Idaiyinam -> natural).
fn apply_vagaram<const TRACE: bool>(
    mut es: EvalState,
    context: &PunarchiContext,
    last_l_len: usize,
    first_r_is_uyir: bool,
    first_r_mei: Option<&'static str>,
    first_r_is_vallinam: bool,
    track: &mut RelationTrack,
) -> SmallStates {
    if first_r_is_uyir {
        return SmallStates::One(es);
    }
    if !matches!(es.s.left.as_str(), "அவ்" | "இவ்" | "உவ்") {
        return SmallStates::One(es);
    }
    track.needs_vetrumai = true;
    if context.effective_relation() == GrammaticalRelation::Vetrumai {
        return SmallStates::One(es);
    }

    let Some(rm) = first_r_mei else {
        return SmallStates::One(es);
    };
    if first_r_is_vallinam {
        let new_left = replace_last_unit_str(&es.s.left, last_l_len, "ஃ");
        es.push_step::<TRACE>(
            235,
            "nannool_235_suttu_v_alvazhi",
            3,
            AlterationKind::Thirithal,
            |l, r| format!("{l} + {r}"),
            |_, r| format!("{new_left} + {r}"),
        );
        es.s.left = new_left;
        return SmallStates::One(es);
    }
    if matches!(rm, "ஞ்" | "ந்" | "ம்") {
        let new_left = replace_last_unit_str(&es.s.left, last_l_len, rm);
        es.push_step::<TRACE>(
            235,
            "nannool_235_suttu_v_alvazhi",
            3,
            AlterationKind::Thirithal,
            |l, r| format!("{l} + {r}"),
            |_, r| format!("{new_left} + {r}"),
        );
        es.s.left = new_left;
        return SmallStates::One(es);
    }
    es.push_step::<TRACE>(
        235,
        "nannool_235_suttu_v_alvazhi",
        3,
        AlterationKind::Iyalbu,
        |l, r| format!("{l} + {r}"),
        |l, r| format!("{l}{r}"),
    );
    SmallStates::One(es)
}
