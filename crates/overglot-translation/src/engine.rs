use std::{future::Future, pin::Pin, sync::Arc, time::Duration, time::Instant};

use overglot_core::{
    EngineKind, LanguagePair, TranslationDeltaSink, TranslationError, TranslationRequest,
    Translator, text_matches_target_language,
};

pub use overglot_core::infer_source_language;

use crate::cache::{CacheKey, TranslationCache};
use crate::hygiene::clean_output;

/// A translation result tagged with the engine that produced it. A cached hit
/// carries the engine identity that created the entry; a translated result
/// carries the engine that served the line — which may be a fallback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TranslationOutcome {
    Cached { text: String, engine: EngineKind },
    Translated { text: String, engine: EngineKind },
}

impl TranslationOutcome {
    pub fn text(&self) -> &str {
        match self {
            Self::Cached { text, .. } | Self::Translated { text, .. } => text,
        }
    }

    pub fn engine(&self) -> EngineKind {
        match self {
            Self::Cached { engine, .. } | Self::Translated { engine, .. } => *engine,
        }
    }
}

/// One failed engine attempt inside a chain, with its reason. Diagnostics
/// surface these per engine so a silently degraded primary stays visible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainFailure {
    pub engine: EngineKind,
    pub reason: String,
}

/// The result of one chain dispatch: the raw text, the engine that served it,
/// how many fallback attempts were made, and the failures that led there.
#[derive(Clone, Debug)]
pub struct ChainResult {
    pub text: String,
    pub engine: EngineKind,
    pub fallbacks: u32,
    pub failures: Vec<ChainFailure>,
}

/// One attempted engine attempt, streaming or plain, unified behind a boxed
/// future so the chain can try either.
type AttemptFuture<'a> =
    Pin<Box<dyn Future<Output = Result<String, TranslationError>> + Send + 'a>>;

/// The unsupported-pair error for an engine that cannot translate the
/// configured pair. Treated like any engine failure: the chain falls through.
pub fn unsupported_pair(pair: LanguagePair) -> TranslationError {
    TranslationError::Provider(format!(
        "the engine cannot translate the {}-{} pair",
        pair.source, pair.target
    ))
}

fn pair_for(request: &TranslationRequest) -> LanguagePair<'_> {
    LanguagePair {
        source: infer_source_language(request.source_text()),
        target: request.context().target_language(),
    }
}

/// The time left of an overall per-line deadline measured from `started`.
/// `None` when no deadline is configured.
fn remaining_from(deadline: Option<Duration>, started: Instant) -> Option<Duration> {
    deadline.map(|total| total.saturating_sub(started.elapsed()))
}

/// Runs the ordered engine chain for one request: attempt engine N, on any
/// [`TranslationError`] (timeout, network, provider, unsupported pair) move to
/// N+1 until success or chain exhaustion. Every attempt shares one overall
/// per-line deadline, so fallbacks cannot extend the visible stall beyond it.
/// Streaming is used only for attempts whose engine streams; other attempts
/// deliver final text only.
///
/// The chain is per request: nothing here reorders engines or remembers the
/// serving engine for the next line.
pub async fn translate_chain(
    engines: &[Arc<dyn Translator>],
    request: &TranslationRequest,
    deadline: Option<Duration>,
    sink: Option<&dyn TranslationDeltaSink>,
) -> Result<ChainResult, TranslationError> {
    let started = Instant::now();
    let pair = pair_for(request);
    let mut failures = Vec::new();
    let mut last_error = TranslationError::Timeout;

    for (index, engine) in engines.iter().enumerate() {
        if !engine.supports(pair) {
            let reason = unsupported_pair(pair).to_string();
            failures.push(ChainFailure {
                engine: engine.kind(),
                reason: reason.clone(),
            });
            last_error = TranslationError::Provider(reason);
            continue;
        }
        let remaining = remaining_from(deadline, started);
        if remaining == Some(Duration::ZERO) {
            last_error = TranslationError::Timeout;
            break;
        }
        let attempt: AttemptFuture<'_> = match sink {
            Some(sink) if engine.streams() => Box::pin(engine.translate_stream(request, sink)),
            _ => Box::pin(engine.translate(request)),
        };
        let result = match remaining {
            Some(remaining) => match tokio::time::timeout(remaining, attempt).await {
                Ok(output) => output,
                Err(_) => Err(TranslationError::Timeout),
            },
            None => attempt.await,
        };
        match result {
            Ok(text) => {
                if !text_matches_target_language(&text, request.context().target_language()) {
                    let reason = "the response is not written in the target language's script";
                    failures.push(ChainFailure {
                        engine: engine.kind(),
                        reason: reason.to_owned(),
                    });
                    last_error = TranslationError::Provider(reason.to_owned());
                    continue;
                }
                return Ok(ChainResult {
                    text,
                    engine: engine.kind(),
                    fallbacks: index as u32,
                    failures,
                });
            }
            Err(error) => {
                failures.push(ChainFailure {
                    engine: engine.kind(),
                    reason: error.to_string(),
                });
                last_error = error;
                if remaining_from(deadline, started) == Some(Duration::ZERO) {
                    break;
                }
            }
        }
    }

    Err(if engines.is_empty() {
        TranslationError::Provider("no translation engine is enabled".into())
    } else {
        last_error
    })
}

