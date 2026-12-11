//! Plugin format selection, imports and export plans independent of dialogs.

use super::Session;
use crate::{Discard, FormatId, Request, Ticket};
use charter_audio::playback::Loaded;
use charter_core::FileName;
use charter_editor::Song;
use charter_editor::exchange::{self, Choice, Choosing, Exporting, Pending};
use std::collections::BTreeMap;
use std::path::Path;

impl Session {
    /// Whether any plugin can read a song from another program.
    #[must_use]
    pub fn songs_importable(&self) -> bool {
        exchange::song_formats(self.plugins()).next().is_some()
    }

    /// Whether the open song's plugin can export it.
    #[must_use]
    pub fn song_exportable(&self) -> bool {
        self.song()
            .and_then(|song| exchange::song_plugin(self.plugins(), song))
            .is_some_and(|plugin| !plugin.song_formats().is_empty())
    }

    /// Ask the host to choose an importable file and its companion files.
    pub(crate) fn ask_import(&mut self) {
        let (formats, companions) = exchange::importable(self.plugins());
        self.request(Request::ChooseImport {
            formats,
            companions,
        });
    }

    /// Ask where to export the open song.
    pub(crate) fn ask_export(&mut self) {
        let Some(song) = self.song() else {
            return;
        };
        let Some(plugin) = exchange::song_plugin(self.plugins(), song) else {
            return;
        };
        let formats: Vec<_> = plugin
            .song_formats()
            .into_iter()
            .map(|format| (format.name, format.extensions))
            .collect();
        if !formats.is_empty() {
            let name = song.document().document().metadata.title.clone();
            self.request(Request::ChooseExport { name, formats });
        }
    }

    /// Read a host-supplied song using the matching plugin, or offer a format choice.
    pub(crate) fn import_song(
        &mut self,
        path: &Path,
        bytes: Vec<u8>,
        companions: BTreeMap<FileName, Vec<u8>>,
    ) {
        let formats = exchange::imports_for(self.plugins(), path);
        let file = Pending::Import {
            path: path.to_path_buf(),
            bytes,
            companions,
        };
        self.start_format(file, formats);
    }

    /// Export to the selected location, asking which format when several match.
    pub(crate) fn export_song(&mut self, path: &Path) {
        let Some(plugin) = self
            .song()
            .and_then(|song| exchange::song_plugin(self.plugins(), song))
        else {
            return;
        };
        let (path, formats) = exchange::exports_for(plugin, path);
        self.start_format(Pending::Export { path }, formats);
    }

    /// Expose the choice when ambiguous, otherwise continue immediately.
    fn start_format(&mut self, file: Pending, mut formats: Vec<Choice>) {
        if formats.len() > 1 {
            let id = self.mint_ticket();
            self.files.offer_formats(id, Choosing { file, formats });
        } else if let Some(only) = formats.pop() {
            self.finish_format(only, file);
        } else if let Pending::Import { path, .. } = file {
            self.message = Some(format!(
                "{} did not import: no game reads that kind of file",
                path.display()
            ));
        }
    }

    /// Complete a pending import or export using the user's chosen format.
    pub(crate) fn choose_format(&mut self, index: FormatId) {
        if let Some((choice, file)) = self.files.choose_format(index) {
            self.finish_format(choice, file);
        } else if self.files.choosing().is_some() {
            self.message =
                Some("The selected format is not available; choose a listed format".to_owned());
        }
    }

