use std::sync::Arc;

use overglot_core::{TranslationError, TranslationRequest, Translator};

use crate::cache::{CacheKey, TranslationCache};
use crate::hygiene::clean_output;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TranslationOutcome {
    Cached(String),
    Translated(String),
}

impl TranslationOutcome {
    pub fn text(&self) -> &str {
        match self {
            Self::Cached(text) | Self::Translated(text) => text,
        }
    }
}

/// Serializes translation requests and caches cleaned results.
///
/// The pipeline polls one `translate` future at a time. Dropping that future
/// cancels the provider request; calling `invalidate` when a new subtitle
/// arrives makes any result from the old generation unusable.
pub struct TranslationEngine {
    translator: Arc<dyn Translator>,
    cache: TranslationCache,
    generation: u64,
}

impl TranslationEngine {
    pub fn new(translator: Arc<dyn Translator>, cache_capacity: usize) -> Self {
        Self::with_cache(translator, TranslationCache::new(cache_capacity))
    }

    pub fn with_cache(translator: Arc<dyn Translator>, cache: TranslationCache) -> Self {
        Self {
            translator,
            cache,
            generation: 0,
        }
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

    pub async fn translate(
        &mut self,
        request: &TranslationRequest,
        key: CacheKey,
    ) -> Result<TranslationOutcome, TranslationError> {
        if let Some(cached) = self.cache.lookup(&key) {
            return Ok(TranslationOutcome::Cached(cached.to_owned()));
        }

        let generation = self.generation;
        let raw = self.translator.translate(request).await?;
        let text = clean_output(&raw)?;
        if self
            .cache
            .store_if_current(key, text.clone(), generation, self.generation)
        {
            Ok(TranslationOutcome::Translated(text))
        } else {
            Err(TranslationError::Cancelled)
        }
    }
}
