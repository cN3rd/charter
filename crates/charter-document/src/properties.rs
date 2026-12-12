//! Sorted, contiguous plugin-property storage.

use std::borrow::Borrow;
use std::collections::BTreeMap;
use std::slice;

use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;

use crate::ident::Key;

/// Plugin data keyed by `<namespace>.<name>`, opaque to the core, in sorted key order.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(from = "BTreeMap<Key, Value>")]
pub struct Extensions(
    /// Sorted entries; keys are never exposed mutably.
    Vec<(Key, Value)>,
);

/// Borrowed property pairs in their canonical order.
type Entries<'a> =
    std::iter::Map<slice::Iter<'a, (Key, Value)>, fn(&'a (Key, Value)) -> (&'a Key, &'a Value)>;

/// Borrow a pair without exposing mutable keys.
const fn borrowed((key, value): &(Key, Value)) -> (&Key, &Value) {
    (key, value)
}

impl Extensions {
    /// An empty property set, without a heap allocation.
    #[must_use]
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    /// Number of stored properties.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether there are no properties.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Property pairs in key order.
    pub fn iter(&self) -> Entries<'_> {
        self.into_iter()
    }

    /// Keys in canonical order.
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &Key> + ExactSizeIterator {
        self.0.iter().map(|(key, _)| key)
    }

    /// Values in canonical key order.
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &Value> + ExactSizeIterator {
        self.0.iter().map(|(_, value)| value)
    }

    /// Add a property, returning the prior value when the key already exists.
    ///
    /// Insertion moves later entries; construct large batches with [`FromIterator`].
    pub fn insert(&mut self, key: Key, value: Value) -> Option<Value> {
        // ponytail: read-heavy properties use a sorted vector; reconsider a tree for
        // frequently mutated large property sets.
        match self.0.binary_search_by(|(stored, _)| stored.cmp(&key)) {
            Ok(index) => self
                .0
                .get_mut(index)
                .map(|(_, existing)| std::mem::replace(existing, value)),
            Err(index) => {
                self.0.insert(index, (key, value));
                None
            }
        }
    }

    /// Look up a property by its key.
    pub fn get<Q: Ord + ?Sized>(&self, key: &Q) -> Option<&Value>
    where
        Key: Borrow<Q>,
    {
        self.0
            .binary_search_by(|(stored, _)| stored.borrow().cmp(key))
            .ok()
            .and_then(|index| self.0.get(index))
            .map(|(_, value)| value)
    }
}

impl Default for Extensions {
    fn default() -> Self {
        Self::new()
    }
}

impl FromIterator<(Key, Value)> for Extensions {
    fn from_iter<T: IntoIterator<Item = (Key, Value)>>(iter: T) -> Self {
        iter.into_iter().collect::<BTreeMap<_, _>>().into()
    }
}

impl From<BTreeMap<Key, Value>> for Extensions {
    fn from(map: BTreeMap<Key, Value>) -> Self {
        Self(map.into_iter().collect())
    }
}

impl IntoIterator for Extensions {
    type Item = (Key, Value);
    type IntoIter = std::vec::IntoIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a Extensions {
    type Item = (&'a Key, &'a Value);
    type IntoIter = Entries<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter().map(borrowed)
    }
}

impl Serialize for Extensions {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn key(text: &str) -> Key {
        text.parse().unwrap()
    }

    fn spellings(properties: &Extensions) -> Vec<&str> {
        properties.keys().map(Key::as_str).collect()
    }

    #[test]
    fn bulk_properties_sort_keys_and_keep_the_last_duplicate_value() {
        let properties: Extensions = [
            (key("p.z"), json!(0)),
            (key("p.a"), json!(1)),
            (key("p.z"), json!(2)),
        ]
        .into_iter()
        .collect();
        assert_eq!(spellings(&properties), ["p.a", "p.z"]);
        assert_eq!(properties.get("p.z"), Some(&json!(2)));
        assert_eq!(properties.get(&key("p.z")), Some(&json!(2)));
        assert_eq!(properties.get("p.missing"), None);
        assert_eq!(
            properties.into_iter().collect::<Vec<_>>(),
            [(key("p.a"), json!(1)), (key("p.z"), json!(2))]
        );
    }

    #[test]
    fn inserting_properties_preserves_order_and_replaces_only_the_matching_value() {
        let mut properties: Extensions =
            BTreeMap::from([(key("p.m"), json!({"kept": [1, "opaque"]}))]).into();
        assert_eq!(properties.insert(key("p.a"), json!(1)), None);
        assert_eq!(properties.insert(key("p.z"), json!(2)), None);
        assert_eq!(properties.insert(key("p.a"), json!(3)), Some(json!(1)));
        assert_eq!(spellings(&properties), ["p.a", "p.m", "p.z"]);
        assert_eq!(properties.get("p.m"), Some(&json!({"kept": [1, "opaque"]})));
        assert_eq!(properties.get("p.a"), Some(&json!(3)));
    }

    #[test]
    fn properties_keep_the_map_json_representation_and_opaque_values() {
        let text = r#"{"p.a":1,"p.z":{"kept":[true,null,"opaque"]}}"#;
        let properties: Extensions = serde_json::from_str(text).unwrap();
        assert_eq!(serde_json::to_string(&properties).unwrap(), text);
        let cloned = properties.clone();
        assert_eq!(
            cloned.values().collect::<Vec<_>>(),
            properties.values().collect::<Vec<_>>()
        );
        assert_eq!(cloned, properties);
    }
}
