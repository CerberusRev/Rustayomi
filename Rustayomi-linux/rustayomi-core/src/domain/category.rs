//! Category domain entity

use serde::{Deserialize, Serialize};

/// A user-defined library category as stored in the local database
/// (`category` table).
///
/// The system category (`id <= 0`) exists with an empty name and order -1;
/// it cannot be deleted and is not returned by user-category listings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category {
    pub id: i64,
    pub name: String,
    /// Sort position; unique across categories, -1 for the system category.
    pub order: i32,
    /// Reader display flags (grid size, layout mode), opaque to the data layer.
    pub flags: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_serialize_category() {
        let category = Category {
            id: 1,
            name: "Reading".to_string(),
            order: 0,
            flags: 0,
        };
        let json = serde_json::to_string(&category).expect("serialization must succeed");
        let round_tripped: Category = serde_json::from_str(&json).expect("deserialization must succeed");
        assert_eq!(round_tripped.id, 1);
        assert_eq!(round_tripped.name, "Reading");
        assert_eq!(round_tripped.order, 0);
    }
}
