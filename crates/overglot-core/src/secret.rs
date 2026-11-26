use std::{
    fmt,
    io::{self, Write},
    sync::{Arc, Mutex},
};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A string that never prints its value through `Debug` or `Display`.
///
/// Serialization keeps the real value so configuration can persist it; every
/// logging and diagnostic path must use the `Debug`/`Display` forms.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretString(String);

impl SecretString {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Returns the real value. Only call this at the boundary that needs it
    /// (HTTP authorization, portal request); never pass it to a log.
    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl From<String> for SecretString {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for SecretString {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl fmt::Display for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl Serialize for SecretString {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for SecretString {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self)
    }
}

/// A set of values that must be replaced in log and diagnostic text.
#[derive(Clone, Default)]
pub struct RedactionRegistry {
    secrets: Arc<Mutex<Vec<String>>>,
}

impl RedactionRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a value. Empty or whitespace-only values are ignored.
    pub fn add(&self, secret: impl AsRef<str>) {
        let secret = secret.as_ref().trim();
        if secret.is_empty() {
            return;
        }
        let mut secrets = self
            .secrets
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if !secrets.iter().any(|existing| existing == secret) {
            secrets.push(secret.to_owned());
        }
    }

    pub fn add_secret(&self, secret: &SecretString) {
        self.add(secret.expose());
    }

    /// Replaces every registered secret. Longer values are replaced first so
    /// overlapping secrets do not leave fragments behind.
    pub fn redact(&self, text: &str) -> String {
        let secrets = {
            let secrets = self
                .secrets
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let mut secrets = secrets.clone();
            secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
            secrets
        };
        let mut output = text.to_owned();
        for secret in secrets {
            output = output.replace(&secret, "[REDACTED]");
        }
        output
    }
}

/// A `Write` adapter that redacts registered secrets line by line.
///
/// It buffers until a newline (or `flush`) so a secret split across two writes
/// is still redacted.
pub struct RedactingWriter<W: Write> {
    inner: W,
    registry: RedactionRegistry,
    buffer: Vec<u8>,
}

impl<W: Write> RedactingWriter<W> {
    pub fn new(inner: W, registry: RedactionRegistry) -> Self {
        Self {
            inner,
            registry,
            buffer: Vec::new(),
        }
    }

    fn emit(&mut self, bytes: &[u8]) -> io::Result<()> {
        let text = String::from_utf8_lossy(bytes);
        let redacted = self.registry.redact(&text);
        self.inner.write_all(redacted.as_bytes())
    }
}

impl<W: Write> Write for RedactingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.buffer.extend_from_slice(buf);
        while let Some(position) = self.buffer.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.buffer.drain(..=position).collect();
            self.emit(&line)?;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.buffer.is_empty() {
            let line = std::mem::take(&mut self.buffer);
            self.emit(&line)?;
        }
        self.inner.flush()
    }
}
