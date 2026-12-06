# OCR

Overglot recognizes subtitles locally with **PP-OCRv6 small**. The detection
and recognition models support Japanese and English, run on the CPU, and never
send image data anywhere.

## Engine and models

- Engine: PP-OCRv6 small detection (DBNet) plus recognition (CTC).
- Runtime: pure Rust `tract`, with one OCR job at a time on the pipeline's
  blocking worker.
- One model pair covers Japanese and English; language is inferred from kana or
  CJK characters, otherwise English. **Auto**, **Japanese**, or **English** in
  the source language setting overrides the inference.
- Models are about 31 MB in total and are downloaded through **Download /
  repair** on the Capture page.

The model manager reports:

- **Missing** — no files;
- **Partial** — some files are absent;
- **Ready** — sizes match;
- **Corrupt** — a file is damaged.

**Download / repair** verifies existing files, downloads only missing or corrupt
ones to a temporary file, checks size and SHA-256, and renames them into place
atomically. A failed download or checksum error leaves the old file untouched.
**Remove models** deletes the engine directory; OCR is unavailable until a
reinstall.

Models are installed under:

```text
$XDG_DATA_HOME/overglot/models/ppocrv6/
  small_det/inference.onnx
  small_det/inference.yml
  small_rec/inference.onnx
  small_rec/inference.yml
```

The default path downloads the pinned files from Hugging Face. A packaged build
may include the same verified files. The PP-OCRv6 model license and
redistribution terms still need review before models are bundled in packages.

## From pixels to a subtitle line

The selected region is cropped from each frame. Cutouts are filled with
transparent black before OCR and also stop contributing to change detection.

The engine:

1. detects text boxes;
2. suppresses duplicate boxes — identical normalized text keeps the
   highest-confidence detection; overlapping boxes with near-identical text keep
   the higher-confidence one;
3. groups boxes on the same physical line using their vertical position and
   height;
4. joins English fragments with spaces and Japanese fragments without a
   separator;
5. joins separate physical lines with newlines, so a two-line subtitle remains
   one entry with two lines;
6. exposes block rectangles for **In place** mode.

A deliberate two-line layout that repeats the same text may lose one copy,
because exact duplicates are collapsed even when their boxes are disjoint.

## Noise filtering

After the confidence and minimum-character checks, each line is checked for
plausible subtitle content:

- control, private-use, replacement, and invisible formatting characters are
  rejected;
- too few characters from the active language's allowed set are rejected;
- lines dominated by symbols are rejected;
- long runs and degenerate repetition built from at most three distinct
  characters are rejected;
- recognized silence, hesitation, and emphasis made only of dialogue punctuation
  are preserved. NFKC normalization applies, so `……` becomes `......`.

The filter is tuned to keep short interjections, names, numbers, mixed-script
names, and valid dialogue. It does not reject plausible-looking HUD or menu text.
Panel mode leaves those labels to custom filters. In-place mode adds a per-block
dialogue-plausibility gate before translation, described below.

### English lexical check

English blocks get an additional conservative check against the official
Hunspell `en_US` dictionary (47,551 entries). The dictionary is downloaded on
first start (about 187 KB), verified by size and SHA-256, and installed under:

```text
$XDG_DATA_HOME/overglot/lexicon/
```

The check combines dictionary coverage, anchors such as known words and names,
and implausible word shapes. It rejects only when several signals agree and no
anchor protects the block. Japanese blocks are never lexically filtered.

The filter **fails open**: while the dictionary is absent — first start offline,
failed download, or checksum mismatch — no English block is rejected, a
one-time warning is logged, and the download is retried on the next start.

Rejected blocks are logged at debug level with their coverage and shape signals
when `RUST_LOG=debug` is set.

### Custom filters

Advanced → **OCR** accepts custom regular expressions, one per line:

- they apply to the active profile in both panel and in-place modes;
- up to 64 patterns of 512 characters each;
- matching fragments are removed before the minimum-length check, the other
  heuristics, and translation;
- matching is case-sensitive unless the pattern uses `(?i)`;
- an invalid expression is reported and ignored.

Both modes apply the filters to each recognized text block. In-place mode also
rejects a block that looks like a HUD counter, minimap label, or license plate
(`LC5241`, `01:03`) before queueing it for translation. A block emptied by a
filter or rejected as non-dialogue produces no card, and a card already shown
for it is removed. Short labels such as `MAP` still pass. The panel-only
`pipeline.min_text_chars` limit is not applied in in-place mode.

Use custom filters for a specific game's HUD, timer, or overlay text that
survives the built-in rules. Test on real frames before relying on a pattern.

## Tuning

| Setting | Default | Range | Effect |
|---|---|---|---|
| **Confidence** | `0.5` | `0..=1` | Lower keeps weaker detections; higher reduces noise |
| **Minimum characters** | `2` | `1..=100` | Short lines below this are ignored |
| **Threads** | `2` | `1..=16` | More threads reduce wall time at similar CPU cost |

The detection box score threshold is stricter internally than the model config,
which rejects weak false detections. `ocr.confidence` is the user-facing
threshold.

### OCR contrast

Profiles → **OCR contrast** enables grayscale contrast normalization for the
active game profile. It helps light pixel text over bright or patterned
backgrounds that raw detection misses. The setting is off by default and
profile-owned; it affects only the OCR input, while change detection, background
plate grouping, and overlay geometry keep using the original frame. Enable it
for a specific game when one subtitle line is consistently missing, and disable
it if false detections appear.

Measured PP-OCRv6 small, 1× upscale, after warmup, on the reference machine:

| Fixture | 2 threads p95 | 4 threads p95 |
|---|---:|---:|
| Japanese, Morgana | 168.8 ms | 142.3 ms |
| Japanese, Jose | 170.1 ms | 131.0 ms |
| English, Yongen-Jaya | 50.5 ms | 46.7 ms |
| English, Shibuya Central | 64.3 ms | 56.1 ms |
| Blank frame | 183.4 ms | 140.7 ms |

- 4 threads are about a 20% wall-time win at roughly the same total CPU. Use
  them when the game leaves headroom.
- 2× upscale is not the default: it did not fix the one Japanese error and made
  blank-frame detection about five times slower (545 ms). Keep 1× for normal
  play.
- OCR runs only after the changed-frame gate reports a change. Identical frames,
  sub-threshold noise, and suppressed typewriter prefixes do not run OCR.

The defaults meet the budget: Japanese p95 is about 170 ms, English about 64 ms,
well below the 500 ms settle window.

## Diagnostics

The Advanced page shows OCR counters:

- `transient_lines_dropped` — lines that disappeared before settling;
- `duplicate_lines_suppressed` — repeated detections collapsed in one pass;
- `short_text_ignored` — panel-mode lines below `min_chars` or `min_text_chars`;
- `truncated_variants_suppressed` — partial variants replaced by a fuller line;
- `filter_fragments_removed` — fragments removed by custom regexes;
- `filtered_text_ignored` — blocks emptied by custom regexes;
- `non_dialogue_ignored` — in-place blocks rejected as HUD or plates;
- `display_drops` — lines dropped by the bounded display queue.

These counters are for tuning, not for normal play. A high
`filtered_text_ignored` may mean the region includes too much HUD; a high
`short_text_ignored` may mean `min_chars` is too strict for the game.

## Privacy

Frames are converted to RGB locally and passed to the local ONNX engine. Only
recognized text is handed to translation. Model and dictionary downloads are the
only network traffic from OCR. See [Privacy](privacy.md).
