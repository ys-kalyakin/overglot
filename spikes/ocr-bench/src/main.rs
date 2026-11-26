use std::{
    env,
    path::{Path, PathBuf},
    time::Instant,
};

use anyhow::{Context, Result};
use image::DynamicImage;
use pure_onnx_ocr::OcrEngineBuilder;
use serde::Deserialize;
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Deserialize)]
struct Manifest {
    fixtures: Vec<Fixture>,
}

#[derive(Debug, Deserialize)]
struct Fixture {
    id: String,
    language: String,
    image: String,
    expected_text: String,
}

#[derive(Debug, Clone)]
struct Stats {
    p50: f64,
    p95: f64,
    min: f64,
    max: f64,
    mean: f64,
}

fn stats(mut values: Vec<f64>) -> Stats {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = values.len();
    let p50 = values[(n - 1) * 50 / 100];
    let p95 = values[(n - 1) * 95 / 100];
    let mean = values.iter().sum::<f64>() / n as f64;
    Stats { p50, p95, min: values[0], max: values[n - 1], mean }
}

fn normalize_for_language(text: &str, language: &str) -> String {
    let nfkc: String = text.nfkc().collect();
    if language == "ja" {
        // Japanese OCR commonly inserts spaces between boxes; the pipeline
        // normalization removes them before translation.
        nfkc.chars().filter(|c| !c.is_whitespace()).collect()
    } else {
        nfkc.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

fn similarity(a: &str, b: &str) -> f64 {
    let max = a.chars().count().max(b.chars().count());
    if max == 0 {
        return 1.0;
    }
    1.0 - levenshtein(a, b) as f64 / max as f64
}

fn default_models_dir() -> PathBuf {
    let data_home = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = env::var_os("HOME").expect("HOME");
            PathBuf::from(home).join(".local/share")
        });
    data_home.join("overglot/models/ppocrv6")
}