    /// Perform the chosen plugin conversion and queue its next host request.
    fn finish_format(&mut self, choice: Choice, file: Pending) {
        let (plugin, index, name) = choice;
        match file {
            Pending::Import {
                path,
                bytes,
                companions,
            } => {
                let imported = match plugin.import_song(index, &bytes, &companions) {
                    Ok(imported) => imported,
                    Err(why) => {
                        self.message = Some(format!("{} did not import: {why}", path.display()));
                        return;
                    }
                };
                let audio = path.parent().map(|folder| {
                    folder.join(imported.document.document().metadata.audio.as_str())
                });
                let note = exchange::described(
                    &format!("Imported {name} as a {} song", plugin.name()),
                    &imported.left_out,
                );
                self.after_asking(Discard::Open {
                    path: None,
                    song: Box::new(Song::new(imported.document, self.plugins())),
                    restored: false,
                    audio,
                    artwork: None,
                    note: Some(note),
                });
            }
            Pending::Export { path } => {
                if self.files.export_ticket().is_some() {
                    self.message = Some("An export is already in progress".to_owned());
                    return;
                }
                let Some(song) = self.song() else { return };
                let audio = self.audio_file();
                let seconds = self
                    .playback
                    .audio
                    .as_ref()
                    .filter(|status| audio.as_deref() == Some(status.file.as_path()))
                    .and_then(|status| match status.loaded {
                        Loaded::Ready(seconds) => {
                            std::time::Duration::try_from_secs_f64(seconds).ok()
                        }
                        Loaded::Failed => None,
                    });
                match plugin.export_song(index, song.document(), seconds) {
                    Ok(exported) => {
                        let ticket = self.mint_ticket();
                        let plan = exchange::export_plan(
                            exported,
                            path,
                            &name,
                            audio.as_deref(),
                            self.artwork_file().as_deref(),
                        );
                        let companions = plan
                            .beside
                            .iter()
                            .map(|(destination, _)| destination.clone())
                            .chain(
                                plan.resources
                                    .iter()
                                    .map(|(_, destination, _)| destination.clone()),
                            )
                            .collect();
                        if !self.files.start_export(
                            ticket,
                            Exporting {
                                message: plan.message,
                                path: plan.path.clone(),
                            },
                            companions,
                        ) {
                            self.message = Some("An export is already in progress".to_owned());
                            return;
                        }
                        self.message = Some(format!("Exporting {name}…"));
                        self.request(Request::WriteExport {
                            ticket,
                            path: plan.path,
                            bytes: plan.bytes,
                            beside: plan.beside,
                            resources: plan.resources,
                        });
                    }
                    Err(why) => self.message = Some(format!("The song did not export: {why}")),
                }
            }
        }
    }

    /// Announce completion only after the matching export is written.
    pub(crate) fn export_written(&mut self, ticket: Ticket, path: &Path) {
        if let Some(message) = self.files.export_written(ticket, path) {
            self.message = Some(message);
        }
    }

