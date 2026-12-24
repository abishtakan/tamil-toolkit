//! Contract tests for the `tamil-toolkit` binary
//! (`specs/019-tamil-hyphen-consolidation/contracts/cli-contracts.md`).

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};

const TAMIL: &str = "தமிழ் வாழ்க வளர்க";

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tamil-toolkit"))
        .args(args)
        .output()
        .expect("run tamil-toolkit")
}

fn stdout(args: &[&str]) -> String {
    let output = cli(args);
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .trim_end()
        .to_owned()
}

fn assert_rejected(args: &[&str], message: &str) {
    let output = cli(args);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{args:?} succeeded");
    assert!(stderr.contains(message), "{args:?}: {stderr}");
}

fn execute(op: &str, input: Value) -> Value {
    tamil_toolkit::execute(&json!({"op": op, "input": input})).unwrap()
}

/// A new empty directory, removed when the test passes.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("tamil-cli-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().to_owned()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn codec_converts_every_documented_encoding_both_ways() {
    for encoding in ["bamini", "tscii", "tam", "tab", "anjal"] {
        let encoded = stdout(&["codec", "convert", TAMIL, "--to", encoding]);
        assert_ne!(encoded, TAMIL, "{encoding}");
        assert_eq!(
            stdout(&["codec", "convert", &encoded, "--from", encoding]),
            TAMIL,
            "{encoding}"
        );
    }
    let tscii = stdout(&["codec", "convert", TAMIL, "--to", "tscii"]);
    assert_eq!(
        serde_json::from_str::<Value>(&tscii).unwrap(),
        execute("unicode_to_tscii_bytes", json!({"text": TAMIL}))
    );
    assert_eq!(
        stdout(&["codec", "convert", &tscii, "--from", "tscii", "--to", "bamini"]),
        stdout(&["codec", "convert", TAMIL, "--to", "bamini"])
    );
}

#[test]
fn codec_rejects_unknown_encodings_and_undecodable_text() {
    assert_rejected(
        &["codec", "convert", TAMIL, "--to", "nonsense"],
        "Unknown encoding 'nonsense'",
    );
    assert_rejected(
        &["codec", "convert", TAMIL, "--from", "nonsense"],
        "Unknown encoding 'nonsense'",
    );
    assert_rejected(
        &["codec", "convert", TAMIL, "--from", "tscii"],
        "JSON array of byte values",
    );
    assert_rejected(&["codec", "convert", TAMIL, "--to"], "Missing value");
}

#[test]
fn codec_detect_reports_the_dispatcher_result() {
    let bamini = stdout(&["codec", "convert", TAMIL, "--to", "bamini"]);
    for (text, encoding) in [(TAMIL, "utf-8"), (bamini.as_str(), "bamini-v1")] {
        let detected: Value = serde_json::from_str(&stdout(&["codec", "detect", text])).unwrap();
        assert_eq!(detected["encoding"], encoding);
        assert!(detected["confidence"].is_number());
    }
}

#[test]
fn calendar_info_converts_the_whole_date() {
    for (text, date) in [
        ("2026-01-15", json!({"year": 2026, "month": 1, "day": 15})),
        ("2026-06-20", json!({"year": 2026, "month": 6, "day": 20})),
    ] {
        let info: Value =
            serde_json::from_str(&stdout(&["calendar", "info", "--date", text])).unwrap();
        let input = json!({
            "definition_id": "vakyakarana-1962-laghuprakashika-civil-ujjain-mean-sunrise-v1",
            "date": date,
            "context": {"reference_station": "ujjain", "time_zone": "Asia/Kolkata"},
        });
        let tamil = &execute("gregorian_to_tamil_date", input.clone())["tamil_date"];
        for field in ["solar_year", "month", "month_name", "day"] {
            assert_eq!(info[field], tamil[field], "{text} {field}");
        }
        let limbs = &execute("panchangam_day", input)["limbs_at_sunrise"];
        assert_eq!(info["paksha"], limbs["tithi"]["paksha"], "{text}");
        assert_eq!(info["tithi"], limbs["tithi"]["name"], "{text}");
        assert_eq!(info["nakshatra"], limbs["nakshatra"]["name"], "{text}");
        assert!(info["cycle_name"].is_string(), "{text}");
    }
    // Mid-January precedes the mid-April Tamil new year.
    let january = stdout(&["calendar", "info", "--date", "2026-01-15"]);
    let january: Value = serde_json::from_str(&january).unwrap();
    assert_eq!(january["solar_year"], 2025);
    assert_eq!(january["cycle_name"], "Visvavasu");
}

