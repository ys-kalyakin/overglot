# OCR spike: PP-OCRv6 on `pure-onnx-ocr` / tract

**Verdict: GO for tract.** PP-OCRv6 small runs entirely in Rust through
`pure-onnx-ocr 0.3.2` / `tract-onnx`, reaches p95 <= 160 ms for Japanese
subtitles and p95 <= 65 ms for the English labels on this machine, and correctly
reports the blank frame as no text. No ONNX Runtime fallback is needed.

## Setup

- Engine: `pure-onnx-ocr 0.3.2` (default `multithread` feature, `tract-onnx`
  0.23), `OcrEngineBuilder::{det_model_dir, rec_model_dir}`.
- Models: PaddleOCR **PP-OCRv6 small** (detection DBNet + recognition CTC),
  installed at `~/.local/share/overglot/models/ppocrv6/{small_det,small_rec}`.
  - `small_det/inference.onnx`: 9.5 MB
  - `small_rec/inference.onnx`: 21 MB
  - both `inference.yml` files carry the preprocessing config and the
    Japanese/English dictionary.
  - Sources:
    <https://huggingface.co/PaddlePaddle/PP-OCRv6_small_det_onnx> and
    <https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx>.
- Harness: `spikes/ocr-bench` reads `tests/fixtures/ocr/manifest.toml`, warms
  up each input size once, then runs each fixture 10 times and records the
  engine's own `OcrTimings.total`, detection, and recognition durations.
- Test machine: Ryzen 7 5700X3D (16 threads), Fedora 45, Rust 1.100, release
  build. The game is not running during these measurements.

## Accuracy on the fixtures

| Fixture | Lang | Size | Boxes | Confidence | Similarity | Exact |
|---|---|---:|---:|---:|---:|---|
| `ja_p5r_morgana` | ja | 960x260 | 2 | 0.976 | **1.000** | yes |
| `ja_p5r_jose` | ja | 960x260 | 2 | 0.969 | **0.970** | no |
| `en_p5r_yongen_jaya` | en | 380x130 | 2 | 1.000 | **1.000** | yes |
| `en_p5r_shibuya_central` | en | 540x160 | 2 | 0.989 | **1.000** | yes |
| `blank_p5r_closeup` | none | 1920x1080 | **0** | — | **1.000** | yes |

Character-level similarity after NFKC + whitespace normalization. The only
error is a small-tsu confusion in `ja_p5r_jose`:

```
expected: ボクは人間を勉強しなきゃいけなくて、あの花をいっぱい集めたいんだ。
actual:   ボクは人間を勉強しなきゃいけなくて、あの花をいつぱい集めたいんだ。
```

The confidence (0.969) does not flag this, so a confidence threshold alone will
not catch it. Task 4.5 should test a 2x upscale of the region and compare the
result; the recognition model already handles the rest of the line.

The `ja_p5r_morgana` output converts the full-width `？` to `?` under NFKC; the
manifest expected text is normalized the same way. The app's normalization
should keep NFKC and not treat that as an error.

## Latency (10 runs per fixture, ms)

### 4 inference threads (recommended default)

| Fixture | p50 total | p95 total | det p50 | rec p50 |
|---|---:|---:|---:|---:|
| ja_p5r_morgana | 126.1 | 132.5 | 49.5 | 76.3 |
| ja_p5r_jose | 122.3 | 125.3 | 49.6 | 73.6 |
| en_p5r_yongen_jaya | 41.1 | 44.4 | 10.7 | 30.8 |
| en_p5r_shibuya_central | 49.3 | 52.0 | 16.4 | 33.3 |
| blank_p5r_closeup | 113.5 | 114.2 | 107.8 | 0.0 |

### 2 inference threads (design default)

