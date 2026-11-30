# DeepSeek benchmark

**Verdict: GO.** `deepseek-flash` with thinking disabled translates Japanese and
English game lines into Russian with acceptable latency for the 500 ms settle
pipeline. Context improves consistency but does not fix every name/pronoun
choice; a game glossary is the main quality lever.

## Setup

- Date: 2026-11-26.
- Endpoint: `https://api.deepseek.com/chat/completions`.
- Model: `deepseek-flash`, thinking disabled, temperature 0, `max_tokens=512`.
- Five fixture-style lines (three Japanese, two English location labels).
- Two modes per line: no context, and with up to two previous lines plus game
  notes.
- Three measured runs per line/mode, plus a warmup request. 30 requests total.
- Client: debug build, timeout 20 s, one retry, 150 ms pause between requests.
- Script: `crates/overglot-translation/tests/deepseek_bench.rs` (ignored).
- Raw log: `docs/spikes/deepseek-bench.log`.

## Latency and tokens

| Mode | Requests | p50 | p95 | Mean |
|---|---:|---:|---:|---:|
| All | 30 | 748 ms | 1297 ms | 882 ms |
| No context | 15 | 732 ms | 3034 ms | 950 ms |
| With context | 15 | 748 ms | 1297 ms | 815 ms |

- Total prompt tokens: 3,234.
- Total completion tokens: 469.
- Average per request: ~108 prompt + ~16 completion tokens.
- The 3,034 ms no-context outlier was a cold/network spike; the next run for the
  same line was 716 ms. p95 is sensitive to that outlier.
- Context adds ~30–60 prompt tokens per request. It did not add wall time in
  this sample; the with-context p95 was lower because it had no outlier.

## Quality samples

No context:

```text
このワガハイを描こうってのか？ちゃんと素材の良さを引き出せよ？
-> Ты собираешься рисовать меня, Вагахая? Сумей как следует раскрыть достоинства материала!
   / Ты собираешься рисовать меня? Постарайся как следует передать все достоинства натуры, ясно?

ボクは人間を勉強しなきゃいけなくて、あの花をいっぱい集めたいんだ。
-> Мне нужно изучать людей, и я хочу собрать много тех цветов.

待って！まだ話は終わってないよ。
-> Подожди! Мы ещё не закончили разговор.

Yongen-Jaya Backstreets -> Йонгэн-Дзяя, задворки / Йонген-Джая, задворки
Shibuya Central Street  -> Центральная улица Сибуи
```

With context and game notes:

```text
このワガハイを描こうってのか？...
-> Ты собираешься рисовать самого меня? Смотри, передай всё очарование натуры как следует!

待って！まだ話は終わってないよ。
-> Подожди! Разговор ещё не закончен.

Yongen-Jaya Backstreets -> Задворки Ёнгэн-дзяи / Йонген-Джая, переулки
Shibuya Central Street  -> Сибуя, Центральная улица
```

Observations:

- Dialogue lines are consistently translated; no empty or instruction-like
  output appeared.
- `ワガハイ` is a first-person pronoun. Without a glossary the model alternates
  between treating it as a name (`Вагахая`) and a pronoun. Game notes should
  include `ワガハイ = я (Моргана)` or a preferred rendering.
- English location names are transliterated inconsistently (`Йонгэн-Дзяя`,
  `Йонген-Джая`, `Ёнгэн-дзяи`). A glossary entry such as
  `Yongen-Jaya = Ёнгэн-Джая` is needed for consistent UI.
- Output hygiene removed nothing from these samples; the model followed the
  "translation only" instruction.
- With context, `Разговор ещё не закончен` is slightly more natural than the
  no-context variants, but both are acceptable.

## Budget

The pipeline budget for a changed subtitle is settle (500 ms) + OCR p95 (~170 ms)
+ provider p95 (~1.3 s) + overlay render, about 2 seconds worst case in this
sample. That is acceptable for dialogue subtitles. If provider latency rises,
the existing timeout/retry and linger policy bound the visible delay; no
streaming is needed for the MVP.

## Streaming follow-up (2026-11-27)

The MVP conclusion above was written before streaming. A later five-line
measurement with the same preset, no context, and `stream: true` produced:

| metric | p50 | p95 |
|---|---:|---:|
| time to first token | 445 ms | 576 ms |
| full response | 638 ms | 823 ms |

The first streamed text arrived roughly 0.2–0.3 s before the full translation,
so streaming is used to reduce perceived latency while the final text remains
authoritative. See `docs/book/en/src/performance.md` for the full table and the
`real_openai_stream` test.

## Reproduce

```sh
OVERGLOT_TRANSLATION_API_KEY="$(cat key-file)" \
  cargo test -p overglot-translation --test deepseek_bench \
  -- --ignored --nocapture

OVERGLOT_TRANSLATION_API_KEY="$(cat key-file)" \
  cargo test -p overglot-translation --test real_openai_stream \
  -- --ignored --nocapture
```

The key is read from the environment only and is not printed by the test.
