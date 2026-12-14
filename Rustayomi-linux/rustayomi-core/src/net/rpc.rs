//! JSON-RPC protocol implementation for JVM bridge communication.
//!
//! Provides length-prefixed JSON messaging over stdin/stdout for
//! communication between Rust core and JVM child process.

use std::io::{self, Read, Write};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// JSON-RPC identifier for request/response correlation.
///
/// Represents the JSON-RPC spec requirement that id can be a string, number, or null.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RpcId {
    Number(i64),
    String(String),
    Null,
}

impl Serialize for RpcId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            RpcId::Number(n) => serializer.serialize_i64(*n),
            RpcId::String(s) => serializer.serialize_str(s),
            RpcId::Null => serializer.serialize_none(),
        }
    }
}

impl<'de> Deserialize<'de> for RpcId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        use serde::de::{self, Visitor};

        struct RpcIdVisitor;

        impl<'de> Visitor<'de> for RpcIdVisitor {
            type Value = RpcId;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a string, number, or null")
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(RpcId::Number(v))
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(RpcId::Number(v as i64))
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(RpcId::String(v.to_owned()))
            }

            fn visit_string<E>(self, v: String) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(RpcId::String(v))
            }

            fn visit_none<E>(self) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(RpcId::Null)
            }

            fn visit_unit<E>(self) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(RpcId::Null)
            }
        }

        deserializer.deserialize_any(RpcIdVisitor)
    }
}

impl RpcId {
    pub fn from_i64(n: i64) -> Self {
        RpcId::Number(n)
    }

    pub fn from_string(s: String) -> Self {
        RpcId::String(s)
    }
}

impl From<i64> for RpcId {
    fn from(n: i64) -> Self {
        RpcId::Number(n)
    }
}

impl From<String> for RpcId {
    fn from(s: String) -> Self {
        RpcId::String(s)
    }
}

impl From<&str> for RpcId {
    fn from(s: &str) -> Self {
        RpcId::String(s.to_string())
    }
}

/// JSON-RPC error codes as defined in the specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RpcErrorCode {
    /// Parse error (invalid JSON was received)
    ParseError = -32700,
    /// Invalid request (missing or illegal property)
    InvalidRequest = -32600,
    /// Method not found
    MethodNotFound = -32601,
    /// Invalid method parameter(s)
    InvalidParams = -32602,
    /// Internal JSON-RPC error
    InternalError = -32603,
}

impl RpcErrorCode {
    pub fn as_i32(self) -> i32 {
        self as i32
    }
}

impl From<i32> for RpcErrorCode {
    fn from(code: i32) -> Self {
        match code {
            -32700 => RpcErrorCode::ParseError,
            -32600 => RpcErrorCode::InvalidRequest,
            -32601 => RpcErrorCode::MethodNotFound,
            -32602 => RpcErrorCode::InvalidParams,
            -32603 => RpcErrorCode::InternalError,
            _ => RpcErrorCode::InternalError,
        }
    }
}

/// JSON-RPC error object.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcError {
    /// Error code
    pub code: i32,
    /// Human-readable error message
    pub message: String,
    /// Optional error data
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcError {
    /// Creates a new RPC error with the given code and message.
    pub fn new(code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    /// Creates a parse error (-32700).
    pub fn parse_error(msg: impl Into<String>) -> Self {
        Self::new(RpcErrorCode::ParseError.as_i32(), msg)
    }

    /// Creates an invalid request error (-32600).
    pub fn invalid_request(msg: impl Into<String>) -> Self {
        Self::new(RpcErrorCode::InvalidRequest.as_i32(), msg)
    }

    /// Creates a method not found error (-32601).
    pub fn method_not_found(msg: impl Into<String>) -> Self {
        Self::new(RpcErrorCode::MethodNotFound.as_i32(), msg)
    }

    /// Creates an invalid params error (-32602).
    pub fn invalid_params(msg: impl Into<String>) -> Self {
        Self::new(RpcErrorCode::InvalidParams.as_i32(), msg)
    }

    /// Creates an internal error (-32603).
    pub fn internal_error(msg: impl Into<String>) -> Self {
        Self::new(RpcErrorCode::InternalError.as_i32(), msg)
    }

    /// Creates a server error in the range -32000 to -32099.
    pub fn server_error(code: i32, msg: impl Into<String>) -> Self {
        Self::new(code, msg)
    }

    /// Wraps an io::Error as an RPC error with code -32000.
    pub fn from_io(err: impl Into<io::Error>) -> Self {
        Self::server_error(-32000, err.into().to_string())
    }
}

/// JSON-RPC request object.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcRequest {
    /// Request identifier for correlation
    pub id: RpcId,
    /// Method name to invoke
    pub method: String,
    /// Optional parameters
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

impl RpcRequest {
    /// Creates a new RPC request.
    pub fn new(id: impl Into<RpcId>, method: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            method: method.into(),
            params: None,
        }
    }

    /// Creates a new RPC request with parameters.
    pub fn with_params(id: impl Into<RpcId>, method: impl Into<String>, params: Value) -> Self {
        Self {
            id: id.into(),
            method: method.into(),
            params: Some(params),
        }
    }
}

