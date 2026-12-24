"""Prevent stale interpreter-specific extensions from shadowing rebuilds."""

from tools import tasks


def test_sync_bindings_removes_only_old_native_extensions(tmp_path, monkeypatch):
    from types import SimpleNamespace

    package = tmp_path / "bindings/python/python/tamil_toolkit"
    package.mkdir(parents=True)
    stale = [package / "_native.cp314-win_amd64.pyd", package / "_native.cpython-314-x86_64.so"]
    for artifact in stale:
        artifact.write_bytes(b"old")
    keep = package / "__init__.py"
    keep.write_text("", encoding="utf-8")
    monkeypatch.setattr(tasks, "ROOT", tmp_path)
    monkeypatch.setattr(tasks.shutil, "disk_usage", lambda _path: SimpleNamespace(free=100 * 1024**3))
    calls = []
    monkeypatch.setattr(tasks, "run", lambda *args, **kwargs: calls.append(args))
    tasks.sync_bindings()
    assert all(not artifact.exists() for artifact in stale)
    assert keep.exists()
    assert any(call[0] == "maturin" for call in calls)


def test_workspace_rust_profile_matches_selected_planned_suite(monkeypatch):
    calls = []
    monkeypatch.setattr(tasks, "run", lambda *args, **kwargs: calls.append((args, kwargs)))
    monkeypatch.setattr(tasks.shutil, "which", lambda _name: "cargo-nextest")
    tasks.test_rust(profile="core")
    workspace = [(args, kwargs) for args, kwargs in calls if "--workspace" in args]
    assert workspace
    for args, kwargs in workspace:
        assert "--features" in args and "lexicon-core" in args
        assert "TAMIL_GOLDEN_INCLUDE_PLANNED" not in kwargs["extra_env"]
        assert kwargs["extra_env"]["TAMIL_LEXICON_PROFILE"] == "core"


def test_workspace_rust_default_profile_keeps_zero_payload(monkeypatch):
    calls = []
    monkeypatch.setattr(tasks, "run", lambda *args, **kwargs: calls.append((args, kwargs)))
    monkeypatch.setattr(tasks.shutil, "which", lambda _name: "cargo-nextest")
    tasks.test_rust(profile="default")
    workspace = [(args, kwargs) for args, kwargs in calls if "--workspace" in args]
    assert workspace
    for args, kwargs in workspace:
        assert "--features" not in args
        assert kwargs["extra_env"]["TAMIL_LEXICON_PROFILE"] == "default"
        assert kwargs["extra_env"]["TAMIL_LEXICON_FEATURES"] == ""
        assert kwargs["extra_env"]["TAMIL_LEXICON_EXPECTED_PACKS"] == ""


def test_workspace_rust_implicit_canonical_profile_is_core(monkeypatch):
    monkeypatch.delenv("TAMIL_LEXICON_PROFILE", raising=False)
    calls = []
    monkeypatch.setattr(tasks, "run", lambda *args, **kwargs: calls.append((args, kwargs)))
    monkeypatch.setattr(tasks.shutil, "which", lambda _name: "cargo-nextest")
    tasks.test_rust()
    workspace = [(args, kwargs) for args, kwargs in calls if "--workspace" in args]
    assert workspace
    for args, kwargs in workspace:
        assert "--features" in args and "lexicon-core" in args
        assert kwargs["extra_env"]["TAMIL_LEXICON_PROFILE"] == "core"


def test_workspace_rust_full_profile_forwards_all_three_packs(monkeypatch):
    import json

    calls = []
    monkeypatch.setattr(tasks, "run", lambda *args, **kwargs: calls.append((args, kwargs)))
    monkeypatch.setattr(tasks.shutil, "which", lambda _name: "cargo-nextest")
    tasks.test_rust(profile="full")
    workspace = [(args, kwargs) for args, kwargs in calls if "--workspace" in args]
    assert workspace
    for args, kwargs in workspace:
        assert "--features" in args and "lexicon-core,lexicon-names-taxa,lexicon-regional" in args
        assert "TAMIL_GOLDEN_INCLUDE_PLANNED" not in kwargs["extra_env"]
        assert kwargs["extra_env"]["TAMIL_LEXICON_PROFILE"] == "full"
        assert kwargs["extra_env"]["TAMIL_LEXICON_EXPECTED_PACKS"] == "core,names_taxa,regional"
        pack_manifests = json.loads(kwargs["extra_env"]["TAMIL_LEXICON_PACK_MANIFESTS"])
        assert sorted(pack_manifests) == ["core", "names_taxa", "regional"]


