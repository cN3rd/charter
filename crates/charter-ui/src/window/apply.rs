//! Action dispatch from panels, keys and gestures.

use super::{Action, PASTE_WAIT, PendingPaste, Window};
use charter_session::Outcome;

impl Window {
    /// Applies actions that affect the window state rather than the open song.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "this dispatcher handles only window-global actions; song actions are ignored here"
    )]
    pub(super) const fn apply_to_window(&mut self, action: &Action) {
        match *action {
            Action::Settings => self.settings_open = !self.settings_open,
            Action::Calibrate => self.calibration.set_open(true),
            Action::ToggleSync => self.sync.set_open(!self.sync.is_open()),
            Action::ShowSync => self.sync.set_open(true),
            Action::ShowImport => self.import.set_open(true),
            Action::Help => self.help.shortcuts = !self.help.shortcuts,
            Action::About => self.help.about = !self.help.about,
            Action::AskResetTiming => self.dialogs.resetting = true,
            _ => {}
        }
    }
    /// Applies one action, closing any open lane-key chord first when needed.
    pub(super) fn apply(&mut self, session: &mut super::Session, action: Action) {
        if matches!(action, Action::Paste(Some(_)))
            && let Some(open) = &mut self.open
        {
            open.pasting = None;
        }
        let grid = self.sync.grid().resolution;
        if session.timing_grid() != Some(grid) {
            session.update(Action::SetTimingGrid(grid));
        }
        let view_action = action.clone();
        let outcome = session.update(action);
        self.sync_file_view(session);
        self.apply_to_window(&view_action);
        match outcome {
            Outcome::PasteRequested => {
                if let Some(open) = &mut self.open {
                    open.pasting = Some(PendingPaste { wait: PASTE_WAIT });
                    self.request_paste = true;
                }
            }
            Outcome::LayerRenamed | Outcome::ChartOpened => {
                self.apply_layer_action(session, &view_action);
            }
            Outcome::TimingEdited(refusal) => {
                self.apply_timing_action(session, &view_action, refusal.as_ref());
            }
            Outcome::None
            | Outcome::SpectrumReady { .. }
            | Outcome::TimingFileRead(_)
            | Outcome::FfmpegFound { .. }
            | Outcome::FfmpegFailed
            | Outcome::FfmpegInstalled
            | Outcome::FfmpegProgress(_) => {}
        }
        self.apply_cursor_action(&view_action);
    }

    /// Applies a layer-stack action, returning whether it matched.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "this helper handles only layer actions and lets the next helper try the rest"
    )]
    fn apply_layer_action(&mut self, session: &super::Session, action: &Action) -> bool {
        let Some(open) = &mut self.open else {
            return false;
        };
        match action {
            Action::RenameLayer(index, _) => {
                if open
                    .song_drafts
                    .layer_name
                    .as_ref()
                    .is_some_and(|(editing, _)| editing == index)
                {
                    open.song_drafts.refocus_layer_name = session.failure().is_some();
                    if session.failure().is_none() {
                        open.song_drafts.layer_name = None;
                    }
                }
            }
            Action::OpenChart(_) => {
                open.typing.lane_keys = crate::keys::LaneKeys::default();
            }
            _ => return false,
        }
        true
    }

    /// Applies cursor, snap, lane-key and direct-placement actions.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "this helper handles only cursor and lane-key actions"
    )]
    fn apply_cursor_action(&mut self, action: &Action) -> bool {
        let Some(open) = &mut self.open else {
            return false;
        };
        match action {
            Action::ZoomBy(factor) => {
                open.zoom = open.zoom.by(*factor);
            }
            _ => return false,
        }
        true
    }

    /// Reacts to timing-window edits after the session has applied them.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "this helper handles only timing and jump actions"
    )]
    fn apply_timing_action(
        &mut self,
        session: &super::Session,
        action: &Action,
        refusal: Option<&charter_editor::Refusal>,
    ) -> bool {
        match action {
            Action::Timing(edit) => {
                if let Some(why) = refusal {
                    let now = self.frame_time;
                    if let Some(song) = session.song() {
                        self.sync.refused(edit, why, song.timing(), now);
                    }
                }
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::window::test_support::*;

    fn refused_layer_rename() -> Harness<'static, Editor> {
        let mut harness = editable_demo();
        harness.state_mut().apply(Action::AddLayer);
        harness.run();
        harness.get_by_label("Layer row Layer 1").click_secondary();
        harness.run();
        harness.get_by_label("Rename").click();
        harness.run();
        retype(&mut harness, "Rename Layer 1", "Layer 0");
        harness
    }

    #[test]
    fn a_refused_layer_rename_keeps_its_text_and_focus_for_correction() {
        let mut harness = refused_layer_rename();
        assert!(
            harness
                .state()
                .session
                .failure()
                .is_some_and(|why| why.contains("A layer named Layer 0 already exists"))
        );
        let field = harness.query_by_role_and_label(Role::TextInput, "Rename Layer 1");
        assert_eq!(
            field
                .as_ref()
                .and_then(egui_kittest::Node::value)
                .as_deref(),
            Some("Layer 0")
        );
        assert!(field.as_ref().unwrap().accesskit_node().is_focused());

        retype(&mut harness, "Rename Layer 1", "Percussion");
        assert_eq!(
            harness.state().song().unwrap().layers()[0].name,
            "Percussion"
        );
        assert!(harness.query_by_label("Layer Percussion").is_some());
    }

    #[test]
    fn escape_discards_a_refused_layer_rename_without_changing_the_song() {
        let mut harness = refused_layer_rename();
        assert_eq!(
            harness
                .get_by_role_and_label(Role::TextInput, "Rename Layer 1")
                .value()
                .as_deref(),
            Some("Layer 0")
        );
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(
            harness
                .query_by_role_and_label(Role::TextInput, "Rename Layer 1")
                .is_none()
        );
        assert_eq!(harness.state().song().unwrap().layers()[0].name, "Layer 1");
    }

    #[test]
    fn alt_digits_switch_layers_and_move_notes_without_placing_lane_taps() {
        let mut harness = editable_four_taps();
        harness.state_mut().apply(Action::AddLayer);
        let before = note_count(&harness);
        harness.key_press_modifiers(egui::Modifiers::ALT, egui::Key::Num2);
        harness.run();
        assert_eq!(
            harness.state().song().unwrap().active_layer(),
            LayerIndex::new(1)
        );
        assert!(harness.query_by_label("Layer 0").is_some());
        select_note(&mut harness, 3, 720);
        harness.key_press_modifiers(
            egui::Modifiers::ALT.plus(egui::Modifiers::SHIFT),
            egui::Key::Num1,
        );
        harness.run();
        let song = harness.state().song().unwrap();
        assert_eq!(song.layers()[0].notes, 1);
        assert_eq!(note_count(&harness), before);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        assert_eq!(harness.state().song().unwrap().layers()[0].notes, 0);
    }
    #[test]
    fn view_menu_toggles_the_persisted_layer_tint_setting() {
        let mut harness = editable_demo();
        assert!(!harness.state().settings().colour_notes_by_layer);
        harness.get_by_label("View").click();
        harness.run();
        harness.get_by_label("Colour notes by layer").click();
        harness.run();
        let settings = harness.state().settings();
        assert!(settings.colour_notes_by_layer);
        assert!(Settings::from_kept(&settings.to_kept()).colour_notes_by_layer);
    }
    #[test]
    fn hidden_or_locked_layers_contribute_no_notes_to_select_all() {
        for action in [
            Action::SetLayerView(LayerIndex::new(1), charter_core::LayerView::Hidden),
            Action::SetLayerLocked(LayerIndex::new(1), true),
        ] {
            let mut harness = editable_four_taps();
            harness.state_mut().apply(Action::AddLayer);
            harness.state_mut().apply(action);
            harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            harness.run();
            assert_eq!(harness.state().song().unwrap().selection().count(), 0);
        }
    }
    #[test]
    fn a_lane_key_places_a_tap_at_the_cursor_and_moves_on_a_snap() {
        let mut harness = editable_demo();
        harness.key_press(egui::Key::Num1);
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [0, 3]);
        assert!(cursor_shows(&harness, "0:0:240"));
    }
    #[test]
    fn lane_keys_held_together_place_a_chord_and_move_on_once_all_are_up() {
        let mut harness = editable_demo();
        harness.key_down(egui::Key::Num1);
        harness.key_down(egui::Key::Num2);
        harness.run();
        harness.key_up(egui::Key::Num1);
        harness.run();
        assert!(cursor_shows(&harness, "0:0:0"));
        harness.key_up(egui::Key::Num2);
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [0, 1, 3]);
        assert!(cursor_shows(&harness, "0:0:240"));
    }
    #[test]
    fn a_lane_key_tapped_twice_in_one_frame_places_two_notes_down_the_lane() {
        let mut harness = editable_demo();
        tap_in_one_frame(&mut harness, &[egui::Key::Num1, egui::Key::Num1]);
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [0, 3]);
        assert_eq!(lanes_at(&harness, 240), [0]);
        assert!(cursor_shows(&harness, "0:0:480"));
    }
    #[test]
    fn two_lane_keys_tapped_in_one_frame_make_a_stream_not_a_chord() {
        let mut harness = editable_demo();
        tap_in_one_frame(&mut harness, &[egui::Key::Num1, egui::Key::Num2]);
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [0, 3]);
        assert_eq!(lanes_at(&harness, 240), [1]);
    }
    #[test]
    fn keys_in_one_frame_act_in_the_order_they_were_pressed() {
        let mut harness = editable_demo();
        tap_in_one_frame(&mut harness, &[egui::Key::Num1, egui::Key::ArrowDown]);
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [0, 3]);
        assert!(cursor_shows(&harness, "0:0:480"));
    }
    #[test]
    fn a_lane_key_released_under_ctrl_still_moves_the_cursor_on() {
        let mut harness = editable_demo();
        harness.key_down(egui::Key::Num1);
        harness.run();
        harness.event(egui::Event::ModifiersChanged(egui::Modifiers::COMMAND));
        harness.event(egui::Event::Key {
            key: egui::Key::Num1,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
            physical_key: None,
        });
        harness.run();
        assert!(cursor_shows(&harness, "0:0:240"));
    }
    #[test]
    fn a_lane_key_released_under_shift_still_moves_the_cursor_on() {
        let mut harness = editable_demo();
        let shift = egui::Modifiers::SHIFT;
        harness.event(keyboard(
            egui::Key::Num1,
            egui::Key::Num1,
            Press::Down,
            egui::Modifiers::NONE,
        ));
        harness.run();
        harness.event(egui::Event::ModifiersChanged(shift));
        harness.event(keyboard(
            egui::Key::Exclamationmark,
            egui::Key::Num1,
            Press::Up,
            shift,
        ));
        harness.run();
        assert!(cursor_shows(&harness, "0:0:240"));
    }
    #[test]
    fn a_lane_key_held_through_shift_coming_up_repeats_without_toggling() {
        let mut harness = editable_demo();
        shift_down(&harness, egui::Key::Exclamationmark, egui::Key::Num1);
        harness.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
        let none = egui::Modifiers::NONE;
        harness.event(keyboard(
            egui::Key::Num1,
            egui::Key::Num1,
            Press::Down,
            none,
        ));
        harness.run();
        assert_eq!(note_at(&harness, 0, 0), Some(mine()));
    }
    #[test]
    fn a_numpad_arrow_moves_the_cursor_rather_than_placing_a_note() {
        let mut harness = editable_demo();
        let none = egui::Modifiers::NONE;
        harness.event(keyboard(
            egui::Key::ArrowDown,
            egui::Key::Num2,
            Press::Down,
            none,
        ));
        harness.event(keyboard(
            egui::Key::ArrowDown,
            egui::Key::Num2,
            Press::Up,
            none,
        ));
        harness.run();
        assert!(cursor_shows(&harness, "0:0:240"));
        assert_eq!(lanes_at(&harness, 0), [3]);
    }
    #[test]
    fn a_lane_key_released_while_a_widget_has_focus_still_moves_the_cursor_on() {
        let mut harness = editable_demo();
        harness.key_down(egui::Key::Num1);
        harness.run();
        harness.key_press(egui::Key::Tab);
        harness.run();
        assert!(harness.ctx.egui_wants_keyboard_input());
        harness.key_up(egui::Key::Num1);
        harness.run();
        assert!(cursor_shows(&harness, "0:0:240"));
    }
    #[test]
    fn losing_focus_with_a_lane_key_down_moves_on_as_if_it_came_up() {
        let mut harness = editable_demo();
        harness.key_down(egui::Key::Num1);
        harness.run();
        harness.event(egui::Event::WindowFocused(false));
        harness.run();
        assert!(cursor_shows(&harness, "0:0:240"));
        harness.event(egui::Event::WindowFocused(true));
        harness.key_press(egui::Key::Num1);
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [0, 3]);
        assert_eq!(lanes_at(&harness, 240), [0]);
    }
    #[test]
    fn undoing_a_note_whose_key_is_still_down_keeps_the_cursor_when_it_comes_up() {
        let mut harness = editable_demo();
        harness.key_down(egui::Key::Num1);
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        harness.key_up(egui::Key::Num1);
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [3]);
        assert!(cursor_shows(&harness, "0:0:0"));
    }
    #[test]
    fn shift_and_a_lane_key_place_a_mine_and_move_on() {
        let mut harness = editable_demo();
        shift_down(&harness, egui::Key::Exclamationmark, egui::Key::Num1);
        harness.event(keyboard(
            egui::Key::Exclamationmark,
            egui::Key::Num1,
            Press::Up,
            egui::Modifiers::SHIFT,
        ));
        harness.run();
        assert_eq!(note_at(&harness, 0, 0), Some(mine()));
        assert!(cursor_shows(&harness, "0:0:240"));
    }
    #[test]
    fn holding_a_lane_key_while_the_cursor_moves_draws_a_hold() {
        let mut harness = editable_demo();
        harness.key_down(egui::Key::Num1);
        harness.key_press(egui::Key::ArrowDown);
        harness.key_press(egui::Key::ArrowDown);
        harness.run();
        assert_eq!(note_at(&harness, 0, 0), Some(hold(480)));
        harness.key_up(egui::Key::Num1);
        harness.run();
        assert!(cursor_shows(&harness, "0:0:720"));
    }
    #[test]
    fn a_hold_drawn_with_a_lane_key_undoes_in_one_step() {
        let mut harness = editable_demo();
        harness.key_down(egui::Key::Num1);
        harness.key_press(egui::Key::ArrowDown);
        harness.key_up(egui::Key::Num1);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        assert_eq!(note_at(&harness, 0, 0), None);
        assert!(cursor_shows(&harness, "0:0:0"));
    }
    #[test]
    fn moving_back_to_where_the_key_went_down_makes_the_hold_a_tap_again() {
        let mut harness = editable_demo();
        harness.key_down(egui::Key::Num1);
        harness.key_press(egui::Key::ArrowDown);
        harness.key_press(egui::Key::ArrowUp);
        harness.run();
        assert_eq!(note_at(&harness, 0, 0), Some(tap()));
    }
    #[test]
    fn a_mine_does_not_stretch() {
        let mut harness = editable_demo();
        shift_down(&harness, egui::Key::Exclamationmark, egui::Key::Num1);
        harness.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
        harness.key_press(egui::Key::ArrowDown);
        harness.run();
        assert_eq!(note_at(&harness, 0, 0), Some(mine()));
    }
    #[test]
    fn ctrl_a_selects_the_chart_and_delete_removes_it_in_one_step() {
        let mut harness = editable_four_taps();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.run();
        assert!(harness.query_by_label("4 notes selected").is_some());
        harness.key_press(egui::Key::Delete);
        harness.run();
        assert_eq!(note_count(&harness), 0);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        assert_eq!(note_count(&harness), 4);
    }
    #[test]
    fn the_status_bar_counts_the_selection() {
        let mut harness = editable_four_taps();
        assert!(nothing_selected(&harness));
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.run();
        assert!(harness.query_by_label("4 notes selected").is_some());
    }
    #[test]
    fn escape_clears_the_selection() {
        let mut harness = editable_four_taps();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(nothing_selected(&harness));
        harness.key_press(egui::Key::Backspace);
        harness.run();
        assert_eq!(note_count(&harness), 4);
    }
    #[test]
    fn ctrl_d_keeps_the_source_layer_when_another_is_active() {
        let mut harness = editable_four_taps();
        harness.state_mut().apply(Action::AddLayer);
        select_note(&mut harness, 3, 720);
        let source = harness
            .state()
            .song()
            .unwrap()
            .chart()
            .unwrap()
            .objects
            .iter()
            .find(|o| o.tick == Tick::new(720))
            .unwrap()
            .layer
            .clone();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::D);
        harness.run();
        let song = harness.state().song().unwrap();
        assert!(
            song.chart()
                .unwrap()
                .objects
                .iter()
                .any(|o| o.tick == Tick::new(960) && o.layer == source)
        );
    }
    #[test]
    fn dragging_a_note_with_shift_changes_its_lane_and_keeps_its_time() {
        let mut harness = editable_four_taps();
        let from = on_line(&harness, lane_x(&harness, 0), 0);
        let to = on_line(&harness, lane_x(&harness, 2), 480);
        drag(&mut harness, from, to, egui::Modifiers::SHIFT);
        assert_eq!(lanes_at(&harness, 0), [2]);
        assert_eq!(lanes_at(&harness, 480), [2]);
    }
    #[test]
    fn a_middle_drag_pans_the_chart_and_shift_wheel_moves_by_measure() {
        let mut harness = editable_four_taps();
        let from = on_line(&harness, lane_x(&harness, 1), 960);
        let to = on_line(&harness, lane_x(&harness, 1), 0);
        let middle = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Middle,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        harness.hover_at(from);
        harness.event(middle(from, true));
        for step in 1..=4 {
            harness
                .hover_at(from.lerp(to, f32::from(u16::try_from(step).unwrap_or(u16::MAX)) / 4.0));
        }
        harness.event(middle(to, false));
        harness.run();
        let cursor = harness.state().song().unwrap().cursor();
        assert_eq!(cursor, Tick::new(960), "dragging the chart up goes on");
        assert_eq!(note_count(&harness), 4);
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, -1.0),
            modifiers: egui::Modifiers::SHIFT,
            phase: egui::TouchPhase::Move,
        });
        harness.run();
        let moved_cursor = harness.state().song().unwrap().cursor();
        assert_eq!(moved_cursor, Tick::new(3840));
    }
    #[test]
    fn right_clicking_an_already_selected_note_keeps_that_selection() {
        let mut harness = editable_four_taps();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.run();
        assert_eq!(harness.state().song().unwrap().selection().count(), 4);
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
        assert!(harness.query_by_label("4 notes selected").is_some());
        let selected = harness.state().song().unwrap().selection().count();
        assert_eq!(selected, 4);
    }
    #[test]
    fn ctrl_clicking_a_lane_places_a_tap_on_the_nearest_snap_line() {
        let mut harness = editable_four_taps();
        let pos = spot(&harness, 3, 240, 4.0);
        click(&mut harness, pos, egui::Modifiers::COMMAND);
        assert_eq!(note_at(&harness, 240, 3), Some(tap()));
    }
    #[test]
    fn ctrl_clicking_a_lane_number_does_not_place_a_hidden_note() {
        let mut harness = editable_four_taps();
        let x = spot(&harness, 0, 0, 0.0).x;
        let top = harness.get_by_label("Notefield").rect().top();
        click(
            &mut harness,
            egui::pos2(x, top + 13.0),
            egui::Modifiers::COMMAND,
        );

        assert_eq!(note_count(&harness), 4);
        assert!(!harness.state().song().unwrap().is_modified());
    }
    #[test]
    fn ctrl_shift_clicking_places_a_mine() {
        let mut harness = editable_four_taps();
        let pos = spot(&harness, 1, 480, 0.0);
        click(
            &mut harness,
            pos,
            egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
        );
        assert_eq!(note_at(&harness, 480, 1), Some(mine()));
    }
    #[test]
    fn ctrl_dragging_down_a_lane_draws_a_hold_that_undoes_in_one_step() {
        let mut harness = editable_four_taps();
        let (from, to) = (spot(&harness, 3, 240, 0.0), spot(&harness, 3, 720, -3.0));
        drag(&mut harness, from, to, egui::Modifiers::COMMAND);
        assert_eq!(note_at(&harness, 240, 3), Some(hold(480)));
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        assert_eq!(note_at(&harness, 240, 3), None);
    }
    #[test]
    fn clicking_notes_selects_them_as_shift_adds_and_alt_takes_away() {
        let mut harness = editable_four_taps();
        let (first, second) = (spot(&harness, 0, 0, 0.0), spot(&harness, 1, 240, 2.0));
        click(&mut harness, first, egui::Modifiers::NONE);
        assert!(harness.query_by_label("1 note selected").is_some());
        click(&mut harness, second, egui::Modifiers::SHIFT);
        assert!(harness.query_by_label("2 notes selected").is_some());
        click(&mut harness, first, egui::Modifiers::ALT);
        assert!(harness.query_by_label("1 note selected").is_some());
        let empty = spot(&harness, 3, 0, 0.0);
        click(&mut harness, empty, egui::Modifiers::NONE);
        assert!(nothing_selected(&harness));
    }
    #[test]
    fn dragging_a_note_moves_it_along_the_snap_and_across_lanes_in_one_step() {
        let mut harness = editable_four_taps();
        let (from, to) = (spot(&harness, 0, 0, 0.0), spot(&harness, 1, 480, 3.0));
        drag(&mut harness, from, to, egui::Modifiers::NONE);
        assert_eq!(note_at(&harness, 0, 0), None);
        assert_eq!(note_at(&harness, 480, 1), Some(tap()));
        assert_eq!(note_count(&harness), 4);
        assert!(harness.query_by_label("1 note selected").is_some());
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        assert_eq!(note_at(&harness, 0, 0), Some(tap()));
        assert_eq!(note_at(&harness, 480, 1), None);
    }
    #[test]
    fn dragging_a_selected_note_moves_the_selection_and_keeps_it_on_the_lanes() {
        let mut harness = editable_four_taps();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.run();
        let (from, to) = (spot(&harness, 1, 240, 0.0), spot(&harness, 2, 480, 0.0));
        drag(&mut harness, from, to, egui::Modifiers::NONE);
        for (tick, lane) in [(240, 0), (480, 1), (720, 2), (960, 3)] {
            assert_eq!(note_at(&harness, tick, lane), Some(tap()), "{tick} {lane}");
        }
        assert!(harness.query_by_label("4 notes selected").is_some());
    }
    #[test]
    fn a_button_tab_focused_leaves_the_keys_to_the_editor() {
        let mut harness = editable_demo();
        harness.key_press(egui::Key::Tab);
        harness.run();
        assert!(harness.ctx.memory(egui::Memory::focused).is_some());
        let before = harness.state().song().unwrap().cursor();
        harness.key_press(egui::Key::ArrowDown);
        harness.run();
        assert!(harness.state().song().unwrap().cursor() > before);
    }
    #[test]
    fn ctrl_clicking_places_a_tap_however_the_notefield_runs() {
        for direction in Direction::ALL {
            let mut harness = turned_demo(direction);
            let at = turned_spot(&harness, 1, 240);
            click(&mut harness, at, egui::Modifiers::COMMAND);
            assert_eq!(lanes_at(&harness, 240), [1], "{direction:?}");
        }
    }
    #[test]
    fn clicking_a_note_selects_it_however_the_notefield_runs() {
        for direction in [Direction::Down, Direction::Right] {
            let mut harness = turned_demo(direction);
            let at = turned_spot(&harness, 3, 0);
            click(&mut harness, at, egui::Modifiers::NONE);
            let song = harness.state().song().unwrap();
            assert_eq!(song.selection().count(), 1, "{direction:?}");
        }
    }
    #[test]
    fn a_marker_can_be_removed_from_the_list() {
        let mut harness = editable_demo();
        let remove = "Remove marker Check the stream";
        harness.get_by_label(remove).scroll_to_me();
        harness.run();
        harness.get_by_label(remove).click();
        harness.run();
        assert!(!marker_texts(&harness).contains(&"Check the stream".to_owned()));
        assert!(harness.query_by_label("Check the stream").is_none());
    }
    #[test]
    fn home_and_end_jump_to_the_start_and_to_where_the_last_note_ends() {
        let mut harness = editable_demo();
        harness.key_press(egui::Key::End);
        harness.run();
        let song = harness.state().song().unwrap();
        assert_eq!(song.cursor(), song.end());
        assert_ne!(song.cursor(), Tick::new(0));
        harness.key_press(egui::Key::Home);
        harness.run();
        assert!(cursor_shows(&harness, "0:0:0"));
    }
    #[test]
    fn ctrl_b_toggles_a_bookmark_at_the_cursor() {
        let mut harness = editable_demo();
        let before = marker_texts(&harness).len();
        harness.key_press(egui::Key::ArrowDown);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::B);
        harness.run();
        assert_eq!(marker_texts(&harness).len(), before + 1);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::B);
        harness.run();
        assert_eq!(marker_texts(&harness).len(), before);
    }
    #[test]
    fn a_chord_of_mines_undoes_in_one_step() {
        let mut harness = editable_four_taps();
        harness.key_press(egui::Key::PageDown);
        harness.run();
        harness.event(egui::Event::ModifiersChanged(egui::Modifiers::SHIFT));
        for key in [egui::Key::Num1, egui::Key::Num2] {
            harness.event(egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::SHIFT,
            });
        }
        harness.run();
        for key in [egui::Key::Num1, egui::Key::Num2] {
            harness.event(egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: false,
                repeat: false,
                modifiers: egui::Modifiers::SHIFT,
            });
        }
        harness.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
        harness.run();
        assert_eq!(note_count(&harness), 6);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        assert_eq!(note_count(&harness), 4);
    }
    #[test]
    fn the_toolbar_says_when_the_grid_draws_the_snap_s_lines_too() {
        let mut harness = editable_four_taps();
        assert!(harness.query_by_label("+ snap").is_some());
        for _ in 0..8 {
            harness.key_press(egui::Key::ArrowLeft);
        }
        harness.run();
        assert!(harness.query_by_label("+ snap").is_none());
    }
    #[test]
    fn the_toolbar_draws_grid_lines_between_the_beats() {
        let mut harness = editable_demo();
        harness
            .get_by_role_and_label(Role::ComboBox, "Grid lines")
            .click();
        harness.run();
        harness.get_by_label("16th notes").click();
        harness.run();
        assert_eq!(harness.state().settings().grid.get(), 16);
        let grid = harness.get_by_role_and_label(Role::ComboBox, "Grid lines");
        assert_eq!(grid.value().as_deref(), Some("16th notes"));
    }
    #[test]
    fn ctrl_dragging_from_a_note_stretches_it_rather_than_removing_it() {
        let mut harness = editable_four_taps();
        let (from, to) = (spot(&harness, 1, 240, 0.0), spot(&harness, 1, 720, -3.0));
        drag(&mut harness, from, to, egui::Modifiers::COMMAND);
        assert_eq!(note_at(&harness, 240, 1), Some(hold(480)));
    }
    #[test]
    fn a_box_and_a_dragged_hold_work_however_the_notefield_runs() {
        for direction in Direction::ALL {
            let mut harness = turned_demo(direction);
            let (from, to) = (turned_spot(&harness, 0, 480), turned_spot(&harness, 0, 960));
            drag(&mut harness, from, to, egui::Modifiers::COMMAND);
            assert_eq!(note_at(&harness, 480, 0), Some(hold(480)), "{direction:?}");
            let corner = |lane, tick| turned_spot(&harness, lane, tick);
            let (a, b) = (corner(0, 470), corner(3, 490));
            let (a, b) = (
                a + (a - b).normalized() * 30.0,
                b + (b - a).normalized() * 30.0,
            );
            drag(&mut harness, a, b, egui::Modifiers::NONE);
            let song = harness.state().song().unwrap();
            assert!(song.selection().count() >= 1, "{direction:?}");
        }
    }
    #[test]
    fn the_edit_menu_selects_and_deletes() {
        let mut harness = editable_four_taps();
        harness.get_by_label("Edit").click();
        harness.run();
        harness.get_by_label_contains("Select all").click();
        harness.run();
        harness.get_by_label("Edit").click();
        harness.run();
        harness
            .get_by_label_contains("Delete the selection")
            .click();
        harness.run();
        assert_eq!(note_count(&harness), 0);
    }
    #[test]
    fn dragging_a_marker_in_the_ruler_moves_it() {
        let mut harness = timed_song();
        let x = field(&harness).columns.ruler_x();
        let (from, to) = (on_line(&harness, x, 480), on_line(&harness, x, 1440));
        drag(&mut harness, from, to, egui::Modifiers::NONE);
        let song = harness.state().song().unwrap();
        assert_eq!(song.document().document().markers[0].tick, Tick::new(1440));
    }
    #[test]
    fn dragging_the_cursor_handle_scrubs_through_the_song() {
        let mut harness = timed_song();
        let field = field(&harness);
        let from = egui::pos2(field.columns.handle_x(), field.view.now_y);
        let beat = field.view.y_of(0.5) - field.view.y_of(0.0);
        drag(
            &mut harness,
            from,
            from + egui::vec2(0.0, beat),
            egui::Modifiers::NONE,
        );
        assert!(cursor_shows(&harness, "0:1:0"));
    }
    #[test]
    fn turning_auto_jump_off_keeps_the_cursor_where_notes_go() {
        let mut harness = editable_demo();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
        harness.run();
        harness
            .get_by_role_and_label(Role::CheckBox, "Move on a snap after placing a note")
            .click();
        harness.run();
        assert!(!harness.state().settings().auto_jump);
        harness.get_by_label("Close settings").click();
        harness.run();
        harness.key_press(egui::Key::Num1);
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [0, 3]);
        assert!(cursor_shows(&harness, "0:0:0"));
    }
    #[test]
    fn a_ctrl_drag_draws_its_hold_while_a_message_comes_and_goes() {
        let mut harness = editable_four_taps();
        harness.state_mut().answer(Answer::Refused {
            path: (Path::new("other.json")).to_path_buf(),
            why: "it is not a song".to_owned(),
            not_found: false,
        });
        harness.run();
        let (from, to) = (spot(&harness, 3, 240, 0.0), spot(&harness, 3, 720, -3.0));
        drag(&mut harness, from, to, egui::Modifiers::COMMAND);
        assert_eq!(note_at(&harness, 240, 3), Some(hold(480)));
    }
    #[test]
    fn a_hold_reaches_where_the_drag_lets_go() {
        let mut harness = editable_four_taps();
        let (from, near, far) = (
            spot(&harness, 3, 240, 0.0),
            spot(&harness, 3, 480, 0.0),
            spot(&harness, 3, 960, 0.0),
        );
        harness.hover_at(from);
        harness.event(egui::Event::ModifiersChanged(egui::Modifiers::COMMAND));
        press(&harness, from, Press::Down, egui::Modifiers::COMMAND);
        harness.hover_at(from.lerp(near, 0.5));
        harness.hover_at(near);
        press(&harness, far, Press::Up, egui::Modifiers::COMMAND);
        harness.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
        harness.run();
        assert_eq!(note_at(&harness, 240, 3), Some(hold(720)));
    }
    #[test]
    fn escape_during_a_box_selection_cancels_it() {
        let mut harness = editable_four_taps();
        let (from, to) = (spot(&harness, 1, 180, 0.0), spot(&harness, 2, 540, 0.0));
        harness.hover_at(from);
        press(&harness, from, Press::Down, egui::Modifiers::NONE);
        harness.hover_at(from.lerp(to, 0.5));
        harness.hover_at(to);
        harness.key_press(egui::Key::Escape);
        press(&harness, to, Press::Up, egui::Modifiers::NONE);
        harness.run();
        assert!(nothing_selected(&harness));
    }
    #[test]
    fn a_lane_key_held_across_a_chart_switch_leaves_the_other_chart_alone() {
        let mut harness = editable_demo();
        harness.key_down(egui::Key::Num1);
        harness.run();
        harness.get_by_label("Hard").click();
        harness.run();
        harness.key_press(egui::Key::ArrowDown);
        harness.run();
        assert_eq!(note_at(&harness, 0, 0), Some(tap()));
    }
    #[test]
    fn a_lane_key_on_a_note_removes_it_and_leaves_the_cursor_there() {
        let mut harness = editable_demo();
        harness.key_press(egui::Key::Num4);
        harness.run();
        assert_eq!(lanes_at(&harness, 0), Vec::<u16>::new());
        assert!(cursor_shows(&harness, "0:0:0"));
    }
    #[test]
    fn a_key_past_the_last_lane_does_nothing() {
        let mut harness = editable_demo();
        harness.key_press(egui::Key::Num5);
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [3]);
        assert!(cursor_shows(&harness, "0:0:0"));
        assert!(harness.query_by_label_contains("Refused").is_none());
    }
    #[test]
    fn ctrl_z_takes_an_edit_back_and_ctrl_shift_z_or_ctrl_y_makes_it_again() {
        let mut harness = editable_demo();
        let command = egui::Modifiers::COMMAND;
        harness.key_press(egui::Key::Num1);
        harness.run();
        harness.key_press_modifiers(command, egui::Key::Z);
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [3]);
        assert!(cursor_shows(&harness, "0:0:0"));
        harness.key_press_modifiers(command.plus(egui::Modifiers::SHIFT), egui::Key::Z);
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [0, 3]);
        harness.key_press_modifiers(command, egui::Key::Z);
        harness.run();
        harness.key_press_modifiers(command, egui::Key::Y);
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [0, 3]);
    }
    #[test]
    fn the_edit_menu_undoes_and_redoes_what_it_can() {
        let mut harness = editable_demo();
        harness.get_by_label("Edit").click();
        harness.run();
        let disabled = |view: &Harness<'_, Editor>, item: &str| {
            view.get_by_label_contains(item)
                .accesskit_node()
                .is_disabled()
        };
        assert!(disabled(&harness, "Undo") && disabled(&harness, "Redo"));
        harness.key_press(egui::Key::Escape);
        harness.key_press(egui::Key::Num1);
        harness.run();
        harness.get_by_label("Edit").click();
        harness.run();
        assert!(!disabled(&harness, "Undo"));
        harness.get_by_label_contains("Undo").click();
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [3]);
        harness.get_by_label("Edit").click();
        harness.run();
        harness.get_by_label_contains("Redo").click();
        harness.run();
        assert_eq!(lanes_at(&harness, 0), [0, 3]);
    }
    #[test]
    fn the_keyboard_moves_the_cursor_and_changes_the_snap() {
        let mut harness = with_demo();
        for _ in 0..4 {
            harness.key_press(egui::Key::ArrowDown);
        }
        harness.run();
        assert!(cursor_shows(&harness, "0:1:0"));
        harness.key_press(egui::Key::ArrowRight);
        harness.run();
        assert!(harness.query_by_label("Snap 24th").is_some());
        harness.key_press(egui::Key::PageDown);
        harness.run();
        assert!(cursor_shows(&harness, "1:0:0"));
    }
    #[test]
    fn ctrl_plus_zooms_the_notefield_and_leaves_the_window_its_size() {
        let mut harness = with_demo();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Plus);
        harness.run();
        assert!(harness.query_by_label("Zoom 125%").is_some());
        assert!((harness.ctx.zoom_factor() - 1.0).abs() < f32::EPSILON);
    }
    #[test]
    fn fallback_fonts_are_installed_in_the_windows_text_families() {
        let bytes = include_bytes!("../../../charter-style/assets/fonts/Inter-Regular.ttf");
        let app =
            Editor::new(&[]).with_fallback_fonts(vec![("fallback".to_owned(), bytes.to_vec())]);
        let harness = window(app);
        harness.ctx.fonts(|fonts| {
            let definitions = fonts.definitions();
            assert!(definitions.font_data.contains_key("fallback"));
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                assert!(
                    definitions.families[&family]
                        .iter()
                        .any(|name| name == "fallback")
                );
            }
        });
    }
}
