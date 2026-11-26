use std::{fs, path::PathBuf, time::Instant};

use anyhow::{Context, Result};
use image::GenericImageView;
use overglot_core::{Frame, OcrEngine, OcrOutcome, SourceLanguage};
use overglot_ocr::engine::{PpOcrV6Config, PpOcrV6Engine};
use overglot_ocr::models::{
    ModelManager, ModelManifest, ModelStatus, default_models_root,
};
use serde::Deserialize;
use unicode_normalization::UnicodeNormalization;

#[derive(Deserialize)]
struct Manifest {
    fixtures: Vec<Fixture>,
}

#[derive(Deserialize)]
struct Fixture {
    id: String,
    language: String,
    image: String,
    expected_text: String,
}

struct Stats {
    p50: f64,
    p95: f64,
}

fn stats(mut values: Vec<f64>) -> Stats {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap());
    Stats {
        p50: values[(values.len() - 1) * 50 / 100],
        p95: values[(values.len() - 1) * 95 / 100],
    }
}

fn normalize(text: &str, language: &str) -> String {
    let text: String = text.nfkc().collect();
    if language == "ja" {
        text.chars().filter(|c| !c.is_whitespace()).collect()
    } else {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

fn similarity(a: &str, b: &str) -> f64 {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let max = a.len().max(b.len());
    if max == 0 {
        return 1.0;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        current[0] = i;
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            current[j] = (prev[j] + 1)
                .min(current[j - 1] + 1)
                .min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut current);
    }
    1.0 - prev[b.len()] as f64 / max as f64
}

fn cpu_time_ms() -> f64 {
    // SAFETY: getrusage fills a plain struct; the pointer is valid.
    unsafe {
        let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
        if libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) != 0 {
            return 0.0;
        }
        let usage = usage.assume_init();
        let user = usage.ru_utime.tv_sec as f64 * 1000.0 + usage.ru_utime.tv_usec as f64 / 1000.0;
        let system = usage.ru_stime.tv_sec as f64 * 1000.0 + usage.ru_stime.tv_usec as f64 / 1000.0;
        user + system
    }
}

fn main() -> Result<()> {
    let fixtures_dir = PathBuf::from("tests/fixtures/ocr");
    let manager = ModelManager::new(default_models_root(), ModelManifest::bundled()?);
    if manager.status() == ModelStatus::Missing {
        anyhow::bail!("PP-OCRv6 models are not installed");
    }
    let paths = manager.paths().context("models are incomplete")?;
    let manifest: Manifest =
        toml::from_str(&fs::read_to_string(fixtures_dir.join("manifest.toml"))?)?;

    let fixtures: Vec<(Fixture, Frame)> = manifest
        .fixtures
        .into_iter()
        .map(|fixture| {
            let image = image::open(fixtures_dir.join(&fixture.image))
                .with_context(|| format!("open {}", fixture.image))?
                .to_rgba8();
            let (width, height) = image.dimensions();
            let frame = Frame::new(1, 1, width, height, image.into_raw())?;
            Ok((fixture, frame))
        })
        .collect::<Result<_>>()?;

    let configs = [
        (
            "2 threads, 1x",
            PpOcrV6Config {
                inference_threads: 2,
                ..PpOcrV6Config::default()
            },
        ),
        (
            "4 threads, 1x",
            PpOcrV6Config {
                inference_threads: 4,
                ..PpOcrV6Config::default()
            },
        ),
        (
            "4 threads, 2x",
            PpOcrV6Config {
                inference_threads: 4,
                upscale: 2.0,
                source_language: SourceLanguage::Auto,
                ..PpOcrV6Config::default()
            },
        ),
    ];

    println!(
        "| config | fixture | p50 ms | p95 ms | cpu ms/pass | similarity | exact |"
    );
    println!("|---|---|---:|---:|---:|---:|---|");
    let mut exact_by_config = Vec::new();
    for (label, config) in configs {
        let engine = PpOcrV6Engine::new(&paths, config)?;
        for (fixture, frame) in &fixtures {
            engine.warmup(frame.width(), frame.height())?;
            let mut walls = Vec::with_capacity(10);
            let mut cpus = Vec::with_capacity(10);
            let mut last = OcrOutcome::NoText;
            for _ in 0..10 {
                let cpu_start = cpu_time_ms();
                let start = Instant::now();
                last = engine.recognize(frame)?;
                walls.push(start.elapsed().as_secs_f64() * 1000.0);
                cpus.push(cpu_time_ms() - cpu_start);
            }
            let stats = stats(walls);
            let cpu = cpus.iter().sum::<f64>() / cpus.len() as f64;
            let actual = normalize(last.text().unwrap_or(""), &fixture.language);
            let expected = normalize(&fixture.expected_text, &fixture.language);
            let score = if fixture.language == "none" {
                if last == OcrOutcome::NoText { 1.0 } else { 0.0 }
            } else {
                similarity(&actual, &expected)
            };
            let exact = if fixture.language == "none" {
                last == OcrOutcome::NoText
            } else {
                actual == expected
            };
            println!(
                "| {label} | {} | {:.1} | {:.1} | {:.1} | {:.3} | {} |",
                fixture.id, stats.p50, stats.p95, cpu, score, exact
            );
        }
        exact_by_config.push((label, engine.config().inference_threads, engine.config().upscale));
    }
    Ok(())
}
