//! Performance module
//!
//! Performance fixes and optimizations for the Tetsuyomi core library.
//! Based on the spec from .scratch/features/09-performance.md

use std::time::{Duration, Instant};

/// Archive format supported by the reader
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveFormat {
    /// CBZ format (ZIP with comic files)
    Cbz,
    /// CBR format (RAR with comic files)
    Cbr,
    /// PDF format
    Pdf,
    /// EPUB format
    Epub,
    /// CZI format
    Czi,
    /// MRV format
    Mrv,
    /// PNG image format
    Png,
    /// JPEG format
    Jpeg,
    /// TIFF format
    Tiff,
    /// GIF format
    Gif,
}

/// Performance settings
#[derive(Debug, Clone)]
pub struct PerformanceSettings {
    /// Whether async loading is enabled
    pub async_loading: bool,
    /// Whether to use streaming for large files
    pub streaming: bool,
    /// Maximum cache size in MB
    pub max_cache_mb: u64,
    /// Whether to prefetch next chapter
    pub prefetch_next: bool,
    /// TTL for cache in seconds
    pub cache_ttl: u64,
}

impl Default for PerformanceSettings {
    fn default() -> Self {
        Self {
            async_loading: true,
            streaming: true,
            max_cache_mb: 100,
            prefetch_next: true,
            cache_ttl: 86400, // 24 hours
        }
    }
}

/// Track performance metrics for chapter reading
#[derive(Debug, Clone)]
pub struct ChapterPerformance {
    /// Chapter ID
    pub chapter_id: i64,
    /// Time taken to parse chapter (ms)
    pub parse_time_ms: u64,
    /// Time taken to load pages (ms)
    pub load_time_ms: u64,
    /// Whether async loading was used
    pub async_loading: bool,
    /// Whether streaming was used
    pub streaming: bool,
    /// Number of pages
    pub page_count: usize,
    /// Memory used during reading (MB)
    pub memory_used_mb: f64,
}

/// Performance metrics collector
#[derive(Debug, Default)]
pub struct PerformanceMetrics {
    /// Chapters read (for averaging)
    chapters_read: usize,
    /// Total parse time across all chapters (ms)
    total_parse_time_ms: u64,
    /// Total load time across all chapters (ms)
    total_load_time_ms: u64,
    /// Average parse time per chapter (ms)
    average_parse_time_ms: u64,
    /// Average load time per chapter (ms)
    average_load_time_ms: u64,
}

impl PerformanceMetrics {
    /// Record a chapter read performance
    pub fn record_chapter(&mut self, performance: &ChapterPerformance) {
        self.chapters_read += 1;
        self.total_parse_time_ms += performance.parse_time_ms;
        self.total_load_time_ms += performance.load_time_ms;

        self.average_parse_time_ms =
            if self.chapters_read > 0 {
                self.total_parse_time_ms / self.chapters_read as u64
            } else {
                0
            };

        self.average_load_time_ms =
            if self.chapters_read > 0 {
                self.total_load_time_ms / self.chapters_read as u64
            } else {
                0
            };
    }

    /// Get average parse time
    pub fn average_parse_time(&self) -> u64 {
        self.average_parse_time_ms
    }

    /// Get average load time
    pub fn average_load_time(&self) -> u64 {
        self.average_load_time_ms
    }

    /// Get chapters read count
    pub fn chapters_read(&self) -> usize {
        self.chapters_read
    }

    /// Get total parse time
    pub fn total_parse_time(&self) -> u64 {
        self.total_parse_time_ms
    }

    /// Get total load time
    pub fn total_load_time(&self) -> u64 {
        self.total_load_time_ms
    }

    /// Reset metrics
    pub fn reset(&mut self) {
        self.chapters_read = 0;
        self.total_parse_time_ms = 0;
        self.total_load_time_ms = 0;
        self.average_parse_time_ms = 0;
        self.average_load_time_ms = 0;
    }
}

/// Track archive format by file extension
pub fn get_archive_format_by_extension(extension: &str) -> Option<ArchiveFormat> {
    match extension.to_lowercase().as_str() {
        ".cbz" | ".zip" => Some(ArchiveFormat::Cbz),
        ".cbr" | ".rar" => Some(ArchiveFormat::Cbr),
        ".pdf" => Some(ArchiveFormat::Pdf),
        ".epub" => Some(ArchiveFormat::Epub),
        ".czi" => Some(ArchiveFormat::Czi),
        ".mrv" => Some(ArchiveFormat::Mrv),
        ".png" => Some(ArchiveFormat::Png),
        ".jpg" | ".jpeg" => Some(ArchiveFormat::Jpeg),
        ".tiff" | ".tif" => Some(ArchiveFormat::Tiff),
        ".gif" => Some(ArchiveFormat::Gif),
        _ => None,
    }
}

