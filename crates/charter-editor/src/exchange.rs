//! Format selection and file plans for importing and exporting songs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use charter_document::FileName;
use charter_plugin::{ExportedSong, RulesetPlugin, SongFormat, SongResource};

use crate::Song;

/// A format and its position in its ruleset plugin's list.
pub type Choice = (&'static dyn RulesetPlugin, usize, String);

/// A file waiting on a format choice.
#[derive(Debug)]
pub enum Pending {
    /// A song and its companion files to import.
    Import {
        /// The file's path.
        path: PathBuf,
        /// Main file contents.
        bytes: Vec<u8>,
        /// Companion file contents.
        companions: BTreeMap<FileName, Vec<u8>>,
    },
    /// The song to export to a file.
    Export {
        /// The chosen destination.
        path: PathBuf,
    },
}

/// The user's pending choice between formats sharing an extension.
#[derive(Debug)]
pub struct Choosing {
    /// The import or export waiting on the choice.
    pub file: Pending,
    /// Matching formats.
    pub formats: Vec<Choice>,
}

/// An export awaiting the host's confirmation that its files were written.
#[derive(Debug)]
pub struct Exporting {
    /// The main file's destination.
    pub path: PathBuf,
    /// The message to show after a successful write.
    pub message: String,
}

/// Everything the host needs to write a plugin's export.
#[derive(Debug)]
pub struct ExportPlan {
    /// Main file destination.
    pub path: PathBuf,
    /// Main file contents.
    pub bytes: Vec<u8>,
    /// Files generated beside it.
    pub beside: Vec<(PathBuf, Vec<u8>)>,
    /// Existing files to copy or convert beside it.
    pub resources: Vec<(PathBuf, PathBuf, SongResource)>,
    /// Description to show once the host has written everything.
    pub message: String,
}

/// Formats offered by all plugins, in their order.
pub fn song_formats<'a>(
    plugins: &'a [&'static dyn RulesetPlugin],
) -> impl Iterator<Item = (&'static dyn RulesetPlugin, usize, SongFormat)> + 'a {
    plugins.iter().flat_map(|&plugin| {
        plugin
            .song_formats()
            .into_iter()
            .enumerate()
            .map(move |(index, format)| (plugin, index, format))
    })
}

/// Find the plugin matching the song's ruleset.
pub fn song_plugin(
    plugins: &[&'static dyn RulesetPlugin],
    song: &Song,
) -> Option<&'static dyn RulesetPlugin> {
    let id = song.document().document().ruleset.id.as_str();
    plugins.iter().copied().find(|plugin| plugin.id() == id)
}

/// Formats available to import, and companion files to request from the host.
pub fn importable(
    plugins: &[&'static dyn RulesetPlugin],
) -> (Vec<(String, Vec<String>)>, Vec<FileName>) {
    let mut companions = Vec::new();
    let formats = song_formats(plugins)
        .map(|(_, _, format)| {
            companions.extend(format.companions);
            (format.name, format.extensions)
        })
        .collect();
    companions.sort();
    companions.dedup();
    (formats, companions)
}

/// Matching formats for a file to import.
pub fn imports_for(plugins: &[&'static dyn RulesetPlugin], path: &Path) -> Vec<Choice> {
    let extension = extension(path);
    song_formats(plugins)
        .filter(|(_, _, format)| named(format, extension))
        .map(|(plugin, index, format)| (plugin, index, format.name))
        .collect()
}

/// Matching formats for an export and its destination; default to the first
/// format with its extension when none match.
pub fn exports_for(plugin: &'static dyn RulesetPlugin, path: &Path) -> (PathBuf, Vec<Choice>) {
    let all = plugin.song_formats();
    let extension = extension(path);
    let mut formats: Vec<Choice> = all
        .iter()
        .enumerate()
        .filter(|(_, format)| named(format, extension))
        .map(|(index, format)| (plugin, index, format.name.clone()))
        .collect();
    let mut path = path.to_path_buf();
    if formats.is_empty()
        && let Some(first) = all.first()
    {
        path.set_extension(first.extensions.first().map_or("", String::as_str));
        formats.push((plugin, 0, first.name.clone()));
    }
    (path, formats)
}

/// Plan the main export and its companion files inside the chosen folder.
pub fn export_plan(
    exported: ExportedSong,
    path: PathBuf,
    name: &str,
    audio: Option<&Path>,
    artwork: Option<&Path>,
) -> ExportPlan {
    let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let path = exported
        .file_name
        .as_ref()
        .map_or(path, |main| folder.join(main.as_str()));
    let mut left_out = exported.left_out;
    let mut resources = Vec::new();
    for (copy, resource) in &exported.copies {
        let from = match resource {
            SongResource::Audio | SongResource::M4aAudio => audio,
            SongResource::Artwork | SongResource::SquareArtwork { .. } => artwork,
        };
        let Some(from) = from else {
            left_out.push(format!("{copy}, as the song's file is not chosen"));
            continue;
        };
        resources.push((from.to_path_buf(), folder.join(copy.as_str()), *resource));
    }
    let beside = exported
        .beside
        .into_iter()
        .map(|(made, bytes)| (folder.join(made.as_str()), bytes))
        .collect();
    let message = described(&format!("Exported {name} to {}", path.display()), &left_out);
    ExportPlan {
        path,
        bytes: exported.bytes,
        beside,
        resources,
        message,
    }
}

/// Describe a completed import or export, including anything it left out.
#[must_use]
pub fn described(done: &str, left_out: &[String]) -> String {
    if left_out.is_empty() {
        format!("{done}.")
    } else {
        format!("{done}, leaving out {}.", left_out.join("; "))
    }
}

/// Whether `format` names the file's extension.
fn named(format: &SongFormat, extension: Option<&str>) -> bool {
    let Some(extension) = extension else {
        return false;
    };
    format.extensions.iter().any(|known| {
        if known.is_ascii() && extension.is_ascii() {
            known.eq_ignore_ascii_case(extension)
        } else {
            known.to_lowercase() == extension.to_lowercase()
        }
    })
}

/// A path's extension, borrowed if it is UTF-8.
fn extension(path: &Path) -> Option<&str> {
    path.extension()?.to_str()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error;

    #[derive(Debug)]
    struct Formats;

    #[expect(
        clippy::missing_trait_methods,
        reason = "the test plugin only supplies format metadata"
    )]
    impl RulesetPlugin for Formats {
        fn id(&self) -> &'static str {
            "formats"
        }

        fn check(
            &self,
            _: charter_document::DocumentView<'_>,
        ) -> Result<(), Box<dyn Error + Send + Sync>> {
            Ok(())
        }

        fn song_formats(&self) -> Vec<SongFormat> {
            vec![
                SongFormat {
                    name: "first".to_owned(),
                    extensions: vec!["track".to_owned()],
                    companions: vec![FileName::new("info.plist").unwrap()],
                },
                SongFormat {
                    name: "second".to_owned(),
                    extensions: vec!["TRACK".to_owned()],
                    companions: vec![FileName::new("info.plist").unwrap()],
                },
            ]
        }
    }

    const PLUGINS: &[&dyn RulesetPlugin] = &[&Formats];

    #[test]
    fn choices_outlive_a_locally_owned_plugin_list() {
        let choices = {
            let registry = PLUGINS.to_vec();
            imports_for(&registry, Path::new("song.track"))
        };
        let names: Vec<_> = choices.iter().map(|(_, _, name)| name.as_str()).collect();
        assert_eq!(names, ["first", "second"]);
        assert_eq!(choices[1].1, 1);
    }

    #[test]
    fn matching_is_case_insensitive_and_companions_are_unique() {
        let (offered, companions) = importable(PLUGINS);
        assert_eq!(offered.len(), 2);
        assert_eq!(companions, [FileName::new("info.plist").unwrap()]);
        assert_eq!(imports_for(PLUGINS, Path::new("SONG.Track")).len(), 2);
        assert!(imports_for(PLUGINS, Path::new("song.other")).is_empty());
        let (path, choices) = exports_for(&Formats, Path::new("song.other"));
        assert_eq!(path, Path::new("song.track"));
        assert_eq!(choices.len(), 1);
    }

    #[test]
    fn extension_matching_preserves_unicode_lowercase_semantics() {
        let format = SongFormat {
            name: "unicode".into(),
            extensions: vec!["\u{c4}BC".into()],
            companions: Vec::new(),
        };
        assert!(named(&format, Some("\u{e4}bc")));
        assert!(!named(&format, None));
        assert!(!named(&format, Some("abc")));
    }

    #[test]
    fn export_plan_places_every_file_beside_the_main_file_and_reports_missing_resources() {
        let exported = ExportedSong {
            bytes: b"track".to_vec(),
            file_name: Some(FileName::new("main.track").unwrap()),
            beside: BTreeMap::from([(FileName::new("info.plist").unwrap(), b"info".to_vec())]),
            copies: vec![
                (FileName::new("audio.ogg").unwrap(), SongResource::Audio),
                (FileName::new("cover.png").unwrap(), SongResource::Artwork),
            ],
            left_out: vec!["the preview".to_owned()],
        };
        let plan = export_plan(
            exported,
            PathBuf::from("/out/chosen.track"),
            "first",
            Some(Path::new("/songs/audio.ogg")),
            None,
        );
        assert_eq!(plan.path, Path::new("/out/main.track"));
        assert_eq!(
            plan.beside,
            [(PathBuf::from("/out/info.plist"), b"info".to_vec())]
        );
        assert_eq!(
            plan.resources,
            [(
                PathBuf::from("/songs/audio.ogg"),
                PathBuf::from("/out/audio.ogg"),
                SongResource::Audio
            )]
        );
        assert_eq!(
            plan.message,
            "Exported first to /out/main.track, leaving out the preview; cover.png, as the song's file is not chosen."
        );
    }
}