    /// Report a failed export and forget the pending success message.
    pub(crate) fn export_failed(&mut self, ticket: Ticket, path: &Path, why: &str) {
        if self.files.export_failed(ticket, path) {
            self.message = Some(format!("{} was not written: {why}", path.display()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Answer;
    use std::path::PathBuf;

    #[test]
    fn a_second_export_does_not_replace_the_active_write_or_queue_another_worker() {
        let mut session = Session::new(crate::test_support::FORMAT_PLUGINS);
        session.answer(Answer::ImportedSong {
            path: "/songs/source.fmt".into(),
            bytes: b"track".to_vec(),
            companions: BTreeMap::new(),
        });
        session.choose_format(FormatId(0));
        session.take_requests();
        session.export_song(Path::new("/exports/first.fmt"));
        session.choose_format(FormatId(0));
        let requests = session.take_requests();
        let [Request::WriteExport { ticket, .. }] = requests.as_slice() else {
            panic!("first export must start one worker");
        };
        let first = *ticket;
        session.export_song(Path::new("/exports/second.fmt"));
        session.choose_format(FormatId(0));
        assert!(
            !session
                .take_requests()
                .iter()
                .any(|request| matches!(request, Request::WriteExport { .. }))
        );
        assert_eq!(session.export_ticket(), Some(first));
        assert!(
            session
                .message
                .as_ref()
                .is_some_and(|why| why.contains("already"))
        );
        session.answer(Answer::ExportWritten {
            ticket: first,
            path: "/exports/first.fmt".into(),
        });
        assert!(
            session
                .message
                .as_ref()
                .is_some_and(|why| why.contains("Exported"))
        );
        session.export_song(Path::new("/exports/second.fmt"));
        session.choose_format(FormatId(0));
        assert!(
            matches!(session.take_requests().as_slice(), [Request::WriteExport { ticket: next, path, .. }]
            if *next != first && path == Path::new("/exports/second.fmt"))
        );
    }

    #[test]
    fn an_invalid_format_choice_reports_failure_without_discarding_the_file() {
        let mut session = Session::new(crate::test_support::FORMAT_PLUGINS);
        session.answer(Answer::ImportedSong {
            path: "/songs/kept.fmt".into(),
            bytes: b"track".to_vec(),
            companions: BTreeMap::new(),
        });
        session.choose_format(FormatId(usize::MAX));
        assert!(session.files.choosing().is_some());
        assert!(
            session
                .message
                .as_ref()
                .is_some_and(|why| why.contains("format"))
        );
        session.choose_format(FormatId(0));
        assert!(session.files.choosing().is_none());
        assert!(session.opened().is_some());
    }

    #[test]
    fn replacing_format_choice_with_identical_options_gets_a_new_identity() {
        let mut session = Session::new(crate::test_support::FORMAT_PLUGINS);
        let choose = |state: &mut Session, path: &str| {
            state.answer(Answer::ImportedSong {
                path: PathBuf::from(path),
                bytes: b"track".to_vec(),
                companions: BTreeMap::new(),
            });
            let Some(crate::Prompt::ChooseFormat { id, importing }) = state.files().prompt() else {
                panic!("two matching formats must ask");
            };
            assert!(importing);
            let options: Vec<_> = state
                .files()
                .choosing()
                .unwrap()
                .formats
                .iter()
                .map(|(_, _, name)| name.clone())
                .collect();
            (id, options)
        };
        let (first, options) = choose(&mut session, "/songs/first.fmt");
        let (next, same_options) = choose(&mut session, "/songs/second.fmt");
        assert_eq!(options, same_options);
        assert_ne!(first, next);
    }

    #[test]
    fn stale_export_failure_does_not_consume_a_newer_success() {
        let mut session = Session::default();
        session.files.start_export(
            Ticket(2),
            Exporting {
                path: PathBuf::from("new.chart"),
                message: "Exported new chart".to_owned(),
            },
            vec![],
        );
        session.answer(Answer::ExportFailed {
            ticket: Ticket(1),
            path: PathBuf::from("old.chart"),
            why: "disk full".to_owned(),
        });
        session.answer(Answer::ExportWritten {
            ticket: Ticket(2),
            path: PathBuf::from("new.chart"),
        });
        assert_eq!(session.message.as_deref(), Some("Exported new chart"));
    }

    #[test]
    fn a_mismatched_export_path_does_not_fail_the_active_write() {
        let mut session = Session::default();
        session.files.start_export(
            Ticket(2),
            Exporting {
                path: PathBuf::from("new.chart"),
                message: "Exported new chart".to_owned(),
            },
            vec![],
        );
        session.answer(Answer::ExportFailed {
            ticket: Ticket(2),
            path: PathBuf::from("unrelated.chart"),
            why: "disk full".to_owned(),
        });
        session.answer(Answer::ExportWritten {
            ticket: Ticket(2),
            path: PathBuf::from("new.chart"),
        });
        assert_eq!(session.message.as_deref(), Some("Exported new chart"));
    }

    #[test]
    fn a_failed_companion_of_the_current_export_reports_failure() {
        let mut session = Session::default();
        session.files.start_export(
            Ticket(2),
            Exporting {
                path: PathBuf::from("new.chart"),
                message: "Exported new chart".to_owned(),
            },
            vec![PathBuf::from("cover.png")],
        );
        session.answer(Answer::ExportFailed {
            ticket: Ticket(2),
            path: PathBuf::from("cover.png"),
            why: "disk full".to_owned(),
        });
        assert!(
            session
                .message()
                .is_some_and(|why| why.contains("disk full"))
        );
    }
}
