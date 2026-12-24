# Morphology v0.1 Specification (`tamil-morph` — `senthamizh-v1`)

**Status**: Standalone Rust foundations implemented. The public morphology
operations and `tests/golden/morph_v01.jsonl` are planned. Preactivation parity
and owner-reviewed activation follow public operation wiring.

**Canonical SpecKit Package**:
- Feature Specification: [specs/026-tamil-morph/spec.md](../../specs/026-tamil-morph/spec.md)
- Linguistic & Architectural Research: [specs/026-tamil-morph/research.md](../../specs/026-tamil-morph/research.md)
- Data Model, Alignment & Ranking: [specs/026-tamil-morph/data-model.md](../../specs/026-tamil-morph/data-model.md)
- Interface Contracts: [specs/026-tamil-morph/contracts/morph.md](../../specs/026-tamil-morph/contracts/morph.md)
- Implementation Plan: [specs/026-tamil-morph/plan.md](../../specs/026-tamil-morph/plan.md)
- Quickstart Validation: [specs/026-tamil-morph/quickstart.md](../../specs/026-tamil-morph/quickstart.md)
- Task Breakdown: [specs/026-tamil-morph/tasks.md](../../specs/026-tamil-morph/tasks.md)

---

## Scope & Architectural Guarantees

1. **Rank 3 Acyclic Crate (`crates/tamil-morph`)**:
   - `#![forbid(unsafe_code)]`, pure **Apache-2.0**, zero runtime file I/O, zero embedded third-party/CC-BY-SA/unresolved dictionary bytes.
   - Depends strictly on lower-rank crates: `tamil-core` (Rank 0), `tamil-norm` (Rank 1), `tamil-punarchi` (Rank 2), and `tamil-lexicon` (Rank 2). Never depends on `tamil-tokenize`.
2. **Named Grammar Profile (`senthamizh-v1`)**:
   - Defined as the **shared written literary Tamil baseline** across Tamil Nadu (TN) and Sri Lanka (SL) with individually sourced TN and SL witnesses (including literary pronouns `நீர்/உம்`, `தாம்/தம்`, and explicitly marked `analysis_only = true` classical forms such as `நின்`, `நும்`, `-ஏம்`, `-அர்`).
   - Colloquial/spoken *Koduntamizh* allomorphs (e.g., `-றேன்`, `-க்கிட்டேன்`, `-ல`, `-கிட்ட`) are explicitly out of scope for `senthamizh-v1` and deferred to Phase 15 (`tamil-dialect`, Rank 4).
3. **Exact Graul 7-Class ↔ Madras 12-Class Verb Crosswalk & Construction Model**:
   - Canonical **Graul 7-class** (`1`–`7`) mapped 1-to-1 onto the **University of Madras *Tamil Lexicon* 12-class table** (`1a→1` `செய்`, `1c→2` `ஆள்`, `1b→3` `கொல்`, `2→4` `அறி`, `3→5` `ஆக்கு`/`வாங்கு`, `4→6` `விடு`, `5a_nn→7` `உண்`, `5a_n→8` `தின்`, `5c→9` `கேள்`, `5b→10` `கல்`, `6→11` `படி`, `7→12` `நட`), with irregular roots (`நில்`, `வா`, `தா`, `போ`, `ஆகு`, `சொல்`, `காண்`, `சா`, `வே`, `நொ`, Madras `13`) carrying independent principal parts.
   - Coarse `1`–`7` pack tags from `LexiconStore` are treated as class-family evidence (`sub_class: None`, `madras_class: None`) until resolved; dual-paradigm verbs (`தீர்`, `சேர்`) preserve ambiguity.
   - Construction-specific verbal model (`VerbalConstruction`) separates `simple_finite` (including `-கின்றன`/`-க்கின்றன` and finite neuter future `-உம்`), `periphrastic_negative_villai` (`tense = None`), `periphrastic_negative_maattu`, `neuter_negative_aatu`, `non_finite` (including `-ஆவிட்டால்`), `participial_noun` (weak `-ப்-` vs neuter `-வ்-` + outer case/clitics), `imperative`, `optative`, `modal_aaku`, `defective` (`உள்ளது`/`இல்லை`/`வேண்டும்`/`வேண்டாம்`), and complement-licensed `auxiliary_chain` (`<= 2` non-final links).
