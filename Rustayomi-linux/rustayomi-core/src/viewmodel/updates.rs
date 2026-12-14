//! Updates view model
//!
//! Manages scheduled updates and batch processing for manga library updates.
//! Based on the spec from .scratch/features/08-timed-updates.md

use crate::error::AppError;
use std::time::{Duration, Instant};

/// Status of an update phase
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdatePhase {
    /// Initial check for updates
    InitialCheck,
    /// Processing favorites
    Favorites,
    /// Processing non-favorites
    NonFavorites,
    /// Update completed
    Completed,
    /// Update failed
    Failed,
}

impl std::fmt::Display for UpdatePhase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UpdatePhase::InitialCheck => write!(f, "InitialCheck"),
            UpdatePhase::Favorites => write!(f, "Favorites"),
            UpdatePhase::NonFavorites => write!(f, "NonFavorites"),
            UpdatePhase::Completed => write!(f, "Completed"),
            UpdatePhase::Failed => write!(f, "Failed"),
        }
    }
}

/// Configuration for timed updates
#[derive(Debug, Clone)]
pub struct UpdateConfig {
    /// Check for updates every N hours
    pub frequency_hours: u64,
    /// Process favorites first
    pub process_favorites_first: bool,
    /// Maximum concurrent updates
    pub max_concurrent: usize,
    /// Timeout per manga update in seconds
    pub timeout_per_manga: u64,
}

impl Default for UpdateConfig {
    fn default() -> Self {
        Self {
            frequency_hours: 24,
            process_favorites_first: true,
            max_concurrent: 5,
            timeout_per_manga: 300,
        }
    }
}

/// Update progress tracking
#[derive(Debug, Clone)]
pub struct UpdateProgress {
    /// Total manga to update
    pub total: usize,
    /// Manga currently being updated
    pub current: usize,
    /// Manga updated successfully
    pub completed: usize,
    /// Manga with errors
    pub failed: usize,
    /// Manga skipped
    pub skipped: usize,
    /// Progress percentage (0-100)
    pub progress_percent: f32,
}

impl Default for UpdateProgress {
    fn default() -> Self {
        Self {
            total: 0,
            current: 0,
            completed: 0,
            failed: 0,
            skipped: 0,
            progress_percent: 0.0,
        }
    }
}

/// Notification for update completion (Phase 2)
#[derive(Debug, Clone)]
pub struct UpdateNotification {
    /// Notification ID
    pub id: i64,
    /// Title of the notification
    pub title: String,
    /// Body/message of the notification
    pub body: String,
    /// When the notification was created
    pub created_at: Instant,
    /// Whether the user has seen this notification
    pub read: bool,
}

impl UpdateNotification {
    /// Create a new notification
    pub fn new(id: i64, title: String, body: String) -> Self {
        Self {
            id,
            title,
            body,
            created_at: Instant::now(),
            read: false,
        }
    }

    /// Mark notification as read
    pub fn mark_read(&mut self) {
        self.read = true;
    }
}

/// Scheduler for OS-level update scheduling (Phase 2)
#[derive(Debug, Clone)]
pub struct UpdateScheduler {
    /// Whether scheduler is enabled
    pub enabled: bool,
    /// Scheduled check times (hours of day)
    pub scheduled_hours: Vec<u8>,
    /// Last scheduler run
    pub last_run: Option<Instant>,
}

impl Default for UpdateScheduler {
    fn default() -> Self {
        Self {
            enabled: false,
            scheduled_hours: vec![6], // Default: 6 AM
            last_run: None,
        }
    }
}

impl UpdateScheduler {
    /// Check if scheduler should run now
    pub fn should_run(&self) -> bool {
        if !self.enabled {
            return false;
        }

        // Phase 2: In a real implementation, this would check the current time
        // against scheduled_hours and last_run
        match self.last_run {
            Some(last) => last.elapsed() >= Duration::from_secs(3600), // Run at most hourly
            None => true,
        }
    }

    /// Record scheduler run
    pub fn record_run(&mut self) {
        self.last_run = Some(Instant::now());
    }
}

