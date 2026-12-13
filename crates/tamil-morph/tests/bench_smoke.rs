//! Pinned release-mode benchmark smoke suite for standalone `tamil-morph` (T033 / SC-005).
//!
//! Measures `morph_stem`, `morph_analyze` (`feature = "analyze"`), and
//! `morph_split_compound` (`feature = "compound"`) independently across:
//! - Pack-free mode (`lexicon = None`)
//! - Mounted real v2 synthetic `.tlpack` mode (`PackRegistry`)
//! - Adversarial `<= 256`-byte input mode (plus `> 256`-byte rejection check)
//!
//! Reports deterministic corpus/sample counts, throughput (`words_per_sec`),
//! latency percentiles (`p50_us`, `p95_us`, `max_us`), budget truncation counts,
//! and exact SC-005 target comparison (`PASS` vs `DEFICIT`) without relaxed or
//! fake timing thresholds.

mod support;

use std::collections::BTreeSet;
use std::hint::black_box;
use std::time::{Duration, Instant};

use tamil_lexicon::{CompactEntry, LexiconStore, PackRegistry};
use tamil_morph::{morph_stem, MorphError, MorphProfile, StemSource, MAX_MORPH_INPUT_BYTES};

#[cfg(feature = "analyze")]
use tamil_morph::{morph_analyze, AnalyzeOptions};

#[cfg(feature = "compound")]
use tamil_morph::{morph_split_compound, CompoundOptions};

const LITERARY_CORPUS_NAME: &str = "literary_senthamizh_v1";
const LITERARY_WORDS: &[&str] = &[
    "மரங்களிலும்",
    "மரத்தினை",
    "வீட்டிற்கு",
    "கூட்டில்",
    "கற்கள்",
    "ராஜாவுக்கு",
    "புஸ்தகத்தில்",
    "அவனுடைய",
    "எங்களுக்கு",
    "அவற்றை",
    "வீட்டிலுமா",
    "அதுதானே",
    "படித்தார்கள்",
    "படிக்கவில்லை",
    "படிக்கமாட்டான்",
    "படிக்காது",
    "படிக்காதீர்கள்",
    "படித்துவிட்டான்",
    "படித்தவனை",
    "செய்பவர்",
    "வந்தாலும்",
    "ஒதுங்கியது",
    "மினுக்கினான்",
    "தீர்த்தான்",
];

#[cfg(feature = "compound")]
const COMPOUND_CORPUS_NAME: &str = "literary_compounds_v1";
#[cfg(feature = "compound")]
const COMPOUND_WORDS: &[&str] = &[
    "மலர்க்கொத்து",
    "செந்தமிழ்",
    "கல்லடி",
    "தமிழ்நாடு",
    "தமிழ்நாட்டில்",
    "பல்கலைக்கழகம்",
    "மாநெடுமலர்க்கொத்து",
    "வாழைப்பழம்",
    "வெற்றிலை",
    "நூலகம்",
    "கட்செவி",
    "பேரூராட்சி",
    "வயிற்றோட்டம்",
    "சிற்றூர்",
    "மலர்க்கொத்துகளில்",
    "பல்கலையும்",
];

const ADVERSARIAL_CORPUS_NAME: &str = "adversarial_256b_v1";
const MAX_LITERARY_WORD_BYTES: usize = 64;

const SC005_STEM_MIN_WORDS_PER_SEC: f64 = 20_000.0;
#[cfg(any(feature = "analyze", feature = "compound"))]
const SC005_P95_MAX_US: f64 = 1_000.0;

#[derive(Debug, Clone, Copy)]
struct SampleSchedule {
    stem_warmup_passes: usize,
    stem_measured_passes: usize,
    stem_adv_warmup_passes: usize,
    stem_adv_measured_passes: usize,
    #[cfg(feature = "analyze")]
    analyze_warmup_passes: usize,
    #[cfg(feature = "analyze")]
    analyze_measured_passes: usize,
    #[cfg(feature = "analyze")]
    analyze_adv_warmup_passes: usize,
    #[cfg(feature = "analyze")]
    analyze_adv_measured_passes: usize,
    #[cfg(feature = "compound")]
    split_warmup_passes: usize,
    #[cfg(feature = "compound")]
    split_measured_passes: usize,
    #[cfg(feature = "compound")]
    split_adv_warmup_passes: usize,
    #[cfg(feature = "compound")]
    split_adv_measured_passes: usize,
}

