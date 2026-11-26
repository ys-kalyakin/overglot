use std::io;

use overglot_core::{RedactingWriter, RedactionRegistry};
use tracing_subscriber::{
    EnvFilter,
    fmt::{self, MakeWriter},
};

/// Wraps a `MakeWriter` so every formatted log line passes through the
/// redaction registry before it reaches the underlying writer.
pub struct RedactingMakeWriter<W> {
    inner: W,
    registry: RedactionRegistry,
}

impl<W> RedactingMakeWriter<W> {
    pub fn new(inner: W, registry: RedactionRegistry) -> Self {
        Self { inner, registry }
    }
}

impl<'a, W> MakeWriter<'a> for RedactingMakeWriter<W>
where
    W: MakeWriter<'a>,
{
    type Writer = RedactingWriter<W::Writer>;

    fn make_writer(&'a self) -> Self::Writer {
        RedactingWriter::new(self.inner.make_writer(), self.registry.clone())
    }
}

/// Installs the process-wide structured logger. The registry must already
/// contain every credential that might be logged.
pub fn init(registry: RedactionRegistry) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let subscriber = fmt::Subscriber::builder()
        .with_env_filter(filter)
        .with_writer(RedactingMakeWriter::new(io::stderr, registry))
        .finish();
    tracing::subscriber::set_global_default(subscriber)?;
    Ok(())
}
