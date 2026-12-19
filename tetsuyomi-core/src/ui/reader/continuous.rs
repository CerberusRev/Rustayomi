//! Auto-scroll reader module
//!
//! Implements auto-scroll functionality that pauses on user input and resumes
//! 1 second after input stops. Ported from Mihon's ContinuousReader.kt concepts.
//! Phase 2: Mouse wheel and keyboard shortcut support.

use std::time::Duration;

/// How long auto-scroll stays paused after the last user input (Feature 2 spec).
pub const RESUME_DELAY: Duration = Duration::from_secs(1);

/// Tracks user input for auto-scroll pause/resume.
///
/// Pause/resume is time-based rather than task-based: any input records an
/// instant, and scrolling resumes once `RESUME_DELAY` has elapsed since it.
/// This keeps the tracker `Clone`-able and free of spawned tasks.
#[derive(Clone, Debug)]
pub struct AutoScrollInputTracker {
    /// Last time user interacted with the reader
    last_input_at: std::time::Instant,
}

impl Default for AutoScrollInputTracker {
    fn default() -> Self {
        // Default the last input far in the past so auto-scroll starts active.
        Self {
            last_input_at: std::time::Instant::now() - RESUME_DELAY - Duration::from_secs(1),
        }
    }
}

impl AutoScrollInputTracker {
    /// Call when user provides any input (touch, swipe, click, scroll, key).
    pub fn on_user_input(&mut self) {
        self.last_input_at = std::time::Instant::now();
    }

    /// Check if auto-scroll should scroll this tick.
    ///
    /// True only when at least `RESUME_DELAY` has passed since the last input.
    pub fn should_scroll(&self) -> bool {
        self.last_input_at.elapsed() >= RESUME_DELAY
    }

    /// Get last input time
    pub fn last_input_at(&self) -> std::time::Instant {
        self.last_input_at
    }

    /// Get time since last input
    pub fn time_since_last_input(&self) -> std::time::Duration {
        self.last_input_at.elapsed()
    }
}

/// Scroll direction for auto-scroll
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutoScrollDirection {
    Down,
    Up,
    Reverse,
}

/// AutoScrollHandler - Manages auto-scroll state and behavior
#[derive(Clone, Debug)]
pub struct AutoScrollHandler {
    /// Whether auto-scroll is enabled
    enabled: bool,
    /// Scroll speed in pixels per second (100-2000)
    speed: f32,
    /// Scroll direction (down/up/reverse)
    direction: AutoScrollDirection,
    /// Start delay in seconds (0-30)
    start_delay: u64,
    /// Input tracker for pause/resume
    input_tracker: AutoScrollInputTracker,
    /// Whether auto-scroll is currently active
    is_scrolling: bool,
    /// Time when auto-scroll was started
    start_time: Option<std::time::Instant>,
    /// Keyboard shortcut last pressed (Phase 2)
    last_key: Option<String>,
}

impl AutoScrollHandler {
    /// Create a new AutoScrollHandler
    pub fn new(
        enabled: bool,
        speed: f32,
        direction: AutoScrollDirection,
        start_delay: u64,
    ) -> Self {
        Self {
            enabled,
            speed: speed.clamp(100.0, 2000.0),
            direction,
            start_delay: start_delay.clamp(0, 30),
            input_tracker: AutoScrollInputTracker::default(),
            is_scrolling: false,
            start_time: None,
            last_key: None,
        }
    }

    /// Phase 2: Create a new handler with default Phase 2 settings
    pub fn phase2_default() -> Self {
        Self::new(true, 500.0, AutoScrollDirection::Down, 0)
    }

