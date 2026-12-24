//! Chapter 1 (*Uyireerrup Punariyal*, Sutras 151-203) Stage 1C and Stage 3C vowel-final rules.

use crate::context::{
    AlterationKind, ContextSubtype, DerivationStep, GrammaticalRelation, LexicalClass,
    PunarchiContext,
};
use crate::fast_tamil::{
    fast_classify_ugaram_nfc, fast_compose_uyirmei_nfc, fast_first_unit_nfc,
    fast_is_independent_uyir_nfc, fast_last_unit_nfc, fast_split_uyirmei_nfc, fast_unit_mei_nfc,
    fast_unit_vowel_nfc, FastLetters,
};
use crate::phonology::{homorganic_nasal, is_vallinam_initial_unit, UgaramClass};
use crate::pipeline::{BoundaryState, EvalState, RelationTrack, SmallStates};
use crate::tables;

/// Fast borrowed check whether Stage 3A can fire on a plain `(first, second)` boundary (`is_chariyai_attu == false`).
#[inline]
pub(crate) fn stage_3a_might_apply(first: &str, second: &str, context: &PunarchiContext) -> bool {
    matches!(
        (first, second),
        ("விண்", "அத்து") | ("செல்", "உழி") | ("சார்", "உழி")
    ) || (second == "ஙனம்" && matches!(first, "யா" | "ஆ" | "ஈ" | "ஊ"))
        || (context.poetic
            && first == "ஆ"
            && context.lexical_class == Some(LexicalClass::Demonstrative))
        || tables::in_closed_class("deictic_interrogative_clitics", first)
}

/// Stage 3A Overrides (`252` `அத்தின் அகரம்`, `163` demonstratives/interrogatives + `106` `ஙனம்` + `R163.4` non-udambadumei `வ்`).
///
/// Runs strictly BEFORE Stage 3B/3C (`162`, `158`), returning `Some(Vec<BoundaryState>)` when an override fires.
pub fn apply_stage_3a(
    state: BoundaryState,
    context: &PunarchiContext,
) -> Option<Vec<BoundaryState>> {
    apply_stage_3a_inner(state, context).ok()
}

#[allow(clippy::result_large_err)]
pub(crate) fn apply_stage_3a_inner(
    state: BoundaryState,
    context: &PunarchiContext,
) -> Result<Vec<BoundaryState>, BoundaryState> {
    let l = state.left.as_str();
    let r = state.right.as_str();

    // 1. Sutra 252 (`அத்தின் அகரம்`): `அ`-final + `அத்து` (`is_chariyai_attu`) -> drop initial `அ` of `அத்து` BEFORE `162`!
    if state.flags.is_chariyai_attu && r == "அத்து" {
        let last_l = fast_last_unit_nfc(l).unwrap_or("");
        if fast_unit_vowel_nfc(last_l) == Some("அ") {
            let mut s = state;
            let before = format!("{} + அத்து", s.left);
            s.right = "த்து".to_owned();
            let after = format!("{}{}", s.left, s.right);
            s.steps.push(DerivationStep {
                sutra: 252,
                rule_id: "nannool_252_attin_akaram".to_owned(),
                stage: 3,
                transform: AlterationKind::Keduthal,
                before,
                after,
            });
            return Ok(vec![s]);
        }
    }

    // 2. R163.4 (`நெறி`): Non-udambadumei `வ்` insertion (`விண்+அத்து->விண்வத்து`, `செல்+உழி->செல்வுழி`, `சார்+உழி->சார்வுழி`).
    if matches!((l, r), ("விண்", "அத்து") | ("செல்", "உழி") | ("சார்", "உழி"))
    {
        let mut s = state;
        let new_left = format!("{}வ்", s.left);
        let before = format!("{} + {}", s.left, s.right);
        let after = format!("{new_left} + {}", s.right);
        s.steps.push(DerivationStep {
            sutra: 163,
            rule_id: "nannool_163_non_udambadumei_v".to_owned(),
            stage: 3,
            transform: AlterationKind::Thonral,
            before,
            after,
        });
        s.left = new_left;
        s.flags.suppress_205 = true;
        return Ok(vec![s]);
    }

    // 3. Sutra 106 & R163.4: `யா/ஆ/ஈ/ஊ + ஙனம் -> யாங்ஙனம் / ஆங்ஙனம் / ...`.
    if r == "ஙனம்" && matches!(l, "யா" | "ஆ" | "ஈ" | "ஊ") {
        let mut s = state;
        let new_left = format!("{}ங்", s.left);
        let before = format!("{} + {}", s.left, s.right);
        let after = format!("{new_left} + {}", s.right);
        s.steps.push(DerivationStep {
            sutra: 163,
            rule_id: "nannool_163_deictic_geminate".to_owned(),
            stage: 3,
            transform: AlterationKind::Thonral,
            before,
            after,
        });
        s.left = new_left;
        return Ok(vec![s]);
    }

    // 4. Sutra 163.3 (poetic): lengthened demonstrative `ஆ` + vowel -> prose `வ்` (162) + poetic `ய்` (`ஆ + இடை -> ஆயிடை`).
    let r_first = fast_first_unit_nfc(r).unwrap_or("");
    if context.poetic
        && l == "ஆ"
        && context.lexical_class == Some(LexicalClass::Demonstrative)
        && fast_is_independent_uyir_nfc(r_first)
    {
        let primary =
            insert_udambadumei_boundary(state.clone(), "வ்", "nannool_162_udambadumei_v", false, 25);
        let mut s = state;
        let new_left = "ஆய்".to_owned();
        let before = format!("{} + {}", s.left, s.right);
        let after = format!("{new_left} + {}", s.right);
        s.steps.push(DerivationStep {
            sutra: 163,
            rule_id: "nannool_163_poetic_aa_y".to_owned(),
            stage: 3,
            transform: AlterationKind::Thonral,
            before,
            after,
        });
        s.left = new_left;
        s.optional_variant = true;
        s.poetic = true;
        s.priority_rank = 55;
        return Ok(vec![primary, s]);
    }

    // 5. Sutra 163 (`அ, இ, உ, எ` demonstratives/interrogatives) + Sutra 106 (`ஙனம்`):
    //    - Before Vowel or `ய` -> insert `வ்` (then Stage 3D `205` doubles `வ்` before Vowel -> `அவ்வணி`, `இவ்வணி`).
    //    - Before `ஙனம்` -> Sutra 106 (`அங்ஙனம்`, `இங்ஙனம்`, `உங்ஙனம்`, `எங்ஙனம்`).
    //    - Before any other consonant (`க, ச, த, ப, ஞ, ந, ம, வ`) -> geminate that initial consonant (`அக்குதிரை`, `எஞ்ஞாலம்`).
    if tables::in_closed_class("deictic_interrogative_clitics", l) {
        if fast_is_independent_uyir_nfc(r_first) || fast_unit_mei_nfc(r_first) == Some("ய்") {
            let mut s = state;
            let new_left = format!("{}வ்", s.left);
            let before = format!("{} + {}", s.left, s.right);
            let after = format!("{new_left} + {}", s.right);
            s.steps.push(DerivationStep {
                sutra: 163,
                rule_id: "nannool_163_deictic_v".to_owned(),
                stage: 3,
                transform: AlterationKind::Thonral,
                before,
                after,
            });
            s.left = new_left;
            return Ok(vec![s]);
        }
        if let Some(rm) = fast_unit_mei_nfc(r_first) {
            let mut s = state;
            let new_left = format!("{}{rm}", s.left);
            let before = format!("{} + {}", s.left, s.right);
            let after = format!("{new_left} + {}", s.right);
            let (sutra, rule_id) = if s.right == "ஙனம்" {
                (106, "nannool_106_mozhi_muthal_nga_bound")
            } else {
                (163, "nannool_163_deictic_geminate")
            };
            s.steps.push(DerivationStep {
                sutra,
                rule_id: rule_id.to_owned(),
                stage: 3,
                transform: AlterationKind::Thonral,
                before,
                after,
            });
            s.left = new_left;
            return Ok(vec![s]);
        }
    }

    Err(state)
}

