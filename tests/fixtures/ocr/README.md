# OCR fixtures

Real game frames used to calibrate OCR accuracy and latency.

| ID | Language | Region | Expected text |
|---|---|---|---|
| `ja_p5r_morgana` | ja | 960x260 | このワガハイを描こうってのか？ちゃんと素材の良さを引き出せよ？ |
| `ja_p5r_jose` | ja | 960x260 | ボクは人間を勉強しなきゃいけなくて、あの花をいっぱい集めたいんだ。 |
| `en_p5r_yongen_jaya` | en | 380x130 | Yongen-Jaya Backstreets |
| `en_p5r_shibuya_central` | en | 540x160 | Shibuya Central Street |
| `blank_p5r_closeup` | none | 1920x1080 | *(empty)* |

Each fixture stores the cropped region used by OCR and the full frame it came
from. `manifest.toml` records the crop rectangle, expected normalized text, and
provenance. The expected text is compared with line breaks and spacing
flattened; OCR itself preserves the physical line breaks of a two-line
subtitle. `validate.py` loads every fixture, checks the crop against the full
frame, and checks that the set covers two Japanese, two English, and one blank
frame.

## Sources

- Japanese dialogue: *Persona 5 Royal* (Atlus), Japanese screenshots via
  RPGamer, 2019-08-16:
  <https://rpgamer.com/2019/08/more-japanese-screenshots-released-for-persona-5-royal/>
  (originals `persona-5-royal_2019-08-15_001.jpg` and `_030.jpg`; via Gematsu).
- English location labels and blank close-up: *Persona 5 Royal* (Atlus), English
  screenshots via RPGFan:
  <https://www.rpgfan.com/gallery/persona-5-royal-screenshots/>
  (originals `Persona-5-Royal-Screenshot-139.jpg`, `-140.jpg`, `-138.jpg`).

The screenshots are copyrighted game material and are excluded from the
project's MIT/Apache-2.0 license. They are committed only as local verification
fixtures; no permission is granted to use them in marketing or to redistribute
them separately. See [`NOTICE.md`](../../../NOTICE.md).

## Notes

- The Japanese dialogue uses a stylized game font and a speech-bubble
  background. That is intentional: it is harder than clean UI text and closer to
  real subtitles.
- The English location labels are white text on black with a strong outline.
  The `en_p5r_shibuya_central` crop also contains a small shop sign; OCR should
  filter it or at least not let it dominate the expected text.
- The blank frame is a character close-up with no readable text. OCR must return
  the explicit no-text outcome, not hallucinated text.

## Validate

```sh
python3 tests/fixtures/ocr/validate.py
```

The Rust OCR crate will load the same manifest in its integration tests.
