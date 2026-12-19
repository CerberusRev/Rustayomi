//! Reader settings module
//!
//! Settings for auto-scroll and reading preferences. Ported from Mihon's
//! SettingsReaderScreen.kt concepts.

use crate::util::result::AppResult;


/// Auto-scroll settings for the reader
#[derive(Clone, Debug, Default)]
pub struct AutoScrollSettings {
    /// Whether auto-scroll is enabled
    pub enabled: bool,
    /// Scroll speed in pixels per second (100-2000)
    pub speed: f32,
    /// Scroll direction
    pub direction: AutoScrollDirection,
    /// Start delay in seconds (0-30) - delay before auto-scroll starts
    pub start_delay: u64,
    /// Whether auto-scroll pauses on user input
    pub pause_on_input: bool,
    /// Whether auto-scroll is currently active
    pub is_active: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum AutoScrollDirection {
    #[default]
    Down,
    Up,
    Reverse,
}

impl AutoScrollSettings {
    /// Create new auto-scroll settings with defaults
    pub fn new() -> Self {
        Self {
            enabled: false,
            speed: 500.0,
            direction: AutoScrollDirection::Down,
            start_delay: 0,
            pause_on_input: true,
            is_active: false,
        }
    }

    /// Toggle auto-scroll on/off
    pub fn toggle_enabled(&mut self) {
        self.enabled = !self.enabled;
        self.is_active = self.enabled;
    }

    /// Set speed (clamped to 100-2000 px/s)
    pub fn set_speed(&mut self, speed: f32) {
        self.speed = speed.clamp(100.0, 2000.0);
    }

    /// Get speed
    pub fn speed(&self) -> f32 {
        self.speed
    }

    /// Set direction
    pub fn set_direction(&mut self, direction: AutoScrollDirection) {
        self.direction = direction;
    }

    /// Get direction (cloned)
    pub fn direction(&self) -> AutoScrollDirection {
        self.direction.clone()
    }

    /// Set start delay (clamped to 0-30s)
    pub fn set_start_delay(&mut self, delay: u64) {
        self.start_delay = delay.clamp(0, 30);
    }

    /// Get start delay
    pub fn start_delay(&self) -> u64 {
        self.start_delay
    }

    /// Toggle pause on input
    pub fn toggle_pause_on_input(&mut self) {
        self.pause_on_input = !self.pause_on_input;
    }

    /// Whether pause on input is enabled
    pub fn pause_on_input(&self) -> bool {
        self.pause_on_input
    }

    /// Whether auto-scroll is currently active
    pub fn is_active(&self) -> bool {
        self.is_active
    }

    /// Set active state (internal use)
    pub fn set_active(&mut self, active: bool) {
        self.is_active = active;
    }

    /// Get settings as formatted string for UI
    pub fn as_string(&self) -> String {
        format!(
            "Auto-scroll: {}\nSpeed: {:.0} px/s\nDirection: {:?}\nStart delay: {}s\nPause on input: {}",
            if self.enabled { "On" } else { "Off" },
            self.speed,
            self.direction,
            self.start_delay,
            if self.pause_on_input { "On" } else { "Off" }
        )
    }

    /// Parse settings from string (for saving/loading)
    pub fn from_string(s: &str) -> AppResult<Self> {
        let lines: Vec<&str> = s.lines().collect();
        let mut settings = Self::new();

        for line in &lines {
            let parts: Vec<&str> = line.splitn(2, ':').collect();
            if parts.len() != 2 {
                continue;
            }

            let key = parts[0].trim();
            let value: &str = parts[1].trim();

            match key {
                "Speed" => {
                    if let Ok(speed) = value.parse::<f32>() {
                        settings.set_speed(speed);
                    }
                }
                "Direction" => {
                    let dir = value;
                    let d = match dir {
                        "Down" => AutoScrollDirection::Down,
                        "Up" => AutoScrollDirection::Up,
                        "Reverse" => AutoScrollDirection::Reverse,
                        _ => AutoScrollDirection::Down,
                    };
                    settings.set_direction(d);
                }
                "Start delay" => {
                    if let Ok(delay) = value.parse::<u64>() {
                        settings.set_start_delay(delay);
                    }
                }
                "Pause on input" => {
                    settings.pause_on_input = value == "On";
                }
                "Auto-scroll" => {
                    settings.enabled = value == "On";
                    settings.is_active = settings.enabled;
                }
                _ => {}
            }
        }

        Ok(settings)
    }

