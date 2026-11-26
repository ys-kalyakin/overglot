use std::{
    io::{self, Write},
    sync::{Arc, Mutex},
};

use overglot_app::logging::RedactingMakeWriter;
use overglot_core::{RedactionRegistry, SecretString};
use tracing_subscriber::fmt::MakeWriter;

#[derive(Clone, Default)]
struct SharedBuffer(Arc<Mutex<Vec<u8>>>);

impl SharedBuffer {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl Write for SharedBuffer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for SharedBuffer {
    type Writer = SharedBuffer;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

#[test]
fn api_key_never_appears_in_log_output() {
    let registry = RedactionRegistry::new();
    registry.add("sk-test-super-secret");
    registry.add("portal-token-secret");
    let buffer = SharedBuffer::default();

    let subscriber = tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_target(false)
        .with_writer(RedactingMakeWriter::new(buffer.clone(), registry))
        .finish();

    tracing::subscriber::with_default(subscriber, || {
        // An accidental raw value, a deliberately typed secret, and a
        // diagnostic-style message must all be redacted.
        tracing::info!(api_key = "sk-test-super-secret", "raw accidental log");
        tracing::info!(api_key = ?SecretString::new("sk-test-super-secret"), "typed secret");
        tracing::warn!(stage = "translation", "diagnostic key sk-test-super-secret");
        tracing::info!(token = "portal-token-secret", "portal token");
    });

    let text = buffer.text();
    assert!(
        !text.contains("sk-test-super-secret"),
        "secret leaked: {text}"
    );
    assert!(text.contains("[REDACTED]"), "no redaction marker: {text}");
    assert!(
        !text.contains("portal-token-secret"),
        "portal token leaked: {text}"
    );
    assert!(text.contains("raw accidental log"));
    assert!(text.contains("diagnostic key"));
}
