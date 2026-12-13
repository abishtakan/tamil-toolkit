//! Immutable tables compiled from the canonical morphology TOML sources.

use crate::{VerbClassInfo, VerbSubClass};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleValue {
    Text(&'static str),
    Integer(i64),
    Flag(bool),
    List(&'static [Self]),
    Table(&'static [(&'static str, Self)]),
}

/// One declarative rule or lexically specified paradigm entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleRow(&'static [(&'static str, RuleValue)]);

impl RuleRow {
    pub fn field(self, key: &str) -> Option<RuleValue> {
        self.0
            .binary_search_by_key(&key, |(name, _)| *name)
            .ok()
            .map(|index| self.0[index].1)
    }

    pub fn text(self, key: &str) -> Option<&'static str> {
        match self.field(key)? {
            RuleValue::Text(value) => Some(value),
            _ => None,
        }
    }

    pub fn number(self, key: &str) -> Option<u8> {
        match self.field(key)? {
            RuleValue::Integer(value) => u8::try_from(value).ok(),
            _ => None,
        }
    }

    pub fn flag(self, key: &str) -> Option<bool> {
        match self.field(key)? {
            RuleValue::Flag(value) => Some(value),
            _ => None,
        }
    }

    pub fn texts(self, key: &str) -> impl Iterator<Item = &'static str> {
        let items = match self.field(key) {
            Some(RuleValue::List(items)) => items,
            _ => &[],
        };
        items.iter().filter_map(|item| match item {
            RuleValue::Text(value) => Some(*value),
            _ => None,
        })
    }

    pub fn verb_class(self) -> Option<VerbClassInfo> {
        Some(VerbClassInfo {
            graul_class: self.number("graul_class")?,
            sub_class: self.text("sub_class").and_then(|value| value.parse().ok()),
            madras_class: self.number("madras_class"),
            irregular: self.flag("irregular").unwrap_or(false),
        })
    }
}

include!(concat!(env!("OUT_DIR"), "/morph_tables.rs"));

fn by_lemma(rows: &'static [RuleRow], lemma: &str) -> impl Iterator<Item = RuleRow> {
    let start = rows.partition_point(|row| row.text("lemma") < Some(lemma));
    let end = start + rows[start..].partition_point(|row| row.text("lemma") == Some(lemma));
    rows[start..end].iter().copied()
}

/// All curated paradigms for one exact NFC lemma.
pub fn curated_verbs(lemma: &str) -> impl Iterator<Item = RuleRow> {
    by_lemma(CORE_VERB, lemma)
}

/// All recorded defective paradigm cells for one exact NFC lemma.
pub fn defective_verbs(lemma: &str) -> impl Iterator<Item = RuleRow> {
    by_lemma(DEFECTIVE_VERB, lemma)
}

pub fn pronoun(lemma: &str) -> Option<RuleRow> {
    by_lemma(PRONOUN, lemma).next()
}

pub fn protected_root(lemma: &str) -> Option<RuleRow> {
    by_lemma(PROTECTED_ROOT, lemma).next()
}

pub fn clitic(id: &str) -> Option<RuleRow> {
    CLITIC
        .iter()
        .copied()
        .find(|row| row.text("id") == Some(id))
}

/// Whether an outer clitic explicitly licenses the supplied inner clitic.
pub fn clitic_allows_inner(outer_id: &str, inner_id: &str) -> bool {
    clitic(outer_id).is_some_and(|row| row.texts("allowed_inner_clitics").any(|id| id == inner_id))
}

pub fn class_from_madras(madras_class: u8) -> Option<VerbClassInfo> {
    VERB_CLASS_PARADIGM
        .iter()
        .find(|row| row.number("madras_class") == Some(madras_class))?
        .verb_class()
}

pub fn class_from_subclass(subclass: VerbSubClass) -> Option<VerbClassInfo> {
    VERB_CLASS_PARADIGM
        .iter()
        .filter_map(|row| row.verb_class())
        .find(|class| class.sub_class == Some(subclass))
}
