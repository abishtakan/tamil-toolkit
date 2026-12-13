# Morphology parity fixture

This synthetic `TMLPACK2` fixture supplies canonical headwords, parts of speech,
and coarse verb classes to the planned morphology parity suite. The entries
come from the standalone morphology test seeds. It contains no definitions,
relations, or redistributed dictionary data.

Rebuild from the repository root:

```powershell
cargo run --locked -p tamil-toolkit --bin tamil-toolkit -- lexicon compile tests/fixtures/morph-v0.1 --out tests/fixtures/morph-v0.1/morph_v01_fixture.tlpack --no-folded
```

File SHA-256: `cfabe1f8631c2b2bcd5961c268082497be9d61b5d2232e727f2d43a9aeb05895`.