    /// Whether auto-scroll is enabled
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Set enabled state
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.is_scrolling = false;
        }
    }

    /// Get current speed
    pub fn speed(&self) -> f32 {
        self.speed
    }

    /// Set speed (clamped to 100-2000 px/s)
    pub fn set_speed(&mut self, speed: f32) {
        self.speed = speed.clamp(100.0, 2000.0);
    }

    /// Get direction (cloned)
    pub fn direction(&self) -> AutoScrollDirection {
        self.direction.clone()
    }

    /// Set direction
    pub fn set_direction(&mut self, direction: AutoScrollDirection) {
        self.direction = direction;
    }

    /// Get start delay
    pub fn start_delay(&self) -> u64 {
        self.start_delay
    }

    /// Set start delay (clamped to 0-30s)
    pub fn set_start_delay(&mut self, delay: u64) {
        self.start_delay = delay.clamp(0, 30);
    }

    /// Check if auto-scroll should scroll this tick.
    ///
    /// Requires: enabled, actively scrolling, and past the resume delay.
    pub fn should_scroll(&self) -> bool {
        self.enabled && self.is_scrolling && self.input_tracker.should_scroll()
    }

    /// Call when user provides any input: records it and pauses scrolling.
    pub fn on_user_input(&mut self) {
        self.input_tracker.on_user_input();
        self.is_scrolling = false;
    }

    /// Start auto-scrolling
    pub fn start_scrolling(&mut self) {
        if self.enabled && !self.is_scrolling && self.input_tracker.should_scroll() {
            self.is_scrolling = true;
            self.start_time = Some(std::time::Instant::now());
        }
    }

    /// Stop auto-scrolling
    pub fn stop_scrolling(&mut self) {
        self.is_scrolling = false;
    }

    /// Whether auto-scroll is currently active
    pub fn is_scrolling(&self) -> bool {
        self.is_scrolling
    }

    /// Get last input time
    pub fn last_input_at(&self) -> std::time::Instant {
        self.input_tracker.last_input_at()
    }

    /// Get time since last input
    pub fn time_since_last_input(&self) -> std::time::Duration {
        self.input_tracker.time_since_last_input()
    }

    /// Phase 2: Handle keyboard shortcut for toggle
    ///
    /// - `A` / `Space`: toggle auto-scroll
    /// - `Escape`: stop scrolling
    /// - `ArrowDown` / `Down`: increase speed
    /// - `ArrowUp` / `Up`: decrease speed
    /// - `R`: reset speed to 500 px/s
    pub fn handle_key_press(&mut self, key: &str) {
        self.last_key = Some(key.to_string());
        match key.to_lowercase().as_str() {
            "a" | "space" => self.set_enabled(!self.enabled),
            "escape" => self.stop_scrolling(),
            "arrow_down" | "down" => {
                let new_speed = self.speed * 1.2;
                self.set_speed(new_speed);
            }
            "arrow_up" | "up" => {
                let new_speed = self.speed / 1.2;
                self.set_speed(new_speed);
            }
            "r" | "reset" => self.set_speed(500.0),
            _ => {}
        }
    }

    /// Phase 2: Handle mouse wheel scroll event.
    ///
    /// Wheel movement nudges speed; a downward wheel also flips direction.
    pub fn handle_mouse_wheel(&mut self, delta: f32) {
        let adjustment = delta.abs() * 100.0;
        let new_speed = self.speed + adjustment;
        self.set_speed(new_speed);

        if delta < 0.0 {
            let new_dir = match self.direction {
                AutoScrollDirection::Down => AutoScrollDirection::Up,
                AutoScrollDirection::Up => AutoScrollDirection::Down,
                AutoScrollDirection::Reverse => AutoScrollDirection::Down,
            };
            self.direction = new_dir;
        }
    }

    /// Phase 2: last keyboard shortcut handled, for UI display
    pub fn last_key(&self) -> Option<&str> {
        self.last_key.as_deref()
    }
}

/// Types of reader input that trigger auto-scroll pause
#[derive(Clone, Debug, PartialEq)]
pub enum ReaderInputType {
    Touch,
    Mouse,
    Keyboard,
    PageNavigation,
}

/// Trait for reader input events
pub trait ReaderInput: Send + Sync {
    /// Called when user touches the screen
    fn on_touch(&mut self);

    /// Called when user clicks
    fn on_click(&mut self);

    /// Called when user scrolls (mouse wheel)
    fn on_scroll(&mut self);

    /// Called when user presses a key
    fn on_key_press(&mut self);

    /// Called when user navigates pages
    fn on_page_navigation(&mut self);
}

// Default implementation that tracks input for auto-scroll
impl ReaderInput for AutoScrollInputTracker {
    fn on_touch(&mut self) {
        self.on_user_input();
    }

    fn on_click(&mut self) {
        self.on_user_input();
    }

