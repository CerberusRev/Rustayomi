//! Async RPC server for JVM bridge communication.
//!
//! Provides a request-response server that reads JSON-RPC messages from stdin/stdout,
//! enabling communication between Rust core and the JVM child process.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Result};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader as AsyncBufReader, BufWriter as AsyncBufWriter};
use tokio::sync::{RwLock, Semaphore};
use tokio::time::timeout;

use super::{RpcError, RpcId, RpcMessage, RpcPayload, RpcRequest, RpcResponse};
use crate::domain::extension::{ExtensionFactory, HttpSource};

/// Default timeout for RPC method execution.
const DEFAULT_METHOD_TIMEOUT: Duration = Duration::from_secs(30);

/// Maximum number of concurrent in-flight requests.
const MAX_CONCURRENT_REQUESTS: usize = 64;

/// Channel buffer size for request/response channels.
const CHANNEL_BUFFER_SIZE: usize = 128;

/// Method handler function type.
pub type MethodHandler =
    Arc<dyn Fn(RpcRequest) -> Pin<Box<dyn Future<Output = Result<RpcResponse>> + Send>> + Send + Sync>;

/// Extension method names as defined by the JVM bridge protocol.
pub mod methods {
    pub const LOAD: &str = "extension.load";
    pub const SEARCH: &str = "extension.search";
    pub const LATEST: &str = "extension.latest";
    pub const UPDATES: &str = "extension.updates";
    pub const PAGES: &str = "extension.pages";
    pub const CLOSE: &str = "extension.close";
}

/// RPC server configuration.
#[derive(Debug, Clone)]
pub struct RpcServerConfig {
    /// Timeout for individual method execution.
    pub method_timeout: Duration,
    /// Maximum concurrent in-flight requests.
    pub max_concurrent_requests: usize,
}

impl Default for RpcServerConfig {
    fn default() -> Self {
        Self {
            method_timeout: DEFAULT_METHOD_TIMEOUT,
            max_concurrent_requests: MAX_CONCURRENT_REQUESTS,
        }
    }
}

impl RpcServerConfig {
    /// Creates a new configuration with default values.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the method timeout.
    pub fn with_method_timeout(mut self, timeout: Duration) -> Self {
        self.method_timeout = timeout;
        self
    }

    /// Sets the max concurrent requests.
    pub fn with_max_concurrent(mut self, max: usize) -> Self {
        self.max_concurrent_requests = max;
        self
    }
}

/// RPC server that handles JSON-RPC messages from stdin/stdout.
pub struct RpcServer {
    /// Registered method handlers.
    handlers: HashMap<String, MethodHandler>,
    /// Server configuration.
    config: RpcServerConfig,
    /// Semaphore for limiting concurrent requests.
    semaphore: Arc<Semaphore>,
    /// Registry of loaded extensions (HttpSources).
    registry: Arc<HttpSourceRegistry>,
}

impl RpcServer {
    /// Creates a new RPC server with default configuration.
    pub fn new() -> Self {
        Self::with_config(RpcServerConfig::default())
    }

    /// Creates a new RPC server with custom configuration.
    pub fn with_config(config: RpcServerConfig) -> Self {
        let semaphore = Arc::new(Semaphore::new(config.max_concurrent_requests.max(1)));
        Self {
            handlers: HashMap::new(),
            config,
            semaphore,
            registry: Arc::new(HttpSourceRegistry::new()),
        }
    }

    /// Registers a method handler.
    ///
    /// If a handler already exists for the method name, it will be replaced.
    pub fn register_handler(&mut self, method: impl Into<String>, handler: MethodHandler) {
        self.handlers.insert(method.into(), handler);
    }

    /// Returns a reference to the registered handlers.
    pub fn handlers(&self) -> &HashMap<String, MethodHandler> {
        &self.handlers
    }

    /// Returns a reference to the extension registry.
    pub fn registry(&self) -> &Arc<HttpSourceRegistry> {
        &self.registry
    }

    /// Runs the server loop, processing messages from stdin and writing responses to stdout.
    ///
    /// This is the main entry point for the JVM bridge server.
    pub async fn run(&self) -> Result<()> {
        let stdin = tokio::io::stdin();
        let stdout = tokio::io::stdout();
        self.run_with_streams(stdin, stdout).await
    }

