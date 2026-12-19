//! Browse module
//!
//! Feature 1: Browse Feed with extension cards, latest manga carousels, and
//! long-press remove. Phase 2: Drag-drop reordering of extension cards.
//! Based on .scratch/features/01-browse-feed.md

/// Extension card reorder handle
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReorderHandle {
    /// Default handle (no reorder)
    Default,
    /// Custom handle for reordering
    Custom(i32),
}

/// State of an extension card reorder operation
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReorderState {
    /// Idle, no reorder in progress
    Idle,
    /// Dragging an extension card
    Dragging {
        /// Index of card being dragged
        dragged_index: i32,
        /// Original position before drag
        original_index: i32,
        /// Mouse/touch position
        position: f32,
    },
    /// Reorder just completed, animation finishing
    Completing {
        /// From index
        from: i32,
        /// To index
        to: i32,
    },
}

impl ReorderState {
    /// The index being dragged, if currently dragging
    pub fn dragged_index(&self) -> Option<i32> {
        match self {
            ReorderState::Dragging { dragged_index, .. } => Some(*dragged_index),
            _ => None,
        }
    }
}

/// Reorder result indicating success or reason for failure
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReorderResult {
    /// Successfully reordered
    Success,
    /// Cannot reorder (only one extension)
    SingleExtension,
    /// Invalid target index
    InvalidTarget,
    /// User cancelled the reorder
    Cancelled,
}

/// Extension card reorder context
#[derive(Debug, Clone)]
pub struct ReorderContext {
    /// All extension indices currently in the feed
    pub extensions_in_feed: Vec<i32>,
    /// The index being dragged (if any)
    pub dragged_index: Option<i32>,
    /// Over target index (where dropping)
    pub over_target: Option<i32>,
    /// Whether over a valid drop target
    pub over_valid: bool,
}

/// Clamp an index to the valid range for the given order length.
pub fn clamp_to_valid(index: i32, len: usize) -> i32 {
    let max = len.saturating_sub(1) as i32;
    index.clamp(0, max)
}

/// Struct tracking reorder state for the browse feed
#[derive(Debug, Clone)]
pub struct ReorderStateTracker {
    /// Current reorder state
    state: ReorderState,
    /// Original reorder order before drag
    original_order: Vec<i32>,
    /// Current reorder order (may be modified during drag)
    current_order: Vec<i32>,
    /// Reorder handle
    handle: ReorderHandle,
}

impl ReorderStateTracker {
    /// Create a new reorder tracker
    pub fn new(original_order: Vec<i32>, handle: ReorderHandle) -> Self {
        Self {
            state: ReorderState::Idle,
            current_order: original_order.clone(),
            original_order,
            handle,
        }
    }

    /// Get current state
    pub fn state(&self) -> &ReorderState {
        &self.state
    }

    /// Get current order
    pub fn current_order(&self) -> &[i32] {
        &self.current_order
    }

    /// Get original order
    pub fn original_order(&self) -> &[i32] {
        &self.original_order
    }

    /// Get reorder handle
    pub fn handle(&self) -> ReorderHandle {
        self.handle
    }

    /// Begin dragging at index
    pub fn begin_drag(&mut self, index: i32) {
        self.state = ReorderState::Dragging {
            dragged_index: index,
            original_index: index,
            position: 0.0,
        };
    }

    /// Update drag position
    pub fn update_drag(&mut self, position: f32) {
        if let ReorderState::Dragging {
            dragged_index,
            original_index,
            ..
        } = self.state
        {
            self.state = ReorderState::Dragging {
                dragged_index,
                original_index,
                position,
            };
        }
    }

    /// End drag: move the card at the dragged position to `to_index`.
    ///
    /// Both `begin_drag` and `to_index` are positions in `current_order`.
    /// Out-of-range targets clamp to the nearest valid position.
    pub fn end_drag(&mut self, to_index: i32) -> ReorderResult {
        let from_pos = match self.state.dragged_index() {
            Some(idx) if idx >= 0 && (idx as usize) < self.current_order.len() => idx as usize,
            Some(_) => {
                self.state = ReorderState::Idle;
                return ReorderResult::InvalidTarget;
            }
            None => return ReorderResult::Cancelled,
        };

        let to_pos = clamp_to_valid(to_index, self.current_order.len()) as usize;

        if from_pos != to_pos {
            // Remove from the old slot and insert at the new one.
            let value = self.current_order.remove(from_pos);
            self.current_order.insert(to_pos, value);
        }

        self.state = ReorderState::Completing {
            from: from_pos as i32,
            to: to_pos as i32,
        };
        ReorderResult::Success
    }

