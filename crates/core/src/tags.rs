use std::collections::BTreeMap;

use crate::Value;

/// Symbolic tag table: maps tag names to their current values.
///
/// Uses a `BTreeMap` so iteration order is stable, which keeps monitoring
/// output and test snapshots deterministic.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct TagTable {
    tags: BTreeMap<String, Value>,
}

impl TagTable {
    /// Creates an empty tag table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the current value of a tag.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.tags.get(name)
    }

    /// Sets a tag, creating it if it does not exist yet.
    pub fn set(&mut self, name: impl Into<String>, value: Value) {
        self.tags.insert(name.into(), value);
    }

    /// Changes an existing tag without allocating a new name. Returns
    /// `false` if the tag does not exist (nothing is changed then).
    pub fn update(&mut self, name: &str, value: Value) -> bool {
        match self.tags.get_mut(name) {
            Some(slot) => {
                *slot = value;
                true
            }
            None => false,
        }
    }

    /// Number of tags in the table.
    pub fn len(&self) -> usize {
        self.tags.len()
    }

    /// Returns `true` if the table has no tags.
    pub fn is_empty(&self) -> bool {
        self.tags.is_empty()
    }

    /// Iterates over all tags in name order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.tags.iter().map(|(k, v)| (k.as_str(), v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_and_get() {
        let mut tags = TagTable::new();
        assert!(tags.is_empty());

        tags.set("Motor_On", Value::Bool(true));
        assert_eq!(tags.get("Motor_On"), Some(&Value::Bool(true)));
        assert_eq!(tags.get("Missing"), None);
        assert_eq!(tags.len(), 1);
    }

    #[test]
    fn update_changes_only_existing_tags() {
        let mut tags = TagTable::new();
        assert!(!tags.update("Missing", Value::Bool(true)));
        assert!(tags.is_empty());

        tags.set("Speed", Value::Real(1.0));
        assert!(tags.update("Speed", Value::Real(2.0)));
        assert_eq!(tags.get("Speed"), Some(&Value::Real(2.0)));
    }

    #[test]
    fn iterates_in_name_order() {
        let mut tags = TagTable::new();
        tags.set("b", Value::Int(2));
        tags.set("a", Value::Int(1));

        let names: Vec<_> = tags.iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["a", "b"]);
    }
}
