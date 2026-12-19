//! Network module for Tetsuyomi
//!
//! Provides JSON-RPC protocol implementation for JVM bridge communication.

pub mod rpc;
pub mod server;

pub use rpc::{encode, parse_message, read_message, write_message, RpcError, RpcErrorCode, RpcMessage, RpcNotification, RpcPayload, RpcRequest, RpcResponse, RpcId};
pub use server::{create_extension_server, methods, RpcServer, RpcServerConfig, ExtensionRegistry};