/// JSON-RPC response object.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcResponse {
    /// Response identifier (must match request id)
    pub id: RpcId,
    /// Result value (null for errors)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    /// Error object (null for success)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

impl RpcResponse {
    /// Creates a successful response.
    pub fn success(id: impl Into<RpcId>, result: impl Serialize) -> Result<Self, serde_json::Error> {
        Ok(Self {
            id: id.into(),
            result: Some(serde_json::to_value(result)?),
            error: None,
        })
    }

    /// Creates an error response.
    pub fn error(id: impl Into<RpcId>, error: RpcError) -> Self {
        Self {
            id: id.into(),
            result: None,
            error: Some(error),
        }
    }
}

/// JSON-RPC notification (request without id).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcNotification {
    /// Method name to invoke
    pub method: String,
    /// Method parameters
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

impl RpcNotification {
    /// Creates a new notification.
    pub fn new(method: impl Into<String>) -> Self {
        Self {
            method: method.into(),
            params: None,
        }
    }

    /// Creates a new notification with parameters.
    pub fn with_params(method: impl Into<String>, params: Value) -> Self {
        Self {
            method: method.into(),
            params: Some(params),
        }
    }

    /// Converts to a value for sending.
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

/// Message types in JSON-RPC.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "jsonrpc", content = "version")]
#[serde(rename_all = "PascalCase")]
pub enum RpcMessage {
    /// JSON-RPC 2.0
    V2(RpcPayload),
}

/// Payload that can be a request, response, or notification.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RpcPayload {
    Request(RpcRequest),
    Response(RpcResponse),
    Notification(RpcNotification),
}

impl RpcPayload {
    /// Creates a request payload from an RPC request.
    pub fn request(req: RpcRequest) -> Self {
        RpcPayload::Request(req)
    }

    /// Creates a response payload from an RPC response.
    pub fn response(resp: RpcResponse) -> Self {
        RpcPayload::Response(resp)
    }

    /// Creates a notification payload from an RPC notification.
    pub fn notification(note: RpcNotification) -> Self {
        RpcPayload::Notification(note)
    }
}

/// Message framing constants.
const FRAME_PREFIX_SIZE: usize = 4;

/// Encodes a JSON-RPC message with length prefix.
///
/// Returns 4-byte big-endian u32 length prefix + JSON bytes.
pub fn encode(message: &serde_json::Value) -> Vec<u8> {
    let json_bytes = serde_json::to_vec(message).unwrap_or_default();
    let length = json_bytes.len() as u32;

    let mut result = Vec::with_capacity(FRAME_PREFIX_SIZE + json_bytes.len());
    result.extend_from_slice(&length.to_be_bytes());
    result.extend_from_slice(&json_bytes);
    result
}


/// Reads a single JSON-RPC message from a reader.
///
/// Reads 4-byte big-endian length prefix, then that many bytes, and parses as JSON.
pub fn read_message<R: Read>(reader: &mut R) -> Result<serde_json::Value> {
    let mut len_buf = [0u8; FRAME_PREFIX_SIZE];
    reader.read_exact(&mut len_buf)?;
    let length = u32::from_be_bytes(len_buf) as usize;

    let mut buf = vec![0u8; length];
    reader.read_exact(&mut buf)?;

    let value: Value = serde_json::from_slice(&buf)?;
    Ok(value)
}