#[test]
fn calendar_info_rejects_bad_dates_and_reports_missing_panchangam() {
    for date in ["garbage", "2026-02-30", "2026-1-5", "2026"] {
        assert_rejected(&["calendar", "info", "--date", date], "Invalid date");
    }
    let info: Value =
        serde_json::from_str(&stdout(&["calendar", "info", "--date", "1900-06-15"])).unwrap();
    assert_eq!(info["solar_year"], 1900);
    assert!(info["tithi"].is_null());
    assert!(info["panchangam_unavailable"].is_string());

    let today: Value = serde_json::from_str(&stdout(&["calendar", "info"])).unwrap();
    assert!(today["gregorian_date"]["year"].as_i64().unwrap() >= 2026);
}

#[test]
fn invalid_options_are_errors() {
    let word = "தமிழ்நாடு";
    for command in ["word", "text", "wrap"] {
        assert_rejected(&["hyphen", command, word, "-l", "abc"], "--left-min");
        assert_rejected(&["hyphen", command, word, "-r", "-1"], "--right-min");
        assert_rejected(
            &["hyphen", command, word, "--bogus"],
            "Unknown option '--bogus'",
        );
    }
    assert_rejected(&["hyphen", "wrap", word, "-w", "wide"], "--width");
    assert_rejected(
        &["collate", "compare", "அ", "ஆ", "--profile", "nonsense"],
        "unknown collation profile",
    );
    assert_rejected(
        &["collate", "key", "அ", "--profile", "nonsense"],
        "unknown collation profile",
    );
    assert_rejected(
        &["collate", "search-key", "அ", "--fold", "nope"],
        "Unknown folding profile",
    );
    assert_rejected(
        &[
            "lexicon",
            "source-records",
            "அ",
            "--dir",
            ".",
            "--limit",
            "x",
        ],
        "--limit",
    );
}

#[test]
fn hyphen_defaults_leave_words_under_six_letters_whole() {
    // docs/specs/hyphen-v0.1.md section 2.
    let word = "தமிழ்நாடு";
    assert_eq!(stdout(&["hyphen", "word", word, "-d", "-"]), word);
    assert_eq!(
        stdout(&["hyphen", "word", word, "-d", "-", "-l", "2", "-r", "2"]),
        "தமிழ்-நாடு"
    );
    assert_eq!(stdout(&["hyphen", "word", "-d", "-", "--", "-"]), "-");
}

#[test]
fn collate_accepts_the_contract_profile_names() {
    // School order puts the uyirmei before the bare mei; Agara order reverses them.
    let compare = |profile| stdout(&["collate", "compare", "க", "க்", "--profile", profile]);
    assert_eq!(compare("default"), compare("agara-v1"));
    assert_eq!(compare("uyirmei_first"), compare("uyirmei-first-v1"));
    assert_ne!(compare("default"), compare("uyirmei_first"));
}

#[test]
fn collate_sort_ignores_a_byte_order_mark() {
    let dir = TempDir::new("bom");
    let file = dir.path("words.txt");
    fs::write(&file, "\u{FEFF}ஈட்டி\nஅம்மா\nஆடு\n").unwrap();
    assert_eq!(
        stdout(&["collate", "sort", &file])
            .lines()
            .collect::<Vec<_>>(),
        ["அம்மா", "ஆடு", "ஈட்டி"]
    );
}

#[test]
fn closed_output_pipe_is_not_a_panic() {
    let dir = TempDir::new("pipe");
    let file = dir.path("words.txt");
    fs::write(&file, "அம்மா\n".repeat(50_000)).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_tamil-toolkit"))
        .args(["collate", "sort", &file])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn package_oxt_requires_a_named_input_and_uses_the_crate_version() {
    let dir = TempDir::new("oxt");
    let missing = dir.path("typo.dic");
    let output = dir.path("out.oxt");
    let result = cli(&[
        "hyphen",
        "package-oxt",
        "--input",
        &missing,
        "--output",
        &output,
    ]);
    assert_eq!(result.status.code(), Some(2));
    assert!(!Path::new(&missing).exists());
    assert!(!Path::new(&output).exists());

    let dictionary = dir.path("hyph.dic");
    stdout(&["hyphen", "export-dic", "--output", &dictionary]);
    let packaged = stdout(&[
        "hyphen",
        "package-oxt",
        "--input",
        &dictionary,
        "--output",
        &output,
    ]);
    assert!(
        packaged.contains(concat!("(version: ", env!("CARGO_PKG_VERSION"), ")")),
        "{packaged}"
    );
}

/// Serves `files` over HTTP and returns the base URL. The thread ends with the test process.
fn serve(files: Vec<(&'static str, Vec<u8>)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut request = Vec::new();
            let mut byte = [0u8];
            while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                request.push(byte[0]);
            }
            let request = String::from_utf8_lossy(&request).into_owned();
            let path = request.split(' ').nth(1).unwrap_or("/");
            // No Content-Length: the client must enforce its own limit.
            let (status, body) = match files.iter().find(|(name, _)| *name == path) {
                Some((_, body)) => ("200 OK", body.as_slice()),
                None => ("404 Not Found", &b"missing"[..]),
            };
            let _ = write!(stream, "HTTP/1.1 {status}\r\nConnection: close\r\n\r\n");
            let _ = stream.write_all(body);
        }
    });
    base
}

