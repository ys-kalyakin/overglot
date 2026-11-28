//! Runtime-loaded English dictionary and the conservative block-level verdict.
//!
//! The dictionary is the official upstream Hunspell en_US release pinned in
//! `data/lexicon.toml`; it is installed on first start by
//! [`crate::lexicon_install`] and consulted through the pure-Rust
//! `spellbook` checker. An unloaded dictionary fails open: blocks are kept
//! and a one-time warning is logged, so OCR availability never depends on
//! the filter.

use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use spellbook::Dictionary;
use tracing::debug;

/// Tokens shorter than this are short content and never require a hit.
const SHORT_TOKEN_CHARS: usize = 4;
/// Segmentation is capped at this many characters per token. The recorded
/// corpus contains glued dialogue up to 41 characters
/// (`GetthetruckawavfromtheCasinobeforeitblows!`).
const MAX_TOKEN_CHARS: usize = 64;
/// Dictionary segments must be at least this long (plus `a` and `i`) for a
/// glued token to count as known.
const MIN_SEGMENT_CHARS: usize = 3;
/// Coverage only counts segments of at least this length, so short
/// coincidental matches (`coo` inside `LCOOG`) cannot rescue a block.
const MIN_COVER_SEGMENT_CHARS: usize = 4;
/// A glued token counts as known when segments cover this fraction.
const TOKEN_KNOWN_COVERAGE: f64 = 0.8;
/// Rule 1 threshold from `design.md`.
const COVERAGE_REJECT: f64 = 0.35;
/// Rule 2 threshold from `design.md`.
const COVERAGE_SHAPE_REJECT: f64 = 0.55;
/// Consonant runs at least this long make a token shape-bad.
const MAX_CONSONANT_RUN: usize = 5;
/// Vowel runs at least this long make a token shape-bad.
const MAX_VOWEL_RUN: usize = 3;
/// Identical-letter runs at least this long make a token shape-bad.
const MAX_IDENTICAL_RUN: usize = 3;

/// Common function words that anchor a block even when nothing else in it is
/// recognizable. All lowercase; matched against standalone tokens.
const FUNCTION_WORDS: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "if", "of", "at", "by", "for", "with", "about", "to",
    "from", "in", "on", "out", "up", "down", "is", "are", "was", "were", "be", "been", "am", "do",
    "does", "did", "have", "has", "had", "will", "would", "can", "could", "should", "shall", "may",
    "might", "must", "not", "no", "yes", "i", "you", "he", "she", "it", "we", "they", "me", "him",
    "her", "us", "them", "my", "your", "his", "its", "our", "their", "this", "that", "these",
    "those", "there", "here", "what", "who", "when", "where", "why", "how", "so", "as", "than",
    "then", "now",
];

/// The installed Hunspell dictionary, loaded once. `None` until
/// [`init_installed`](fn.init_installed) loads a usable pair (the filter
/// then fails open).
static WORDS: OnceLock<Option<Dictionary>> = OnceLock::new();

static WARNED_UNAVAILABLE: AtomicBool = AtomicBool::new(false);

fn words() -> &'static Option<Dictionary> {
    WORDS.get_or_init(|| None)
}

/// Loads the installed `.aff`/`.dic` pair into the filter. Later calls keep
/// the first result: when either file is missing or unusable the dictionary
/// stays unavailable for this process.
pub fn init_installed(aff: &Path, dic: &Path) -> bool {
    WORDS.get_or_init(|| load_dictionary(aff, dic));
    lexicon_available()
}

fn load_dictionary(aff: &Path, dic: &Path) -> Option<Dictionary> {
    let load = || -> std::io::Result<(String, String)> {
        let aff = std::fs::read_to_string(aff)?;
        let dic = std::fs::read_to_string(dic)?;
        Ok((aff, dic))
    };
    let (aff_text, dic_text) = match load() {
        Ok(pair) => pair,
        Err(error) => {
            tracing::warn!(
                %error,
                aff = %aff.display(),
                dic = %dic.display(),
                "could not read the installed English dictionary"
            );
            return None;
        }
    };
    match Dictionary::new(&aff_text, &dic_text) {
        Ok(dictionary) => Some(dictionary),
        Err(error) => {
            tracing::warn!(
                %error,
                "the installed English dictionary is unusable"
            );
            None
        }
    }
}