    /// Runs the server loop with custom async streams.
    pub async fn run_with_streams<R, W>(&self, reader: R, writer: W) -> Result<()>
    where
        R: AsyncReadExt + Unpin + Send + 'static,
        W: AsyncWriteExt + Unpin + Send + 'static,
    {
        let (read_tx, mut read_rx) = tokio::sync::mpsc::channel::<Result<RpcMessage>>(CHANNEL_BUFFER_SIZE);
        let (write_tx, mut write_rx) = tokio::sync::mpsc::channel::<Vec<u8>>(CHANNEL_BUFFER_SIZE);

        // Spawn reader task
        let reader_task = tokio::spawn(async move {
            let mut reader = AsyncBufReader::new(reader);
            loop {
                match Self::read_message_async(&mut reader).await {
                    Ok(msg) => {
                        if read_tx.send(Ok(msg)).await.is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        // Stream ended (e.g. EOF from the client). Send the error
                        // once so a parse-error response can be written, then stop
                        // reading so the main loop can exit cleanly.
                        let _ = read_tx.send(Err(e)).await;
                        break;
                    }
                }
            }
        });

        // Spawn writer task
        let writer_task = tokio::spawn(async move {
            let mut writer = AsyncBufWriter::new(writer);
            while let Some(bytes) = write_rx.recv().await {
                if writer.write_all(&bytes).await.is_err() {
                    break;
                }
                if writer.flush().await.is_err() {
                    break;
                }
            }
        });

        // Main message processing loop
        while let Some(msg_result) = read_rx.recv().await {
            match msg_result {
                Ok(msg) => {
                    let is_request = matches!(msg, RpcMessage::V2(RpcPayload::Request(_)));
                    let response = match self.handle_message(msg.clone()).await {
                        Ok(Some(resp)) => Some(resp),
                        Ok(None) => None,
                        Err(e) => {
                            let id = Self::request_id_of(&msg);
                            Some(RpcResponse::error(id, RpcError::internal_error(format!("{}", e))))
                        }
                    };

                    // Write response only for requests (notifications get no response per JSON-RPC)
                    if is_request {
                        if let Some(resp) = response {
                            let encoded = super::encode(&serde_json::to_value(&resp)?);
                            if write_tx.send(encoded).await.is_err() {
                                break;
                            }
                        }
                    }
                }
                Err(e) => {
                    // Send parse error response
                    let error_resp = RpcResponse::error(
                        RpcId::Null,
                        RpcError::parse_error(format!("Failed to read message: {}", e)),
                    );
                    let encoded = super::encode(&serde_json::to_value(&error_resp)?);
                    if write_tx.send(encoded).await.is_err() {
                        break;
                    }
                }
            }
        }

        // Cleanup
        reader_task.abort();
        writer_task.abort();

        Ok(())
    }

    /// Extracts the request id from a message, if present.
    fn request_id_of(msg: &RpcMessage) -> RpcId {
        match msg {
            RpcMessage::V2(RpcPayload::Request(req)) => req.id.clone(),
            _ => RpcId::Null,
        }
    }

    /// Reads a single JSON-RPC message asynchronously from a reader.
    async fn read_message_async<R: AsyncReadExt + Unpin>(reader: &mut AsyncBufReader<R>) -> Result<RpcMessage> {
        let mut len_buf = [0u8; 4];
        reader.read_exact(&mut len_buf).await?;
        let length = u32::from_be_bytes(len_buf) as usize;

        let mut buf = vec![0u8; length];
        reader.read_exact(&mut buf).await?;

        let value: Value = serde_json::from_slice(&buf)?;
        let msg = super::parse_message(&value)?;
        Ok(msg)
    }

    /// Handles a single JSON-RPC message asynchronously.
    ///
    /// Returns `Ok(None)` for notifications (no response per JSON-RPC spec).
    async fn handle_message(&self, msg: RpcMessage) -> Result<Option<RpcResponse>> {
        match msg {
            RpcMessage::V2(RpcPayload::Request(req)) => {
                Ok(Some(self.handle_request_async(req).await?))
            }
            RpcMessage::V2(RpcPayload::Notification(_note)) => {
                self.handle_notification()?;
                Ok(None)
            }
            RpcMessage::V2(RpcPayload::Response(_resp)) => {
                // Server side does not originate response correlation.
                Ok(None)
            }
        }
    }

    /// Handles a notification (no response expected).
    fn handle_notification(&self) -> Result<()> {
        Ok(())
    }

