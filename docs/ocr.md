# OCR

overglot recognizes Japanese and English subtitles locally with **PP-OCRv6
small** through `pure-onnx-ocr` / `tract`. No image leaves the machine.

## Engine

- Crate: `crates/overglot-ocr` (`overglot_ocr::engine::PpOcrV6Engine`).
- Runtime: `pure-onnx-ocr 0.3.2` on `tract-onnx`, pure Rust, no C/C++ runtime.
- Models: PP-OCRv6 small detection (DBNet) + recognition (CTC), one pair for
  Japanese and English.
- The engine runs on the pipeline's blocking OCR worker, one job at a time.
  `warmup(width, height)` compiles the inference plan for the region shape once
  at startup.
- Language inference: kana or CJK ideographs imply `ja`, otherwise `en`. The
  configured `auto`/`ja`/`en` source mode overrides the inferred value.
- The explicit `NoText` outcome is produced when no line survives filtering.
  There is no placeholder text and no translation request.
- Detection box score threshold defaults to `0.7` (the model config uses
  `0.45`). The stricter value rejects weak false detections; the fixture
  measurement is in `docs/spikes/ocr.md`.

### Duplicate suppression

One recognition pass can return overlapping or repeated boxes for the same
subtitle. Before reading-order assembly, `assemble` keeps one occurrence when:

- two lines have identical normalized text (NFKC, whitespace removed); the
  highest-confidence detection wins;
- two boxes overlap substantially (IoU at least 0.5) and their text is
  near-identical (similarity at least 0.85); the higher-confidence line wins.

Overlapping boxes with clearly different text are both kept, because they may
contain different parts of a line. Disjoint lines with different text are never
merged.

Exact duplicate text is collapsed even when the boxes are disjoint. A frame that
contains the same full subtitle twice is almost always a detector duplication;
the rare cost is that a deliberate two-line layout repeating the same text loses
one copy.

### Reading-order assembly

After duplicate suppression, `assemble` groups boxes that share a physical text
line using their vertical position and detected box height. Boxes on one
physical line are joined with a space for English and without a separator for
Japanese; the normalized text of each physical line is then joined with a
newline. A single-line subtitle therefore contains no artificial line break,
while a two-line subtitle keeps both lines as separate lines of one subtitle
block. NFKC normalization and whitespace collapse run per physical line, so a
full-width variant is normalized without losing the line boundary.

The English lexical check still runs on a flattened copy of the whole block;
newline characters are not part of the checked text.

### Block geometry

The result also exposes the retained detections as ordered blocks with their
normalized text, confidence, and frame-local rectangle. Blocks are grouped from
horizontally adjacent boxes on the same physical line; independent labels that
happen to share a row stay separate, so an in-place overlay can place one card
per label instead of covering the whole row. Adjacent fragments of one label
are merged into one block with the union of their rectangles.

Coordinates are captured-frame pixels with the frame's top-left origin, not
monitor coordinates. If `ocr.upscale` is greater than `1.0`, detector
coordinates are divided by that factor before the blocks are exposed. The
assembled text remains the panel-mode contract; block geometry is additional
information for the in-place mode. A result with text but no geometry still
works in panel mode and does not invent positions for in-place mode.

### Noise filtering

After the confidence and `min_chars` checks, each line is checked for
plausible subtitle content:

- control, private-use, replacement, and invisible formatting characters are
  rejected;
- a line is rejected when too few characters belong to the active language's
  allowed set (kana, CJK, Latin, digits, and common punctuation for Japanese;
  Latin, digits, and common punctuation for English);
- too few letters, kana, or ideographs (a line dominated by symbols) is
  rejected;
- long runs are rejected, and sequences built from at most three distinct
  characters are treated as degenerate repetition. Natural long prose is not
  rejected merely because its alphabet is small;
- recognized silence, hesitation, and emphasis patterns made only of dialogue
  punctuation are preserved. NFKC normalization still applies, so `……`
  becomes `......` in the output.

The filter is tuned to keep valid short interjections, names, numbers, and
mixed-script names; it does not reject plausible-looking HUD or UI text. There
are no new configuration fields: `ocr.confidence` and `ocr.min_chars` still
control the user-facing thresholds.

### English lexical plausibility

The per-line checks above cannot tell a real English word from a word-shaped
texture hallucination (`IFONFSFNTINFI`, `AMRUL ANCE`, `LCOOG TAYI`). After the
physical lines are normalized and flattened into one block, English blocks
therefore get one more conservative check; Japanese blocks are never lexically
filtered.

The check splits the block into alphabetic tokens and scores it with three
signals:

