use ecow::EcoString;
use std::fmt;
use std::str::FromStr;

use charter_primitives::string_newtype;

/// Why text is not a valid [`Namespace`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NamespaceError {
    /// The namespace is empty.
    #[error("namespace cannot be empty")]
    Empty,
    /// The namespace exceeds the 255-byte limit.
    #[error("namespace is {0} bytes, over the 255-byte limit")]
    TooLong(usize),
    /// The first character is not an ASCII lowercase letter (`a`–`z`).
    #[error("namespace must start with a lowercase ASCII letter, found {0:?}")]
    InvalidStart(char),
    /// A character after the first is outside `[a-z0-9_]`.
    #[error("namespace can only contain lowercase ASCII letters, digits, and `_`, found {0:?}")]
    InvalidChar(char),
}

/// Text was empty where a non-empty [`Name`] was required.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("name cannot be empty")]
pub struct EmptyName;

/// Why text is not a valid [`LayerName`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LayerNameError {
    /// The layer name is empty.
    #[error("layer name cannot be empty")]
    Empty,
    /// The layer name exceeds 64 characters.
    #[error("layer name is over the 64-character limit")]
    TooLong,
    /// The layer name starts or ends with whitespace.
    #[error("layer name cannot start or end with whitespace")]
    SurroundingWhitespace,
    /// The layer name contains a control character.
    #[error("layer name cannot contain control characters")]
    ControlChar,
}

/// Why text is not a valid `<namespace>.<name>` [`Key`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum KeyError {
    /// No `.` separator between namespace and name.
    #[error("key must be `<namespace>.<name>`")]
    MissingSeparator,
    /// The namespace before the first `.` is invalid.
    #[error(transparent)]
    Namespace(#[from] NamespaceError),
    /// The name after the first `.` is empty.
    #[error("key name after `.` cannot be empty")]
    EmptyName,
}

/// Why text is neither a shared vocabulary word nor a valid plugin [`Key`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum VocabularyError {
    /// Neither a shared word nor a `<namespace>.<name>` key.
    #[error("expected a shared {vocabulary} or `<namespace>.<name>`")]
    UnknownWord {
        /// Which vocabulary rejected the text (such as `"kind"` or `"easing"`).
        vocabulary: &'static str,
    },
    /// Contained `.` like a plugin key, but broke key grammar.
    #[error("invalid {vocabulary} key: {source}")]
    Key {
        /// Which vocabulary rejected the key.
        vocabulary: &'static str,
        /// Why the `<namespace>.<name>` spelling was rejected.
        source: KeyError,
    },
}

impl VocabularyError {
    /// Wrap a failed key parse with the vocabulary that expected it.
    const fn from_key(vocabulary: &'static str, source: KeyError) -> Self {
        match source {
            KeyError::MissingSeparator => Self::UnknownWord { vocabulary },
            KeyError::Namespace(_) | KeyError::EmptyName => Self::Key { vocabulary, source },
        }
    }
}

string_newtype!(
    /// A plugin's namespace: 1 to 255 ASCII bytes matching `[a-z][a-z0-9_]*`.
    Namespace,
    NamespaceError,
    |v| check_namespace(&v)
);
string_newtype!(
    /// The part of a key after its namespace: any non-empty text, dots included.
    Name,
    EmptyName,
    |v| if v.is_empty() { Err(EmptyName) } else { Ok(()) }
);
string_newtype!(
    /// A chart-local layer name, between 1 and 64 characters without surrounding whitespace or controls.
    LayerName,
    LayerNameError,
    |v| check_layer_name(&v)
);

/// An extension key or an `other` timing name: a namespace and a name, written
/// `<namespace>.<name>` and split at the first dot.
///
/// Short keys fit inline; longer keys share immutable string storage on cloning.
/// Whole-text ordering is namespace-first: the separator sorts before every namespace character.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, ::serde::Deserialize)]
#[serde(try_from = "String")]
pub struct Key(EcoString);

impl Key {
    /// The complete validated `<namespace>.<name>` spelling.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Joins an owning namespace and non-empty name into an extension key.
    #[must_use]
    pub fn new(namespace: &Namespace, name: &Name) -> Self {
        let mut text = namespace.0.clone();
        text.push('.');
        text.push_str(&name.0);
        Self(text)
    }

