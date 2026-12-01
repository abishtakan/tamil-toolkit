# Quickstart Validation Guide: `tamil-morph` (`senthamizh-v1`)

**Feature**: [spec.md](spec.md) | **Plan**: [plan.md](plan.md) | **Contracts**: [contracts/morph.md](contracts/morph.md)

Use this guide on Windows PowerShell (or POSIX shells with `VAR=val` env syntax) to validate `crates/tamil-morph` across every independent Cargo feature combination, golden test suite, 10,000-case property suite, real `.tlpack` preactivation parity, and pinned-corpus benchmarks.

---

## 1. Prerequisites

- Rust workspace toolchain (`cargo`, `rustfmt`, `clippy`)
- Python environment synced via `uv sync --locked`
- Node/pnpm workspace (`pnpm install`) and `wasm-pack`
- Dart SDK (for C ABI FFI checks)
- Pinned synthetic real `.tlpack` v2 fixture generated deterministically via `tamil-toolkit lexicon compile` / `tamil_lexicon::build_compact_pack` for cross-runtime lexicon-backed parity (so parity never relies on mocks or external downloads)

---

## 2. Declarative Data, Unicode & Release Policy Verification

```powershell
# Validate TOML UTF-8 NFC formatting, escaped golden JSONL, JSON Pointer exceptions, and DAG/release policy
uv run --locked python tools/generate_morph_golden.py --check
just check-unicode
just check-release-policy
```

Expected outcome: `0` Unicode findings, `0` detached-mark violations in `lexicon/morph-*.toml`, valid ASCII-escaped vectors in `tests/golden/morph_v01.jsonl`, and verified Rank 3 DAG compliance.

---

## 3. Full 6-Combination Cargo Feature Matrix & Crate Tests

Verify every independently advertised feature compiles cleanly with zero warnings (`#![forbid(unsafe_code)]`) and that `morph_stem` output is invariant across feature sets:

```powershell
# 1. Slim stemmer-only (pg_tamil FTS / slim target)
cargo clippy --locked -p tamil-morph --no-default-features --all-targets -- -D warnings
cargo test --locked -p tamil-morph --no-default-features

# 2. analyze alone
cargo clippy --locked -p tamil-morph --no-default-features --features analyze --all-targets -- -D warnings
cargo test --locked -p tamil-morph --no-default-features --features analyze

# 3. compound alone
cargo clippy --locked -p tamil-morph --no-default-features --features compound --all-targets -- -D warnings
cargo test --locked -p tamil-morph --no-default-features --features compound

# 4. generate alone
cargo clippy --locked -p tamil-morph --no-default-features --features generate --all-targets -- -D warnings
cargo test --locked -p tamil-morph --no-default-features --features generate

# 5. default (analyze + compound)
cargo clippy --locked -p tamil-morph --all-targets -- -D warnings
cargo test --locked -p tamil-morph

# 6. all-features + 10,000-case property & round-trip suites
cargo clippy --locked -p tamil-morph --all-features --all-targets -- -D warnings
$env:PROPTEST_CASES = '10000'
cargo test --locked -p tamil-morph --all-features
Remove-Item Env:PROPTEST_CASES
```

Expected outcome:
- All 6 feature combinations compile and pass tests with `0` warnings.
- `tables_integrity`, `stem_golden`, `noun_clitic_golden`, `verb_pagupadham_golden`, `compound_golden`, and `generate_golden` pass 100%.
- `roundtrip_properties` passes `10,000` cases (`generate → analyze` top-*k*, unambiguous `stem` round-trip, feature-invariant `stem`, short-root protection, `ZWJ`/`ZWNJ` preservation, and zero panics).

---

## 4. Preactivation Multi-Runtime Parity (Planned Suite Explicit Selection)

While `morph_v01.jsonl` is `"planned"` in `tests/golden/manifest.json`, plain `just test-parity` skips planned suites. Run preactivation parity on the isolated candidate checkout with `TAMIL_GOLDEN_INCLUDE_PLANNED=morph_v01.jsonl` and verify executed morphology row counts in every runtime:

```powershell
# CLI smoke checks (all 4 operations)
cargo run --locked -p tamil-toolkit --bin tamil-toolkit -- morph stem மரங்களிலும்
cargo run --locked -p tamil-toolkit --bin tamil-toolkit -- morph analyze படித்தார்கள்
cargo run --locked -p tamil-toolkit --bin tamil-toolkit -- morph split மலர்க்கொத்து
cargo run --locked -p tamil-toolkit --bin tamil-toolkit -- morph generate --lemma மரம் --pos noun --number plural --case locative --clitic உம்

# Rebuild Python + Node/Web WASM bindings and run full parity + Dart including planned morph_v01.jsonl
$env:TAMIL_GOLDEN_INCLUDE_PLANNED = 'morph_v01.jsonl'
just sync-bindings
just test-parity
just test-dart
Remove-Item Env:TAMIL_GOLDEN_INCLUDE_PLANNED
```

Expected outcome:
- Rust, Python, Node/Browser WASM, and Dart all execute and pass every row of `tests/golden/morph_v01.jsonl` (including real mounted `.tlpack` v2 lexicon-backed vectors with clean setup/teardown) with zero mocks.

---

## 5. Pinned-Corpus Performance Benchmarks (Before Activation)

```powershell
cargo test --release --locked -p tamil-morph --all-features --test bench_smoke -- --nocapture
```

Expected outcome (reported independently for pack-free, mounted-pack, and adversarial 256-byte corpora):
- `morph_stem`: `>= 20,000` words/sec (`<= 50 µs` median).
- `morph_analyze` & `morph_split_compound`: `< 1 ms` p95 on literary words up to 64 UTF-8 bytes.
- Adversarial corpus terminates strictly within shared work budgets (`truncated = true` where exceeded) with zero stalls.
- Record observed numbers in `docs/specs/morph-v0.1.md` and `docs/status.md` before owner activation review.
