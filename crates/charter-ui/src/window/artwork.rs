//! Renderer-independent artwork decisions live in the session.

use super::{Path, PathBuf, Session, Window};

impl Window {
    /// Artwork bytes to write beside the song.
    #[must_use]
    pub fn artwork_write_for(&self, session: &Session, path: &Path) -> Option<(PathBuf, Vec<u8>)> {
        session.artwork_write_for(path)
    }
}

#[cfg(test)]
mod tests {
    use crate::window::test_support::*;

    #[test]
    fn chosen_artwork_previews_and_is_written_beside_the_song_on_save() {
        let mut harness = four_taps_at("/songs/Four/four.json");
        harness.get_by_label("Choose the song's artwork").click();
        harness.run();
        assert_eq!(request(&mut harness), Request::ChooseArtwork);
        harness.state_mut().answer(Answer::UsedArtwork {
            file: (Path::new("/pictures/art.png")).to_path_buf(),
            picture: Some(picture(b"png")),
        });
        harness.run();
        assert_eq!(artwork_name(&harness).as_deref(), Some("art.png"));
        assert!(
            harness
                .query_by_label("Not a picture beside the song")
                .is_none()
        );
        let saving = Path::new("/songs/Four/four.json");
        assert_eq!(
            harness.state().artwork_write_for(saving),
            Some((PathBuf::from("/songs/Four/art.png"), b"png".to_vec()))
        );
        harness.state_mut().apply(Action::Save);
        assert!(matches!(request(&mut harness), Request::Write { .. }));
        harness
            .state_mut()
            .answer(Answer::Saved(Saved::To(saving.to_path_buf())));
        assert_eq!(harness.state().artwork_write_for(saving), None);
    }
    #[test]
    fn artwork_named_before_the_first_save_is_read_once_the_song_is_saved() {
        let mut harness = created();
        retype(&mut harness, "Artwork", "art.png");
        assert!(
            harness
                .query_by_label("Shown once the song is saved")
                .is_some()
        );
        harness.state_mut().apply(Action::Save);
        assert!(matches!(request(&mut harness), Request::SaveAs { .. }));
        harness
            .state_mut()
            .answer(Answer::Saved(Saved::To(PathBuf::from(
                "/songs/New/New.json",
            ))));
        harness.run();
        let requests = harness.state_mut().take_requests();
        let file = PathBuf::from("/songs/New/art.png");
        assert!(
            requests.contains(&Request::ReadArtwork { file }),
            "{requests:?}"
        );
    }
    #[test]
    fn a_file_that_is_not_a_picture_is_refused_as_artwork() {
        let mut harness = four_taps_at("/songs/four.json");
        harness.state_mut().answer(Answer::UsedArtwork {
            file: (Path::new("/pictures/notes.txt")).to_path_buf(),
            picture: None,
        });
        harness.run();
        assert_eq!(artwork_name(&harness), None);
        assert!(
            harness
                .query_by_label_contains("is not a PNG or JPEG picture")
                .is_some()
        );
    }
    #[test]
    fn an_audio_file_without_a_cover_is_refused_as_artwork() {
        let mut harness = four_taps_at("/songs/four.json");
        harness.state_mut().answer(Answer::ArtworkRipped {
            file: (Path::new("/music/track.flac")).to_path_buf(),
            cover: None,
        });
        harness.run();
        assert_eq!(artwork_name(&harness), None);
        assert!(
            harness
                .query_by_label_contains("has no cover in its tags")
                .is_some()
        );
    }
    #[test]
    #[expect(
        clippy::non_ascii_literal,
        reason = "the test locates the artwork Reading label with its ellipsis"
    )]
    fn a_song_naming_artwork_asks_for_it_beside_the_song_and_previews_it() {
        let mut harness = four_taps_at("/songs/four.json");
        retype(&mut harness, "Artwork", "art.png");
        let requests = harness.state_mut().take_requests();
        let file = PathBuf::from("/songs/art.png");
        assert!(
            requests.contains(&Request::ReadArtwork { file: file.clone() }),
            "{requests:?}"
        );
        assert!(harness.query_by_label("Reading…").is_some());
        harness.state_mut().answer(Answer::ArtworkRead {
            file,
            picture: None,
        });
        harness.run();
        assert!(
            harness
                .query_by_label("Not a picture beside the song")
                .is_some()
        );
    }
    #[test]
    fn the_song_panel_sets_the_genre_and_artwork_and_clears_them() {
        let mut harness = editable_demo();
        retype(&mut harness, "Genre", "Dance");
        retype(&mut harness, "Artwork", "art/artwork.png");
        assert_eq!(metadata(&harness).genre.as_deref(), Some("Dance"));
        assert_eq!(
            metadata(&harness).artwork.map(|path| path.to_string()),
            Some("art/artwork.png".to_owned())
        );
        retype(&mut harness, "Artwork", "../outside.png");
        assert!(
            harness
                .query_by_label_contains("is not a file beside the song")
                .is_some()
        );
        retype(&mut harness, "Genre", "");
        retype(&mut harness, "Artwork", "");
        assert_eq!(
            (metadata(&harness).genre, metadata(&harness).artwork),
            (None, None)
        );
    }
    #[test]
    fn dragging_a_box_selects_the_notes_whose_heads_it_covers() {
        let mut harness = editable_four_taps();
        let (from, to) = (spot(&harness, 1, 180, 0.0), spot(&harness, 2, 540, 0.0));
        drag(&mut harness, from, to, egui::Modifiers::NONE);
        assert!(harness.query_by_label("2 notes selected").is_some());
        let song = harness.state().song().unwrap();
        let ticks: Vec<_> = song.selection().map(|note| note.tick).collect();
        assert_eq!(ticks, [Tick::new(240), Tick::new(480)]);
    }
    #[test]
    fn a_restore_offered_while_starting_a_song_can_still_be_answered() {
        let (_, bytes) = autosaved_four_taps();
        let mut harness = new_song_dialog();
        harness.state_mut().answer(Answer::Recovered {
            kept: Box::new(charter_editor::recovery::read(&bytes, PLUGINS).unwrap()),
        });
        harness.run();
        harness.get_by_label("Restore").click();
        harness.run();
        assert_eq!(harness.state().title(), "*four.json - charter");
    }
    #[test]
    fn an_autosave_restored_remembers_the_audio_dropped_on_the_song() {
        let mut harness = created();
        drop_file(&mut harness, "/music/track.ogg");
        let recoverable = harness.state_mut().recoverable().unwrap();
        let bytes = recoverable.autosave().unwrap();
        let mut restored = window(Editor::new(GAMES));
        restored.state_mut().answer(Answer::Recovered {
            kept: Box::new(charter_editor::recovery::read(&bytes, GAMES).unwrap()),
        });
        restored.run();
        restored.get_by_label("Restore").click();
        restored.run();
        assert_eq!(
            restored.state().audio_file(),
            Some(PathBuf::from("/music/track.ogg"))
        );
        let path = PathBuf::from("/songs/mine.json");
        assert_eq!(
            restored.state().audio_copy_for(&path),
            Some((
                PathBuf::from("/music/track.ogg"),
                PathBuf::from("/songs/track.ogg"),
            ))
        );
        restored.state_mut().answer(Answer::Saved(Saved::To(path)));
        restored.run();
        let copies: Vec<_> = restored
            .state_mut()
            .take_requests()
            .into_iter()
            .filter(|request| matches!(request, Request::CopyAudio { .. }))
            .collect();
        assert_eq!(copies, []);
    }
    #[test]
    fn an_autosave_restored_brings_the_changes_back_unsaved_for_their_file() {
        let (_, bytes) = autosaved_four_taps();
        let mut harness = window(Editor::new(PLUGINS));
        harness.state_mut().answer(Answer::Recovered {
            kept: Box::new(charter_editor::recovery::read(&bytes, PLUGINS).unwrap()),
        });
        harness.run();
        assert!(restore_prompt(&harness));
        harness.get_by_label("Restore").click();
        harness.run();
        assert_eq!(harness.state().title(), "*four.json - charter");
        assert_eq!(note_at(&harness, 0, 3), Some(tap()));
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
        harness.run();
        let Request::Write { path, .. } = request(&mut harness) else {
            panic!("expected a write");
        };
        assert_eq!(path, Path::new("four.json"));
        harness.state_mut().answer(Answer::Saved(Saved::To(path)));
        harness.run();
        assert_eq!(harness.state().title(), "four.json - charter");
    }
    #[test]
    fn an_autosave_keeps_artwork_not_yet_beside_the_song_and_restores_it() {
        let mut harness = created();
        harness.state_mut().answer(Answer::UsedArtwork {
            file: (Path::new("/pictures/art.png")).to_path_buf(),
            picture: Some(picture(b"png")),
        });
        let recoverable = harness.state_mut().recoverable().unwrap();
        let bytes = recoverable.autosave().unwrap();
        let mut restored = window(Editor::new(GAMES));
        restored.state_mut().answer(Answer::Recovered {
            kept: Box::new(charter_editor::recovery::read(&bytes, GAMES).unwrap()),
        });
        restored.run();
        restored.get_by_label("Restore").click();
        restored.run();
        let restored_requests = restored.state_mut().take_requests();
        assert!(restored_requests.contains(&Request::DecodeArtwork {
            bytes: b"png".to_vec()
        }));
        restored.state_mut().answer(Answer::ArtworkRestored {
            picture: Some(picture(b"png")),
        });
        assert!(
            !restored
                .state()
                .may_replace(Path::new("/songs/New/art.png"))
        );
        let path = Path::new("/songs/New/New.json");
        assert_eq!(
            restored.state().artwork_write_for(path),
            Some((PathBuf::from("/songs/New/art.png"), b"png".to_vec()))
        );
    }
    #[test]
    fn chosen_artwork_survives_being_undone_and_redone() {
        let mut harness = four_taps_at("/songs/Four/four.json");
        harness.state_mut().answer(Answer::UsedArtwork {
            file: (Path::new("/pictures/art.png")).to_path_buf(),
            picture: Some(picture(b"png")),
        });
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        assert_eq!(artwork_name(&harness), None);
        let redo = egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT);
        harness.key_press_modifiers(redo, egui::Key::Z);
        harness.run();
        assert_eq!(artwork_name(&harness).as_deref(), Some("art.png"));
        assert_eq!(
            harness
                .state()
                .artwork_write_for(Path::new("/songs/Four/four.json")),
            Some((PathBuf::from("/songs/Four/art.png"), b"png".to_vec()))
        );
    }
    #[test]
    fn a_picture_undone_stays_set_aside_when_a_new_edit_names_its_file() {
        let mut harness = four_taps_at("/songs/Four/four.json");
        harness.state_mut().answer(Answer::UsedArtwork {
            file: (Path::new("/pictures/art.png")).to_path_buf(),
            picture: Some(picture(b"png")),
        });
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        let song = harness.state().song().unwrap();
        let metadata = charter_core::Metadata {
            artwork: Some(charter_core::ResourcePath::new("art.png").unwrap()),
            ..song.document().document().metadata.clone()
        };
        harness
            .state_mut()
            .apply(Action::SetMetadata(Box::new(metadata)));
        harness.run();
        assert_eq!(
            harness
                .state()
                .artwork_write_for(Path::new("/songs/Four/four.json")),
            None
        );
    }
    #[test]
    fn undoing_a_second_chosen_picture_brings_the_first_back() {
        let mut harness = four_taps_at("/songs/Four/four.json");
        let state = harness.state_mut();
        state.answer(Answer::UsedArtwork {
            file: (Path::new("/pictures/a.png")).to_path_buf(),
            picture: Some(picture(b"a")),
        });
        harness.run();
        let updated_state = harness.state_mut();
        updated_state.answer(Answer::UsedArtwork {
            file: (Path::new("/pictures/b.png")).to_path_buf(),
            picture: Some(picture(b"b")),
        });
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        assert_eq!(artwork_name(&harness).as_deref(), Some("a.png"));
        assert_eq!(
            harness
                .state()
                .artwork_write_for(Path::new("/songs/Four/four.json")),
            Some((PathBuf::from("/songs/Four/a.png"), b"a".to_vec()))
        );
    }
    #[test]
    fn undo_brings_back_each_picture_of_one_name_at_its_own_step() {
        let mut harness = four_taps_at("/songs/Four/four.json");
        for (file, bytes) in [
            ("/p/cover.png", b"A"),
            ("/p/other.png", b"B"),
            ("/p/cover.png", b"C"),
        ] {
            harness.state_mut().answer(Answer::UsedArtwork {
                file: (Path::new(file)).to_path_buf(),
                picture: Some(picture(bytes)),
            });
            harness.run();
        }
        let path = Path::new("/songs/Four/four.json");
        let written = |view: &Harness<'_, Editor>| {
            view.state().artwork_write_for(path).map(|(_, bytes)| bytes)
        };
        let undo = |view: &mut Harness<'_, Editor>| {
            view.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
            view.run();
        };
        undo(&mut harness);
        assert_eq!(written(&harness), Some(b"B".to_vec()));
        undo(&mut harness);
        assert_eq!(written(&harness), Some(b"A".to_vec()));
        let redo = egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT);
        harness.key_press_modifiers(redo, egui::Key::Z);
        harness.key_press_modifiers(redo, egui::Key::Z);
        harness.run();
        assert_eq!(written(&harness), Some(b"C".to_vec()));
    }
    #[test]
    fn a_save_in_the_frame_of_an_undo_writes_the_artwork_the_song_names() {
        let mut harness = four_taps_at("/songs/Four/four.json");
        for (file, bytes) in [("/p/a.png", b"A"), ("/p/b.png", b"B")] {
            harness.state_mut().answer(Answer::UsedArtwork {
                file: (Path::new(file)).to_path_buf(),
                picture: Some(picture(bytes)),
            });
            harness.run();
        }
        harness.state_mut().take_requests();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
        harness.run();
        assert_eq!(artwork_name(&harness).as_deref(), Some("a.png"));
        let path = Path::new("/songs/Four/four.json");
        assert_eq!(
            harness.state().artwork_write_for(path),
            Some((PathBuf::from("/songs/Four/a.png"), b"A".to_vec()))
        );
    }
    #[test]
    fn redo_brings_back_a_same_name_picture_chosen_after_another_edit() {
        let mut harness = four_taps_at("/songs/Four/four.json");
        harness.state_mut().answer(Answer::UsedArtwork {
            file: (Path::new("/p/cover.png")).to_path_buf(),
            picture: Some(picture(b"A")),
        });
        harness.run();
        select_note(&mut harness, 3, 720);
        harness.key_press(egui::Key::Delete);
        harness.run();
        harness.state_mut().answer(Answer::UsedArtwork {
            file: (Path::new("/q/cover.png")).to_path_buf(),
            picture: Some(picture(b"B")),
        });
        harness.run();
        let path = Path::new("/songs/Four/four.json");
        let written = |view: &Harness<'_, Editor>| {
            view.state().artwork_write_for(path).map(|(_, bytes)| bytes)
        };
        for _ in 0..2 {
            harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
            harness.run();
        }
        let redo = egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT);
        harness.key_press_modifiers(redo, egui::Key::Z);
        harness.run();
        assert_eq!(written(&harness), Some(b"A".to_vec()));
        harness.key_press_modifiers(redo, egui::Key::Z);
        harness.run();
        assert_eq!(written(&harness), Some(b"B".to_vec()));
    }
    #[test]
    fn a_picture_chosen_under_the_artwork_s_own_name_still_counts_as_unsaved() {
        let mut song: serde_json::Value = serde_json::from_slice(&four_taps()).unwrap();
        song["metadata"]["artwork"] = serde_json::json!("cover.jpg");
        let mut app = Editor::new(PLUGINS);
        app.answer(Answer::Opened {
            path: (Path::new("/songs/four.json")).to_path_buf(),
            bytes: serde_json::to_vec(&song).unwrap(),
        });
        let mut harness = window(app);
        assert_eq!(harness.state().title(), "four.json - charter");
        harness.state_mut().answer(Answer::UsedArtwork {
            file: (Path::new("/downloads/cover.jpg")).to_path_buf(),
            picture: Some(picture(b"new")),
        });
        harness.run();
        assert_eq!(harness.state().title(), "*four.json - charter");
        let file = Path::new("/songs/cover.jpg");
        assert!(harness.state().may_replace(file));
        assert!(
            !harness
                .state()
                .may_replace(Path::new("/elsewhere/cover.jpg"))
        );
    }
    #[test]
    fn an_autosave_discarded_is_removed() {
        let (_, bytes) = autosaved_four_taps();
        let mut harness = window(Editor::new(PLUGINS));
        harness.state_mut().answer(Answer::Recovered {
            kept: Box::new(charter_editor::recovery::read(&bytes, PLUGINS).unwrap()),
        });
        harness.run();
        harness.get_by_label("Discard").click();
        harness.run();
        assert!(!restore_prompt(&harness));
        assert_eq!(request(&mut harness), Request::DropAutosave);
        assert!(harness.state().session.opened().is_none());
    }
    #[test]
    fn a_new_song_takes_the_cover_its_audio_holds_and_writes_it_into_its_folder() {
        let mut harness = new_song_dialog();
        drop_file(&mut harness, "/music/track.flac");
        let (bytes, image) = (
            b"jpeg".to_vec(),
            charter_session::Preview {
                size: [2, 2],
                rgba: [255, 0, 0, 255].repeat(4),
            },
        );
        harness.state_mut().answer(Answer::ArtworkEmbedded {
            file: (Path::new("/music/track.flac")).to_path_buf(),
            extension: ("jpg").to_owned(),
            picture: (bytes, image),
        });
        harness.get_by_label("Create").click();
        harness.run();
        let song = harness.state().song().unwrap();
        let artwork = song.document().document().metadata.artwork.clone();
        assert_eq!(
            artwork.map(|path| path.to_string()).as_deref(),
            Some("cover.jpg")
        );
        assert_eq!(
            harness
                .state()
                .artwork_write_for(Path::new("/s/Track/Track.json")),
            Some((PathBuf::from("/s/Track/cover.jpg"), b"jpeg".to_vec()))
        );
    }
}