    /// The owning plugin's namespace.
    #[must_use]
    pub fn namespace(&self) -> &str {
        self.parts().0
    }

    /// Whether `namespace` owns this extension key.
    #[must_use]
    pub fn is_owned_by(&self, namespace: &str) -> bool {
        self.namespace() == namespace
    }

    /// Part of the key after the first dot.
    #[must_use]
    pub fn name(&self) -> &str {
        self.parts().1
    }

    /// Split the validated spelling without repeating grammar checks.
    #[expect(
        clippy::expect_used,
        reason = "validated keys always contain a separator"
    )]
    fn parts(&self) -> (&str, &str) {
        self.0
            .split_once('.')
            .expect("validated key has a separator")
    }
}

impl FromStr for Key {
    type Err = KeyError;

    fn from_str(text: &str) -> Result<Self, KeyError> {
        check_key(text)?;
        Ok(Self(text.into()))
    }
}

impl TryFrom<String> for Key {
    type Error = KeyError;

    fn try_from(text: String) -> Result<Self, KeyError> {
        check_key(&text)?;
        Ok(Self(text.into()))
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Lookup by spelling: the derived `Hash`, `Eq` and `Ord` all defer to the text's.
impl std::borrow::Borrow<str> for Key {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Key")
            .field("namespace", &self.namespace())
            .field("name", &self.name())
            .finish()
    }
}

impl ::serde::Serialize for Key {
    fn serialize<S: ::serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

/// Defines an enum of a closed shared vocabulary plus `Other` for a plugin's own words, read and
/// written as text.
macro_rules! vocabulary {
    ($(#[$meta:meta])* $name:ident, $vocabulary:literal, { $($variant:ident => $word:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $name {
            $(#[doc = concat!("Shared `", $word, "` vocabulary word.")]
            $variant,)+
            /// A plugin's own word, under its namespace.
            Other(Key),
        }

        impl $name {
            /// The owning plugin's namespace, or `None` for a shared word.
            #[must_use]
            pub fn namespace(&self) -> Option<&str> {
                match self {
                    Self::Other(key) => Some(key.namespace()),
                    $(Self::$variant)|+ => None,
                }
            }

            /// Whether this is a shared word or a word owned by `namespace`.
            #[must_use]
            pub fn is_shared_or_owned_by(&self, namespace: &str) -> bool {
                self.namespace().is_none_or(|owner| owner == namespace)
            }

            /// The plugin-owned key when `namespace` owns this word.
            #[must_use]
            pub fn key_owned_by(&self, namespace: &str) -> Option<&Key> {
                match self {
                    Self::Other(key) if key.is_owned_by(namespace) => Some(key),
                    Self::Other(_) $(| Self::$variant)+ => None,
                }
            }
        }

        impl FromStr for $name {
            type Err = VocabularyError;

            fn from_str(text: &str) -> Result<Self, VocabularyError> {
                match text {
                    $($word => Ok(Self::$variant),)+
                    _ => text
                        .parse()
                        .map(Self::Other)
                        .map_err(|source| VocabularyError::from_key($vocabulary, source)),
                }
            }
        }

        impl TryFrom<String> for $name {
            type Error = VocabularyError;

            fn try_from(text: String) -> Result<Self, VocabularyError> {
                match text.as_str() {
                    $($word => Ok(Self::$variant),)+
                    _ => Key::try_from(text)
                        .map(Self::Other)
                        .map_err(|source| VocabularyError::from_key($vocabulary, source)),
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                match self {
                    $(Self::$variant => f.write_str($word),)+
                    Self::Other(key) => key.fmt(f),
                }
            }
        }

        impl ::serde::Serialize for $name {
            fn serialize<S: ::serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                match self {
                    $(Self::$variant => serializer.serialize_str($word),)+
                    Self::Other(key) => key.serialize(serializer),
                }
            }
        }

        #[expect(clippy::missing_trait_methods, reason = "serde's default in-place deserialization is sufficient")]
        impl<'de> ::serde::Deserialize<'de> for $name {
            fn deserialize<D: ::serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = <String as ::serde::Deserialize>::deserialize(deserializer)?;
                Self::try_from(text).map_err(::serde::de::Error::custom)
            }
        }
    };
}

vocabulary!(
    /// A note kind: a shared word, or a plugin's own under its namespace.
    Kind, "kind", {
        Tap => "tap",
        Hold => "hold",
        Roll => "roll",
        Mine => "mine",
        Lift => "lift",
        Fake => "fake",
    }
);

vocabulary!(
    /// An easing: a shared word, or a plugin's own under its namespace.
    Ease, "easing", {
        Linear => "linear",
        Step => "step",
        In => "in",
        Out => "out",
        InOut => "in_out",
    }
);

vocabulary!(
    /// A marker kind: a shared word, or a plugin's own under its namespace.
    MarkerKind, "marker kind", {
        Section => "section",
        Bookmark => "bookmark",
    }
);

/// Validates `<namespace>.<name>` split at the first dot.
fn check_key(value: &str) -> Result<(), KeyError> {
    let (namespace, name) = value.split_once('.').ok_or(KeyError::MissingSeparator)?;
    check_namespace(namespace)?;
    if name.is_empty() {
        return Err(KeyError::EmptyName);
    }
    Ok(())
}

/// Validates the lowercase ASCII namespace grammar.
fn check_namespace(value: &str) -> Result<(), NamespaceError> {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return Err(NamespaceError::Empty);
    };
    if value.len() > 255 {
        return Err(NamespaceError::TooLong(value.len()));
    }
    if !first.is_ascii_lowercase() {
        return Err(NamespaceError::InvalidStart(first));
    }
    if let Some(bad) = chars.find(|character| {
        !(character.is_ascii_lowercase() || character.is_ascii_digit() || *character == '_')
    }) {
        return Err(NamespaceError::InvalidChar(bad));
    }
    Ok(())
}