/// ViewModel for managing updates
#[derive(Debug, Clone)]
pub struct UpdatesViewModel {
    /// Update configuration
    config: UpdateConfig,
    /// Last update timestamp
    last_update: Option<Instant>,
    /// Current progress
    progress: UpdateProgress,
    /// Update phase
    phase: UpdatePhase,
    /// Whether updates are running
    running: bool,
    /// Notifications (Phase 2)
    notifications: Vec<UpdateNotification>,
    /// Scheduler (Phase 2)
    scheduler: UpdateScheduler,
}

impl UpdatesViewModel {
    /// Create a new UpdatesViewModel
    pub fn new() -> Self {
        Self {
            config: UpdateConfig::default(),
            last_update: None,
            progress: UpdateProgress::default(),
            phase: UpdatePhase::InitialCheck,
            running: false,
            notifications: Vec::new(),
            scheduler: UpdateScheduler::default(),
        }
    }

    /// Phase 2: Add a notification for completed updates
    pub fn add_notification(&mut self, title: String, body: String) {
        let id = self.notifications.len() as i64 + 1;
        self.notifications.push(UpdateNotification::new(id, title, body));
    }

    /// Phase 2: Get all unread notifications
    pub fn unread_notifications(&self) -> Vec<&UpdateNotification> {
        self.notifications.iter().filter(|n| !n.read).collect()
    }

    /// Phase 2: Mark all notifications as read
    pub fn mark_all_notifications_read(&mut self) {
        for n in &mut self.notifications {
            n.mark_read();
        }
    }

    /// Phase 2: Get scheduler
    pub fn scheduler(&self) -> &UpdateScheduler {
        &self.scheduler
    }

    /// Phase 2: Get mutable scheduler
    pub fn scheduler_mut(&mut self) -> &mut UpdateScheduler {
        &mut self.scheduler
    }

    /// Phase 2: Enable/disable scheduler
    pub fn set_scheduler_enabled(&mut self, enabled: bool) {
        self.scheduler.enabled = enabled;
    }

    /// Get the update configuration
    pub fn config(&self) -> &UpdateConfig {
        &self.config
    }

    /// Set update frequency
    pub fn set_frequency(&mut self, hours: u64) {
        self.config.frequency_hours = hours;
    }

    /// Get last update timestamp
    pub fn last_update(&self) -> Option<Instant> {
        self.last_update
    }

    /// Set last update timestamp
    pub fn set_last_update(&mut self, timestamp: Instant) {
        self.last_update = Some(timestamp);
    }

    /// Get current progress
    pub fn progress(&self) -> &UpdateProgress {
        &self.progress
    }

    /// Set progress
    pub fn set_progress(&mut self, progress: UpdateProgress) {
        self.progress = progress;
    }

    /// Get current phase
    pub fn phase(&self) -> &UpdatePhase {
        &self.phase
    }

    /// Set phase
    pub fn set_phase(&mut self, phase: UpdatePhase) {
        self.phase = phase;
    }

    /// Whether updates are running
    pub fn is_running(&self) -> bool {
        self.running
    }

    /// Start updates
    pub async fn start_updates(&mut self) -> Result<(), AppError> {
        if self.running {
            return Ok(());
        }

        self.running = true;
        self.phase = UpdatePhase::InitialCheck;
        self.progress = UpdateProgress::default();

        // Phase 1: Just mark as running, full implementation in frontend
        Ok(())
    }

    /// Cancel ongoing updates
    pub fn cancel_updates(&mut self) {
        self.running = false;
        self.phase = UpdatePhase::InitialCheck;
        self.progress = UpdateProgress::default();
    }