def test_strict_vector_projection_preserves_request_options():
    from tools.harness import vector_request
    case = {"id": "fixture", "op": "lexicon_lookup", "input": "x", "packs": ["core"],
            "region": None, "register": None, "dialect": "COMMON", "tags": [],
            "source": {}, "expected": {}, "unicode_exceptions": [], "unknown_option": 1}
    request = vector_request(case)
    assert request == {"op": "lexicon_lookup", "input": "x", "packs": ["core"],
                       "region": None, "register": None, "unknown_option": 1}
    assert "id" in case  # projection cannot alter the fixture or its expected outcome


def _dart_input_hash(root):
    spec = tasks.resolve_lexicon_profile("default", root=root)
    toolchain = tasks.collect_toolchain_fingerprint(root)
    return tasks._compute_target_input_hash(root, "dart", spec, toolchain)


def test_binding_cache_key_covers_canonical_lexicon_files(tmp_path):
    for name in ("morph-verbs.toml", "punarchi-nannool.toml", "tokenize-v0.1.toml"):
        path = tmp_path / "lexicon" / name
        path.parent.mkdir(exist_ok=True)
        path.write_text("a = 1\n", encoding="utf-8")
        before = _dart_input_hash(tmp_path)
        path.write_text("a = 2\n", encoding="utf-8")
        assert _dart_input_hash(tmp_path) != before, name


def test_binding_cache_key_covers_cargo_build_variables(tmp_path, monkeypatch):
    names = ("CARGO_BUILD_RUSTFLAGS", "CARGO_PROFILE_DEV_OVERFLOW_CHECKS",
             "CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS")
    for name in names:
        monkeypatch.delenv(name, raising=False)
        before = _dart_input_hash(tmp_path)
        monkeypatch.setenv(name, "x")
        assert _dart_input_hash(tmp_path) != before, name
        monkeypatch.delenv(name)


def test_harness_and_parity_report_skip_reasons(monkeypatch):
    calls = []
    monkeypatch.setattr(tasks, "run", lambda *args, **kwargs: calls.append(args))
    tasks.test_harness(workers="0")
    assert "-rfEs" in calls[-1]


def test_bootstrap_creates_the_ignored_release_copies(monkeypatch):
    """The native module validates the copies, and the final bindings embed them."""
    calls = []
    monkeypatch.setattr(tasks, "run", lambda *args, **kwargs: calls.append(args[1:]))
    monkeypatch.setattr(tasks, "sync_bindings", lambda: calls.append("bindings"))
    tasks.bootstrap()
    native = next(i for i, call in enumerate(calls) if call[0] == "develop")
    assert native < calls.index(("tools/release_files.py",)) < calls.index("bindings")


def test_binding_cache_key_covers_cargo_home_config_without_keeping_it(tmp_path, monkeypatch):
    home = tmp_path / "cargo-home"
    home.mkdir()
    monkeypatch.setenv("CARGO_HOME", str(home))
    absent = _dart_input_hash(tmp_path)
    config = home / "config.toml"
    config.write_text('[registry]\ntoken = "not-a-real-secret"\n', encoding="utf-8")
    present = _dart_input_hash(tmp_path)
    assert present != absent
    assert "not-a-real-secret" not in repr(tasks.collect_toolchain_fingerprint(tmp_path))
    config.write_text('[build]\nrustflags = ["-Cdebug-assertions=off"]\n', encoding="utf-8")
    assert _dart_input_hash(tmp_path) != present