/// Whether the installed dictionary has been loaded and the English
/// gibberish filter is active. False until [`init_installed`](fn.init_installed)
/// succeeds; OCR then fails open.
pub fn lexicon_available() -> bool {
    words().is_some()
}

/// Case-insensitive lookup against the installed dictionary.
#[cfg(test)]
pub(crate) fn contains(word: &str) -> bool {
    let Some(dictionary) = words() else {
        return false;
    };
    dictionary.check(&word.to_lowercase())
}

/// Logs the unavailable-lexicon warning once per process.
///
/// Returns whether this call emitted the warning.
fn warn_unavailable_once() -> bool {
    !WARNED_UNAVAILABLE.swap(true, Ordering::Relaxed)
}

/// The observable signals behind a block verdict.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BlockSignals {
    /// Known characters divided by characters in tokens of length 4 or
    /// more; 1.0 when the block has no long tokens.
    pub coverage: f64,
    /// A lexicon word, title-case name, or function word appears anywhere in
    /// the block, including inside OCR-glued tokens.
    pub anchor: bool,
    /// Every long token is shape-bad.
    pub shape_all_bad: bool,
    /// At least one long token is shape-bad.
    pub shape_any_bad: bool,
}

impl BlockSignals {
    /// The conservative multi-signal rejection rules from `design.md`:
    ///
    /// ```text
    /// coverage < 0.35 and no anchor                       -> reject
    /// coverage < 0.55 and no anchor and any shape-bad     -> reject
    /// every long token shape-bad and no anchor            -> reject
    /// otherwise                                           -> keep
    /// ```
    ///
    /// Blocks with no long tokens always keep (their coverage is 1.0).
    pub(crate) fn is_rejected(&self) -> bool {
        if self.coverage < COVERAGE_REJECT && !self.anchor {
            return true;
        }
        if self.coverage < COVERAGE_SHAPE_REJECT && !self.anchor && self.shape_any_bad {
            return true;
        }
        if self.shape_all_bad && !self.anchor {
            return true;
        }
        false
    }
}

/// Whether an English block is credible subtitle content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Keep,
    Reject,
}

/// Splits text into maximal ASCII-alphabetic tokens.
fn tokens(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let bytes = text.as_bytes();
    let mut start = None;
    for (index, byte) in bytes.iter().enumerate() {
        if byte.is_ascii_alphabetic() {
            start.get_or_insert(index);
        } else if let Some(begin) = start.take() {
            // Token bytes are ASCII, so the byte range is a char boundary.
            found.push(&text[begin..index]);
        }
    }
    if let Some(begin) = start {
        found.push(&text[begin..]);
    }
    found
}

fn is_title_case(token: &str) -> bool {
    let mut chars = token.chars();
    match chars.next() {
        Some(first) => first.is_uppercase() && chars.all(char::is_lowercase),
        None => false,
    }
}

/// A title-case name is at least two characters (`C` inside `1C5241` is an
/// OCR letter, `Toni` is a name).
fn is_title_case_name(token: &str) -> bool {
    token.chars().count() >= 2 && is_title_case(token)
}

fn is_vowel(character: char) -> bool {
    matches!(character, 'a' | 'e' | 'i' | 'o' | 'u')
}

/// Long-token shape signals: implausible consonant/vowel/identical runs or
/// a token without any vowel.
fn is_shape_bad(lower: &str) -> bool {
    if lower.is_empty() {
        return false;
    }
    let mut consonant_run = 0usize;
    let mut vowel_run = 0usize;
    let mut identical_run = 0usize;
    let mut previous = None;
    let mut has_vowel = false;
    for character in lower.chars() {
        if is_vowel(character) {
            has_vowel = true;
            consonant_run = 0;
            vowel_run += 1;
        } else {
            vowel_run = 0;
            consonant_run += 1;
        }
        if Some(character) == previous {
            identical_run += 1;
        } else {
            identical_run = 1;
        }
        previous = Some(character);
        if consonant_run >= MAX_CONSONANT_RUN
            || vowel_run >= MAX_VOWEL_RUN
            || identical_run >= MAX_IDENTICAL_RUN
        {
            return true;
        }
    }
    !has_vowel
}

