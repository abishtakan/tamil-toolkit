# Lexicon spacing cleanup log

This record covers the dictionary spacing cleanup applied in the working tree
based on commit `0fe30e18b11b98312eb232bd0a73c0d56446d826`. The
[project handoff](../status.md) records the earlier runtime and integration
fixes. The [lexicon specification](../specs/lexicon-v0.2.md#reviewed-technical-spacing-variants)
defines the current import behavior.

| Stage | Change | Spacing candidate groups after the stage |
| --- | --- | ---: |
| Technical review | Seven pairs from the `computer` search share a display headword. Both source records and exact spellings remain available. | Whole-dictionary audit followed |
| Whole-dictionary audit | Compared 274,100 records across 12 packs. Counted groups with distinct spellings that match after NFC and whitespace removal. | 6,721 |
| Initial phrase import | Corrected 2,899 generated phrase rows using a terminology spelling with a matching English gloss and domain. Four other qualifying rows were already covered by the technical review. | 3,838 |
| Follow-up phrase import | Corrected 471 generated decomposition rows with a unique terminology witness and matching transliteration apart from spaces. Corrected six more where the domain and transliteration agreed and gloss differences came from ampersand encoding, a parenthesized abbreviation, or index word order. | 3,361 |

The final inventory includes 919 candidate groups involving `local_phrases`
and 907 groups dictionary-wide with shared normalized meaning text. A group
is a set of distinct display spellings. It can contain several source
records. Shared text helps prioritize review and the remaining groups have
no approved correction in this cleanup.

## Trace a correction

1. Search by spelling or `phrase_id` in the
   [phrase correction table](../../lexicon/phrase-spacing-corrections.csv).
   It records the original spelling, selected spelling, terminology
   transliteration, both source row numbers and IDs, and the phrase's gloss,
   domain and generation source.
2. Use the [batch ledger](lexicon-spacing-batches.json) to identify which
   import pass added the row. The two lists are disjoint and cover all
   3,376 rows in this snapshot. Row numbering starts at 1 after the CSV header.
3. Check the frozen `secondary_phrases_mwes.csv` and
   `secondary_specialized_technical_terms.csv` records under
   `data/sources/tamil-lexicon/`. The organizer verifies those sources against
   the [historical checksum manifest](../../data/sources/tamil-lexicon.sha256.json).
   The [seven technical reviews](../../lexicon/technical-spacing-reviews.toml)
   supply the row locators and gloss evidence for the first stage.

The import uses the terminology spelling and transliteration for the
3,376 phrase corrections. It records the original spelling as a raw source
form and searchable variant. The source record ID, locator, senses, domain
and rights remain tied to the original row. The frozen CSVs provide the
source values for comparison.

## Correct or undo a change

- For a phrase import correction, remove the affected `phrase_row` from the
  correction table to restore the frozen phrase spelling and transliteration
  on rebuild. To change its selected spelling, record a replacement source
  witness and check that it passes the import validation.
- For one of the seven technical pairs, remove its complete `[[groups]]`
  record from the technical reviews to restore both rows' ordinary import
  behavior. Check the correction table for a separate rule if both records
  still group together after rebuild.
- Rerun `just lexicon-build`. Verify the affected entry by ID or source
  locator and check search results for both spellings. Sync the rebuilt packs
  to the Playground if testing there. Add a dated note to this log with the
  affected row IDs, reason, evidence and verification. The batch ledger is a
  snapshot of what this cleanup applied.

## Verification and snapshot

- All 12 packs rebuilt and passed the quality gate with 274,100 entries and
  all 307,243 historical rows accounted for.
- The initial phrase import passed 5,798 exact Node/WASM lookups. The
  follow-up passed 954. Both checks exercised the original and selected
  spelling for every corrected row in the respective batch.
- All 11 organizer tests passed for the follow-up, including real corpus
  reproducibility. `just agent-post-edit` passed, and the running Playground
  served the rebuilt manifest.
- The earlier full gate passed its Rust and harness checks. A calendar
  convenience test timed out in the first WASM run, and the complete
  unchanged WASM suite passed on retry.

| Item | SHA-256 |
| --- | --- |
| Phrase correction table, UTF-8 with LF line endings | `20dc6d685466646e64740ca3fff3e6ced096e5f1d1e7e6efa1d98671f3dfac40` |
| Technical reviews, UTF-8 with LF line endings | `04050b7b182316b410ec78c1b6b0bfc543ac841ca8030c67f7ea62b0975d85ad` |
| Final compiled pack manifest | `dbfe15e8a81f0203de69d20c14b55ca594ecd3b6eb71239e19fc529bb11d630a` |

The generated full audit and residual candidate lists are local build
artifacts under `target/lexicon/duplicate-audit-follow-up/`. This log and
the batch ledger live in the source tree alongside the correction tables.

## Identical sense cleanup

The follow-up sense audit identified 76 pairs with identical complete sense
content and part of speech. Each pair belongs to a single pack. The
[sense review ledger](../../lexicon/identical-sense-reviews.csv) records
the kept and removed sense positions, entry IDs, original headwords, exact
sense payload, both source IDs and locators, and whether the duplicate
entry was omitted from the rebuilt pack. Positions
refer to entries before this cleanup and start at 1.

| Pack | Within one entry | Same headword | Across spacing variants | Redundant entries omitted |
| --- | ---: | ---: | ---: | ---: |
| `core` | 1 | 4 | 0 | 0 |
| `names_taxa` | 4 | 0 | 0 | 0 |
| `ta_wiktionary` | 0 | 0 | 47 | 22 |
| `local_terminology` | 0 | 0 | 18 | 18 |
| `local_phrases` | 0 | 0 | 2 | 2 |
| Total | 5 | 4 | 67 | 42 |

The retained entry was chosen by the fewest original senses, then entry ID
and original sense position for consistent ties. A spacing variant becomes
an exact lookup alias of the retained entry. Lookup of an alias can return
the other senses of the retained entry as well. Entries with distinct
senses keep those senses and their source attribution in the pack. For
fully redundant entries, the ledger preserves the omitted source
attribution and the retained entry carries forward the omitted forms.
Input snapshots remain the source for the original entries.

To undo a decision, remove its row from
the ledger and rerun `just lexicon-build` so the original sense is
compiled again. If an entry participates in several decisions, check the
other pairs against the intended result after rebuilding. Update the log
with the affected source IDs and reason.

The pack quality gate passed for all 12 packs. The rebuilt snapshot has
274,058 entries and accounts for all 307,243 historical rows. A full
rescan using the original matching rule found zero identical sense
groups. All 143 pack-scoped Node/WASM exact lookups returned the retained
sense once, and the local Playground served the rebuilt manifest.
All 11 organizer tests passed, including the real corpus reproducibility
check and an assertion for each reviewed pair.

| Artifact | SHA-256 |
| --- | --- |
| Sense review ledger, UTF-8 with LF line endings | `e749a2487bd8c15fafd6d8bb71fb27dbe079617d3993dbf632016042d70fc7b8` |
| Compiled pack manifest after sense cleanup | `5fdfda64e14a5f15df9ebf679a5eddc2c21334493d36fc74a390db86ce3c359b` |

## Corroborated spacing review

This pass starts from the 274,058-entry snapshot after the identical sense
cleanup. The [row ledger](../../lexicon/corroborated-spacing-reviews.csv)
records the old and selected headword, the affected and corroborating
source records, and the English gloss and transliteration from each.

| Affected records | Source used for the display spelling | Count |
| --- | --- | ---: |
| Historical terminology | Verified primary lemma | 226 |
| Generated phrases | Historical terminology | 10 |
| Generated phrases | Verified primary lemma | 3 |

The Tamil scalars and transliterations agree apart from spacing. The English
glosses agree after case and whitespace normalization, with hyphen-only
differences such as `infra-structure` and `infrastructure` accepted.
Only two-form groups with a unique matching witness for the affected entry
were selected. The primary lemma supplies the display spelling where it
corroborates a terminology or generated phrase entry. Each record keeps its
own senses, domain, forms, ID and source attribution. Its previous headword
becomes a searchable variant.

To undo a decision, remove its row from the ledger and run `just lexicon-build`.
Verify both spellings and the affected source locator before updating this
log. The frozen source data provides the original headword.

The rescan across all 12 packs found 3,095 spacing groups, down from 3,325
after the identical sense cleanup. Nine reviewed groups still have
another source record with different spacing. Of the remaining groups,
620 share normalized meaning text. The current inventory is under
`target/lexicon/duplicate-audit-corroborated/`.

The pack quality gate passed with 274,058 entries and all 307,243
historical rows accounted for. All 478 pack-scoped lookups returned the
expected entry for the old and selected spellings. The local Playground
served the rebuilt manifest.

| Artifact | SHA-256 |
| --- | --- |
| Corroborated spacing ledger, UTF-8 with LF line endings | `ea2724198c6878d6cbd664de5d983c05d34308f6978bf1a58ffcc948c9f05e7b` |
| Compiled pack manifest after corroborated spacing review | `8a77fad6f5e8d4f3ea8d06a303a9777128fd0928b8044347803d18936add94e1` |

## Shared-meaning spacing review

This pass reviewed the 620 residual groups whose entries share normalized
gloss or definition text. It aligned 22 entries with a source-attested
display spelling. Twenty-one decisions match the spelling and a gloss
in the same language across two source collections beyond the affected
entry's collection. One decision follows the frozen Tamil Wiktionary
redirect from page 248582, revision 1054473, to the recorded target.
Shared meaning alone does not establish which spelling to display.

| Pack | Entries aligned |
| --- | ---: |
| `local_phrases` | 13 |
| `local_terminology` | 5 |
| `ta_wiktionary` | 3 |
| `core` | 1 |

The [source ledger](../../lexicon/shared-meaning-spacing-reviews.csv)
records the affected entries, both spellings, and the witnesses for
each change. The organizer retains the source locator, senses and
rights for every affected entry and indexes the original spelling.
To undo one alignment, remove its row from the ledger, rerun
`just lexicon-build`, and check both spellings and the source locator.

The rescan found 598 groups with shared normalized meaning and 3,074
spacing groups overall. One aligned group still has both spellings in
the packs and no longer shares meaning text across them. The remaining
inventory is in `target/lexicon/duplicate-audit-shared-meaning/`.

All 12 packs passed the quality gate with 274,058 entries and all
307,243 historical rows accounted for. All 44 exact lookup checks
returned the expected entry and its original senses. The local
Playground served the rebuilt manifest.

| Artifact | SHA-256 |
| --- | --- |
| Shared-meaning spacing ledger, UTF-8 with LF line endings | `d0437cceb0a61aec0f5c1bffec74bad51fd968551c8ec1538c09fcb61e610781` |
| Compiled manifest after shared-meaning review | `62ebb3045a99d4e3b422219dad1cdb40951257724321e54de1c8a17c7e9f4922` |

### Source witness lookup

The first build indexed the original spelling on each aligned entry. Its
recorded witnesses were still indexed only under their headword unless they
already listed the alternate spelling. For மாற்றுத்திறனாளி, this left the
local phrase and Tamil Wiktionary records out of the unspaced lookup.

All 22 alignments now index the original spelling on their recorded source
witnesses as well. Both spellings of மாற்றுத் திறனாளி find the English
Wiktionary, Tamil Wiktionary, and local phrase records when their packs are
loaded. Each record keeps its own source attribution and rights.

The rebuilt packs passed 132 exact lookup checks across all reviewed
entries and witnesses. The Playground's definition API returned the same
three source records and both tiers for the redirect entry under either
spelling. The rebuilt manifest SHA-256 is
`8c0f2b17cb56dddaf23d12b4fb00bb2a46c6d1567e03a864186738f3a2bf52d2`.
