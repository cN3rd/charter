//! Opening, saving, restore prompts and recent files.

use super::{
    Action, Arc, OfFile, Path, PathBuf, Song, Spectrum, Window, file_name, notefield, panels,
    shown_strip,
};
use charter_editor::file_flow::{self, SaveDecision};

impl Window {
    /// Mirror only draft fields from the session's chosen audio file.
    pub(super) fn sync_draft_audio(&mut self, session: &super::Session) {
        if session.files().new_song() {
            let draft = self.activities.begin_new_song();
            if draft.audio() != session.files().draft_audio().map(PathBuf::as_path) {
                draft.set_audio(session.files().draft_audio().cloned());
            }
        }
    }
    /// Compare draft text with newly read tags and render any accepted prefill.
    pub(super) fn sync_draft_tags(&mut self, session: &mut super::Session) {
        if let (Some(draft), Some((file, tags))) =
            (self.activities.new_song(), session.files().draft_tags())
            && draft.audio() == Some(file.as_path())
        {
            session.update(Action::ReviewDraftTags {
                blank: draft.blank(),
                differs: draft.differs(tags.title.as_deref(), tags.artist.as_deref()),
            });
        }
        if let Some(tags) = session.take_prefill()
            && let Some(draft) = self.activities.new_song_mut()
        {
            draft.fill(tags.title.as_deref(), tags.artist.as_deref());
        }
    }
    /// Stores spectrum frames decoded for `file`.
    pub(crate) fn spectrum_ready(&mut self, file: &Path, spectrum: Arc<Spectrum>) {
        self.spectrum = Some(OfFile {
            file: file.to_path_buf(),
            value: notefield::Tiles::new(spectrum),
        });
    }
    /// Waveform or spectrum strip matching the current display settings.
    pub fn strip<'a>(&'a mut self, session: &'a super::Session) -> Option<notefield::Strip<'a>> {
        shown_strip(
            session.settings(),
            session.analysis().waveform.as_ref(),
            self.spectrum.as_mut(),
            session
                .opened()
                .and_then(|open| open.editing.audio_file())
                .as_deref(),
        )
    }
    /// Restores or discards the autosave offered at startup.
    pub(super) fn answer_restore(
        &mut self,
        session: &mut super::Session,
        restore: panels::Restore,
    ) {
        self.apply(
            session,
            Action::AnswerRestore(restore == panels::Restore::Restore),
        );
    }
    /// Title the host should show for the window.
    #[must_use]
    pub fn title(&self, session: &super::Session) -> String {
        let name = session.song().map(|song| Self::file_name(session, song));
        file_flow::title(name.as_deref(), session.modified())
    }
    /// Display name for a song, from its file path or title.
    pub(super) fn file_name(session: &super::Session, song: &Song) -> String {
        file_name(
            session
                .opened()
                .and_then(|open| open.editing.path.as_deref()),
            song,
        )
    }
    /// Applies the answer to the unsaved-changes question.
    pub(super) fn answer_save_changes(
        &mut self,
        session: &mut super::Session,
        answer: panels::SaveChanges,
    ) {
        let decision = match answer {
            panels::SaveChanges::Save => SaveDecision::Save,
            panels::SaveChanges::DontSave => SaveDecision::DontSave,
            panels::SaveChanges::Cancel => SaveDecision::Cancel,
        };
        self.apply(session, Action::AnswerSaveChanges(decision));
    }
}

#[cfg(test)]
mod tests {
    use crate::window::test_support::*;

    #[test]
    fn opening_another_song_clears_questions_about_the_previous_songs_tags_and_timing() {
        let mut app = Editor::new(PLUGINS);
        app.apply(Action::OpenDemo);
        let file = PathBuf::from("demo.ogg");
        app.answer(Answer::UsedAudio { file: file.clone() });
        app.answer(Answer::TagsRead {
            file,
            title: Some("Previous title".to_owned()),
            artist: None,
        });
        app.apply(Action::FindTiming(Tracker::BeatThis));
        app.answer_timing(TimingJob::Found(Ok(fresh_timing())));
        assert!(app.session.files().offer().is_some());
        assert!(app.session.search().review().is_some());
        app.activities.set_open(LocalActivity::ResetTiming, true);

        app.apply(Action::OpenDemo);
        if app.session.files().pending().is_asking() {
            app.apply(Action::AnswerSaveChanges(
                charter_editor::file_flow::SaveDecision::DontSave,
            ));
        }

        assert!(app.session.files().offer().is_none());
        assert!(app.session.search().review().is_none());
        assert_eq!(app.session.search().phase(), Finding::Idle);
        assert!(!app.activities.is_open(LocalActivity::ResetTiming));
    }

