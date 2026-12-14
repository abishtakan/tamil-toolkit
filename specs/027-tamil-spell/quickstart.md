# Quickstart Validation Guide: `tamil-spell` (`senthamizh-v1`)

**Feature**: [spec.md](spec.md) | **Plan**: [plan.md](plan.md) | **Contracts**: [contracts/spell.md](contracts/spell.md)

Use this guide on Windows PowerShell (or POSIX shells with `VAR=val` env syntax) to validate `tamil-norm::mayangoli`, `tamil-translit` non-regression, `crates/tamil-spell` across every Cargo feature combination, golden test suites, 10,000-case property suites, real `.tlpack` preactivation parity, and pinned-corpus benchmarks.

---

## 1. Prerequisites

- Rust workspace toolchain (`cargo`, `rustfmt`, `clippy`)
- Python environment synced via `uv sync --locked`
- Node/pnpm workspace (`pnpm install`) and `wasm-pack`
- Dart SDK (for C ABI FFI checks)
- Pinned synthetic real `.tlpack` v2 fixture generated deterministically via `tamil_lexicon::build_compact_pack` for cross-runtime lexicon-backed parity (so parity never relies on mocks or external downloads)

---

## 2. Declarative Data, Unicode, Rank 1 Non-Regression & Release Policy Verification

```powershell
# Validate TOML UTF-8 NFC formatting, escaped golden JSONL, JSON Pointer exceptions, and DAG/release policy
uv run --locked python tools/generate_spell_golden.py --check
just check-unicode
just check-release-policy

# Verify narrow tamil-norm::mayangoli extraction preserves 100% of tamil-translit behavior
cargo test --locked -p tamil-norm
cargo test --locked -p tamil-translit
```

Expected outcome: `0` Unicode findings, `0` detached-mark violations in `lexicon/spell-*.toml`, valid ASCII-escaped vectors in `tests/golden/spell_v01.jsonl`, verified Rank 4 DAG compliance, and 100% green `tamil-norm` + `tamil-translit` tests.

---

## 3. Full 4-Combination Cargo Feature Matrix & Crate Tests

Verify every independently advertised feature compiles cleanly with zero warnings (`#![forbid(unsafe_code)]`):

```powershell
# 1. Types/tables/phonotactics core only (--no-default-features)
cargo clippy --locked -p tamil-spell --no-default-features --all-targets -- -D warnings
cargo test --locked -p tamil-spell --no-default-features

# 2. spelling alone
cargo clippy --locked -p tamil-spell --no-default-features --features spelling --all-targets -- -D warnings
cargo test --locked -p tamil-spell --no-default-features --features spelling

# 3. valimigum alone
cargo clippy --locked -p tamil-spell --no-default-features --features valimigum --all-targets -- -D warnings
cargo test --locked -p tamil-spell --no-default-features --features valimigum

# 4. default / all-features + 10,000-case property suite
cargo clippy --locked -p tamil-spell --all-features --all-targets -- -D warnings
$env:PROPTEST_CASES = '10000'
cargo test --locked -p tamil-spell --all-features
Remove-Item Env:PROPTEST_CASES
```

Expected outcome:
- All 4 feature combinations compile and pass tests with `0` warnings.
- `tables_integrity`, `orthography_golden`, `spelling_golden`, `valimigum_golden`, and `text_check_golden` pass 100%.
- `spell_properties` passes `10,000` cases (zero panics, `ZWJ`/`ZWNJ` verbatim preservation, integer edit-distance non-negativity/symmetry/identity, valid UTF-8 & written-unit diagnostic spans, bounded termination).

---

## 4. Preactivation Multi-Runtime Parity (Planned Suite Explicit Selection)

While `spell_v01.jsonl` is `"planned"` in `tests/golden/manifest.json`, plain `just test-parity` skips planned suites. Run preactivation parity in the isolated candidate checkout with `TAMIL_GOLDEN_INCLUDE_PLANNED=spell_v01.jsonl` and verify executed row counts in every runtime:

```powershell
# CLI smoke checks (all 4 operations)
cargo run --locked -p tamil-toolkit --bin tamil-toolkit -- spell check-word வனக்கம்
cargo run --locked -p tamil-toolkit --bin tamil-toolkit -- spell suggest வனக்கம்
cargo run --locked -p tamil-toolkit --bin tamil-toolkit -- spell valimigum "அந்த பையன் படித்தப் புத்தகம்"
cargo run --locked -p tamil-toolkit --bin tamil-toolkit -- spell check "அந்த பையன் வனக்கம் சொன்னான்."

# Rebuild Python + Node/Web WASM bindings and run full parity + Dart including planned spell_v01.jsonl
$env:TAMIL_GOLDEN_INCLUDE_PLANNED = 'spell_v01.jsonl'
just sync-bindings
just test-parity
just test-dart
Remove-Item Env:TAMIL_GOLDEN_INCLUDE_PLANNED
```

Expected outcome:
- Rust, Python, Node/Browser WASM, and Dart all execute and pass every row of `tests/golden/spell_v01.jsonl` (including real mounted `.tlpack` v2 lexicon-backed vectors with clean setup/teardown) with zero mocks.

---

## 5. Pinned-Corpus Performance Benchmarks (Before Activation)

```powershell
cargo test --release --locked -p tamil-spell --all-features --test bench_smoke -- --nocapture
```

Expected outcome (reported independently for pack-free, mounted-pack, and adversarial corpora):
- `spell_check_word` (valid/unknown fast path): `< 0.5 ms` p95.
- `spell_suggest` (full *Mayangoli* + fuzzy + inflected pipeline with mounted pack): `< 5 ms` p95.
- `spell_check_text`: `>= 500` words/sec on multi-sentence literary prose.
- Adversarial inputs terminate strictly within shared work budgets (`truncated = true` where exceeded) with zero stalls.
- Record observed numbers in `docs/specs/spell-v0.1.md` and `docs/status.md` before owner activation review.
