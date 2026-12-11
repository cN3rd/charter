/// Define a validated string with display, borrowed lookup and serde support.
///
/// Text uses an inline or shared [`EcoString`](ecow::EcoString), so the consuming crate depends on
/// `ecow` as it does on `serde`. The error type and validation belong to the consuming domain;
/// this macro supplies only the representation and conversions.
///
/// ```
/// use charter_primitives::string_newtype;
///
/// #[derive(Debug, PartialEq, Eq)]
/// pub struct EmptyLabel;
/// impl std::fmt::Display for EmptyLabel {
///     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
///         f.write_str("label cannot be empty")
///     }
/// }
///
/// string_newtype!(
///     /// A nonempty label.
///     Label, EmptyLabel, |text| if text.is_empty() { Err(EmptyLabel) } else { Ok(()) }
/// );
/// assert_eq!(Label::new("hello").unwrap().as_str(), "hello");
/// assert_eq!(Label::new(""), Err(EmptyLabel));
/// ```
#[macro_export]
macro_rules! string_newtype {
    ($(#[$meta:meta])* $name:ident, $error:ty, |$v:ident| $check:expr) => {
        $(#[$meta])*
        #[derive(
            Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, ::serde::Serialize, ::serde::Deserialize,
        )]
        #[serde(try_from = "String")]
        pub struct $name(::ecow::EcoString);

        impl TryFrom<String> for $name {
            type Error = $error;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }

        impl $name {
            /// # Errors
            ///
            /// Returns an error if `value` breaks this type's grammar.
            pub fn new(value: impl Into<::ecow::EcoString>) -> Result<Self, $error> {
                let $v: ::ecow::EcoString = value.into();
                $check?;
                Ok(Self($v))
            }

            /// The validated text held by this identifier.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl ::std::borrow::Borrow<str> for $name {
            fn borrow(&self) -> &str {
                &self.0
            }
        }
    };
}

#[cfg(test)]
#[expect(
    unreachable_pub,
    reason = "the macro's public interface is exercised on a private test fixture"
)]
mod tests {
    #[derive(Debug, PartialEq, Eq, thiserror::Error)]
    #[error("text cannot be empty")]
    pub struct EmptyText;

    string_newtype!(
        /// Nonempty text used to exercise the shared representation.
        Text,
        EmptyText,
        |value| if value.is_empty() {
            Err(EmptyText)
        } else {
            Ok(())
        }
    );

    #[test]
    fn generated_strings_preserve_validation_and_borrowed_lookup() {
        assert_eq!(Text::new(""), Err(EmptyText));
        serde_json::from_str::<Text>("\"\"").unwrap_err();
        let text: Text = serde_json::from_str("\"hello\"").unwrap();
        assert_eq!(text.as_str(), "hello");
        assert_eq!(serde_json::to_string(&text).unwrap(), "\"hello\"");
        let values = std::collections::BTreeMap::from([(text.clone(), 1)]);
        assert_eq!(values.get("hello"), Some(&1));
        assert_eq!(text.to_string(), "hello");
    }
}
