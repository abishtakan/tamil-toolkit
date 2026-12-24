"""READMEs and llms.txt must describe the real API, platforms, and release."""
import re
from pathlib import Path

import pytest

from tools import release_files
from tools.release_policy import load

ROOT = Path(__file__).resolve().parents[2]
PYTHON_READMES = ("README.md", "bindings/python/README.md")


def blocks(relative, language):
    text = (ROOT / relative).read_text(encoding="utf-8")
    return re.findall(rf"(?ms)^```{language}\n(.*?)^```", text)


@pytest.mark.parametrize("relative", PYTHON_READMES)
def test_python_readme_blocks_run(relative):
    pytest.importorskip("tamil_toolkit")
    found = blocks(relative, "python")
    assert found
    for number, block in enumerate(found, 1):
        exec(compile(block, f"{relative} python block {number}", "exec"), {})


@pytest.mark.parametrize("relative", PYTHON_READMES)
def test_readmes_promise_only_published_wheels(relative):
    text = (ROOT / relative).read_text(encoding="utf-8")
    assert not re.search(r"macOS \(Intel|and Intel x86_64|x86_64/ARM64|glibc/musl|all major platforms", text)


def test_root_readme_and_llms_name_every_public_crate_at_the_current_version():
    policy = load(ROOT)
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    line = next(line for line in readme.splitlines() if "Rust crates are published at" in line)
    assert f"`{policy['version']}`" in line
    assert re.findall(r"\[`(tamil-[a-z]+)`\]\(https://crates\.io", line) == policy["public_crates"]
    llms = (ROOT / "llms.txt").read_text(encoding="utf-8")
    assert set(re.findall(r"tamil-toolkit@?==?(\d+\.\d+\.\d+)", llms)) == {policy["version"]}
    assert not re.search(r"\d{2},\d{3} active", readme + llms)


def test_llms_text_is_synchronised_from_release_policy():
    stale = (ROOT / "llms.txt").read_text(encoding="utf-8").replace(load(ROOT)["version"], "0.0.1")
    assert release_files.sync_llms(stale, load(ROOT)) == (ROOT / "llms.txt").read_text(encoding="utf-8")


def test_numerals_does_not_ship_the_calendar_tables():
    assert not [name for name in release_files.INPUTS["tamil-numerals"] if name.startswith("calendar-")]


def test_root_readme_javascript_sort_output_matches_collation():
    tamil = pytest.importorskip("tamil_toolkit")
    text = "\n".join(blocks("README.md", "typescript"))
    words = re.findall(r'"([^"]+)"', re.search(r"sort_words\(\[(.*?)\]\)", text)[1])
    shown = re.findall(r"'([^']+)'", re.search(r"console\.log\(sorted\); // \[(.*?)\]", text)[1])
    assert shown == tamil.sort_words(words)
