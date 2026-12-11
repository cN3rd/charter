//! Sorted, contiguous plugin-property storage.

use std::borrow::Borrow;
use std::collections::BTreeMap;
use std::slice;

use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;

/// Plugin properties with unique keys in sorted order.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(
    from = "BTreeMap<K, Value>",
    bound(deserialize = "K: Deserialize<'de> + Ord")
)]
pub struct Extensions<K>(
    /// Sorted entries; keys are never exposed mutably.
    Vec<(K, Value)>,
);

/// Borrowed property pairs in their canonical order.
type Entries<'a, K> =
    std::iter::Map<slice::Iter<'a, (K, Value)>, fn(&'a (K, Value)) -> (&'a K, &'a Value)>;

/// Borrow a pair without exposing mutable keys.
const fn borrowed<K>((key, value): &(K, Value)) -> (&K, &Value) {
    (key, value)
}

impl<K> Extensions<K> {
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
    pub fn iter(&self) -> Entries<'_, K> {
        self.into_iter()
    }

    /// Keys in canonical order.
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &K> + ExactSizeIterator {
        self.0.iter().map(|(key, _)| key)
    }

    /// Values in canonical key order.
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &Value> + ExactSizeIterator {
        self.0.iter().map(|(_, value)| value)
    }
}

impl<K: Ord> Extensions<K> {
    /// Add a property, returning the prior value when the key already exists.
    ///
    /// Insertion moves later entries; construct large batches with [`FromIterator`].
    pub fn insert(&mut self, key: K, value: Value) -> Option<Value> {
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
        K: Borrow<Q>,
    {
        self.0
            .binary_search_by(|(stored, _)| stored.borrow().cmp(key))
            .ok()
            .and_then(|index| self.0.get(index))
            .map(|(_, value)| value)
    }
}

impl<K> Default for Extensions<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Ord> FromIterator<(K, Value)> for Extensions<K> {
    fn from_iter<T: IntoIterator<Item = (K, Value)>>(iter: T) -> Self {
        iter.into_iter().collect::<BTreeMap<_, _>>().into()
    }
}

impl<K> From<BTreeMap<K, Value>> for Extensions<K> {
    fn from(map: BTreeMap<K, Value>) -> Self {
        Self(map.into_iter().collect())
    }
}

impl<K> IntoIterator for Extensions<K> {
    type Item = (K, Value);
    type IntoIter = std::vec::IntoIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a, K> IntoIterator for &'a Extensions<K> {
    type Item = (&'a K, &'a Value);
    type IntoIter = Entries<'a, K>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter().map(borrowed::<K>)
    }
}

impl<K: Serialize> Serialize for Extensions<K> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn bulk_properties_sort_keys_and_keep_the_last_duplicate_value() {
        let properties: Extensions<_> = [("z", json!(0)), ("a", json!(1)), ("z", json!(2))]
            .into_iter()
            .collect();
        assert_eq!(properties.keys().copied().collect::<Vec<_>>(), ["a", "z"]);
        assert_eq!(properties.get("z"), Some(&json!(2)));
        assert_eq!(properties.get("missing"), None);
        assert_eq!(
            properties.into_iter().collect::<Vec<_>>(),
            [("a", json!(1)), ("z", json!(2))]
        );
    }

    #[test]
    fn inserting_properties_preserves_order_and_replaces_only_the_matching_value() {
        let mut properties: Extensions<_> =
            BTreeMap::from([("m", json!({"kept": [1, "opaque"]}))]).into();
        assert_eq!(properties.insert("a", json!(1)), None);
        assert_eq!(properties.insert("z", json!(2)), None);
        assert_eq!(properties.insert("a", json!(3)), Some(json!(1)));
        assert_eq!(
            properties.keys().copied().collect::<Vec<_>>(),
            ["a", "m", "z"]
        );
        assert_eq!(properties.get("m"), Some(&json!({"kept": [1, "opaque"]})));
        assert_eq!(properties.get("a"), Some(&json!(3)));
    }

    #[test]
    fn properties_keep_the_map_json_representation_and_opaque_values() {
        let text = r#"{"a":1,"z":{"kept":[true,null,"opaque"]}}"#;
        let properties: Extensions<String> = serde_json::from_str(text).unwrap();
        assert_eq!(serde_json::to_string(&properties).unwrap(), text);
        let cloned = properties.clone();
        assert_eq!(
            cloned.values().collect::<Vec<_>>(),
            properties.values().collect::<Vec<_>>()
        );
        assert_eq!(cloned, properties);
    }
}
