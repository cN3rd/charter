//! Host file answers and recovery offers.

use super::Session;
use super::edit::refused;
use crate::{
    Discard, EmbeddedArtwork, Offer, Request, Restoring, Saved, TagTarget, UNKNOWN_ARTIST, UNTITLED,
};
use charter_editor::Song;
use charter_editor::file_flow::{self, Next, SaveDecision};
use std::path::Path;

impl Session {
    /// Begin closing the editor without bypassing unsaved work.
    pub(super) fn close_requested(&mut self) {
        let modified = self.modified();
        self.files.request_close(modified);
    }

    /// Send a staged save to the host at the next drain.
    pub(super) fn flush_save(&mut self) {
        let Some(saving) = self.opened_mut().and_then(|open| open.save.take_staged()) else {
            return;
        };
        let Some(song) = self.song() else { return };
        let bytes = match song.document().to_json() {
            Ok(bytes) => bytes,
            Err(error) => {
                self.message = Some(format!("Could not save: {error}"));
                return;
            }
        };
        let path = self.opened().and_then(|open| open.editing.path.as_deref());
        let request = match path {
            Some(path) if file_flow::writes_in_place(Some(path), saving) => Request::Write {
                path: path.to_path_buf(),
                bytes,
            },
            _ => Request::SaveAs {
                name: charter_editor::editing::file_name(path, song),
                bytes,
            },
        };
        self.request(request);
        if let Some(open) = self.opened_mut() {
            open.save.dispatched();
        }
    }

    /// Create the submitted song, retaining the draft when its plugin rejects it.
    pub(crate) fn create_song(&mut self, ruleset: &str, song: &charter_plugin::NewSong) {
        let Some(plugin) = self
            .plugins()
            .iter()
            .copied()
            .find(|plugin| plugin.id() == ruleset)
        else {
            self.message = Some("Could not start the song: its game is unavailable".to_owned());
            return;
        };
        match plugin.new_song(song) {
            Ok(document) => self.after_asking(Discard::Open {
                path: None,
                song: Box::new(Song::new(document, self.plugins())),
                restored: false,
                audio: self.files.draft_audio().cloned(),
                artwork: None,
                note: None,
            }),
            Err(error) => self.message = Some(format!("Could not start the song: {error}")),
        }
    }

    /// Record tags for the currently chosen audio, ignoring stale host replies.
    pub(crate) fn tags_read(&mut self, file: &Path, title: Option<String>, artist: Option<String>) {
        if title.is_none() && artist.is_none() {
            return;
        }
        if self.files.new_song() {
            self.files.read_draft_tags(
                file,
                Offer {
                    target: TagTarget::Draft,
                    title,
                    artist,
                },
            );
            return;
        }
        let Some(open) = self.opened() else { return };
        if open.editing.audio_file.as_deref() != Some(file) {
            return;
        }
        let metadata = &open.editing.song.document().metadata;
        let differs = title
            .as_deref()
            .is_some_and(|named| named != metadata.title)
            || artist.as_deref().is_some_and(|by| by != metadata.artist);
        if !differs {
            return;
        }
        if metadata.title == UNTITLED && metadata.artist == UNKNOWN_ARTIST {
            self.apply_song_tags(title.as_deref(), artist.as_deref());
        } else {
            self.files.offer_tags(Offer {
                target: TagTarget::Song,
                title,
                artist,
            });
        }
    }

    /// Resolve draft-tag differences using facts supplied by the view.
    pub(crate) fn review_draft_tags(&mut self, blank: bool, differs: bool) {
        self.files.compare_draft_tags(blank, differs);
    }

    /// Accept the tags previously offered for the song or editable draft.
    pub(crate) fn accept_tags(&mut self) {
        if let Some(tags) = self.files.accept_offer() {
            self.apply_song_tags(tags.title.as_deref(), tags.artist.as_deref());
        }
    }