    fn on_scroll(&mut self) {
        self.on_user_input();
    }

    fn on_key_press(&mut self) {
        self.on_user_input();
    }

    fn on_page_navigation(&mut self) {
        self.on_user_input();
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_input_tracker_pauses_on_input() {
        let mut tracker = AutoScrollInputTracker::default();

        // Default: far enough in the past that scrolling is allowed
        assert!(tracker.should_scroll());

        // Simulate user input — now paused (within 1s window)
        tracker.on_user_input();
        assert!(!tracker.should_scroll());
        assert!(tracker.time_since_last_input() < RESUME_DELAY);
    }

    #[test]
    fn test_input_tracker_resumes_after_1s() {
        let mut tracker = AutoScrollInputTracker {
            last_input_at: std::time::Instant::now() - RESUME_DELAY - Duration::from_millis(50),
        };
        // More than 1s since the (simulated) input → resumed
        assert!(tracker.should_scroll());

        // Fresh input re-pauses
        tracker.on_user_input();
        assert!(!tracker.should_scroll());
    }

    #[test]
    fn test_handler_pause_resume_flow() {
        let mut handler = AutoScrollHandler::phase2_default();
        assert!(handler.is_enabled());

        handler.start_scrolling();
        assert!(handler.is_scrolling());
        assert!(handler.should_scroll());

        // Input pauses
        handler.on_user_input();
        assert!(!handler.is_scrolling());
        assert!(!handler.should_scroll());

        // Simulate the 1s delay passing, then restart
        handler.input_tracker.last_input_at =
            std::time::Instant::now() - RESUME_DELAY - Duration::from_millis(10);
        handler.start_scrolling();
        assert!(handler.is_scrolling());
        assert!(handler.should_scroll());
    }

    #[test]
    fn test_handler_disabled_never_scrolls() {
        let mut handler = AutoScrollHandler::new(false, 500.0, AutoScrollDirection::Down, 0);
        handler.start_scrolling();
        assert!(!handler.is_scrolling());
        assert!(!handler.should_scroll());
    }

    #[test]
    fn test_phase2_keyboard_handling() {
        let mut handler = AutoScrollHandler::phase2_default();

        assert!(handler.is_enabled());
        assert_eq!(handler.speed(), 500.0);
        assert_eq!(handler.direction(), AutoScrollDirection::Down);

        handler.handle_key_press("escape");
        assert_eq!(handler.last_key(), Some("escape"));
        assert!(!handler.is_scrolling()); // stopped, still enabled
        assert!(handler.is_enabled());

        handler.handle_key_press("a");
        assert!(!handler.is_enabled()); // toggled off

        handler.handle_key_press("a");
        assert!(handler.is_enabled()); // toggled back on

        handler.handle_key_press("arrow_down");
        assert!(handler.speed() > 500.0); // speed increased

        let raised = handler.speed();
        handler.handle_key_press("arrow_up");
        assert!(handler.speed() < raised); // speed decreased

        handler.handle_key_press("r");
        assert_eq!(handler.speed(), 500.0); // reset to medium
    }

    #[test]
    fn test_phase2_mouse_wheel() {
        let mut handler = AutoScrollHandler::phase2_default();

        handler.handle_mouse_wheel(1.0);
        assert!(handler.speed() > 500.0);
        assert_eq!(handler.direction(), AutoScrollDirection::Down);

        handler.handle_mouse_wheel(-1.0);
        // Downward wheel flips Down → Up
        assert_eq!(handler.direction(), AutoScrollDirection::Up);
    }

    #[test]
    fn test_phase2_speed_clamping() {
        let mut handler = AutoScrollHandler::phase2_default();

        handler.set_speed(50.0);
        assert_eq!(handler.speed(), 100.0);

        handler.set_speed(5000.0);
        assert_eq!(handler.speed(), 2000.0);

        handler.set_speed(750.0);
        assert_eq!(handler.speed(), 750.0);
    }

    #[test]
    fn test_speed_and_delay_clamped_in_constructor() {
        let handler = AutoScrollHandler::new(true, 10_000.0, AutoScrollDirection::Up, 99);
        assert_eq!(handler.speed(), 2000.0);
        assert_eq!(handler.start_delay(), 30);
    }
}
