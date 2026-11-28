use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use overglot_core::{
    EngineKind, LanguagePair, TranslationError, TranslationRequest, Translator,
    infer_source_language,
};

use crate::models::{BergamotModels, PackagePlan, PackageStatus};
use crate::sidecar::BergamotSidecar;

/// The offline Bergamot engine. Translation runs in the sidecar process; the
/// request never leaves the machine. A missing model package or a failed
/// sidecar is an actionable engine failure that can fall through the chain.
///
/// `translate` must run inside a Tokio runtime: the blocking sidecar
/// round-trip is moved onto the blocking pool.
pub struct BergamotTranslator {
    models: BergamotModels,
    sidecar: Arc<Mutex<BergamotSidecar>>,
}

impl BergamotTranslator {
    pub fn new(models: BergamotModels, sidecar: BergamotSidecar) -> Self {
        Self {
            models,
            sidecar: Arc::new(Mutex::new(sidecar)),
        }
    }

    pub fn models(&self) -> &BergamotModels {
        &self.models
    }

    fn package_ready(&self, pair: &str) -> bool {
        self.models.status(pair) == PackageStatus::Ready
    }

    /// Fails with an error naming the exact package the plan needs.
    fn require_ready(&self, pair: &str) -> Result<(), TranslationError> {
        if self.package_ready(pair) {
            Ok(())
        } else {
            Err(TranslationError::Provider(format!(
                "the bergamot model package for the {pair} pair is not installed; download it in the translation settings"
            )))
        }
    }

    /// Sends one request for the requested pair. `translateLocally` resolves
    /// a direct model or pivots through English inside the sidecar.
    async fn translate_local(
        &self,
        source: &str,
        target: &str,
        text: &str,
    ) -> Result<String, TranslationError> {
        let sidecar = Arc::clone(&self.sidecar);
        let source = source.to_owned();
        let target = target.to_owned();
        let text = text.to_owned();
        tokio::task::spawn_blocking(move || {
            let guard = sidecar
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.translate(&source, &target, &text)
        })
        .await
        .map_err(|error| {
            TranslationError::Provider(format!("the bergamot sidecar task failed: {error}"))
        })?
    }
}

#[async_trait]
impl Translator for BergamotTranslator {
    fn name(&self) -> &str {
        "bergamot"
    }

    fn kind(&self) -> EngineKind {
        EngineKind::Bergamot
    }

    /// A pair is supported when the catalog has a direct package or a full
    /// pivot plan. A catalogued but missing package is still attempted so the
    /// chain records the actionable install error instead of a generic
    /// unsupported-pair one.
    fn supports(&self, pair: LanguagePair) -> bool {
        let pair = format!("{}-{}", pair.source.as_str(), pair.target);
        self.models.package_plan(&pair).is_available()
    }

    async fn translate(&self, request: &TranslationRequest) -> Result<String, TranslationError> {
        let source = infer_source_language(request.source_text());
        let target = request.context().target_language().to_owned();
        let pair = format!("{}-{}", source.as_str(), target);
        match self.models.package_plan(&pair) {
            PackagePlan::Direct {
                pair: direct_pair, ..
            } => {
                self.require_ready(&direct_pair)?;
                self.translate_local(source.as_str(), &target, request.source_text())
                    .await
            }
            PackagePlan::Pivot {
                first_pair,
                second_pair,
                ..
            } => {
                // Both legs must be installed, but the engine performs the
                // pivot itself: one request for the requested pair.
                self.require_ready(&first_pair)?;
                self.require_ready(&second_pair)?;
                self.translate_local(source.as_str(), &target, request.source_text())
                    .await
            }
            PackagePlan::Unavailable => Err(TranslationError::Provider(format!(
                "no bergamot model or pivot plan is published for the {pair} pair; \
                 choose another engine or install a package"
            ))),
        }
    }
}