    /// Apply selected tags to the open song.
    fn apply_song_tags(&mut self, title: Option<&str>, artist: Option<&str>) {
        let Some(song) = self.song_mut() else { return };
        let metadata = &song.document().metadata;
        let title = title.unwrap_or(&metadata.title).to_owned();
        let artist = artist.unwrap_or(&metadata.artist).to_owned();
        self.message = song.set_song_facts(&title, &artist).err().map(refused);
    }

    /// Record an audio file chosen or dropped for the draft or open song.
    pub(crate) fn use_audio(&mut self, file: &Path) {
        if self.files.new_song() || self.opened().is_none() {
            self.files.select_draft_audio(file.to_path_buf());
            self.request(Request::ReadTags {
                file: file.to_path_buf(),
            });
            return;
        }
        let Some(song) = self.song_mut() else { return };
        let name = file.file_name().map(|name| name.to_string_lossy());
        let audio = match charter_document::ResourcePath::new(name.as_deref().unwrap_or_default()) {
            Ok(audio) => audio,
            Err(error) => {
                self.message = Some(format!(
                    "{} cannot be a song's audio: {error}",
                    file.display()
                ));
                return;
            }
        };
        self.message = song.set_audio(audio).err().map(refused);
        if self.message.is_none() {
            if let Some(open) = self.opened_mut() {
                open.editing.audio_file = Some(file.to_path_buf());
            }
            self.request(Request::ReadTags {
                file: file.to_path_buf(),
            });
        }
    }

    /// Continue an operation after the user's decision about unsaved work.
    pub(crate) fn answer_save_changes(&mut self, choice: SaveDecision) {
        match self.files.answer_save_changes(choice) {
            Next::Save => {
                if let Some(open) = self.open.as_mut() {
                    open.save.stage(file_flow::SaveLocation::InPlace);
                }
            }
            Next::Continue(discard) => self.carry_on(discard),
            Next::None => {}
        }
    }

    /// Whether the open song has changes to save, including unsaved artwork.
    #[must_use]
    pub fn modified(&self) -> bool {
        self.song().is_some_and(Song::is_modified)
            || self
                .opened()
                .and_then(|open| open.editing.artwork.current.as_ref())
                .and_then(charter_editor::artwork::Artwork::unsaved)
                .is_some()
    }

    /// Open a built-in example after checking the current song for changes.
    pub(crate) fn open_demo(&mut self) {
        let Some(document) = self.plugins().iter().find_map(|plugin| plugin.demo_song()) else {
            self.message = Some("No game offers a demo song".to_owned());
            return;
        };
        self.after_asking(Discard::Open {
            path: None,
            song: Box::new(Song::new(document, self.plugins())),
            restored: false,
            audio: None,
            artwork: None,
            note: None,
        });
    }

    /// Open bytes supplied by the host, without doing any file I/O.
    pub(crate) fn open_bytes(&mut self, path: &Path, bytes: &[u8]) {
        match Song::open(bytes, self.plugins()) {
            Ok(song) => self.after_asking(Discard::Open {
                path: Some(path.to_path_buf()),
                song: Box::new(song),
                restored: false,
                audio: None,
                artwork: None,
                note: None,
            }),
            Err(error) => self.message = Some(format!("{} did not open: {error}", path.display())),
        }
    }

    /// Hold replacement work until the user saves or discards dirty work.
    pub(crate) fn after_asking(&mut self, discard: Discard) {
        let modified = self.modified();
        if let Some(discard) = self.files.before_replace(modified, discard) {
            self.carry_on(discard);
        }
    }

