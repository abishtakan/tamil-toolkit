"""The Playground's extended index must not silently lose its Wiktionary words."""
from __future__ import annotations

import gzip
import json
from pathlib import Path

import pytest

from tools import prepare_extended_lexicon as extended

ENTRY = {
    "headword": "\u0b85\u0bae\u0bcd\u0bae\u0bbe",
    "pos": "NOUN",
    "tam_defs": ["\u0ba4\u0bbe\u0baf\u0bcd"],
    "eng_trans": ["mother"],
    "pageid": 1,
    "revid": 2,
    "permalink": "https://ta.wiktionary.org/w/index.php?oldid=2",
    "history_url": "https://ta.wiktionary.org/w/index.php?action=history",
}


@pytest.fixture()
def workspace(tmp_path: Path, monkeypatch) -> Path:
    monkeypatch.setattr(extended, "TAWIKT_ENTRIES_PATH", tmp_path / "entries.jsonl.gz")
    monkeypatch.setattr(extended, "EXTENDED_DIR", tmp_path / "lexicon-extended")
    monkeypatch.setattr(extended, "build_artifacts", lambda: ({}, {"items": [], "pos": []}))
    return tmp_path


def _manifest(workspace: Path) -> dict:
    return json.loads((workspace / "lexicon-extended/manifest.json").read_text(encoding="utf-8"))


def _write_entries(workspace: Path) -> None:
    with gzip.open(workspace / "entries.jsonl.gz", "wt", encoding="utf-8") as handle:
        handle.write(json.dumps(ENTRY) + "\n")


def test_missing_entries_never_replace_a_full_index(workspace: Path) -> None:
    _write_entries(workspace)
    assert extended.prepare_extended()["tawiktionary_words"] == 1
    index = workspace / "lexicon-extended"
    before = {path: path.read_bytes() for path in index.rglob("*") if path.is_file()}

    (workspace / "entries.jsonl.gz").unlink()
    with pytest.raises(SystemExit, match="lexicon_tawiktionary_bulk.py"):
        extended.prepare_extended()

    assert {path: path.read_bytes() for path in index.rglob("*") if path.is_file()} == before


def test_first_build_without_entries_warns_and_claims_no_dump(workspace: Path, capsys) -> None:
    assert extended.prepare_extended()["tawiktionary_words"] == 0
    assert "only the embedded words" in capsys.readouterr().err
    assert _manifest(workspace)["dump_sha256"] == ""
