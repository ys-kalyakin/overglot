# OCR lexicon data

This directory holds the data that feeds the English gibberish filter in
`overglot-ocr`.

- `lexicon.toml` — committed manifest pinning the upstream source, generation
  parameters, byte size, and SHA-256 of the word list.
- `en-35.txt` — **generated, not committed** (gitignored). One lowercase
  English word per line, byte-sorted. Run `scripts/fetch-lexicon.sh` from the
  repository root to create it; `build.rs` verifies it against the manifest
  and embeds it into the binary.

## Provenance

| | |
|---|---|
| Upstream | [en-wl/wordlist](https://github.com/en-wl/wordlist) (English Speller Database, formerly SCOWLv2) |
| Pinned release | `rel-2026.02.25` |
| Size / variant | `35`, spelling `A` (American), variant level `1` |
| Generation | `./scowl --db scowl.db word-list 35 A 1` |
| Normalization | split into alphabetic tokens, lowercased, de-duplicated, sorted, one word per line |
| Words | 38,900 |
| Byte size | 345,191 |
| SHA-256 | `19de9d39474325ad82ad6a4997d2de1493a3f22256f930c0c0ece7eb00ae6194` |

Proper first names (`Toni`, `Salvatore`, …) are not part of the size-35 list
(ESDB ranks them at size 50); the filter's title-case-name allowance covers
them. See `crates/overglot-ocr/src/lexicon.rs` for the verdict logic and
`docs/ocr.md` for the documented filtering behavior.

## Regenerating

```sh
./scripts/fetch-lexicon.sh
```

The script clones the upstream repository at the pinned tag into a local
cache (requires `git`, `python3` with its `sqlite3` module, `make`, and
`sha256sum`), builds the ESDB database, generates and normalizes the list,
verifies the byte size and SHA-256 above, and installs `en-35.txt`
atomically. Re-running it is a no-op when the installed file already matches
the manifest. If the generated list ever stops matching the manifest, treat
it as an upstream drift: investigate before updating the pinned hash.

## License

The list is derived from ESDB and is distributed under its MIT-like terms;
see `NOTICE.md` at the repository root and the upstream
[Copyright file](https://github.com/en-wl/wordlist/blob/rel-2026.02.25/Copyright).