- **Coverage** — the fraction of characters in four-letter-or-longer tokens
  that are accounted for by the installed English Hunspell dictionary (47,551
  entries, downloaded at runtime; see `crates/overglot-ocr/data/README.md`).
  Tokens of one to three letters are short content and never require a hit.
  Title-case tokens count as names; OCR-glued tokens count when dictionary
  segments cover at least 80% of their characters (`Watchyourself!`,
  `GetthetruckawavfromtheCasino!`).
- **Anchors** — a lexicon word (two or more characters), a title-case name,
  or a common function word (`the`, `you`, `for`, `a`, `i`, …) as a standalone
  token, or lexicon segments covering at least half of a glued token (`take`
  plus `home` inside `TakeSalvatorehome.`). A lone OCR letter — for example
  the `C` inside a license plate — never anchors a block.
- **Shape** — implausible runs: five or more consonants in a row, three or
  more vowels in a row, three identical letters in a row, or a token without
  vowels.

A block is rejected only when several independent signals agree and no anchor
protects it: coverage below 0.35 with no anchor; coverage below 0.55 with no
anchor and a shape-bad token; or every long token shape-bad with no anchor.
The thresholds are compile-time constants covered by tests, not user settings.
Rejections produce `NoText`, so no translation request and no panel entry
follows, and the pipeline's existing `NoText` accounting covers them.

The filter is deliberately biased toward preservation: valid dialogue with one
unknown word, proper names (`Toni? It's JD.`), numbers, short interjections,
and glued words are kept. Correctly recognized world text (`AMBULANCE`,
license plates without gibberish, menu labels) is not rejected either; that
needs a semantic or geometry filter, which is out of scope here.

**Fail-open.** The lexicon is the official upstream Hunspell `en_US`
dictionary, pinned and checksum-verified: the application downloads the
archive named in `crates/overglot-ocr/data/lexicon.toml` on first start,
verifies the pinned size and SHA-256, unpacks the `.aff`/`.dic` pair, and
installs it atomically under `$XDG_DATA_HOME/overglot/lexicon/`. The word
oracle is the pure-Rust `spellbook` checker, so the effective vocabulary is
the full set of Hunspell wordforms. While the dictionary is absent (first
start offline, a failed download, or a checksum mismatch) the filter fails
open — no English block is lexically rejected, a one-time warning is logged,
and the installation is retried on the next start. `scripts/fetch-lexicon.sh`
downloads and verifies the same pinned archive for tests and CI.

**Observability.** Rejected blocks are logged at debug level with the block
text and its coverage/anchor/shape signals. Run with `RUST_LOG=debug` to see
them; normal blocks are never logged.

**Provenance and license.** The word list comes from the English Speller
Database (ESDB, formerly SCOWLv2), release `rel-2026.02.25`, under MIT-like
terms; the verbatim notice lives in `NOTICE.md`, the pinned generation recipe
and checksum in `crates/overglot-ocr/data/README.md` and
`crates/overglot-ocr/data/lexicon.toml`.

### Configuration

From `config.toml`:

```toml
[ocr]
engine = "ppocr-v6"
confidence = 0.5      # 0..=1
min_chars = 2         # 1..=100
threads = 2           # 1..=16; 2 is the default, 4 is the low-latency option
```

`PpOcrV6Config` additionally takes `source_language` and `upscale` (1.0–4.0).
The configured default is `upscale = 1.0`; see the benchmark below for why.

## Models

### Manifest

The embedded manifest is `crates/overglot-ocr/models/ppocrv6-small.toml`. It
pins, for each file, a relative destination, HTTPS URL, byte size, and SHA-256:

| File | Size | SHA-256 (prefix) |
|---|---:|---|
| `small_det/inference.onnx` | 9,880,512 | `d73e0058…` |
| `small_det/inference.yml` | 885 | `193f4352…` |
| `small_rec/inference.onnx` | 21,159,378 | `5435fd74…` |
| `small_rec/inference.yml` | 150,579 | `ab078671…` |

Sources:
<https://huggingface.co/PaddlePaddle/PP-OCRv6_small_det_onnx> and
<https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx>.

The model license and redistribution terms still need review before packaging
them. The application downloads the same verified files when they are not
bundled.

### Installation

`ModelManager` (`crates/overglot-ocr/src/models.rs`) uses these paths:

```text
$XDG_DATA_HOME/overglot/models/ppocrv6/small_det/inference.onnx
$XDG_DATA_HOME/overglot/models/ppocrv6/small_det/inference.yml
$XDG_DATA_HOME/overglot/models/ppocrv6/small_rec/inference.onnx
$XDG_DATA_HOME/overglot/models/ppocrv6/small_rec/inference.yml
```

- `status()` reports `Missing`, `Partial`, `Ready` (sizes match), or
  `Corrupt { file }`.
- `verify()` checks size and SHA-256 for every file.
- `install()` verifies installed files, then uses a verified bundled copy if one
  is configured, otherwise downloads each missing/corrupt file to a temporary
  file, verifies it, and renames it atomically. A failed download or checksum
  error leaves an existing file untouched and leaves no temporary file behind.
