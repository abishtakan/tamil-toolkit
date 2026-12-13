"""Format the planned morphology vectors and verify their spans with the Rust oracle.

Run with `uv run --locked python tools/generate_morph_golden.py [--check]`.
Declare intentional NFD and joiners in each row's unicode_exceptions using
the exact /input or /expected JSON Pointer, kind, and a case-specific reason.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from tools.harness import GOLDEN, validate_rows  # noqa: E402

OUTPUT = GOLDEN / "morph_v01.jsonl"
OPERATIONS = {"morph_stem", "morph_analyze", "morph_split_compound", "morph_generate"}
SPAN_FIELDS = ("start_byte", "end_byte", "start_unit", "end_unit")


def encode_jsonl_row(row: dict) -> str:
    """Encode one row as compact, strictly ASCII JSON."""
    return json.dumps(row, ensure_ascii=True, separators=(",", ":"))


def span_groups(row: dict):
    expected = row.get("expected")
    if not isinstance(expected, dict):
        return
    if "segments" in expected:
        yield expected.get("surface"), expected["segments"]
    for analysis in expected.get("analyses", []):
        yield expected.get("surface"), analysis["segments"]
    for split in expected.get("splits", []):
        yield expected.get("surface"), split["constituents"]


def written_unit_offsets(surfaces: list[str]) -> dict[str, list[int]]:
    if not surfaces:
        return {}
    cargo = shutil.which("cargo") or str(
        Path.home() / ".cargo" / "bin" / ("cargo.exe" if os.name == "nt" else "cargo")
    )
    requests = "".join(
        json.dumps({"op": "inspect_tamil_string", "input": surface}, ensure_ascii=True) + "\n"
        for surface in surfaces
    )
    result = subprocess.run(
        [cargo, "run", "--quiet", "--locked", "-p", "tamil-toolkit", "--bin", "tamil-oracle"],
        input=requests,
        encoding="utf-8",
        stdout=subprocess.PIPE,
        cwd=ROOT,
        check=True,
    )
    all_offsets = {}
    for surface, line in zip(surfaces, result.stdout.splitlines(), strict=True):
        inspection = json.loads(line)
        if inspection["nfc"] != surface:
            raise ValueError(f"span surface must be NFC: {surface!a}")
        offsets = [0]
        for letter in inspection["letters"]:
            offsets.append(offsets[-1] + len(letter["text"].encode("utf-8")))
        all_offsets[surface] = offsets
    return all_offsets


def validate_spans(rows: list[dict]) -> None:
    groups = [
        (row["id"], surface, segments)
        for row in rows
        for surface, segments in span_groups(row)
        if segments
    ]
    for row_id, surface, _ in groups:
        if not isinstance(surface, str):
            raise ValueError(f"{row_id}: segments require an NFC result surface")
    offsets_by_surface = written_unit_offsets(list(dict.fromkeys(s for _, s, _ in groups)))
    for row_id, surface, segments in groups:
        offsets = offsets_by_surface[surface]
        encoded = surface.encode("utf-8")
        for index, segment in enumerate(segments):
            label = f"{row_id}: segment {index}"
            coords = tuple(segment.get(field) for field in SPAN_FIELDS)
            if not all(type(value) is int for value in coords):
                raise ValueError(f"{label}: all four span coordinates must be integers")
            sb, eb, su, eu = coords
            if not (0 <= su <= eu < len(offsets) and (sb, eb) == (offsets[su], offsets[eu])):
                raise ValueError(f"{label}: byte span does not match Rust written-unit boundaries")
            if encoded[sb:eb].decode("utf-8") != segment.get("surface"):
                raise ValueError(f"{label}: byte span does not match segment surface")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="validate without writing")
    args = parser.parse_args()
    try:
        manifest = json.loads((GOLDEN / "manifest.json").read_text(encoding="utf-8"))
        entries = [suite for suite in manifest["suites"] if suite["file"] == OUTPUT.name]
        if len(entries) != 1 or entries[0]["status"] not in {"active", "planned"} or set(entries[0]["operations"]) != OPERATIONS:
            raise ValueError("manifest must declare the four morphology operations in one suite")
        other_ids = {
            json.loads(line)["id"]
            for other in GOLDEN.glob("*.jsonl")
            if other != OUTPUT
            for line in other.read_text(encoding="utf-8").splitlines()
            if line
        }
        rows = validate_rows(OUTPUT, seen=other_ids)
        for row in rows:
            if row["op"] not in OPERATIONS:
                raise ValueError(f"{row['id']}: {row['op']!r} is outside the morphology contract")
        validate_spans(rows)
        payload = "".join(encode_jsonl_row(row) + "\n" for row in rows).encode("ascii")
        if args.check and OUTPUT.read_bytes() != payload:
            raise ValueError("morph_v01.jsonl must use canonical ASCII JSONL with LF endings")
        if not args.check:
            OUTPUT.write_bytes(payload)
    except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError) as exc:
        print(str(exc), file=sys.stderr)
        return 1
    print(f"Validated {OUTPUT.relative_to(ROOT)} ({len(rows)} rows)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