    /// Complete a previously held close or song replacement.
    pub(crate) fn carry_on(&mut self, discard: Discard) {
        match discard {
            Discard::Close => {
                self.drop_autosave();
                self.files.close_now();
            }
            Discard::Open {
                path,
                mut song,
                restored,
                audio,
                artwork,
                note,
            } => {
                if !restored && self.opened().is_some() {
                    self.drop_autosave();
                }
                song.set_snap(self.settings().snap);
                self.files.dismiss_offer();
                self.files.cancel_draft();
                if let Some(path) = &path {
                    file_flow::remember(&mut self.settings.recent, path);
                }
                let mut next = charter_editor::OpenSong::new(*song, path, audio);
                if restored {
                    let revision = next.song.revision();
                    next.edits.wrote(revision);
                } else {
                    next.artwork.on_disk = next.artwork_file();
                }
                self.install(next);
                self.message = note;
                if self.playback.stop() {
                    self.request(Request::Pause);
                }
                if restored && let Some(bytes) = artwork {
                    self.restore_artwork(bytes);
                }
                if let Some(EmbeddedArtwork {
                    file,
                    extension,
                    picture,
                }) = self.artwork.embedded.take()
                    && self
                        .opened()
                        .and_then(|open| open.editing.audio_file.as_ref())
                        == Some(&file)
                {
                    self.artwork_embedded(&file, &extension, picture);
                }
            }
        }
    }

    /// Forget autosave deadlines and ask the host to remove the kept autosave.
    pub(crate) fn drop_autosave(&mut self) {
        if let Some(open) = self.opened_mut() {
            open.editing.edits.forget();
        }
        self.request(Request::DropAutosave);
    }

    /// Restore or discard the autosaved song offered at startup.
    pub(crate) fn answer_restore(&mut self, restore: bool) {
        let Some(Restoring {
            path,
            audio,
            mut song,
            artwork,
        }) = self.files.take_restore()
        else {
            return;
        };
        if restore {
            song.mark_unsaved();
            self.after_asking(Discard::Open {
                path,
                song,
                restored: true,
                audio,
                artwork,
                note: None,
            });
        } else {
            self.drop_autosave();
        }
    }

    /// Record a save result and preserve any operation waiting on it.
    pub(super) fn saved(&mut self, saved: &Saved) {
        if !self.opened_mut().is_some_and(|open| open.save.answered()) {
            return;
        }
        match saved {
            Saved::To(path) => {
                file_flow::remember(&mut self.settings.recent, path);
                if let Some(open) = self.open.as_mut() {
                    open.editing.saved(path.clone());
                }
                self.message = None;
                if let Some(discard) = self.files.saved(true) {
                    self.carry_on(discard);
                }
            }
            Saved::Cancelled => {
                self.files.saved(false);
            }
            Saved::Failed(why) => {
                self.files.saved(false);
                self.message = Some(format!("Could not save: {why}"));
            }
        }
    }

    /// Record a file that could not be opened, forgetting it only if it is gone.
    pub(super) fn refuse(&mut self, path: &Path, why: &str, not_found: bool) {
        self.message = Some(format!("{} did not open: {why}", path.display()));
        if not_found {
            file_flow::forget(&mut self.settings.recent, path);
        }
    }