fn fixture_pack() -> Vec<u8> {
    fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/morph-v0.1/morph_v01_fixture.tlpack"),
    )
    .unwrap()
}

fn manifest(entry_overrides: Value) -> Vec<u8> {
    let summary = tamil_toolkit::lexicon::LoadedPack::parse_bytes(fixture_pack())
        .unwrap()
        .summary();
    let mut entry = json!({"file": "open/fixture.tlpack", "summary": summary});
    for (key, value) in entry_overrides.as_object().unwrap() {
        if key == "byte_len" {
            entry["summary"]["byte_len"] = value.clone();
        } else {
            entry[key] = value.clone();
        }
    }
    serde_json::to_vec(&json!({"schema_version": 2, "pack_count": 1, "packs": [entry]})).unwrap()
}

#[test]
fn lexicon_pull_supports_nested_and_flat_layouts() {
    let dir = TempDir::new("pull-layouts");
    for (layout, pack_path) in [
        ("nested", "/open/fixture.tlpack"),
        ("flat", "/fixture.tlpack"),
    ] {
        let base = serve(vec![
            ("/MANIFEST.json", manifest(json!({}))),
            (pack_path, fixture_pack()),
        ]);
        let dest = dir.path(layout);
        stdout(&[
            "lexicon",
            "pull",
            "--profile",
            "full",
            "--dir",
            &dest,
            "--manifest-url",
            &format!("{base}/MANIFEST.json"),
        ]);
        assert_eq!(
            fs::read(Path::new(&dest).join("open/fixture.tlpack")).unwrap(),
            fixture_pack(),
            "{layout}"
        );
    }
}

#[test]
fn lexicon_pull_refuses_unsafe_manifests() {
    let dir = TempDir::new("pull-unsafe");
    let local_pack = dir.path("local.tlpack");
    fs::write(&local_pack, fixture_pack()).unwrap();
    let local_url = format!("file:///{}", local_pack.replace('\\', "/"));
    let mut oversized = fixture_pack();
    oversized.extend(vec![0; 4 << 20]);

    for (name, overrides, message) in [
        (
            "oversized",
            json!({"file": "open/oversized.tlpack"}),
            "exceeds the expected size",
        ),
        (
            "file-url",
            json!({"url": local_url, "file": "gone/x.tlpack"}),
            "404",
        ),
        (
            "option-url",
            json!({"url": "--version", "file": "gone/x.tlpack"}),
            "404",
        ),
        ("drive", json!({"file": "C:escaped.tlpack"}), "unsafe"),
        ("stream", json!({"file": "open/x:hidden.tlpack"}), "unsafe"),
        ("parent", json!({"file": "../escaped.tlpack"}), "unsafe"),
        ("extension", json!({"file": "startup.bat"}), "not a .tlpack"),
    ] {
        let base = serve(vec![
            ("/MANIFEST.json", manifest(overrides)),
            ("/open/oversized.tlpack", oversized.clone()),
            ("/oversized.tlpack", oversized.clone()),
        ]);
        let dest = dir.path(name);
        assert_rejected(
            &[
                "lexicon",
                "pull",
                "--profile",
                "full",
                "--dir",
                &dest,
                "--manifest-url",
                &format!("{base}/MANIFEST.json"),
            ],
            message,
        );
        let leftovers = walk(Path::new(&dest));
        assert!(leftovers.is_empty(), "{name}: {leftovers:?}");
    }
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.path().is_dir() {
            files.extend(walk(&entry.path()));
        } else {
            files.push(entry.path());
        }
    }
    files
}
