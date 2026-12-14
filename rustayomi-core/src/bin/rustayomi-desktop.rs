//! Rustayomi Desktop - Tauri 2 Bridge
//!
//! Desktop binary using Tauri 2 framework with HTML/JS frontend.
//! Communicates with the web frontend via Tauri commands.
//!
//! Usage:
//! ```bash
//! cargo tauri dev
//! ```

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;

use rustayomi_core::{
    encode, read_message, Database, RpcRequest,
    domain::manga::Manga,
};

/// Default JVM arguments for the extension bridge process.
const JVM_ARGS: &[&str] = &[
    "-XX:+UnlockExperimentalVMOptions",
    "-XX:+UseContainerSupport",
    "-Xmx512m",
    "-Xms256m",
];

/// Path to the JVM library or executable.
#[derive(Debug, Clone)]
pub struct JvmConfig {
    /// Path to java executable (auto-detected if None)
    pub java_path: Option<PathBuf>,
    /// JVM memory limit in MB
    pub max_heap: usize,
    /// Additional JVM arguments
    pub extra_args: Vec<String>,
}

impl Default for JvmConfig {
    fn default() -> Self {
        Self {
            java_path: None,
            max_heap: 512,
            extra_args: Vec::new(),
        }
    }
}

impl JvmConfig {
    /// Creates a new JVM configuration with default values.
    pub fn new() -> Self {
        Self::default()
    }

    /// Detects Java on the system by looking for `java` in PATH.
    pub fn detect_java() -> Option<PathBuf> {
        let paths = ["/usr/bin/java", "/usr/local/bin/java", "/opt/homebrew/bin/java"];

        for path in paths {
            let p = PathBuf::from(path);
            if p.exists() {
                return Some(p);
            }
        }

        // Try `which java`
        which::which("java").ok()
    }

    /// Resolves the Java executable path, using detection if not specified.
    pub fn resolved_java_path(&self) -> anyhow::Result<PathBuf> {
        if let Some(ref path) = self.java_path {
            if path.exists() {
                return Ok(path.clone());
            }
        }

        Self::detect_java()
            .ok_or_else(|| anyhow::anyhow!("Java not found. Please install Java 17+."))
    }
}

/// Configuration for the Rustayomi desktop application.
#[derive(Debug, Clone)]
pub struct AppConfig {
    /// Directory containing user-installed APK extensions
    pub extensions_dir: PathBuf,
    /// Path to the SQLite database file
    pub database_path: PathBuf,
    /// JVM configuration
    pub jvm: JvmConfig,
    /// Whether to enable dex2jar conversion
    pub enable_dex2jar: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        Self {
            extensions_dir: PathBuf::from(&home).join(".rustayomi/extensions"),
            database_path: PathBuf::from(&home).join(".rustayomi/rustayomi.db"),
            jvm: JvmConfig::default(),
            enable_dex2jar: true,
        }
    }
}

impl AppConfig {
    /// Creates a new configuration with default values.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the extensions directory.
    pub fn with_extensions_dir(mut self, dir: PathBuf) -> Self {
        self.extensions_dir = dir;
        self
    }

    /// Sets the database path.
    pub fn with_database(mut self, db: PathBuf) -> Self {
        self.database_path = db;
        self
    }

    /// Checks if any APK extensions exist in the extensions directory.
    pub fn has_extensions(&self) -> bool {
        self.extensions()
            .next()
            .is_some()
    }

    /// Returns an iterator over APK files in the extensions directory.
    pub fn extensions(&self) -> Box<dyn Iterator<Item = PathBuf> + '_> {
        if !self.extensions_dir.exists() {
            return Box::new(std::iter::empty());
        }

        match std::fs::read_dir(&self.extensions_dir) {
            Ok(entries) => Box::new(
                entries
                    .filter_map(|e| e.ok())
                    .map(|e| e.path())
                    .filter(|p| p.extension().map(|e| e.eq_ignore_ascii_case("apk")).unwrap_or(false)),
            ),
            Err(_) => Box::new(std::iter::empty()),
        }
    }
}

/// JVM bridge process wrapper.
pub struct JvmBridge {
    /// The spawned JVM process
    child: Child,
}

