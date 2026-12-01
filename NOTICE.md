# Third-party notices

Overglot is licensed under `MIT OR Apache-2.0`. This file carries the
copyright and source notices for third-party material that is embedded in or
distributed with the application.

## Overglot

Copyright 2026 ys-kalyakin. Licensed under `MIT OR Apache-2.0`; see
[`LICENSE-MIT`](LICENSE-MIT) and [`LICENSE-APACHE`](LICENSE-APACHE).

## Bergamot offline engine (translateLocally)

The offline Bergamot engine is not bundled with overglot. Settings downloads
the pinned prebuilt `translateLocally` release artifact on demand, verifies its
SHA-256, and installs the extracted binary under the user's data directory.

- Source: https://github.com/XapaJIaMnu/translateLocally
- Copyright (c) 2021 Nikolay Bogoychev, University of Edinburgh.
- License: MIT, reproduced below.

The binary is built on the Bergamot/Marian translation engine
(https://github.com/browsermt/bergamot-translator and
https://github.com/marian-nmt/marian, MPL-2.0/MIT), with intgemm,
sentencepiece, and other third-party components. On Linux it dynamically links
the system Qt 6 libraries (LGPL) and `libarchive` (BSD). The translation models
are Mozilla's `translations-models` artifacts, distributed under MPL-2.0
(https://github.com/mozilla/firefox-translations-models); the model package
catalog records the per-package attribution.

```
MIT License

Copyright (c) 2021 Nikolay Bogoychev, University of Edinburgh.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## English dictionary (ESDB / SCOWL)

The English dictionary consulted by the gibberish filter in `overglot-ocr`
(see `crates/overglot-ocr/data/README.md`) is the official Hunspell `en_US`
dictionary published with the English Speller Database (ESDB, previously
known as SCOWLv2) release `rel-2026.02.25`; the application downloads the
pinned upstream archive on first start:

- Source: https://github.com/en-wl/wordlist
- License: MIT-like terms, reproduced verbatim below. For a dictionary of
  this size and dialect no additional upstream copyright applies.
- The same notice accompanies any distributed copy of the dictionary.

```
Copyright 2000-2026 by Kevin Atkinson

Permission to use, copy, modify, distribute, and sell any part of the English
Speller Database (ESDB, previously known as SCOWLv2), or word lists
created from it, is hereby granted without fee, provided that the above
copyright notice appears in all copies and that both the above copyright
notice and this notice appear in supporting documentation.  Kevin Atkinson
makes no representations about the suitability of this database for any
purpose.  It is provided "as is" without express or implied warranty.

ESDB is derived from many sources, most of which are in the Public Domain.
Data from the Corpus of Contemporary American English (COCA) was also used.

All data from COCA comes from 3-gram data that is not freely available;
however, the usage is within the rights given by the NDA that was signed when
purchasing the data.  More information on COCA is available at
https://www.english-corpora.org/coca/.

The primary source of words for ESDB comes from 12dicts and ENABLE2K.  Both
are in the Public Domain, but Alan Beale <biljir@pobox.com> deserves special
credit as he is the author of 12dicts and a major contributor to ENABLE2K.  In
addition, he gave me an incredible amount of feedback and created a number of
special lists in order to help improve the overall quality of ESDB.
```

## OCR test fixtures

`tests/fixtures/ocr/` contains screenshots from *Persona 5 Royal* (Atlus),
sourced via RPGamer and RPGFan. These files are not covered by the project's
MIT/Apache-2.0 license. They are included only as local OCR verification
fixtures; no permission is granted to reuse them in marketing or to
redistribute them separately. See `tests/fixtures/ocr/README.md` for
provenance.

## Landing page screenshots

`docs/book/landing/assets/` contains original screenshots and the same frames
with Overglot's overlay renderer applied, from *Persona 3 Reload* (Atlus/SEGA),
*Grand Theft Auto IV*, and *Grand Theft Auto: Liberty City Stories* (Rockstar
Games). They are used only as illustrative examples of the overlay, are not
covered by the project's MIT/Apache-2.0 license, and remain the property of
their respective owners. Overglot is not affiliated with or endorsed by the
rights holders. The screenshots will be removed on request.

- Persona 3 Reload: `persona-3-reload-{dorm,night}.jpg` and
  `persona-3-reload-{dorm,night}-translated.jpg`, from
  https://p3re.jp/en/
- Grand Theft Auto IV: `gta-iv-subtitles.jpg` and
  `gta-iv-subtitles-translated.jpg`, frame from
  https://www.youtube.com/watch?v=gWcmvKXQnFY
- Grand Theft Auto: Liberty City Stories: `gta-lcs-subtitles.jpg`,
  `gta-lcs-subtitles-translated.jpg`, and `gta-lcs-panel.jpg`, captured
  locally by the project author