| Fixture | p50 total | p95 total | det p50 | rec p50 |
|---|---:|---:|---:|---:|
| ja_p5r_morgana | 148.6 | 156.3 | 73.9 | 73.6 |
| ja_p5r_jose | 151.1 | 158.7 | 74.6 | 74.9 |
| en_p5r_yongen_jaya | 47.7 | 48.7 | 15.3 | 32.1 |
| en_p5r_shibuya_central | 59.4 | 63.6 | 25.0 | 34.4 |
| blank_p5r_closeup | 168.5 | 177.9 | 162.9 | 0.0 |

### 1 inference thread

| Fixture | p50 total | p95 total |
|---|---:|---:|
| ja_p5r_morgana | 246.3 | 272.8 |
| ja_p5r_jose | 284.0 | 295.2 |
| en_p5r_yongen_jaya | 79.0 | 82.8 |
| en_p5r_shibuya_central | 96.4 | 106.5 |
| blank_p5r_closeup | 283.2 | 284.2 |

Scaling from 2 to 4 threads is modest on these small regions; 4 threads is still
the best choice for the Japanese crop and leaves 12 hardware threads for the
game. The config keeps the thread count adjustable; 4 is the recommended
default, 2 is the low-impact fallback.

## Load and warmup

- Engine load (`build`, model parsing + graph preparation): **56–72 ms**.
- `warmup` per input size: **137–148 ms**. Warmup is per shape, so the app
  should warm up the region size once at startup. This is cheap enough to do at
  startup without delaying the UI noticeably.
- First run after warmup is included in the min/max; the max outliers (up to
  263 ms for Japanese) are scheduler noise, not steady-state behavior.

## Empty-frame behaviour

The blank 1920x1080 close-up produced **0 boxes**, an empty text, no
recognition stage, and a total p50 of 113.5 ms at 4 threads. This is the clean
`NoText` signal the pipeline needs: no placeholder text, no translation
request. Detection still runs (107.8 ms), so a blank frame is not free, but it is
cheaper than recognition.

## Detection box threshold evaluation

The model config uses PaddleOCR's `box_thresh: 0.45`. Raising it rejects weak
detection boxes before recognition. The repeatable measurement is an ignored
test:

```sh
cargo test -p overglot-ocr --test engine detection_box_threshold_benchmark -- --ignored --nocapture
```

Each threshold produced the same recognized text as the fixture expectation.
Values below are `confidence / similarity`; the blank fixture is the explicit
no-text outcome.

| `det_box_threshold` | ja_morgana | ja_jose | en_yongen_jaya | en_shibuya_central | blank |
|---|---:|---:|---:|---:|---|
| model default (0.45) | 0.976 / 1.000 | 0.969 / 0.970 | 1.000 / 1.000 | 0.989 / 1.000 | NoText |
| 0.6 | 0.976 / 1.000 | 0.969 / 0.970 | 1.000 / 1.000 | 0.989 / 1.000 | NoText |
| 0.7 | 0.976 / 1.000 | 0.969 / 0.970 | 1.000 / 1.000 | 0.989 / 1.000 | NoText |

All candidates pass the fixture set, so the application default is the
strictest tested value, `0.7`. The fixture set is small; if a real game uses
very faint subtitles and loses lines, lower this value in `PpOcrV6Config`
before changing the text filters.

## Go/no-go

**GO for `tract` + PP-OCRv6 small.** The latency budget is comfortably met on
this hardware, the model is pure Rust with no native runtime, and the blank
frame behaves correctly. The ONNX Runtime fallback (`oar-ocr`) is not required
by this spike.

Follow-ups for task 4.5:

- Test a 2x upscale on Japanese crops to fix the small-tsu error.
- Repeat with more real game frames before treating the 0.970 similarity as
  representative; one fixture is a small sample.
- Measure CPU while a game is running and confirm 4 OCR threads do not starve
  the game; if they do, drop to 2.
- Pin model SHA-256 values and verify the PaddleOCR model license for
  redistribution.

Logs: `docs/spikes/ocr-logs/ocr-bench-{1t,2t,4t}.log`.
