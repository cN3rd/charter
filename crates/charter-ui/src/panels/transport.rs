use super::{
    Action, Align, LayerIndex, Layout, NoteValue, Rate, RichText, Song, Tick, Ui, Zoom, egui, icon,
    style,
};
use charter_session::LaneWidth;
use egui::AtomExt as _;

/// Draws the playback and editing controls, sending their choices as `actions`.
///
/// Every control is one height, and each field wears its function's colour on its legend.
/// Narrower windows fold the signature into the tempo's legend and drop the listening captions,
/// then the speed and zoom fields.
#[expect(clippy::too_many_lines, reason = "transport groups in display order")]
pub(crate) fn transport_bar(
    ui: &mut Ui,
    song: Option<&Song>,
    (zoom, rate, playing, panel): (Zoom, Rate, bool, bool),
    (metronome, (ticks, tuned, frequencies), volumes): (
        bool,
        (bool, bool, bool),
        charter_audio::Volumes,
    ),
    (lane_width, drawn): (Option<LaneWidth>, f32),
    actions: &mut Vec<Action>,
) {
    let width = ui.ctx().content_rect().width();
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        ui.set_height(style::TRANSPORT_HEIGHT);
        ui.spacing_mut().item_spacing.x = 10.0;
        // One name in either state, which the toggle reports, and a tip saying what a click does.
        let panel_tip = if panel {
            "Hide the song panel (Ctrl+\\)"
        } else {
            "Show the song panel (Ctrl+\\)"
        };
        if style::transport_tool(
            ui,
            icon::SIDEBAR_SIMPLE,
            "Show the song panel",
            panel_tip,
            Some(panel),
        )
        .clicked()
        {
            actions.push(Action::ToggleSongPanel);
        }
        if let Some(song) = song {
            ui.add_space(2.0);
            readout(ui, song);
        }
        ui.add_enabled_ui(song.is_some(), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let start = Action::JumpTo(Tick::new(0));
            if style::transport_tool(ui, icon::SKIP_BACK, "Jump to the start", "Home", None)
                .clicked()
            {
                actions.push(start);
            }
            let playback_tip = if playing {
                "Pause (Space)"
            } else {
                "Play from the cursor (Space)"
            };
            if style::play_button(ui, playing, playback_tip).clicked() {
                actions.push(Action::TogglePlay);
            }
            if style::transport_tool(ui, icon::SKIP_FORWARD, "Jump to the end", "End", None)
                .clicked()
            {
                actions.push(Action::JumpEnd);
            }
        });
        if let Some(song) = song {
            ui.spacing_mut().item_spacing.x = 8.0;
            let meter = song
                .timing()
                .measures_from(song.cursor())
                .next()
                .map(|measure| measure.meter.to_string());
            let folded = width < 1260.0;
            let legend = match (&meter, folded) {
                (Some(meter), true) => format!("BPM · {meter}"),
                _ => "BPM".to_owned(),
            };
            style::lcd(ui, &legend, style::KEY_TEMPO, |ui| {
                let (shown, name) = song.bpm().map_or_else(
                    || ("none".to_owned(), "no BPM".to_owned()),
                    |(_, bpm)| (format!("{:.3}", f64::from(bpm)), format!("{bpm} BPM")),
                );
                ui.add_space(6.0);
                style::lcd_value(ui, &shown, 0.0, &name);
                ui.add_space(6.0);
            });
            if let Some(meter) = meter.filter(|_| !folded) {
                style::lcd(ui, "Signature", style::KEY_TEMPO, |ui| {
                    ui.add_space(6.0);
                    style::lcd_value(ui, &meter, 0.0, &format!("Signature {meter}"));
                    ui.add_space(6.0);
                });
            }
            if width >= 900.0 {
                style::lcd(ui, "Snap", style::KEY_SNAP, |ui| {
                    if style::lcd_step(ui, icon::CARET_LEFT, "Coarser snap", "Coarser snap (Left)")
                        .clicked()
                    {
                        actions.push(Action::CoarserSnap);
                    }
                    let snap = song.snap();
                    let name = format!("Snap {}", ordinal(snap));
                    style::lcd_value(ui, &format!("1/{}", snap.get()), 44.0, &name);
                    if style::lcd_step(ui, icon::CARET_RIGHT, "Finer snap", "Finer snap (Right)")
                        .clicked()
                    {
                        actions.push(Action::FinerSnap);
                    }
                });
            }
            if width >= 1180.0 {
                style::lcd(ui, "Speed", style::KEY_SPEED, |ui| {
                    if style::lcd_step(ui, icon::MINUS, "Slower", "Play slower (Shift+Left)")
                        .clicked()
                    {
                        actions.push(Action::NudgeRate(-0.1));
                    }
                    let percent = format!("{:.0}%", rate.percent());
                    style::lcd_value(ui, &percent, 44.0, &format!("Speed {percent}"));
                    if style::lcd_step(ui, icon::PLUS, "Faster", "Play faster (Shift+Right)")
                        .clicked()
                    {
                        actions.push(Action::NudgeRate(0.1));
                    }
                });
                style::lcd(ui, "Zoom", style::KEY_ZOOM, |ui| {
                    if style::lcd_step(ui, icon::MINUS, "Zoom out", "Zoom out (Ctrl+Minus)")
                        .clicked()
                    {
                        actions.push(Action::ZoomBy(Zoom::STEP.recip()));
                    }
                    let percent = format!("{:.0}%", zoom.percent());
                    style::lcd_value(ui, &percent, 44.0, &format!("Zoom {percent}"));
                    if style::lcd_step(ui, icon::PLUS, "Zoom in", "Zoom in (Ctrl+Plus)").clicked() {
                        actions.push(Action::ZoomBy(Zoom::STEP));
                    }
                });
                lane_width_field(ui, lane_width, drawn, actions);
            }
        }
        // Below this the four captions would reach the volume button.
        let captions = width >= 1440.0;
        style::toggle_well(ui, |ui| {
            let caption = |text| captions.then_some(text);
            let toggles = [
                (
                    metronome,
                    (icon::METRONOME, caption("Click")),
                    "Metronome",
                    "Metronome (F3)",
                    Action::ToggleMetronome,
                ),
                (
                    ticks,
                    (icon::MUSIC_NOTE, caption("Ticks")),
                    "Note ticks",
                    "Note ticks (F4)",
                    Action::ToggleTicks,
                ),
                (
                    tuned,
                    (icon::PIANO_KEYS, caption("Tuned")),
                    "Tuned lanes",
                    "Tuned lanes: each lane ticks in its own pitch (Shift+F4)",
                    Action::ToggleTunedLanes,
                ),
                (
                    frequencies,
                    (icon::WAVEFORM, caption("Spectrum")),
                    "Frequencies view",
                    "Show how loud each pitch is beside the lanes",
                    Action::ToggleFrequencies,
                ),
            ];
            for (on, look, name, tip, action) in toggles {
                if style::toggle(ui, on, look, name, tip).clicked() {
                    actions.push(action);
                }
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if style::transport_tool(
                ui,
                icon::GEAR_SIX,
                "Open settings",
                "Settings (Ctrl+Comma)",
                None,
            )
            .clicked()
            {
                actions.push(Action::Settings);
            }
            let button = style::transport_tool(ui, icon::SPEAKER_HIGH, "Volume", "Volume", None);
            let popup = egui::Popup::menu(&button)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
            popup.show(|popup_ui| {
                let mut changed = volumes;
                style::table(popup_ui, "volumes", |volume_ui| {
                    for (volume_name, gain) in [
                        ("Music volume", &mut changed.music),
                        ("Note tick volume", &mut changed.ticks),
                        ("Metronome volume", &mut changed.metronome),
                    ] {
                        let caption = volume_ui.weak(volume_name);
                        crate::settings::volume(volume_ui, gain).labelled_by(caption.id);
                        volume_ui.end_row();
                    }
                });
                if changed != volumes {
                    actions.push(Action::SetVolumes(changed));
                }
            });
        });
    });
}