/// Attested Sutra 183 *Vetrumai* non-doubling pair exceptions (`நாடுகிழவோன்`, `காடகம்`, `மிடறணியல்`).
#[inline]
pub(crate) fn is_sutra_183_vetrumai_exception(first: &str, second: &str) -> bool {
    tables::is_attested_pair("sutra_183_vetrumai_non_doublers", first, second)
}

/// Attested Sutra 183 *Alvazhi* doubling pairs (`காட்டரண்`, `களிற்றுயானை`, etc.).
#[inline]
pub(crate) fn is_sutra_183_alvazhi_doubler(first: &str, second: &str) -> bool {
    tables::is_attested_pair("sutra_183_alvazhi_doublers", first, second)
}

/// Third-case marker closing a longer word (`சாத்தனொடு`, `அவனோடு`), Sutra 179.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Case3Marker {
    /// `-ஒடு`, the form Sutra 179 cites.
    Short,
    /// `-ஓடு`, which is also a noun (`மண்டையோடு`).
    Long,
}

fn third_case_marker(word: &str, context: &PunarchiContext) -> Option<Case3Marker> {
    let declared_noun = matches!(
        context.lexical_class,
        Some(
            LexicalClass::RationalNoun
                | LexicalClass::NonRationalNoun
                | LexicalClass::CommonNoun
                | LexicalClass::TreeName
        )
    );
    // `UyirThodar` needs three units, which leaves out the nouns `ஓடு`, `கோடு`, `தோடு`.
    if declared_noun || fast_classify_ugaram_nfc(word) != UgaramClass::UyirThodar {
        return None;
    }
    if word.ends_with("\u{0BCA}டு") {
        Some(Case3Marker::Short)
    } else if word.ends_with("\u{0BCB}டு") {
        Some(Case3Marker::Long)
    } else {
        None
    }
}