/// Best character coverage achievable by gluing dictionary segments over the
/// lowercase token. Segments are at least `min_segment` long; uncovered
/// characters may be skipped. The known-ness pass (`MIN_SEGMENT_CHARS`)
/// also allows the single letters `a` and `i`. Tokens longer than
/// `MAX_TOKEN_CHARS` are not segmented at all.
fn best_segmentation_covered(
    lower: &str,
    min_segment: usize,
    is_word: &dyn Fn(&str) -> bool,
) -> usize {
    let length = lower.len();
    if length == 0 || length > MAX_TOKEN_CHARS {
        return 0;
    }
    // `best[position]` is the maximum covered prefix length reaching that
    // byte offset. Tokens are ASCII, so bytes are chars.
    let mut best = vec![0usize; length + 1];
    for position in 0..length {
        let covered = best[position];
        // Skip an uncovered character.
        best[position + 1] = best[position + 1].max(covered);
        // Single-letter segments belong to the known-ness pass only.
        if min_segment == MIN_SEGMENT_CHARS && matches!(&lower[position..position + 1], "a" | "i") {
            best[position + 1] = best[position + 1].max(covered + 1);
        }
        for end in (position + min_segment)..=length {
            if is_word(&lower[position..end]) {
                best[end] = best[end].max(covered + (end - position));
            }
        }
    }
    best[length]
}

struct TokenEvaluation {
    /// Characters covered by lexicon hits or accepted segmentation.
    covered: usize,
    /// Total characters in the token.
    total: usize,
    shape_bad: bool,
}

/// Evaluates a long token (at least `SHORT_TOKEN_CHARS` characters).
fn evaluate_long_token(token: &str, is_word: &dyn Fn(&str) -> bool) -> TokenEvaluation {
    let lower = token.to_lowercase();
    let total = lower.len();
    let shape_bad = is_shape_bad(&lower);
    if is_word(&lower) || is_title_case_name(token) {
        return TokenEvaluation {
            covered: total,
            total,
            shape_bad,
        };
    }
    // Segmentation for known-ness allows three-letter segments; the
    // resulting coverage figure only trusts four-letter segments and above.
    let glued = best_segmentation_covered(&lower, MIN_SEGMENT_CHARS, is_word);
    if glued as f64 >= TOKEN_KNOWN_COVERAGE * total as f64 {
        return TokenEvaluation {
            covered: total,
            total,
            shape_bad,
        };
    }
    let covered = best_segmentation_covered(&lower, MIN_COVER_SEGMENT_CHARS, is_word);
    TokenEvaluation {
        covered,
        total,
        shape_bad,
    }
}

/// Computes the block signals against an injected lexicon lookup.
pub(crate) fn block_signals_with(text: &str, is_word: &dyn Fn(&str) -> bool) -> BlockSignals {
    let mut long_tokens: Vec<TokenEvaluation> = Vec::new();
    let mut anchor = false;
    for token in tokens(text) {
        let lower = token.to_lowercase();
        // A single-letter token only anchors through the function-word
        // list (`a`, `i`); the size-35 lexicon also contains lone letters
        // (`C` as a note or grade), which must not anchor `1C5241 RORCAT`.
        if FUNCTION_WORDS.contains(&lower.as_str())
            || (lower.chars().count() >= 2 && is_word(&lower))
            || is_title_case_name(token)
        {
            anchor = true;
        }
        if lower.len() >= SHORT_TOKEN_CHARS {
            long_tokens.push(evaluate_long_token(token, is_word));
        }
    }
    // Known tokens anchor the block through their words (their covered
    // count is the full token), and so do unknown tokens whose credible
    // segments cover at least half the token (`take`+`home` inside
    // `TakeSalvatorehome`); small fragments like `cent` inside
    // `LFONECENTINFI` do not anchor anything.
    if long_tokens
        .iter()
        .any(|token| token.covered * 2 >= token.total)
    {
        anchor = true;
    }

    let total: usize = long_tokens.iter().map(|token| token.total).sum();
    let covered: usize = long_tokens.iter().map(|token| token.covered).sum();
    let coverage = if total == 0 {
        1.0
    } else {
        covered as f64 / total as f64
    };
    let shape_all_bad = !long_tokens.is_empty() && long_tokens.iter().all(|t| t.shape_bad);
    let shape_any_bad = long_tokens.iter().any(|t| t.shape_bad);
    BlockSignals {
        coverage,
        anchor,
        shape_all_bad,
        shape_any_bad,
    }
}

