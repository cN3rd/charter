//! Clipboard gesture integration tests.

#[cfg(test)]
mod tests {
    use crate::window::test_support::*;

    #[test]
    fn ctrl_c_copies_selected_notes_from_a_read_only_song() {
        let mut app = Editor::new(&[]);
        app.answer(Answer::Opened {
            path: (Path::new("four.json")).to_path_buf(),
            bytes: four_taps(),
        });
        let mut harness = window(app);
        assert!(harness.state().song().unwrap().read_only().is_some());

        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.run();
        assert_eq!(harness.state().song().unwrap().selection().count(), 4);

        // egui-winit turns Ctrl+C into a Copy event before the window handles it.
        harness.event(egui::Event::Copy);
        harness.run();
        assert_eq!(harness.state().session.clipboard().clip.len(), 4);
    }

    #[test]
    fn add_layer_button_and_shortcut_both_create_undoable_layers() {
        let mut harness = editable_demo();
        harness.get_by_label("Add layer").click();
        harness.run();
        assert_eq!(harness.state().song().unwrap().layers().len(), 2);
        harness.key_press_modifiers(
            egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
            egui::Key::N,
        );
        harness.run();
        assert_eq!(harness.state().song().unwrap().layers().len(), 3);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        assert_eq!(harness.state().song().unwrap().layers().len(), 2);
    }
    #[test]
    fn copied_notes_paste_at_the_cursor_from_the_clipboard_or_from_memory() {
        let mut harness = editable_four_taps();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.event(egui::Event::Copy);
        harness.run();
        let clipped = Clipped {
            charter_notes: harness.state().session.clipboard().clip.clone(),
        };
        assert_eq!(clipped.charter_notes.len(), 4);
        let text = serde_json::to_string(&clipped).unwrap();
        for _ in 0..8 {
            harness.key_press(egui::Key::ArrowDown);
        }
        harness.event(egui::Event::Paste(text));
        harness.run();
        assert_eq!(note_count(&harness), 8);
        assert_eq!(lanes_at(&harness, 1920), [0]);
        harness.key_press(egui::Key::PageDown);
        harness.event(egui::Event::Paste("some other text".to_owned()));
        harness.run();
        assert_eq!(note_count(&harness), 8, "other text is not notes");
        assert!(harness.query_by_label_contains("holds no notes").is_some());
        harness.state_mut().apply(Action::Paste(None));
        harness.run();
        assert_eq!(
            note_count(&harness),
            12,
            "the menu pastes those copied last"
        );
    }
    #[test]
    fn ctrl_arrows_move_the_selection_and_ctrl_d_and_ctrl_m_duplicate_and_mirror() {
        let mut harness = editable_four_taps();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.key_press(egui::Key::G);
        harness.run();
        assert_eq!(note_count(&harness), 4);
        select_note(&mut harness, 3, 720);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::ArrowLeft);
        harness.run();
        assert_eq!(lanes_at(&harness, 720), [2]);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::ArrowDown);
        harness.run();
        assert_eq!(lanes_at(&harness, 720), Vec::<u16>::new());
        assert_eq!(lanes_at(&harness, 960), [2]);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::M);
        harness.run();
        assert_eq!(lanes_at(&harness, 960), [1]);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::D);
        harness.run();
        assert_eq!(lanes_at(&harness, 1200), [1]);
        assert_eq!(note_count(&harness), 5);
    }
    #[test]
    fn a_duplicated_hold_starts_after_it_ends() {
        let mut harness = editable_four_taps();
        select_note(&mut harness, 0, 0);
        harness.key_press(egui::Key::CloseBracket);
        harness.key_press(egui::Key::CloseBracket);
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::D);
        harness.run();
        assert_eq!(lanes_at(&harness, 240), [1]);
        assert_eq!(lanes_at(&harness, 720), [0, 3]);
    }
    #[test]
    fn what_the_menu_places_here_goes_where_it_was_opened_though_the_cursor_moved() {
        let mut harness = editable_four_taps();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.event(egui::Event::Copy);
        harness.run();
        harness.key_press(egui::Key::PageDown);
        harness.run();
        let before = harness.state().song().unwrap().cursor();
        let paste = Action::Here(Tick::new(7680), Box::new(Action::Paste(None)));
        harness.state_mut().apply(paste);
        harness.run();
        assert_eq!(lanes_at(&harness, 7680), [0]);
        assert_eq!(harness.state().song().unwrap().cursor(), before);
    }
    #[test]
    fn the_menu_pastes_the_clipboard_where_it_was_opened_or_else_the_last_copy() {
        let mut harness = editable_four_taps();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.event(egui::Event::Copy);
        harness.run();
        let clipped = Clipped {
            charter_notes: harness
                .state()
                .session
                .clipboard()
                .clip
                .iter()
                .take(1)
                .cloned()
                .collect(),
        };
        let text = serde_json::to_string(&clipped).unwrap();
        harness
            .state_mut()
            .apply(Action::PasteHere(Tick::new(3840)));
        let Request::ReadClipboard {
            ticket: first_ticket,
        } = request(&mut harness)
        else {
            panic!("expected clipboard read");
        };
        harness.state_mut().answer(Answer::ClipboardRead {
            ticket: first_ticket,
            text: Some(text),
        });
        harness.run();
        assert_eq!(note_count(&harness), 5, "the clipboard's one note");
        assert_eq!(lanes_at(&harness, 3840), [0]);
        harness
            .state_mut()
            .apply(Action::PasteHere(Tick::new(7680)));
        let Request::ReadClipboard {
            ticket: fallback_ticket,
        } = request(&mut harness)
        else {
            panic!("expected clipboard read");
        };
        harness.state_mut().answer(Answer::ClipboardRead {
            ticket: fallback_ticket,
            text: None,
        });
        harness.run();
        assert_eq!(note_count(&harness), 9, "no text, so the last copy");
        assert_eq!(lanes_at(&harness, 7680), [0]);
    }
    #[test]
    fn f1_shows_the_keyboard_shortcuts() {
        let mut harness = editable_demo();
        harness.key_press(egui::Key::F1);
        harness.run();
        let shown = |view: &Harness<'_, Editor>| {
            view.query_all_by_label("Keyboard shortcuts")
                .next()
                .is_some()
        };
        assert!(shown(&harness));
        harness.key_press(egui::Key::F1);
        harness.run();
        assert!(!shown(&harness));
    }
    #[test]
    fn playback_menu_exposes_the_fine_speed_shortcuts() {
        let mut harness = playable();
        harness.get_by_label("Playback").click();
        harness.run();

        harness.get_by_label_contains("Slower by 1%").click();
        harness.run();

        assert!(harness.query_by_label("Speed 99%").is_some());
    }
    #[test]
    fn saving_elsewhere_keeps_the_audios_relative_subdirectory() {
        let mut document: serde_json::Value = serde_json::from_slice(&four_taps()).unwrap();
        document["metadata"]["audio"] = serde_json::json!("assets/track.ogg");
        let mut app = Editor::new(PLUGINS);
        app.answer(Answer::Opened {
            path: (Path::new("/songs/four.json")).to_path_buf(),
            bytes: serde_json::to_vec(&document).unwrap(),
        });
        let mut harness = window(app);

        harness.key_press_modifiers(
            egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
            egui::Key::S,
        );
        harness.run();
        let Request::SaveAs { bytes, .. } = request(&mut harness) else {
            panic!("expected Save As");
        };
        let saved: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(saved["metadata"]["audio"], "assets/track.ogg");
        let path = PathBuf::from("/elsewhere/four.json");
        assert_eq!(
            harness.state().audio_copy_for(&path),
            Some((
                PathBuf::from("/songs/assets/track.ogg"),
                PathBuf::from("/elsewhere/assets/track.ogg"),
            ))
        );
        harness.state_mut().answer(Answer::Saved(Saved::To(path)));
        harness.run();
        assert_eq!(harness.state_mut().take_requests(), []);
    }
    #[test]
    fn a_host_can_preflight_audio_without_marking_a_failed_save_as_saved() {
        let mut harness = created();
        drop_file(&mut harness, "/music/track.ogg");
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
        harness.run();
        assert!(matches!(request(&mut harness), Request::SaveAs { .. }));

        let original = harness.state().audio_file();
        assert_eq!(
            harness
                .state()
                .audio_copy_for(Path::new("/songs/mine.json")),
            Some((
                PathBuf::from("/music/track.ogg"),
                PathBuf::from("/songs/track.ogg"),
            ))
        );
        assert_eq!(harness.state().audio_file(), original);
        harness
            .state_mut()
            .answer(Answer::Saved(Saved::Failed("the copy failed".to_owned())));
        harness.run();
        assert_eq!(harness.state().audio_file(), original);
        assert!(harness.state().song().unwrap().is_modified());
        assert_eq!(harness.state().path().map(Path::to_path_buf), None);
        assert_eq!(harness.state_mut().take_requests(), []);
    }
    #[test]
    fn a_confirmed_save_after_audio_preflight_queues_no_second_copy() {
        let mut harness = created();
        drop_file(&mut harness, "/music/track.ogg");
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
        harness.run();
        assert!(matches!(request(&mut harness), Request::SaveAs { .. }));
        let path = PathBuf::from("/songs/mine.json");
        assert!(harness.state().audio_copy_for(&path).is_some());

        harness.state_mut().answer(Answer::Saved(Saved::To(path)));
        harness.run();
        assert_eq!(harness.state_mut().take_requests(), []);
        assert_eq!(
            harness.state().audio_file(),
            Some(PathBuf::from("/songs/track.ogg"))
        );
        assert!(!harness.state().song().unwrap().is_modified());
    }
    #[test]
    fn the_shortcuts_filter_to_what_is_typed() {
        let mut harness = editable_demo();
        harness.key_press(egui::Key::F1);
        harness.run();
        let filter = harness.get_by_role_and_label(Role::TextInput, "Filter");
        filter.focus();
        filter.type_text("bookmark");
        harness.run();
        assert!(harness.query_by_label("Ctrl+B").is_some());
        assert!(harness.query_by_label("Ctrl+Z").is_none());
    }
    #[test]
    fn shortcuts_work_with_no_song_open() {
        let mut harness = window(Editor::new(GAMES));
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::O);
        harness.run();
        assert_eq!(request(&mut harness), Request::Open);
    }
    #[test]
    fn saving_a_song_plans_to_copy_dropped_audio_beside_it() {
        let mut harness = created();
        drop_file(&mut harness, "/music/track.ogg");
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
        harness.run();
        assert!(matches!(request(&mut harness), Request::SaveAs { .. }));
        let path = PathBuf::from("/songs/mine.json");
        assert_eq!(
            harness.state().audio_copy_for(&path),
            Some((
                PathBuf::from("/music/track.ogg"),
                PathBuf::from("/songs/track.ogg"),
            ))
        );
        harness
            .state_mut()
            .answer(Answer::Saved(Saved::To(path.clone())));
        harness.run();
        assert_eq!(harness.state_mut().take_requests(), []);
        assert_eq!(harness.state().audio_copy_for(&path), None);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
        harness.run();
        assert!(matches!(request(&mut harness), Request::Write { .. }));
        harness.state_mut().answer(Answer::Saved(Saved::To(path)));
        harness.run();
        assert_eq!(harness.state_mut().take_requests(), []);
    }
    #[test]
    fn audio_already_beside_the_song_is_not_copied() {
        let mut harness = created();
        drop_file(&mut harness, "/songs/track.ogg");
        let path = PathBuf::from("/songs/mine.json");
        assert_eq!(harness.state().audio_copy_for(&path), None);
        harness.state_mut().answer(Answer::Saved(Saved::To(path)));
        harness.run();
        assert_eq!(harness.state_mut().take_requests(), []);
    }
    #[test]
    fn editing_actions_without_a_song_neither_create_one_nor_request_a_save() {
        let mut app = Editor::new(PLUGINS);
        for action in [
            Action::Place {
                tick: Tick::new(0),
                lane: LaneIndex::new(0),
                note: Note::Tap,
            },
            Action::Undo,
            Action::Redo,
            Action::Copy,
            Action::Paste(None),
            Action::FindTiming(Tracker::BeatThis),
            Action::TogglePlay,
            Action::Save,
            Action::SaveAs,
        ] {
            app.apply(action);
        }
        let mut harness = window(app);
        assert!(harness.state().session.opened().is_none());
        assert_eq!(harness.state().title(), "charter");
        assert_eq!(harness.state_mut().take_requests(), []);
        assert_eq!(
            harness.state().message(),
            Some("Finding the timing needs the song's audio")
        );
    }
    #[test]
    fn a_duplicate_clipboard_answer_does_not_paste_twice() {
        let mut harness = editable_four_taps();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.event(egui::Event::Copy);
        harness.run();
        let clipped = Clipped {
            charter_notes: harness
                .state()
                .session
                .clipboard()
                .clip
                .iter()
                .take(1)
                .cloned()
                .collect(),
        };
        harness
            .state_mut()
            .apply(Action::PasteHere(Tick::new(3840)));
        let Request::ReadClipboard { ticket } = request(&mut harness) else {
            panic!("expected clipboard read");
        };
        let reply = Answer::ClipboardRead {
            ticket,
            text: Some(serde_json::to_string(&clipped).unwrap()),
        };
        harness.state_mut().answer(reply);
        harness.run();
        harness
            .state_mut()
            .answer(Answer::ClipboardRead { ticket, text: None });
        harness.run();
        assert_eq!(note_count(&harness), 5);
        assert_eq!(lanes_at(&harness, 3840), [0]);
    }

    #[test]
    fn a_manual_paste_after_reopening_is_not_suppressed_by_old_request() {
        let mut harness = editable_four_taps();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.event(egui::Event::Copy);
        harness.run();
        let text = serde_json::to_string(&Clipped {
            charter_notes: harness.state().session.clipboard().clip.clone(),
        })
        .unwrap();
        harness
            .state_mut()
            .apply(Action::PasteHere(Tick::new(3840)));
        let Request::ReadClipboard { ticket } = request(&mut harness) else {
            panic!("expected clipboard read");
        };
        harness.state_mut().apply(Action::OpenDemo);
        harness.state_mut().apply(Action::AnswerSaveChanges(
            charter_editor::file_flow::SaveDecision::DontSave,
        ));
        let before = note_count(&harness);
        harness.event(egui::Event::Paste(text));
        harness.run();
        assert_eq!(note_count(&harness), before + 4);
        harness
            .state_mut()
            .answer(Answer::ClipboardRead { ticket, text: None });
        harness.run();
        assert_eq!(note_count(&harness), before + 4, "the old answer is stale");
    }

    #[test]
    fn a_manual_paste_supersedes_a_pending_native_read() {
        let mut harness = editable_four_taps();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.event(egui::Event::Copy);
        harness.run();
        let text = serde_json::to_string(&Clipped {
            charter_notes: harness
                .state()
                .session
                .clipboard()
                .clip
                .iter()
                .take(1)
                .cloned()
                .collect(),
        })
        .unwrap();
        harness.key_press(egui::Key::PageDown);
        harness.run();
        harness
            .state_mut()
            .apply(Action::PasteHere(Tick::new(7680)));
        let Request::ReadClipboard { ticket } = request(&mut harness) else {
            panic!("expected clipboard read");
        };
        harness.event(egui::Event::Paste(text));
        harness.run();
        assert_eq!(note_count(&harness), 5);
        harness
            .state_mut()
            .answer(Answer::ClipboardRead { ticket, text: None });
        harness.run();
        assert_eq!(
            note_count(&harness),
            5,
            "old native reply cannot paste again"
        );
    }

    #[test]
    fn a_replaced_request_does_not_accept_the_old_reply_at_its_new_target() {
        let mut harness = editable_four_taps();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.event(egui::Event::Copy);
        harness.run();
        let text = serde_json::to_string(&Clipped {
            charter_notes: harness
                .state()
                .session
                .clipboard()
                .clip
                .iter()
                .take(1)
                .cloned()
                .collect(),
        })
        .unwrap();
        harness
            .state_mut()
            .apply(Action::PasteHere(Tick::new(3840)));
        let Request::ReadClipboard { ticket: old } = request(&mut harness) else {
            panic!("expected first clipboard read");
        };
        harness
            .state_mut()
            .apply(Action::PasteHere(Tick::new(7680)));
        let Request::ReadClipboard { ticket: current } = request(&mut harness) else {
            panic!("expected second clipboard read");
        };
        harness.state_mut().answer(Answer::ClipboardRead {
            ticket: old,
            text: Some(text),
        });
        harness.run();
        assert_eq!(note_count(&harness), 4, "the first request was replaced");
        harness.state_mut().answer(Answer::ClipboardRead {
            ticket: current,
            text: None,
        });
        harness.run();
        assert_eq!(note_count(&harness), 8, "the new request falls back");
        assert_eq!(lanes_at(&harness, 7680), [0]);
    }
}