/// How many points a lane width step moves.
const LANE_STEP: u32 = 8;

/// The lane width: steps narrower and wider from the width the lanes `drawn` at, and the width
/// the author chose, or `auto` while the lanes fill the canvas, which a double click restores.
fn lane_width_field(
    ui: &mut Ui,
    lane_width: Option<LaneWidth>,
    drawn: f32,
    actions: &mut Vec<Action>,
) {
    let from = lane_width.map_or_else(
        || {
            // Whole points, rounded down onto the lanes' own width.
            (LaneWidth::MIN..=LaneWidth::MAX)
                .rev()
                .find(|points| {
                    u16::try_from(*points).is_ok_and(|points| f32::from(points) <= drawn)
                })
                .unwrap_or(LaneWidth::MIN)
        },
        LaneWidth::get,
    );
    style::lcd(ui, "Lane width", style::KEY_LANES, |ui| {
        if style::lcd_step(ui, icon::MINUS, "Narrower lanes", "Narrower lanes").clicked() {
            let narrower = from.saturating_sub(LANE_STEP);
            actions.push(Action::SetLaneWidth(Some(LaneWidth::from(narrower))));
        }
        let shown = lane_width.map_or_else(|| "auto".to_owned(), |width| width.get().to_string());
        let (rect, value) = ui.allocate_exact_size(egui::vec2(44.0, 20.0), egui::Sense::click());
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            &shown,
            egui::FontId::monospace(13.0),
            style::TEXT,
        );
        let name = format!("Lane width {shown}");
        value.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        let value = value.on_hover_text("Double-click for lanes that fill the canvas");
        if value.double_clicked() {
            actions.push(Action::SetLaneWidth(None));
        }
        if style::lcd_step(ui, icon::PLUS, "Wider lanes", "Wider lanes").clicked() {
            let wider = from.saturating_add(LANE_STEP);
            actions.push(Action::SetLaneWidth(Some(LaneWidth::from(wider))));
        }
    });
}

