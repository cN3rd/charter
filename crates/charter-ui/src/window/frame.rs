//! Per-frame egui integration and drawing.

use super::{
    AUDIO, Action, Answer, Direction, FfmpegOffer, Finding, Leaving, Loaded, LocalActivity, Modal,
    NO_AUDIO, Restoring, Song, Ui, Window, editable_lanes, file_name, import, keys, latency,
    minimap, new_song, notefield, panels, settings, shown_strip, style, timing_panel,
};

impl Window {
    /// Opens dropped chart files and assigns dropped audio files to the open song.
    pub(super) fn open_dropped(&mut self, session: &mut super::Session, ui: &Ui) {
        // Taken out of the input first, so no song is parsed while egui's context is locked.
        let dropped = ui.input(|input| input.raw.dropped_files.clone());
        for file in dropped {
            let path = file.path();
            let extension = path.extension().and_then(|extension| extension.to_str());
            if extension.is_some_and(|extension| AUDIO.contains(&extension.to_lowercase().as_str()))
            {
                self.answer(
                    session,
                    Answer::UsedAudio {
                        file: path.to_path_buf(),
                    },
                );
                continue;
            }
            let path = path.to_path_buf();
            let answer = match file.bytes() {
                Ok(bytes) => Answer::Opened { path, bytes },
                Err(error) => Answer::Refused {
                    path,
                    why: error,
                    not_found: false,
                },
            };
            self.answer(session, answer);
        }
    }
    /// Handle a one-shot button request emitted by the settings window.
    fn apply_settings_ask(&mut self, session: &mut super::Session, asked: settings::Asked) {
        match asked {
            settings::Asked::ChooseSnapshotFolder => {
                self.apply(session, Action::ChooseSnapshotFolder);
            }
            settings::Asked::ChooseFfmpeg => self.apply(session, Action::ChooseFfmpeg),
            settings::Asked::ChooseTracker(tracker) => {
                self.apply(session, Action::ChooseTracker(tracker));
            }
            settings::Asked::InstallFfmpeg => {
                if matches!(&self.tools.ffmpeg, settings::FfmpegStatus::Missing) {
                    self.activities.set_open(LocalActivity::Ffmpeg, true);
                }
            }
            settings::Asked::InstallTracker(tracker) => {
                if matches!(self.tools.tracker(tracker), settings::BinaryStatus::Missing) {
                    self.activities
                        .set_open(LocalActivity::InstallTracker(tracker), true);
                }
            }
            settings::Asked::Calibrate => self.calibration.set_open(true),
            settings::Asked::Preview(preview_kit) => {
                let clicks = (0..4_u8).map(|beat| {
                    let tone = if beat == 0 {
                        charter_audio::Tone::Accent(preview_kit)
                    } else {
                        charter_audio::Tone::Beat(preview_kit)
                    };
                    (f64::from(beat) * 0.5, tone)
                });
                self.apply(session, Action::Preview(clicks.collect()));
            }
        }
    }