    /// Reset state to idle (e.g. after the completion animation)
    pub fn finish(&mut self) {
        self.state = ReorderState::Idle;
    }

    /// Whether reorder is in progress
    pub fn is_dragging(&self) -> bool {
        matches!(self.state, ReorderState::Dragging { .. })
    }

    /// Whether reorder is completing
    pub fn is_completing(&self) -> bool {
        matches!(self.state, ReorderState::Completing { .. })
    }

    /// Get reorder result status text
    pub fn status_text(&self) -> String {
        match self.state {
            ReorderState::Idle => "Ready to reorder".to_string(),
            ReorderState::Dragging { .. } => "Dragging extension".to_string(),
            ReorderState::Completing { from, to } => format!("Reordering: {} → {}", from, to),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_reorder_state_tracker_new() {
        let tracker = ReorderStateTracker::new(vec![1, 2, 3, 4, 5], ReorderHandle::Default);
        assert!(!tracker.is_dragging());
        assert!(!tracker.is_completing());
        assert_eq!(tracker.current_order(), &[1, 2, 3, 4, 5]);
        assert_eq!(tracker.original_order(), &[1, 2, 3, 4, 5]);
    }

    #[test]
    fn test_reorder_begin_and_end() {
        let mut tracker = ReorderStateTracker::new(vec![1, 2, 3, 4, 5], ReorderHandle::Default);

        // Begin drag at position 2 (value 3)
        tracker.begin_drag(2);
        assert!(tracker.is_dragging());
        assert_eq!(tracker.state().dragged_index(), Some(2));

        // End drag at position 0
        let result = tracker.end_drag(0);
        assert_eq!(result, ReorderResult::Success);
        assert!(!tracker.is_dragging());
        assert!(tracker.is_completing());

        // After completion, order should be [3, 1, 2, 4, 5]
        assert_eq!(tracker.current_order(), &[3, 1, 2, 4, 5]);

        tracker.finish();
        assert!(!tracker.is_completing());
    }

    #[test]
    fn test_reorder_same_position() {
        let mut tracker = ReorderStateTracker::new(vec![1, 2, 3, 4, 5], ReorderHandle::Default);

        tracker.begin_drag(1);
        let result = tracker.end_drag(1);

        assert_eq!(result, ReorderResult::Success);
        assert_eq!(tracker.current_order(), &[1, 2, 3, 4, 5]);
    }

    #[test]
    fn test_reorder_clamp() {
        assert_eq!(clamp_to_valid(-1, 3), 0);
        assert_eq!(clamp_to_valid(5, 3), 2);
        assert_eq!(clamp_to_valid(1, 3), 1);
        assert_eq!(clamp_to_valid(0, 0), 0); // empty order
    }

    #[test]
    fn test_reorder_out_of_range_target_clamps() {
        let mut tracker = ReorderStateTracker::new(vec![1, 2, 3], ReorderHandle::Default);
        tracker.begin_drag(0);
        let result = tracker.end_drag(99);
        assert_eq!(result, ReorderResult::Success);
        assert_eq!(tracker.current_order(), &[2, 3, 1]);
    }

    #[test]
    fn test_reorder_without_drag_cancels() {
        let mut tracker = ReorderStateTracker::new(vec![1, 2, 3], ReorderHandle::Default);
        // end_drag with no active drag → Cancelled
        assert_eq!(tracker.end_drag(0), ReorderResult::Cancelled);
    }

    #[test]
    fn test_reorder_status_text() {
        let tracker = ReorderStateTracker::new(vec![1, 2, 3], ReorderHandle::Default);
        assert_eq!(tracker.status_text(), "Ready to reorder");

        let mut tracker = tracker;
        tracker.begin_drag(0);
        assert_eq!(tracker.status_text(), "Dragging extension");
    }

    #[test]
    fn test_update_drag_preserves_indices() {
        let mut tracker = ReorderStateTracker::new(vec![1, 2, 3], ReorderHandle::Default);
        tracker.begin_drag(1);
        tracker.update_drag(42.5);
        assert!(tracker.is_dragging());
        assert_eq!(tracker.state().dragged_index(), Some(1));
        if let ReorderState::Dragging { position, .. } = tracker.state() {
            assert!((position - 42.5).abs() < f32::EPSILON);
        }
    }
}