/// Stage 1C (Sutra 183): Pre-elision `டு/று -> ட்டு/ற்று` doubling on Nedil/Uyir-thodar Kurriyalugaram.
///
/// Must execute before Stage 3 (`164` elision and `165` Valimigal) and unlocks `force_165 = true` per Sutra 182.
pub fn apply_stage_1c(state: BoundaryState, context: &PunarchiContext) -> Vec<BoundaryState> {
    if context.subtype == Some(ContextSubtype::Case2)
        && crate::urupu::is_sutra_255_pair(&state.left, &state.right)
    {
        return vec![state];
    }
    if !(state.left.ends_with("டு") || state.left.ends_with("று")) {
        return vec![state];
    }
    let doubled_tail = if state.left.ends_with("டு") {
        "ட்டு"
    } else {
        "ற்று"
    };
    let tail_len = if state.left.ends_with("டு") {
        "டு".len()
    } else {
        "று".len()
    };
    let ugaram = fast_classify_ugaram_nfc(&state.left);
    if !matches!(ugaram, UgaramClass::NedilThodar | UgaramClass::UyirThodar) {
        return vec![state];
    }

    let rel = context.effective_relation();
    let is_vetrumai_exc = is_sutra_183_vetrumai_exception(&state.left, &state.right);
    let is_alvazhi_doubler = is_sutra_183_alvazhi_doubler(&state.left, &state.right);

    let make_doubled =
        |mut s: BoundaryState, req_ctx: Option<String>, rank: u32| -> BoundaryState {
            let prefix = &s.left[..s.left.len() - tail_len];
            let new_left = format!("{prefix}{doubled_tail}");
            let before = format!("{} + {}", s.left, s.right);
            let after = format!("{new_left} + {}", s.right);
            s.steps.push(DerivationStep {
                sutra: 183,
                rule_id: "nannool_183_du_ru_gemination".to_owned(),
                stage: 1,
                transform: AlterationKind::Thonral,
                before,
                after,
            });
            s.left = new_left;
            s.flags.is_derived_final = true;
            s.flags.force_165 = true;
            if req_ctx.is_some() {
                s.required_context = req_ctx;
            }
            s.priority_rank = s.priority_rank.min(rank);
            s
        };

    // Sutra 179 keeps the third-case marker natural; only a noun in `-ஓடு` can double.
    if !tables::is_overt_case_suffix(&state.right) {
        match third_case_marker(&state.left, context) {
            Some(Case3Marker::Long)
                if rel != GrammaticalRelation::Alvazhi
                    && context.subtype != Some(ContextSubtype::Case3) =>
            {
                let noun_reading = make_doubled(state.clone(), Some("common_noun".to_owned()), 50);
                return vec![state, noun_reading];
            }
            Some(_) => return vec![state],
            None => {}
        }
    }

    match rel {
        GrammaticalRelation::Vetrumai => {
            if is_vetrumai_exc {
                vec![state]
            } else {
                vec![make_doubled(state, None, 20)]
            }
        }
        GrammaticalRelation::Alvazhi => {
            if is_alvazhi_doubler {
                vec![make_doubled(state, None, 20)]
            } else {
                vec![state]
            }
        }
        GrammaticalRelation::Unspecified => {
            if is_alvazhi_doubler {
                vec![make_doubled(state, None, 20)]
            } else if is_vetrumai_exc {
                vec![state]
            } else {
                let vetrumai_branch = make_doubled(state.clone(), Some("vetrumai".to_owned()), 50);
                vec![state, vetrumai_branch]
            }
        }
    }
}

/// Stage 3C core vowel-final morphophonemics (`93`, `158`, `162`, `164`, `165`, `181`, `182`).
pub fn apply_stage_3c_vowel_final(
    state: BoundaryState,
    context: &PunarchiContext,
) -> Vec<BoundaryState> {
    let mut track = RelationTrack::default();
    apply_stage_3c_vowel_final_eval::<true>(EvalState::from_boundary(state), context, &mut track)
        .into_boundary_vec()
}

