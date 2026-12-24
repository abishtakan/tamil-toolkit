"""A fresh checkout must reproduce the bytes that recorded source digests cover."""
import hashlib
import json
import subprocess
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def linux_checkout(path):
    """Return the tracked file as Git writes it on Linux, whatever this machine's working copy holds."""
    return subprocess.run(
        ["git", "-c", "core.autocrlf=false", "-c", "core.eol=lf", "cat-file", "--filters", f":{path}"],
        cwd=ROOT, check=True, capture_output=True,
    ).stdout


def test_raw_dictionary_sources_check_out_with_their_recorded_digests():
    records = json.loads((ROOT / "data/sources/tamil-lexicon.sha256.json").read_text(encoding="utf-8"))
    assert len(records) == 12
    wrong = []
    for record in records:
        data = linux_checkout(f"data/sources/tamil-lexicon/{record['file']}")
        if (len(data), hashlib.sha256(data).hexdigest()) != (record["bytes"], record["sha256"]):
            wrong.append(record["file"])
    assert wrong == []


def test_candidate_snapshot_manifest_checks_out_with_its_recorded_digest():
    base = "data/curation/wiktionary-candidate"
    dataset = tomllib.loads((ROOT / base / "dataset.toml").read_text(encoding="utf-8"))
    manifest = linux_checkout(f"{base}/snapshots/snapshots_manifest.json")
    assert hashlib.sha256(manifest).hexdigest() == dataset["snapshots_manifest_sha256"]
