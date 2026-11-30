# OCR lexicon data

This directory holds the data that feeds the English gibberish filter in
`overglot-ocr`.

- `lexicon.toml` — committed manifest pinning the upstream source release
  and the downloadable dictionary archive: its URL, byte size, and SHA-256.
- `hunspell-en_US.zip` — **downloaded, not committed** (gitignored). The
  official upstream Hunspell `en_US` dictionary archive. Run
  `scripts/fetch-lexicon.sh` from the repository root to fetch it for tests
  and CI; the application downloads and verifies it against this manifest
  on first start, unpacks the `.aff`/`.dic` pair into the local data
  directory, and consults it through the `spellbook` checker.

## Provenance

| | |
|---|---|
| Upstream | [en-wl/wordlist](https://github.com/en-wl/wordlist) (English Speller Database, formerly SCOWLv2) |
| Pinned release | `rel-2026.02.25` |
| Asset | `hunspell-en_US-2026.02.25.zip` |
| Dictionary | `en_US.dic`, 47,551 entries; `en_US.aff`, 23 affix-rule tables |
| Byte size | 187,271 |
| SHA-256 | `ac8e73310e951d88c52c2cf2ba54ceaca34f8486a81630ac8a75dc5f931179f9` |

The runtime checker expands affix rules on demand, so the effective
vocabulary is the full set of Hunspell wordforms rather than the raw entry
count. Proper first names (`Toni`, `Salvatore`, …) are covered by the
filter's title-case-name allowance. See `crates/overglot-ocr/src/lexicon.rs`
for the verdict logic and
[the OCR guide](../../../docs/book/en/src/ocr.md) for the documented filtering
behavior.

## Fetching for tests

```sh
./scripts/fetch-lexicon.sh
```

The script downloads the pinned archive and verifies it against the byte
size and SHA-256 above (requires `curl` or `wget`, and `sha256sum`);
re-running it is a no-op when the installed archive already matches the
manifest. If the downloaded archive ever stops matching the manifest, treat
it as an upstream drift: investigate before updating the pinned hash.

## License

The dictionary is published by the ESDB project under its MIT-like terms;
see `NOTICE.md` at the repository root and the upstream
[Copyright file](https://github.com/en-wl/wordlist/blob/rel-2026.02.25/Copyright).