    /// Handles a request asynchronously and returns the response.
    async fn handle_request_async(&self, req: RpcRequest) -> Result<RpcResponse> {
        let handler = match self.handlers.get(&req.method) {
            Some(h) => h.clone(),
            None => {
                return Ok(RpcResponse::error(
                    req.id,
                    RpcError::method_not_found(format!("Method not found: {}", req.method)),
                ));
            }
        };

        // Acquire semaphore permit for concurrency control
        let _permit = self
            .semaphore
            .acquire()
            .await
            .map_err(|_| anyhow!("Server shutting down"))?;

        // Run handler with timeout
        let timeout_duration = self.config.method_timeout;
        let request_id = req.id.clone();

        let handler_task = tokio::spawn(async move { timeout(timeout_duration, handler(req)).await });

        let result = match handler_task.await {
            Ok(Ok(Ok(resp))) => resp,
            Ok(Ok(Err(e))) => RpcResponse::error(
                request_id.clone(),
                RpcError::internal_error(format!("Method execution failed: {}", e)),
            ),
            Ok(Err(_elapsed)) => RpcResponse::error(
                request_id.clone(),
                RpcError::internal_error("Method timed out"),
            ),
            Err(e) => RpcResponse::error(
                request_id.clone(),
                RpcError::internal_error(format!("Handler task failed: {}", e)),
            ),
        };

        Ok(result)
    }