/// Writes a single JSON-RPC message to a writer.
pub fn write_message<W: Write>(writer: &mut W, message: &serde_json::Value) -> Result<()> {
    let encoded = encode(message);
    writer.write_all(&encoded)?;
    writer.flush()?;
    Ok(())
}

/// Parses a JSON-RPC message from a value.
pub fn parse_message(value: &Value) -> Result<RpcMessage> {
    // First check if it has jsonrpc field
    if let Some(_version) = value.get("jsonrpc") {
        return Ok(RpcMessage::V2(RpcPayload::deserialize(value.clone())?));
    }

    // Try to parse as response (has result or error field)
    if value.get("result").is_some() || value.get("error").is_some() {
        let resp = RpcResponse::deserialize(value.clone())?;
        return Ok(RpcMessage::V2(RpcPayload::Response(resp)));
    }

    // Try to parse as request (has id and method fields)
    if let Some(_id) = value.get("id") {
        let req = RpcRequest::deserialize(value.clone())?;
        return Ok(RpcMessage::V2(RpcPayload::Request(req)));
    }

    // Try notification
    let note = RpcNotification::deserialize(value.clone())?;
    Ok(RpcMessage::V2(RpcPayload::Notification(note)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_encode_message_with_length_prefix() {
        let msg = serde_json::json!({"id": 1, "method": "test", "jsonrpc": "2.0"});
        let encoded = encode(&msg);

        // First 4 bytes should be length
        let len = u32::from_be_bytes([encoded[0], encoded[1], encoded[2], encoded[3]]);
        assert_eq!(len as usize, encoded.len() - 4);

        // Rest should be valid JSON
        let decoded: Value = serde_json::from_slice(&encoded[4..]).unwrap();
        assert_eq!(decoded, msg);
    }

    #[test]
    fn should_decode_valid_request() {
        let req = RpcRequest::new(1, "extension.load");
        let value = serde_json::to_value(RpcPayload::request(req)).unwrap();
        let parsed = parse_message(&value).unwrap();

        match parsed {
            RpcMessage::V2(RpcPayload::Request(r)) => {
                assert_eq!(r.id, RpcId::Number(1));
                assert_eq!(r.method, "extension.load");
            }
            _ => panic!("Expected request payload"),
        }
    }

    #[test]
    fn should_decode_valid_response() {
        let resp = RpcResponse::success(2, serde_json::json!({"loaded": true})).unwrap();
        let value = serde_json::to_value(RpcPayload::response(resp)).unwrap();
        let parsed = parse_message(&value).unwrap();

        match parsed {
            RpcMessage::V2(RpcPayload::Response(r)) => {
                assert_eq!(r.id, RpcId::Number(2));
                assert!(r.error.is_none());
            }
            _ => panic!("Expected response payload"),
        }
    }

    #[test]
    fn should_decode_notification() {
        let note = RpcNotification::new("ping");
        let value = serde_json::to_value(RpcPayload::notification(note)).unwrap();
        let parsed = parse_message(&value).unwrap();

        match parsed {
            RpcMessage::V2(RpcPayload::Notification(n)) => {
                assert_eq!(n.method, "ping");
                assert!(n.params.is_none());
            }
            _ => panic!("Expected notification payload"),
        }
    }

    #[test]
    fn should_handle_string_rpc_id() {
        let req = RpcRequest::new("test-id".to_string(), "test");
        let value = serde_json::to_value(RpcPayload::request(req)).unwrap();
        let parsed = parse_message(&value).unwrap();

        match parsed {
            RpcMessage::V2(RpcPayload::Request(r)) => {
                assert!(matches!(r.id, RpcId::String(_)));
            }
            _ => panic!("Expected request payload"),
        }
    }

    #[test]
    fn should_create_parse_error() {
        let err = RpcError::parse_error("invalid json");
        assert_eq!(err.code, -32700);
        assert_eq!(err.message, "invalid json");
        assert!(err.data.is_none());
    }

    #[test]
    fn should_create_server_error() {
        let err = RpcError::server_error(-32000, "connection failed");
        assert_eq!(err.code, -32000);
        assert_eq!(err.message, "connection failed");
    }
}