    /// Draws modal questions and answers their choices.
    #[expect(
        clippy::too_many_lines,
        reason = "one coordinated match draws every modal question"
    )]
    pub(super) fn dialogs(&mut self, session: &mut super::Session, ui: &Ui) {
        self.sync_draft_audio(session);
        if session.files().choosing().is_none() {
            self.activities.finish_format();
        }
        match self.modal(session) {
            Some(Modal::Local(LocalActivity::Ffmpeg)) => {
                if let Some(answer) = panels::ask_to_install_ffmpeg(ui, &self.ffmpeg_help) {
                    self.activities.set_open(LocalActivity::Ffmpeg, false);
                    if answer == panels::FfmpegAnswer::CopyCommand
                        && let FfmpegOffer::Command(command) = &self.ffmpeg_help.offer
                    {
                        ui.ctx().copy_text(command.clone());
                    }
                    if answer == panels::FfmpegAnswer::Download
                        && matches!(&self.tools.ffmpeg, settings::FfmpegStatus::Missing)
                    {
                        self.apply(session, Action::InstallFfmpeg);
                        self.ffmpeg_progress(0.0);
                    }
                }
            }
            Some(Modal::Local(LocalActivity::InstallTracker(tracker))) => {
                if let Some(answer) =
                    panels::ask_to_install_tracker(ui, tracker, self.tracker_help(tracker))
                {
                    self.activities
                        .set_open(LocalActivity::InstallTracker(tracker), false);
                    if answer == panels::FfmpegAnswer::Download
                        && matches!(self.tools.tracker(tracker), settings::BinaryStatus::Missing)
                    {
                        self.apply(session, Action::InstallTracker(tracker));
                        self.tracker_progress(tracker, 0.0);
                    }
                }
            }
            Some(Modal::Question(charter_session::Question::NewSong)) => {
                if let Some(draft) = self.activities.new_song_mut() {
                    match new_song::show(ui, session.plugins(), draft, session.no_drops()) {
                        Some(new_song::Answer::Create { plugin, song }) => {
                            self.apply(
                                session,
                                Action::CreateSong {
                                    ruleset: plugin.id().to_owned(),
                                    song,
                                },
                            );
                            self.activities.new_song_error(session.message());
                        }
                        Some(new_song::Answer::ChooseAudio) => {
                            self.apply(session, Action::ChooseAudio);
                        }
                        Some(new_song::Answer::Cancel) => {
                            self.activities.finish_new_song();
                            self.apply(session, Action::CancelNewSong);
                        }
                        None => {}
                    }
                }
            }
            Some(Modal::Question(charter_session::Question::OfferTags)) => {
                if let Some(offered) = session.files().offer()
                    && let Some(answer) =
                        panels::offer_tags(ui, offered.title.as_deref(), offered.artist.as_deref())
                {
                    match answer {
                        panels::OfferTags::Import => {
                            self.apply(session, Action::AcceptTags);
                            self.sync_draft_tags(session);
                        }
                        panels::OfferTags::KeepMine => self.apply(session, Action::DismissTags),
                    }
                }
            }
            Some(Modal::Question(charter_session::Question::Restore)) => {
                if let Some(Restoring { path, song, .. }) = session.files().restoring()
                    && let Some(restore) =
                        panels::ask_to_restore(ui, &file_name(path.as_deref(), song))
                {
                    self.answer_restore(session, restore);
                }
            }
            Some(Modal::Question(charter_session::Question::SaveChanges)) => {
                let name = session.song().map(|song| Self::file_name(session, song));
                if let Some(answer) = panels::ask_to_save(ui, name.as_deref().unwrap_or_default()) {
                    self.answer_save_changes(session, answer);
                }
            }
            Some(Modal::Question(charter_session::Question::ChooseFormat { importing, id })) => {
                self.choose_format(session, ui, id, importing);
            }
            Some(Modal::Question(charter_session::Question::ReviewFoundTiming)) => {
                self.review_found_timing(session, ui);
            }
            Some(Modal::Question(charter_session::Question::DownloadWeights)) => {
                let assets = match session.search().phase() {
                    Finding::Asking(assets) => assets,
                    Finding::Idle
                    | Finding::Downloading(..)
                    | Finding::NoGpu
                    | Finding::Running(_)
                    | Finding::Review => charter_session::TimingAssets::Weights,
                };
                if let Some(download) =
                    panels::ask_to_download_weights(ui, session.search().tracker(), assets)
                {
                    self.apply(
                        session,
                        Action::AnswerWeights(download == panels::DownloadWeights::Download),
                    );
                }
            }
            Some(Modal::Question(charter_session::Question::RunOnCpu)) => {
                if let Some(on_cpu) = panels::ask_to_run_on_cpu(ui) {
                    self.apply(session, Action::AnswerCpu(on_cpu == panels::RunOnCpu::Run));
                }
            }
            Some(Modal::Local(LocalActivity::ResetTiming)) => {
                if let Some(answer) = panels::ask_to_reset_timing(ui) {
                    self.activities.set_open(LocalActivity::ResetTiming, false);
                    if answer == panels::ResetTiming::Reset {
                        self.apply(session, Action::ResetTiming);
                    }
                }
            }
            Some(Modal::Local(
                LocalActivity::Settings | LocalActivity::Shortcuts | LocalActivity::About,
            ))
            | None => {}
        }
    }
    /// Filters raw key actions through focused text fields, modals and the timing window.
    pub(super) fn keyboard(&mut self, session: &super::Session, ui: &Ui) -> Vec<Action> {
        let lanes = if self.calibration.is_open() {
            0
        } else {
            session.song().map_or(0, editable_lanes)
        };
        let mut empty_keys = keys::LaneKeys::default();
        let lane_keys = self
            .open
            .as_mut()
            .map_or(&mut empty_keys, |open| &mut open.typing.lane_keys);
        let asked = ui.input(|input| keys::key_actions(input, lanes, lane_keys));
        // A focused widget or a question takes the keyboard, but a lane key coming up still ends
        // its chord.
        let asking = self
            .active_activities(session)
            .any(|activity| activity.takes_keyboard());
        // A button that Tab focused wants no letters, so only a text field counts.
        let typing = ui
            .ctx()
            .memory(egui::Memory::focused)
            .is_some_and(|id| egui::text_edit::TextEditState::load(ui.ctx(), id).is_some());
        // The timing window, once clicked, takes the keys it has a use for; undo and redo still
        // reach the song.
        let timing = self.sync.has_keyboard();
        let history = |action: &Action| matches!(action, Action::Undo | Action::Redo);
        let ends_a_chord =
            |action: &Action| matches!(action, Action::LaneUp(_) | Action::LanesReleased);
        // Commands a text field has no use for of its own still work while one has the keyboard.
        let global = |action: &Action| {
            matches!(
                action,
                Action::Save
                    | Action::SaveAs
                    | Action::Open
                    | Action::NewSong
                    | Action::Settings
                    | Action::CancelTiming
                    | Action::ToggleSync
                    | Action::Help
            )
        };
        asked
            .into_iter()
            .filter(|action| {
                let open = if typing {
                    global(action)
                } else if timing {
                    global(action) || history(action)
                } else {
                    true
                };
                ends_a_chord(action) || !asking && open
            })
            .collect()
    }
    /// Draws one editor frame and applies the actions its controls produce.
    #[expect(clippy::too_many_lines, reason = "one frame, panels in drawing order")]
    pub fn ui(&mut self, ui: &mut Ui, session: &mut super::Session) {
        style::apply(ui.ctx(), &self.fallback_fonts);
        self.frame_time = ui.input(|input| input.time);
        let scale = session.settings().scale.factor();
        if (ui.ctx().zoom_factor() - scale).abs() > f32::EPSILON {
            ui.ctx().set_zoom_factor(scale);
        }
        if session.files().leaving() == Leaving::Now {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            self.apply(session, Action::CloseSent);
        }
        if ui.input(|input| input.viewport().close_requested())
            && session.files().leaving() == Leaving::Staying
        {
            self.apply(session, Action::CloseRequested);
            if session.files().leaving() == Leaving::Staying {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        }
        self.dialogs(session, ui);
        self.open_dropped(session, ui);
        self.sync_song_view(session);
        self.apply(session, Action::CheckAudio);
        let mut actions = self.keyboard(session, ui);
        let song = session.song();
        let audio_state = self.audio_state(session);
        let mut dismissed = false;
        let playing = session.playback().is_playing();
        egui::Panel::top("menu")
            .frame(style::chrome())
            .show_separator_line(false)
            .show(ui, |ui| {
                let importable = import::offered(session.plugins());
                let audio_ready = session
                    .opened()
                    .and_then(|open| open.editing.audio_file())
                    .is_some();
                let searching = session.search().phase() != Finding::Idle;
                let recent = &session.settings().recent;
                let formats = (
                    Self::songs_importable(session),
                    Self::song_exportable(session),
                );
                let document =
                    song.map(|open| (Self::file_name(session, open), open.is_modified()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some((name, modified)) = document {
                        panels::document_title(ui, &name, modified);
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 18.0;
                        style::wordmark(ui);
                        // Menu titles in the secondary grey, brightening under the pointer.
                        ui.visuals_mut().widgets.inactive.fg_stroke.color = style::WEAK_TEXT;
                        panels::menu_bar(
                            ui,
                            (song, recent),
                            (
                                playing,
                                importable,
                                (audio_ready, searching),
                                session.settings().colour_notes_by_layer,
                            ),
                            formats,
                            &mut actions,
                        );
                    });
                });
            });
        let sounds = (
            session.settings().metronome,
            (
                session.settings().note_ticks,
                session.settings().tuned_lanes,
                session.settings().waveform && session.settings().frequencies,
            ),
            session.settings().volumes,
        );
        let view = (
            self.open
                .as_ref()
                .map_or_else(notefield::Zoom::default, |open| open.zoom),
            session.playback().rate(),
            session.playback().is_playing(),
            session.settings().song_panel,
        );
        // The songs page stands in for the transport while no song is open.
        if session.song().is_some() {
            egui::Panel::top("transport")
                .frame(style::toolbar())
                .exact_size(style::TRANSPORT_HEIGHT + 20.0)
                .show(ui, |ui| {
                    let lanes = (
                        session.settings().lane_width,
                        self.open
                            .as_ref()
                            .map_or(0.0, |open| open.notefield.lane_width()),
                    );
                    panels::transport_bar(ui, session.song(), view, sounds, lanes, &mut actions);
                });
        }
        // The songs page has no status of its own beyond a download in progress.
        let status = session.song().is_some() || self.tools.downloading_label().is_some();
        if status {
            egui::Panel::bottom("status")
                .frame(style::chrome())
                .show(ui, |ui| {
                    panels::status_bar(
                        ui,
                        session.song(),
                        (&audio_state, session.playback().is_playing()),
                        self.tools
                            .downloading_label()
                            .is_some()
                            .then_some(audio_state.as_str()),
                        &mut actions,
                    );
                });
        }
        if let Some(text) = session.take_clipboard_text() {
            ui.ctx().copy_text(text);
        }
        if let (Some(open), Some(panel_song)) = (
            self.open.as_mut().filter(|_| session.settings().song_panel),
            session.song(),
        ) {
            let artwork = session
                .artwork_display()
                .map(|display| open.artwork.current.shown(ui.ctx(), display));
            let timing = &mut open.timing_drafts;
            let facts = &mut open.song_drafts;
            let section = &mut open.section_draft;
            let refused = egui::Panel::left("song")
                .frame(style::panel())
                .default_size(300.0)
                .show(ui, |ui| {
                    style::solid_scroll_bars(ui);
                    egui::ScrollArea::vertical()
                        .show(ui, |ui| {
                            let named =
                                panels::song_panel(ui, panel_song, (facts, artwork), &mut actions);
                            let refused =
                                timing_panel::section(ui, panel_song, timing, &mut actions);
                            let refused = named.or(refused);
                            panels::markers(ui, panel_song, section, &mut actions);
                            panels::details(ui, panel_song);
                            refused
                        })
                        .inner
                })
                .inner;
            if let Some(why) = refused {
                self.apply(session, Action::Message(why));
            }
        }
        let centre = if session.song().is_some() {
            style::canvas()
        } else {
            egui::Frame::new().fill(style::CANVAS)
        };
        egui::CentralPanel::default().frame(centre).show(ui, |ui| {
            if let Some(message) = session.message() {
                // Over the canvas rather than in its layout, so the notefield never moves
                // under a drag when a message comes or goes.
                dismissed = panels::toast(ui, message);
            }
            if let Some(why) = session.song().and_then(Song::read_only) {
                panels::read_only(ui, why);
            }
            if let Some(open_song) = session.song().filter(|open_song| {
                open_song.document().document().metadata.audio.as_str() == NO_AUDIO
            }) {
                panels::no_audio(
                    ui,
                    session.no_drops(),
                    open_song.read_only().is_none(),
                    &mut actions,
                );
            }
            let file = session.audio_file();
            let length = match Self::loaded(session) {
                Some(Loaded::Ready(seconds)) => Some(*seconds),
                _ => None,
            };
            if let (Some(open), Some(active_song)) = (&mut self.open, session.song()) {
                let shown = notefield::Shown {
                    zoom: open.zoom,
                    direction: session.settings().direction,
                    strip: shown_strip(
                        session.settings(),
                        session.analysis().waveform.as_ref(),
                        self.spectrum.as_mut(),
                        file.as_deref(),
                    ),
                    colour_notes_by_layer: session.settings().colour_notes_by_layer,
                    lane_width: session
                        .settings()
                        .lane_width
                        .and_then(|width| u16::try_from(width.get()).ok())
                        .map(f32::from),
                };
                let map = session.settings().minimap && active_song.chart().is_some();
                let reversed = session.settings().direction == Direction::Down;
                let notefield = &mut open.notefield;
                style::stage().show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    let whole = ui.available_rect_before_wrap();
                    let (field, beside) = if map {
                        let gap = minimap::WIDTH + 8.0;
                        let (field, beside) = whole.split_left_right_at_x(whole.right() - gap);
                        (field, Some(beside.with_min_x(beside.left() + 8.0)))
                    } else {
                        (whole, None)
                    };
                    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(field));
                    let visible =
                        notefield::show(&mut inner, active_song, shown, notefield, &mut actions);
                    if let (Some(beside), Some(visible)) = (beside, visible) {
                        minimap::show(
                            ui,
                            beside,
                            active_song,
                            (visible, length, reversed),
                            &mut actions,
                        );
                    }
                    ui.allocate_rect(whole, egui::Sense::hover());
                });
            } else {
                let recent = &session.settings().recent;
                let games: Vec<_> = session
                    .plugins()
                    .iter()
                    .filter(|plugin| !plugin.song_formats().is_empty())
                    .map(|plugin| plugin.name())
                    .collect();
                panels::empty(
                    ui,
                    (session.no_drops(), &games, recent),
                    session.recent_looks(),
                    &mut actions,
                );
            }
        });
        let mut settings = session.settings().clone();
        let mut settings_open = self.activities.is_open(LocalActivity::Settings);
        let asked = settings::show(
            ui.ctx(),
            &mut settings,
            &mut settings_open,
            session
                .files()
                .data_folder()
                .map(std::path::PathBuf::as_path),
            &self.tools,
        );
        self.activities
            .set_open(LocalActivity::Settings, settings_open);
        if &settings != session.settings() {
            self.apply(session, Action::ReplaceSettings(Box::new(settings)));
        }
        if let Some(asked) = asked {
            self.apply_settings_ask(session, asked);
        }
        let kit = session.settings().metronome_sound;
        let time = (self.frame_time, kit, Self::calibration_beat(session));
        let mut calibration_settings = session.settings().clone();
        let preview = latency::show(
            ui.ctx(),
            &mut self.calibration,
            time,
            &mut calibration_settings,
        );
        if &calibration_settings != session.settings() {
            self.apply(
                session,
                Action::ReplaceSettings(Box::new(calibration_settings)),
            );
        }
        if let Some(clicks) = preview {
            self.apply(session, Action::Preview(clicks));
        }
        import::show(
            ui.ctx(),
            session.song(),
            session.plugins(),
            &mut self.import,
            &mut actions,
        );
        // The timing window must also see closed frames to release a held momentary mute.
        {
            // The timing window shows the audio whether or not the notefield's waveform is on.
            let file = session.audio_file();
            let peaks = session
                .analysis()
                .waveform
                .as_ref()
                .filter(|analysis| Some(analysis.file.as_path()) == file.as_deref())
                .map(|analysis| analysis.value.as_ref());
            let onsets = session
                .analysis()
                .onsets
                .as_ref()
                .filter(|analysis| Some(analysis.file.as_path()) == file.as_deref())
                .map_or(&[][..], |analysis| analysis.value.as_ref());
            let inputs = charter_timing::Inputs {
                song: session.song(),
                generation: session.generation(),
                peaks,
                onsets,
                playing: session.playback().is_playing(),
                latency_ms: session.settings().audio_latency_ms.ms(),
            };
            let mut commands = Vec::new();
            charter_timing::show(ui.ctx(), inputs, &mut self.sync, &mut commands);
            for command in commands {
                match command {
                    charter_timing::Command::Edit(edit) => actions.push(Action::Timing(edit)),
                    charter_timing::Command::PlayFrom(tick) => {
                        actions.push(Action::JumpTo(tick));
                        if !session.playback().is_playing() {
                            actions.push(Action::TogglePlay);
                        }
                    }
                    charter_timing::Command::Audition(from) => actions.push(Action::Audition(from)),
                    charter_timing::Command::TogglePlay => actions.push(Action::TogglePlay),
                    charter_timing::Command::Loop { from, to } => {
                        actions.push(Action::Loop { from, to });
                    }
                    charter_timing::Command::ToggleRate => actions.push(Action::ToggleRate),
                    charter_timing::Command::ToggleMetronome => {
                        actions.push(Action::ToggleMetronome);
                    }
                    charter_timing::Command::MuteMetronome(muted) => {
                        actions.push(Action::MuteMetronome(muted));
                    }
                }
            }
        }
        if dismissed {
            self.apply(session, Action::DismissMessage);
        }
        let mut shortcuts = self.activities.is_open(LocalActivity::Shortcuts);
        panels::shortcuts(ui.ctx(), &mut shortcuts, &mut self.help_filter);
        self.activities
            .set_open(LocalActivity::Shortcuts, shortcuts);
        let mut about = self.activities.is_open(LocalActivity::About);
        panels::about(ui.ctx(), &mut about);
        self.activities.set_open(LocalActivity::About, about);
        let before = session.song().map(Song::cursor);
        for action in actions {
            self.apply(session, action);
        }
        session.update(Action::EndFrame {
            cursor_before: before,
            pointer_down: ui.input(|input| input.pointer.any_down()),
        });
        let title = self.title(session);
        if title != self.shown_title {
            self.shown_title.clone_from(&title);
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Title(title));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::window::test_support::*;

    #[test]
    fn renaming_a_layer_during_playback_keeps_the_song_panel_width() {
        let mut harness = playable();
        space(&mut harness);
        assert!(harness.state().is_playing());
        let width = |shown: &Harness<'_, Editor>| {
            shown
                .get_by_label_contains("Layer row Layer 0")
                .rect()
                .width()
        };
        let before = width(&harness);
        harness.get_by_label("Layer Layer 0").click_secondary();
        harness.run();
        harness.get_by_label("Rename").click();
        harness.run();
        harness
            .get_by_role_and_label(Role::TextInput, "Rename Layer 0")
            .focus();
        harness.step();
        harness
            .get_by_role_and_label(Role::TextInput, "Rename Layer 0")
            .type_text(" a longer layer name while the song keeps playing");
        for frame in 1..=12 {
            harness
                .state_mut()
                .answer(Answer::Playhead(f64::from(frame) * 0.1));
            harness.step();
        }
        let after = width(&harness);
        assert!(
            (after - before).abs() < 1.0,
            "panel grew from {before} to {after}"
        );
        assert!(
            harness
                .get_by_role_and_label(Role::TextInput, "Rename Layer 0")
                .value()
                .unwrap()
                .contains("longer layer name")
        );
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert!(
            harness.state().song().unwrap().layers()[0]
                .name
                .contains("longer layer name")
        );
        assert!((width(&harness) - before).abs() < 1.0);
    }

    #[test]
    fn the_notefield_grid_follows_snap_instead_of_a_saved_grid_density() {
        let mut app =
            Editor::new(PLUGINS).with_settings(Settings::from_kept(r#"{"snap":16,"grid":32}"#));
        app.answer(Answer::Opened {
            path: PathBuf::from("four.json"),
            bytes: four_taps(),
        });
        let mut harness = window(app);
        for (key, next, between) in [
            (None, 240, 120),
            (Some(egui::Key::ArrowRight), 160, 80),
            (Some(egui::Key::ArrowLeft), 240, 120),
            (Some(egui::Key::ArrowLeft), 320, 160),
        ] {
            harness.state_mut().apply(Action::JumpTo(Tick::new(0)));
            if let Some(key) = key {
                harness.key_press(key);
            }
            harness.key_press(egui::Key::ArrowDown);
            harness.run();
            assert_eq!(harness.state().song().unwrap().cursor(), Tick::new(next));
            let line_at = |tick| {
                let y = spot(&harness, 0, tick, 0.0).y;
                harness.output().shapes.iter().any(|shape| {
                    matches!(&shape.shape,
                        egui::Shape::Path(path)
                            if path.stroke.color
                                == egui::epaint::ColorMode::Solid(style::SIXTEENTH_LINE)
                                && path.points.len() == 2
                                && (path.points[0].y - y).abs() < 1.0
                                && (path.points[1].y - y).abs() < 1.0
                    )
                })
            };
            assert!(line_at(next), "missing snap line at {next}");
            assert!(
                !line_at(between),
                "extra grid line between snaps at {between}"
            );
        }
    }

    #[test]
    fn a_pending_file_question_precedes_reset_without_losing_the_reset() {
        let mut harness = edited_four_taps();
        harness.state_mut().apply(Action::AskResetTiming);
        harness.state_mut().apply(Action::CloseRequested);
        harness.run();
        assert!(harness.query_by_label_contains("Save changes to").is_some());
        assert!(harness.query_by_label("Reset the timing?").is_none());
        harness.get_by_label("Cancel").click();
        harness.run();
        assert!(harness.query_by_label("Reset the timing?").is_some());
    }

    #[test]
    fn ctrl_minus_zooms_out_where_the_layout_puts_minus_on_a_digit_key() {
        let mut harness = editable_demo();
        let command = egui::Modifiers::COMMAND;
        harness.event(egui::Event::ModifiersChanged(command));
        harness.event(keyboard(
            egui::Key::Minus,
            egui::Key::Num6,
            Press::Down,
            command,
        ));
        harness.run();
        assert!(harness.query_by_label("Zoom 80%").is_some());
    }
    #[test]
    fn dragging_a_lane_keys_edge_widens_every_lane_and_a_double_click_restores_auto() {
        let mut harness = editable_demo();
        let before = field(&harness);
        let first = before.columns.span(LaneIndex::new(0), LaneCount::ONE);
        let edge = egui::pos2(first.max, before.head_y());
        drag(
            &mut harness,
            edge,
            edge + egui::vec2(40.0, 0.0),
            egui::Modifiers::NONE,
        );
        let widened = harness
            .state()
            .settings()
            .lane_width
            .map(charter_session::LaneWidth::get);
        let expected = (first.span() + 40.0).round();
        assert!(
            widened.is_some_and(|width| (f64::from(width) - f64::from(expected)).abs() <= 1.0),
            "{widened:?} after dragging a {}-point lane 40 points",
            first.span()
        );
        let after = field(&harness);
        let edge_now = egui::pos2(
            after.columns.span(LaneIndex::new(0), LaneCount::ONE).max,
            after.head_y(),
        );
        harness
            .ctx
            .options_mut(|options| options.input_options.max_double_click_delay = 2.0);
        for _ in 0..2 {
            click(&mut harness, edge_now, egui::Modifiers::NONE);
        }
        assert_eq!(harness.state().settings().lane_width, None);
    }

    #[test]
    fn the_song_panel_folds_away_and_comes_back() {
        let mut harness = editable_demo();
        assert!(harness.query_by_label("Verse").is_some());
        harness.get_by_label("Show the song panel").click();
        harness.run();
        assert!(harness.query_by_label("Verse").is_none());
        assert!(!harness.state().settings().song_panel);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Backslash);
        harness.run();
        assert!(harness.query_by_label("Verse").is_some());
        harness.get_by_label("View").click();
        harness.run();
        harness.get_by_label_contains("Song panel").click();
        harness.run();
        assert!(harness.query_by_label("Verse").is_none());
    }
    #[test]
    fn the_settings_window_closes_from_its_own_button() {
        let mut harness = editable_demo();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
        harness.run();
        harness.get_by_label("Close settings").click();
        harness.run();
        assert!(harness.query_all_by_label("Settings").next().is_none());
    }

    #[test]
    fn choosing_ffmpeg_from_settings_keeps_the_hosts_selected_path() {
        let mut harness = editable_demo();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
        harness.run();
        harness.get_by_label("Sounds").click();
        harness.run();
        harness.get_by_label("Choose FFmpeg").scroll_to_me();
        harness.run();
        harness.get_by_label("Choose FFmpeg").click();
        harness.run();
        assert_eq!(harness.state_mut().take_requests(), [Request::ChooseFfmpeg]);
        harness.state_mut().answer(Answer::UsedFfmpegPath {
            path: "/tools/ffmpeg".into(),
        });
        harness.run();
        assert_eq!(harness.state().settings().ffmpeg_path, "/tools/ffmpeg");
    }

    #[test]
    fn settings_show_where_the_host_found_ffmpeg_or_that_it_is_missing() {
        let mut harness = window(Editor::new(PLUGINS));
        harness.state_mut().answer(Answer::FfmpegFound {
            binary: Some("/tools/ffmpeg".into()),
        });
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
        harness.run();
        harness.get_by_label("Sounds").click();
        harness.run();
        harness.get_by_label("FFmpeg binary").scroll_to_me();
        harness.run();
        assert!(harness.query_by_label("Found: /tools/ffmpeg").is_some());
        harness
            .state_mut()
            .answer(Answer::FfmpegFound { binary: None });
        harness.run();
        assert!(
            harness
                .query_by_label("FFmpeg not found at the configured path or on the PATH.")
                .is_some()
        );
    }

    #[test]
    fn choosing_and_probing_tracker_binaries_update_settings_and_status() {
        let mut harness = editable_demo();
        harness.state_mut().answer(Answer::TrackerFound {
            tracker: Tracker::BeatThis,
            binary: Some("/tools/beatthis-cli".into()),
        });
        harness.state_mut().answer(Answer::TrackerFound {
            tracker: Tracker::Mapperatorinator,
            binary: None,
        });
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
        harness.run();
        harness.get_by_label("Sounds").click();
        harness.run();
        harness.get_by_label("Choose Beat This!").scroll_to_me();
        harness.run();
        assert!(
            harness
                .query_by_label("Found: /tools/beatthis-cli")
                .is_some()
        );
        harness.get_by_label("Choose Beat This!").click();
        harness.run();
        assert_eq!(
            harness.state_mut().take_requests(),
            [Request::ChooseTracker {
                tracker: Tracker::BeatThis,
            }]
        );
        harness.state_mut().answer(Answer::UsedTrackerPath {
            tracker: Tracker::BeatThis,
            path: "/custom/beatthis-cli".into(),
        });
        harness.run();
        assert_eq!(
            harness.state().settings().beatthis_path,
            "/custom/beatthis-cli"
        );
        harness
            .get_by_label("Choose Mapperatorinator")
            .scroll_to_me();
        harness.run();
        assert!(
            harness
                .query_by_label(
                    "Mapperatorinator not found at the configured path, beside charter, or on the PATH."
                )
                .is_some()
        );
    }

    #[test]
    fn installing_a_missing_tracker_from_settings_shows_progress_and_saves_its_path() {
        let mut app = Editor::new(PLUGINS).with_tracker_help(
            TrackerHelp {
                text: "Download beatthis-cli from github.com/cN3rd/beatthis-cli?".into(),
                downloadable: true,
            },
            TrackerHelp::default(),
        );
        app.answer(Answer::TrackerFound {
            tracker: Tracker::BeatThis,
            binary: None,
        });
        let mut harness = window(app);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
        harness.run();
        harness.get_by_label("Sounds").click();
        harness.run();
        harness.get_by_label("Install Beat This!").scroll_to_me();
        harness.run();
        harness.get_by_label("Install Beat This!").click();
        harness.run();
        assert!(harness.query_by_label("Install beatthis-cli?").is_some());
        harness.get_by_label("Download").click();
        harness.run();
        assert!(matches!(
            harness.state_mut().take_requests().as_slice(),
            [Request::InstallTracker {
                tracker: Tracker::BeatThis,
                ..
            }]
        ));
        harness
            .state_mut()
            .answer_tracker_install(Tracker::BeatThis, InstallJob::Progress(0.42));
        harness.run();
        assert_eq!(
            harness
                .query_all_by_label("Downloading beatthis-cli, 42%")
                .count(),
            2
        );
        harness.state_mut().answer_tracker_install(
            Tracker::BeatThis,
            InstallJob::Installed {
                path: "/data/beatthis-cli/beatthis-cli".into(),
            },
        );
        harness.run();
        assert_eq!(
            harness.state().settings().beatthis_path,
            "/data/beatthis-cli/beatthis-cli"
        );
        assert_eq!(
            harness
                .query_all_by_label("Downloading beatthis-cli, 42%")
                .count(),
            0
        );
    }

    #[test]
    fn missing_ffmpeg_is_offered_once_even_when_the_user_declines() {
        let mut first = Editor::new(PLUGINS).with_ffmpeg_help(FfmpegHelp {
            text: String::new(),
            offer: FfmpegOffer::Command("sudo apt install ffmpeg".into()),
        });
        first.answer(Answer::FfmpegFound { binary: None });
        let mut harness = window(first);
        assert!(harness.query_by_label("Install ffmpeg?").is_some());
        harness.get_by_label("Not now").click();
        harness.run();
        assert!(harness.query_by_label("Install ffmpeg?").is_none());

        let kept = harness.state().settings().to_kept();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&kept).unwrap()["ffmpeg_offered"],
            true
        );
        let mut next = Editor::new(PLUGINS)
            .with_settings(Settings::from_kept(&kept))
            .with_ffmpeg_help(FfmpegHelp {
                text: String::new(),
                offer: FfmpegOffer::Command("sudo apt install ffmpeg".into()),
            });
        next.answer(Answer::FfmpegFound { binary: None });
        let next_harness = window(next);
        assert!(next_harness.query_by_label("Install ffmpeg?").is_none());
    }

    #[test]
    fn settings_offer_ffmpeg_help_again_only_while_no_binary_runs() {
        let settings = Settings {
            ffmpeg_offered: true,
            ..Settings::default()
        };
        let mut app = Editor::new(PLUGINS)
            .with_settings(settings)
            .with_ffmpeg_help(FfmpegHelp {
                text: String::new(),
                offer: FfmpegOffer::Command("sudo apt install ffmpeg".into()),
            });
        app.answer(Answer::FfmpegFound { binary: None });
        let mut harness = window(app);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
        harness.run();
        harness.get_by_label("Sounds").click();
        harness.run();
        harness.get_by_label("Install help").scroll_to_me();
        harness.run();
        harness.get_by_label("Install help").click();
        harness.run();
        assert!(harness.query_by_label("Install ffmpeg?").is_some());
        harness.get_by_label("Not now").click();
        harness.run();

        harness.state_mut().answer(Answer::FfmpegFound {
            binary: Some("/usr/bin/ffmpeg".into()),
        });
        harness.run();
        harness.get_by_label("Install help").click();
        harness.run();
        assert!(harness.query_by_label("Install ffmpeg?").is_none());
    }

    #[test]
    fn linux_install_command_button_copies_the_exact_command() {
        let mut app = Editor::new(PLUGINS).with_ffmpeg_help(FfmpegHelp {
            text: String::new(),
            offer: FfmpegOffer::Command("sudo apt install ffmpeg".into()),
        });
        app.answer(Answer::FfmpegFound { binary: None });
        let mut harness = window(app);
        let at = harness.get_by_label("Copy command").rect().center();
        harness.hover_at(at);
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            harness.step();
        }
        assert!(harness.output().platform_output.commands.iter().any(|command| {
            matches!(command, egui::OutputCommand::CopyText(text) if text == "sudo apt install ffmpeg")
        }));
    }

    #[test]
    fn ffmpeg_download_progress_is_visible_without_an_open_song() {
        let mut app = Editor::new(PLUGINS).with_ffmpeg_help(FfmpegHelp {
            text: String::new(),
            offer: FfmpegOffer::Download,
        });
        app.answer(Answer::FfmpegFound { binary: None });
        let mut harness = window(app);
        harness.get_by_label("Download").click();
        harness.run();
        assert!(matches!(
            harness.state_mut().take_requests().as_slice(),
            [Request::InstallFfmpeg { .. }]
        ));
        harness.state_mut().ffmpeg_progress(0.42);
        harness.run();
        assert!(harness.query_by_label("Downloading ffmpeg, 42%").is_some());
    }

    #[test]
    fn an_ffmpeg_download_failure_is_shown_and_install_help_can_be_retried() {
        let mut app = Editor::new(PLUGINS).with_ffmpeg_help(FfmpegHelp {
            text: String::new(),
            offer: FfmpegOffer::Download,
        });
        app.answer(Answer::FfmpegFound { binary: None });
        let mut harness = window(app);
        harness.get_by_label("Download").click();
        harness.run();
        harness.state_mut().ffmpeg_progress(0.8);
        harness.state_mut().answer_ffmpeg(InstallJob::Failed {
            why: "checksum mismatch".into(),
        });
        harness.run();
        assert!(
            harness
                .query_by_label_contains("ffmpeg did not install: checksum mismatch")
                .is_some()
        );
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
        harness.run();
        harness.get_by_label("Sounds").click();
        harness.run();
        harness.get_by_label("Install help").scroll_to_me();
        harness.run();
        harness.get_by_label("Install help").click();
        harness.run();
        assert!(harness.query_by_label("Install ffmpeg?").is_some());
    }

    #[test]
    fn a_downloaded_binary_becomes_the_configured_path() {
        let mut app = Editor::new(PLUGINS).with_ffmpeg_help(FfmpegHelp {
            text: String::new(),
            offer: FfmpegOffer::Download,
        });
        app.answer(Answer::FfmpegFound { binary: None });
        let mut harness = window(app);
        harness.state_mut().apply(Action::InstallFfmpeg);
        harness.state_mut().ffmpeg_progress(1.0);
        harness.state_mut().answer_ffmpeg(InstallJob::Installed {
            path: "/data/ffmpeg/ffmpeg".into(),
        });
        harness.run();
        assert_eq!(
            harness.state().settings().ffmpeg_path,
            "/data/ffmpeg/ffmpeg"
        );
        assert!(harness.query_by_label("Downloading ffmpeg, 100%").is_none());
    }

    #[test]
    fn the_interface_size_setting_scales_the_whole_window() {
        let settings = Settings {
            scale: 1.5.into(),
            ..Settings::default()
        };
        let harness = window(Editor::new(PLUGINS).with_settings(settings));
        assert!((harness.ctx.zoom_factor() - 1.5).abs() < f32::EPSILON);
    }
}
