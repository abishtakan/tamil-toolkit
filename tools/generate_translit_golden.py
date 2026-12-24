"""Generate deterministic Phase 8 golden vectors (tests/golden/translit_v01.jsonl)."""

import argparse
import json
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "tests/golden/translit_v01.jsonl"
SOURCE = "Phase 8 tamil-translit v0.1 contract; docs/specs/translit-v0.1.md"
ISO_SOURCE = (
    "ISO 15919 colon separator: A. P. Stone, How to use ISO 15919, Notes (2002); "
    "https://web.archive.org/web/20110513235759id_/http://homepage.ntlworld.com/stone-catend/trinotes.htm"
)
ITRANS_SOURCE = (
    "ITRANS 5.3 TRANS.TXT, use _ to break lexical scans; https://sources.debian.org/src/itrans/5.3-6/TRANS.TXT/"
)
T99_SOURCE = "TamilNet 99 Annexure II keystroke rules; http://www.tamilvu.org/Tamilnet99/annex2.htm"
SURATHA_SOURCE = (
    "Suratha Bamini keyboard, Keyman thamizha_bamini 2.2.2 (MIT); "
    "https://github.com/keymanapp/keyboards/blob/master/release/t/thamizha_bamini/source/thamizha_bamini.kmn"
)
BAMINI_SOURCE = "Bamini key table lexicon/bamini.toml (bamini-v1); docs/specs/codec-v0.1.md"


def row(identifier, op, inp, expected, tags, *, error=False, source=SOURCE):
    obj = {
        "id": identifier,
        "op": op,
        "input": inp,
        "expected_error" if error else "expected": expected,
        "dialect": "COMMON",
        "tags": ["translit", *tags],
        "source": source,
    }
    return json.dumps(obj, ensure_ascii=True, separators=(",", ":"))