4. **Exact Morpheme Alignment & Hyphenation Break Projection**:
   - All `MorphemeSegment` coordinates are half-open `[start, end)` in normalized NFC byte and written-unit space, with `fused_left`/`fused_right` flags on uyirmei-fused boundary units and zero-width anchors (`start == end`) for deletions.
   - `morph_split_compound` separates underlying constituent reconstructions (`கல் + அடி` from `கல்லடி`) from clean original-surface break positions (`projectable_break: bool`, `break_byte`, `break_unit`) for Phase 12 compound-aware hyphenation (`left_min = 3, right_min = 3`).
5. **Independent Additive Features & `pg_tamil` FTS Readiness**:
   - **Always-on**: feature-invariant `morph_stem` (`--no-default-features`).
   - **Independent additive features**: `analyze`, `compound`, `generate` (`default = ["analyze", "compound"]`).
   - `extensions/pg_tamil/Cargo.toml` consumes `tamil-morph` with `default-features = false`, pinning `(profile, lexicon_manifest_sha256)` between index and query paths and honoring PostgreSQL text-search dictionary return semantics (lexeme vs. stopword `[]` vs. `NULL`).
6. **Shared Work Budgets & Governance**:
   - Input cap `<= 256` UTF-8 bytes; shared work limits (`512` chart states, `64` inverse proposals, `64` `punarchi_join` calls, `64` lexicon lookups, `<= 3` clitics, `<= 2` auxiliaries, `<= 4` compound depth) with explicit `truncated: bool` disclosure.
   - Preserves `ZWJ` (`U+200D`) and `ZWNJ` (`U+200C`) verbatim; supports Grantha-bearing literary Tamil words (`ஸ, ஷ, ஜ, ஹ, க்ஷ, ஸ்ரீ`).
   - Observed pinned-corpus benchmarks (pack-free, mounted-pack, adversarial) will be recorded here prior to owner-gated activation.

## Primary Linguistic Sources

