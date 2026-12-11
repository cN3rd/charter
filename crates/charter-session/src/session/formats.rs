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
        let (Some(song), Some(plugin)) = (
            self.song(),
            self.song()
                .and_then(|song| exchange::song_plugin(self.plugins(), song)),
        ) else {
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
            .filter(|_| self.opened().is_some())
        else {
            return;
        };
        let (path, formats) = exchange::exports_for(plugin, path);
        self.start_format(Pending::Export { path }, formats);
    }

    /// Expose the choice when ambiguous, otherwise continue immediately.
    fn start_format(&mut self, file: Pending, formats: Vec<Choice>) {
        match formats.as_slice() {
            [] => {
                if let Pending::Import { path, .. } = file {
                    self.failure = Some(format!(
                        "{} did not import: no game reads that kind of file",
                        path.display()
                    ));
                }
            }
            [only] => self.finish_format(only.clone(), file),
            _ => {
                self.files.choosing = Some(Choosing { file, formats });
            }
        }
    }

    /// Complete a pending import or export using the user's chosen format.
    pub(crate) fn choose_format(&mut self, index: FormatId) {
        if let Some(choosing) = self.files.choosing.take()
            && let Some(choice) = choosing.formats.get(index.0)
        {
            self.finish_format(choice.clone(), choosing.file);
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
                        self.failure = Some(format!("{} did not import: {why}", path.display()));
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
                let Some(song) = self.song() else { return };
                let audio = self.opened().and_then(|open| open.editing.audio_file());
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
                        self.files.exporting = Some(Exporting {
                            message: plan.message,
                            path: plan.path.clone(),
                        });
                        self.export_ticket = Some(ticket);
                        self.failure = Some(format!("Exporting {name}…"));
                        self.request(Request::WriteExport {
                            ticket,
                            path: plan.path,
                            bytes: plan.bytes,
                            beside: plan.beside,
                            resources: plan.resources,
                        });
                    }
                    Err(why) => self.failure = Some(format!("The song did not export: {why}")),
                }
            }
        }
    }

    /// Announce completion only after the matching export is written.
    pub(crate) fn export_written(&mut self, ticket: Ticket, path: &Path) {
        if self.export_ticket != Some(ticket) {
            return;
        }
        if let Some(written) = self.files.exporting.take_if(|pending| pending.path == path) {
            self.export_ticket = None;
            self.failure = Some(written.message);
        }
    }

    /// Report a failed export and forget the pending success message.
    pub(crate) fn export_failed(&mut self, ticket: Ticket, path: &Path, why: &str) {
        if self.export_ticket != Some(ticket) {
            return;
        }
        self.export_ticket = None;
        self.files.exporting = None;
        self.failure = Some(format!("{} was not written: {why}", path.display()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Answer;
    use std::path::PathBuf;

    #[test]
    fn stale_export_failure_does_not_consume_a_newer_success() {
        let mut session = Session::default();
        session.files.exporting = Some(Exporting {
            path: PathBuf::from("new.chart"),
            message: "Exported new chart".to_owned(),
        });
        session.export_ticket = Some(Ticket(2));
        session.answer(Answer::ExportFailed {
            ticket: Ticket(1),
            path: PathBuf::from("old.chart"),
            why: "disk full".to_owned(),
        });
        session.answer(Answer::ExportWritten {
            ticket: Ticket(2),
            path: PathBuf::from("new.chart"),
        });
        assert_eq!(session.failure.as_deref(), Some("Exported new chart"));
    }
}