- `install(downloader, allow_download = false)` returns `MissingModels` with the
  list of files. A network failure maps to `Offline` and the settings UI
  explains that models are required.
- `remove()` deletes the engine directory; OCR becomes unavailable until a
  reinstall.
- `paths()` returns the detection and recognition directories only when every
  file exists with the right size.

The real downloader uses `reqwest` blocking with rustls. The installer is
tested with a fake downloader for success, checksum mismatch, interrupted
download, offline first run, bundled installation, repair, and removal. The
checksums above are also checked against the local models when present.

### Settings entry points

The settings UI calls:

- **Inspect:** `ModelManager::status()` and `verify()`.
- **Download / repair:** `install_with_progress()`, which reports per-file
  progress.
- **Remove:** `remove()`.
- **Enable OCR:** build `PpOcrV6Engine` from `paths()` after verification.

## Benchmark

Machine: Ryzen 7 5700X3D (16 threads), Fedora 45, release build. Fixtures are
the real game frames in `tests/fixtures/ocr/` (two Japanese, two English, one
blank). Ten runs per fixture after a per-size warmup.

Full log: `docs/spikes/ocr-logs/engine-bench.log`.

| Config | Fixture | p50 ms | p95 ms | CPU ms/pass | Similarity | Exact |
|---|---|---:|---:|---:|---:|---|
| 2 threads, 1x | ja_p5r_morgana | 160.5 | 168.8 | 303.9 | 1.000 | yes |
| 2 threads, 1x | ja_p5r_jose | 162.1 | 170.1 | 295.6 | 0.970 | no |
| 2 threads, 1x | en_p5r_yongen_jaya | 48.9 | 50.5 | 94.5 | 1.000 | yes |
| 2 threads, 1x | en_p5r_shibuya_central | 61.1 | 64.3 | 125.4 | 1.000 | yes |
| 2 threads, 1x | blank_p5r_closeup | 173.2 | 183.4 | 279.1 | 1.000 | yes |
| 4 threads, 1x | ja_p5r_morgana | 125.7 | 142.3 | 305.2 | 1.000 | yes |
| 4 threads, 1x | ja_p5r_jose | 126.8 | 131.0 | 292.6 | 0.970 | no |
| 4 threads, 1x | en_p5r_yongen_jaya | 45.5 | 46.7 | 101.4 | 1.000 | yes |
| 4 threads, 1x | en_p5r_shibuya_central | 54.4 | 56.1 | 129.6 | 1.000 | yes |
| 4 threads, 1x | blank_p5r_closeup | 135.7 | 140.7 | 318.0 | 1.000 | yes |
| 4 threads, 2x | ja_p5r_morgana | 152.7 | 159.7 | 346.3 | 1.000 | yes |
| 4 threads, 2x | ja_p5r_jose | 152.4 | 163.1 | 329.8 | 0.970 | no |
| 4 threads, 2x | en_p5r_yongen_jaya | 74.0 | 74.9 | 179.5 | 1.000 | yes |
| 4 threads, 2x | en_p5r_shibuya_central | 90.0 | 92.1 | 216.1 | 1.000 | yes |
| 4 threads, 2x | blank_p5r_closeup | 545.3 | 562.7 | 716.3 | 1.000 | yes |

### Interpretation

- At 1x, Japanese p95 is **169 ms with 2 threads** and **142 ms with 4
  threads**. Total CPU per pass is essentially the same (~300 ms); 4 threads
  reduces wall time by parallelizing it.
- **2x upscale is rejected as a default.** It does not fix the one Japanese
  error (`いっぱい` recognized as `いつぱい`) and makes blank-frame detection
  five times slower (545 ms). It can stay as an opt-in experiment, but 1x is the
  production default.
- The one accuracy miss is a small-tsu confusion with confidence 0.969, so a
  confidence threshold will not catch it. Expanding the fixture set and trying
  a different recognition model (or a targeted post-correction) is future work.
- The default is **2 threads** to reduce contention with the game. Use **4
  threads** when the game leaves CPU headroom; it is a ~20% wall-time win at
  the same total CPU.
- Blank frames are not free: detection still runs for ~136 ms at 4 threads.
  The pipeline should still avoid OCR unless the frame changed.

### Budget check

The chosen defaults (PP-OCRv6 small, 2 threads, 1x) meet the measured budget:
Japanese p95 170 ms, English p95 64 ms, blank-frame detection p95 183 ms. This
is well below the 500 ms settle timer and leaves room for the translation
request.

## Privacy

Frames are converted to RGB locally and passed to the local ONNX engine. Only
recognized text is handed to translation. Model downloads are the only network
traffic from this crate.
