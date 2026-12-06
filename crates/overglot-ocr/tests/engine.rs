use std::{fs, path::PathBuf};

use overglot_core::{Frame, OcrEngine, OcrOutcome, TranslationContext, TranslationRequest};
use overglot_ocr::engine::{PpOcrV6Config, PpOcrV6Engine};
use overglot_ocr::models::{ModelManager, ModelManifest, ModelStatus, default_models_root};
use overglot_ocr::text::infer_language;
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

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/ocr")
}

fn normalize(text: &str) -> String {
    let nfkc: String = text.nfkc().collect();
    let has_japanese = nfkc.chars().any(|character| {
        matches!(
            character,
            '\u{3040}'..='\u{30FF}'
                | '\u{3400}'..='\u{4DBF}'
                | '\u{4E00}'..='\u{9FFF}'
                | '\u{F900}'..='\u{FAFF}'
        )
    });
    if has_japanese {
        nfkc.chars()
            .filter(|character| !character.is_whitespace())
            .collect()
    } else {
        nfkc.split_whitespace().collect::<Vec<_>>().join(" ")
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

#[test]
fn pp_ocr_v6_recognizes_the_fixtures_with_confidence() {
    let manager = ModelManager::new(default_models_root(), ModelManifest::bundled().unwrap());
    if manager.status() == ModelStatus::Missing {
        eprintln!("PP-OCRv6 models are absent; skipping the recognition fixture test");
        return;
    }
    let paths = manager.paths().expect("models are installed");
    let engine = PpOcrV6Engine::new(
        &paths,
        PpOcrV6Config {
            inference_threads: 4,
            ..PpOcrV6Config::default()
        },
    )
    .unwrap();
    assert_eq!(engine.name(), "ppocr-v6");

    let manifest: Manifest =
        toml::from_str(&fs::read_to_string(fixtures_dir().join("manifest.toml")).unwrap()).unwrap();

    for fixture in &manifest.fixtures {
        let path = fixtures_dir().join(&fixture.image);
        let image = image::open(&path).unwrap().to_rgba8();
        let (width, height) = image.dimensions();
        let frame = Frame::new(1, 1, width, height, image.into_raw()).unwrap();
        engine.warmup(width, height).unwrap();
        let outcome = engine.recognize(&frame).unwrap();

        match fixture.language.as_str() {
            "none" => {
                assert_eq!(outcome, OcrOutcome::NoText, "{}", fixture.id);
                assert!(outcome.text().is_none());
                let context = TranslationContext::new(vec![], "", "ru").unwrap();
                assert!(
                    TranslationRequest::new(outcome.text().unwrap_or(""), context, 1).is_err(),
                    "{} must not produce a translation request",
                    fixture.id
                );
            }
            _ => {
                let text = outcome
                    .text()
                    .unwrap_or_else(|| panic!("{}: no text", fixture.id));
                let confidence = outcome.confidence().unwrap();
                let score = similarity(&normalize(text), &normalize(&fixture.expected_text));
                eprintln!(
                    "{}: confidence={confidence:.3} similarity={score:.3} text={text:?}",
                    fixture.id
                );
                assert!(confidence > 0.5, "{} confidence", fixture.id);
                assert!(score >= 0.95, "{} similarity {score}", fixture.id);
                assert_eq!(
                    outcome.language(),
                    Some(if fixture.language == "ja" {
                        overglot_core::Language::Ja
                    } else {
                        overglot_core::Language::En
                    }),
                    "{} language",
                    fixture.id
                );
            }
        }
    }
}

fn crop_rows(frame: &Frame, top: u32, bottom: u32) -> Frame {
    let width = frame.width();
    let row_bytes = width as usize * 4;
    let start = top as usize * row_bytes;
    let end = bottom as usize * row_bytes;
    Frame::new(
        frame.generation(),
        frame.seq(),
        width,
        bottom - top,
        frame.rgba()[start..end].to_vec(),
    )
    .unwrap()
}

#[test]
fn a_text_band_crop_preserves_fixture_recall() {
    let manager = ModelManager::new(default_models_root(), ModelManifest::bundled().unwrap());
    if manager.status() == ModelStatus::Missing {
        eprintln!("PP-OCRv6 models are absent; skipping the text-band crop recall test");
        return;
    }
    let paths = manager.paths().expect("models are installed");
    let engine = PpOcrV6Engine::new(
        &paths,
        PpOcrV6Config {
            inference_threads: 4,
            ..PpOcrV6Config::default()
        },
    )
    .unwrap();
    let manifest: Manifest =
        toml::from_str(&fs::read_to_string(fixtures_dir().join("manifest.toml")).unwrap()).unwrap();

    for fixture in manifest
        .fixtures
        .iter()
        .filter(|fixture| fixture.language != "none")
    {
        let path = fixtures_dir().join(&fixture.image);
        let image = image::open(&path).unwrap().to_rgba8();
        let (width, height) = image.dimensions();
        let frame = Frame::new(1, 1, width, height, image.into_raw()).unwrap();
        engine.warmup(width, height).unwrap();
        let full = engine.recognize(&frame).unwrap();
        let full_text = full
            .text()
            .unwrap_or_else(|| panic!("{}: no text", fixture.id))
            .to_owned();
        let full_blocks = full.blocks().expect("text has blocks");
        assert!(!full_blocks.is_empty(), "{}: no blocks", fixture.id);

        let top = full_blocks
            .iter()
            .map(|block| block.rect().y())
            .min()
            .unwrap()
            .saturating_sub(24);
        let bottom = full_blocks
            .iter()
            .map(|block| block.rect().bottom())
            .max()
            .unwrap()
            .saturating_add(24)
            .min(height);
        let crop = crop_rows(&frame, top, bottom);
        engine.warmup(width, crop.height()).unwrap();
        let cropped = engine.recognize(&crop).unwrap();

        assert_eq!(cropped.text(), Some(full_text.as_str()), "{}", fixture.id);
        assert_eq!(
            cropped.blocks().map(|blocks| blocks.len()),
            Some(full_blocks.len()),
            "{}",
            fixture.id
        );
    }
}

#[test]
fn two_line_fixture_preserves_a_physical_line_break() {
    let manager = ModelManager::new(default_models_root(), ModelManifest::bundled().unwrap());
    if manager.status() == ModelStatus::Missing {
        eprintln!("PP-OCRv6 models are absent; skipping the two-line fixture check");
        return;
    }
    let manifest: Manifest =
        toml::from_str(&fs::read_to_string(fixtures_dir().join("manifest.toml")).unwrap()).unwrap();
    let fixture = manifest
        .fixtures
        .iter()
        .find(|fixture| fixture.id == "ja_p5r_morgana")
        .expect("the two-line Japanese fixture is present");
    let path = fixtures_dir().join(&fixture.image);
    let image = image::open(&path).unwrap().to_rgba8();
    let (width, height) = image.dimensions();
    let frame = Frame::new(1, 1, width, height, image.into_raw()).unwrap();
    let paths = manager.paths().expect("models are installed");
    let engine = PpOcrV6Engine::new(&paths, PpOcrV6Config::default()).unwrap();
    engine.warmup(width, height).unwrap();
    let outcome = engine.recognize(&frame).unwrap();
    let text = outcome
        .text()
        .unwrap_or_else(|| panic!("{}: no text", fixture.id));
    assert!(
        text.contains('\n'),
        "{} must keep its physical line break, got {text:?}",
        fixture.id
    );
}

#[test]
#[ignore = "manual detection-threshold measurement; needs the installed models"]
fn detection_box_threshold_benchmark() {
    let manager = ModelManager::new(default_models_root(), ModelManifest::bundled().unwrap());
    if manager.status() == ModelStatus::Missing {
        eprintln!("PP-OCRv6 models are absent; skipping the detection-threshold benchmark");
        return;
    }
    let paths = manager.paths().expect("models are installed");
    let manifest: Manifest =
        toml::from_str(&fs::read_to_string(fixtures_dir().join("manifest.toml")).unwrap()).unwrap();

    for threshold in [None, Some(0.6), Some(0.7)] {
        let engine = PpOcrV6Engine::new(
            &paths,
            PpOcrV6Config {
                inference_threads: 4,
                det_box_threshold: threshold,
                ..PpOcrV6Config::default()
            },
        )
        .unwrap();
        let mut warmed = std::collections::HashSet::new();
        let mut all_ok = true;
        println!("det_box_threshold={threshold:?}");
        for fixture in &manifest.fixtures {
            let path = fixtures_dir().join(&fixture.image);
            let image = image::open(&path).unwrap().to_rgba8();
            let (width, height) = image.dimensions();
            let frame = Frame::new(1, 1, width, height, image.into_raw()).unwrap();
            if warmed.insert((width, height)) {
                engine.warmup(width, height).unwrap();
            }
            let outcome = engine.recognize(&frame).unwrap();
            let (ok, text, confidence) = match (&outcome, fixture.language.as_str()) {
                (OcrOutcome::NoText, "none") => (true, "<no text>".to_owned(), 0.0),
                (OcrOutcome::NoText, _) => (false, "<no text>".to_owned(), 0.0),
                (
                    OcrOutcome::Text {
                        text, confidence, ..
                    },
                    "none",
                ) => (false, text.clone(), *confidence),
                (
                    OcrOutcome::Text {
                        text, confidence, ..
                    },
                    _,
                ) => {
                    let score = similarity(&normalize(text), &normalize(&fixture.expected_text));
                    (
                        score >= 0.95 && *confidence > 0.5,
                        text.clone(),
                        *confidence,
                    )
                }
            };
            all_ok &= ok;
            println!(
                "  {:<24} ok={:<5} confidence={confidence:.3} text={text}",
                fixture.id, ok
            );
        }
        println!("  verdict={}", if all_ok { "PASS" } else { "FAIL" });
    }
}

#[test]
fn language_inference_handles_mixed_scripts() {
    assert_eq!(infer_language("こんにちは"), overglot_core::Language::Ja);
    assert_eq!(infer_language("Hello world"), overglot_core::Language::En);
    assert_eq!(
        infer_language("ボクは Joker だ"),
        overglot_core::Language::Ja
    );
    assert_eq!(infer_language("1234 !?"), overglot_core::Language::En);
}