impl JvmBridge {
    /// Creates a new JVM bridge process.
    ///
    /// Spawns a JVM with the rustayomi-extension-bridge class loader
    /// and establishes a JSON-RPC pipe connection.
    pub fn spawn(config: &AppConfig) -> anyhow::Result<Self> {
        let java_path = config.jvm.resolved_java_path()?;

        // Build JVM arguments
        let mut jvm_args = vec![
            java_path.to_string_lossy().to_string(),
            "-Dfile.encoding=UTF-8".to_string(),
            format!("-Der.extensions.dir={}", config.extensions_dir.display()),
            format!("-Ddatabase.path={}", config.database_path.display()),
        ];

        for arg in JVM_ARGS {
            jvm_args.push(arg.to_string());
        }

        for arg in &config.jvm.extra_args {
            jvm_args.push(arg.clone());
        }

        // Add class path for extension bridge
        jvm_args.push("-cp".to_string());
        jvm_args.push(config.extensions_dir.join("bridge.jar").display().to_string());

        // Main class for the bridge
        jvm_args.push("com.yokaze.rustayomi.ExtensionBridgeMain".to_string());

        let child = Command::new(&java_path)
            .args(&jvm_args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;

        Ok(Self {
            child,
        })
    }

    /// Sends an RPC request to the JVM and returns the response.
    pub fn send_request(&mut self, request: RpcRequest) -> anyhow::Result<serde_json::Value> {
        let encoded = encode(&serde_json::to_value(&request)?);
        let stdin = self.child.stdin.as_mut().ok_or_else(|| {
            anyhow::anyhow!("JVM stdin not available")
        })?;
        std::io::Write::write_all(stdin, &encoded)?;
        std::io::Write::flush(stdin)?;

        let mut stdout = self.child.stdout.as_mut().ok_or_else(|| {
            anyhow::anyhow!("JVM stdout not available")
        })?;

        let mut reader = std::io::BufReader::new(&mut stdout);
        let response = read_message(&mut reader)?;

        Ok(response)
    }

    /// Loads an extension from an APK file.
    pub fn load_extension(&mut self, apk_path: &Path, extension_url: Option<&str>) -> anyhow::Result<i64> {
        let mut params = serde_json::json!({
            "apk_path": apk_path.display().to_string(),
        });

        if let Some(url) = extension_url {
            params["url"] = serde_json::json!(url);
        }

        let request = RpcRequest::with_params(
            1,
            "extension.load",
            params,
        );

        let response = self.send_request(request)?;

        // Extract the loaded extension ID from the response
        response
            .get("result")
            .and_then(|r| r.get("id").and_then(|i| i.as_i64()))
            .ok_or_else(|| anyhow::anyhow!("Failed to load extension: {:?}", response))
    }

    /// Closes the JVM bridge process gracefully.
    pub fn shutdown(&mut self) -> anyhow::Result<()> {
        let _ = self.child.kill();
        Ok(())
    }

    /// Checks if the JVM process is still running.
    pub fn is_running(&mut self) -> bool {
        self.child.try_wait().unwrap_or(None).is_none()
    }

    /// Waits for the JVM process to exit and returns its status.
    pub fn wait(&mut self) -> anyhow::Result<std::process::ExitStatus> {
        Ok(self.child.wait()?)
    }
}

/// Discovers APK extensions in the given directory.
pub fn discover_extensions(dir: &Path) -> Vec<PathBuf> {
    if !dir.exists() {
        return Vec::new();
    }

    match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().map(|e| e.eq_ignore_ascii_case("apk")).unwrap_or(false))
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// Converts DEX classes to JAR format using dex2jar.
pub fn run_dex2jar(apk_path: &Path, output_jar: &Path) -> anyhow::Result<()> {
    // Look for dex2jar in common locations
    let dex2jar_paths: [PathBuf; 4] = [
        PathBuf::from("./dex2jar/dex2jar.sh"),
        PathBuf::from("/usr/local/bin/dex2jar"),
        PathBuf::from("/opt/dex2jar/dex2jar.sh"),
        PathBuf::from("/usr/bin/dex2jar"),
    ];

    let dex2jar_exe = dex2jar_paths
        .iter()
        .find_map(|p| {
            if p.exists() { Some(p.clone()) } else { None }
        });

    let exe = dex2jar_exe.ok_or_else(|| {
        anyhow::anyhow!(
            "dex2jar not found. Install dex2jar or add to PATH."
        )
    })?;

    // Run dex2jar conversion
    let status = Command::new(&exe)
        .arg(apk_path)
        .arg("-o")
        .arg(output_jar)
        .status()?;

    if !status.success() {
        anyhow::bail!("dex2jar conversion failed for {:?}", apk_path);
    }

    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = AppConfig::new();

    println!("Rustayomi Desktop JVM Bridge Spawner");
    println!("Extensions directory: {}", config.extensions_dir.display());
    println!("Database: {}", config.database_path.display());

    // Check for APK extensions
    let extensions = config.extensions().collect::<Vec<_>>();

    if extensions.is_empty() {
        println!("No APK extensions found. Running in library mode only.");
        println!("Install APK extensions to enable JVM bridge.");

        // Open database in library mode
        let _db = Database::open(&config.database_path).await?;
        println!("Database connected. {}", config.database_path.display());

        return Ok(());
    }

    println!("Found {} APK extensions", extensions.len());

    for ext in &extensions {
        println!("  - {}", ext.display());
    }

    // Spawn JVM bridge
    println!("\nSpawning JVM bridge process...");
    let mut bridge = JvmBridge::spawn(&config)?;

    if !bridge.is_running() {
        anyhow::bail!("JVM bridge failed to start");
    }

    println!("JVM bridge started successfully");

    // Keep the bridge alive and process extensions
    let bridge = Arc::new(tokio::sync::Mutex::new(bridge));

    // Handle extension loading
    let bridge_clone = bridge.clone();
    let ext_paths: Vec<PathBuf> = extensions.to_vec();

    let load_handle = tokio::spawn(async move {
        let mut bridge = bridge_clone.lock().await;

        for ext_path in ext_paths {
            println!("Loading extension: {}", ext_path.display());

            match bridge.load_extension(&ext_path, None) {
                Ok(id) => println!("  Loaded extension ID: {}", id),
                Err(e) => eprintln!("  Failed to load: {}", e),
            }
        }
    });

    // Wait for loading to complete
    load_handle.await?;

    println!("\nExtension loading complete. Bridge is active.");
    println!("Press Ctrl+C to shutdown.");

    // Keep the process running
    tokio::signal::ctrl_c().await?;
    println!("\nShutting down JVM bridge...");

    {
        let mut bridge = bridge.lock().await;
        bridge.shutdown()?;
    }

    println!("Goodbye!");

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_create_default_app_config() {
        let config = AppConfig::new();
        assert!(config.extensions_dir.display().to_string().contains(".rustayomi"));
        assert!(config.database_path.display().to_string().contains(".rustayomi"));
        assert!(config.enable_dex2jar);
    }

    #[test]
    fn should_configure_custom_paths() {
        let config = AppConfig::new()
            .with_extensions_dir(PathBuf::from("/tmp/test_exts"))
            .with_database(PathBuf::from("/tmp/test.db"));

        assert_eq!(config.extensions_dir, PathBuf::from("/tmp/test_exts"));
        assert_eq!(config.database_path, PathBuf::from("/tmp/test.db"));
    }

    #[test]
    fn should_detect_no_extensions_in_nonexistent_directory() {
        let config = AppConfig::new()
            .with_extensions_dir(PathBuf::from("/nonexistent/path"));

        let exts: Vec<PathBuf> = config.extensions().collect();
        assert!(exts.is_empty());
    }

    #[test]
    fn should_filter_only_apk_files() {
        use tempfile::tempdir;
        let dir = tempdir().unwrap();
        let ext_path = dir.path().join("test.apk");
        std::fs::File::create(&ext_path).unwrap();

        let jpg_path = dir.path().join("image.jpg");
        std::fs::File::create(&jpg_path).unwrap();

        let config = AppConfig::new()
            .with_extensions_dir(dir.path().to_path_buf());

        let exts: Vec<PathBuf> = config.extensions().collect();
        assert_eq!(exts.len(), 1);
        assert!(exts[0].extension().unwrap().eq_ignore_ascii_case("apk"));
    }

    #[test]
    fn should_create_default_jvm_config() {
        let config = JvmConfig::new();
        assert!(config.java_path.is_none());
        assert_eq!(config.max_heap, 512);
        assert!(config.extra_args.is_empty());
    }

    #[test]
    fn should_discover_extensions_function() {
        use tempfile::tempdir;
        let dir = tempdir().unwrap();

        // Create some test files
        std::fs::File::create(dir.path().join("ext1.apk")).unwrap();
        std::fs::File::create(dir.path().join("ext2.apk")).unwrap();
        std::fs::File::create(dir.path().join("readme.txt")).unwrap();

        let exts = discover_extensions(dir.path());
        assert_eq!(exts.len(), 2);
    }

    #[test]
    fn should_return_empty_for_nonexistent_extension_directory() {
        let exts = discover_extensions(Path::new("/nonexistent/path"));
        assert!(exts.is_empty());
    }

    #[test]
    fn should_encode_rpc_request() {
        let request = RpcRequest::with_params(1, "test.method", serde_json::json!({"value": 42}));
        let encoded = encode(&serde_json::to_value(&request).unwrap());

        // Verify length prefix
        let len = u32::from_be_bytes([encoded[0], encoded[1], encoded[2], encoded[3]]);
        assert_eq!(len as usize, encoded.len() - 4);

        // Verify JSON content
        let decoded: serde_json::Value = serde_json::from_slice(&encoded[4..]).unwrap();
        assert_eq!(decoded["id"], 1);
        assert_eq!(decoded["method"], "test.method");
        assert_eq!(decoded["params"]["value"], 42);
    }
}