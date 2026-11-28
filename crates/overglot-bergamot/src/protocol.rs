//! Firefox native messaging between the app and `translateLocally -p`: a
//! little-endian `u32` length prefix around a UTF-8 JSON payload.
//!
//! The engine keeps the process and the models alive; each request carries an
//! integer id, and the final reply carries the translated text or an error.
//! `update` frames are ignored until the final reply.

use std::io::{Read, Write};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum accepted frame size (16 MiB): subtitles are small, and the bound
/// turns a corrupted length prefix into an error instead of an allocation.
pub const MAX_FRAME_BYTES: u32 = 16 * 1024 * 1024;

/// A `Translate` request sent to `translateLocally -p`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TranslateRequest<'a> {
    pub id: i32,
    pub command: &'static str,
    pub data: TranslateData<'a>,
}

impl<'a> TranslateRequest<'a> {
    pub fn new(id: i32, source: &'a str, target: &'a str, text: &'a str) -> Self {
        Self {
            id,
            command: "Translate",
            data: TranslateData {
                src: source,
                trg: target,
                text,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TranslateData<'a> {
    pub src: &'a str,
    pub trg: &'a str,
    pub text: &'a str,
}

/// One reply from the engine. `update` frames have no `success`; the final
/// reply has `success` and either `data.target.text` or `error`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EngineReply {
    pub id: i32,
    #[serde(default)]
    pub success: Option<bool>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub update: Option<bool>,
    #[serde(default)]
    pub data: Option<EngineReplyData>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EngineReplyData {
    pub target: EngineTarget,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EngineTarget {
    pub text: String,
}

impl EngineReply {
    /// Turns a final reply into the translated text or the engine's error.
    pub fn into_result(self, expected_id: i32) -> Result<String, String> {
        if self.id != expected_id {
            return Err(format!(
                "the engine replied to request {} while {expected_id} was expected",
                self.id
            ));
        }
        match self.success {
            Some(true) => self
                .data
                .map(|data| data.target.text)
                .ok_or_else(|| "the engine success reply has no target text".to_owned()),
            Some(false) => Err(self
                .error
                .unwrap_or_else(|| "the engine reported an error".to_owned())),
            None => Err("the engine reply has no success field".to_owned()),
        }
    }
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ProtocolError {
    #[error("the engine stream ended unexpectedly")]
    Eof,
    #[error("the engine frame of {size} bytes exceeds the {limit} byte limit")]
    FrameTooLarge { size: u32, limit: u32 },
    #[error("the engine sent malformed JSON: {0}")]
    Malformed(String),
}

/// Reads one length-prefixed JSON message.
pub fn read_message<T: serde::de::DeserializeOwned>(
    reader: &mut impl Read,
) -> Result<T, ProtocolError> {
    let mut prefix = [0u8; 4];
    reader
        .read_exact(&mut prefix)
        .map_err(|_| ProtocolError::Eof)?;
    let size = u32::from_le_bytes(prefix);
    if size > MAX_FRAME_BYTES {
        return Err(ProtocolError::FrameTooLarge {
            size,
            limit: MAX_FRAME_BYTES,
        });
    }
    let mut payload = vec![0u8; size as usize];
    reader
        .read_exact(&mut payload)
        .map_err(|_| ProtocolError::Eof)?;
    serde_json::from_slice(&payload).map_err(|error| ProtocolError::Malformed(error.to_string()))
}

/// Writes one length-prefixed JSON message.
pub fn write_message<T: Serialize>(writer: &mut impl Write, message: &T) -> std::io::Result<()> {
    let payload = serde_json::to_vec(message).expect("protocol messages always serialize");
    let size = u32::try_from(payload.len()).expect("messages stay far below the frame limit");
    writer.write_all(&size.to_le_bytes())?;
    writer.write_all(&payload)?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn a_translate_request_uses_the_native_messaging_schema() {
        let request = TranslateRequest::new(7, "ja", "ru", "こんにちは");
        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["id"], 7);
        assert_eq!(json["command"], "Translate");
        assert_eq!(json["data"]["src"], "ja");
        assert_eq!(json["data"]["trg"], "ru");
        assert_eq!(json["data"]["text"], "こんにちは");
    }

    #[test]
    fn a_success_reply_yields_the_target_text() {
        let reply: EngineReply =
            serde_json::from_str(r#"{"id":7,"success":true,"data":{"target":{"text":"Привет"}}}"#)
                .unwrap();
        assert_eq!(reply.into_result(7).unwrap(), "Привет");
    }

    #[test]
    fn an_error_reply_yields_the_engine_message() {
        let reply: EngineReply =
            serde_json::from_str(r#"{"id":7,"success":false,"error":"no model"}"#).unwrap();
        assert_eq!(reply.into_result(7).unwrap_err(), "no model");
    }

    #[test]
    fn an_update_frame_is_not_a_final_reply() {
        let reply: EngineReply =
            serde_json::from_str(r#"{"id":7,"update":true,"data":{"target":{"text":"..."}}}"#)
                .unwrap();
        assert_eq!(reply.update, Some(true));
        assert_eq!(reply.success, None);
    }

    #[test]
    fn messages_roundtrip_through_length_prefixed_frames() {
        let request = TranslateRequest::new(11, "ja", "en", "こんにちは");
        let mut buffer = Vec::new();
        write_message(&mut buffer, &request).unwrap();
        let mut prefix = [0u8; 4];
        prefix.copy_from_slice(&buffer[..4]);
        assert_eq!(
            u32::from_le_bytes(prefix) as usize,
            buffer.len() - 4,
            "the payload is prefixed with its little-endian u32 length"
        );
        let parsed: serde_json::Value = read_message(&mut Cursor::new(&buffer)).unwrap();
        assert_eq!(parsed["command"], "Translate");
    }

    #[test]
    fn a_corrupt_length_prefix_is_a_frame_error_not_a_hang() {
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&u32::MAX.to_le_bytes());
        let error = read_message::<EngineReply>(&mut Cursor::new(&buffer)).unwrap_err();
        assert!(matches!(error, ProtocolError::FrameTooLarge { .. }));
    }

    #[test]
    fn a_truncated_payload_is_an_eof_error() {
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&100u32.to_le_bytes());
        buffer.extend_from_slice(b"{\"id\":");
        let error = read_message::<EngineReply>(&mut Cursor::new(&buffer)).unwrap_err();
        assert_eq!(error, ProtocolError::Eof);
    }
}