    #[test]
    fn a_song_its_plugin_accepts_opens_for_editing() {
        let harness = editable_demo();
        assert!(harness.query_by_label("Editing").is_some());
        assert!(harness.query_by_label_contains("Read only").is_none());
        let song = harness.state().song().unwrap();
        assert_eq!(song.layers()[0].name, "Layer 0");
        assert!(!song.is_modified());
        assert!(!song.can_undo());
    }
    #[test]
    fn a_song_without_its_plugin_is_read_only_and_names_the_plugin() {
        let mut app = Editor::new(PLUGINS);
        app.answer(Answer::Opened {
            path: (Path::new("example.json")).to_path_buf(),
            bytes: (example()).to_vec(),
        });
        let harness = window(app);
        assert!(
            harness
                .query_by_label("Read only: charter has no arcaea plugin")
                .is_some()
        );
        assert!(harness.query_by_label("Read only").is_some());
    }
    #[test]
    fn opening_a_song_with_a_lane_key_down_leaves_its_cursor_alone() {
        let mut harness = editable_demo();
        harness.key_down(egui::Key::Num1);
        harness.run();
        harness.state_mut().apply(Action::OpenDemo);
        harness.run();
        harness.get_by_label("Don't save").click();
        harness.key_up(egui::Key::Num1);
        harness.run();
        assert!(cursor_shows(&harness, "0:0:0"));
    }
    #[test]
    fn keys_wait_while_the_window_asks_about_unsaved_changes() {
        let mut harness = edited_four_taps();
        harness.state_mut().answer(Answer::Opened {
            path: (Path::new("example.json")).to_path_buf(),
            bytes: (example()).to_vec(),
        });
        harness.run();
        harness.key_press(egui::Key::Num3);
        harness.run();
        assert_eq!(note_count(&harness), 5);
    }
    #[test]
    fn brackets_lengthen_the_note_at_the_cursor_to_a_hold_and_shorten_it_back() {
        let mut harness = editable_four_taps();
        let first = |view: &Harness<'_, Editor>| {
            let song = view.state().song().unwrap();
            song.chart().unwrap().objects.first().unwrap().kind.clone()
        };
        harness.key_press(egui::Key::CloseBracket);
        harness.run();
        assert_eq!(first(&harness), charter_document::Kind::Hold);
        harness.key_press(egui::Key::OpenBracket);
        harness.run();
        assert_eq!(first(&harness), charter_document::Kind::Tap);
    }
    #[test]
    fn clicking_the_minimap_moves_the_cursor_there_and_the_setting_hides_it() {
        let mut harness = editable_four_taps();
        let map = harness.get_by_label("Minimap").rect();
        // The last tap starts at tick 720 of a map running to its end.
        click(
            &mut harness,
            egui::pos2(map.center().x, map.bottom() - 1.0),
            egui::Modifiers::NONE,
        );
        let cursor = harness.state().song().unwrap().cursor();
        assert!(cursor > Tick::new(0), "{cursor:?}");
        let mut app = Editor::new(PLUGINS).with_settings(Settings {
            minimap: false,
            ..Settings::default()
        });
        app.answer(Answer::Opened {
            path: (Path::new("four.json")).to_path_buf(),
            bytes: four_taps(),
        });
        let open_harness = window(app);
        assert!(open_harness.query_by_label("Minimap").is_none());
    }
    #[test]
    fn the_song_panel_renames_the_song_and_sets_its_preview() {
        let mut harness = editable_demo();
        retype(&mut harness, "Title", "Mine");
        retype(&mut harness, "Artist", "Me");
        assert_eq!(
            (metadata(&harness).title, metadata(&harness).artist),
            ("Mine".to_owned(), "Me".to_owned())
        );
        retype(&mut harness, "Preview", "0:45.5");
        retype(&mut harness, "Preview length", "15");
        let preview = metadata(&harness).preview.unwrap();
        assert_eq!(
            serde_json::to_value(preview).unwrap(),
            serde_json::json!({ "start_seconds": 45.5, "length_seconds": 15.0 })
        );
        retype(&mut harness, "Preview", "");
        assert_eq!(metadata(&harness).preview, None);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        assert!(metadata(&harness).preview.is_some());
        harness.get_by_label("Choose the song's audio").click();
        harness.run();
        assert_eq!(request(&mut harness), Request::ChooseAudio);
    }
    #[test]
    fn a_games_settings_show_as_fields_for_the_song_and_its_open_chart() {
        const TTR: &[&dyn RulesetPlugin] = &[&charter_ttr::Plugin];
        let draft = charter_plugin::NewSong {
            metadata: charter_stepmania::demo::song().metadata.clone(),
            layout: 0,
            charts: vec![charter_plugin::NewChart::named("Extreme")],
        };
        let song = charter_ttr::Plugin.new_song(&draft).unwrap();
        let mut app = Editor::new(TTR);
        app.answer(Answer::Opened {
            path: (Path::new("/songs/ttr.json")).to_path_buf(),
            bytes: song.to_json().unwrap(),
        });
        let mut harness = window(app);
        retype(&mut harness, "Theme", "DeltaHeavyTheme");
        retype(&mut harness, "Chart theme", "Neon");
        let edited_song = harness.state().song().unwrap();
        let document = edited_song.document().document();
        assert_eq!(
            document.settings["theme"],
            serde_json::json!("DeltaHeavyTheme")
        );
        assert_eq!(
            document.charts[0].settings["theme"],
            serde_json::json!("Neon")
        );
        retype(&mut harness, "Theme", "");
        let cleared_song = harness.state().song().unwrap();
        assert!(cleared_song.document().document().settings.is_empty());
        let sm = editable_demo();
        assert!(sm.query_by_label("Chart theme").is_none());
    }
    #[test]
    fn a_right_click_opens_the_menu_and_leaves_the_cursor_where_it_was() {
        let mut harness = editable_four_taps();
        let pos = on_line(&harness, lane_x(&harness, 2), 480);
        harness.hover_at(pos);
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        harness.run();
        assert_eq!(harness.state().song().unwrap().cursor(), Tick::new(0));
        assert!(harness.query_by_label("1 note selected").is_some());
        assert!(
            harness
                .query_by_label_contains("Insert pattern here")
                .is_some()
        );
        assert!(harness.query_by_label("Select lane 3").is_some());
        harness
            .get_by_label_contains("Mirror across the lanes")
            .click();
        harness.run();
        assert_eq!(lanes_at(&harness, 480), [1]);
    }
    #[test]
    fn the_mouse_places_nothing_in_a_read_only_song() {
        let mut app = Editor::new(&[]);
        app.answer(Answer::Opened {
            path: (Path::new("four.json")).to_path_buf(),
            bytes: four_taps(),
        });
        let mut harness = window(app);
        let pos = spot(&harness, 3, 240, 0.0);
        click(&mut harness, pos, egui::Modifiers::COMMAND);
        assert_eq!(note_at(&harness, 240, 3), None);
        assert!(harness.query_by_label_contains("Refused").is_none());
    }
    #[test]
    fn ctrl_s_writes_the_song_back_to_its_file() {
        let mut harness = editable_four_taps();
        harness.key_press(egui::Key::Num4);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
        harness.run();
        let Request::Write { path, bytes } = request(&mut harness) else {
            panic!("expected a write");
        };
        assert_eq!(path, Path::new("four.json"));
        assert!(holds_tap(&bytes, 0, 3));
    }
    #[test]
    fn saving_a_song_without_a_file_asks_where() {
        let mut harness = editable_demo();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
        harness.run();
        let Request::SaveAs { name, .. } = request(&mut harness) else {
            panic!("expected save as");
        };
        assert_eq!(name, "Demo.json");
    }
    #[test]
    fn ctrl_shift_s_asks_where_even_for_a_song_with_a_file() {
        let mut harness = editable_four_taps();
        let command_shift = egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT);
        harness.key_press_modifiers(command_shift, egui::Key::S);
        harness.run();
        let Request::SaveAs { name, .. } = request(&mut harness) else {
            panic!("expected save as");
        };
        assert_eq!(name, "four.json");
    }
    #[test]
    #[expect(
        clippy::non_ascii_literal,
        reason = "the test locates the Open menu label with its ellipsis"
    )]
    fn ctrl_o_and_the_file_menu_ask_for_a_song_to_open() {
        let mut harness = editable_four_taps();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::O);
        harness.run();
        assert_eq!(request(&mut harness), Request::Open);
        harness.get_by_label("File").click();
        harness.run();
        harness.get_by_label_contains("Open…").click();
        harness.run();
        assert_eq!(request(&mut harness), Request::Open);
    }
    #[test]
    fn the_title_names_the_song_and_marks_unsaved_changes() {
        let mut harness = editable_four_taps();
        assert_eq!(harness.state().title(), "four.json - charter");
        harness.key_press(egui::Key::Num4);
        harness.run();
        assert_eq!(harness.state().title(), "*four.json - charter");
        harness.state_mut().apply(Action::Save);
        assert!(matches!(request(&mut harness), Request::Write { .. }));
        harness
            .state_mut()
            .answer(Answer::Saved(Saved::To(PathBuf::from("four.json"))));
        harness.run();
        assert_eq!(harness.state().title(), "four.json - charter");
    }
    #[test]
    fn a_song_saved_elsewhere_is_saved_there_from_then_on() {
        let mut harness = editable_demo();
        harness.state_mut().apply(Action::SaveAs);
        assert!(matches!(request(&mut harness), Request::SaveAs { .. }));
        harness
            .state_mut()
            .answer(Answer::Saved(Saved::To(PathBuf::from("mine.json"))));
        harness.run();
        assert_eq!(harness.state().title(), "mine.json - charter");
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
        harness.run();
        let Request::Write { path, .. } = request(&mut harness) else {
            panic!("expected a write");
        };
        assert_eq!(path, Path::new("mine.json"));
    }
    #[test]
    fn a_failed_save_says_why_and_keeps_the_changes_unsaved() {
        let mut harness = editable_four_taps();
        harness.key_press(egui::Key::Num4);
        harness.run();
        harness.state_mut().apply(Action::Save);
        assert!(matches!(request(&mut harness), Request::Write { .. }));
        harness
            .state_mut()
            .answer(Answer::Saved(Saved::Failed("the disk is full".to_owned())));
        harness.run();
        assert!(
            harness
                .query_by_label_contains("the disk is full")
                .is_some()
        );
        assert_eq!(harness.state().title(), "*four.json - charter");
    }
    #[test]
    fn closing_with_unsaved_changes_asks_first() {
        let mut harness = edited_four_taps();
        close(&mut harness);
        assert!(sent(&harness, &egui::ViewportCommand::CancelClose));
        harness.run();
        assert!(asks_to_save(&harness));
    }
    #[test]
    fn closing_without_changes_does_not_ask() {
        let mut harness = editable_four_taps();
        close(&mut harness);
        assert!(!sent(&harness, &egui::ViewportCommand::CancelClose));
        harness.run();
        assert!(!asks_to_save(&harness));
    }
    #[test]
    fn dont_save_closes_and_lets_the_close_through() {
        let mut harness = edited_four_taps();
        close(&mut harness);
        harness.run();
        harness.get_by_label("Don't save").click();
        harness.step();
        harness.step();
        assert!(sent(&harness, &egui::ViewportCommand::Close));
        close(&mut harness);
        assert!(!sent(&harness, &egui::ViewportCommand::CancelClose));
    }
    #[test]
    fn save_writes_and_closes_once_the_host_says_it_saved() {
        let mut harness = edited_four_taps();
        close(&mut harness);
        harness.run();
        harness.get_by_label("Save").click();
        harness.run();
        let Request::Write { path, .. } = request(&mut harness) else {
            panic!("expected a write");
        };
        harness.state_mut().answer(Answer::Saved(Saved::To(path)));
        harness.step();
        assert!(sent(&harness, &egui::ViewportCommand::Close));
    }
    #[test]
    fn a_failed_save_while_closing_keeps_the_dirty_song_and_asks_again() {
        let mut harness = edited_four_taps();
        close(&mut harness);
        harness.run();
        harness.get_by_label("Save").click();
        harness.run();
        assert!(matches!(request(&mut harness), Request::Write { .. }));

        harness
            .state_mut()
            .answer(Answer::Saved(Saved::Failed("the disk is full".to_owned())));
        harness.run();
        close(&mut harness);
        assert!(sent(&harness, &egui::ViewportCommand::CancelClose));
        harness.run();

        assert!(asks_to_save(&harness));
        assert_eq!(harness.state().title(), "*four.json - charter");
    }

    #[test]
    fn cancel_keeps_the_window_and_its_changes() {
        let mut harness = edited_four_taps();
        close(&mut harness);
        harness.run();
        harness.get_by_label("Cancel").click();
        harness.run();
        assert!(!asks_to_save(&harness));
        assert!(!sent(&harness, &egui::ViewportCommand::Close));
        assert_eq!(harness.state().title(), "*four.json - charter");
    }
    #[test]
    fn opening_another_song_over_unsaved_changes_asks_first() {
        let mut harness = edited_four_taps();
        harness.state_mut().answer(Answer::Opened {
            path: (Path::new("example.json")).to_path_buf(),
            bytes: (example()).to_vec(),
        });
        harness.run();
        assert!(asks_to_save(&harness));
        assert_eq!(harness.state().title(), "*four.json - charter");
        harness.get_by_label("Don't save").click();
        harness.run();
        assert_eq!(harness.state().title(), "example.json - charter");
    }
    #[test]
    fn recovering_over_unsaved_changes_asks_before_replacing_them() {
        let (_, bytes) = autosaved_four_taps();
        let mut harness = editable_four_taps();
        harness.key_press(egui::Key::Num2);
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [0, 1]);

        harness.state_mut().answer(Answer::Recovered {
            kept: Box::new(charter_editor::recovery::read(&bytes, PLUGINS).unwrap()),
        });
        harness.run();
        harness.get_by_label("Restore").click();
        harness.run();

        assert!(asks_to_save(&harness));
        assert_eq!(lanes_at(&harness, 0), [0, 1]);
        harness.get_by_label("Don't save").click();
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [0, 3]);
    }

    #[test]
    fn discarding_recovered_changes_keeps_the_open_song() {
        let (_, bytes) = autosaved_four_taps();
        let mut harness = editable_four_taps();
        harness.key_press(egui::Key::Num2);
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [0, 1]);

        harness.state_mut().answer(Answer::Recovered {
            kept: Box::new(charter_editor::recovery::read(&bytes, PLUGINS).unwrap()),
        });
        harness.run();
        harness.get_by_label("Discard").click();
        harness.run();

        assert_eq!(lanes_at(&harness, 0), [0, 1]);
        assert_eq!(harness.state_mut().take_requests(), [Request::DropAutosave]);
    }

    #[test]
    fn host_recovery_failures_are_shown_without_changing_the_song() {
        let mut harness = editable_four_taps();
        harness.state_mut().answer(Answer::Failed {
            why: "Autosave failed: the disk is full".to_owned(),
        });
        harness.run();
        assert!(
            harness
                .query_by_label_contains("Autosave failed: the disk is full")
                .is_some()
        );
        assert_eq!(harness.state().title(), "four.json - charter");
    }

    #[test]
    fn audio_tags_change_only_the_target_they_were_taken_for() {
        let mut app = Editor::new(PLUGINS);
        app.apply(Action::OpenDemo);
        let original = app
            .song()
            .unwrap()
            .document()
            .document()
            .metadata
            .title
            .clone();
        app.activities.begin_new_song();
        app.apply(Action::NewSong);
        app.answer(Answer::UsedAudio {
            file: PathBuf::from("draft.ogg"),
        });
        app.answer(Answer::TagsRead {
            file: PathBuf::from("draft.ogg"),
            title: Some("Draft title".to_owned()),
            artist: None,
        });
        assert!(
            !app.activities
                .new_song()
                .unwrap()
                .differs(Some("Draft title"), None)
        );
        assert_eq!(
            app.song().unwrap().document().document().metadata.title,
            original
        );

        app.apply(Action::CancelNewSong);
        app.answer(Answer::UsedAudio {
            file: PathBuf::from("demo.ogg"),
        });
        app.answer(Answer::TagsRead {
            file: PathBuf::from("demo.ogg"),
            title: Some("Song title".to_owned()),
            artist: Some("Singer".to_owned()),
        });
        app.apply(Action::AcceptTags);
        let metadata = &app.song().unwrap().document().document().metadata;
        assert_eq!(metadata.title, "Song title");
        assert_eq!(metadata.artist, "Singer");
    }

    #[test]
    fn a_save_that_fails_leaves_everything_as_it_was() {
        let mut harness = edited_four_taps();
        harness.get_by_label("Help").click();
        harness.run();
        harness.get_by_label("Open the demo song").click();
        harness.run();
        harness.get_by_label("Save").click();
        harness.run();
        assert!(matches!(request(&mut harness), Request::Write { .. }));
        harness
            .state_mut()
            .answer(Answer::Saved(Saved::Failed("the disk is full".to_owned())));
        harness.run();
        assert_eq!(harness.state().title(), "*four.json - charter");
        assert!(!asks_to_save(&harness));
    }
    #[test]
    #[expect(
        clippy::non_ascii_literal,
        reason = "the test locates the Settings menu label with its ellipsis"
    )]
    fn the_settings_window_opens_from_the_edit_menu_and_with_ctrl_comma() {
        let mut harness = editable_demo();
        harness.get_by_label("Edit").click();
        harness.run();
        harness.get_by_label_contains("Settings…").click();
        harness.run();
        assert!(harness.query_all_by_label("Settings").next().is_some());
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
        harness.run();
        assert!(harness.query_all_by_label("Settings").next().is_none());
    }
    #[test]
    fn lane_keys_and_commands_still_work_with_the_settings_open() {
        let mut harness = editable_demo();
        let before = harness
            .state()
            .song()
            .unwrap()
            .chart()
            .unwrap()
            .objects
            .clone();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
        harness.run();
        harness.key_press(egui::Key::Num1);
        harness.run();
        let after = &harness.state().song().unwrap().chart().unwrap().objects;
        assert_ne!(after, &before);
        harness.key_press(egui::Key::ArrowDown);
        harness.run();
        assert!(harness.state().song().unwrap().cursor() > Tick::new(0));
    }
    #[test]
    fn a_new_song_wants_no_audio_until_some_is_dropped_on_it() {
        let mut harness = created();
        assert_eq!(harness.state().audio_file(), None);
        drop_file(&mut harness, "/music/track.ogg");
        assert_eq!(
            harness.state().audio_file(),
            Some(PathBuf::from("/music/track.ogg"))
        );
    }

    #[test]
    fn aac_and_mp4_audio_can_be_dropped_on_a_new_song() {
        for path in ["/music/track.aac", "/music/track.m4a", "/music/track.mp4"] {
            let mut harness = created();
            drop_file(&mut harness, path);
            assert_eq!(harness.state().audio_file(), Some(PathBuf::from(path)));
        }
    }

    #[test]
    fn audio_whose_name_cannot_be_a_song_path_is_refused() {
        let mut harness = created();
        drop_file(&mut harness, "/music/a\\b.ogg");
        assert_eq!(audio(&harness), NO_AUDIO);
        assert!(
            harness
                .query_by_label_contains("cannot be a song's audio")
                .is_some()
        );
    }
    #[test]
    fn audio_dropped_then_undone_is_not_copied_on_save() {
        let mut harness = created();
        drop_file(&mut harness, "/music/track.ogg");
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        harness
            .state_mut()
            .answer(Answer::Saved(Saved::To(PathBuf::from("/songs/mine.json"))));
        harness.run();
        assert_eq!(harness.state_mut().take_requests(), []);
    }
    #[test]
    #[expect(
        clippy::non_ascii_literal,
        reason = "the test matches both Choose audio buttons with their ellipses"
    )]
    fn where_files_cannot_be_dropped_the_window_offers_choosing_them_and_says_why() {
        let mut harness = window(Editor::new(GAMES).without_file_drops());
        assert!(
            harness
                .query_by_label_contains("Drop a charter song")
                .is_none()
        );
        harness.get_by_label("New song…").click();
        harness.run();
        assert!(harness.query_by_label_contains("Drop an audio").is_none());
        assert!(
            harness
                .query_by_label_contains("doesn't work under Wayland yet")
                .is_some()
        );
        harness.get_by_label("Create").click();
        harness.run();
        assert!(harness.query_by_label_contains("Drop an audio").is_none());
        harness.get_by_label("Choose audio…").click();
        harness.run();
        assert_eq!(harness.state_mut().take_requests(), [Request::ChooseAudio]);
        harness.get_by_label("File").click();
        harness.run();
        // The banner's button, and now the File menu's.
        assert_eq!(harness.query_all_by_label("Choose audio…").count(), 2);
    }
    #[test]
    fn the_new_song_dialog_says_where_the_audio_comes_from() {
        let harness = new_song_dialog();
        assert!(
            harness
                .query_by_label_contains("Drop an audio file here")
                .is_some()
        );
    }
    #[test]
    fn the_waveform_of_the_songs_audio_shows_and_that_of_other_audio_does_not() {
        let mut harness = four_taps_at("/songs/four.json");
        assert!(harness.state_mut().strip().is_none());
        harness.state_mut().answer_audio(AudioJob::WaveformReady {
            file: (Path::new("/songs/other.ogg")).to_path_buf(),
            peaks: peaks(),
        });
        harness.run();
        assert!(harness.state_mut().strip().is_none());
        harness.state_mut().answer_audio(AudioJob::WaveformReady {
            file: (Path::new("/songs/a.ogg")).to_path_buf(),
            peaks: peaks(),
        });
        harness.run();
        assert!(harness.state_mut().strip().is_some());
        let lanes = field(&harness)
            .columns
            .span(LaneIndex::new(0), LaneCount::ONE);
        let tap = on_line(&harness, lanes.center(), 0);
        click(&mut harness, tap, egui::Modifiers::NONE);
        assert!(harness.query_by_label("1 note selected").is_some());
    }
    #[test]
    fn the_strip_shows_the_frequencies_once_ready_when_the_settings_ask() {
        let mut app = Editor::new(PLUGINS).with_settings(Settings {
            frequencies: true,
            ..Settings::default()
        });
        app.answer(Answer::Opened {
            path: (Path::new("/songs/four.json")).to_path_buf(),
            bytes: four_taps(),
        });
        let mut harness = window(app);
        harness.state_mut().answer_audio(AudioJob::WaveformReady {
            file: (Path::new("/songs/a.ogg")).to_path_buf(),
            peaks: peaks(),
        });
        harness.run();
        assert!(matches!(
            harness.state_mut().strip(),
            Some(notefield::Strip::Waveform(_))
        ));
        let track = charter_audio::Track::from_frames(1000, vec![[0.25, -0.25]; 4000]);
        harness
            .state_mut()
            .spectrum_ready(Path::new("/songs/a.ogg"), Arc::new(Spectrum::of(&track)));
        harness.run();
        assert!(matches!(
            harness.state_mut().strip(),
            Some(notefield::Strip::Frequencies(_))
        ));
    }
    #[test]
    fn the_waveform_can_be_turned_off_in_the_settings() {
        let mut app = Editor::new(PLUGINS).with_settings(Settings {
            waveform: false,
            ..Settings::default()
        });
        app.answer(Answer::Opened {
            path: (Path::new("/songs/four.json")).to_path_buf(),
            bytes: four_taps(),
        });
        let mut harness = window(app);
        harness.state_mut().answer_audio(AudioJob::WaveformReady {
            file: (Path::new("/songs/a.ogg")).to_path_buf(),
            peaks: peaks(),
        });
        harness.run();
        assert!(harness.state_mut().strip().is_none());
    }
    #[test]
    fn a_song_opens_on_the_snap_and_zoom_the_settings_choose() {
        let settings = Settings {
            snap: NoteValue::new(32).unwrap(),
            zoom: 200.0.into(),
            ..Settings::default()
        };
        let mut app = Editor::new(PLUGINS).with_settings(settings);
        app.apply(Action::OpenDemo);
        let harness = window(app);
        assert!(harness.query_by_label("Snap 32nd").is_some());
        assert!(harness.query_by_label("Zoom 200%").is_some());
    }
    #[test]
    fn a_save_holds_every_edit_made_in_its_frame() {
        let mut harness = editable_four_taps();
        let key = |key, press: Press, modifiers| egui::Event::Key {
            key,
            pressed: matches!(press, Press::Down),
            repeat: false,
            modifiers,
            physical_key: None,
        };
        let command = egui::Modifiers::COMMAND;
        let events = &mut harness.input_mut().events;
        events.push(key(egui::Key::S, Press::Down, command));
        events.push(key(egui::Key::S, Press::Up, command));
        events.push(key(egui::Key::Num4, Press::Down, egui::Modifiers::NONE));
        events.push(key(egui::Key::Num4, Press::Up, egui::Modifiers::NONE));
        harness.run();
        let Request::Write { path, bytes } = request(&mut harness) else {
            panic!("expected a write");
        };
        assert!(holds_tap(&bytes, 0, 3));
        harness.state_mut().answer(Answer::Saved(Saved::To(path)));
        assert_eq!(harness.state().title(), "four.json - charter");
    }
    #[test]
    fn the_empty_window_lists_recent_songs_to_open() {
        let app = Editor::new(PLUGINS).with_settings(Settings {
            recent: vec![PathBuf::from("/songs/Starlight/Starlight.json")],
            ..Settings::default()
        });
        let mut harness = window(app);
        harness.get_by_label("Starlight").click();
        harness.run();
        // The page asks to read the song for its card before the click opens it.
        let path = PathBuf::from("/songs/Starlight/Starlight.json");
        assert_eq!(
            harness.state_mut().take_requests(),
            [
                Request::LookAtSong { path: path.clone() },
                Request::OpenPath { path }
            ]
        );
    }
    #[test]
    fn songs_opened_and_saved_are_remembered_latest_first_and_open_again() {
        let mut harness = four_taps_at("/songs/a.json");
        harness.state_mut().answer(Answer::Opened {
            path: (Path::new("/songs/b.json")).to_path_buf(),
            bytes: four_taps(),
        });
        harness.run();
        harness.state_mut().apply(Action::SaveAs);
        assert!(
            harness
                .state_mut()
                .take_requests()
                .iter()
                .any(|request| matches!(request, Request::SaveAs { .. }))
        );
        harness
            .state_mut()
            .answer(Answer::Saved(Saved::To(PathBuf::from("/songs/c.json"))));
        harness.run();
        let recent = |view: &Harness<'_, Editor>| view.state().settings().recent.clone();
        let paths = ["/songs/c.json", "/songs/b.json", "/songs/a.json"].map(PathBuf::from);
        assert_eq!(recent(&harness), paths);
        harness.get_by_label("File").click();
        harness.run();
        harness.get_by_label_contains("Open recent").click();
        harness.run();
        // The menu's item, named by the song and its folder; the welcome screen's is "b".
        harness.get_by_label("b /songs").click();
        harness.run();
        assert_eq!(
            harness.state_mut().take_requests(),
            [Request::OpenPath {
                path: PathBuf::from("/songs/b.json")
            }]
        );
        harness.state_mut().answer(Answer::Refused {
            path: PathBuf::from("/songs/a.json"),
            why: "it is not there".to_owned(),
            not_found: true,
        });
        assert_eq!(recent(&harness).len(), 2);
        harness.state_mut().apply(Action::ClearRecent);
        assert_eq!(recent(&harness), Vec::<PathBuf>::new());
    }
    #[test]
    fn a_recent_song_stays_retryable_after_a_temporary_open_failure() {
        let path = PathBuf::from("/songs/retry.json");
        let mut harness = window(Editor::new(PLUGINS).with_settings(Settings {
            recent: vec![path.clone()],
            ..Settings::default()
        }));
        harness.state_mut().answer(Answer::Refused {
            path: path.clone(),
            why: "it is not there".to_owned(),
            not_found: false,
        });
        harness.run();
        assert_eq!(
            harness.state().settings().recent.as_slice(),
            std::slice::from_ref(&path)
        );
        assert!(harness.query_by_label("retry").is_some());

        harness.state_mut().answer(Answer::Refused {
            path,
            why: "storage is unavailable".to_owned(),
            not_found: true,
        });
        harness.run();
        assert!(harness.state().settings().recent.is_empty());
    }
    #[test]
    fn the_settings_window_turns_autosave_off() {
        let mut harness = editable_demo();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
        harness.run();
        settings_page(&mut harness, "Autosave");
        harness
            .get_by_role_and_label(Role::CheckBox, "Autosave unsaved changes")
            .click();
        harness.run();
        assert!(!harness.state().settings().autosave);
    }
    #[test]
    fn closing_without_saving_removes_the_autosave() {
        let mut harness = edited_four_taps();
        close(&mut harness);
        harness.run();
        harness.get_by_label("Don't save").click();
        harness.run();
        let requests = harness.state_mut().take_requests();
        assert_eq!(requests, [Request::DropAutosave]);
    }
    #[test]
    fn lane_keys_leave_a_read_only_song_alone() {
        let mut harness = with_demo();
        harness.key_press(egui::Key::Num1);
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [3]);
        assert!(harness.query_by_label_contains("Refused").is_none());
    }
    #[test]
    fn an_empty_window_offers_the_demo_song() {
        let mut harness = window(Editor::new(PLUGINS));
        harness.get_by_label("Open the demo song").click();
        harness.run();
        assert_eq!(
            harness
                .state()
                .song()
                .map(|song| song.document().document().metadata.title.as_str()),
            Some("Demo")
        );
    }
    #[test]
    fn an_opened_song_lists_its_charts() {
        let mut app = Editor::new(&[]);
        app.answer(Answer::Opened {
            path: (Path::new("example.json")).to_path_buf(),
            bytes: (example()).to_vec(),
        });
        let harness = window(app);
        assert!(harness.query_all_by_label("Future").next().is_some());
        assert!(harness.query_all_by_label("Beyond").next().is_some());
    }
    #[test]
    fn a_chart_says_what_it_cannot_draw_without_its_ruleset() {
        let mut app = Editor::new(&[]);
        app.answer(Answer::Opened {
            path: (Path::new("example.json")).to_path_buf(),
            bytes: (example()).to_vec(),
        });
        let harness = window(app);
        let note = "1 object on the plane needs the arcaea plugin to be drawn";
        assert!(harness.query_by_label(note).is_some());
    }
    #[test]
    fn clicking_a_chart_opens_it() {
        let mut harness = with_demo();
        harness.get_by_label("Hard").click();
        harness.run();
        let song = harness.state().song().unwrap();
        assert_eq!(song.chart_index(), ChartIndex::new(1));
    }
    #[test]
    fn a_file_that_breaks_a_rule_says_what_and_where() {
        let broken = String::from_utf8(example().to_vec())
            .unwrap()
            .replace("\"Beyond\"", "\"Future\"");
        let mut app = Editor::new(&[]);
        app.answer(Answer::Opened {
            path: PathBuf::from("demo.json"),
            bytes: charter_stepmania::demo::song().to_json().unwrap(),
        });
        app.answer(Answer::Opened {
            path: (Path::new("broken.json")).to_path_buf(),
            bytes: (broken.as_bytes()).to_vec(),
        });
        let harness = window(app);
        assert!(
            harness
                .query_by_label_contains("broken.json did not open")
                .is_some()
        );
        assert!(harness.query_by_label_contains("charts[1]").is_some());
        assert_eq!(
            harness
                .state()
                .song()
                .unwrap()
                .document()
                .document()
                .metadata
                .title,
            "Demo"
        );
    }
    #[test]
    fn dropping_a_song_on_the_window_opens_it() {
        let mut harness = window(Editor::new(&[]));
        let file = Arc::new(Dropped("example.json", example().to_vec()));
        harness.input_mut().dropped_files.push(file);
        harness.run();
        assert!(harness.query_all_by_label("Future").next().is_some());
    }
    #[test]
    #[expect(
        clippy::non_ascii_literal,
        reason = "the welcome screen's New song ends in an ellipsis, as it asks for more"
    )]
    fn the_empty_window_offers_a_new_song() {
        let mut harness = window(Editor::new(GAMES));
        harness.get_by_label("New song…").click();
        harness.run();
        assert!(dialog_open(&harness));
    }
    #[test]
    fn a_new_song_starts_as_one_empty_chart_of_the_first_games_usual_layout() {
        let mut harness = new_song_dialog();
        harness.get_by_label("Create").click();
        harness.run();
        assert!(!dialog_open(&harness));
        assert_eq!(charts(&harness), [("Easy".to_owned(), lanes(4))]);
        let song = harness.state().song().unwrap();
        assert_eq!(song.document().document().ruleset.id.as_str(), "sm");
        assert_eq!(song.layers()[0].name, "Layer 0");
        assert!(!song.is_modified());
        assert!(!song.can_undo());
        assert!(song.read_only().is_none());
        assert_eq!(harness.state().title(), "Untitled.json - charter");
    }
    #[test]
    fn a_new_tap_tap_revenge_song_takes_any_levels_named_as_its_game_names_them() {
        let mut harness = new_song_dialog();
        harness.get_by_label("Tap Tap Revenge").click();
        harness.run();
        harness
            .get_by_role_and_label(Role::ComboBox, "Lanes")
            .click();
        harness.run();
        harness.get_by_label("5 lanes").click();
        harness.run();
        let title = harness.get_by_role_and_label(Role::TextInput, "Title");
        title.focus();
        title.type_text("Mine");
        harness.run();
        let preset = harness.get_by_role_and_label(Role::ComboBox, "Preset");
        assert_eq!(preset.value().as_deref(), Some("Custom, Extreme only"));
        preset.click();
        harness.run();
        harness.get_by_label("Tap Tap Reloaded").click();
        harness.run();
        harness
            .get_by_role_and_label(Role::CheckBox, "Easy")
            .click();
        harness.run();
        let selected_preset = harness.get_by_role_and_label(Role::ComboBox, "Preset");
        assert_eq!(selected_preset.value().as_deref(), Some("Your own"));
        harness.get_by_label("Create").click();
        harness.run();
        let named = |name: &str| (name.to_owned(), lanes(5));
        assert_eq!(
            charts(&harness),
            [
                named("Easy"),
                named("Metallica"),
                named("Downloads"),
                named("Customs")
            ]
        );
        let song = harness.state().song().unwrap();
        let levels: Vec<_> = song
            .document()
            .document()
            .charts
            .iter()
            .map(|chart| chart.settings["difficulty"].clone())
            .collect();
        assert_eq!(levels, ["easy", "medium", "hard", "extreme"]);
        assert_eq!(harness.state().title(), "Mine.json - charter");
    }
    #[test]
    fn the_new_song_dialog_keeps_its_top_and_its_fields_one_edge() {
        let mut harness = new_song_dialog();
        let top =
            |view: &Harness<'_, Editor>| view.get_by_label_contains("Pick the game").rect().top();
        let left = |view: &Harness<'_, Editor>, label: &str| {
            view.get_by_role_and_label(Role::TextInput, label)
                .rect()
                .left()
        };
        let before = top(&harness);
        let edge = left(&harness, "Title");
        assert!((left(&harness, "Chart 1") - edge).abs() < 0.5);
        harness.get_by_label("Tap Tap Revenge").click();
        harness.run();
        harness.run();
        assert!((top(&harness) - before).abs() < 0.5);
        let extreme = left(&harness, "Extreme chart name");
        assert!((extreme - edge).abs() < 0.5, "{extreme} {edge}");
        let preset = harness.get_by_role_and_label(Role::ComboBox, "Preset");
        assert!((preset.rect().left() - edge).abs() < 0.5);
    }
    #[test]
    fn a_new_song_needs_a_chart() {
        let mut harness = new_song_dialog();
        harness.get_by_label("Remove Easy").click();
        harness.run();
        assert!(harness.query_by_label("Remove Easy").is_none());
        harness.get_by_label("Create").click();
        harness.run();
        assert!(dialog_open(&harness));
        assert!(harness.state().session.opened().is_none());
    }
    #[test]
    fn a_rejected_new_song_keeps_its_fields_and_shows_why() {
        let mut harness = new_song_dialog();
        let title = harness.get_by_role_and_label(Role::TextInput, "Title");
        title.focus();
        title.type_text("Mine");
        harness.run();
        harness.get_by_label("Add a chart").click();
        harness.run();
        let second = harness.get_by_role_and_label(Role::TextInput, "Chart 2");
        second.focus();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness
            .get_by_role_and_label(Role::TextInput, "Chart 2")
            .type_text("Easy");
        harness.run();

        harness.get_by_label("Create").click();
        harness.run();
        assert!(harness.state().session.opened().is_none());
        assert!(dialog_open(&harness));
        assert_eq!(
            harness
                .get_by_role_and_label(Role::TextInput, "Title")
                .value()
                .as_deref(),
            Some("Mine")
        );
        assert_eq!(
            harness
                .get_by_role_and_label(Role::TextInput, "Chart 2")
                .value()
                .as_deref(),
            Some("Easy")
        );
        assert!(
            harness
                .query_all_by_label_contains("Could not start the song")
                .next()
                .is_some()
        );
    }
    #[test]
    fn cancelling_the_unsaved_song_prompt_keeps_the_new_song_draft() {
        let mut app = Editor::new(GAMES);
        app.answer(Answer::Recovered {
            kept: Box::new(charter_editor::recovery::Kept {
                path: Some(PathBuf::from("/songs/four.json")),
                audio: None,
                song: Song::open(&four_taps(), GAMES).unwrap(),
                artwork: None,
            }),
        });
        app.apply(Action::AnswerRestore(true));
        let mut harness = window(app);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
        harness.run();
        let title = harness.get_by_role_and_label(Role::TextInput, "Title");
        title.focus();
        title.type_text("Mine");
        harness.run();

        harness.get_by_label("Create").click();
        harness.run();
        assert!(asks_to_save(&harness));
        harness
            .state_mut()
            .answer_save_changes(panels::SaveChanges::Cancel);
        harness.run();

        assert!(dialog_open(&harness));
        assert_eq!(
            harness
                .get_by_role_and_label(Role::TextInput, "Title")
                .value()
                .as_deref(),
            Some("Mine")
        );
        assert_eq!(harness.state().title(), "*four.json - charter");
    }
    #[test]
    fn lane_keys_wait_while_the_new_song_dialog_shows() {
        let mut harness = editable_demo();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
        harness.run();
        harness.key_press(egui::Key::Num1);
        harness.run();
        harness.get_by_label("Cancel").click();
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [3]);
    }
    #[test]
    fn audio_dropped_on_the_new_song_dialog_fills_a_blank_title_and_artist_from_its_tags() {
        let mut harness = new_song_dialog();
        drop_keeping_requests(&mut harness, "/music/track.ogg");
        assert_eq!(
            request(&mut harness),
            Request::ReadTags {
                file: PathBuf::from("/music/track.ogg")
            }
        );
        assert!(harness.query_by_label("track.ogg").is_some());
        read_tags(&mut harness, "/music/track.ogg", "Starlight", "The Lanes");
        assert_eq!(field_value(&harness, "Title").as_deref(), Some("Starlight"));
        assert!(harness.query_by_label_contains(OFFER).is_none());
        harness.get_by_label("Create").click();
        harness.run();
        assert_eq!(
            facts(&harness),
            ("Starlight".to_owned(), "The Lanes".to_owned())
        );
        assert_eq!(audio(&harness), "track.ogg");
        assert_eq!(
            harness.state().audio_file(),
            Some(PathBuf::from("/music/track.ogg"))
        );
        assert!(!harness.state().song().unwrap().is_modified());
    }
    #[test]
    fn a_new_songs_title_and_artist_follow_the_tags_of_audio_dropped_on_it() {
        let mut harness = created();
        drop_file(&mut harness, "/music/track.ogg");
        read_tags(&mut harness, "/music/track.ogg", "Starlight", "The Lanes");
        assert_eq!(
            facts(&harness),
            ("Starlight".to_owned(), "The Lanes".to_owned())
        );
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        let defaults = ("Untitled".to_owned(), "Unknown artist".to_owned());
        assert_eq!(facts(&harness), defaults);
    }
    #[test]
    fn the_notefield_identifies_an_empty_chart_without_lanes() {
        let mut document =
            serde_json::to_value(charter_stepmania::demo::song().document().clone()).unwrap();
        document["charts"][0]["objects"] = serde_json::json!([]);
        document["charts"][0]["lanes"] = serde_json::Value::Null;
        let mut app = Editor::new(&[]).with_settings(Settings {
            song_panel: false,
            ..Settings::default()
        });
        app.answer(Answer::Opened {
            path: (Path::new("/songs/without-lanes.json")).to_path_buf(),
            bytes: serde_json::to_vec(&document).unwrap(),
        });
        let harness = window(app);
        assert!(harness.query_by_label("no lanes").is_some());
    }
    #[test]
    fn a_new_song_asks_for_audio_until_a_file_is_dropped_on_it() {
        let mut harness = created();
        assert!(no_audio(&harness));
        drop_file(&mut harness, "/music/track.ogg");
        assert!(!no_audio(&harness));
        assert_eq!(audio(&harness), "track.ogg");
        assert_eq!(harness.state().title(), "*Untitled.json - charter");
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        assert!(no_audio(&harness));
    }
    #[test]
    fn audio_that_could_not_be_copied_says_why() {
        let mut harness = created();
        harness.state_mut().answer(Answer::AudioNotCopied {
            why: ("the disk is full").to_owned(),
        });
        harness.run();
        assert!(
            harness
                .query_by_label_contains("Audio not copied: the disk is full")
                .is_some()
        );
    }
    #[test]
    fn audio_dropped_with_no_song_open_starts_a_new_song_with_it() {
        let mut harness = window(Editor::new(GAMES));
        drop_keeping_requests(&mut harness, "/music/track.ogg");
        let draft = harness.state().activities.new_song();
        assert_eq!(
            draft.and_then(|draft| draft.audio()),
            Some(Path::new("/music/track.ogg"))
        );
        assert!(
            harness
                .state_mut()
                .take_requests()
                .contains(&Request::ReadTags {
                    file: PathBuf::from("/music/track.ogg"),
                })
        );
        assert!(harness.query_by_label_contains("Open or start").is_none());
    }
    #[test]
    fn audio_dropped_on_a_read_only_song_is_refused() {
        let mut harness = with_demo();
        drop_file(&mut harness, "/music/track.ogg");
        assert_eq!(audio(&harness), "demo.ogg");
        assert!(harness.query_by_label_contains("Refused").is_some());
    }
}