/// Serializes translation requests and caches cleaned results.
///
/// The engine holds the ordered fallback chain. One `translate` call walks
/// the chain inside one request slot: every attempt checks the cache under
/// its own key first, so a line a fallback already translated is served
/// without a new request. Dropping the future cancels the in-flight attempt;
/// calling `invalidate` when a new subtitle arrives makes any result from the
/// old generation unusable.
pub struct TranslationEngine {
    engines: Vec<Arc<dyn Translator>>,
    cache: TranslationCache,
    generation: u64,
    deadline: Option<Duration>,
}

impl TranslationEngine {
    pub fn new(engines: Vec<Arc<dyn Translator>>, cache_capacity: usize) -> Self {
        Self::with_cache(engines, TranslationCache::new(cache_capacity))
    }

    pub fn with_cache(engines: Vec<Arc<dyn Translator>>, cache: TranslationCache) -> Self {
        Self {
            engines,
            cache,
            generation: 0,
            deadline: None,
        }
    }

    /// Bounds the whole chain with one overall per-line deadline.
    pub fn with_deadline(mut self, deadline: Duration) -> Self {
        self.deadline = Some(deadline);
        self
    }

    pub fn engines(&self) -> &[Arc<dyn Translator>] {
        &self.engines
    }

    pub fn invalidate(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn cache(&self) -> &TranslationCache {
        &self.cache
    }

    pub fn cache_mut(&mut self) -> &mut TranslationCache {
        &mut self.cache
    }

    /// Translates through the chain. `keys` must align with the engine chain:
    /// attempt `i` looks up and stores under `keys[i]`, so every engine's
    /// entries live under that engine's identity and never collide.
    pub async fn translate(
        &mut self,
        request: &TranslationRequest,
        keys: &[CacheKey],
    ) -> Result<TranslationOutcome, TranslationError> {
        let started = Instant::now();
        let mut last_error = TranslationError::Provider("no translation engine is enabled".into());

        if let Some((index, cached)) = self
            .cache
            .lookup_chain(keys)
            .map(|(index, text)| (index, text.to_owned()))
            && let Some(key) = keys.get(index)
        {
            return Ok(TranslationOutcome::Cached {
                text: cached,
                engine: key.engine,
            });
        }

        for (index, engine) in self.engines.iter().enumerate() {
            let Some(key) = keys.get(index) else {
                break;
            };
            let remaining = remaining_from(self.deadline, started);
            if remaining == Some(Duration::ZERO) {
                last_error = TranslationError::Timeout;
                break;
            }
            let generation = self.generation;
            let chain = translate_chain(std::slice::from_ref(engine), request, remaining, None)
                .await
                .inspect_err(|error| last_error = error.clone());
            match chain {
                Err(_) => continue,
                Ok(chain) => {
                    let text = clean_output(&chain.text)?;
                    if self.cache.store_if_current(
                        key.clone(),
                        text.clone(),
                        generation,
                        self.generation,
                    ) {
                        return Ok(TranslationOutcome::Translated {
                            text,
                            engine: chain.engine,
                        });
                    }
                    return Err(TranslationError::Cancelled);
                }
            }
        }

        Err(last_error)
    }
}