fn main() -> Result<()> {
    let mut fixtures_dir = PathBuf::from("tests/fixtures/ocr");
    let mut models_dir = default_models_dir();
    let mut runs = 10usize;
    let mut threads = 4usize;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--fixtures" => fixtures_dir = PathBuf::from(args.next().expect("fixtures path")),
            "--models" => models_dir = PathBuf::from(args.next().expect("models path")),
            "--runs" => runs = args.next().expect("runs").parse()?,
            "--threads" => threads = args.next().expect("threads").parse()?,
            other => panic!("unknown argument {other}"),
        }
    }

    let manifest_text = std::fs::read_to_string(fixtures_dir.join("manifest.toml"))
        .context("read manifest.toml")?;
    let manifest: Manifest = toml::from_str(&manifest_text).context("parse manifest.toml")?;

    println!("models: {}", models_dir.display());
    println!("fixtures: {}", fixtures_dir.display());
    println!("threads: {threads}, runs per fixture: {runs}");

    let load_start = Instant::now();
    let engine = OcrEngineBuilder::new()
        .det_model_dir(models_dir.join("small_det"))
        .rec_model_dir(models_dir.join("small_rec"))
        .inference_threads(threads)
        .build()
        .context("build OCR engine")?;
    let load_ms = load_start.elapsed().as_secs_f64() * 1000.0;
    println!("engine load: {load_ms:.1} ms");

    let mut warmed = std::collections::HashSet::new();
    let mut summary = Vec::new();

    for fixture in &manifest.fixtures {
        let path = fixtures_dir.join(&fixture.image);
        let image = image::open(&path)
            .with_context(|| format!("open {}", path.display()))?
            .to_rgb8();
        let dyn_image = DynamicImage::ImageRgb8(image);
        let (w, h) = (dyn_image.width(), dyn_image.height());

        if warmed.insert((w, h)) {
            let start = Instant::now();
            engine.warmup(w, h).context("warmup")?;
            println!("warmup {w}x{h}: {:.1} ms", start.elapsed().as_secs_f64() * 1000.0);
        }

        let mut totals = Vec::with_capacity(runs);
        let mut dets = Vec::with_capacity(runs);
        let mut recs = Vec::with_capacity(runs);
        let mut last_text = String::new();
        let mut last_conf = 0.0f64;
        let mut last_boxes = 0usize;

        for _ in 0..runs {
            let run = engine
                .run_with_metrics_from_image(&dyn_image)
                .context("ocr run")?;
            totals.push(run.timings.total.as_secs_f64() * 1000.0);
            dets.push(
                (run.timings.detection.preprocess
                    + run.timings.detection.inference
                    + run.timings.detection.postprocess)
                    .as_secs_f64()
                    * 1000.0,
            );
            recs.push(
                (run.timings.recognition.preprocess
                    + run.timings.recognition.inference
                    + run.timings.recognition.postprocess)
                    .as_secs_f64()
                    * 1000.0,
            );

            // Reading order: top-to-bottom, then left-to-right by box origin.
            let mut results = run.results;
            results.sort_by(|a, b| {
                let ay = a.bounding_box.exterior().points().next().map(|p| p.y()).unwrap_or(0.0);
                let by = b.bounding_box.exterior().points().next().map(|p| p.y()).unwrap_or(0.0);
                let ax = a.bounding_box.exterior().points().next().map(|p| p.x()).unwrap_or(0.0);
                let bx = b.bounding_box.exterior().points().next().map(|p| p.x()).unwrap_or(0.0);
                ay.partial_cmp(&by).unwrap().then(ax.partial_cmp(&bx).unwrap())
            });
            last_boxes = results.len();
            let joiner = if fixture.language == "ja" { "" } else { " " };
            last_text = results.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(joiner);
            last_conf = if results.is_empty() {
                0.0
            } else {
                results.iter().map(|r| r.confidence as f64).sum::<f64>() / results.len() as f64
            };
        }

        let total_stats = stats(totals);
        let det_stats = stats(dets);
        let rec_stats = stats(recs);
        let norm_actual = normalize_for_language(&last_text, &fixture.language);
        let norm_expected = normalize_for_language(&fixture.expected_text, &fixture.language);
        let sim = if fixture.language == "none" {
            if last_boxes == 0 && norm_actual.is_empty() { 1.0 } else { 0.0 }
        } else {
            similarity(&norm_actual, &norm_expected)
        };
        let exact = if fixture.language == "none" {
            last_boxes == 0
        } else {
            norm_actual == norm_expected
        };

        println!(
            "\n[{}] {} {}x{}\n  total p50={:.1}ms p95={:.1}ms min={:.1} max={:.1}\n  detection p50={:.1}ms recognition p50={:.1}ms\n  boxes={} conf={:.3} similarity={:.3} exact={}",
            fixture.id,
            fixture.language,
            w,
            h,
            total_stats.p50,
            total_stats.p95,
            total_stats.min,
            total_stats.max,
            det_stats.p50,
            rec_stats.p50,
            last_boxes,
            last_conf,
            sim,
            exact
        );
        println!("  expected: {norm_expected}");
        println!("  actual:   {norm_actual}");

        summary.push((fixture.id.clone(), fixture.language.clone(), w, h, total_stats, det_stats, rec_stats, last_boxes, last_conf, sim, exact, norm_expected, norm_actual));
    }

    println!("\n\n| fixture | lang | size | p50 ms | p95 ms | det p50 | rec p50 | similarity | exact |");
    println!("|---|---|---:|---:|---:|---:|---:|---:|---|");
    for (id, lang, w, h, total, det, rec, _boxes, _conf, sim, exact, _e, _a) in &summary {
        println!("| {id} | {lang} | {w}x{h} | {:.0} | {:.0} | {:.0} | {:.0} | {:.3} | {} |", total.p50, total.p95, det.p50, rec.p50, sim, exact);
    }
    println!();
    Ok(())
}
