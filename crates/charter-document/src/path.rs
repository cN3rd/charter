use charter_primitives::string_newtype;

/// Why text is not a valid [`FileName`] or [`ResourcePath`].
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    /// The path or one of its `/`-separated components is empty.
    #[error("path {0:?} is empty or has an empty component")]
    Empty(String),
    /// A component is `.` or `..`.
    #[error("path {0:?} contains `.` or `..`")]
    Traversal(String),
    /// The path contains a forbidden character (`\`, `:`, NUL, or `/` in a file name).
    #[error("path {path:?} cannot contain {character:?}")]
    ForbiddenChar {
        /// The rejected path text.
        path: String,
        /// The first forbidden character found.
        character: char,
    },
}

/// Validates one path component; forbids `/` too when `single` is true.
fn check_component(path: &str, component: &str, single: bool) -> Result<(), PathError> {
    if component.is_empty() {
        return Err(PathError::Empty(path.to_owned()));
    }
    if matches!(component, "." | "..") {
        return Err(PathError::Traversal(path.to_owned()));
    }
    if let Some(character) = component
        .chars()
        .find(|character| matches!(character, '\\' | ':' | '\0') || (single && *character == '/'))
    {
        return Err(PathError::ForbiddenChar {
            path: path.to_owned(),
            character,
        });
    }
    Ok(())
}

string_newtype!(
    /// A single file name to read or write beside another file.
    ///
    /// Empty names, `.` and `..`, separators, NUL and `:` are refused.
    ///
    /// ```
    /// # use charter_document::FileName;
    /// let file: FileName = FileName::new("info.plist").unwrap();
    /// assert_eq!(file.as_str(), "info.plist");
    /// ```
    ///
    /// A chart resource path is not a file name:
    ///
    /// ```compile_fail
    /// # use charter_document::{FileName, ResourcePath};
    /// let file: FileName = ResourcePath::new("info.plist").unwrap();
    /// ```
    FileName,
    PathError,
    |v| check_component(&v, &v, true)
);

string_newtype!(
    /// A file path relative to the chart's directory, safe to join onto it.
    ///
    /// `/` is the only separator, and every component is non-empty, is neither `.` nor `..`,
    /// and contains no `\`, `:` or NUL. That excludes absolute paths, drive letters, UNC
    /// prefixes and traversal. Whoever opens the file must still refuse a link that leaves the
    /// chart's directory, since links can change after parsing.
    ResourcePath,
    PathError,
    |v| v
        .split('/')
        .try_for_each(|component| check_component(&v, component, false))
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_relative_paths_pass() {
        ResourcePath::new("keysounds/clap.wav").unwrap();
        for (bad, expected) in [
            ("", PathError::Empty(String::new())),
            ("/etc/passwd", PathError::Empty("/etc/passwd".to_owned())),
            ("a//b", PathError::Empty("a//b".to_owned())),
            ("a/", PathError::Empty("a/".to_owned())),
            ("./a", PathError::Traversal("./a".to_owned())),
            ("a/../b", PathError::Traversal("a/../b".to_owned())),
            ("..", PathError::Traversal("..".to_owned())),
            (
                "C:/x",
                PathError::ForbiddenChar {
                    path: "C:/x".to_owned(),
                    character: ':',
                },
            ),
            (
                "a\\b",
                PathError::ForbiddenChar {
                    path: "a\\b".to_owned(),
                    character: '\\',
                },
            ),
            (
                "\\\\srv\\x",
                PathError::ForbiddenChar {
                    path: "\\\\srv\\x".to_owned(),
                    character: '\\',
                },
            ),
            (
                "a\0",
                PathError::ForbiddenChar {
                    path: "a\0".to_owned(),
                    character: '\0',
                },
            ),
        ] {
            assert_eq!(ResourcePath::new(bad), Err(expected), "{bad:?}");
        }
    }

    #[test]
    fn file_names_are_single_plain_components() {
        for good in ["info.plist", ".hidden", "..notes", "a b", "caf\u{e9}.wav"] {
            let name = FileName::new(good).unwrap();
            assert_eq!(name.as_str(), good);
            assert_eq!(name.to_string(), good);
        }
        for (bad, expected) in [
            ("", PathError::Empty(String::new())),
            (".", PathError::Traversal(".".to_owned())),
            ("..", PathError::Traversal("..".to_owned())),
            (
                "../escape.txt",
                PathError::ForbiddenChar {
                    path: "../escape.txt".to_owned(),
                    character: '/',
                },
            ),
            (
                "/etc/passwd",
                PathError::ForbiddenChar {
                    path: "/etc/passwd".to_owned(),
                    character: '/',
                },
            ),
            (
                "a/b",
                PathError::ForbiddenChar {
                    path: "a/b".to_owned(),
                    character: '/',
                },
            ),
            (
                "a\\b",
                PathError::ForbiddenChar {
                    path: "a\\b".to_owned(),
                    character: '\\',
                },
            ),
            (
                "\\\\server\\share",
                PathError::ForbiddenChar {
                    path: "\\\\server\\share".to_owned(),
                    character: '\\',
                },
            ),
            (
                "C:\\file",
                PathError::ForbiddenChar {
                    path: "C:\\file".to_owned(),
                    character: ':',
                },
            ),
            (
                "a:b",
                PathError::ForbiddenChar {
                    path: "a:b".to_owned(),
                    character: ':',
                },
            ),
            (
                "a\0b",
                PathError::ForbiddenChar {
                    path: "a\0b".to_owned(),
                    character: '\0',
                },
            ),
        ] {
            assert_eq!(FileName::new(bad), Err(expected), "{bad:?}");
        }
    }
}
