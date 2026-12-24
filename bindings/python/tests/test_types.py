"""The published names and type stubs describe what the package returns."""

import json
import sys
import types
import typing
from pathlib import Path

import tamil_toolkit as tamil

_GOLDEN = Path(__file__).resolve().parents[3] / "tests/golden"


def _load_stubs() -> dict[str, typing.Any]:
    source = Path(tamil.__file__).with_suffix(".pyi").read_text(encoding="utf-8")
    module = types.ModuleType("tamil_toolkit_stubs")
    # Type hints look their names up in the registered module.
    sys.modules[module.__name__] = module
    # Postponed annotations let a stub name a type that is declared further down.
    exec(f"from __future__ import annotations\n{source}", vars(module))
    return vars(module)


_STUBS = _load_stubs()


def _mismatch(value: typing.Any, hint: typing.Any, path: str) -> str | None:
    """Return where `value` departs from `hint`, or None when it matches."""
    if hint is typing.Any:
        return None
    if typing.is_typeddict(hint):
        fields = typing.get_type_hints(hint, include_extras=True)
        if not isinstance(value, dict):
            return f"{path}: expected {hint.__name__}"
        if extra := value.keys() - fields.keys():
            return f"{path}: {hint.__name__} lacks {sorted(extra)}"
        for name, field in fields.items():
            optional = not hint.__total__
            if typing.get_origin(field) in (typing.NotRequired, typing.Required):
                optional = typing.get_origin(field) is typing.NotRequired
                field = typing.get_args(field)[0]
            if name not in value:
                if optional:
                    continue
                return f"{path}: {hint.__name__} promises {name!r}"
            if found := _mismatch(value[name], field, f"{path}.{name}"):
                return found
        return None
    origin, args = typing.get_origin(hint), typing.get_args(hint)
    if origin in (typing.Union, types.UnionType):
        found = [_mismatch(value, option, path) for option in args]
        return None if None in found else found[0]
    if origin is typing.Literal:
        return None if value in args else f"{path}: {value!a} is not in {hint}"
    if origin is list:
        if not isinstance(value, list):
            return f"{path}: expected a list"
        return next(filter(None, (_mismatch(v, args[0], f"{path}[]") for v in value)), None)
    if origin is dict:
        if not isinstance(value, dict):
            return f"{path}: expected a dict"
        return next(filter(None, (_mismatch(v, args[1], f"{path}{{}}") for v in value.values())), None)
    # Golden rows store bytes as JSON integer arrays.
    expected = {float: (int, float), bytes: (list,)}.get(hint, (hint,))
    if not isinstance(value, expected) or (isinstance(value, bool) and hint is not bool):
        return f"{path}: expected {hint}, got {type(value).__name__}"
    return None


def test_golden_outputs_match_the_stubs():
    checked = set()
    problems = {}
    for file in sorted(_GOLDEN.glob("*.jsonl")):
        for line in file.read_text(encoding="utf-8").splitlines():
            row = json.loads(line)
            function = _STUBS.get(row["op"])
            if "expected" not in row or not isinstance(function, types.FunctionType):
                continue
            checked.add(row["op"])
            hint = typing.get_type_hints(function)["return"]
            if found := _mismatch(row["expected"], hint, row["op"]):
                problems.setdefault(found, row["id"])
    assert problems == {}
    assert len(checked) > 130


def test_public_functions_are_exported_and_typed():
    public = {
        name
        for name, value in vars(tamil).items()
        if isinstance(value, types.FunctionType)
        and value.__module__.partition(".")[0] == "tamil_toolkit"
        and not name.startswith("_")
    }
    assert public - set(tamil.__all__) == set()
    assert public - _STUBS.keys() == set()