fn active_schedule() -> SampleSchedule {
    if cfg!(debug_assertions) {
        SampleSchedule {
            stem_warmup_passes: 2,
            stem_measured_passes: 10,
            stem_adv_warmup_passes: 1,
            stem_adv_measured_passes: 4,
            #[cfg(feature = "analyze")]
            analyze_warmup_passes: 1,
            #[cfg(feature = "analyze")]
            analyze_measured_passes: 5,
            #[cfg(feature = "analyze")]
            analyze_adv_warmup_passes: 1,
            #[cfg(feature = "analyze")]
            analyze_adv_measured_passes: 2,
            #[cfg(feature = "compound")]
            split_warmup_passes: 1,
            #[cfg(feature = "compound")]
            split_measured_passes: 5,
            #[cfg(feature = "compound")]
            split_adv_warmup_passes: 1,
            #[cfg(feature = "compound")]
            split_adv_measured_passes: 2,
        }
    } else {
        SampleSchedule {
            stem_warmup_passes: 200,
            stem_measured_passes: 5_000,
            stem_adv_warmup_passes: 20,
            stem_adv_measured_passes: 500,
            #[cfg(feature = "analyze")]
            analyze_warmup_passes: 40,
            #[cfg(feature = "analyze")]
            analyze_measured_passes: 400,
            #[cfg(feature = "analyze")]
            analyze_adv_warmup_passes: 10,
            #[cfg(feature = "analyze")]
            analyze_adv_measured_passes: 100,
            #[cfg(feature = "compound")]
            split_warmup_passes: 20,
            #[cfg(feature = "compound")]
            split_measured_passes: 200,
            #[cfg(feature = "compound")]
            split_adv_warmup_passes: 1,
            #[cfg(feature = "compound")]
            split_adv_measured_passes: 5,
        }
    }
}

fn adversarial_256b_inputs() -> Vec<(&'static str, String)> {
    let repeated_cv = "கல".repeat(42);
    let repeated_compound = "மலர்க்கொத்து".repeat(7);
    let long_clitic_tail = format!("{}ங்களிலுமாத்தான்", "க".repeat(70));
    let exact_limit_boundary = format!("{}a", "அ".repeat(MAX_MORPH_INPUT_BYTES / 3));

    let inputs = vec![
        ("repeated_cv_252b", repeated_cv),
        ("repeated_compound_252b", repeated_compound),
        ("long_clitic_tail_255b", long_clitic_tail),
        ("exact_limit_256b", exact_limit_boundary),
    ];
    for (label, text) in &inputs {
        assert!(
            text.len() <= MAX_MORPH_INPUT_BYTES,
            "{label} exceeded MAX_MORPH_INPUT_BYTES: {}",
            text.len()
        );
    }
    inputs
}

fn synthetic_benchmark_registry() -> PackRegistry {
    let mut seen = BTreeSet::new();
    let mut entries: Vec<CompactEntry> = Vec::new();
    for entry in support::synthetic_verb_entries()
        .into_iter()
        .chain(support::synthetic_noun_entries())
        .chain(support::synthetic_compound_entries())
    {
        let key = (entry.headword.clone(), entry.pos.clone());
        if seen.insert(key) {
            entries.push(entry);
        }
    }
    support::synthetic_v2_registry("morph_bench_v2", entries)
        .expect("valid synthetic v2 benchmark .tlpack")
}

#[derive(Debug, Clone, Copy)]
struct LatencySummary {
    samples: usize,
    total_ns: u128,
    words_per_sec: f64,
    mean_us: f64,
    p50_us: f64,
    p95_us: f64,
    max_us: f64,
}