- ***Nannūl*** (*Pavananti Munivar*): *Eḻuttatikāram* (`93–94`, `102–108`, `136`, `151–257` via `crates/tamil-punarchi` — A. Thamodaran 1999 Critical Edition & Āṟumuka Nāvalar *Kāṇṭikaiyurai*), *Padaviyal* (`128–145`), *Collatikāram* *Peyariyal* / *Vēṟṟumaiyiyal* (`290–319`) & *Viṉaiyiyal* (`320–351`).
- **Karl Graul (1855)**, *Outline of Tamil Grammar* (reproduced in J. P. Fabricius, *Tamil and English Dictionary*, 4th ed., Tranquebar, 1972, Preface) & **A. H. Arden (1942)**, *A Progressive Grammar of the Tamil Language* (5th ed., CLS Madras).
- **University of Madras**, *Tamil Lexicon* (1924–1936), Conjugation Table (Classes `1`–`12` + `13` Irregulars).
- **Thomas Lehmann (1993)**, *A Grammar of Modern Tamil* (2nd ed., Pondicherry Institute of Linguistics and Culture, `§§1.1–1.62`, `§§2.54–2.81`, `§§3.8–3.48`).
- **ThamizhiMorph** (K. Sarveswaran, G. Dias & M. Butt, 2021, *Machine Translation*, Springer) — computational Tamil paradigm reference & SL literary parity cross-check.
- **M. Raghava Iyengar (1958)**, *Vinaittiripu Vilakkam*, printed pp. 49–91, provides
  lemma-level class evidence. The verb table gives page and entry locators where
  used. The checked PDF has SHA-256
  `9b96e01431f102ab42de33d914c31899a3fceb7a82254faf1f4cce1d7baaf3c3`.
  [Digitized edition](https://commons.wikimedia.org/wiki/File:வினைத்திரிபு_விளக்கம்.pdf)

## Foundation acceptance

- Standalone tests exercise the Graul-family/Madras crosswalk, the shared
  classical case and pronoun inventories, and *Chariyai* references. The
  `class1a` and `class5c` style tags are toolkit identifiers for distinct rows
  in the crosswalk.
- The clitic peeler enumerates host- and chain-licensed candidates. Its caller
  supplies the host category and accepts candidates after checking the
  reconstructed host. An inserted glide or doubled coda supplies its own
  sandhi span, sharing the following clitic's first written unit. Consonant
  fusion and restored short `உ` share a unit with the preceding host instead.
  The tests assert the clitic and verb-class portions of the planned vectors
  and use a synthetic v2 pack mounted by the production `PackRegistry`.
- The 30 foundation rows carry scalar-escaped inputs, sourced expectations, and
  Rust-oracle-checked written-unit spans where present. These rows will need
  execution through the four public operations before the suite can be activated.

## Stemming fixtures (T013)

The 85 added planned rows cover 70 shared literary Tamil, six Tamil Nadu,
and nine Sri Lankan cases. They exercise 72 pack-free and 13 pack-backed
inputs, including inflections, protected roots, Grantha loanwords, canonical
normalization, joiner preservation, and the UTF-8 input limit.

The fixtures list stripped suffixes from outermost to innermost and omit
stem-internal alternations. The ablative `வீட்டிலிருந்து` lists `இருந்து`
followed by `இல்`. The dative `ராஜாவுக்கு` lists `உக்கு`.

The T014 fixture runner needs synthetic v2 pack noun entries for `மரம்`,
`ராஜா`, `கை`, `பூ`, `கல்`, `கூடு`, `கக்கூசு`, `தொறவல்`, `கதிரை`,
`குசினி`, and `கந்தோர்`. Seed the verb `மினுக்கு` with Graul family `3`
and `ஒதுங்கு` as a verb with no pack class tag. The regional source attests
the latter headword and POS, and the class 3 past suffix is inferred.

## Standalone Rust stemming

The private `tamil-morph` crate exposes `morph_stem` under every feature
configuration. The standalone runner reads the 110 stem rows from the shared
planned fixture file and mounts a synthetic v2 `.tlpack` for pack-backed
rows. It compares the complete typed result or the exact error message.
The unknown-profile row checks the string-to-enum boundary in the runner.

The selector uses closed-class and curated paradigms, bounded clitic and
inflection recovery, and optional exact POS evidence from `LexiconStore`.
It ranks structural evidence across parts of speech before comparing
individual suffix matches. A tie between distinct inferred lemmas leaves
the input unchanged when neither reading has stronger evidence.
Weak verbal endings require lexical or curated evidence when the ending
alone would also strip common nouns. `truncated` is `true` when a work
budget ran out before the search finished.

### Evidence for an unlisted word

FR-002 asks for a conservative choice, so the surface stays whole unless
something other than the spelling supports the shorter lemma.

- A bare final `-ஐ` is not evidence for the accusative: `மலை`, `இலை`, `வேலை`,
  and `விலை` are citation nouns. The strip needs a pack noun, a curated root,
  or further inflection: a glide (`மலையை`), an oblique increment (`மரத்தை`,
  `வீட்டை`), or a doubled `த்`/`க்` before a clitic (`வேலைத்தான்`). A glide
  before a clitic (`வேலையோ`) follows any noun in `ஐ` and proves nothing.
- A short root doubles its coda before a vowel (Nannūl 205). `கல்லை` is
  accepted for the protected root `கல்`; an unlisted doubled coda
  (`சென்னை`, `எல்லை`) stays whole. The undoubled spelling is never the
  accusative of a short root.
- `கதவு` and `செலவு` belong to the closed class listed under Nannūl 164 and
  elide their final `உ` (`கதவை`, `செலவில்`). No sourced fixture settles the
  same cases of other nouns in `வு`.
- `க`-infinitives of class 5b and 5c verbs, `-க்கை` verbal nouns, and the
  optative of a stem in `ம்` need curated or pack evidence, because
  `கோரிக்கை` and `…மட்டும்` end the same way.
- An attested pack headword outside the noun, verb, and pronoun paradigms
  (`மிக`, `ஆனால்`) is returned whole with its own part of speech.

Measured without a pack on 1,080 dictionary nouns in `ஐ`, wrongly changed
nouns fell from 997 to about 94. The cost is recall: of 7,051 generated bare
accusatives, 4,654 still return the noun (6,738 before) and 2,267 stay
unchanged (15 before). Wrong lemmas fell from 298 to 130. With the core pack
mounted, no noun headword changed.

## Nominal analysis fixtures

T017 adds 80 planned `morph_analyze` rows with 98 expected readings. The
rows cover all eight Vetrumai case numbers, modern case tags, Tamil Nadu and
Sri Lankan witnesses, classical pronoun obliques, Grantha loanwords, bound
postpositions, and chains of up to three clitics. The pack-backed cases can
reuse the eleven synthetic noun entries listed for T014.

The fixtures rank Case 7 locative before the analysis-only Case 5 reading
of `இல்` when both are licensed. They rank the modern `நான்` before
classical `யான்` for shared forms and use case number to break the tie
between the two `மக்களே` readings. The new rows record vowel fusion at
oblique and chariyai boundaries. They report short-`உ` elision separately
at lexical stem or postposition boundaries where applicable.

An `analysis_only` reading ranks after every other reading, whatever its
stem source: `என` is first the infinitive of `என்` and then the classical
genitive of `நான்`. The stemmer uses the same key.

The T011 `வீட்டிலுமா` fixture includes the secondary Case 5 analysis of
`இல்`, aligned with the same written-unit spans and surface slices as its
Case 7 locative reading.

The standalone Rust runner checks the typed payload and written-unit
alignment for the 80 T017 rows and seven nominal T011 rows. Its `analyze`
feature-gated runtime test mounts the synthetic noun pack and compares
complete `morph_analyze` results, including the UTF-8 byte limit.

`tamil_morph::morph_analyze` is available with the `analyze` feature. The
entry point normalizes the input, handles passthrough, and ranks nominal
and verbal candidates under shared search and lexicon lookup budgets. Its
segment coordinates refer to the returned surface.

Eight T017 pronoun rows now include the Nannūl 247 oblique trace licensed by
the compiled Punarchi table. The runtime comparison checks those traces and
the T011 `இல்` secondary reading against the public analyzer.

## Verbal analysis fixtures

The Rust runner compares complete public results for 156 verbal rows,
including 141 T021 rows and 15 from T011. They cover the 12 regular
Madras classes, 10 declared irregular roots, all 11 construction variants,
and Tamil Nadu and Sri Lankan witnesses. Pack-backed rows mount a synthetic
v2 registry and check that coarse family evidence preserves missing subclass
metadata. Auxiliary analyses require a licensed complement and at most two
auxiliary links. Participial nouns share the nominal case and clitic machinery.

The combined analyzer retains independently supported readings across parts
of speech. The `அறத்தான்` fixture contains both the curated infinitive of
`அறு` with `தான்` and the classical instrumental of `அறம்`. The suite stays
planned for dispatcher and binding parity.

Rule-inferred readings of different parts of speech are ranked, not removed.
A case-marked noun with a licensed clitic counts as inflected, and a noun
listed under Nannūl 164 counts as attested. A rule-inferred reading is dropped
in two cases only: it is a bare suffix match or a classical ending against
stronger evidence, or the other part of speech has an attested,
postposition-bound, or inflected-plus-clitic reading. The sourced rows require
both: without the filter, 51 of them gain unsourced readings.

## Compound splitting fixtures

The `compound` feature exposes `tamil_morph::morph_split_compound` without
requiring `analyze`. The 44 fixtures exercise both pack-free reconstruction
and exact evidence from a synthetic v2 pack. Recursion can split either
constituent and stays within the requested constituent count, capped at four.
An output cap or exhausted work budget sets `truncated`.

Where complete lexicon-backed splits are available, they take precedence
over partial or unverified splits. The splitter reports original NFC
written-unit and byte spans, including shared units at fused boundaries.
The `மலர்க்கொத்து` split projects to byte 12, unit 3. A downstream line
breaker still applies Tamil line-breaking rules to that position.

The splitter skips recursive paths where a length-changing outer sandhi
prevents mapping a constituent back to the original text. For rightmost
constituents, an independently licensed plural stays attached to its noun,
including when a case or clitic follows it. A mounted pack can distinguish
an attested noun ending in `ஐ` from a bare accusative reading.

## Forward generation fixtures

The planned suite includes 71 successful requests and 10 validation errors.
It covers all eight nominal cases, TN and SL pronouns, and all 12 regular
verb subclasses. The analyzer preflight checks that each expected primary
form has a compatible lemma and feature bundle within its top five results.

The standalone Rust `generate` feature exposes
`tamil_morph::morph_generate`. Results carry NFC byte and written-unit
spans for the primary form. For singular nouns with a strong oblique
stem, the literary dative defaults to `-இற்கு` with `-உக்கு` as an
alternative. The plural dative uses the reverse order. An explicit verb
subclass selects among the lemma's curated paradigms. For an unlisted
lemma without supporting pack evidence, an explicit compatible subclass
is reported with `rule_inferred` provenance.

Generation accepts bound `உடன்` as a postposition. For a compatible
oblique host, the analyzer represents that same attachment as Case 3
sociative with `உடன்` as the case segment. A caller comparing request
and analysis metadata must account for that representation.

### Round-trip matrix (SC-002)

`tests/roundtrip_properties.rs` builds lemma × feature requests from the
compiled tables: sample nouns of every stem class, all pronouns, all core
verbs, both numbers, eight cases, licensed clitic chains, postpositions, and
every verbal construction. Each valid form is generated and analyzed without a
pack and with a synthetic noun pack. The default run takes every thirteenth
request (more than 10,000 forms). A release run over the whole matrix checked
255,503 forms with no failure.

The stemmer is checked when every reading shares one lemma. It leaves words
with a bound postposition and case-marked participial nouns whole, and without
a pack it keeps a bare `-ஐ` that only elides `உ` (`அரசை`).

These groups, about 2% of the generated forms, are excluded by name, and a
second test fails when an exclusion no longer hides anything:

| Forms | Reason |
| --- | --- |
| Any host with `இருந்து` | Reported as the ablative ending |
| Pronoun or nominative with `உடன்` | Reported as the sociative ending |
| Pronoun with `மேல்` or `கீழ்` | Nominative and genitive are spelt alike |
| Dative of `என்ன` | `எதற்கு` is reported under `எது` |
| Neuter future of `வேண்டு` | `வேண்டும்` is the defective modal |
| Pack-free vocative | `ஏ` on an unlisted noun is the emphatic clitic |
| Pack-free plural of `இல்`, `உள்`, `நெல்` | Outside the irregular plural table |
| Pack-free unmarked nominative | Nothing identifies an unlisted noun |
| Pack-free instrumental of nouns in `து`, `டு`, `று` | Also conditional endings |
| Pack-free accusative of `இல்` | `இல்லை` is the negative copula |

## Release-mode performance baseline (T033)

Observed on Windows x86-64 with an AMD Ryzen 5 7640HS and Rust 1.95.0.
The pinned literary corpora contain 24 words for stemming and analysis
and 16 for compound splitting, each at most 64 UTF-8 bytes. The adversarial
corpus contains four inputs of 252–256 UTF-8 bytes. The mounted run uses a
real synthetic v2 pack. The table reports the first release-mode measurement.

| Operation | Pack-free | Mounted pack | Adversarial |
| --- | ---: | ---: | ---: |
| Stem throughput | 6,022.4 words/s | 8,403.8 words/s | 2,288.4 words/s |
| Stem median | 117.50 µs | 96.90 µs | 639.50 µs |
| Analyze p95 | 528.10 µs | 528.70 µs | 1,326.20 µs |
| Split compound p95 | 8,536.20 µs | 8,679.90 µs | 2,036,374.60 µs |

Each literary mode measured 120,000 stem calls, 9,600 analysis calls, and
3,200 compound calls. The adversarial runs measured 2,000, 400, and 20 calls
respectively. Compound splitting disclosed truncation on three of the four
adversarial inputs and peaked at 2,124,855.70 µs.

Analysis met the 1 ms literary p95 target. Stem throughput and compound
splitting missed their SC-005 targets. The benchmark reports these deficits
and retains the pinned corpus for follow-up measurements.

## Optimized performance (T039)

The Rust stemmer reuses borrowed NFC written units and precomputed suffix
matches. Compound splitting reuses these primitives through light stemming
and direct written-unit alignment. Punarchi verifies inverse proposals with
the existing forward rules and ranks only branches that reproduce the
requested surface. The request budgets and pinned benchmark corpora are the
same as in the baseline.

The optimized candidate reproduced 2,478 saved dispatcher outputs for
stemming, analysis, and compound splitting across pack-free and mounted
modes. All six Cargo feature combinations passed tests and Clippy. The
Punarchi suite passed, and the Unicode and release-file checks passed on
`master`. The independent optimization review could not run because the
requested review model had reached its quota.

The final single-threaded release run on the same Windows host passed all
four structural benchmark tests. It used the same corpora and sample
counts listed above. The timings below were measured in `master` with the
same morphology and Punarchi source as the candidate.

| Operation | Pack-free | Mounted pack | Adversarial |
| --- | ---: | ---: | ---: |
| Stem throughput | 33,707.5 words/s | 21,958.9 words/s | 17,177.1 words/s |
| Stem median | 26.00 µs | 39.40 µs | 70.80 µs |
| Analyze p95 | 383.80 µs | 659.20 µs | 1,568.60 µs |
| Split compound p95 | 2,695.70 µs | 2,647.70 µs | 211,786.60 µs |

Compound splitting disclosed truncation on three of the four adversarial
inputs and peaked at 226,551.80 µs. Stemming and analysis met their literary
SC-005 targets in both pack modes in that run. Compound p95 was above the
1 ms literary target. Per-word measurements identified recursive inverse
Punarchi verification as a source of compound latency.

### Inverse verification and compound latency follow-up

Inverse Punarchi now probes the existing forward rules before constructing
full traces, and compound splitting reuses request-local intermediates.
The saved comparisons exposed missing dative increments after pronoun
reduction. Running Stage 2 on Stage 1's output restored the readings.
The corrected implementation matched 2,163 saved Punarchi responses and
2,478 saved morphology responses exactly. The Rust candidate passed 457
planned morphology vectors and 40,551 active vectors. The Punarchi and
morphology suites passed, including the new stage-order regression and the
10,000-case properties. Clippy passed for both crates.

The corrected single-threaded release run measured the following against
the pinned corpora.

| Operation | Pack-free | Mounted pack |
| --- | ---: | ---: |
| Stem throughput | 39,220.2 words/s | 28,296.4 words/s |
| Stem median | 21.50 µs | 30.80 µs |
| Analyze p95 | 606.60 µs | 527.60 µs |
| Compound p95 | 987.20 µs | 936.80 µs |

Four subsequent compound-only runs measured pack-free p95 values of
1,042.30, 1,282.50, 1,026.10, and 949.90 µs. The mounted values were
922.20, 958.90, 936.80, and 939.10 µs. The full run met SC-005. Pack-free
compound splitting remains close enough to the 1 ms target that three
repeat runs exceeded it.

### Compound latency margin

Compound splitting now ranks borrowed candidates before building public
results and shares repeated constituent data within each request. Inverse
Punarchi checks candidate boundaries before constructing full rule traces.

The final single-threaded release run met all SC-005 thresholds on the
pinned corpora.

| Operation | Pack-free | Mounted pack |
| --- | ---: | ---: |
| Stem throughput | 33,260.2 words/s | 24,873.8 words/s |
| Analyze p95 | 373.10 µs | 536.30 µs |
| Compound p95 | 888.80 µs | 842.20 µs |

In two alternating baseline/final comparisons, pack-free p95 moved from
681.50 to 520.50 µs and from 670.30 to 553.70 µs. Mounted p95 moved from
742.00 to 593.10 µs and from 775.80 to 586.90 µs. Four further compound-only
runs measured 501.30–509.30 µs pack-free and 574.20–603.80 µs mounted.
The full compound run reported truncation in three of four adversarial
inputs. Timing varied with host conditions. The performance target is the
pinned literary corpus measured in release mode.

The final candidate's Rust dispatcher passed all 457 planned morphology
vectors and 40,551 active vectors. It matched 2,163 saved Punarchi and 2,478
saved morphology responses exactly. The morphology suite remains planned
for owner review.

The candidate's independent full release run also passed SC-005. Stem
throughput was 34,286.4 words/s pack-free and 24,579.5 words/s mounted,
with medians of 25.60 and 36.20 µs. Analyze p95 was 378.40 and 505.90 µs.
Compound p95 was 734.60 and 789.10 µs. The adversarial compound p95 was
34,978.60 µs, with three of four inputs disclosing truncation.

With the final sources and rebuilt bindings, Rust, Python, Node WASM,
browser-target WASM, and Dart each passed the same 457 planned morphology
vectors. The candidate passed 403 Rust workspace tests with two skips,
plus doctests. Python passed 34 tests, Node and browser-target WASM passed
41,043 with one skip, and Dart passed 41,039. The source Unicode, fixture
schema, and release-file checks passed. The release-policy check still
reports the unpublished morphology dependency pending T041.

## Evidence and ranking follow-up

`StemResult` and `GenerateResult` carry `truncated`, as FR-015 requires of
every operation. The suite has 487 rows: 30 were added, and two compound rows
gained one trailing Nannūl 136 split each when Punarchi began to restore
`நன்மை` and `பெருமை`. Their primary splits are unchanged.

Three alternating release runs compared the earlier morphology source with
this one on the same loaded host and the same Punarchi source. The ranges
show no measurable change.

| Operation | Before | After |
| --- | ---: | ---: |
| Stem, pack-free (words/s) | 23,290.8–23,537.8 | 23,295.4–23,542.8 |
| Stem, mounted (words/s) | 20,026.4–20,246.0 | 19,936.6–20,132.4 |
| Analyze p95, pack-free (µs) | 354.20–363.80 | 326.60–362.70 |
| Analyze p95, mounted (µs) | 352.40–389.60 | 354.20–372.80 |
| Compound p95, pack-free (µs) | 542.00–587.60 | 547.10–562.30 |
| Compound p95, mounted (µs) | 536.40–567.90 | 541.70–547.50 |

Mounted stemming sits at the 20,000 words/s target on this host, and one of
the three later runs fell just below it.

Open: the accusative and locative of other nouns in `வு` (`அறிவு`, `உணவு`)
have no sourced fixture, and `குழந்தை` without a pack is still analyzed only
as an accusative, as the sourced `நண்டை` and `கன்றை` rows require.