/// Clamp a value to a specified range
pub fn clamp_value<T: PartialOrd + Copy>(value: T, min: T, max: T) -> T {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

/// Measure execution time of a closure
pub fn measure_time<F, R>(f: F) -> (R, Duration)
where
    F: FnOnce() -> R,
{
    let start = Instant::now();
    let result = f();
    let duration = start.elapsed();
    (result, duration)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_archive_format_by_extension() {
        // Cbz/Rar
        assert_eq!(
            get_archive_format_by_extension(".cbz"),
            Some(ArchiveFormat::Cbz)
        );
        assert_eq!(
            get_archive_format_by_extension(".cbr"),
            Some(ArchiveFormat::Cbr)
        );

        // Pdf, Epub
        assert_eq!(get_archive_format_by_extension(".pdf"), Some(ArchiveFormat::Pdf));
        assert_eq!(
            get_archive_format_by_extension(".epub"),
            Some(ArchiveFormat::Epub)
        );

        // Png, Jpg, Jpeg
        assert_eq!(
            get_archive_format_by_extension(".png"),
            Some(ArchiveFormat::Png)
        );
        assert_eq!(
            get_archive_format_by_extension(".jpg"),
            Some(ArchiveFormat::Jpeg)
        );
        assert_eq!(
            get_archive_format_by_extension(".jpeg"),
            Some(ArchiveFormat::Jpeg)
        );

        // Tiff
        assert_eq!(
            get_archive_format_by_extension(".tiff"),
            Some(ArchiveFormat::Tiff)
        );
        assert_eq!(
            get_archive_format_by_extension(".tif"),
            Some(ArchiveFormat::Tiff)
        );

        // Gif
        assert_eq!(
            get_archive_format_by_extension(".gif"),
            Some(ArchiveFormat::Gif)
        );

        // Unknown
        assert_eq!(
            get_archive_format_by_extension(".unknown"),
            None
        );
    }

    #[test]
    fn test_clamp_value() {
        // Above max → clamped to max
        assert_eq!(clamp_value(5f32, 0.0, 1.0), 1.0);
        // Above max → clamped to max
        assert_eq!(clamp_value(2.0f32, 0.0, 1.0), 1.0);
        // Within range → unchanged
        assert_eq!(clamp_value(0.5f32, 0.0, 1.0), 0.5);
        // Below min → clamped to min
        assert_eq!(clamp_value(-1.0f32, 0.0, 1.0), 0.0);
        // Integer clamping
        assert_eq!(clamp_value(5i32, 0i32, 10i32), 5i32);
        assert_eq!(clamp_value(15i32, 0i32, 10i32), 10i32);
        assert_eq!(clamp_value(-5i32, 0i32, 10i32), 0i32);
    }

    #[test]
    fn test_performance_settings_defaults() {
        let settings = PerformanceSettings::default();
        assert!(settings.async_loading);
        assert!(settings.streaming);
        assert_eq!(settings.max_cache_mb, 100);
        assert!(settings.prefetch_next);
        assert_eq!(settings.cache_ttl, 86400);
    }

    #[test]
    fn test_performance_metrics_default() {
        let metrics = PerformanceMetrics::default();
        assert_eq!(metrics.chapters_read(), 0);
        assert_eq!(metrics.average_parse_time(), 0);
        assert_eq!(metrics.average_load_time(), 0);
        assert_eq!(metrics.total_parse_time(), 0);
        assert_eq!(metrics.total_load_time(), 0);
    }

    #[test]
    fn test_performance_metrics_record() {
        let mut metrics = PerformanceMetrics::default();

        let perf1 = ChapterPerformance {
            chapter_id: 1,
            parse_time_ms: 100,
            load_time_ms: 200,
            async_loading: true,
            streaming: true,
            page_count: 50,
            memory_used_mb: 10.5,
        };

        let perf2 = ChapterPerformance {
            chapter_id: 2,
            parse_time_ms: 150,
            load_time_ms: 250,
            async_loading: true,
            streaming: false,
            page_count: 30,
            memory_used_mb: 8.2,
        };

        metrics.record_chapter(&perf1);
        assert_eq!(metrics.chapters_read(), 1);
        assert_eq!(metrics.average_parse_time(), 100);
        assert_eq!(metrics.average_load_time(), 200);

        metrics.record_chapter(&perf2);
        assert_eq!(metrics.chapters_read(), 2);
        assert_eq!(metrics.average_parse_time(), 125); // (100 + 150) / 2
        assert_eq!(metrics.average_load_time(), 225); // (200 + 250) / 2
    }

    #[test]
    fn test_performance_metrics_reset() {
        let mut metrics = PerformanceMetrics::default();

        let perf = ChapterPerformance {
            chapter_id: 1,
            parse_time_ms: 100,
            load_time_ms: 200,
            async_loading: true,
            streaming: true,
            page_count: 50,
            memory_used_mb: 10.5,
        };

        metrics.record_chapter(&perf);
        assert_eq!(metrics.chapters_read(), 1);

        metrics.reset();
        assert_eq!(metrics.chapters_read(), 0);
        assert_eq!(metrics.average_parse_time(), 0);
    }

    #[test]
    fn test_measure_time() {
        let (result, duration) = measure_time(|| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            42
        });

        assert_eq!(result, 42);
        assert!(duration.as_millis() >= 10);
    }

    #[test]
    fn test_measure_time_zero() {
        let (result, duration) = measure_time(|| {
            100
        });

        assert_eq!(result, 100);
        assert!(duration.as_millis() >= 0);
    }
}