fn summarize_ns(latencies_ns: &mut [u64], batch_elapsed: Duration) -> LatencySummary {
    assert!(!latencies_ns.is_empty(), "need at least one sample");
    latencies_ns.sort_unstable();
    let samples = latencies_ns.len();
    let total_ns = batch_elapsed.as_nanos();
    let secs = batch_elapsed.as_secs_f64();
    let words_per_sec = if secs > 0.0 {
        samples as f64 / secs
    } else {
        f64::INFINITY
    };
    let sum_ns: u128 = latencies_ns.iter().map(|&ns| u128::from(ns)).sum();
    let mean_us = (sum_ns as f64 / samples as f64) / 1_000.0;
    let p50_us = latencies_ns[(samples - 1) / 2] as f64 / 1_000.0;
    let p95_index = ((samples * 95).div_ceil(100))
        .saturating_sub(1)
        .min(samples - 1);
    let p95_us = latencies_ns[p95_index] as f64 / 1_000.0;
    let max_us = latencies_ns[samples - 1] as f64 / 1_000.0;
    LatencySummary {
        samples,
        total_ns,
        words_per_sec,
        mean_us,
        p50_us,
        p95_us,
        max_us,
    }
}

fn print_header() {
    let build_mode = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    println!(
        "BENCH_ENV build_mode={build_mode} os={} arch={} max_input_bytes={MAX_MORPH_INPUT_BYTES}",
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
}

fn print_summary(op: &str, mode: &str, corpus: &str, passes: usize, s: LatencySummary) {
    println!(
        "BENCH_METRIC op={op} mode={mode} corpus={corpus} passes={passes} samples={} total_ms={:.3} words_per_sec={:.1} mean_us={:.2} p50_us={:.2} p95_us={:.2} max_us={:.2}",
        s.samples,
        s.total_ns as f64 / 1_000_000.0,
        s.words_per_sec,
        s.mean_us,
        s.p50_us,
        s.p95_us,
        s.max_us,
    );
}

fn print_sc005_throughput(op: &str, mode: &str, actual_wps: f64) {
    if cfg!(debug_assertions) {
        return;
    }
    let status = if actual_wps >= SC005_STEM_MIN_WORDS_PER_SEC {
        "PASS"
    } else {
        "DEFICIT"
    };
    println!(
        "SC005_STATUS op={op} mode={mode} target_min_wps={SC005_STEM_MIN_WORDS_PER_SEC:.1} actual_wps={actual_wps:.1} status={status}"
    );
}

#[cfg(any(feature = "analyze", feature = "compound"))]
fn print_sc005_p95(op: &str, mode: &str, actual_p95_us: f64) {
    if cfg!(debug_assertions) {
        return;
    }
    let status = if actual_p95_us < SC005_P95_MAX_US {
        "PASS"
    } else {
        "DEFICIT"
    };
    println!(
        "SC005_STATUS op={op} mode={mode} target_max_p95_us={SC005_P95_MAX_US:.1} actual_p95_us={actual_p95_us:.2} status={status}"
    );
}

fn measure_stem(
    mode: &str,
    corpus: &str,
    words: &[&str],
    warmup_passes: usize,
    measured_passes: usize,
    lexicon: Option<&dyn LexiconStore>,
) -> LatencySummary {
    for _ in 0..warmup_passes {
        for &word in words {
            let res = morph_stem(word, MorphProfile::SenthamizhV1, lexicon).unwrap();
            black_box(res);
        }
    }

    let mut samples = Vec::with_capacity(words.len() * measured_passes);
    let batch_start = Instant::now();
    for _ in 0..measured_passes {
        for &word in words {
            let t0 = Instant::now();
            let res = morph_stem(word, MorphProfile::SenthamizhV1, lexicon).unwrap();
            black_box(&res);
            let elapsed_ns = t0.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
            samples.push(elapsed_ns);
        }
    }
    let batch_elapsed = batch_start.elapsed();
    let summary = summarize_ns(&mut samples, batch_elapsed);
    print_summary("morph_stem", mode, corpus, measured_passes, summary);
    summary
}

#[cfg(feature = "analyze")]
fn measure_analyze(
    mode: &str,
    corpus: &str,
    words: &[&str],
    warmup_passes: usize,
    measured_passes: usize,
    lexicon: Option<&dyn LexiconStore>,
) -> (LatencySummary, usize) {
    let options = AnalyzeOptions::default();
    let mut truncated_hits = 0usize;
    for _ in 0..warmup_passes {
        for &word in words {
            let res = morph_analyze(word, &options, lexicon).unwrap();
            black_box(res);
        }
    }

    let mut samples = Vec::with_capacity(words.len() * measured_passes);
    let batch_start = Instant::now();
    for pass in 0..measured_passes {
        for &word in words {
            let t0 = Instant::now();
            let res = morph_analyze(word, &options, lexicon).unwrap();
            let elapsed_ns = t0.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
            if pass == 0 && res.truncated {
                truncated_hits += 1;
            }
            black_box(&res);
            samples.push(elapsed_ns);
        }
    }
    let batch_elapsed = batch_start.elapsed();
    let summary = summarize_ns(&mut samples, batch_elapsed);
    print_summary("morph_analyze", mode, corpus, measured_passes, summary);
    (summary, truncated_hits)
}

#[cfg(feature = "compound")]
fn measure_split(
    mode: &str,
    corpus: &str,
    words: &[&str],
    warmup_passes: usize,
    measured_passes: usize,
    lexicon: Option<&dyn LexiconStore>,
) -> (LatencySummary, usize) {
    let options = CompoundOptions::default();
    let mut truncated_hits = 0usize;
    for _ in 0..warmup_passes {
        for &word in words {
            let res = morph_split_compound(word, &options, lexicon).unwrap();
            black_box(res);
        }
    }

    let mut samples = Vec::with_capacity(words.len() * measured_passes);
    let batch_start = Instant::now();
    for pass in 0..measured_passes {
        for &word in words {
            let t0 = Instant::now();
            let res = morph_split_compound(word, &options, lexicon).unwrap();
            let elapsed_ns = t0.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
            if pass == 0 && res.truncated {
                truncated_hits += 1;
            }
            black_box(&res);
            samples.push(elapsed_ns);
        }
    }
    let batch_elapsed = batch_start.elapsed();
    let summary = summarize_ns(&mut samples, batch_elapsed);
    print_summary(
        "morph_split_compound",
        mode,
        corpus,
        measured_passes,
        summary,
    );
    (summary, truncated_hits)
}

#[test]
fn pinned_corpora_and_mounted_pack_meet_structural_invariants() {
    for &word in LITERARY_WORDS {
        assert!(
            word.len() <= MAX_LITERARY_WORD_BYTES,
            "literary word {word:?} exceeds 64 UTF-8 bytes: {}",
            word.len()
        );
    }
    #[cfg(feature = "compound")]
    for &word in COMPOUND_WORDS {
        assert!(
            word.len() <= MAX_LITERARY_WORD_BYTES,
            "compound word {word:?} exceeds 64 UTF-8 bytes: {}",
            word.len()
        );
    }

    let registry = synthetic_benchmark_registry();
    let pack_free = morph_stem("மரங்களிலும்", MorphProfile::SenthamizhV1, None).unwrap();
    let pack_backed = morph_stem("மரங்களிலும்", MorphProfile::SenthamizhV1, Some(&registry)).unwrap();
    assert_eq!(pack_free.lemma, "மரம்");
    assert_eq!(pack_backed.lemma, "மரம்");
    assert_eq!(pack_backed.stem_source, StemSource::LexiconVerified);

    let over_limit = "அ".repeat(MAX_MORPH_INPUT_BYTES / 3 + 1);
    assert!(over_limit.len() > MAX_MORPH_INPUT_BYTES);
    let err = morph_stem(&over_limit, MorphProfile::SenthamizhV1, None).unwrap_err();
    assert_eq!(
        err,
        MorphError::InputTooLong {
            bytes: over_limit.len(),
            max_bytes: MAX_MORPH_INPUT_BYTES,
        }
    );

    #[cfg(feature = "compound")]
    {
        let free_split =
            morph_split_compound("மலர்க்கொத்து", &CompoundOptions::default(), None).unwrap();
        let pack_split =
            morph_split_compound("மலர்க்கொத்து", &CompoundOptions::default(), Some(&registry))
                .unwrap();
        assert_eq!(free_split.whole_word_attested, None);
        assert_eq!(pack_split.whole_word_attested, Some(false));
        assert!(pack_split.splits[0].all_lexicon_verified);
    }
}

#[test]
fn bench_smoke_stem_corpora() {
    print_header();
    let schedule = active_schedule();
    let registry = synthetic_benchmark_registry();
    let adversarial = adversarial_256b_inputs();
    let adv_refs: Vec<&str> = adversarial.iter().map(|(_, text)| text.as_str()).collect();

    let pack_free = measure_stem(
        "pack_free",
        LITERARY_CORPUS_NAME,
        LITERARY_WORDS,
        schedule.stem_warmup_passes,
        schedule.stem_measured_passes,
        None,
    );
    let mounted = measure_stem(
        "mounted_tlpack_v2",
        LITERARY_CORPUS_NAME,
        LITERARY_WORDS,
        schedule.stem_warmup_passes,
        schedule.stem_measured_passes,
        Some(&registry),
    );
    let _adv = measure_stem(
        "adversarial_256b",
        ADVERSARIAL_CORPUS_NAME,
        &adv_refs,
        schedule.stem_adv_warmup_passes,
        schedule.stem_adv_measured_passes,
        Some(&registry),
    );

    print_sc005_throughput("morph_stem", "pack_free", pack_free.words_per_sec);
    print_sc005_throughput("morph_stem", "mounted_tlpack_v2", mounted.words_per_sec);
}

#[cfg(feature = "analyze")]
#[test]
fn bench_smoke_analyze_corpora() {
    print_header();
    let schedule = active_schedule();
    let registry = synthetic_benchmark_registry();
    let adversarial = adversarial_256b_inputs();
    let adv_refs: Vec<&str> = adversarial.iter().map(|(_, text)| text.as_str()).collect();

    let (pack_free, _) = measure_analyze(
        "pack_free",
        LITERARY_CORPUS_NAME,
        LITERARY_WORDS,
        schedule.analyze_warmup_passes,
        schedule.analyze_measured_passes,
        None,
    );
    let (mounted, _) = measure_analyze(
        "mounted_tlpack_v2",
        LITERARY_CORPUS_NAME,
        LITERARY_WORDS,
        schedule.analyze_warmup_passes,
        schedule.analyze_measured_passes,
        Some(&registry),
    );
    let (_adv, adv_truncated) = measure_analyze(
        "adversarial_256b",
        ADVERSARIAL_CORPUS_NAME,
        &adv_refs,
        schedule.analyze_adv_warmup_passes,
        schedule.analyze_adv_measured_passes,
        Some(&registry),
    );
    println!(
        "BENCH_BUDGET op=morph_analyze adversarial_truncated_inputs={adv_truncated}/{}",
        adv_refs.len()
    );

    print_sc005_p95("morph_analyze", "pack_free", pack_free.p95_us);
    print_sc005_p95("morph_analyze", "mounted_tlpack_v2", mounted.p95_us);
}

#[cfg(feature = "compound")]
#[test]
fn bench_smoke_compound_corpora() {
    print_header();
    let schedule = active_schedule();
    let registry = synthetic_benchmark_registry();
    let adversarial = adversarial_256b_inputs();
    let adv_refs: Vec<&str> = adversarial.iter().map(|(_, text)| text.as_str()).collect();

    let (pack_free, _) = measure_split(
        "pack_free",
        COMPOUND_CORPUS_NAME,
        COMPOUND_WORDS,
        schedule.split_warmup_passes,
        schedule.split_measured_passes,
        None,
    );
    let (mounted, _) = measure_split(
        "mounted_tlpack_v2",
        COMPOUND_CORPUS_NAME,
        COMPOUND_WORDS,
        schedule.split_warmup_passes,
        schedule.split_measured_passes,
        Some(&registry),
    );
    let (_adv, adv_truncated) = measure_split(
        "adversarial_256b",
        ADVERSARIAL_CORPUS_NAME,
        &adv_refs,
        schedule.split_adv_warmup_passes,
        schedule.split_adv_measured_passes,
        Some(&registry),
    );
    println!(
        "BENCH_BUDGET op=morph_split_compound adversarial_truncated_inputs={adv_truncated}/{}",
        adv_refs.len()
    );
    assert!(
        adv_truncated >= 1,
        "expected at least one 256-byte adversarial input to hit compound work budgets"
    );

    print_sc005_p95("morph_split_compound", "pack_free", pack_free.p95_us);
    print_sc005_p95("morph_split_compound", "mounted_tlpack_v2", mounted.p95_us);
}
