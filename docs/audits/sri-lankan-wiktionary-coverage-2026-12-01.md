# Sri Lankan Tamil Wiktionary coverage

On 2026-12-01, the English Wiktionary API returned 75 direct members of
[Sri Lankan Tamil](https://en.wiktionary.org/wiki/Category:Sri_Lankan_Tamil)
and 25 members of its [Jaffna Tamil](https://en.wiktionary.org/wiki/Category:Jaffna_Tamil)
subcategory, with zero overlap. The checked Batticaloa Tamil, Vanni Tamil,
Up-country Tamil, Upcountry Tamil, and Malaiyaha Tamil categories returned
no members. Wiktionary defines a Batticaloa label, but this audit found no
Batticaloa, Vanni, or Up-Country sense labels on the 100 pages examined.
[Tamil label module](https://en.wiktionary.org/wiki/Special:PermanentLink/93549888)

Across the 100 titles, 79 resolved in `regional`, 18 more resolved in another
open pack, and three had no exact lookup hit in any open pack. One of the three
is categorized through an “outside Sri Lanka” qualifier. The other two contain
positive senses. A title hit establishes spelling coverage only.

| Source scope | Matching and tagged in `regional` | Matching and tagged in `names_taxa` | No exact source-sense match |
| --- | ---: | ---: | ---: |
| Sri Lanka | 68 | 7 | 3 |
| Jaffna | 25 | 0 | 0 |

Ten pages appeared in the Sri Lankan category solely through “outside” or
“except in” qualifiers. Those labels describe a usage restriction and supply no
positive regional sense evidence. Five further pages have a regional synonym
or variant assertion. All five currently return no relation in open-pack lookup.
Those assertions are counted separately from the 103 definition senses above.

## Three recoverable definition gaps

All three pinned wikitext revisions already contain the missing Sri Lanka
sense. The bulk parser rejects its `{{lbl|ta|Sri Lanka}}` syntax with
`UNEXPANDED_TEMPLATE_REJECTED:lbl`. Wiktionary resolves `Template:lbl` to
`Template:label`. Treating that spelling as a label alias during the audit
recovered all three. `core` and `ta_wiktionary` already return a title hit for
the third candidate, but the open packs lack an exact English Wiktionary
sense match with the Sri Lanka tag.

| Title | Pinned revision already in the source snapshot | Audited revision | Lookup before recovery |
| --- | --- | --- | --- |
| கந்தோர் | [78439445](https://en.wiktionary.org/wiki/Special:PermanentLink/78439445) | [95730861](https://en.wiktionary.org/wiki/Special:PermanentLink/95730861) | No open hit |
| தவறணை | [76368895](https://en.wiktionary.org/wiki/Special:PermanentLink/76368895) | [95730860](https://en.wiktionary.org/wiki/Special:PermanentLink/95730860) | No open hit |
| கலாநிதி | [88358820](https://en.wiktionary.org/wiki/Special:PermanentLink/88358820) | [95730863](https://en.wiktionary.org/wiki/Special:PermanentLink/95730863) | `core`, `ta_wiktionary` |

The seven matching proper-name senses are already tagged in `names_taxa`.
The five relationship candidates need a separate review of variant and synonym
handling. In particular, the Jaffna pronoun assertions distinguish inclusive
usage from the other senses on the same page.

## Recovery

The importer now handles `lbl` in sense and headword label positions using the
existing Tamil label rules. The canonical promotion selected only the three
reviewed Sri Lanka senses from the pinned bulk snapshot, along with all
baseline regional entries. All 272 previous regional entry revisions match
the baseline exactly. The new canonical manifest is
`f776a83ecf00577bdc6a380a7272bbe68aaa76154cf6919c882563c39c98ca1a` and
contains 275 entries and 1,012 senses. The older core senses for Wiktionary
page 8371722 are preserved in their core entry.

Repeating the 400 Node/WASM lookups against the refreshed local Playground
assets matched all 103 tagged definitions, with 96 in `regional` and seven in
`names_taxa`. The three added senses resolved under `SL` and carried their
original revision IDs. The compiled 12-pack manifest SHA-256 is
`36aff0572331b30612d4177a8831250e6941016d3fbbeaed107e74cc01d952cc`.

## Method

- Enumerated namespace-0 category members and fetched a current revision for
  each distinct page ID. The inventory links to those revisions. It covers
  English Wiktionary category members and checks the Tamil Wiktionary pack
  for lookup overlap. Uncategorised entries and Tamil Wiktionary source
  categories are outside the capture.
- Parsed Tamil definition lines with the existing Wiktionary bulk parser.
  Compared successfully parsed positive sense and part-of-speech labels and
  reviewed the negated qualifiers and relationship templates separately.
  Normalized the three `lbl` aliases for this audit only.
- Matched exact lookup by NFC headword or indexed variant. An English source
  sense match also required the same page ID and part of speech, plus an English
  gloss or definition equal after NFC, case folding, and whitespace collapse.
  Compared the specific sense tag, allowing an entry tag for source evidence
  scoped to the part of speech. These are exact-text comparisons across pinned
  revisions, so paraphrased definitions can require manual review.
- Verified 400 exact pack-scoped lookups and the stored region fields of 100
  matched senses using the compiled packs in Node/WASM. The manifest SHA-256
  is `8c0f2b17cb56dddaf23d12b4fb00bb2a46c6d1567e03a864186738f3a2bf52d2`.
  This hash and the page inventory record the pre-recovery baseline.

## Page inventory

Definition counts include only positive Sri Lanka or Jaffna evidence.

| Title and source revision | Category | Exact open lookup packs | Regional evidence |
| --- | --- | --- | --- |
| [காவு](https://en.wiktionary.org/wiki/Special:PermanentLink/83934392) | Sri Lankan Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [கதை](https://en.wiktionary.org/wiki/Special:PermanentLink/88619812) | Sri Lankan Tamil | `core`, `regional` | 1 in regional |
| [கக்கூசு](https://en.wiktionary.org/wiki/Special:PermanentLink/95724171) | Sri Lankan Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [கலவை](https://en.wiktionary.org/wiki/Special:PermanentLink/95726380) | Sri Lankan Tamil | `regional` | 1 in regional |
| [கந்தோர்](https://en.wiktionary.org/wiki/Special:PermanentLink/95730861) | Sri Lankan Tamil | None | 1 missing |
| [கலாநிதி](https://en.wiktionary.org/wiki/Special:PermanentLink/95730863) | Sri Lankan Tamil | `core`, `ta_wiktionary` | 1 missing |
| [அயல்](https://en.wiktionary.org/wiki/Special:PermanentLink/95727207) | Sri Lankan Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [உவன்](https://en.wiktionary.org/wiki/Special:PermanentLink/95727247) | Sri Lankan Tamil | `core` | Negated qualifier only |
| [ஓம்படு](https://en.wiktionary.org/wiki/Special:PermanentLink/95727659) | Sri Lankan Tamil | `regional` | 1 in regional |
| [ஓம்](https://en.wiktionary.org/wiki/Special:PermanentLink/89252625) | Sri Lankan Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [உ-](https://en.wiktionary.org/wiki/Special:PermanentLink/95727724) | Sri Lankan Tamil | None | Negated qualifier only |
| [அவா](https://en.wiktionary.org/wiki/Special:PermanentLink/88258490) | Sri Lankan Tamil | `core`, `regional`, `ta_wiktionary` | 2 in regional |
| [உடுப்பு](https://en.wiktionary.org/wiki/Special:PermanentLink/95727828) | Sri Lankan Tamil | `core`, `ta_wiktionary` | Negated qualifier only |
| [இளந்தாரி](https://en.wiktionary.org/wiki/Special:PermanentLink/95727891) | Sri Lankan Tamil | `regional` | 1 in regional |
| [கெண்டை](https://en.wiktionary.org/wiki/Special:PermanentLink/95727901) | Sri Lankan Tamil | `core`, `regional` | 1 in regional |
| [உவர்](https://en.wiktionary.org/wiki/Special:PermanentLink/95728302) | Sri Lankan Tamil | `core`, `ta_wiktionary` | Negated qualifier only |
| [உது](https://en.wiktionary.org/wiki/Special:PermanentLink/95728303) | Sri Lankan Tamil | `core` | Negated qualifier only |
| [உவள்](https://en.wiktionary.org/wiki/Special:PermanentLink/95728304) | Sri Lankan Tamil | `core`, `ta_wiktionary` | Negated qualifier only |
| [உந்த](https://en.wiktionary.org/wiki/Special:PermanentLink/95728305) | Sri Lankan Tamil | `core`, `ta_wiktionary` | Negated qualifier only |
| [குசினி](https://en.wiktionary.org/wiki/Special:PermanentLink/95728395) | Sri Lankan Tamil | `regional` | 1 in regional |
| [கச்சான்](https://en.wiktionary.org/wiki/Special:PermanentLink/89727827) | Sri Lankan Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [உவை](https://en.wiktionary.org/wiki/Special:PermanentLink/95729195) | Sri Lankan Tamil | `core`, `ta_wiktionary` | Negated qualifier only |
| [காப்புறுதி](https://en.wiktionary.org/wiki/Special:PermanentLink/95731394) | Sri Lankan Tamil | `regional` | 1 in regional |
| [இவா](https://en.wiktionary.org/wiki/Special:PermanentLink/89757281) | Sri Lankan Tamil | `regional` | 2 in regional |
| [எவா](https://en.wiktionary.org/wiki/Special:PermanentLink/89757286) | Sri Lankan Tamil | `regional` | 1 in regional |
| [சர்க்கரை](https://en.wiktionary.org/wiki/Special:PermanentLink/95723093) | Sri Lankan Tamil | `regional` | 1 in regional |
| [தள்ளு](https://en.wiktionary.org/wiki/Special:PermanentLink/95726220) | Sri Lankan Tamil | `core`, `regional` | 1 in regional |
| [தவறணை](https://en.wiktionary.org/wiki/Special:PermanentLink/95730860) | Sri Lankan Tamil | None | 1 missing |
| [துறப்பு](https://en.wiktionary.org/wiki/Special:PermanentLink/95727038) | Sri Lankan Tamil | `core`, `ta_wiktionary` | SL alternative form (line 23) |
| [நத்தார்](https://en.wiktionary.org/wiki/Special:PermanentLink/95730908) | Sri Lankan Tamil | `regional` | 1 in regional |
| [கொக்கிஸ்](https://en.wiktionary.org/wiki/Special:PermanentLink/88261158) | Sri Lankan Tamil | `regional` | 1 in regional |
| [சத்தி](https://en.wiktionary.org/wiki/Special:PermanentLink/95727147) | Sri Lankan Tamil | `regional` | 3 in regional |
| [சொட்டு](https://en.wiktionary.org/wiki/Special:PermanentLink/95730958) | Sri Lankan Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [சதம்](https://en.wiktionary.org/wiki/Special:PermanentLink/95727646) | Sri Lankan Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [சுண்டு](https://en.wiktionary.org/wiki/Special:PermanentLink/95727667) | Sri Lankan Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [சுண்டல்](https://en.wiktionary.org/wiki/Special:PermanentLink/90102967) | Sri Lankan Tamil | `regional` | 1 in regional |
| [கோடு](https://en.wiktionary.org/wiki/Special:PermanentLink/95727819) | Sri Lankan Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [தோடு](https://en.wiktionary.org/wiki/Special:PermanentLink/95727933) | Sri Lankan Tamil | `regional` | 2 in regional |
| [சித்தி](https://en.wiktionary.org/wiki/Special:PermanentLink/95728199) | Sri Lankan Tamil | `core`, `regional` | 1 in regional |
| [கொடுப்பு](https://en.wiktionary.org/wiki/Special:PermanentLink/95731083) | Sri Lankan Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [துவாய்](https://en.wiktionary.org/wiki/Special:PermanentLink/84133570) | Sri Lankan Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [திறப்பு](https://en.wiktionary.org/wiki/Special:PermanentLink/95728403) | Sri Lankan Tamil | `regional` | 2 in regional |
| [சோனகர்](https://en.wiktionary.org/wiki/Special:PermanentLink/95728447) | Sri Lankan Tamil | `regional` | 2 in regional |
| [தம்பிரான்](https://en.wiktionary.org/wiki/Special:PermanentLink/85086550) | Sri Lankan Tamil | `names_taxa` | 5 in names_taxa |
| [கொத்து](https://en.wiktionary.org/wiki/Special:PermanentLink/95728627) | Sri Lankan Tamil | `core`, `regional` | 1 in regional |
| [சில்லு](https://en.wiktionary.org/wiki/Special:PermanentLink/95728817) | Sri Lankan Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [சொக்கு](https://en.wiktionary.org/wiki/Special:PermanentLink/95729447) | Sri Lankan Tamil | `core`, `regional`, `ta_wiktionary` | 2 in regional |
| [சக](https://en.wiktionary.org/wiki/Special:PermanentLink/95731462) | Sri Lankan Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [தேத்தண்ணீர்](https://en.wiktionary.org/wiki/Special:PermanentLink/95729859) | Sri Lankan Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [தேன் பூச்சி](https://en.wiktionary.org/wiki/Special:PermanentLink/95731530) | Sri Lankan Tamil | `regional` | 1 in regional |
| [முலையூட்டி](https://en.wiktionary.org/wiki/Special:PermanentLink/88604181) | Sri Lankan Tamil | `regional` | 1 in regional |
| [முரசு](https://en.wiktionary.org/wiki/Special:PermanentLink/83940759) | Sri Lankan Tamil | `regional` | 1 in regional |
| [வேளாண்மை](https://en.wiktionary.org/wiki/Special:PermanentLink/95724571) | Sri Lankan Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [பறை](https://en.wiktionary.org/wiki/Special:PermanentLink/95725893) | Sri Lankan Tamil | `core` | Negated qualifier only |
| [மாருதி](https://en.wiktionary.org/wiki/Special:PermanentLink/83953186) | Sri Lankan Tamil | `names_taxa`, `ta_wiktionary` | 1 in names_taxa |
| [பகடி](https://en.wiktionary.org/wiki/Special:PermanentLink/95681898) | Sri Lankan Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [நித்திரை](https://en.wiktionary.org/wiki/Special:PermanentLink/95726531) | Sri Lankan Tamil | `core`, `ta_wiktionary` | Negated qualifier only |
| [வாசி](https://en.wiktionary.org/wiki/Special:PermanentLink/95727077) | Sri Lankan Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [நூதனசாலை](https://en.wiktionary.org/wiki/Special:PermanentLink/95730921) | Sri Lankan Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [பிரயோஜனம்](https://en.wiktionary.org/wiki/Special:PermanentLink/95730965) | Sri Lankan Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [நாட்டாமை](https://en.wiktionary.org/wiki/Special:PermanentLink/89963552) | Sri Lankan Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [மணை](https://en.wiktionary.org/wiki/Special:PermanentLink/95727889) | Sri Lankan Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [நொண்டி](https://en.wiktionary.org/wiki/Special:PermanentLink/95837189) | Sri Lankan Tamil | `core`, `regional` | 1 in regional |
| [பொடி](https://en.wiktionary.org/wiki/Special:PermanentLink/95727922) | Sri Lankan Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [வடிவு](https://en.wiktionary.org/wiki/Special:PermanentLink/95728105) | Sri Lankan Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [நுளம்பு](https://en.wiktionary.org/wiki/Special:PermanentLink/95728214) | Sri Lankan Tamil | `regional`, `ta_wiktionary` | 2 in regional |
| [பாண்](https://en.wiktionary.org/wiki/Special:PermanentLink/95728397) | Sri Lankan Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [நாகதம்பிரான்](https://en.wiktionary.org/wiki/Special:PermanentLink/91456254) | Sri Lankan Tamil | `names_taxa` | 1 in names_taxa |
| [மரக்கறி](https://en.wiktionary.org/wiki/Special:PermanentLink/95729406) | Sri Lankan Tamil | `regional`, `ta_wiktionary` | 2 in regional |
| [வலு](https://en.wiktionary.org/wiki/Special:PermanentLink/95729407) | Sri Lankan Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [வயிற்றோட்டம்](https://en.wiktionary.org/wiki/Special:PermanentLink/95729768) | Sri Lankan Tamil | `regional` | 1 in regional |
| [நுணுக்குக்காட்டி](https://en.wiktionary.org/wiki/Special:PermanentLink/95731562) | Sri Lankan Tamil | `regional` | 1 in regional |
| [மறியல்](https://en.wiktionary.org/wiki/Special:PermanentLink/95730063) | Sri Lankan Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [வினாகிரி](https://en.wiktionary.org/wiki/Special:PermanentLink/89736760) | Sri Lankan Tamil | `regional` | 1 in regional |
| [பின்னேரம்](https://en.wiktionary.org/wiki/Special:PermanentLink/95730152) | Sri Lankan Tamil | `regional` | 1 in regional |
| [நாங்கள்](https://en.wiktionary.org/wiki/Special:PermanentLink/95723252) | Jaffna Tamil | `core`, `ta_wiktionary` | JAFFNA synonym (line 20) |
| [கோளாறு](https://en.wiktionary.org/wiki/Special:PermanentLink/95724488) | Jaffna Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [சிவிங்கி](https://en.wiktionary.org/wiki/Special:PermanentLink/95726307) | Jaffna Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [எம்](https://en.wiktionary.org/wiki/Special:PermanentLink/95731038) | Jaffna Tamil | `ta_wiktionary` | JAFFNA synonym (line 17) |
| [தெளி](https://en.wiktionary.org/wiki/Special:PermanentLink/95728074) | Jaffna Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [ஒதுங்கு](https://en.wiktionary.org/wiki/Special:PermanentLink/95728100) | Jaffna Tamil | `regional` | 2 in regional |
| [தகடு](https://en.wiktionary.org/wiki/Special:PermanentLink/95728131) | Jaffna Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [சூழ்](https://en.wiktionary.org/wiki/Special:PermanentLink/95728137) | Jaffna Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [பூஞ்சல்](https://en.wiktionary.org/wiki/Special:PermanentLink/83421419) | Jaffna Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [புணர்](https://en.wiktionary.org/wiki/Special:PermanentLink/95728152) | Jaffna Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [சொருணை](https://en.wiktionary.org/wiki/Special:PermanentLink/95730597) | Jaffna Tamil | `ta_wiktionary` | JAFFNA alternative form (line 9) |
| [அடக்கம்](https://en.wiktionary.org/wiki/Special:PermanentLink/95728187) | Jaffna Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [சுழி](https://en.wiktionary.org/wiki/Special:PermanentLink/95728233) | Jaffna Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [பற்று](https://en.wiktionary.org/wiki/Special:PermanentLink/95728234) | Jaffna Tamil | `core`, `regional`, `ta_wiktionary` | 1 in regional |
| [இழை](https://en.wiktionary.org/wiki/Special:PermanentLink/95728272) | Jaffna Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [மிலேச்சன்](https://en.wiktionary.org/wiki/Special:PermanentLink/95728297) | Jaffna Tamil | `regional`, `ta_wiktionary` | 2 in regional |
| [சொரி](https://en.wiktionary.org/wiki/Special:PermanentLink/84133497) | Jaffna Tamil | `core`, `regional` | 1 in regional |
| [தடம்](https://en.wiktionary.org/wiki/Special:PermanentLink/84133523) | Jaffna Tamil | `core`, `regional`, `ta_wiktionary` | 2 in regional |
| [பெட்டை](https://en.wiktionary.org/wiki/Special:PermanentLink/95728389) | Jaffna Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [அலவாங்கு](https://en.wiktionary.org/wiki/Special:PermanentLink/84133174) | Jaffna Tamil | `regional` | 1 in regional |
| [கதிரை](https://en.wiktionary.org/wiki/Special:PermanentLink/95728394) | Jaffna Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [கோப்பி](https://en.wiktionary.org/wiki/Special:PermanentLink/95728399) | Jaffna Tamil | `ta_wiktionary` | JAFFNA alternative form (line 9) |
| [செய்கை](https://en.wiktionary.org/wiki/Special:PermanentLink/95728534) | Jaffna Tamil | `regional` | 2 in regional |
| [பெயர்த்தி](https://en.wiktionary.org/wiki/Special:PermanentLink/95728867) | Jaffna Tamil | `regional`, `ta_wiktionary` | 1 in regional |
| [பேத்தி](https://en.wiktionary.org/wiki/Special:PermanentLink/95731211) | Jaffna Tamil | `regional` | 1 in regional |