    /// Registers extension methods with the HttpSource registry.
    pub fn register_extension_methods(&mut self) {
        let registry = self.registry.clone();

        // extension.load - Return info for a loaded extension (by id or url hash)
        self.register_handler(
            methods::LOAD,
            Arc::new({
                let registry = registry.clone();
                move |req: RpcRequest| {
                    let registry = registry.clone();
                    Box::pin(async move {
                        let params = req.params.unwrap_or_default();
                        let url = params.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let id = params.get("id").and_then(|v| v.as_i64());

                        // Try to find by ID first
                        if let Some(id) = id {
                            if let Some(source_box) = registry.get(id).await {
                                let info = source_box.info().clone();
                                let result = serde_json::json!({
                                    "id": info.id,
                                    "name": info.name,
                                    "url": info.url,
                                    "lang": info.lang.code().to_uppercase(),
                                    "api": info.api,
                                });
                                return RpcResponse::success(req.id, result)
                                    .map_err(|e| anyhow!("Serialization error: {}", e));
                            }
                        }

                        // Try to find by URL hash
                        let url_hash = url.hash_code() as i64;
                        if let Some(source_box) = registry.get(url_hash).await {
                            let info = source_box.info().clone();
                            let result = serde_json::json!({
                                "id": info.id,
                                "name": info.name,
                                "url": info.url,
                                "lang": info.lang.code().to_uppercase(),
                                "api": info.api,
                            });
                            return RpcResponse::success(req.id, result)
                                .map_err(|e| anyhow!("Serialization error: {}", e));
                        }

                        // Not found
                        Ok(RpcResponse::error(
                            req.id,
                            RpcError::method_not_found(format!("Extension not loaded: {}", url)),
                        ))
                    })
                }
            }),
        );

        // extension.search - Search for manga on a source
        self.register_handler(
            methods::SEARCH,
            Arc::new({
                let registry = registry.clone();
                move |req: RpcRequest| {
                    let registry = registry.clone();
                    Box::pin(async move {
                        let params = req.params.unwrap_or_default();
                        let query = params.get("query").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let id = params.get("id").and_then(|v| v.as_i64()).unwrap_or(0);

                        match registry.get(id).await {
                            Some(source_box) => match source_box.search(&query).await {
                                Ok(results) => {
                                    let result = serde_json::to_value(&results)
                                        .unwrap_or(Value::Array(vec![]));
                                    RpcResponse::success(req.id, result)
                                        .map_err(|e| anyhow!("Serialization error: {}", e))
                                }
                                Err(e) => Ok(RpcResponse::error(
                                    req.id,
                                    RpcError::internal_error(e),
                                )),
                            },
                            None => Ok(RpcResponse::error(
                                req.id,
                                RpcError::method_not_found(format!("Extension not found: {}", id)),
                            )),
                        }
                    })
                }
            }),
        );

        // extension.latest - Get popular/latest manga
        self.register_handler(
            methods::LATEST,
            Arc::new({
                let registry = registry.clone();
                move |req: RpcRequest| {
                    let registry = registry.clone();
                    Box::pin(async move {
                        let params = req.params.unwrap_or_default();
                        let id = params.get("id").and_then(|v| v.as_i64()).unwrap_or(0);

                        match registry.get(id).await {
                            Some(source_box) => match source_box.popular().await {
                                Ok(results) => {
                                    let result = serde_json::to_value(&results)
                                        .unwrap_or(Value::Array(vec![]));
                                    RpcResponse::success(req.id, result)
                                        .map_err(|e| anyhow!("Serialization error: {}", e))
                                }
                                Err(e) => Ok(RpcResponse::error(
                                    req.id,
                                    RpcError::internal_error(e),
                                )),
                            },
                            None => Ok(RpcResponse::error(
                                req.id,
                                RpcError::method_not_found(format!("Extension not found: {}", id)),
                            )),
                        }
                    })
                }
            }),
        );

        // extension.updates - Get latest updates since date
        self.register_handler(
            methods::UPDATES,
            Arc::new({
                let registry = registry.clone();
                move |req: RpcRequest| {
                    let registry = registry.clone();
                    Box::pin(async move {
                        let params = req.params.unwrap_or_default();
                        let id = params.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                        let date = params.get("date").and_then(|v| v.as_i64()).unwrap_or(0);

                        match registry.get(id).await {
                            Some(source_box) => match source_box.updates(date).await {
                                Ok(results) => {
                                    let result = serde_json::to_value(&results)
                                        .unwrap_or(Value::Array(vec![]));
                                    RpcResponse::success(req.id, result)
                                        .map_err(|e| anyhow!("Serialization error: {}", e))
                                }
                                Err(e) => Ok(RpcResponse::error(
                                    req.id,
                                    RpcError::internal_error(e),
                                )),
                            },
                            None => Ok(RpcResponse::error(
                                req.id,
                                RpcError::method_not_found(format!("Extension not found: {}", id)),
                            )),
                        }
                    })
                }
            }),
        );

        // extension.pages - Get page list for a chapter
        self.register_handler(
            methods::PAGES,
            Arc::new({
                let registry = registry.clone();
                move |req: RpcRequest| {
                    let registry = registry.clone();
                    Box::pin(async move {
                        let params = req.params.unwrap_or_default();
                        let id = params.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                        let url = params.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();

                        match registry.get(id).await {
                            Some(source_box) => match source_box.page_list(&url).await {
                                Ok(pages) => {
                                    let result = serde_json::to_value(&pages)
                                        .unwrap_or(Value::Array(vec![]));
                                    RpcResponse::success(req.id, result)
                                        .map_err(|e| anyhow!("Serialization error: {}", e))
                                }
                                Err(e) => Ok(RpcResponse::error(
                                    req.id,
                                    RpcError::internal_error(e),
                                )),
                            },
                            None => Ok(RpcResponse::error(
                                req.id,
                                RpcError::method_not_found(format!("Extension not found: {}", id)),
                            )),
                        }
                    })
                }
            }),
        );

        // extension.close - Unload an extension
        self.register_handler(
            methods::CLOSE,
            Arc::new({
                let registry = registry.clone();
                move |req: RpcRequest| {
                    let registry = registry.clone();
                    Box::pin(async move {
                        let params = req.params.unwrap_or_default();
                        let id = params.get("id").and_then(|v| v.as_i64()).unwrap_or(0);

                        registry.remove(id).await;
                        let result = serde_json::json!({"closed": true});
                        RpcResponse::success(req.id, result)
                            .map_err(|e| anyhow!("Serialization error: {}", e))
                    })
                }
            }),
        );
    }
}

impl Default for RpcServer {
    fn default() -> Self {
        Self::new()
    }
}

/// Thread-safe registry of loaded HttpSource instances.
///
/// Keyed by source ID (i64). Sources are stored as `Arc<dyn HttpSource>`
/// to avoid downcasting trait objects.
pub struct HttpSourceRegistry {
    sources: RwLock<HashMap<i64, Arc<dyn HttpSource>>>,
}

impl HttpSourceRegistry {
    /// Creates a new empty registry.
    pub fn new() -> Self {
        Self {
            sources: RwLock::new(HashMap::new()),
        }
    }

    /// Registers an HttpSource instance.
    pub async fn register(&self, source: Arc<dyn HttpSource>) {
        let id = source.info().id;
        let mut map = self.sources.write().await;
        map.insert(id, source);
    }