/// Evaluates a block against an injected lookup; `None` models an
/// unavailable lexicon and fails open.
pub(crate) fn verdict_with(
    text: &str,
    is_word: Option<&dyn Fn(&str) -> bool>,
) -> (BlockSignals, Verdict) {
    match is_word {
        Some(is_word) => {
            let signals = block_signals_with(text, is_word);
            let verdict = if signals.is_rejected() {
                Verdict::Reject
            } else {
                Verdict::Keep
            };
            (signals, verdict)
        }
        None => {
            let signals = BlockSignals {
                coverage: 1.0,
                anchor: true,
                shape_all_bad: false,
                shape_any_bad: false,
            };
            (signals, Verdict::Keep)
        }
    }
}

/// The English block verdict over the installed lexicon. Rejections are
/// logged at debug level with the signals; an unavailable lexicon fails
/// open with a one-time warning.
pub(crate) fn english_block_verdict(text: &str) -> Verdict {
    let Some(dictionary) = words() else {
        if warn_unavailable_once() {
            tracing::warn!(
                "English dictionary is unavailable; the OCR gibberish filter fails open. \
                 It is installed on the next start with network access."
            );
        }
        return Verdict::Keep;
    };
    let (signals, verdict) = verdict_with(text, Some(&|word| dictionary.check(word)));
    if verdict == Verdict::Reject {
        debug!(
            block = text,
            coverage = signals.coverage,
            anchor = signals.anchor,
            shape_all_bad = signals.shape_all_bad,
            shape_any_bad = signals.shape_any_bad,
            "OCR gibberish filter rejected an English block"
        );
    }
    verdict
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// A miniature offline lexicon for mechanics tests that must not depend
    /// on the installed list.
    fn mini_lookup<'a>(words: &'a [&'a str]) -> impl Fn(&str) -> bool + 'a {
        let set: HashSet<&str> = words.iter().copied().collect();
        move |word: &str| set.contains(word)
    }

    /// Where the pinned dictionary archive is expected: `OVERGLOT_LEXICON_ARCHIVE`
    /// when set, otherwise the repository's downloaded data file.
    fn lexicon_archive() -> std::path::PathBuf {
        if let Some(path) = std::env::var_os("OVERGLOT_LEXICON_ARCHIVE") {
            return std::path::PathBuf::from(path);
        }
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("data")
            .join("hunspell-en_US.zip")
    }

    /// Skips scenario tests when the dictionary archive has not been
    /// downloaded. Unpacks it through the installer so the same code path
    /// the runtime uses is exercised.
    fn require_lexicon() -> bool {
        if lexicon_available() {
            return true;
        }
        let Ok(manifest) = crate::lexicon_install::LexiconManifest::bundled() else {
            eprintln!("skipping: the lexicon manifest does not parse");
            return false;
        };
        let archive = lexicon_archive();
        if !archive.exists() {
            eprintln!("skipping: dictionary archive not downloaded; run scripts/fetch-lexicon.sh");
            return false;
        }
        let root = tempfile::tempdir().expect("test tempdir");
        let installer = crate::lexicon_install::LexiconInstaller::new(root.path(), manifest);
        // Point the installer at the downloaded archive instead of the network.
        std::fs::create_dir_all(installer.root()).unwrap();
        std::fs::copy(&archive, installer.archive_path()).unwrap();
        if !installer
            .install_with_downloader(&HttpDownloaderStub, false)
            .unwrap_or(false)
        {
            eprintln!(
                "skipping: the dictionary archive at {} is unusable",
                archive.display()
            );
            return false;
        }
        if !init_installed(&installer.aff_path(), &installer.dic_path()) {
            eprintln!("skipping: the installed dictionary did not load");
            return false;
        }
        true
    }

    /// Never downloads; used so `install_with_downloader(false)` unpacks a
    /// locally provided archive.
    struct HttpDownloaderStub;
    impl crate::models::Downloader for HttpDownloaderStub {
        fn download(
            &self,
            _url: &str,
            _writer: &mut dyn std::io::Write,
            _progress: &mut dyn FnMut(u64, Option<u64>),
        ) -> Result<(), crate::models::ModelError> {
            Err(crate::models::ModelError::Offline)
        }
    }

    fn verdict_with_mini(words: &[&str], text: &str) -> Verdict {
        verdict_with(text, Some(&mini_lookup(words))).1
    }

    #[test]
    fn tokenization_splits_on_non_alphabetic() {
        assert_eq!(tokens("LC9028 IFONFSFNTINFI"), vec!["LC", "IFONFSFNTINFI"]);
        assert_eq!(tokens("He's JD."), vec!["He", "s", "JD"]);
        assert_eq!(tokens("!? ……"), Vec::<&str>::new());
    }

    #[test]
    fn title_case_detection() {
        assert!(is_title_case("Toni"));
        assert!(is_title_case("Watchyourself"));
        assert!(!is_title_case("AMRUL"));
        assert!(!is_title_case("TakeSalvatorehome"));
        assert!(!is_title_case("take"));
        assert!(!is_title_case(""));
    }

    #[test]
    fn shape_flags_match_the_design_examples() {
        assert!(is_shape_bad("ifonfsfntinfi")); // NFSSFNT consonant run of 6
        assert!(is_shape_bad("amriiiance")); // III vowel and identical runs
        assert!(is_shape_bad("frffway")); // FRFFW consonant run
        assert!(is_shape_bad("beautiful")); // eau is a vowel run of 3
        assert!(is_shape_bad("bcdfg")); // no vowels at all
        assert!(!is_shape_bad("saboteurs"));
        assert!(!is_shape_bad("take"));
        assert!(!is_shape_bad("makina"));
    }

    #[test]
    fn short_and_glued_content_is_kept() {
        // Single-letter/short interjections and numbers have no long tokens.
        assert_eq!(verdict_with_mini(&[], "No!"), Verdict::Keep);
        assert_eq!(verdict_with_mini(&[], "42"), Verdict::Keep);
        assert_eq!(verdict_with_mini(&[], "!?"), Verdict::Keep);
        assert_eq!(verdict_with_mini(&[], "Hm... ok"), Verdict::Keep);
    }

    #[test]
    fn segmentation_recovers_ocr_glued_tokens() {
        let words = [
            "take", "the", "truck", "from", "casino", "watch", "your", "self", "home",
        ];
        // watch+your+self covers 100% of the token.
        assert_eq!(verdict_with_mini(&words, "Watchyourself!"), Verdict::Keep);
        // `awav` (OCR-mangled `away`) leaves 24/28 covered: known at >= 80%.
        assert_eq!(
            verdict_with_mini(&words, "GetthetruckawavfromtheCasino!"),
            Verdict::Keep
        );
        // `salvatore` is not in this miniature set: take+home still cover
        // 8/17, which is above rule 1's threshold.
        assert_eq!(
            verdict_with_mini(&words, "TakeSalvatorehome."),
            Verdict::Keep
        );
    }

    #[test]
    fn segmentation_cap_limits_token_length() {
        // 68 characters exceed the 64-character cap, so the token is never
        // segmented and stays unknown.
        let glued = "take".repeat(17);
        assert_eq!(verdict_with_mini(&["take"], &glued), Verdict::Reject);
    }

    #[test]
    fn recorded_corpus_regressions() {
        // Dialogue from the recorded sessions that must survive.
        let words = ["get", "the", "truck", "from", "casino", "before", "blows"];
        assert_eq!(
            verdict_with_mini(&words, "GetthetruckawavfromtheCasinobeforeitblows!"),
            Verdict::Keep
        );
        // Hallucinations from the recorded sessions that must fail. A lone
        // OCR letter is neither a name nor an anchor even when the lexicon
        // contains that letter, and a four-character fragment does not
        // anchor or rescue a block.
        let words = ["ones", "cent", "c"];
        for text in [
            "1C5241 RORCAT",
            "1C9028 IFONFCFNTINFI",
            "LEONESFNTINFI",
            "LFONECENTINFI",
        ] {
            assert_eq!(
                verdict_with_mini(&words, text),
                Verdict::Reject,
                "expected rejection of {text:?}"
            );
        }
    }

    #[test]
    fn garbage_blocks_are_rejected() {
        let words = ["take", "out", "the", "for", "a", "it", "run"];
        for text in [
            "IFONFSFNTINFI",
            "AMRUL ANCE",
            "AMRIIIANCE",
            "LC9028 IFONFSFNTINFI",
            "LCOOG TAYI",
            "LC9673 FRFFWAY",
        ] {
            assert_eq!(
                verdict_with_mini(&words, text),
                Verdict::Reject,
                "expected rejection of {text:?}"
            );
        }
    }

    #[test]
    fn valid_dialogue_is_kept_even_with_unknown_words() {
        // `sindacco` survives as a title-case name; `makina` has no hit but
        // the function words anchor the block.
        let words = ["take", "out", "the", "for", "a", "it", "run", "saboteurs"];
        assert_eq!(
            verdict_with_mini(&words, "Take out the Sindacco saboteurs!"),
            Verdict::Keep
        );
        assert_eq!(
            verdict_with_mini(&words, "He's makina a run for it!"),
            Verdict::Keep
        );
        // `Toni` is a title-case name; `JD` is a short token.
        assert_eq!(verdict_with_mini(&words, "Toni? It's JD."), Verdict::Keep);
    }

    #[test]
    fn a_single_anchor_protects_an_unknown_word() {
        assert_eq!(
            verdict_with_mini(&["the"], "the zaqwsxderfv"),
            Verdict::Keep
        );
    }

    #[test]
    fn coverage_only_counts_four_character_segments() {
        // `away` inside `zawayz` is a credible four-character segment.
        let signals = block_signals_with("zawayz", &mini_lookup(&["away"]));
        assert!((signals.coverage - 4.0 / 6.0).abs() < 1e-9);
        assert!(signals.anchor);
        // `way` inside `zwayz` is too short to count toward coverage.
        let signals = block_signals_with("zwayz", &mini_lookup(&["way"]));
        assert!((signals.coverage - 0.0).abs() < 1e-9);
        assert!(!signals.anchor);
    }

    #[test]
    fn three_character_segments_still_recognize_glued_tokens() {
        // get+the+truck+from+the+casino covers 24/28: known at >= 80% even
        // though the coverage figure ignores three-letter segments.
        let words = ["get", "the", "truck", "from", "casino"];
        assert_eq!(
            verdict_with_mini(&words, "GetthetruckawavfromtheCasino!"),
            Verdict::Keep
        );
    }

    #[test]
    fn unavailable_lexicon_fails_open() {
        let (signals, verdict) = verdict_with("IFONFSFNTINFI", None);
        assert_eq!(verdict, Verdict::Keep);
        assert!((signals.coverage - 1.0).abs() < 1e-9);
        assert!(signals.anchor);
    }

    #[test]
    fn unavailable_warning_is_emitted_once() {
        // The flag is process-global; exactly one of two consecutive calls
        // reports a fresh warning.
        let first = warn_unavailable_once();
        let second = warn_unavailable_once();
        assert_eq!(first, !second);
    }

    #[test]
    fn rejection_logging_carries_the_signals() {
        if !require_lexicon() {
            return;
        }
        let subscriber = std::sync::Arc::new(CaptureSubscriber::default());
        let events_source = std::sync::Arc::clone(&subscriber);
        tracing::subscriber::with_default(subscriber, || {
            assert_eq!(english_block_verdict("AMRUL ANCE"), Verdict::Reject);
        });
        let events = events_source.events();
        let rejection = events
            .iter()
            .find(|fields| fields.iter().any(|(name, _)| name == "coverage"))
            .expect("a rejection event was captured");
        let field = |name: &str| {
            rejection
                .iter()
                .find(|(field_name, _)| field_name == name)
                .map(|(_, value)| value.clone())
                .unwrap_or_else(|| panic!("missing field {name}"))
        };
        assert_eq!(
            field("message"),
            "OCR gibberish filter rejected an English block"
        );
        assert_eq!(field("block"), "AMRUL ANCE");
        let coverage: f64 = field("coverage").parse().unwrap();
        assert!(coverage < 0.30, "coverage {coverage} should be low");
        assert_eq!(field("anchor"), "false");
    }

    #[test]
    fn normal_blocks_are_not_logged_as_rejections() {
        let subscriber = std::sync::Arc::new(CaptureSubscriber::default());
        let events_source = std::sync::Arc::clone(&subscriber);
        tracing::subscriber::with_default(subscriber, || {
            assert_eq!(
                verdict_with_mini(
                    &["take", "out", "the", "saboteurs"],
                    "Take out the Sindacco saboteurs!"
                ),
                Verdict::Keep
            );
        });
        assert!(
            events_source.events().is_empty(),
            "normal blocks must not log rejection events"
        );
    }

    /// Captures structured tracing events without a subscriber dependency.
    #[derive(Default)]
    struct CaptureSubscriber {
        events: std::sync::Mutex<Vec<Vec<(String, String)>>>,
    }

    impl CaptureSubscriber {
        fn events(&self) -> Vec<Vec<(String, String)>> {
            self.events.lock().unwrap().clone()
        }
    }

    impl tracing::Subscriber for CaptureSubscriber {
        fn enabled(&self, _metadata: &tracing::Metadata<'_>) -> bool {
            true
        }

        fn new_span(&self, _span: &tracing::span::Attributes<'_>) -> tracing::Id {
            tracing::Id::from_u64(1)
        }

        fn record(&self, _span: &tracing::Id, _values: &tracing::span::Record<'_>) {}

        fn record_follows_from(&self, _span: &tracing::Id, _follows: &tracing::Id) {}

        fn event(&self, event: &tracing::Event<'_>) {
            let mut visitor = FieldCollector::default();
            event.record(&mut visitor);
            self.events.lock().unwrap().push(visitor.fields);
        }

        fn enter(&self, _id: &tracing::Id) {}

        fn exit(&self, _id: &tracing::Id) {}
    }

    #[derive(Default)]
    struct FieldCollector {
        fields: Vec<(String, String)>,
    }

    impl tracing::field::Visit for FieldCollector {
        fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
            self.fields
                .push((field.name().to_owned(), format!("{value:?}")));
        }

        fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
            self.fields
                .push((field.name().to_owned(), value.to_owned()));
        }

        fn record_f64(&mut self, field: &tracing::field::Field, value: f64) {
            self.fields
                .push((field.name().to_owned(), format!("{value}")));
        }

        fn record_bool(&mut self, field: &tracing::field::Field, value: bool) {
            self.fields
                .push((field.name().to_owned(), value.to_string()));
        }
    }

    // ------------------------------------------------------------------
    // Scenario tests against the real installed lexicon. These carry the
    // observed live-corpus behavior; they run once scripts/fetch-lexicon.sh
    // has populated data/en-35.txt (always the case in CI).
    // ------------------------------------------------------------------

    #[test]
    fn installed_lexicon_lookup_is_case_insensitive() {
        if !require_lexicon() {
            return;
        }
        assert!(contains("ambulance"));
        assert!(contains("AMBULANCE"));
        assert!(contains("Saboteurs"));
        assert!(contains("REINFORCEMENTS"));
        assert!(!contains("ifonfsfntinfi"));
        assert!(!contains("amrul"));
    }

    #[test]
    fn installed_lexicon_covers_the_dialogue_corpus() {
        if !require_lexicon() {
            return;
        }
        for word in [
            "ambulance",
            "saboteurs",
            "reinforcements",
            "take",
            "home",
            "watch",
            "your",
            "self",
            "truck",
            "casino",
        ] {
            assert!(contains(word), "missing expected word {word:?}");
        }
    }

    #[test]
    fn installed_lexicon_rejects_observed_garbage() {
        if !require_lexicon() {
            return;
        }
        for text in [
            "IFONFSFNTINFI",
            "FONFCFNTINFI",
            "LFONFSFNTINFI",
            "AMRUL ANCE",
            "AMRIIIANCE",
            "AMRIIIANCF",
            "LC9028 IFONFSFNTINFI",
            "LC9673 FRFFWAY",
            "LCOOG TAYI",
        ] {
            assert_eq!(
                english_block_verdict(text),
                Verdict::Reject,
                "expected rejection of {text:?}"
            );
        }
    }

    #[test]
    fn installed_lexicon_preserves_valid_dialogue() {
        if !require_lexicon() {
            return;
        }
        for text in [
            "Take out the Sindacco saboteurs!",
            "Watchyourself!",
            "TakeSalvatorehome.",
            "GetthetruckawavfromtheCasino!",
            "Toni? It's JD.",
            "He's makina a run for it!",
            "AMBULANCE",
        ] {
            assert_eq!(
                english_block_verdict(text),
                Verdict::Keep,
                "expected preservation of {text:?}"
            );
        }
    }

    #[test]
    fn installed_lexicon_has_no_single_letter_or_short_hits_required() {
        if !require_lexicon() {
            return;
        }
        // A block of only short tokens never reaches the lexicon.
        assert_eq!(english_block_verdict("It's a 42 ok!"), Verdict::Keep);
    }
}