/// Where the cursor is, large, as a transport's display shows it: the grid position with coral
/// separators, and the time under it.
fn readout(ui: &mut Ui, song: &Song) {
    let timing = song.timing();
    let position = timing.grid_position(song.cursor());
    let at = position.to_string();
    let mut big = egui::text::LayoutJob::default();
    let size = 24.0;
    let digits = egui::TextFormat::simple(egui::FontId::monospace(size), style::TEXT);
    let colon = egui::TextFormat::simple(egui::FontId::monospace(size), style::ACCENT);
    big.append(&format!("{:03}", position.measure), 0.0, digits.clone());
    big.append(":", 0.0, colon.clone());
    big.append(&position.beat.to_string(), 0.0, digits.clone());
    big.append(":", 0.0, colon);
    big.append(&format!("{:03}", position.tick), 0.0, digits);
    let time = style::clock(timing.time_at(song.cursor()).seconds());
    let small_size = 11.0;
    let small = RichText::new(time)
        .monospace()
        .size(small_size)
        .color(style::WEAK_TEXT);
    // Each part keeps the room of its widest usual reading, so nothing beside it jumps as the
    // cursor moves. ponytail: a song past bar 999, with ten beats a bar or a finer resolution
    // than 1000 ticks a beat still widens it; reserve from the song's own extremes if that shows.
    let big_room = monospace_width(ui, "000:0:000", size);
    let small_room = monospace_width(ui, "-00:00.000", small_size);
    ui.with_layout(Layout::top_down(Align::Min), |ui| {
        ui.set_height(style::TRANSPORT_HEIGHT);
        ui.spacing_mut().item_spacing = egui::vec2(10.0, 0.0);
        slot(ui, big_room, |inner| {
            let cursor = inner.label(big);
            cursor.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Label, true, format!("Cursor at {at}"))
            });
        });
        slot(ui, small_room, |inner| {
            inner.label(small);
        });
    });
}

/// How wide `template` is in monospace of `points`.
fn monospace_width(ui: &Ui, template: &str, points: f32) -> f32 {
    ui.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(
                template.to_owned(),
                egui::FontId::monospace(points),
                style::TEXT,
            )
            .size()
            .x
    })
}

/// `add`, left to right in at least `width`, so what follows stays put while it changes.
fn slot(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    // Beside each other the parts centre on the row; stacked, each is only as tall as its text.
    let height = if ui.layout().is_horizontal() {
        ui.available_height()
    } else {
        0.0
    };
    ui.allocate_ui_with_layout(
        egui::vec2(width, height),
        Layout::left_to_right(Align::Center),
        |inner| {
            inner.set_min_width(width);
            add(inner);
        },
    );
}

