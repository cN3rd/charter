//! A plugin's own words, declared once as a Rust enum.

use charter_document::{Key, Name, Namespace};

/// What a qualified key means to one plugin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spelled<V> {
    /// One of the plugin's own words.
    Known(V),
    /// In the plugin's namespace, but not a word it defines.
    Unknown,
    /// Another namespace's word, left for its own plugin to read.
    Foreign,
}

/// The least, in key order, of `keys` that `namespace` owns: one of the plugin's own keys where
/// the plugin defines none, such as a property its checks then refuse as unknown.
#[must_use]
pub fn first_owned<'a>(keys: impl Iterator<Item = &'a Key>, namespace: &str) -> Option<Key> {
    keys.filter(|key| key.is_owned_by(namespace)).min().cloned()
}

/// A plugin's closed set of words under its namespace, such as Tap Tap Revenge's note kinds.
///
/// Declare one with [`vocabulary!`](crate::vocabulary). Matching on the enum is exhaustive,
/// so adding a word points at every place that must handle it.
pub trait Vocabulary: Copy + Eq + 'static {
    /// Namespace owning every word, such as `ttr`.
    const NAMESPACE: &'static str;
    /// Every word, in declaration order.
    const ALL: &'static [Self];

    /// The part after the namespace, such as `shake`.
    fn name(self) -> &'static str;

    /// What `key` means to this plugin.
    #[must_use]
    fn parse(key: &Key) -> Spelled<Self> {
        // ponytail: a linear scan, as a plugin owns a handful of words; index them if one
        // grows to hundreds.
        if !key.is_owned_by(Self::NAMESPACE) {
            return Spelled::Foreign;
        }
        Self::ALL
            .iter()
            .copied()
            .find(|word| word.name() == key.name())
            .map_or(Spelled::Unknown, Spelled::Known)
    }

    /// The qualified key, such as `ttr.shake`.
    ///
    /// # Panics
    ///
    /// When a declaration spells a namespace or name the format rejects, which a plugin's own
    /// round-trip tests catch.
    #[must_use]
    #[expect(
        clippy::expect_used,
        reason = "vocabularies are compile-time literals exercised by plugin tests"
    )]
    fn key(self) -> Key {
        Key::new(
            &Namespace::new(Self::NAMESPACE).expect("declared namespace is valid"),
            &Name::new(self.name()).expect("declared word is valid"),
        )
    }
}

/// Declares a plugin's words as an enum implementing [`Vocabulary`]. The namespace is a string
/// literal or the name of a constant holding one.
///
/// ```
/// const ID: &str = "ttr";
/// charter_plugin::vocabulary! {
///     /// Tap Tap Revenge's own note kinds.
///     pub enum Word in ID {
///         /// A directional shake.
///         Shake => "shake",
///     }
/// }
/// use charter_plugin::Vocabulary;
/// assert_eq!(Word::Shake.key().as_str(), "ttr.shake");
/// ```
#[macro_export]
macro_rules! vocabulary {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident in $namespace:tt {
            $($(#[$word_meta:meta])* $variant:ident => $word:literal),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        $vis enum $name {
            $($(#[$word_meta])* $variant,)+
        }

        #[expect(
            clippy::missing_trait_methods,
            reason = "every vocabulary shares the trait's parsing and key spelling"
        )]
        impl $crate::Vocabulary for $name {
            const NAMESPACE: &'static str = $namespace;
            const ALL: &'static [Self] = &[$(Self::$variant,)+];

            fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $word,)+
                }
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_least_key_a_namespace_owns_is_found_among_foreign_ones() {
        let keys: Vec<Key> = ["test.zed", "other.a", "test.b", "testing.a"]
            .iter()
            .map(|key| key.parse().unwrap())
            .collect();
        let found = first_owned(keys.iter(), "test");
        assert_eq!(found.as_ref().map(Key::as_str), Some("test.b"));
        assert_eq!(first_owned(keys.iter(), "none"), None);
    }

    crate::vocabulary! {
        /// Words for the test.
        enum Word in "test" {
            /// First word.
            Shake => "shake",
            /// A name with a dot after the first one.
            Nested => "group.member",
        }
    }

    fn spelled(text: &str) -> Spelled<Word> {
        Word::parse(&text.parse::<Key>().unwrap())
    }

    #[test]
    fn keys_parse_as_known_unknown_or_foreign_words() {
        assert_eq!(spelled("test.shake"), Spelled::Known(Word::Shake));
        assert_eq!(spelled("test.group.member"), Spelled::Known(Word::Nested));
        assert_eq!(spelled("test.slice"), Spelled::Unknown);
        assert_eq!(spelled("tests.shake"), Spelled::Foreign);
        assert_eq!(spelled("other.shake"), Spelled::Foreign);
    }

    #[test]
    fn every_word_writes_a_key_that_parses_back_as_itself() {
        for &word in Word::ALL {
            assert_eq!(Word::parse(&word.key()), Spelled::Known(word));
        }
        assert_eq!(Word::Nested.key().as_str(), "test.group.member");
    }
}
