<div align="center">

# tamil-morph

**Literary Senthamizh Tamil stemmer/lemmatizer, 8-case Vetrumai nominal analyzer, 6-part Pagu-padham verbal analyzer (Graul 7-class / Madras 12-class), lexicon-validated compound splitter, and optional forward inflection generator.**

[![crates.io version](https://img.shields.io/crates/v/tamil-morph?style=flat-square)](https://crates.io/crates/tamil-morph)
[![crates.io downloads](https://img.shields.io/crates/d/tamil-morph?style=flat-square&label=downloads)](https://crates.io/crates/tamil-morph)
[![docs.rs](https://docs.rs/tamil-morph/badge.svg)](https://docs.rs/tamil-morph/0.4.0)
[![CI](https://img.shields.io/github/actions/workflow/status/abishtakan/tamil-toolkit/ci.yml?branch=master&style=flat-square&label=CI)](https://github.com/abishtakan/tamil-toolkit/actions/workflows/ci.yml)
[![Apache-2.0 license](https://img.shields.io/github/license/abishtakan/tamil-toolkit?style=flat-square)](https://github.com/abishtakan/tamil-toolkit/blob/master/LICENSE)

[Install](#install) · [Example](#example) · [Documentation](#documentation)

</div>

## What’s included

| Area | Capabilities |
| --- | --- |
| **Stemming (`morph_stem`)** | Always-on, feature-invariant deterministic literary *Senthamizh* lemmatizer with explicit provenance (`lexicon_verified`, `closed_class`, `curated_verb_table`, `rule_inferred`, `passthrough`). |
| **Analysis (`morph_analyze`)** | 8-case *Vetrumai* nominal/pronoun/clitic analysis and construction-specific 6-part *Pagu-padham* verbal analysis (Graul 7-class ↔ Madras 12-class crosswalk, irregulars, auxiliaries, participial nouns) with exact written-unit spans. |
| **Compounds (`morph_split_compound`)** | Lexicon-validated recursive compound splitting with original-surface hyphenation break projection (`projectable_break`, `break_byte`, `break_unit`). |
| **Generation (`morph_generate`)** | Optional (`generate` feature) forward inflection synthesis for nouns, pronouns, and verbs with aligned segments and attested alternatives. |

Release `0.4.0`. Public APIs follow semantic versioning. This package provides bounded APIs and does not
attempt complete Tamil linguistic coverage.

## Install

```sh
cargo add tamil-morph@=0.4.0
```

Or add the exact alpha dependency to `Cargo.toml`:

```toml
[dependencies]
tamil-morph = "=0.4.0"
```

## Example

```rust
use tamil_morph::{morph_analyze, morph_stem, AnalyzeOptions, MorphProfile};

fn main() -> Result<(), tamil_morph::MorphError> {
    let stem = morph_stem("மரங்களிலும்", MorphProfile::SenthamizhV1, None)?;
    let analyzed = morph_analyze("படித்தார்கள்", &AnalyzeOptions::default(), None)?;
    println!("{} ({} analyses)", stem.lemma, analyzed.analyses.len());
    Ok(())
}
```

## Documentation

- [API reference on docs.rs](https://docs.rs/tamil-morph/0.4.0)
- [Feature contract and examples](https://github.com/abishtakan/tamil-toolkit/blob/master/docs/specs/morph-v0.1.md)
- [Project overview](https://github.com/abishtakan/tamil-toolkit#capability-contracts)
- [Stable release record](https://github.com/abishtakan/tamil-toolkit/blob/master/docs/releases/v0.4.0.md)

## License

Original code is [Apache-2.0 licensed](https://github.com/abishtakan/tamil-toolkit/blob/master/LICENSE) (see [NOTICE](https://github.com/abishtakan/tamil-toolkit/blob/master/NOTICE) for attribution).
Bundled data and mappings retain their recorded terms in the
[third-party notices](https://github.com/abishtakan/tamil-toolkit/blob/master/THIRD_PARTY_NOTICES.md).
Contributions are welcome; see the [contributor guide](https://github.com/abishtakan/tamil-toolkit/blob/master/CONTRIBUTING.md).