pub(crate) fn apply_stage_3c_vowel_final_eval<const TRACE: bool>(
    mut es: EvalState,
    context: &PunarchiContext,
    track: &mut RelationTrack,
) -> SmallStates {
    let Some(last_l) = fast_last_unit_nfc(&es.s.left) else {
        return SmallStates::One(es);
    };
    let last_l_len = last_l.len();
    let is_single_unit = last_l_len == es.s.left.len();
    let Some(final_vowel) = fast_unit_vowel_nfc(last_l) else {
        return SmallStates::One(es);
    };
    let last_l_split = fast_split_uyirmei_nfc(last_l);

    let Some(first_r) = fast_first_unit_nfc(&es.s.right) else {
        return SmallStates::One(es);
    };
    let first_r_is_uyir = fast_is_independent_uyir_nfc(first_r);
    let right_mei_opt = fast_unit_mei_nfc(first_r);
    let first_r_is_vallinam = is_vallinam_initial_unit(first_r);

    let ugaram = if final_vowel == "உ" {
        fast_classify_ugaram_nfc(&es.s.left)
    } else {
        UgaramClass::NonU
    };

    // Case A: Vowel-final + Vowel-initial (`164` Kurriyalugaram > `162` Udambadumei; Mutriyalugaram `162` > opt `164.3`).
    if first_r_is_uyir {
        return apply_vowel_plus_vowel::<TRACE>(es, last_l_len, last_l_split, final_vowel, ugaram);
    }

    let Some(right_mei) = right_mei_opt else {
        return SmallStates::One(es);
    };

    // Case B: Kurriyalugaram + `ய`-initial -> Sutra 93/164 Kurriyaligaram (`உ -> இ`).
    if right_mei == "ய்" && ugaram.is_kurriyalugaram() {
        if let Some((mei, _)) = last_l_split {
            if let Some(mutated) = fast_compose_uyirmei_nfc(mei, "இ") {
                let prefix_len = es.s.left.len() - last_l_len;
                let mut new_left = String::with_capacity(prefix_len + mutated.len());
                new_left.push_str(&es.s.left[..prefix_len]);
                new_left.push_str(mutated);
                es.push_step::<TRACE>(
                    93,
                    "nannool_093_kurriyaligaram",
                    3,
                    AlterationKind::Thirithal,
                    |l, r| format!("{l} + {r}"),
                    |_, r| format!("{new_left} + {r}"),
                );
                es.s.left = new_left;
                return SmallStates::One(es);
            }
        }
    }

    // Mutriyalugaram optional `உ -> இ` before `ய` (Sutra 164.3, e.g. `கதவு + யாது -> கதவியாது`).
    if right_mei == "ய்"
        && ugaram == UgaramClass::Mutriyalugaram
        && tables::in_closed_class("mutriyalugaram_elision_stems", &es.s.left)
    {
        let primary = apply_158_iyalbu::<TRACE>(es.clone());
        if let Some((mei, _)) = last_l_split {
            if let Some(mutated) = fast_compose_uyirmei_nfc(mei, "இ") {
                let prefix_len = es.s.left.len() - last_l_len;
                let mut new_left = String::with_capacity(prefix_len + mutated.len());
                new_left.push_str(&es.s.left[..prefix_len]);
                new_left.push_str(mutated);
                es.push_step::<TRACE>(
                    164,
                    "nannool_164_mutriyalugaram_y_igaram",
                    3,
                    AlterationKind::Thirithal,
                    |l, r| format!("{l} + {r}"),
                    |_, r| format!("{new_left} + {r}"),
                );
                es.s.left = new_left;
                es.s.optional_variant = true;
                es.s.priority_rank = 60;
                return SmallStates::Two(primary, es);
            }
        }
        return SmallStates::One(primary);
    }

    // Case C: Sutra 158 — Nasals (`ஞ, ந, ம`) and Approximants (`ய, வ`).
    if matches!(right_mei, "ஞ்" | "ந்" | "ம்" | "ய்" | "வ்") {
        let is_single_ai = is_single_unit && final_vowel == "ஐ";
        let is_no_or_tu = matches!(es.s.left.as_str(), "நொ" | "து");
        let doubles_nasal = (is_single_ai || is_no_or_tu) && matches!(right_mei, "ஞ்" | "ந்" | "ம்");
        let doubles_approx = is_no_or_tu && matches!(right_mei, "ய்" | "வ்");

        if doubles_nasal || doubles_approx {
            let mut new_left = String::with_capacity(es.s.left.len() + right_mei.len());
            new_left.push_str(&es.s.left);
            new_left.push_str(right_mei);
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

        // Default Sutra 158 natural join when no earlier Stage 1-3 rule altered the boundary.
        return SmallStates::One(apply_158_iyalbu::<TRACE>(es));
    }

    // Case D: Vallinam initial (`க, ச, த, ப`) -> Sutras 165, 181, 182.
    if first_r_is_vallinam {
        return apply_vowel_plus_vallinam::<TRACE>(es, context, right_mei, ugaram, track);
    }

    SmallStates::One(es)
}

fn apply_158_iyalbu<const TRACE: bool>(mut es: EvalState) -> EvalState {
    if es.meta.count == 0 || es.meta.last_sutra == 172 {
        es.push_step::<TRACE>(
            158,
            "nannool_158_nasal_approximant_iyalbu",
            3,
            AlterationKind::Iyalbu,
            |l, r| format!("{l} + {r}"),
            |l, r| format!("{l}{r}"),
        );
    }
    es
}

fn apply_vowel_plus_vowel<const TRACE: bool>(
    mut es: EvalState,
    last_l_len: usize,
    last_l_split: Option<(&'static str, &'static str)>,
    final_vowel: &str,
    ugaram: UgaramClass,
) -> SmallStates {
    // Sutra 164.1: Kurriyalugaram + Vowel -> elide `உ` (`மெய் விட்டோடும்`).
    if ugaram.is_kurriyalugaram() {
        if let Some((mei, _)) = last_l_split {
            let prefix_len = es.s.left.len() - last_l_len;
            let mut new_left = String::with_capacity(prefix_len + mei.len());
            new_left.push_str(&es.s.left[..prefix_len]);
            new_left.push_str(mei);
            es.push_step::<TRACE>(
                164,
                "nannool_164_kurriyalugaram_elision",
                3,
                AlterationKind::Keduthal,
                |l, r| format!("{l} + {r}"),
                |_, r| format!("{new_left} + {r}"),
            );
            es.s.left = new_left;
            return SmallStates::One(es);
        }
    }

    // Sutra 162: Udambadumei (`இ, ஈ, ஐ -> ய்`; `ஏ -> ய் | வ்`; others -> `வ்`).
    match final_vowel {
        "இ" | "ஈ" | "ஐ" => SmallStates::One(insert_udambadumei::<TRACE>(
            es,
            "ய்",
            "nannool_162_udambadumei_y",
            false,
            40,
        )),
        "ஏ" => {
            let b1 = insert_udambadumei::<TRACE>(
                es.clone(),
                "ய்",
                "nannool_162_udambadumei_y",
                false,
                40,
            );
            let b2 = insert_udambadumei::<TRACE>(es, "வ்", "nannool_162_udambadumei_v", true, 45);
            SmallStates::Two(b1, b2)
        }
        _ => {
            // Sutra 164.3: Attested Mutriyalugaram stems (`கதவு`, `அது`, `இது`, ...) optionally elide `உ`.
            if ugaram == UgaramClass::Mutriyalugaram
                && tables::in_closed_class("mutriyalugaram_elision_stems", &es.s.left)
            {
                let primary = insert_udambadumei::<TRACE>(
                    es.clone(),
                    "வ்",
                    "nannool_162_udambadumei_v",
                    false,
                    40,
                );
                if let Some((mei, _)) = last_l_split {
                    let prefix_len = es.s.left.len() - last_l_len;
                    let mut new_left = String::with_capacity(prefix_len + mei.len());
                    new_left.push_str(&es.s.left[..prefix_len]);
                    new_left.push_str(mei);
                    es.push_step::<TRACE>(
                        164,
                        "nannool_164_mutriyalugaram_elision",
                        3,
                        AlterationKind::Keduthal,
                        |l, r| format!("{l} + {r}"),
                        |_, r| format!("{new_left} + {r}"),
                    );
                    es.s.left = new_left;
                    es.s.flags.suppress_205 = true;
                    es.s.optional_variant = true;
                    es.s.priority_rank = 60;
                    return SmallStates::Two(primary, es);
                }
                return SmallStates::One(primary);
            }
            SmallStates::One(insert_udambadumei::<TRACE>(
                es,
                "வ்",
                "nannool_162_udambadumei_v",
                false,
                40,
            ))
        }
    }
}

fn insert_udambadumei_boundary(
    mut s: BoundaryState,
    glide: &str,
    rule_id: &str,
    optional: bool,
    rank: u32,
) -> BoundaryState {
    let new_left = format!("{}{glide}", s.left);
    let before = format!("{} + {}", s.left, s.right);
    let after = format!("{new_left} + {}", s.right);
    s.steps.push(DerivationStep {
        sutra: 162,
        rule_id: rule_id.to_owned(),
        stage: 3,
        transform: AlterationKind::Thonral,
        before,
        after,
    });
    s.left = new_left;
    if optional {
        s.optional_variant = true;
    }
    s.priority_rank = s.priority_rank.min(rank);
    s
}

fn insert_udambadumei<const TRACE: bool>(
    mut es: EvalState,
    glide: &str,
    rule_id: &str,
    optional: bool,
    rank: u32,
) -> EvalState {
    if TRACE {
        let mut new_left = String::with_capacity(es.s.left.len() + glide.len());
        new_left.push_str(&es.s.left);
        new_left.push_str(glide);
        es.push_step::<TRACE>(
            162,
            rule_id,
            3,
            AlterationKind::Thonral,
            |l, r| format!("{l} + {r}"),
            |_, r| format!("{new_left} + {r}"),
        );
        es.s.left = new_left;
    } else {
        es.meta.record(162);
        es.s.left.push_str(glide);
    }
    if optional {
        es.s.optional_variant = true;
    }
    es.s.priority_rank = es.s.priority_rank.min(rank);
    es
}

fn apply_vowel_plus_vallinam<const TRACE: bool>(
    mut es: EvalState,
    context: &PunarchiContext,
    right_mei: &str,
    ugaram: UgaramClass,
    track: &mut RelationTrack,
) -> SmallStates {
    // Sutra 165.2: `நொ` and `து` obligatorily double `க, ச, த, ப`.
    if matches!(es.s.left.as_str(), "நொ" | "து") {
        let mut new_left = String::with_capacity(es.s.left.len() + right_mei.len());
        new_left.push_str(&es.s.left);
        new_left.push_str(right_mei);
        es.push_step::<TRACE>(
            165,
            "nannool_165_no_tu_valimigal",
            3,
            AlterationKind::Thonral,
            |l, r| format!("{l} + {r}"),
            |_, r| format!("{new_left} + {r}"),
        );
        es.s.left = new_left;
        return SmallStates::One(es);
    }

    if es.s.flags.block_165 && !es.s.flags.force_165 {
        return SmallStates::One(es);
    }

    let rel = context.effective_relation();
    let left_last_u = fast_last_unit_nfc(&es.s.left).unwrap_or("");
    let left_vowel = fast_unit_vowel_nfc(left_last_u);

    // Sutra 159: Vowel-final RationalNoun / CommonNoun blocks 165 doubling unless `force_165` (`கு` per 242.2).
    if !es.s.flags.force_165
        && matches!(
            context.lexical_class,
            Some(LexicalClass::RationalNoun | LexicalClass::CommonNoun)
        )
    {
        if tables::is_overt_case_suffix(&es.s.right) {
            return SmallStates::One(es);
        }
        return SmallStates::One(emit_kurriyal_iyalbu::<TRACE>(
            es,
            159,
            "nannool_159_uyartinai_poduppeyar_iyalbu",
            None,
            25,
        ));
    }

    // Sutra 160: Final interrogative clitics `ஆ, ஏ, ஓ` stay natural before Vallinam.
    if !es.s.flags.force_165
        && context.lexical_class == Some(LexicalClass::Interrogative)
        && matches!(left_vowel, Some("ஆ" | "ஏ" | "ஓ"))
    {
        return SmallStates::One(emit_kurriyal_iyalbu::<TRACE>(
            es,
            160,
            "nannool_160_interrogative_clitic_iyalbu",
            None,
            25,
        ));
    }

    // Sutra 161: Second-person finite verbs stay natural before Vallinam.
    if !es.s.flags.force_165 && context.subtype == Some(ContextSubtype::SecondPersonVerb) {
        return SmallStates::One(emit_kurriyal_iyalbu::<TRACE>(
            es,
            161,
            "nannool_161_second_person_verb_iyalbu",
            None,
            25,
        ));
    }

    // Sutra 166: Attested vowel-final tree names (`மா`, `விளா`, ...) insert homorganic nasal in Vetrumai (`மாங்காய்`).
    if rel == GrammaticalRelation::Vetrumai
        && context.lexical_class == Some(LexicalClass::TreeName)
        && tables::in_closed_class("tree_names_166", &es.s.left)
    {
        if let Some(nasal) = homorganic_nasal(right_mei) {
            let mut new_left = String::with_capacity(es.s.left.len() + nasal.len());
            new_left.push_str(&es.s.left);
            new_left.push_str(nasal);
            es.push_step::<TRACE>(
                166,
                "nannool_166_tree_name_nasal",
                3,
                AlterationKind::Thonral,
                |l, r| format!("{l} + {r}"),
                |_, r| format!("{new_left} + {r}"),
            );
            es.s.left = new_left;
            return SmallStates::One(es);
        }
    }

    // Sutra 167: Blocks Vallinam doubling after `அ`-finals in 6 Alvazhi contexts
    // (non-rational plural verbs, அன்ன/அத்தனை/இத்தனை/எத்தனை, உம்மைத்தொகை, வியங்கோள், செய்யிய வினையெச்சம், அம்ம இடைச்சொல்).
    if !es.s.flags.force_165
        && ((left_vowel == Some("அ")
            && matches!(es.s.left.as_str(), "அன்ன" | "இன்ன" | "என்ன" | "அம்ம"))
            || matches!(es.s.left.as_str(), "அத்தனை" | "இத்தனை" | "எத்தனை"))
    {
        track.needs_alvazhi = true;
    }
    let is_seyyiya_vinaiyecham =
        context.subtype == Some(ContextSubtype::Vinaiyecham) && es.s.left.ends_with('ய') && {
            let mut prev = None;
            let mut prev2 = None;
            for u in FastLetters::new(&es.s.left) {
                prev2 = prev;
                prev = Some(u);
            }
            prev2.and_then(fast_unit_vowel_nfc) == Some("இ")
        };
    if !es.s.flags.force_165
        && rel == GrammaticalRelation::Alvazhi
        && ((left_vowel == Some("அ")
            && (matches!(
                context.subtype,
                Some(
                    ContextSubtype::Viyankol
                        | ContextSubtype::Ummaithogai
                        | ContextSubtype::VinaiMutru
                        | ContextSubtype::KurippuVinaiMutru
                        | ContextSubtype::Peyarecham
                        | ContextSubtype::Ezhuvai
                        | ContextSubtype::Vili
                        | ContextSubtype::Vinaithogai
                )
            ) || is_seyyiya_vinaiyecham
                || matches!(
                    context.lexical_class,
                    Some(LexicalClass::NonRationalNoun | LexicalClass::CliticParticle)
                )
                || matches!(es.s.left.as_str(), "அன்ன" | "இன்ன" | "என்ன" | "அம்ம")))
            || matches!(es.s.left.as_str(), "அத்தனை" | "இத்தனை" | "எத்தனை"))
    {
        return SmallStates::One(emit_kurriyal_iyalbu::<TRACE>(
            es,
            167,
            "nannool_167_akara_alvazhi_iyalbu",
            None,
            25,
        ));
    }

    // Sutra 171: Blocks Vallinam doubling after `ஆ`-finals in Alvazhi (negative plural verb, vili, peyarecham, imperative/viyankol, ummaithogai).
    if !es.s.flags.force_165
        && rel == GrammaticalRelation::Alvazhi
        && left_vowel == Some("ஆ")
        && (context.lexical_class == Some(LexicalClass::NegativePluralVerb)
            || matches!(
                context.subtype,
                Some(
                    ContextSubtype::Vili
                        | ContextSubtype::Peyarecham
                        | ContextSubtype::Imperative
                        | ContextSubtype::Viyankol
                        | ContextSubtype::Ummaithogai
                        | ContextSubtype::VinaiMutru
                        | ContextSubtype::KurippuVinaiMutru
                        | ContextSubtype::Ezhuvai
                        | ContextSubtype::Vinaithogai
                )
            ))
    {
        return SmallStates::One(emit_kurriyal_iyalbu::<TRACE>(
            es,
            171,
            "nannool_171_aakara_alvazhi_iyalbu",
            None,
            25,
        ));
    }

    // Sutra 176: Non-rational `இ`/`ஐ`-final nouns in Alvazhi block 165 (except panputhogai/uvamaithogai).
    if !es.s.flags.force_165
        && rel == GrammaticalRelation::Alvazhi
        && matches!(left_vowel, Some("இ" | "ஐ"))
        && context.lexical_class == Some(LexicalClass::NonRationalNoun)
        && !matches!(
            context.subtype,
            Some(ContextSubtype::Panputhogai | ContextSubtype::Uvamaithogai)
        )
    {
        return SmallStates::One(emit_kurriyal_iyalbu::<TRACE>(
            es,
            176,
            "nannool_176_ikara_aikara_alvazhi_iyalbu",
            None,
            25,
        ));
    }

    // Sutra 179: `அது/இது/உது`, `ஏழு`, Case-3 `-ஒடு`/`-ஓடு`, and Mutriyalugaram `vinaithogai` stay natural.
    // (In Vetrumai Stage 2 has already replaced `அது/இது/உது` with `அதன்/இதன்/உதன்`.)
    if !es.s.flags.force_165
        && (third_case_marker(&es.s.left, context).is_some()
            || (ugaram == UgaramClass::Mutriyalugaram
                && (context.subtype == Some(ContextSubtype::Vinaithogai)
                    || context.lexical_class == Some(LexicalClass::Demonstrative)
                    || matches!(es.s.left.as_str(), "அது" | "இது" | "உது" | "ஏழு"))))
    {
        // The rule's one exception: `உது காண்` or `உதுக் காண்`.
        let doubled = (es.s.left == "உது" && es.s.right == "காண்").then(|| {
            let mut alt = apply_165_valimigal_eval::<TRACE>(es.clone(), "க்");
            alt.s.optional_variant = true;
            alt.s.priority_rank = 40;
            alt
        });
        let natural =
            emit_kurriyal_iyalbu::<TRACE>(es, 179, "nannool_179_mutriyalugaram_iyalbu", None, 25);
        return match doubled {
            Some(alt) => SmallStates::Two(natural, alt),
            None => SmallStates::One(natural),
        };
    }

    // Sutra 176 & Valimigaa Alvazhi subtypes: finite verbs, participles, subject/vocative/coordinated compounds stay natural.
    if !es.s.flags.force_165
        && rel == GrammaticalRelation::Alvazhi
        && matches!(
            context.subtype,
            Some(
                ContextSubtype::Ezhuvai
                    | ContextSubtype::Vili
                    | ContextSubtype::Peyarecham
                    | ContextSubtype::VinaiMutru
                    | ContextSubtype::KurippuVinaiMutru
                    | ContextSubtype::Ummaithogai
                    | ContextSubtype::Vinaithogai
            )
        )
    {
        let (sutra, rid) = if matches!(left_vowel, Some("இ" | "ஐ")) {
            (176, "nannool_176_ikara_aikara_alvazhi_iyalbu")
        } else {
            (153, "nannool_153_iyalbu_passthrough")
        };
        return SmallStates::One(emit_kurriyal_iyalbu::<TRACE>(es, sutra, rid, None, 25));
    }

    // Sutra 255: Case-2 Vetrumaithogai (`உண்மை + கண்டான்`) stays natural without Sutra 165 doubling
    // on underived vowel stems when no overt `ஐ` is present (allowing `219`-elided `மர -> மரக்குறைத்தான்`).
    if !es.s.flags.force_165
        && !es.s.flags.is_derived_final
        && context.subtype == Some(ContextSubtype::Case2)
        && !tables::is_overt_case_suffix(&es.s.right)
    {
        return SmallStates::One(emit_kurriyal_iyalbu::<TRACE>(
            es,
            255,
            "nannool_255_case2_thogai_equivalence",
            None,
            25,
        ));
    }

    // Sutra 181: Locative particles (`அங்கு, இங்கு, உங்கு, எங்கு, யாண்டு`) double Vallinam (`அங்குக்கொண்டான்`).
    if context.lexical_class == Some(LexicalClass::LocativeParticle) {
        let mut new_left = String::with_capacity(es.s.left.len() + right_mei.len());
        new_left.push_str(&es.s.left);
        new_left.push_str(right_mei);
        es.push_step::<TRACE>(
            181,
            "nannool_181_locative_particle_valimigal",
            3,
            AlterationKind::Thonral,
            |l, r| format!("{l} + {r}"),
            |_, r| format!("{new_left} + {r}"),
        );
        es.s.left = new_left;
        return SmallStates::One(es);
    }

    // Sutra 181: Temporal particles (`அன்று, இன்று, என்று, பண்டு, முந்து`) stay natural outside Vetrumai.
    if !es.s.flags.force_165
        && rel != GrammaticalRelation::Vetrumai
        && context.lexical_class == Some(LexicalClass::TemporalParticle)
        && tables::in_closed_class("temporal_particles_181", &es.s.left)
    {
        return SmallStates::One(emit_kurriyal_iyalbu::<TRACE>(
            es,
            181,
            "nannool_181_kurriyalugaram_alvazhi_iyalbu",
            None,
            25,
        ));
    }

    // Sutra 201: `ஏ`/`ஓ` clitic particles in first word block 165 doubling (`அவனே + கொண்டான் -> அவனேகொண்டான்`).
    if !es.s.flags.force_165
        && context.lexical_class == Some(LexicalClass::CliticParticle)
        && matches!(left_vowel, Some("ஏ" | "ஓ"))
    {
        return SmallStates::One(emit_kurriyal_iyalbu::<TRACE>(
            es,
            201,
            "nannool_201_ee_oo_clitic_iyalbu",
            None,
            25,
        ));
    }

    // Sutra 178: `பீ, நீ, மீ` in Alvazhi block 165 (`மீ` also allows optional doubling/nasal).
    if matches!(es.s.left.as_str(), "பீ" | "நீ" | "மீ") {
        track.needs_alvazhi = true;
    }
    if matches!(es.s.left.as_str(), "பீ" | "நீ" | "மீ") && rel == GrammaticalRelation::Alvazhi
    {
        let mut es_nat = es.clone();
        es_nat.push_step::<TRACE>(
            178,
            "nannool_178_pee_nee_mee",
            3,
            AlterationKind::Iyalbu,
            |l, r| format!("{l} + {r}"),
            |l, r| format!("{l}{r}"),
        );
        if es.s.left == "மீ" {
            let mut es_dbl = apply_165_valimigal_eval::<TRACE>(es.clone(), right_mei);
            es_dbl.s.optional_variant = true;
            es_dbl.s.priority_rank = 45;
            if let Some(nasal) = homorganic_nasal(right_mei) {
                let mut new_left = String::with_capacity(es.s.left.len() + nasal.len());
                new_left.push_str(&es.s.left);
                new_left.push_str(nasal);
                es.push_step::<TRACE>(
                    178,
                    "nannool_178_pee_nee_mee",
                    3,
                    AlterationKind::Thonral,
                    |l, r| format!("{l} + {r}"),
                    |_, r| format!("{new_left} + {r}"),
                );
                es.s.left = new_left;
                es.s.optional_variant = true;
                es.s.priority_rank = 50;
                return SmallStates::Many(vec![es_nat, es_dbl, es]);
            }
            return SmallStates::Two(es_nat, es_dbl);
        }
        return SmallStates::One(es_nat);
    }

    // Sutra 175: Taste `புளி` (`TastePuli`) -> primary `165` (`புளிக்கறி`) + optional nasal (`புளிங்கறி`).
    if es.s.left == "புளி" && context.lexical_class == Some(LexicalClass::TastePuli) {
        let primary = apply_165_valimigal_eval::<TRACE>(es.clone(), right_mei);
        if let Some(nasal) = homorganic_nasal(right_mei) {
            let mut new_left = String::with_capacity("புளி".len() + nasal.len());
            new_left.push_str("புளி");
            new_left.push_str(nasal);
            es.push_step::<TRACE>(
                175,
                "nannool_175_suvai_puli",
                3,
                AlterationKind::Thonral,
                |l, r| format!("{l} + {r}"),
                |_, r| format!("{new_left} + {r}"),
            );
            es.s.left = new_left;
            es.s.optional_variant = true;
            es.s.priority_rank = 50;
            return SmallStates::Two(primary, es);
        }
        return SmallStates::One(primary);
    }

    // Sutra 200: `பூ` + Vallinam -> primary Sutra 200 homorganic nasal (`பூங்கொடி`, `பூஞ்சோலை`), optional Sutra 165 (`பூக்கொடி`).
    if es.s.left == "பூ" && !es.s.flags.force_165 {
        if let Some(nasal) = homorganic_nasal(right_mei) {
            let mut primary = es.clone();
            let mut new_left = String::with_capacity("பூ".len() + nasal.len());
            new_left.push_str("பூ");
            new_left.push_str(nasal);
            primary.push_step::<TRACE>(
                200,
                "nannool_200_poo_nasal",
                3,
                AlterationKind::Thonral,
                |l, r| format!("{l} + {r}"),
                |_, r| format!("{new_left} + {r}"),
            );
            primary.s.left = new_left;
            primary.s.optional_variant = false;
            primary.s.priority_rank = 25;

            let mut alt = apply_165_valimigal_eval::<TRACE>(es, right_mei);
            alt.s.optional_variant = true;
            alt.s.priority_rank = 45;
            return SmallStates::Two(primary, alt);
        }
        let mut alt = apply_165_valimigal_eval::<TRACE>(es, right_mei);
        alt.s.optional_variant = true;
        alt.s.priority_rank = 45;
        return SmallStates::One(alt);
    }

    // Sutras 181 & 182: Kurriyalugaram non-doubling classes (unless `force_165` was set by Sutra 183).
    if ugaram.is_kurriyalugaram() && !es.s.flags.force_165 {
        let blocked_alvazhi = ugaram != UgaramClass::Vanthodar;
        let blocked_vetrumai = matches!(
            ugaram,
            UgaramClass::Idaithodar
                | UgaramClass::AythathThodar
                | UgaramClass::NedilThodar
                | UgaramClass::UyirThodar
        );

        match rel {
            GrammaticalRelation::Alvazhi if blocked_alvazhi => {
                return SmallStates::One(emit_kurriyal_iyalbu::<TRACE>(
                    es,
                    181,
                    "nannool_181_kurriyalugaram_alvazhi_iyalbu",
                    None,
                    25,
                ));
            }
            GrammaticalRelation::Vetrumai if blocked_vetrumai => {
                return SmallStates::One(emit_kurriyal_iyalbu::<TRACE>(
                    es,
                    182,
                    "nannool_182_kurriyalugaram_vetrumai_iyalbu",
                    None,
                    25,
                ));
            }
            GrammaticalRelation::Unspecified => {
                if blocked_alvazhi && blocked_vetrumai {
                    track.needs_vetrumai = true;
                    return SmallStates::One(emit_kurriyal_iyalbu::<TRACE>(
                        es,
                        181,
                        "nannool_181_kurriyalugaram_alvazhi_iyalbu",
                        None,
                        25,
                    ));
                }
                if blocked_alvazhi && !blocked_vetrumai {
                    // Menthodar: Alvazhi natural (181), Vetrumai doubles (165).
                    let alvazhi = emit_kurriyal_iyalbu::<TRACE>(
                        es.clone(),
                        181,
                        "nannool_181_kurriyalugaram_alvazhi_iyalbu",
                        None,
                        25,
                    );
                    let mut vetrumai = apply_165_valimigal_eval::<TRACE>(es, right_mei);
                    vetrumai.s.required_context = Some("vetrumai".to_owned());
                    vetrumai.s.priority_rank = 50;
                    return SmallStates::Two(alvazhi, vetrumai);
                }
            }
            _ => {}
        }
    }

    // Default Sutra 165 *Valimigal*.
    SmallStates::One(apply_165_valimigal_eval::<TRACE>(es, right_mei))
}

fn emit_kurriyal_iyalbu<const TRACE: bool>(
    mut es: EvalState,
    sutra: u16,
    rule_id: &str,
    req_ctx: Option<String>,
    rank: u32,
) -> EvalState {
    if es.meta.count == 0 {
        es.push_step::<TRACE>(
            sutra,
            rule_id,
            3,
            AlterationKind::Iyalbu,
            |l, r| format!("{l} + {r}"),
            |l, r| format!("{l}{r}"),
        );
    }
    if req_ctx.is_some() {
        es.s.required_context = req_ctx;
    }
    es.s.priority_rank = es.s.priority_rank.min(rank);
    es
}

pub fn apply_165_valimigal(s: BoundaryState, right_mei: &str) -> BoundaryState {
    apply_165_valimigal_eval::<true>(EvalState::from_boundary(s), right_mei).s
}

pub(crate) fn apply_165_valimigal_eval<const TRACE: bool>(
    mut es: EvalState,
    right_mei: &str,
) -> EvalState {
    if TRACE {
        let mut new_left = String::with_capacity(es.s.left.len() + right_mei.len());
        new_left.push_str(&es.s.left);
        new_left.push_str(right_mei);
        es.push_step::<TRACE>(
            165,
            "nannool_165_valimigal",
            3,
            AlterationKind::Thonral,
            |l, r| format!("{l} + {r}"),
            |_, r| format!("{new_left} + {r}"),
        );
        es.s.left = new_left;
    } else {
        es.meta.record(165);
        es.s.left.push_str(right_mei);
    }
    es
}