/// What changes rarely, in ruled-off parts: whether the audio plays and how it stands, the
/// active layer, the selection, and whether the song can be edited.
#[expect(
    clippy::too_many_lines,
    reason = "the status bar's parts in reading order"
)]
pub(crate) fn status_bar(
    ui: &mut Ui,
    song: Option<&Song>,
    (audio, playing): (&str, bool),
    empty_status: Option<&str>,
    actions: &mut Vec<Action>,
) {
    ui.spacing_mut().item_spacing.x = 0.0;
    ui.style_mut().override_text_style = Some(egui::TextStyle::Small);
    ui.style_mut()
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
    let Some(song) = song else {
        ui.weak(empty_status.unwrap_or("No song open"));
        return;
    };
    egui::Sides::new().shrink_left().truncate().show(
        ui,
        |left| {
            let state = if playing { "Playing" } else { "Paused" };
            style::status_part(left, true, |part| {
                let (dot, _) =
                    part.allocate_exact_size(egui::Vec2::splat(8.0), egui::Sense::hover());
                if playing {
                    part.painter()
                        .circle_filled(dot.center(), 4.0, style::PLAYING);
                } else {
                    let ring = egui::Stroke::new(1.5, style::WEAK_TEXT);
                    part.painter().circle_stroke(dot.center(), 3.25, ring);
                }
                part.label(RichText::new(state).strong().color(style::TEXT));
            });
            let layers = song.layers();
            let active = layers.get(song.active_layer().get());
            let audio_rect = left.available_rect_before_wrap();
            // ponytail: split spare width with the layer; measure both names if this split
            // leaves too little of either visible in narrower windows.
            let audio_width = if active.is_some() {
                audio_rect.width() * 0.4
            } else {
                audio_rect.width()
            };
            style::status_part(left, false, |part| {
                let room = part.available_rect_before_wrap();
                part.scope_builder(
                    egui::UiBuilder::new().max_rect(room.with_max_x(room.min.x + audio_width)),
                    |audio_ui| {
                        audio_ui.add(egui::Label::new(RichText::new(audio).weak()).truncate())
                    },
                )
                .inner
                .on_hover_text(audio);
            });
            if let Some(row) = active {
                style::status_part(left, false, |part| {
                    let (dot, _) =
                        part.allocate_exact_size(egui::Vec2::splat(8.0), egui::Sense::hover());
                    part.painter().circle_filled(
                        dot.center(),
                        4.0,
                        style::layer_colour(row.colour),
                    );
                    // Read as a word of the status, a button only under the pointer.
                    let plain = egui::Button::new(row.name.as_str().atom_shrink(true))
                        .frame_when_inactive(false);
                    let (menu, _) = egui::containers::menu::MenuButton::from_button(plain).ui(
                        part,
                        |menu_ui| {
                            for (index, layer) in layers.iter().enumerate() {
                                if menu_ui.button(&layer.name).clicked() {
                                    actions.push(Action::SetActiveLayer(LayerIndex::new(index)));
                                    menu_ui.close();
                                }
                            }
                        },
                    );
                    menu.on_hover_text(format!("Active layer: {}; click to switch", row.name))
                        .widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, true, row.name.as_str())
                        });
                });
            }
            let selected = song.selection().count();
            style::status_part(left, false, |part| {
                let (dot, _) =
                    part.allocate_exact_size(egui::Vec2::splat(8.0), egui::Sense::hover());
                let colour = if selected > 0 {
                    style::FOCUS
                } else {
                    style::CONTROL_OFF
                };
                part.painter().circle_filled(dot.center(), 4.0, colour);
                match selected {
                    0 => part.label("No selection"),
                    1 => part.label("1 note selected"),
                    _ => part.label(format!("{selected} notes selected")),
                };
            });
            if song.read_only().is_none()
                && let Some(lanes) = song.chart().and_then(|chart| chart.lanes)
            {
                style::status_part(left, false, |part| {
                    let (dot, _) =
                        part.allocate_exact_size(egui::Vec2::splat(8.0), egui::Sense::hover());
                    part.painter()
                        .circle_filled(dot.center(), 4.0, style::FOCUS);
                    let keys = u16::from(lanes).min(9);
                    let hint = if keys > 1 {
                        format!("Keys 1\u{2013}{keys} place a tap at the cursor \u{b7} Space plays")
                    } else {
                        "Key 1 places a tap at the cursor \u{b7} Space plays".to_owned()
                    };
                    part.add(egui::Label::new(RichText::new(hint).weak()).truncate());
                });
            }
        },
        |right| {
            right.spacing_mut().item_spacing.x = 7.0;
            let own = song.chart().is_some_and(|chart| chart.timing.is_some());
            let timing = if own { "Chart timing" } else { "Song timing" };
            if song.read_only().is_some() {
                right.weak("Read only");
                right.label(style::glyph(right, icon::LOCK_SIMPLE).color(style::WEAK_TEXT));
            } else {
                right.label("Editing");
                right.label(style::glyph(right, icon::PENCIL_SIMPLE_LINE).color(style::WEAK_TEXT));
            }
            rule_off(right);
            right.weak(timing);
        },
    );
}