/// Validates a chart-local layer name.
fn check_layer_name(value: &str) -> Result<(), LayerNameError> {
    if value.is_empty() {
        return Err(LayerNameError::Empty);
    }
    if value.trim() != value {
        return Err(LayerNameError::SurroundingWhitespace);
    }
    if value.chars().any(char::is_control) {
        return Err(LayerNameError::ControlChar);
    }
    if value.chars().take(65).count() > 64 {
        return Err(LayerNameError::TooLong);
    }
    Ok(())
}

/// Proofs for Kani, run with `cargo kani -p charter-document`.
#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(7)]
    fn a_bounded_namespace_is_accepted_exactly_for_its_ascii_grammar() {
        let bytes: [u8; 4] = kani::any();
        let length: usize = kani::any();
        kani::assume(length <= bytes.len());
        if let Ok(text) = std::str::from_utf8(&bytes[..length]) {
            let expected = bytes[..length].first().is_some_and(u8::is_ascii_lowercase)
                && bytes[1..length.max(1)].iter().all(|byte| {
                    byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'_'
                });
            assert!(check_namespace(text).is_ok() == expected);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Ease, Kind, MarkerKind};

    #[test]
    fn qualified_keys_keep_first_dot_names_and_namespace_first_order() {
        let key: Key = "ttr.shake.direction".parse().unwrap();
        assert_eq!(key.as_str(), "ttr.shake.direction");
        assert_eq!(key.to_string(), "ttr.shake.direction");
        assert_eq!(key.namespace(), "ttr");
        assert_eq!(key.name(), "shake.direction");
        let mut keys: Vec<Key> = ["ttr.slice", "a0.z", "a.z", "ttr.shake"]
            .into_iter()
            .map(|text| text.parse().unwrap())
            .collect();
        keys.sort();
        assert_eq!(
            keys.iter().map(ToString::to_string).collect::<Vec<_>>(),
            ["a.z", "a0.z", "ttr.shake", "ttr.slice"]
        );
        let built = Key::new(
            &Namespace::new("ttr").unwrap(),
            &Name::new("shake.direction").unwrap(),
        );
        assert_eq!(built, key);
    }

    #[test]
    fn long_keys_round_trip_and_hash_by_spelling() {
        let text = "ttr.a_long_plugin_name.with_more_parts";
        let key = Key::try_from(text.to_owned()).unwrap();
        let json = serde_json::to_string(&key).unwrap();
        let decoded: Key = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.as_str(), text);
        assert_eq!(decoded, key);
        assert_eq!(decoded.namespace(), "ttr");
        assert_eq!(decoded.name(), "a_long_plugin_name.with_more_parts");
        let values = std::collections::HashMap::from([(key, 1)]);
        assert_eq!(values.get(&decoded), Some(&1));
    }

    #[test]
    fn namespace_length_is_bounded_without_truncating_keys() {
        let boundary = "a".repeat(255);
        let parsed: Key = format!("{boundary}.name.with.dots").parse().unwrap();
        assert_eq!(parsed.namespace(), boundary);
        assert_eq!(parsed.name(), "name.with.dots");
        let too_long = "a".repeat(256);
        assert_eq!(
            Namespace::new(too_long.as_str()),
            Err(NamespaceError::TooLong(256))
        );
        assert_eq!(
            format!("{too_long}.name").parse::<Key>(),
            Err(KeyError::Namespace(NamespaceError::TooLong(256)))
        );
        assert_eq!(
            Key::try_from(format!("{too_long}.name")),
            Err(KeyError::Namespace(NamespaceError::TooLong(256)))
        );
    }

    #[test]
    #[expect(
        clippy::non_ascii_literal,
        reason = "the layer-name test counts a Unicode emoji as one character"
    )]
    fn layer_names_reject_empty_whitespace_controls_and_overlong_text() {
        let overlong = "a".repeat(65);
        for (bad, expected) in [
            ("", LayerNameError::Empty),
            (" Kick", LayerNameError::SurroundingWhitespace),
            ("Kick ", LayerNameError::SurroundingWhitespace),
            ("Kick\nSnare", LayerNameError::ControlChar),
            ("\u{7f}", LayerNameError::ControlChar),
            (overlong.as_str(), LayerNameError::TooLong),
        ] {
            assert_eq!(LayerName::new(bad), Err(expected), "{bad:?}");
        }
        assert_eq!(LayerName::new("Kick drum").unwrap().as_str(), "Kick drum");
        LayerName::new("🎵".repeat(64)).unwrap();
        assert_eq!(
            LayerName::new("🎵".repeat(65)),
            Err(LayerNameError::TooLong)
        );
    }

    proptest::proptest! {
        #![proptest_config(crate::proptest_config())]

        #[test]
        fn arbitrary_layer_names_never_bypass_validation(text in ".{0,80}") {
            let json = serde_json::to_string(&text).unwrap();
            match LayerName::new(text) {
                Ok(name) => {
                    let parsed: LayerName = serde_json::from_str(&json).unwrap();
                    proptest::prop_assert_eq!(parsed, name);
                }
                Err(_) => {
                    proptest::prop_assert!(serde_json::from_str::<LayerName>(&json).is_err());
                }
            }
        }
    }

    #[test]
    fn namespaces_are_lowercase_identifiers() {
        for good in ["osu_mania", "sm", "a1"] {
            assert!(Namespace::new(good).is_ok(), "{good:?} rejected");
        }
        for (bad, expected) in [
            ("", NamespaceError::Empty),
            ("Osu", NamespaceError::InvalidStart('O')),
            ("9k", NamespaceError::InvalidStart('9')),
            ("_x", NamespaceError::InvalidStart('_')),
            ("a.b", NamespaceError::InvalidChar('.')),
            ("a-b", NamespaceError::InvalidChar('-')),
            ("\u{e9}", NamespaceError::InvalidStart('\u{e9}')),
            ("a\u{e9}", NamespaceError::InvalidChar('\u{e9}')),
            ("a\u{ff11}", NamespaceError::InvalidChar('\u{ff11}')),
            ("a\0", NamespaceError::InvalidChar('\0')),
            ("a\n", NamespaceError::InvalidChar('\n')),
        ] {
            assert_eq!(Namespace::new(bad), Err(expected), "{bad:?}");
        }
    }

    #[test]
    fn keys_are_prefixed_names_split_at_the_first_dot() {
        let key: Key = "arcaea.timing.group".parse().unwrap();
        assert_eq!(key.namespace(), "arcaea");
        for (bad, expected) in [
            ("tap", KeyError::MissingSeparator),
            ("", KeyError::MissingSeparator),
            (".x", KeyError::Namespace(NamespaceError::Empty)),
            ("x.", KeyError::EmptyName),
            (
                "Osu.x",
                KeyError::Namespace(NamespaceError::InvalidStart('O')),
            ),
            (
                "9k.x",
                KeyError::Namespace(NamespaceError::InvalidStart('9')),
            ),
        ] {
            assert_eq!(bad.parse::<Key>(), Err(expected), "{bad:?}");
        }
    }

    #[test]
    fn kinds_are_shared_words_or_prefixed_names() {
        assert_eq!("tap".parse::<Kind>(), Ok(Kind::Tap));
        let flick: Kind = "psk.flick".parse().unwrap();
        assert_eq!(flick.namespace(), Some("psk"));
        for (bad, expected) in [
            ("slide", VocabularyError::UnknownWord { vocabulary: "kind" }),
            (
                "linear",
                VocabularyError::UnknownWord { vocabulary: "kind" },
            ),
            ("Tap", VocabularyError::UnknownWord { vocabulary: "kind" }),
            (
                ".x",
                VocabularyError::Key {
                    vocabulary: "kind",
                    source: KeyError::Namespace(NamespaceError::Empty),
                },
            ),
            (
                "psk.",
                VocabularyError::Key {
                    vocabulary: "kind",
                    source: KeyError::EmptyName,
                },
            ),
        ] {
            assert_eq!(bad.parse::<Kind>(), Err(expected), "{bad:?}");
        }
    }

    #[test]
    fn easings_are_shared_words_or_prefixed_names() {
        assert_eq!("in_out".parse::<Ease>(), Ok(Ease::InOut));
        let si: Ease = "arcaea.si".parse().unwrap();
        assert_eq!(si.namespace(), Some("arcaea"));
        for bad in ["tap", "bezier", ".x"] {
            assert!(bad.parse::<Ease>().is_err(), "{bad:?} accepted");
        }
    }

    #[test]
    fn every_shared_word_reads_back_as_itself() {
        for word in ["tap", "hold", "roll", "mine", "lift", "fake"] {
            assert_eq!(word.parse::<Kind>().unwrap().to_string(), word);
        }
        for word in ["linear", "step", "in", "out", "in_out"] {
            assert_eq!(word.parse::<Ease>().unwrap().to_string(), word);
        }
    }

    #[test]
    fn identifiers_deserialize_through_their_grammar_and_write_as_plain_strings() {
        serde_json::from_value::<Kind>(serde_json::json!("slide")).unwrap_err();
        let kind: Kind = serde_json::from_value(serde_json::json!("psk.flick")).unwrap();
        assert_eq!(
            serde_json::to_value(&kind).unwrap(),
            serde_json::json!("psk.flick")
        );
    }

    #[test]
    fn maps_keyed_by_validated_strings_look_up_by_plain_str() {
        let plugins =
            std::collections::BTreeMap::from([(Namespace::new("swing").unwrap(), "0.2.0")]);
        assert_eq!(plugins.get("swing"), Some(&"0.2.0"));
    }

    #[test]
    fn a_key_keeps_its_name_after_the_first_dot() {
        let key: Key = "arcaea.timing.group".parse().unwrap();
        assert_eq!((key.namespace(), key.name()), ("arcaea", "timing.group"));
        assert_eq!(key.to_string(), "arcaea.timing.group");
    }

    #[test]
    fn keys_tell_whether_a_namespace_owns_them() {
        let key: Key = "sm.stop".parse().unwrap();
        assert!(key.is_owned_by("sm"));
        assert!(!key.is_owned_by("ttr"));
    }

    #[test]
    fn vocabulary_words_tell_whether_a_ruleset_should_keep_them() {
        assert!(
            "bookmark"
                .parse::<MarkerKind>()
                .unwrap()
                .is_shared_or_owned_by("sm")
        );
        assert!(
            "sm.label"
                .parse::<MarkerKind>()
                .unwrap()
                .is_shared_or_owned_by("sm")
        );
        assert!(
            !"ttr.section"
                .parse::<MarkerKind>()
                .unwrap()
                .is_shared_or_owned_by("sm")
        );
    }

    #[test]
    fn vocabulary_words_expose_their_key_only_for_the_owning_namespace() {
        let label = "sm.label".parse::<MarkerKind>().unwrap();
        assert_eq!(label.key_owned_by("sm").unwrap().name(), "label");
        assert!(label.key_owned_by("ttr").is_none());
        assert!(
            "bookmark"
                .parse::<MarkerKind>()
                .unwrap()
                .key_owned_by("sm")
                .is_none()
        );
    }
}