    /// Gets an HttpSource by ID.
    pub async fn get(&self, id: i64) -> Option<Arc<dyn HttpSource>> {
        let map = self.sources.read().await;
        map.get(&id).cloned()
    }

    /// Removes an HttpSource by ID.
    pub async fn remove(&self, id: i64) -> Option<Arc<dyn HttpSource>> {
        let mut map = self.sources.write().await;
        map.remove(&id)
    }

    /// Returns all registered source IDs.
    pub async fn ids(&self) -> Vec<i64> {
        let map = self.sources.read().await;
        map.keys().copied().collect()
    }

    /// Returns the number of registered sources.
    pub async fn len(&self) -> usize {
        let map = self.sources.read().await;
        map.len()
    }

    /// Returns true if the registry is empty.
    pub async fn is_empty(&self) -> bool {
        self.len().await == 0
    }
}

impl Default for HttpSourceRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// Extension registry that tracks loaded ExtensionFactory instances.
///
/// Kept for compatibility with the original CP 4.0 draft. Prefer
/// [`HttpSourceRegistry`] for actual source invocation.
pub struct ExtensionRegistry {
    extensions: Arc<RwLock<HashMap<i64, Arc<dyn ExtensionFactory>>>>,
}

impl ExtensionRegistry {
    /// Creates a new empty registry.
    pub fn new() -> Self {
        Self {
            extensions: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Registers an extension factory.
    pub fn register(&self, factory: Arc<dyn ExtensionFactory>) {
        let id = factory.url().hash_code() as i64;
        let mut map = self.extensions.blocking_write();
        map.insert(id, factory);
    }

    /// Gets an extension factory by ID.
    pub fn get(&self, id: i64) -> Option<Arc<dyn ExtensionFactory>> {
        let map = self.extensions.blocking_read();
        map.get(&id).cloned()
    }

    /// Removes and returns an extension factory by ID.
    pub fn remove(&self, id: i64) -> Option<Arc<dyn ExtensionFactory>> {
        let mut map = self.extensions.blocking_write();
        map.remove(&id)
    }

    /// Returns all registered extension IDs.
    pub fn ids(&self) -> Vec<i64> {
        let map = self.extensions.blocking_read();
        map.keys().copied().collect()
    }

    /// Returns the number of registered extensions.
    pub fn len(&self) -> usize {
        let map = self.extensions.blocking_read();
        map.len()
    }

    /// Returns true if the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Default for ExtensionRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// Helper trait for Java-compatible string hashing.
pub trait HashCode {
    fn hash_code(&self) -> u32;
}

impl HashCode for str {
    fn hash_code(&self) -> u32 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        hasher.finish() as u32
    }
}

/// Creates an extension server with standard methods registered.
pub fn create_extension_server() -> Arc<RpcServer> {
    let mut server = RpcServer::new();
    server.register_extension_methods();
    Arc::new(server)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode;
    use crate::domain::page::Page;
    use crate::domain::source::{Lang, Source, SourceInfo};
    use std::time::Instant;

    #[test]
    fn should_create_default_server() {
        let server = RpcServer::new();
        assert!(server.handlers().is_empty());
    }

    #[test]
    fn should_register_handlers() {
        let mut server = RpcServer::new();

        server.register_handler(
            "test.method",
            Arc::new(|req: RpcRequest| {
                Box::pin(async move {
                    let result = serde_json::json!({"status": "ok"});
                    RpcResponse::success(req.id, result)
                        .map_err(|e| anyhow!("Serialization error: {}", e))
                })
            }),
        );

        assert!(server.handlers().contains_key("test.method"));
    }

    #[test]
    fn should_return_error_for_unknown_method() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let server = RpcServer::new();
            let req = RpcRequest::new(1, "unknown.method");

            let resp = server.handle_request_async(req).await.unwrap();
            assert!(resp.error.is_some());
            assert_eq!(resp.error.as_ref().unwrap().code, -32601);
        });
    }

    #[test]
    fn should_create_extension_server() {
        let server = create_extension_server();
        assert!(server.handlers().contains_key(methods::LOAD));
        assert!(server.handlers().contains_key(methods::SEARCH));
        assert!(server.handlers().contains_key(methods::LATEST));
        assert!(server.handlers().contains_key(methods::UPDATES));
        assert!(server.handlers().contains_key(methods::PAGES));
        assert!(server.handlers().contains_key(methods::CLOSE));
    }

    #[tokio::test]
    async fn should_handle_message() {
        let server = RpcServer::new();
        let req = RpcRequest::new(1, "unknown.method");
        let payload = RpcPayload::Request(req);
        let msg = RpcMessage::V2(payload);

        let resp = server.handle_message(msg).await.unwrap();
        let resp = resp.expect("expected a response for a request");
        assert!(resp.error.is_some());
    }

    #[test]
    fn should_create_extension_registry() {
        let registry = ExtensionRegistry::new();
        assert!(registry.ids().is_empty());
    }

    #[tokio::test]
    async fn should_register_and_get_http_source() {
        struct MockHttpSource {
            info: SourceInfo,
        }

        impl Source for MockHttpSource {
            fn info(&self) -> &SourceInfo {
                &self.info
            }
        }

        #[async_trait::async_trait]
        impl HttpSource for MockHttpSource {
            async fn login(&self) -> Result<bool, String> {
                Ok(true)
            }
            async fn page_list(&self, _url: &str) -> Result<Vec<Page>, String> {
                Ok(vec![Page::new("https://example.com/page1.jpg", 0)])
            }
            async fn search(&self, query: &str) -> Result<Vec<SourceInfo>, String> {
                Ok(vec![SourceInfo {
                    id: 1,
                    name: format!("{} Result", query),
                    url: "https://example.com/manga/test".to_string(),
                    lang: Lang::En,
                    api: true,
                }])
            }
            async fn popular(&self) -> Result<Vec<SourceInfo>, String> {
                Ok(vec![SourceInfo {
                    id: 2,
                    name: "Popular Manga".to_string(),
                    url: "https://example.com/manga/popular".to_string(),
                    lang: Lang::En,
                    api: true,
                }])
            }
            async fn updates(&self, _date: i64) -> Result<Vec<SourceInfo>, String> {
                Ok(vec![SourceInfo {
                    id: 3,
                    name: "Updated Manga".to_string(),
                    url: "https://example.com/manga/updated".to_string(),
                    lang: Lang::En,
                    api: true,
                }])
            }
        }

        let source = Arc::new(MockHttpSource {
            info: SourceInfo {
                id: 42,
                name: "Test".to_string(),
                url: "https://mock.example.com".to_string(),
                lang: Lang::En,
                api: true,
            },
        });

        let registry = HttpSourceRegistry::new();
        registry.register(source.clone()).await;

        let retrieved = registry.get(42).await;
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().info().id, 42);

        let removed = registry.remove(42).await;
        assert!(removed.is_some());

        let retrieved = registry.get(42).await;
        assert!(retrieved.is_none());
    }

    #[tokio::test]
    async fn should_handle_timeout() {
        let mut server = RpcServer::new();
        server.config.method_timeout = Duration::from_millis(50);

        server.register_handler(
            "test.slow",
            Arc::new(|req: RpcRequest| {
                Box::pin(async move {
                    tokio::time::sleep(Duration::from_secs(10)).await;
                    let result = serde_json::json!({"status": "slow"});
                    RpcResponse::success(req.id, result)
                        .map_err(|e| anyhow!("Serialization error: {}", e))
                })
            }),
        );

        let req = RpcRequest::new(1, "test.slow");
        let start = Instant::now();
        let resp = server.handle_request_async(req).await.unwrap();
        let elapsed = start.elapsed();

        assert!(elapsed < Duration::from_secs(2));
        assert!(resp.error.is_some());
        assert!(resp.error.unwrap().message.contains("timed out"));
    }

    #[tokio::test]
    async fn should_handle_search_over_duplex_stream() {
        struct MockSource {
            info: SourceInfo,
        }

        impl Source for MockSource {
            fn info(&self) -> &SourceInfo {
                &self.info
            }
        }

        #[async_trait::async_trait]
        impl HttpSource for MockSource {
            async fn login(&self) -> Result<bool, String> {
                Ok(true)
            }
            async fn page_list(&self, _url: &str) -> Result<Vec<Page>, String> {
                Ok(vec![Page::new("https://example.com/p1.jpg", 0)])
            }
            async fn search(&self, query: &str) -> Result<Vec<SourceInfo>, String> {
                Ok(vec![SourceInfo {
                    id: 1,
                    name: format!("Result for {}", query),
                    url: "https://example.com/manga/test".to_string(),
                    lang: Lang::En,
                    api: true,
                }])
            }
            async fn popular(&self) -> Result<Vec<SourceInfo>, String> {
                Ok(vec![])
            }
            async fn updates(&self, _date: i64) -> Result<Vec<SourceInfo>, String> {
                Ok(vec![])
            }
        }

        let mut server = RpcServer::new();
        server.register_extension_methods();
        let src = Arc::new(MockSource {
            info: SourceInfo {
                id: 7,
                name: "Mock".to_string(),
                url: "https://mock.example.com".to_string(),
                lang: Lang::En,
                api: true,
            },
        });
        server.registry().register(src.clone()).await;

        // duplex1: server reads (srv_read), test writes (test_write)
        // duplex2: server writes (srv_write), test reads (test_read)
        let (srv_read, mut test_write) = tokio::io::duplex(1024);
        let (test_read, srv_write) = tokio::io::duplex(1024);

        let server_task = tokio::spawn(async move { server.run_with_streams(srv_read, srv_write).await });

        // Build and send a search request
        let req = RpcRequest::with_params(
            1,
            "extension.search",
            serde_json::json!({"id": 7, "query": "ninja"}),
        );
        let encoded = encode(&serde_json::to_value(&req).unwrap());
        test_write.write_all(&encoded).await.unwrap();
        test_write.flush().await.unwrap();

        // Read the length-prefixed response
        let mut reader = AsyncBufReader::new(test_read);
        let mut len_buf = [0u8; 4];
        reader.read_exact(&mut len_buf).await.unwrap();
        let len = u32::from_be_bytes(len_buf) as usize;
        let mut body = vec![0u8; len];
        reader.read_exact(&mut body).await.unwrap();

        let value: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value.get("id").and_then(|v| v.as_i64()), Some(1));
        let result = value.get("result").unwrap();
        assert_eq!(result.as_array().unwrap().len(), 1);
        assert_eq!(result[0]["name"], "Result for ninja");

        // Signal EOF to the server reader so the loop can exit
        drop(test_write);
        let _ = server_task.await;
    }

    #[tokio::test]
    async fn should_handle_close_over_duplex_stream() {
        struct MockSource {
            info: SourceInfo,
        }

        impl Source for MockSource {
            fn info(&self) -> &SourceInfo {
                &self.info
            }
        }

        #[async_trait::async_trait]
        impl HttpSource for MockSource {
            async fn login(&self) -> Result<bool, String> {
                Ok(true)
            }
            async fn page_list(&self, _url: &str) -> Result<Vec<Page>, String> {
                Ok(vec![])
            }
            async fn search(&self, _query: &str) -> Result<Vec<SourceInfo>, String> {
                Ok(vec![])
            }
            async fn popular(&self) -> Result<Vec<SourceInfo>, String> {
                Ok(vec![])
            }
            async fn updates(&self, _date: i64) -> Result<Vec<SourceInfo>, String> {
                Ok(vec![])
            }
        }

        let mut server = RpcServer::new();
        server.register_extension_methods();
        let src = Arc::new(MockSource {
            info: SourceInfo {
                id: 11,
                name: "CloseMe".to_string(),
                url: "https://close.example.com".to_string(),
                lang: Lang::En,
                api: true,
            },
        });
        server.registry().register(src.clone()).await;
        let reg_arc = server.registry().clone();

        let (srv_read, mut test_write) = tokio::io::duplex(1024);
        let (test_read, srv_write) = tokio::io::duplex(1024);

        let server_task = tokio::spawn(async move { server.run_with_streams(srv_read, srv_write).await });

        let req = RpcRequest::with_params(2, "extension.close", serde_json::json!({"id": 11}));
        let encoded = encode(&serde_json::to_value(&req).unwrap());
        test_write.write_all(&encoded).await.unwrap();
        test_write.flush().await.unwrap();

        let mut reader = AsyncBufReader::new(test_read);
        let mut len_buf = [0u8; 4];
        reader.read_exact(&mut len_buf).await.unwrap();
        let len = u32::from_be_bytes(len_buf) as usize;
        let mut body = vec![0u8; len];
        reader.read_exact(&mut body).await.unwrap();

        let value: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value.get("id").and_then(|v| v.as_i64()), Some(2));
        assert!(value.get("error").is_none());
        assert_eq!(value.get("result").and_then(|v| v.get("closed")), Some(&serde_json::json!(true)));

        // Source should be removed from the registry after the close request
        assert!(!reg_arc.ids().await.contains(&11));

        drop(test_write);
        let _ = server_task.await;
    }
}