/// A rule between two parts at the trailing end of the status bar, which lays out right to left.
fn rule_off(ui: &mut Ui) {
    let x = ui.cursor().right() - 7.0;
    let rows = ui.available_rect_before_wrap().y_range().expand(4.0);
    ui.painter()
        .vline(x, rows, egui::Stroke::new(1.0, style::EDGE));
    ui.add_space(14.0);
}

/// A snap's name, such as `16th` or `32nd`.
pub(crate) fn ordinal(n: NoteValue) -> String {
    let n = n.get();
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    #[test]
    fn the_readout_keeps_its_width_wherever_the_cursor_goes() {
        let song = Song::open(
            &charter_stepmania::demo::song().to_json().unwrap(),
            &[&charter_stepmania::Plugin],
        )
        .unwrap();
        let mut harness = Harness::builder()
            .allow_missing_glyphs()
            .with_size(egui::vec2(800.0, 120.0))
            .build_ui_state(
                move |ui, (song, widths): &mut (Song, Vec<f32>)| {
                    style::apply(ui.ctx(), &[]);
                    let shown = ui.horizontal(|ui| readout(ui, song));
                    widths.push(shown.response.rect.width());
                },
                (song, Vec::new()),
            );
        for tick in [0, 1, 553, -14, 3 * 960 + 553, 40_000] {
            harness.state_mut().0.jump_to(Tick::new(tick));
            harness.run();
        }
        let widths = &harness.state().1;
        assert!(
            widths.iter().all(|width| (width - widths[0]).abs() < 0.5),
            "{widths:?}"
        );
    }

    #[test]
    fn long_audio_and_active_layer_keep_editing_status_on_screen() {
        let layer_name = "A very long active layer for percussion and extra overdubs";
        let audio_name = "audio-with-a-very-long-description-of-every-track-and-bonus-version.ogg";
        let mut song = Song::open(
            &charter_stepmania::demo::song().to_json().unwrap(),
            &[&charter_stepmania::Plugin],
        )
        .unwrap();
        song.rename_layer(LayerIndex::new(0), layer_name).unwrap();
        let mut harness = Harness::builder()
            .allow_missing_glyphs()
            .with_size(egui::vec2(427.0, 180.0))
            .build_ui_state(
                |ui, song: &mut Song| {
                    status_bar(ui, Some(song), (audio_name, false), None, &mut Vec::new());
                },
                song,
            );
        harness.run();

        let editing = harness.query_by_label("Editing").map(|node| node.rect());
        assert!(
            editing.is_some_and(|rect| rect.left() >= 0.0 && rect.right() <= 427.0),
            "Editing must be painted in the 427-point window: {editing:?}"
        );
        let layer = harness.query_by_label(layer_name).map(|node| node.rect());
        assert!(
            layer.is_some_and(|rect| rect.right() <= editing.unwrap().left()),
            "Layer button should fit before Editing: {layer:?}, {editing:?}"
        );
        let audio = harness.query_by_label(audio_name).map(|node| node.rect());
        assert!(
            audio.is_some_and(|rect| rect.right() <= editing.unwrap().left()),
            "Audio label should fit before Editing: {audio:?}, {editing:?}"
        );
    }
}