def render() -> str:
    data = tomllib.loads((ROOT / "lexicon/translit.toml").read_text(encoding="utf-8"))
    lines = []

    # 1. Scholarly bidirectional tests for all 4 schemes
    scholarly = [
        ("iso-15919", "iso_15919"),
        ("madras-lexicon", "madras_lexicon"),
        ("itrans", "itrans"),
        ("harvard-kyoto", "harvard_kyoto"),
    ]
    for scheme_id, field in scholarly:
        slug = scheme_id.replace("-", "_")
        # All 12 vowels
        for idx, v in enumerate(data["vowels"]):
            ta, lat = v["independent"], v[field]
            lines.append(row(f"tr_{slug}_v{idx:02}_to_lat", "transliterate", {"text": ta, "scheme": scheme_id, "direction": "to_latin"}, lat, [slug, "vowel"]))
            lines.append(row(f"tr_{slug}_v{idx:02}_to_ta", "transliterate", {"text": lat, "scheme": scheme_id, "direction": "to_tamil"}, ta, [slug, "vowel"]))
        # Aytham
        ay_ta, ay_lat = data["aytham"], data["aytham_tokens"][field]
        lines.append(row(f"tr_{slug}_aytham_to_lat", "transliterate", {"text": ay_ta, "scheme": scheme_id, "direction": "to_latin"}, ay_lat, [slug, "aytham"]))
        lines.append(row(f"tr_{slug}_aytham_to_ta", "transliterate", {"text": ay_lat, "scheme": scheme_id, "direction": "to_tamil"}, ay_ta, [slug, "aytham"]))
        # All 23 consonants (inherent a + mei)
        for idx, c in enumerate(data["consonants"]):
            ta, lat = c["tamil"], c[field]
            lines.append(row(f"tr_{slug}_c{idx:02}_to_lat", "transliterate", {"text": ta, "scheme": scheme_id, "direction": "to_latin"}, lat + "a", [slug, "consonant"]))
            lines.append(row(f"tr_{slug}_c{idx:02}_to_ta", "transliterate", {"text": lat + "a", "scheme": scheme_id, "direction": "to_tamil"}, ta, [slug, "consonant"]))
            ta_m = ta + "\u0BCD"
            lines.append(row(f"tr_{slug}_m{idx:02}_to_lat", "transliterate", {"text": ta_m, "scheme": scheme_id, "direction": "to_latin"}, lat, [slug, "mei"]))
            lines.append(row(f"tr_{slug}_m{idx:02}_to_ta", "transliterate", {"text": lat, "scheme": scheme_id, "direction": "to_tamil"}, ta_m, [slug, "mei"]))

    # Phrase checks for scholarly schemes
    phrase_cases = [
        ("iso_tamil", "iso-15919", "\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD", "tami\u1E3B"),
        ("iso_vanakkam", "iso-15919", "\u0BB5\u0BA3\u0B95\u0BCD\u0B95\u0BAE\u0BCD", "va\u1E47akkam"),
        ("iso_kural", "iso-15919", "\u0BA4\u0BBF\u0BB0\u0BC1\u0B95\u0BCD\u0B95\u0BC1\u0BB1\u0BB3\u0BCD", "tirukku\u1E5Fa\u1E37"),
        ("mtl_tamil", "madras-lexicon", "\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD", "tami\u1E3B"),
        ("mtl_aytham", "madras-lexicon", "\u0B8E\u0B83\u0B95\u0BC1", "e\u1E25ku"),
        ("itrans_tamil", "itrans", "\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD", "tamizh"),
        ("itrans_vanakkam", "itrans", "\u0BB5\u0BA3\u0B95\u0BCD\u0B95\u0BAE\u0BCD", "vaNakkam"),
        ("hk_tamil", "harvard-kyoto", "\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD", "tamiZ"),
        ("hk_vanakkam", "harvard-kyoto", "\u0BB5\u0BA3\u0B95\u0BCD\u0B95\u0BAE\u0BCD", "vaNakkam"),
    ]
    for tag, scheme_id, ta, lat in phrase_cases:
        lines.append(row(f"tr_phrase_{tag}_to_lat", "transliterate", {"text": ta, "scheme": scheme_id, "direction": "to_latin"}, lat, ["phrase"]))
        lines.append(row(f"tr_phrase_{tag}_to_ta", "transliterate", {"text": lat, "scheme": scheme_id, "direction": "to_tamil"}, ta, ["phrase"]))

    # Adjacent letters whose tokens would merge: separated where the scheme has a sourced
    # separator, merged where it has none.
    separator_cases = [
        ("iso_a_i", "iso-15919", "\u0B85\u0B87\u0B85\u0BA4\u0BBF\u0BAE\u0BC1\u0B95", "a:iatimuka", ISO_SOURCE),
        ("iso_a_u", "iso-15919", "\u0B95\u0B89", "ka:u", ISO_SOURCE),
        ("iso_mei_vowel", "iso-15919", "\u0B8E\u0BAE\u0BCD\u0B8E\u0BB2\u0BCD\u0B8F", "em:el:\u0113", ISO_SOURCE),
        ("iso_literal", "iso-15919", "\u0BAA\u0BC6\u0BAF\u0BB0\u0BCD:\u0B85\u0BB0\u0BC1\u0BA3\u0BCD", "peyar::aru\u1E47", ISO_SOURCE),
        ("iso_plain_colon", "iso-15919", "\u0BAE\u0BA3\u0BBF: 10:30", "ma\u1E47i: 10:30", ISO_SOURCE),
        ("itrans_a_ii", "itrans", "\u0B95\u0B88", "ka_ii", ITRANS_SOURCE),
        ("itrans_i_i", "itrans", "\u0BAA\u0BBF\u0B87", "pi_i", ITRANS_SOURCE),
        ("itrans_mei_vowel", "itrans", "\u0B8E\u0BAE\u0BCD\u0B8E\u0BB2\u0BCD\u0B8F", "em_el_E", ITRANS_SOURCE),
        ("itrans_s_h", "itrans", "\u0B87\u0BB8\u0BCD\u0BB9\u0BBE\u0B95\u0BCD", "is_haak", ITRANS_SOURCE),
        ("itrans_literal", "itrans", "\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD_\u0B85\u0B95\u0BB0\u0BBE\u0BA4\u0BBF", "tamizh__akaraati", ITRANS_SOURCE),
        ("itrans_plain_underscore", "itrans", "\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD_\u0BAE\u0BCA\u0BB4\u0BBF", "tamizh_mozhi", ITRANS_SOURCE),
    ]
    for tag, scheme_id, ta, lat, source in separator_cases:
        lines.append(row(f"tr_separator_{tag}_to_lat", "transliterate", {"text": ta, "scheme": scheme_id, "direction": "to_latin"}, lat, ["separator"], source=source))
        lines.append(row(f"tr_separator_{tag}_to_ta", "transliterate", {"text": lat, "scheme": scheme_id, "direction": "to_tamil"}, ta, ["separator"], source=source))
    for scheme_id in ("madras-lexicon", "harvard-kyoto"):
        slug = scheme_id.replace("-", "_")
        lines.append(row(f"tr_separator_none_{slug}_to_lat", "transliterate", {"text": "\u0BAE\u0B87", "scheme": scheme_id, "direction": "to_latin"}, "mai", ["separator"]))
        lines.append(row(f"tr_separator_none_{slug}_to_ta", "transliterate", {"text": "mai", "scheme": scheme_id, "direction": "to_tamil"}, "\u0BAE\u0BC8", ["separator"]))

    # 2. Tamil99 keyboard layout (stateful: vowel signs, pulli, gemination, homorganic nasal+stop)
    t99_cases = [
        ("tamil", "lks/f", "\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD"),
        ("vanakkam", "vphhkf", "\u0BB5\u0BA3\u0B95\u0BCD\u0B95\u0BAE\u0BCD"),
        ("amma", "akkq", "\u0B85\u0BAE\u0BCD\u0BAE\u0BBE"),
        ("nangai", ";bhgr", "\u0BA8\u0B99\u0BCD\u0B95\u0BC6\u0B90" if False else "\u0BA8\u0B99\u0BCD\u0B95\u0BC6\u0B90"),
        ("kaka_explicit_a", "hah", "\u0B95\u0B95"),
        ("homorganic_nt", ";l", "\u0BA8\u0BCD\u0BA4"),
        ("homorganic_ng", "bh", "\u0B99\u0BCD\u0B95"),
        ("homorganic_mp", "kj", "\u0BAE\u0BCD\u0BAA"),
        ("sri_ksha", "Y T", "\u0BB8\u0BCD\u0BB0\u0BC0 \u0B95\u0BCD\u0BB7"),
    ]
    # Remove unused placeholder and keep clean verified Tamil99 words
    t99_cases = [
        ("tamil", "lks/f", "\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD"),
        ("vanakkam", "vphhkf", "\u0BB5\u0BA3\u0B95\u0BCD\u0B95\u0BAE\u0BCD"),
        ("amma", "akkq", "\u0B85\u0BAE\u0BCD\u0BAE\u0BBE"),
        ("kaka_explicit_a", "hah", "\u0B95\u0B95"),
        ("homorganic_nt", ";l", "\u0BA8\u0BCD\u0BA4"),
        ("homorganic_ng", "bh", "\u0B99\u0BCD\u0B95"),
        ("homorganic_mp", "kj", "\u0BAE\u0BCD\u0BAA"),
        ("homorganic_nr", "iu", "\u0BA9\u0BCD\u0BB1"),
        ("sri_ksha", "Y T", "\u0BB8\u0BCD\u0BB0\u0BC0 \u0B95\u0BCD\u0BB7"),
    ]
    for tag, keys, expected in t99_cases:
        lines.append(row(f"tr_t99_{tag}", "transliterate", {"text": keys, "scheme": "tamil99", "direction": "to_tamil"}, expected, ["tamil99"]))
    # Official keystroke rules: ksha is a consonant symbol (rule 1), and the automatic pulli
    # rests for one stroke (rules 5 to 7).
    t99_rule_cases = [
        ("rule3_ksha_i", 3, "jTs", "\u0BAA\u0B95\u0BCD\u0BB7\u0BBF"),
        ("rule3_ksha_aa", 3, "Tq", "\u0B95\u0BCD\u0BB7\u0BBE"),
        ("rule4_ksha_twice", 4, "TT", "\u0B95\u0BCD\u0BB7\u0BCD\u0B95\u0BCD\u0BB7"),
        ("rule5_three", 5, "hhh", "\u0B95\u0BCD\u0B95\u0B95"),
        ("rule5_four", 5, "hhhh", "\u0B95\u0BCD\u0B95\u0B95\u0BCD\u0B95"),
        ("rule6_ksha_a", 6, "Ta", "\u0B95\u0BCD\u0BB7"),
        ("rule6_delink", 6, "hahh", "\u0B95\u0B95\u0BCD\u0B95"),
        ("rule7_three", 7, ";ll", "\u0BA8\u0BCD\u0BA4\u0BA4"),
        ("rule7_four", 7, ";lll", "\u0BA8\u0BCD\u0BA4\u0BA4\u0BCD\u0BA4"),
        ("rule7_sangakaalam", 7, "[bhhqnkf", "\u0B9A\u0B99\u0BCD\u0B95\u0B95\u0BBE\u0BB2\u0BAE\u0BCD"),
        ("rule8_sri_vowel", 8, "Ys", "\u0BB8\u0BCD\u0BB0\u0BC0\u0B87"),
    ]
    for tag, rule, keys, expected in t99_rule_cases:
        lines.append(row(f"tr_t99_{tag}", "transliterate", {"text": keys, "scheme": "tamil99", "direction": "to_tamil"}, expected, ["tamil99"], source=f"{T99_SOURCE} (rule {rule})"))

    # 3. Anjal phonetic input
    anjal_cases = [
        ("tamil", "thamizh", "\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD"),
        ("vanakkam", "vaNakkam", "\u0BB5\u0BA3\u0B95\u0BCD\u0B95\u0BAE\u0BCD"),
        ("nandri", "nanRi", "\u0BA8\u0BA9\u0BCD\u0BB1\u0BBF"),
        ("chennai", "chennai", "\u0B9A\u0BC6\u0BA9\u0BCD\u0BA9\u0BC8"),
        ("amma", "ammaa", "\u0B85\u0BAE\u0BCD\u0BAE\u0BBE"),
        ("thanga", "thanga", "\u0BA4\u0B99\u0BCD\u0B95"),
        ("se_ca", "se", "\u0B9A\u0BC6"),
        ("grantha_se", "Se", "\u0BB8\u0BC6"),
        ("selvam", "selvam", "\u0B9A\u0BC6\u0BB2\u0BCD\u0BB5\u0BAE\u0BCD"),
        ("sennai", "sennai", "\u0B9A\u0BC6\u0BA9\u0BCD\u0BA9\u0BC8"),
        ("see_ee", "see", "\u0B9A\u0BC7"),
        ("soo_oo", "soo", "\u0B9A\u0BCB"),
        ("nandri_ndr", "nandri", "\u0BA8\u0BA9\u0BCD\u0BB1\u0BBF"),
        ("kandu_nd", "kandu", "\u0B95\u0BA3\u0BCD\u0B9F\u0BC1"),
        ("vantu_nt", "vantu", "\u0BB5\u0BA8\u0BCD\u0BA4\u0BC1"),
        ("manjjal_njj", "manjjaL", "\u0BAE\u0B9E\u0BCD\u0B9A\u0BB3\u0BCD"),
        ("konjam_nj", "konjam", "\u0B95\u0BCA\u0B9E\u0BCD\u0B9A\u0BAE\u0BCD"),
        ("laxmi_x", "laxmi", "\u0BB2\u0B95\u0BCD\u0BB7\u0BCD\u0BAE\u0BBF"),
        ("thamizh_cap", "Thamizh", "\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD"),
        ("sri_cap", "Sri", "\u0BB8\u0BCD\u0BB0\u0BC0"),
        ("wanakkam_w", "wanakkam", "\u0BA8\u0BA9\u0B95\u0BCD\u0B95\u0BAE\u0BCD"),
        ("mawnam_w", "mawnam", "\u0BAE\u0BA8\u0BCD\u0BA9\u0BAE\u0BCD"),
        ("maaw_upper", "maaW", "\u0BAE\u0BBE\u0BA9\u0BCD"),
        ("vettri_ttr", "vettri", "\u0BB5\u0BC6\u0BB1\u0BCD\u0BB1\u0BBF"),
        ("kaarru_rr", "kaarru", "\u0B95\u0BBE\u0BB1\u0BCD\u0BB1\u0BC1"),
    ]
    for tag, keys, expected in anjal_cases:
        lines.append(row(f"tr_anjal_{tag}", "transliterate", {"text": keys, "scheme": "anjal-phonetic", "direction": "to_tamil"}, expected, ["anjal_phonetic"]))

    # 4. Suratha Bamini live keystroke input
    bamini_cases = [
        ("tamil", "jkpo;", "\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD"),
        ("ko_kombu", "nfh", "\u0B95\u0BCA"),
        ("koo_kombu", "Nfh", "\u0B95\u0BCB"),
        ("kai_kombu", "if", "\u0B95\u0BC8"),
        ("kau_kombu", "nfs", "\u0B95\u0BCC"),
        ("amma", "mk;kh", "\u0B85\u0BAE\u0BCD\u0BAE\u0BBE"),
    ]
    for tag, keys, expected in bamini_cases:
        lines.append(row(f"tr_suratha_{tag}", "transliterate", {"text": keys, "scheme": "suratha-bamini", "direction": "to_tamil"}, expected, ["suratha_bamini"]))
    suratha_layout_cases = [
        ("uu_keys", "$ % & ^ #", "\u0B95\u0BC2 \u0BAE\u0BC2 \u0BB0\u0BC2 \u0B9F\u0BC2 \u0B9A\u0BC2", SURATHA_SOURCE),
        ("tta_i_ii", "b B", "\u0B9F\u0BBF \u0B9F\u0BC0", SURATHA_SOURCE),
        ("uu_suffixes", "G+ J} Sh", "\u0BAA\u0BC2 \u0BA4\u0BC2 \u0BB3\u0BC2", SURATHA_SOURCE),
        ("aytham_and_ra", "/ H", "\u0B83 \u0BB0\u0BCD", SURATHA_SOURCE),
        ("aa_as_ra", "mth; ghhp Fh;", "\u0B85\u0BB5\u0BB0\u0BCD \u0BAA\u0BBE\u0BB0\u0BBF \u0B95\u0BC1\u0BB0\u0BCD", SURATHA_SOURCE),
        ("punctuation", "> @ |", ", ; '", SURATHA_SOURCE),
        ("sri", "=", "\u0BB8\u0BCD\u0BB0\u0BC0", BAMINI_SOURCE),
        ("grantha_u_uu", "[{ [_ `{ `_", "\u0B9C\u0BC1 \u0B9C\u0BC2 \u0BB9\u0BC1 \u0BB9\u0BC2", BAMINI_SOURCE),
        ("au_vowel", "xsit", "\u0B94\u0BB5\u0BC8", SURATHA_SOURCE),
        ("la_after_o", "xsp", "\u0B92\u0BB3\u0BBF", SURATHA_SOURCE),
        ("la_veli", "ntsp", "\u0BB5\u0BC6\u0BB3\u0BBF", SURATHA_SOURCE),
        ("la_velli", "nts;sp", "\u0BB5\u0BC6\u0BB3\u0BCD\u0BB3\u0BBF", SURATHA_SOURCE),
        ("au_gauravu", "nfsuT", "\u0B95\u0BCC\u0BB0\u0BB5\u0BC1", SURATHA_SOURCE),
    ]
    for tag, keys, expected, source in suratha_layout_cases:
        lines.append(row(f"tr_suratha_{tag}", "transliterate", {"text": keys, "scheme": "suratha-bamini", "direction": "to_tamil"}, expected, ["suratha_bamini"], source=source))

    # 5. Phonetic / Tanglish v1 (to_tamil + readable to_latin)
    phonetic_cases = [
        ("tamizh", "thamizh", "\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD"),
        ("vanakkam", "vaNakkam", "\u0BB5\u0BA3\u0B95\u0BCD\u0B95\u0BAE\u0BCD"),
        ("chennai", "chennai", "\u0B9A\u0BC6\u0BA9\u0BCD\u0BA9\u0BC8"),
        ("namaskaram", "namaskaaram", "\u0BA8\u0BAE\u0BB8\u0BCD\u0B95\u0BBE\u0BB0\u0BAE\u0BCD"),
        ("se_ca", "se", "\u0B9A\u0BC6"),
        ("grantha_se", "Se", "\u0BB8\u0BC6"),
        ("selvam", "selvam", "\u0B9A\u0BC6\u0BB2\u0BCD\u0BB5\u0BAE\u0BCD"),
        ("sennai", "sennai", "\u0B9A\u0BC6\u0BA9\u0BCD\u0BA9\u0BC8"),
        ("see_ii", "see", "\u0B9A\u0BC0"),
        ("soo_uu", "soo", "\u0B9A\u0BC2"),
        ("nandri_ndr", "nandri", "\u0BA8\u0BA9\u0BCD\u0BB1\u0BBF"),
        ("kandu_nd", "kandu", "\u0B95\u0BA3\u0BCD\u0B9F\u0BC1"),
        ("vantu_nt", "vantu", "\u0BB5\u0BA8\u0BCD\u0BA4\u0BC1"),
        ("manjjal_njj", "manjjaL", "\u0BAE\u0B9E\u0BCD\u0B9A\u0BB3\u0BCD"),
        ("konjam_nj", "konjam", "\u0B95\u0BCA\u0B9E\u0BCD\u0B9A\u0BAE\u0BCD"),
        ("laxmi_x", "laxmi", "\u0BB2\u0B95\u0BCD\u0BB7\u0BCD\u0BAE\u0BBF"),
        ("thamizh_cap", "Thamizh", "\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD"),
        ("sri_cap", "Sri", "\u0BB8\u0BCD\u0BB0\u0BC0"),
        ("vettri_ttr", "vettri", "\u0BB5\u0BC6\u0BB1\u0BCD\u0BB1\u0BBF"),
        ("kaarru_rr", "kaarru", "\u0B95\u0BBE\u0BB1\u0BCD\u0BB1\u0BC1"),
    ]
    for tag, keys, expected in phonetic_cases:
        lines.append(row(f"tr_phonetic_{tag}_to_ta", "transliterate", {"text": keys, "scheme": "phonetic-v1", "direction": "to_tamil"}, expected, ["phonetic_v1"]))
    lines.append(row("tr_phonetic_tamil_to_lat", "transliterate", {"text": "\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD", "scheme": "phonetic-v1", "direction": "to_latin"}, "thamizh", ["phonetic_v1"]))
    lines.append(row("tr_phonetic_nandri_to_lat", "transliterate", {"text": "\u0BA8\u0BA9\u0BCD\u0BB1\u0BBF", "scheme": "phonetic-v1", "direction": "to_latin"}, "nanRi", ["phonetic_v1"]))
    lines.append(row("tr_phonetic_vanthu_to_lat", "transliterate", {"text": "\u0BB5\u0BA8\u0BCD\u0BA4\u0BC1", "scheme": "phonetic-v1", "direction": "to_latin"}, "vanthu", ["phonetic_v1"]))

    # 5b. Phonotactic Mayangoli suggestion candidates
    suggest_cases = [
        ("vanakkam", "phonetic-v1", 5, ["\u0BB5\u0BA9\u0B95\u0BCD\u0B95\u0BAE\u0BCD", "\u0BB5\u0BA3\u0B95\u0BCD\u0B95\u0BAE\u0BCD"]),
        ("malai", "phonetic-v1", 5, ["\u0BAE\u0BB2\u0BC8", "\u0BAE\u0BB4\u0BC8", "\u0BAE\u0BB3\u0BC8"]),
        ("manam", "phonetic-v1", 5, ["\u0BAE\u0BA9\u0BAE\u0BCD", "\u0BAE\u0BA3\u0BAE\u0BCD"]),
        ("karai", "phonetic-v1", 5, ["\u0B95\u0BB0\u0BC8", "\u0B95\u0BB1\u0BC8"]),
        ("palli", "phonetic-v1", 5, ["\u0BAA\u0BB2\u0BCD\u0BB2\u0BBF", "\u0BAA\u0BB3\u0BCD\u0BB3\u0BBF"]),
        ("anna", "phonetic-v1", 5, ["\u0B85\u0BA9\u0BCD\u0BA9", "\u0B85\u0BA3\u0BCD\u0BA3"]),
        ("tamil", "phonetic-v1", 5, ["\u0BA4\u0BAE\u0BBF\u0BB2\u0BCD", "\u0BA4\u0BAE\u0BBF\u0BB3\u0BCD", "\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD"]),
        ("avargal", "phonetic-v1", 5, ["\u0B85\u0BB5\u0BB0\u0BCD\u0B95\u0BB2\u0BCD", "\u0B85\u0BB5\u0BB0\u0BCD\u0B95\u0BB3\u0BCD", "\u0B85\u0BB5\u0BB0\u0BCD\u0B95\u0BB4\u0BCD"]),
        ("nandri", "phonetic-v1", 5, ["\u0BA8\u0BA9\u0BCD\u0BB1\u0BBF"]),
        ("anjal_vanakkam", "anjal-phonetic", 5, ["\u0BB5\u0BA9\u0B95\u0BCD\u0B95\u0BAE\u0BCD", "\u0BB5\u0BA3\u0B95\u0BCD\u0B95\u0BAE\u0BCD"]),
    ]
    suggest_texts = {
        "anjal_vanakkam": "vanakkam",
        "tamil": "thamil",
    }
    for tag, scheme_id, lim, expected in suggest_cases:
        src_text = suggest_texts.get(tag, tag)
        lines.append(row(f"tr_suggest_{tag}", "transliterate_suggest", {"text": src_text, "scheme": scheme_id, "limit": lim}, expected, ["suggest"]))

    # 6. Error contracts
    errors = [
        ("bad_scheme", {"text": "a", "scheme": "unknown", "direction": "to_tamil"}, "unsupported transliteration scheme"),
        ("bad_dir", {"text": "a", "scheme": "iso-15919", "direction": "sideways"}, "unsupported transliteration direction"),
        ("t99_reverse", {"text": "\u0BA4", "scheme": "tamil99", "direction": "to_latin"}, "reverse transliteration is not supported for keyboard layout"),
        ("anjal_reverse", {"text": "\u0BA4", "scheme": "anjal-phonetic", "direction": "to_latin"}, "reverse transliteration is not supported for keyboard layout"),
        ("suratha_reverse", {"text": "\u0BA4", "scheme": "suratha-bamini", "direction": "to_latin"}, "reverse transliteration is not supported for keyboard layout"),
        ("missing_text", {"scheme": "iso-15919", "direction": "to_tamil"}, "expected a string input"),
    ]
    for tag, inp, err in errors:
        lines.append(row(f"tr_err_{tag}", "transliterate", inp, err, ["error"], error=True))
    lines.append(row("tr_err_suggest_zero_limit", "transliterate_suggest", {"text": "vanakkam", "scheme": "phonetic-v1", "limit": 0}, "expected a positive integer limit", ["suggest", "error"], error=True))

    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    content = render()
    if args.check:
        if OUTPUT.read_text(encoding="utf-8") != content:
            raise SystemExit("translit_v01.jsonl differs; regenerate with tools/generate_translit_golden.py")
    else:
        OUTPUT.write_text(content, encoding="utf-8", newline="\n")
    print(f"{OUTPUT.name}: {len(content.splitlines())} vectors")