    /// Offer the host's already parsed autosave to the user.
    pub(super) fn recover(&mut self, kept: charter_editor::recovery::Kept) {
        self.files.offer_restore(Restoring {
            path: kept.path,
            audio: kept.audio,
            song: Box::new(kept.song),
            artwork: kept.artwork,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Answer, Leaving, Saved};
    use charter_editor::{OpenSong, Song};
    use charter_stepmania::demo;
    use std::path::PathBuf;

    #[test]
    fn an_earlier_manual_save_cannot_discard_a_later_close_question() {
        for result in [
            Saved::Cancelled,
            Saved::Failed("write failed".into()),
            Saved::To(PathBuf::from("saved.json")),
        ] {
            let mut session = Session::new(crate::test_support::PLUGINS);
            session.answer(Answer::OpenedDemo);
            session.song_mut().unwrap().mark_unsaved();
            session.update(crate::Action::SaveAs);
            assert!(matches!(
                session.take_requests().as_slice(),
                [Request::SaveAs { .. }]
            ));
            session.update(crate::Action::CloseRequested);
            session.answer(Answer::Saved(result));
            assert!(session.files.pending().is_asking());
            session.update(crate::Action::AnswerSaveChanges(SaveDecision::DontSave));
            assert_eq!(session.files.leaving(), Leaving::Now);
        }
    }

    #[test]
    fn close_requested_prompts_for_dirty_song_and_closes_after_discard() {
        let mut session = Session::default();
        session.update(crate::Action::CloseRequested);
        assert_eq!(session.files.leaving(), Leaving::Going);

        session = Session::default();
        session.install(OpenSong::new(Song::new(demo::song(), &[]), None, None));
        session.song_mut().unwrap().mark_unsaved();
        session.update(crate::Action::CloseRequested);
        assert_eq!(session.files.leaving(), Leaving::Staying);
        assert!(session.files.pending().is_asking());
        session.update(crate::Action::AnswerSaveChanges(SaveDecision::DontSave));
        assert_eq!(session.files.leaving(), Leaving::Now);
        session.update(crate::Action::CloseSent);
        assert_eq!(session.files.leaving(), Leaving::Going);
    }

    #[test]
    fn refused_missing_file_is_removed_from_recent_files() {
        let mut session = Session::default();
        let path = PathBuf::from("missing.json");
        session.settings.recent = vec![path.clone(), PathBuf::from("still-here.json")];
        assert!(
            session
                .answer(Answer::Refused {
                    path,
                    why: "gone".into(),
                    not_found: true,
                })
                .is_none()
        );
        assert_eq!(session.message(), Some("missing.json did not open: gone"));
        assert_eq!(
            session.settings().recent,
            [PathBuf::from("still-here.json")]
        );
    }

    #[test]
    fn a_song_from_a_file_wants_the_audio_beside_it() {
        let session = crate::test_support::opened(
            Path::new("/songs/four.json"),
            crate::test_support::four_taps(),
        );
        assert_eq!(
            session.opened().unwrap().editing.audio_file(),
            Some(PathBuf::from("/songs/a.ogg"))
        );
    }

    #[test]
    fn saving_a_song_into_another_folder_plans_its_audio_copy() {
        let mut session = crate::test_support::opened(
            Path::new("/songs/four.json"),
            crate::test_support::four_taps(),
        );
        let path = PathBuf::from("/elsewhere/four.json");
        assert_eq!(
            session.opened().unwrap().editing.audio_copy_for(&path),
            Some((
                PathBuf::from("/songs/a.ogg"),
                PathBuf::from("/elsewhere/a.ogg"),
            ))
        );
        session.answer(Answer::Saved(Saved::To(path)));
        assert_eq!(session.take_requests(), []);
    }

    #[test]
    fn saving_a_song_in_its_own_folder_copies_nothing() {
        let mut session = crate::test_support::opened(
            Path::new("/songs/four.json"),
            crate::test_support::four_taps(),
        );
        let path = PathBuf::from("/songs/renamed.json");
        assert_eq!(
            session.opened().unwrap().editing.audio_copy_for(&path),
            None
        );
        session.answer(Answer::Saved(Saved::To(path)));
        assert_eq!(session.take_requests(), []);
    }

    #[test]
    fn panel_layer_edits_each_undo_as_one_step() {
        use crate::Action;
        use charter_document::{LayerColour, LayerView};
        use charter_editor::{LayerIndex, LayerNotes};

        let edits = [
            Action::RenameLayer(LayerIndex::new(0), "Kick".into()),
            Action::RecolourLayer(LayerIndex::new(0), LayerColour::Pink),
            Action::SetLayerView(LayerIndex::new(0), LayerView::Ghosted),
            Action::SetLayerLocked(LayerIndex::new(0), true),
            Action::SoloLayer(LayerIndex::new(0)),
            Action::MoveLayer {
                from: LayerIndex::new(0),
                to: LayerIndex::new(1),
            },
            Action::MergeLayer(LayerIndex::new(0)),
            Action::DeleteLayer(LayerIndex::new(0), LayerNotes::Delete),
        ];
        for action in edits {
            let mut session = Session::new(crate::test_support::PLUGINS);
            session.answer(Answer::OpenedDemo);
            session.update(Action::AddLayer);
            let before = session.song().unwrap().document().to_json().unwrap();
            session.update(action.clone());
            assert!(
                session.message().is_none(),
                "{action:?}: {:?}",
                session.message()
            );
            session.update(Action::Undo);
            assert_eq!(
                session.song().unwrap().document().to_json().unwrap(),
                before,
                "{action:?}"
            );
        }
    }

    #[test]
    fn stale_onsets_do_not_follow_a_new_audio_file() {
        let mut session = crate::test_support::opened(
            Path::new("/songs/four.json"),
            crate::test_support::four_taps(),
        );
        let onsets: std::sync::Arc<[charter_audio::Onset]> = std::sync::Arc::from([]);
        session.update(crate::Action::CheckAudio);
        session.answer(Answer::Audio {
            ticket: session.audio_ticket().unwrap(),
            result: crate::AudioJob::OnsetsReady {
                file: PathBuf::from("/songs/a.ogg"),
                onsets,
            },
        });
        let file = session.opened().unwrap().editing.audio_file();
        assert_eq!(
            session
                .analysis
                .onsets(file.as_deref())
                .map(<[charter_audio::Onset]>::len),
            Some(0)
        );
        session.answer(Answer::UsedAudio {
            file: PathBuf::from("/music/other.ogg"),
        });
        let new_file = session.opened().unwrap().editing.audio_file();
        assert!(session.analysis.onsets(new_file.as_deref()).is_none());
        assert_eq!(new_file, Some(PathBuf::from("/music/other.ogg")));
    }

    #[test]
    fn opening_the_demo_replaces_only_after_discarding_unsaved_changes() {
        let mut session = Session::new(crate::test_support::PLUGINS);
        assert!(session.answer(Answer::OpenedDemo).is_none());
        let first = session.generation();
        session.song_mut().unwrap().mark_unsaved();
        assert!(session.update(crate::Action::OpenDemo).is_none());
        assert_eq!(session.generation(), first);
        assert!(session.files.pending().is_asking());
        assert!(
            session
                .update(crate::Action::AnswerSaveChanges(SaveDecision::DontSave))
                .is_none()
        );
        assert_eq!(session.generation(), first + 1);
        assert!(!session.song().unwrap().is_modified());
    }

    #[test]
    fn rejecting_recovery_through_an_action_drops_the_autosave() {
        let mut session = Session::new(crate::test_support::PLUGINS);
        session.files.offer_restore(Restoring {
            path: None,
            audio: None,
            song: Box::new(Song::new(demo::song(), session.plugins())),
            artwork: None,
        });
        assert!(
            session
                .update(crate::Action::AnswerRestore(false))
                .is_none()
        );
        assert!(session.files.restoring().is_none());
        assert!(session.opened().is_none());
        assert!(matches!(
            session.take_requests().as_slice(),
            [Request::DropAutosave]
        ));
    }

    #[test]
    fn chosen_format_imports_headlessly_and_waits_for_unsaved_changes() {
        let mut session = Session::new(crate::test_support::FORMAT_PLUGINS);
        session.answer(Answer::OpenedDemo);
        session.song_mut().unwrap().mark_unsaved();
        assert!(
            session
                .answer(Answer::ImportedSong {
                    path: PathBuf::from("/songs/choice.fmt"),
                    bytes: b"track".to_vec(),
                    companions: std::collections::BTreeMap::new(),
                })
                .is_none()
        );
        assert_eq!(session.files.choosing().unwrap().formats.len(), 2);
        assert!(
            session
                .update(crate::Action::ChooseFormat(crate::FormatId(1)))
                .is_none()
        );
        assert!(session.files.pending().is_asking());
        session.answer_save_changes(SaveDecision::DontSave);
        assert_eq!(
            session.message(),
            Some("Imported format 1 as a sm song, leaving out format 1 extra.")
        );
        assert_eq!(session.opened().unwrap().editing.path, None);
        assert_eq!(
            session.opened().unwrap().editing.audio_file,
            Some(PathBuf::from("/songs/demo.ogg"))
        );
    }

    #[test]
    fn exported_file_is_reported_only_after_the_host_confirms_it() {
        let mut session = Session::new(crate::test_support::FORMAT_PLUGINS);
        session.answer(Answer::OpenedDemo);
        assert!(
            session
                .answer(Answer::ExportedSong {
                    path: PathBuf::from("/out/choice.fmt")
                })
                .is_none()
        );
        assert!(
            session
                .update(crate::Action::ChooseFormat(crate::FormatId(1)))
                .is_none()
        );
        assert!(
            matches!(session.take_requests().last(), Some(Request::WriteExport { path, bytes, .. }) if path == Path::new("/out/choice.fmt") && bytes == &[1])
        );
        let ticket = session.export_ticket().unwrap();
        session.answer(Answer::ExportWritten {
            ticket,
            path: PathBuf::from("/out/unrelated.fmt"),
        });
        assert_eq!(session.message(), Some("Exporting format 1\u{2026}"));
        session.answer(Answer::ExportWritten {
            ticket,
            path: PathBuf::from("/out/choice.fmt"),
        });
        assert_eq!(
            session.message(),
            Some("Exported format 1 to /out/choice.fmt.")
        );
    }

    #[test]
    fn new_song_prompt_keeps_audio_identity_until_the_form_is_submitted() {
        let mut session = Session::new(crate::test_support::PLUGINS);
        assert!(session.update(crate::Action::NewSong).is_none());
        assert!(matches!(
            session.files.prompt(),
            Some(crate::Prompt::NewSong)
        ));
        let audio = PathBuf::from("/music/choice.ogg");
        assert!(
            session
                .answer(Answer::UsedAudio {
                    file: audio.clone()
                })
                .is_none()
        );
        assert_eq!(session.files.draft_audio(), Some(&audio));
    }

    #[test]
    fn stale_audio_tags_do_not_rename_a_replaced_audio_file() {
        let mut session = Session::new(crate::test_support::PLUGINS);
        session.answer(Answer::OpenedDemo);
        session.answer(Answer::UsedAudio {
            file: PathBuf::from("/music/one.ogg"),
        });
        session.answer(Answer::UsedAudio {
            file: PathBuf::from("/music/two.ogg"),
        });
        assert!(
            session
                .answer(Answer::TagsRead {
                    file: PathBuf::from("/music/one.ogg"),
                    title: Some("stale".into()),
                    artist: None,
                })
                .is_none()
        );
        assert_eq!(
            session
                .files
                .offer()
                .and_then(|offer| offer.title.as_deref()),
            None
        );
        assert_ne!(session.song().unwrap().document().metadata.title, "stale");
    }

    #[test]
    fn pending_save_serializes_the_latest_song_without_the_view() {
        let mut session = Session::new(crate::test_support::PLUGINS);
        session.answer(Answer::OpenedDemo);
        session.update(crate::Action::SaveAs);
        session.update(crate::Action::RenameLayer(
            charter_editor::LayerIndex::new(0),
            "After Save".into(),
        ));
        let requests = session.take_requests();
        let [Request::SaveAs { name, bytes }] = requests.as_slice() else {
            panic!("a song without a path asks where to save");
        };
        assert_eq!(name, "Demo.json");
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(bytes).unwrap()["charts"][0]["layers"][0]["name"],
            "After Save"
        );
        assert!(session.take_requests().is_empty());
    }

    #[test]
    fn draining_coalesces_saves_and_preserves_earlier_host_work() {
        let mut session = crate::test_support::opened(
            Path::new("/songs/four.json"),
            crate::test_support::four_taps(),
        );
        session.update(crate::Action::Open);
        session.update(crate::Action::SaveAs);
        session.update(crate::Action::Save);
        let requests = session.take_requests();
        assert!(matches!(
            requests.as_slice(),
            [Request::Open, Request::Write { path, .. }]
                if path == Path::new("/songs/four.json")
        ));
        assert!(session.take_requests().is_empty());
    }

    #[test]
    fn draining_a_save_changes_decision_waits_for_a_successful_save() {
        let mut session = crate::test_support::opened(
            Path::new("/songs/four.json"),
            crate::test_support::four_taps(),
        );
        session.song_mut().unwrap().mark_unsaved();
        session.update(crate::Action::CloseRequested);
        session.update(crate::Action::AnswerSaveChanges(SaveDecision::Save));
        assert!(matches!(
            session.take_requests().as_slice(),
            [Request::Write { .. }]
        ));
        assert_eq!(session.files.leaving(), Leaving::Staying);
        session.answer(Answer::Saved(Saved::Cancelled));
        assert_eq!(session.files.leaving(), Leaving::Staying);
        assert!(session.take_requests().is_empty());
    }

    #[test]
    fn refused_existing_file_keeps_recent_entry() {
        let mut session = Session::default();
        let path = PathBuf::from("bad.json");
        session.settings.recent.push(path.clone());
        assert!(
            session
                .answer(Answer::Refused {
                    path: path.clone(),
                    why: "invalid document".into(),
                    not_found: false,
                })
                .is_none()
        );
        assert_eq!(
            session.message(),
            Some("bad.json did not open: invalid document")
        );
        assert_eq!(session.settings().recent, [path]);
    }

    #[test]
    fn chosen_snapshot_folder_enables_snapshots_there() {
        let mut session = Session::default();
        let folder = PathBuf::from("snapshots");
        assert!(
            session
                .answer(Answer::UsedSnapshotFolder {
                    folder: folder.clone(),
                })
                .is_none()
        );
        assert_eq!(session.settings().snapshot_folder.as_ref(), Some(&folder));
        assert!(session.settings().snapshots_in_folder);
    }

    #[test]
    fn successful_save_updates_file_identity_and_recent_paths() {
        let mut session = Session::default();
        session.install(OpenSong::new(Song::new(demo::song(), &[]), None, None));
        session.update(crate::Action::SaveAs);
        assert!(matches!(
            session.take_requests().as_slice(),
            [Request::SaveAs { .. }]
        ));
        let path = PathBuf::from("saved.json");
        assert!(
            session
                .answer(Answer::Saved(Saved::To(path.clone())))
                .is_none()
        );
        assert_eq!(session.opened().unwrap().editing.path.as_ref(), Some(&path));
        assert_eq!(session.settings().recent, [path]);
        assert_eq!(session.message(), None);
    }

    #[test]
    fn a_save_answer_after_song_replacement_cannot_rename_the_new_song() {
        let mut session = Session::default();
        session.install(OpenSong::new(Song::new(demo::song(), &[]), None, None));
        session.update(crate::Action::SaveAs);
        assert!(matches!(
            session.take_requests().as_slice(),
            [Request::SaveAs { .. }]
        ));
        session.install(OpenSong::new(Song::new(demo::song(), &[]), None, None));
        session.answer(Answer::Saved(Saved::To(PathBuf::from("old.json"))));
        assert!(session.opened().unwrap().editing.path.is_none());
        assert!(session.settings().recent.is_empty());
    }

    #[test]
    fn ffmpeg_choice_and_failed_install_update_settings_and_message() {
        let mut session = Session::default();
        let path = PathBuf::from("tools/ffmpeg");
        assert!(
            session
                .answer(Answer::UsedFfmpegPath { path: path.clone() })
                .is_none()
        );
        assert_eq!(session.settings().ffmpeg_path, path.to_string_lossy());
        session.update(crate::Action::InstallFfmpeg);
        assert!(
            session
                .answer(Answer::Ffmpeg {
                    ticket: session.ffmpeg_ticket().unwrap(),
                    result: crate::InstallJob::Failed {
                        why: "offline".into(),
                    },
                })
                .is_some()
        );
        assert_eq!(session.message(), Some("ffmpeg did not install: offline"));
    }

    #[test]
    fn tracker_binary_choice_probe_and_install_update_settings_and_outcomes() {
        let mut session = Session::default();
        session.update(crate::Action::ChooseTracker(crate::Tracker::BeatThis));
        assert_eq!(
            session.take_requests(),
            [Request::ChooseTracker {
                tracker: crate::Tracker::BeatThis,
            }]
        );
        let path = PathBuf::from("tools/beatthis-cli");
        assert!(
            session
                .answer(Answer::UsedTrackerPath {
                    tracker: crate::Tracker::BeatThis,
                    path: path.clone(),
                })
                .is_none()
        );
        assert_eq!(
            session.settings().tracker_path(crate::Tracker::BeatThis),
            path.to_string_lossy()
        );
        let outcome = session.answer(Answer::TrackerFound {
            tracker: crate::Tracker::Mapperatorinator,
            binary: Some(PathBuf::from("tools/timingator-cli")),
        });
        assert!(matches!(
            outcome,
            Some(crate::Outcome::TrackerFound {
                tracker: crate::Tracker::Mapperatorinator,
                binary: Some(found),
            }) if found == Path::new("tools/timingator-cli")
        ));

        session.update(crate::Action::InstallTracker(crate::Tracker::BeatThis));
        let ticket = session
            .tracker_install_ticket(crate::Tracker::BeatThis)
            .unwrap();
        assert_eq!(
            session.take_requests(),
            [Request::InstallTracker {
                ticket,
                tracker: crate::Tracker::BeatThis,
            }]
        );
        assert!(matches!(
            session.answer(Answer::TrackerInstall {
                ticket,
                tracker: crate::Tracker::BeatThis,
                result: crate::InstallJob::Progress(0.5),
            }),
            Some(crate::Outcome::TrackerInstallProgress {
                tracker: crate::Tracker::BeatThis,
                share,
            }) if (share - 0.5).abs() < f32::EPSILON
        ));
        assert!(matches!(
            session.answer(Answer::TrackerInstall {
                ticket,
                tracker: crate::Tracker::BeatThis,
                result: crate::InstallJob::Installed {
                    path: PathBuf::from("/data/beatthis-cli/beatthis-cli"),
                },
            }),
            Some(crate::Outcome::TrackerInstalled(crate::Tracker::BeatThis))
        ));
        assert_eq!(
            session.settings().beatthis_path,
            "/data/beatthis-cli/beatthis-cli"
        );
        assert_eq!(
            session.tracker_install_ticket(crate::Tracker::BeatThis),
            None
        );
    }

    #[test]
    fn chosen_artwork_is_owned_by_the_session_and_survives_undo() {
        let mut session = Session::new(crate::test_support::PLUGINS);
        session.install(OpenSong::new(
            Song::new(demo::song(), session.plugins()),
            None,
            None,
        ));
        let first = (
            b"first".to_vec(),
            crate::Preview {
                size: [1, 1],
                rgba: vec![255, 0, 0, 255],
            },
        );
        assert!(
            session
                .answer(Answer::UsedArtwork {
                    file: PathBuf::from("cover.png"),
                    picture: Some(first),
                })
                .is_none()
        );
        assert_eq!(session.message(), None);
        assert_eq!(
            session
                .artwork_write_for(Path::new("song.json"))
                .map(|(_, bytes)| bytes),
            Some(b"first".to_vec()),
        );
        session.update(crate::Action::AddLayer);
        let second = (
            b"second".to_vec(),
            crate::Preview {
                size: [1, 1],
                rgba: vec![0, 0, 255, 255],
            },
        );
        session.answer(Answer::UsedArtwork {
            file: PathBuf::from("cover.png"),
            picture: Some(second),
        });
        session.update(crate::Action::Undo);
        session.follow_artwork();
        assert_eq!(
            session
                .artwork_write_for(Path::new("song.json"))
                .map(|(_, bytes)| bytes),
            Some(b"first".to_vec()),
        );
        assert_eq!(
            session.artwork_preview().unwrap().rgba,
            vec![255, 0, 0, 255]
        );
    }
}