    /// Default settings as string for serialization
    pub fn default_string() -> String {
        Self::new().as_string()
    }
}

// ---------------------------------------------------------------------------
// Reader Settings Form
// ---------------------------------------------------------------------------

/// Reader settings that can be configured
#[derive(Clone, Debug, Default)]
pub struct ReaderSettings {
    /// Auto-scroll settings
    pub auto_scroll: AutoScrollSettings,
    /// Whether to show chapter navigation
    pub show_chapter_navigation: bool,
    /// Whether to show page numbers
    pub show_page_numbers: bool,
    /// Night mode setting
    pub night_mode: bool,
    /// Theme preference
    pub theme: ReaderTheme,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum ReaderTheme {
    #[default]
    Light,
    Dark,
    System,
}

impl ReaderSettings {
    /// Create new reader settings with defaults
    pub fn new() -> Self {
        Self {
            auto_scroll: AutoScrollSettings::new(),
            show_chapter_navigation: true,
            show_page_numbers: false,
            night_mode: false,
            theme: ReaderTheme::Dark,
        }
    }

    /// Toggle auto-scroll
    pub fn toggle_auto_scroll(&mut self) {
        self.auto_scroll.toggle_enabled();
    }

    /// Get auto-scroll settings
    pub fn auto_scroll(&self) -> &AutoScrollSettings {
        &self.auto_scroll
    }

    /// Get mutable auto-scroll settings
    pub fn auto_scroll_mut(&mut self) -> &mut AutoScrollSettings {
        &mut self.auto_scroll
    }

    /// Set auto-scroll settings
    pub fn set_auto_scroll(&mut self, settings: AutoScrollSettings) {
        self.auto_scroll = settings;
    }

    /// Toggle chapter navigation visibility
    pub fn toggle_chapter_navigation(&mut self) {
        self.show_chapter_navigation = !self.show_chapter_navigation;
    }

    /// Whether chapter navigation is shown
    pub fn show_chapter_navigation(&self) -> bool {
        self.show_chapter_navigation
    }

    /// Toggle page numbers visibility
    pub fn toggle_page_numbers(&mut self) {
        self.show_page_numbers = !self.show_page_numbers;
    }

    /// Whether page numbers are shown
    pub fn show_page_numbers(&self) -> bool {
        self.show_page_numbers
    }

    /// Toggle night mode
    pub fn toggle_night_mode(&mut self) {
        self.night_mode = !self.night_mode;
    }

    /// Whether night mode is on
    pub fn night_mode(&self) -> bool {
        self.night_mode
    }

    /// Set theme
    pub fn set_theme(&mut self, theme: ReaderTheme) {
        self.theme = theme;
    }

    /// Get theme (cloned)
    pub fn theme(&self) -> ReaderTheme {
        self.theme.clone()
    }

    /// Get settings as formatted string for UI
    pub fn as_string(&self) -> String {
        format!(
            "Reader Settings:\n  Auto-scroll: {}\n  Show chapter nav: {}\n  Show page numbers: {}\n  Night mode: {}\n  Theme: {:?}",
            if self.auto_scroll.enabled { "On" } else { "Off" },
            if self.show_chapter_navigation { "On" } else { "Off" },
            if self.show_page_numbers { "On" } else { "Off" },
            if self.night_mode { "On" } else { "Off" },
            self.theme
        )
    }

