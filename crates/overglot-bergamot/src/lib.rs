//! The offline Bergamot translation engine: the prebuilt `translateLocally`
//! engine catalog and installer, the native-messaging sidecar client,
//! model-package management, and the `Translator` implementation.
//!
//! The engine never sends text over the network: the engine binary and model
//! packages are downloaded explicitly, and all translation runs in the local
//! sidecar process.
#![deny(unsafe_code)]

pub mod engine;
pub mod models;
pub mod protocol;
pub mod sidecar;
pub mod translator;

pub use engine::{
    ENGINE_BINARY_NAME, EngineArtifact, EngineCatalog, current_platform, engine_dir,
    engine_installed, engine_path, install_engine, resolve_engine,
};
pub use models::{
    BergamotModelError, BergamotModels, BergamotRegistry, Downloader, HttpDownloader,
    PackageConfig, PackageEntry, PackageFile, PackageLicense, PackagePlan, PackageStatus,
    default_bergamot_root,
};
pub use protocol::{
    EngineReply, EngineReplyData, EngineTarget, ProtocolError, TranslateData, TranslateRequest,
    read_message, write_message,
};
pub use sidecar::{BergamotSidecar, SidecarConfig};
pub use translator::BergamotTranslator;

/// Crate name used by diagnostics.
pub const NAME: &str = "overglot-bergamot";