    /// Check if enough time has passed since last update
    pub fn should_check_updates(&self, frequency_hours: u64) -> bool {
        match self.last_update {
            Some(last) => {
                let elapsed = last.elapsed();
                let frequency = Duration::from_secs(frequency_hours * 3600);
                elapsed >= frequency
            }
            None => true, // No last update, so should check
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_update_phase_display() {
        assert_eq!(format!("{}", UpdatePhase::InitialCheck), "InitialCheck");
        assert_eq!(format!("{}", UpdatePhase::Favorites), "Favorites");
        assert_eq!(format!("{}", UpdatePhase::NonFavorites), "NonFavorites");
        assert_eq!(format!("{}", UpdatePhase::Completed), "Completed");
        assert_eq!(format!("{}", UpdatePhase::Failed), "Failed");
    }

    #[test]
    fn test_update_config_defaults() {
        let config = UpdateConfig::default();
        assert_eq!(config.frequency_hours, 24);
        assert!(config.process_favorites_first);
        assert_eq!(config.max_concurrent, 5);
        assert_eq!(config.timeout_per_manga, 300);
    }

    #[test]
    fn test_update_progress_defaults() {
        let progress = UpdateProgress::default();
        assert_eq!(progress.total, 0);
        assert_eq!(progress.current, 0);
        assert_eq!(progress.completed, 0);
        assert_eq!(progress.failed, 0);
        assert_eq!(progress.skipped, 0);
        assert_eq!(progress.progress_percent, 0.0);
    }

    #[test]
    fn test_updates_view_model_new() {
        let vm = UpdatesViewModel::new();
        assert!(!vm.is_running());
        assert!(vm.last_update().is_none());
        assert!(vm.config().process_favorites_first);
        assert_eq!(vm.config().frequency_hours, 24);
    }

    #[test]
    fn test_updates_view_model_config() {
        let mut vm = UpdatesViewModel::new();
        vm.set_frequency(12);
        assert_eq!(vm.config().frequency_hours, 12);

        vm.set_phase(UpdatePhase::Favorites);
        assert_eq!(vm.phase(), &UpdatePhase::Favorites);

        vm.cancel_updates();
        assert!(!vm.is_running());
        assert_eq!(vm.phase(), &UpdatePhase::InitialCheck);
    }

    #[test]
    fn test_should_check_updates() {
        let mut vm = UpdatesViewModel::new();

        // No last update → should check
        assert!(vm.should_check_updates(24));

        // Set last update to 25 hours ago → should check
        vm.set_last_update(Instant::now() - std::time::Duration::from_secs(25 * 3600));
        assert!(vm.should_check_updates(24));

        // Set last update to 23 hours ago → should NOT check
        vm.set_last_update(Instant::now() - std::time::Duration::from_secs(23 * 3600));
        assert!(!vm.should_check_updates(24));
    }

    #[test]
    fn test_phase2_notifications() {
        let mut vm = UpdatesViewModel::new();

        // Initially no notifications
        assert!(vm.notifications.is_empty());
        assert!(vm.unread_notifications().is_empty());

        // Add notifications
        vm.add_notification("Update Complete".to_string(), "5 manga updated".to_string());
        vm.add_notification("Update Failed".to_string(), "2 manga failed".to_string());

        assert_eq!(vm.notifications.len(), 2);
        assert_eq!(vm.unread_notifications().len(), 2);

        // Mark all as read
        vm.mark_all_notifications_read();
        assert_eq!(vm.unread_notifications().len(), 0);
        assert_eq!(vm.notifications.len(), 2); // Still there, just read
    }

    #[test]
    fn test_phase2_scheduler() {
        let mut vm = UpdatesViewModel::new();

        // Scheduler disabled by default
        assert!(!vm.scheduler().enabled);
        assert!(!vm.scheduler().should_run());

        // Enable scheduler
        vm.set_scheduler_enabled(true);
        assert!(vm.scheduler().enabled);
        assert!(vm.scheduler().should_run());

        // Record run - shouldn't run again within an hour
        vm.scheduler_mut().record_run();
        assert!(!vm.scheduler().should_run());
    }

    #[test]
    fn test_phase2_notification_creation() {
        let notification = UpdateNotification::new(
            1,
            "Test Title".to_string(),
            "Test Body".to_string(),
        );

        assert_eq!(notification.id, 1);
        assert_eq!(notification.title, "Test Title");
        assert_eq!(notification.body, "Test Body");
        assert!(!notification.read);
    }
}