    /// Parse settings from string (for saving/loading)
    pub fn from_string(s: &str) -> AppResult<Self> {
        let lines: Vec<&str> = s.lines().collect();
        let mut settings = Self::new();

        for line in &lines {
            let parts: Vec<&str> = line.splitn(2, ':').collect();
            if parts.len() != 2 {
                continue;
            }

            let key = parts[0].trim();
            let value: &str = parts[1].trim();

            match key {
                "Auto-scroll" => {
                    let on = value == "On" || value == "True";
                    settings.auto_scroll.enabled = on;
                    settings.auto_scroll.is_active = on;
                }
                "Show chapter nav" => {
                    settings.show_chapter_navigation = value == "On" || value == "True";
                }
                "Show page numbers" => {
                    settings.show_page_numbers = value == "On" || value == "True";
                }
                "Night mode" => {
                    settings.night_mode = value == "On" || value == "True";
                }
                "Theme" => {
                    let theme = value;
                    let t = match theme {
                        "Light" => ReaderTheme::Light,
                        "Dark" => ReaderTheme::Dark,
                        "System" => ReaderTheme::System,
                        _ => ReaderTheme::Dark,
                    };
                    settings.set_theme(t);
                }
                _ => {}
            }
        }

        Ok(settings)
    }

    /// Default settings as string for serialization
    pub fn default_string() -> String {
        Self::new().as_string()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_auto_scroll_settings_defaults() {
        let settings = AutoScrollSettings::new();
        assert!(!settings.enabled);
        assert_eq!(settings.speed(), 500.0);
        assert_eq!(settings.direction(), AutoScrollDirection::Down);
        assert_eq!(settings.start_delay(), 0);
        assert!(settings.pause_on_input);
    }

    #[test]
    fn test_auto_scroll_settings_clamp_speed() {
        let mut settings = AutoScrollSettings::new();
        settings.set_speed(50.0);
        assert_eq!(settings.speed(), 100.0);

        settings.set_speed(3000.0);
        assert_eq!(settings.speed(), 2000.0);

        settings.set_speed(1000.0);
        assert_eq!(settings.speed(), 1000.0);
    }

    #[test]
    fn test_auto_scroll_settings_clamp_delay() {
        let mut settings = AutoScrollSettings::new();
        settings.set_start_delay(0);
        assert_eq!(settings.start_delay(), 0);

        settings.set_start_delay(31);
        assert_eq!(settings.start_delay(), 30);

        settings.set_start_delay(15);
        assert_eq!(settings.start_delay(), 15);
    }

    #[test]
    fn test_reader_settings_defaults() {
        let settings = ReaderSettings::new();
        assert!(!settings.auto_scroll.enabled);
        assert!(settings.show_chapter_navigation);
        assert!(!settings.show_page_numbers);
        assert!(!settings.night_mode);
        assert_eq!(settings.theme(), ReaderTheme::Dark);
    }

    #[test]
    fn test_reader_settings_toggle_auto_scroll() {
        let mut settings = ReaderSettings::new();
        settings.toggle_auto_scroll();
        assert!(settings.auto_scroll.enabled);

        settings.toggle_auto_scroll();
        assert!(!settings.auto_scroll.enabled);
    }

    #[test]
    fn test_reader_settings_theme() {
        let mut settings = ReaderSettings::new();
        settings.set_theme(ReaderTheme::Light);
        assert_eq!(settings.theme(), ReaderTheme::Light);

        settings.set_theme(ReaderTheme::System);
        assert_eq!(settings.theme(), ReaderTheme::System);
    }

    #[test]
    fn test_auto_scroll_settings_to_from_string() {
        let original = AutoScrollSettings::new();
        let str_repr = original.as_string();
        let parsed = AutoScrollSettings::from_string(&str_repr).unwrap();

        assert_eq!(parsed.enabled, original.enabled);
        assert_eq!(parsed.speed(), original.speed());
        assert_eq!(parsed.start_delay(), original.start_delay());
        assert_eq!(parsed.pause_on_input, original.pause_on_input);
    }

    #[test]
    fn test_reader_settings_to_from_string() {
        let original = ReaderSettings::new();
        let str_repr = original.as_string();
        let parsed = ReaderSettings::from_string(&str_repr).unwrap();

        assert_eq!(parsed.auto_scroll.enabled, original.auto_scroll.enabled);
        assert_eq!(parsed.show_chapter_navigation, original.show_chapter_navigation);
        assert_eq!(parsed.show_page_numbers, original.show_page_numbers);
        assert_eq!(parsed.night_mode, original.night_mode);
        assert_eq!(parsed.theme(), original.theme());
    }
}