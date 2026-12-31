//! The settings window: the pages, rows and controls that edit the stored values.

#[cfg_attr(
    not(test),
    expect(
        clippy::wildcard_imports,
        reason = "the settings page and the values it edits share one vocabulary"
    )
)]
use super::*;

/// How wide the sidebar is.
const SIDEBAR_W: f32 = 212.0;
/// Width of a settings row's control, in pixels.
const CONTROL_W: f32 = 200.0;

/// A page of the settings window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    /// Note placement and opening defaults.
    #[default]
    Editing,
    /// Interface size and notefield orientation.
    Display,
    /// Playback clicks and sound levels.
    Sounds,
    /// Autosave and snapshot intervals.
    Autosave,
}

impl Page {
    /// The pages in sidebar order.
    const ALL: [Self; 4] = [Self::Editing, Self::Display, Self::Sounds, Self::Autosave];

    /// Its name, which titles it, and its icon.
    const fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::Editing => ("Editing", icon::PENCIL_SIMPLE),
            Self::Display => ("Display", icon::MONITOR),
            Self::Sounds => ("Sounds", icon::SPEAKER_HIGH),
            Self::Autosave => ("Autosave", icon::FLOPPY_DISK),
        }
    }
}

/// Every setting search can find, by the page it is on, in the order the page shows them.
const SEARCHED: &[(Page, &str)] = &[
    (Page::Editing, "Move on a snap after placing a note"),
    (
        Page::Editing,
        "Keep notes where they sound when a BPM changes",
    ),
    (Page::Editing, "Default snap"),
    (Page::Editing, "Default zoom"),
    (Page::Display, "Interface size"),
    (Page::Display, "Notefield"),
    (Page::Display, "Waveform"),
    (Page::Display, "Frequencies"),
    (Page::Display, "Minimap"),
    (Page::Sounds, "Note ticks"),
    (Page::Sounds, "Note tick sound"),
    (Page::Sounds, "Tuned lanes"),
    (Page::Sounds, "Metronome"),
    (Page::Sounds, "Metronome follows the grid"),
    (Page::Sounds, "Keep pitch at other speeds"),
    (Page::Sounds, "Metronome sound"),
    (Page::Sounds, "Latency"),
    (Page::Sounds, "Alternate speed"),
    (Page::Sounds, "Snippet length"),
    (Page::Sounds, "Music volume"),
    (Page::Sounds, "Note tick volume"),
    (Page::Sounds, "Metronome volume"),
    (Page::Sounds, "Subdivision volume"),
    (Page::Sounds, "FFmpeg binary"),
    (Page::Sounds, "Beat This! binary"),
    (Page::Sounds, "Mapperatorinator binary"),
    (Page::Autosave, "Autosave unsaved changes"),
    (Page::Autosave, "Wait before saving"),
    (Page::Autosave, "Snapshots in a folder"),
    (Page::Autosave, "Snapshot folder"),
    (Page::Autosave, "Snapshots beside the song"),
    (Page::Autosave, "Snapshot every"),
    (Page::Autosave, "Snapshots kept"),
];

/// The settings `query` finds on `page`: each whose name holds it anywhere, in any case.
fn found(page: Page, query: &str) -> Vec<&'static str> {
    let query = query.trim().to_lowercase();
    SEARCHED
        .iter()
        .filter(|(owner, name)| *owner == page && name.to_lowercase().contains(&query))
        .map(|(_, name)| *name)
        .collect()
}

/// What the sidebar's search holds: what is typed, and the setting last picked from its results,
/// with whether the page has yet to scroll it into view.
#[derive(Clone, Debug, Default)]
struct Search {
    /// What is typed into the search field.
    query: String,
    /// The setting picked from the results, marked on its page.
    picked: Option<&'static str>,
    /// Whether the picked setting still has to be scrolled into view.
    scroll: bool,
}

/// Where the settings window keeps its search between frames.
fn search_id() -> egui::Id {
    egui::Id::unique("settings search")
}

/// The settings window, while `open` is set: a header, a sidebar of pages under a search that
/// lists what it finds under each page, the page chosen, and a footer. Choices take effect as
/// they are made. Says what the window asks of the one around it, if anything.
#[expect(
    clippy::too_many_lines,
    reason = "the window's regions in drawing order"
)]
pub(crate) fn show(
    ctx: &egui::Context,
    settings: &mut Settings,
    open: &mut bool,
    data_folder: Option<&std::path::Path>,
    tools: &ToolsStatus,
) -> Option<Asked> {
    let page_id = egui::Id::unique("settings page");
    let mut page: Page = ctx.data(|data| data.get_temp(page_id)).unwrap_or_default();
    let mut search: Search = ctx
        .data(|data| data.get_temp(search_id()))
        .unwrap_or_default();
    if !*open {
        return None;
    }
    let mut preview = None;
    let space = ctx.content_rect().size();
    let compact = space.x < 650.0;
    let width = if compact {
        (space.x - 24.0).max(260.0)
    } else {
        780.0_f32.min(space.x - 24.0)
    };
    let height = if compact {
        (space.y - 24.0).max(180.0)
    } else {
        (space.y - 48.0).clamp(300.0, 640.0)
    };
    let window = egui::Window::new("Settings")
        .title_bar(false)
        .collapsible(false)
        .frame(
            egui::Frame::window(&ctx.global_style())
                .fill(CANVAS)
                .corner_radius(8)
                .inner_margin(egui::Margin::same(0)),
        )
        .default_size([width, height])
        .min_size(if compact {
            [260.0, 180.0]
        } else {
            [SIDEBAR_W + 300.0, 300.0]
        });
    let window = if compact {
        window
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
    } else {
        window.default_pos(egui::pos2(
            ctx.content_rect().min.x + 12.0,
            ctx.content_rect().min.y + 104.0,
        ))
    };
    window.show(ctx, |window_ui| {
        header(window_ui, open);
        egui::Panel::bottom("settings footer")
            .frame(
                egui::Frame::new()
                    .fill(CANVAS)
                    .inner_margin(egui::Margin::symmetric(16, 12)),
            )
            .show(window_ui, |ui| footer(ui, settings, (open, data_folder)));
        if !compact {
            egui::Panel::left("settings pages")
                .resizable(false)
                .exact_size(SIDEBAR_W)
                .frame(
                    egui::Frame::new()
                        .fill(PANEL)
                        .inner_margin(egui::Margin::symmetric(10, 14)),
                )
                .show(window_ui, |ui| sidebar(ui, &mut page, &mut search));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                left: if compact { 16 } else { 26 },
                right: if compact { 16 } else { 26 },
                top: 22,
                bottom: 8,
            }))
            .show(window_ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
                if compact {
                    let caption = ui.weak("Page");
                    egui::ComboBox::from_id_salt("settings page")
                        .selected_text(page.words().0)
                        .show_ui(ui, |ui| {
                            for choice in Page::ALL {
                                ui.selectable_value(&mut page, choice, choice.words().0);
                            }
                        })
                        .response
                        .labelled_by(caption.id);
                }
                let title = RichText::new(page.words().0)
                    .size(20.0)
                    .strong()
                    .family(crate::style::titles(ui));
                ui.label(title);
                ui.add_space(10.0);
                crate::style::solid_scroll_bars(ui);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match page {
                        Page::Editing => editing(ui, settings),
                        Page::Display => display(ui, settings),
                        Page::Sounds => preview = sounds(ui, settings, tools),
                        Page::Autosave => preview = autosave(ui, settings, data_folder),
                    });
            });
    });
    // A row clears the scroll once it has brought itself into view.
    let scrolled = ctx.data(|data| data.get_temp::<Search>(search_id()));
    if let Some(after) = scrolled.filter(|after| after.picked == search.picked) {
        search.scroll = after.scroll;
    }
    ctx.data_mut(|data| {
        data.insert_temp(page_id, page);
        data.insert_temp(search_id(), search);
    });
    preview
}

/// The window's header: its name and what to expect of it, and the button that closes it.
fn header(ui: &mut egui::Ui, open: &mut bool) {
    egui::Frame::new()
        .fill(PANEL)
        .inner_margin(egui::Margin {
            left: 16,
            right: 8,
            top: 8,
            bottom: 8,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_min_height(28.0);
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(glyph(ui, icon::GEAR_SIX).size(16.0).color(ACCENT));
                let title = RichText::new("Settings")
                    .strong()
                    .size(14.0)
                    .family(crate::style::titles(ui));
                ui.label(title);
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Changes apply at once")
                        .size(12.0)
                        .color(WEAK_TEXT),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let tip = "Close settings (Ctrl+Comma)";
                    if quiet_icon(ui, icon::X, "Close settings", tip).clicked() {
                        *open = false;
                    }
                });
            });
        });
}

/// The footer: restoring the defaults, after asking, and closing.
#[expect(
    clippy::non_ascii_literal,
    reason = "the restore button ends in an ellipsis, since it asks before it acts"
)]
fn footer(
    ui: &mut egui::Ui,
    settings: &mut Settings,
    (open, data_folder): (&mut bool, Option<&std::path::Path>),
) {
    ui.horizontal(|ui| {
        let defaults_tip = "Review a reset of every setting on every page, except the latency \
            calibration and recent songs";
        let restore = ui
            .add(egui::Button::new("Restore defaults…").min_size(egui::vec2(0.0, 28.0)))
            .on_hover_text(defaults_tip);
        restore.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, "Restore defaults")
        });
        egui::Popup::menu(&restore)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
            .show(|popup_ui| {
                popup_ui.set_max_width(320.0);
                popup_ui.label(dialog_title(popup_ui, "Restore defaults?"));
                popup_ui.add_space(4.0);
                popup_ui.label("Every setting on every page returns to its default.");
                popup_ui.label("Latency calibration and recent songs stay.");
                popup_ui.add_space(10.0);
                popup_ui.horizontal(|buttons| {
                    if buttons
                        .add(crate::style::primary("Restore defaults"))
                        .clicked()
                    {
                        // Calibration measures this computer; recent songs and first-start help
                        // are history, not choices.
                        *settings = Settings {
                            audio_latency_ms: settings.audio_latency_ms,
                            input_latency_ms: settings.input_latency_ms,
                            recent: std::mem::take(&mut settings.recent),
                            ffmpeg_offered: settings.ffmpeg_offered,
                            ..Settings::default()
                        };
                    }
                    if buttons.button("Cancel").clicked() {
                        buttons.close();
                    }
                });
            });
        // Where the choices are kept, as they take effect.
        if let Some(folder) = data_folder {
            ui.add_space(12.0);
            ui.label(glyph(ui, icon::FLOPPY_DISK).color(WEAK_TEXT));
            ui.label(
                RichText::new("Saved to app.ron")
                    .size(12.0)
                    .color(WEAK_TEXT),
            )
            .on_hover_text(folder.join("app.ron").display().to_string());
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(egui::Button::new("Close").min_size(egui::vec2(0.0, 28.0)))
                .clicked()
            {
                *open = false;
            }
        });
    });
}

/// The search over every page, then the pages, down the left of the window. While something is
/// typed, each page lists the settings it holds that match, the matching part bold, and a page
/// with none dims; picking one opens its page and marks it there.
fn sidebar(ui: &mut egui::Ui, page: &mut Page, search: &mut Search) {
    ui.spacing_mut().item_spacing.y = 2.0;
    egui::Frame::new()
        .fill(FIELD)
        .stroke(egui::Stroke::new(1.0, EDGE))
        .corner_radius(4)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(glyph(ui, icon::MAGNIFYING_GLASS).color(WEAK_TEXT));
                let field = egui::TextEdit::singleline(&mut search.query)
                    .hint_text("Find a setting")
                    .frame(egui::Frame::NONE)
                    .desired_width(f32::INFINITY);
                let response = ui.add(field);
                ui.ctx().accesskit_node_builder(response.id, |node| {
                    node.set_label("Find a setting");
                });
            });
        });
    ui.add_space(10.0);
    let searching = !search.query.trim().is_empty();
    for choice in Page::ALL {
        let (name, symbol) = choice.words();
        let matches = if searching {
            found(choice, &search.query)
        } else {
            Vec::new()
        };
        let chosen = *page == choice;
        let dim = searching && matches.is_empty();
        if crate::style::nav_item(ui, (name, symbol), (chosen, dim, true)).clicked() {
            *page = choice;
        }
        for setting in matches {
            if result_button(ui, setting, &search.query).clicked() {
                *page = choice;
                search.picked = Some(setting);
                search.scroll = true;
            }
        }
    }
}

/// A setting search found, under its page, the part matching `query` in bold.
fn result_button(ui: &mut egui::Ui, setting: &str, query: &str) -> egui::Response {
    let mut job = egui::text::LayoutJob::default();
    let plain = egui::TextFormat::simple(egui::FontId::proportional(12.5), WEAK_TEXT);
    let bold = egui::TextFormat::simple(egui::FontId::new(12.5, crate::style::titles(ui)), TEXT);
    let lower = setting.to_lowercase();
    let needle = query.trim().to_lowercase();
    match lower.find(&needle).filter(|_| lower.len() == setting.len()) {
        Some(start) => {
            let end = start.saturating_add(needle.len());
            job.append(setting.get(..start).unwrap_or_default(), 0.0, plain.clone());
            job.append(setting.get(start..end).unwrap_or_default(), 0.0, bold);
            job.append(setting.get(end..).unwrap_or_default(), 0.0, plain);
        }
        None => job.append(setting, 0.0, plain),
    }
    ui.horizontal(|ui| {
        ui.add_space(30.0);
        let button = egui::Button::new(job).frame_when_inactive(false);
        let response = ui.add(button);
        let named = setting.to_owned();
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &named));
        response
    })
    .inner
}

/// One setting: its name and what it does on the left, its control on the right, labelled by
/// the name.
fn row(ui: &mut egui::Ui, name: &str, about: &str, control: impl FnOnce(&mut egui::Ui, egui::Id)) {
    let mut search: Search = ui
        .data(|data| data.get_temp(search_id()))
        .unwrap_or_default();
    let picked = search.picked == Some(name);
    ui.add_space(10.0);
    // The control's width as it last drew, so the words take all the room it leaves.
    let measured = ui.scope_id().with(("control width", name));
    let control_w = ui
        .data(|data| data.get_temp::<f32>(measured))
        .unwrap_or(CONTROL_W);
    let shown = ui.horizontal(|ui| {
        let caption_width = (ui.available_width() - control_w - 24.0).max(80.0);
        let caption = ui
            .vertical(|ui| {
                ui.set_width(caption_width);
                ui.spacing_mut().item_spacing.y = 4.0;
                let caption = ui
                    .horizontal(|ui| {
                        let title = RichText::new(name)
                            .size(13.0)
                            .family(crate::style::titles(ui))
                            .color(TEXT);
                        let caption = ui.label(title).id;
                        if picked {
                            let (dot, _) = ui
                                .allocate_exact_size(egui::Vec2::splat(6.0), egui::Sense::hover());
                            ui.painter().circle_filled(dot.center(), 3.0, FOCUS);
                        }
                        caption
                    })
                    .inner;
                ui.label(RichText::new(about).size(12.0).color(WEAK_TEXT));
                caption
            })
            .inner;
        let drawn = ui
            .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let start = ui.cursor().right();
                control(ui, caption);
                start - ui.min_rect().left()
            })
            .inner;
        ui.data_mut(|data| data.insert_temp(measured, drawn.min(CONTROL_W * 2.0)));
    });
    if picked && search.scroll {
        shown.response.scroll_to_me(Some(egui::Align::Center));
        search.scroll = false;
        ui.data_mut(|data| data.insert_temp(search_id(), search));
    }
    ui.add_space(10.0);
    let line = ui.available_rect_before_wrap();
    ui.painter()
        .hline(line.x_range(), line.top(), egui::Stroke::new(1.0, EDGE));
    ui.add_space(1.0);
}

/// Controls for placing notes and for opening a chart.
fn editing(ui: &mut egui::Ui, settings: &mut Settings) {
    let name = "Move on a snap after placing a note";
    row(
        ui,
        name,
        "Once the lane keys that placed it come up.",
        |ui, _| {
            switch(ui, &mut settings.auto_jump, name);
        },
    );
    let keep_time_name = "Keep notes where they sound when a BPM changes";
    row(
        ui,
        keep_time_name,
        "Off, the notes a changed BPM times stay on their beats and move with the grid.",
        |ui, _| {
            switch(ui, &mut settings.notes_keep_time, keep_time_name);
        },
    );
    row(
        ui,
        "Default snap",
        "The snap a song opens on.",
        |ui, caption| {
            egui::ComboBox::from_id_salt("snap")
                .selected_text(format!("1/{}", settings.snap.get()))
                .icon(crate::style::chevron_icon)
                .width(140.0)
                .show_ui(ui, |ui| {
                    for snap in SNAPS {
                        let text = format!("1/{}", snap.get());
                        ui.selectable_value(&mut settings.snap, snap, text);
                    }
                })
                .response
                .labelled_by(caption);
        },
    );
    row(
        ui,
        "Default zoom",
        "How close the notefield opens.",
        |ui, caption| {
            let mut percent = f64::from(settings.zoom.percent());
            let range = f64::from(ZoomPercent::MIN)..=f64::from(ZoomPercent::MAX);
            let zoom = crate::style::slider(ui, &mut percent, range, ("%", 0));
            if zoom.labelled_by(caption).changed() {
                settings.zoom = round_percent(percent).into();
            }
        },
    );
}

/// Controls for the interface size and the notefield's appearance.
fn display(ui: &mut egui::Ui, settings: &mut Settings) {
    row(
        ui,
        "Interface size",
        "How large the whole window draws.",
        |ui, caption| {
            egui::ComboBox::from_id_salt("scale")
                .selected_text(percent(settings.scale.factor()))
                .show_ui(ui, |ui| {
                    for scale in SCALES {
                        ui.selectable_value(&mut settings.scale, scale.into(), percent(scale));
                    }
                })
                .response
                .labelled_by(caption);
        },
    );
    row(
        ui,
        "Notefield",
        "Which way notes travel past the now line.",
        |ui, caption| {
            egui::ComboBox::from_id_salt("direction")
                .selected_text(settings.direction.name())
                .width(210.0)
                .show_ui(ui, |ui| {
                    for direction in Direction::ALL {
                        ui.selectable_value(&mut settings.direction, direction, direction.name());
                    }
                })
                .response
                .labelled_by(caption);
        },
    );
    let name = "Waveform";
    row(
        ui,
        name,
        "The song's audio in a strip beside the lanes.",
        |ui, _| {
            switch(ui, &mut settings.waveform, name);
        },
    );
    let frequencies_name = "Frequencies";
    row(
        ui,
        frequencies_name,
        "The strip shows how loud each pitch is, low to high, instead of the waveform.",
        |ui, _| {
            switch(ui, &mut settings.frequencies, frequencies_name);
        },
    );
    let minimap_name = "Minimap";
    row(
        ui,
        minimap_name,
        "The whole chart in a strip beside the notefield; click or drag it to jump there.",
        |ui, _| {
            switch(ui, &mut settings.minimap, minimap_name);
        },
    );
}

/// The sounds page's note tick rows: whether they sound, and what with.
fn note_ticks(ui: &mut egui::Ui, settings: &mut Settings) {
    let about = "A tick on each note as it passes. F4 turns it on and off.";
    row(ui, "Note ticks", about, |ui, _| {
        switch(ui, &mut settings.note_ticks, "Note ticks");
    });
    let sound_about = "The click, the beep, or a synthesised hit sound, public domain.";
    row(ui, "Note tick sound", sound_about, |ui, caption| {
        let sound = &mut settings.tick_sound;
        egui::ComboBox::from_id_salt("note ticks")
            .selected_text(sound.name())
            .show_ui(ui, |ui| {
                for choice in Sound::ALL {
                    ui.selectable_value(sound, choice, choice.name());
                }
            })
            .response
            .labelled_by(caption);
    });
}

/// The sounds page. Says which metronome to preview, when its button was pressed.
fn sounds(ui: &mut egui::Ui, settings: &mut Settings, tools: &ToolsStatus) -> Option<Asked> {
    note_ticks(ui, settings);
    sound_switches(ui, settings);
    let mut asked = None;
    metronome_sound(ui, settings, &mut asked);
    latency(ui, settings, &mut asked);
    playback_speed(ui, settings);
    snippet_length(ui, settings);
    volume_rows(ui, settings);
    ui.add_space(12.0);
    let caption = ui.label("FFmpeg binary");
    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut settings.ffmpeg_path)
                .hint_text("Use ffmpeg on the PATH")
                .desired_width(150.0),
        )
        .labelled_by(caption.id);
        if ui.button("Choose FFmpeg").clicked() {
            asked = Some(Asked::ChooseFfmpeg);
        }
        if ui
            .add_enabled(
                matches!(tools.ffmpeg, FfmpegStatus::Missing),
                egui::Button::new("Install help"),
            )
            .clicked()
        {
            asked = Some(Asked::InstallFfmpeg);
        }
    });
    match &tools.ffmpeg {
        FfmpegStatus::Unknown => {
            ui.weak("Checking for FFmpeg.");
        }
        FfmpegStatus::Missing => {
            ui.weak("FFmpeg not found at the configured path or on the PATH.");
        }
        FfmpegStatus::Downloading(share) => {
            ui.weak(format!("Downloading ffmpeg, {:.0}%", share * 100.0));
        }
        FfmpegStatus::Found(path) => {
            ui.weak(format!("Found: {}", path.display()));
        }
    }
    tracker_binary(
        ui,
        "Beat This! binary",
        "Use beatthis-cli beside charter or on the PATH",
        "Choose Beat This!",
        "Install Beat This!",
        "Beat This!",
        "beatthis-cli",
        &mut settings.beatthis_path,
        &tools.beatthis,
        charter_session::Tracker::BeatThis,
        &mut asked,
    );
    tracker_binary(
        ui,
        "Mapperatorinator binary",
        "Use timingator-cli beside charter or on the PATH",
        "Choose Mapperatorinator",
        "Install Mapperatorinator",
        "Mapperatorinator",
        "timingator-cli",
        &mut settings.mapperatorinator_path,
        &tools.mapperatorinator,
        charter_session::Tracker::Mapperatorinator,
        &mut asked,
    );
    asked
}

/// Path picker, install button, and live probe status for one standalone timing tracker binary.
#[expect(
    clippy::too_many_arguments,
    reason = "renders one self-contained binary row for Beat This! or Mapperatorinator"
)]
fn tracker_binary(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    choose_label: &str,
    install_label: &str,
    name: &str,
    cli_name: &str,
    path: &mut String,
    status: &BinaryStatus,
    tracker: charter_session::Tracker,
    asked: &mut Option<Asked>,
) {
    ui.add_space(10.0);
    let caption = ui.label(label);
    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(path)
                .hint_text(hint)
                .desired_width(150.0),
        )
        .labelled_by(caption.id);
        if ui.button(choose_label).clicked() {
            *asked = Some(Asked::ChooseTracker(tracker));
        }
        if ui
            .add_enabled(
                matches!(status, BinaryStatus::Missing),
                egui::Button::new(install_label),
            )
            .clicked()
        {
            *asked = Some(Asked::InstallTracker(tracker));
        }
    });
    match status {
        BinaryStatus::Unknown => {
            ui.weak(format!("Checking for {name}."));
        }
        BinaryStatus::Missing => {
            ui.weak(format!(
                "{name} not found at the configured path, beside charter, or on the PATH."
            ));
        }
        BinaryStatus::Downloading(share) => {
            ui.weak(format!("Downloading {cli_name}, {:.0}%", share * 100.0));
        }
        BinaryStatus::Found(found) => {
            ui.weak(format!("Found: {}", found.display()));
        }
    }
}

/// The sounds page's boolean rows.
fn sound_switches(ui: &mut egui::Ui, settings: &mut Settings) {
    let name = "Tuned lanes";
    let about = "Each lane ticks in its own pitch, lowest on the left, a whole tone apart and an \
        octave at most across. Shift+F4 turns it on and off.";
    row(ui, name, about, |ui, _| {
        switch(ui, &mut settings.tuned_lanes, name);
    });
    let metronome_about =
        "A tick on each beat, accented on each measure's first. F3 turns it on and off.";
    row(ui, "Metronome", metronome_about, |ui, _| {
        switch(ui, &mut settings.metronome, "Metronome");
    });
    let grid_name = "Metronome follows the grid";
    let grid_about =
        "A click on every line of the timing window's grid, the ones between beats quieter.";
    row(ui, grid_name, grid_about, |ui, _| {
        switch(ui, &mut settings.metronome_grid, grid_name);
    });
    let pitch_name = "Keep pitch at other speeds";
    let pitch_about = "Slowed or sped-up audio keeps its pitch from 10% to 200%; outside that, and with \
        this off, its pitch follows its speed.";
    row(ui, pitch_name, pitch_about, |ui, _| {
        switch(ui, &mut settings.keep_pitch, pitch_name);
    });
}

/// The sounds page's metronome sound row.
fn metronome_sound(ui: &mut egui::Ui, settings: &mut Settings, asked: &mut Option<Asked>) {
    let metronome_sound_about = "Synthesised click pairs, public domain.";
    row(
        ui,
        "Metronome sound",
        metronome_sound_about,
        |ui, caption| {
            let tip = "Play a measure of it";
            if quiet_icon(ui, icon::PLAY, "Preview the metronome", tip).clicked() {
                *asked = Some(Asked::Preview(settings.metronome_sound));
            }
            let kit = &mut settings.metronome_sound;
            egui::ComboBox::from_id_salt("metronome sound")
                .selected_text(kit.name())
                .height(f32::INFINITY)
                .show_ui(ui, |ui| {
                    for choice in Kit::ALL {
                        ui.selectable_value(kit, choice, choice.name());
                    }
                })
                .response
                .labelled_by(caption);
        },
    );
}

/// The sounds page's latency-calibration row.
#[expect(
    clippy::non_ascii_literal,
    reason = "the calibration button displays an ellipsis"
)]
fn latency(ui: &mut egui::Ui, settings: &Settings, asked: &mut Option<Asked>) {
    let latency_about = format!(
        "Audio {:+.0} ms, input {:+.0} ms. Align the flash to the click, then tap along.",
        settings.audio_latency_ms.ms(),
        settings.input_latency_ms.ms()
    );
    row(ui, "Latency", &latency_about, |ui, _| {
        if ui.button("Calibrate…").clicked() {
            *asked = Some(Asked::Calibrate);
        }
    });
}

/// The sounds page's alternate-rate row.
fn playback_speed(ui: &mut egui::Ui, settings: &mut Settings) {
    let speed_about = "The speed R switches to in the timing window, to hear flams slowed down.";
    row(ui, "Alternate speed", speed_about, |ui, caption| {
        let mut percent = settings.rate_b.factor() * 100.0;
        let range = (AlternateRate::MIN * 100.0)..=(AlternateRate::MAX * 100.0);
        let slider = crate::style::slider(ui, &mut percent, range, ("%", 0));
        if slider.labelled_by(caption).changed() {
            settings.rate_b = (percent.round() / 100.0).into();
        }
    });
}

/// The sounds page's row for how much Q and W play.
fn snippet_length(ui: &mut egui::Ui, settings: &mut Settings) {
    let about = "How much Q and W play before and after the cursor.";
    row(ui, "Snippet length", about, |ui, caption| {
        let mut ms = f64::from(settings.snippet_ms.get());
        let range = f64::from(SnippetMs::MIN)..=f64::from(SnippetMs::MAX);
        let slider = crate::style::slider(ui, &mut ms, range, (" ms", 0));
        if slider.labelled_by(caption).changed() {
            settings.snippet_ms = whole_tens(ms).into();
        }
    });
}

/// The sounds page's volume rows.
fn volume_rows(ui: &mut egui::Ui, settings: &mut Settings) {
    let volumes = &mut settings.volumes;
    for (volume_name, volume_about, gain) in [
        ("Music volume", "The song's audio.", &mut volumes.music),
        (
            "Note tick volume",
            "The tick on each note.",
            &mut volumes.ticks,
        ),
        (
            "Metronome volume",
            "The metronome's clicks.",
            &mut volumes.metronome,
        ),
        (
            "Subdivision volume",
            "Clicks between beats, as a share of the metronome's.",
            &mut volumes.subdivision,
        ),
    ] {
        row(ui, volume_name, volume_about, |ui, caption| {
            volume(ui, gain).labelled_by(caption);
        });
    }
}

/// A slider setting `gain` in percent.
pub(crate) fn volume(ui: &mut egui::Ui, gain: &mut Gain) -> egui::Response {
    let mut percent = f64::from(gain.amplitude()) * 100.0;
    let response = crate::style::slider(ui, &mut percent, 0.0..=100.0, ("%", 0));
    if response.changed() {
        *gain = Gain::from(round_percent(percent) / 100.0);
    }
    response
}

/// `percent` to the nearest whole percent, as a setting holds it.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "a whole percentage from a slider, well inside an f32"
)]
const fn round_percent(percent: f64) -> f32 {
    percent.round() as f32
}

/// `ms` to the nearest ten milliseconds, as the snippet length steps.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a slider's milliseconds, kept between zero and a second"
)]
fn whole_tens(ms: f64) -> u32 {
    ((ms / 10.0).round().clamp(0.0, 1000.0) as u32).saturating_mul(10)
}

/// The autosave page: the crash-recovery file, then snapshots. Says when the user asked to choose
/// the snapshot folder. `data_folder` is charter's own, when the host has one.
fn autosave(
    ui: &mut egui::Ui,
    settings: &mut Settings,
    data_folder: Option<&std::path::Path>,
) -> Option<Asked> {
    let name = "Autosave unsaved changes";
    row(
        ui,
        name,
        "The next start offers them back after a crash.",
        |ui, _| {
            switch(ui, &mut settings.autosave, name);
        },
    );
    row(
        ui,
        "Wait before saving",
        "How long changes sit before they are kept.",
        |ui, caption| {
            let mut seconds = settings.autosave_seconds.get();
            let wait = egui::DragValue::new(&mut seconds)
                .range(AutosaveSeconds::MIN..=AutosaveSeconds::MAX)
                .suffix(" s");
            if ui
                .add_enabled(settings.autosave, wait)
                .labelled_by(caption)
                .changed()
            {
                settings.autosave_seconds = seconds.into();
            }
        },
    );
    if let Some(folder) = data_folder {
        ui.weak(format!(
            "The recovery file and these settings are kept in {}.",
            folder.display()
        ));
    }
    ui.add_space(10.0);
    snapshots(ui, settings, data_folder)
}

/// The autosave page's snapshot rows: where timestamped copies of a changed song go, how often,
/// and how many are kept. Says when the user asked to choose the folder.
#[expect(
    clippy::non_ascii_literal,
    reason = "the snapshot-folder chooser displays an ellipsis"
)]
fn snapshots(
    ui: &mut egui::Ui,
    settings: &mut Settings,
    data_folder: Option<&std::path::Path>,
) -> Option<Asked> {
    let mut asked = None;
    let name = "Snapshots in a folder";
    let about =
        "Every few minutes, a dated copy of a changed song, each song in a folder of its own.";
    row(ui, name, about, |ui, _| {
        switch(ui, &mut settings.snapshots_in_folder, name);
    });
    let shown = settings.snapshot_folder.as_deref().map_or_else(
        || {
            data_folder.map_or_else(
                || "charter's data folder".to_owned(),
                |data| data.join("snapshots").display().to_string(),
            )
        },
        |folder| folder.display().to_string(),
    );
    row(ui, "Snapshot folder", &shown, |ui, _| {
        let chooser = ui.add_enabled(settings.snapshots_in_folder, egui::Button::new("Choose…"));
        if chooser.clicked() {
            asked = Some(Asked::ChooseSnapshotFolder);
        }
        let custom = settings.snapshot_folder.is_some();
        if ui
            .add_enabled(custom, egui::Button::new("Default"))
            .clicked()
        {
            settings.snapshot_folder = None;
        }
    });
    let beside_name = "Snapshots beside the song";
    let beside_about =
        "The same copies in an autosaves folder beside the song's file, once it is saved.";
    row(ui, beside_name, beside_about, |ui, _| {
        switch(ui, &mut settings.snapshots_beside_song, beside_name);
    });
    let on = settings.snapshots_in_folder || settings.snapshots_beside_song;
    row(
        ui,
        "Snapshot every",
        "A song unchanged since its last copy is not copied again.",
        |ui, caption| {
            let mut minutes = settings.snapshot_minutes.get();
            let every = egui::DragValue::new(&mut minutes)
                .range(SnapshotMinutes::MIN..=SnapshotMinutes::MAX)
                .suffix(" min");
            if ui.add_enabled(on, every).labelled_by(caption).changed() {
                settings.snapshot_minutes = minutes.into();
            }
        },
    );
    row(
        ui,
        "Snapshots kept",
        "Each folder keeps this many of a song, the oldest going first.",
        |ui, caption| {
            let mut kept = settings.snapshots_kept.get();
            let control =
                egui::DragValue::new(&mut kept).range(SnapshotsKept::MIN..=SnapshotsKept::MAX);
            if ui.add_enabled(on, control).labelled_by(caption).changed() {
                settings.snapshots_kept = kept.into();
            }
        },
    );
    asked
}

/// `factor` displayed as a percentage rounded to a whole number.
fn percent(factor: f32) -> String {
    format!("{:.0}%", factor * 100.0)
}

#[cfg(test)]
mod tests {

    use super::*;
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn dragging_the_settings_windows_corner_resizes_it() {
        let mut harness = Harness::builder()
            .allow_missing_glyphs()
            .with_size(egui::vec2(1000.0, 700.0))
            .build_ui_state(
                |ui, (settings, open): &mut (Settings, bool)| {
                    show(ui.ctx(), settings, open, None, &ToolsStatus::default());
                },
                (Settings::default(), true),
            );
        harness.run();
        let area = |shown: &Harness<'_, (Settings, bool)>| {
            shown
                .ctx
                .memory(|memory| {
                    let window = memory
                        .layer_ids()
                        .find(|layer| layer.order == egui::Order::Middle)?;
                    memory.area_rect(window.id)
                })
                .unwrap()
        };
        let before = area(&harness);
        let corner = before.max - egui::vec2(2.0, 2.0);
        harness.hover_at(corner);
        harness.event(egui::Event::PointerButton {
            pos: corner,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
        let to = corner + egui::vec2(-120.0, -80.0);
        harness.hover_at(to);
        harness.event(egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
        let after = area(&harness);
        assert!(
            after.width() < before.width() - 60.0,
            "{before:?} {after:?}"
        );
        assert!(
            after.height() < before.height() - 40.0,
            "{before:?} {after:?}"
        );
    }

    #[test]
    fn settings_pages_and_controls_fit_a_narrow_window() {
        let mut harness = Harness::builder()
            .allow_missing_glyphs()
            .with_size(egui::vec2(400.0, 300.0))
            .build_ui_state(
                |ui, (settings, open): &mut (Settings, bool)| {
                    show(ui.ctx(), settings, open, None, &ToolsStatus::default());
                },
                (Settings::default(), true),
            );
        harness.run();
        harness.get_by_label("Page").click();
        harness.run();
        let display = harness.get_by_label("Display");
        assert!(display.rect().left() >= 0.0, "{:?}", display.rect());
        assert!(display.rect().right() <= 400.0, "{:?}", display.rect());
        display.click();
        harness.run();
        let size = harness.get_by_label("Interface size");
        assert!(size.rect().left() >= 0.0, "{:?}", size.rect());
        assert!(size.rect().right() <= 400.0, "{:?}", size.rect());
    }

    fn settings_window() -> Harness<'static, (Settings, bool)> {
        let mut harness = Harness::builder().allow_missing_glyphs().build_ui_state(
            |ui, (settings, open): &mut (Settings, bool)| {
                show(ui.ctx(), settings, open, None, &ToolsStatus::default());
            },
            (Settings::default(), true),
        );
        harness.run();
        harness
    }

    fn page(harness: &mut Harness<'_, (Settings, bool)>, name: &str) {
        harness.get_by_role_and_label(Role::Button, name).click();
        harness.run();
    }

    #[test]
    fn searching_lists_each_match_under_its_page_and_a_match_opens_its_page() {
        let mut harness = settings_window();
        harness.get_by_label("Find a setting").click();
        harness.run();
        harness.get_by_label("Find a setting").type_text("folder");
        harness.run();
        assert!(
            harness.query_by_label("Snapshots kept").is_none(),
            "Editing shows"
        );
        assert!(harness.query_by_label("Snapshots in a folder").is_some());
        harness.get_by_label("Snapshot folder").click();
        harness.run();
        assert!(harness.query_by_label("Snapshots kept").is_some());
    }

    #[test]
    fn every_setting_search_finds_is_a_row_on_its_page() {
        let mut harness = settings_window();
        for chosen in Page::ALL {
            page(&mut harness, chosen.words().0);
            for (owner, name) in SEARCHED {
                if *owner == chosen {
                    assert!(
                        harness.query_all_by_label(name).next().is_some(),
                        "{name} is not on {chosen:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn editing_and_display_controls_change_the_settings_they_name() {
        let mut harness = settings_window();
        harness
            .get_by_role_and_label(Role::CheckBox, "Move on a snap after placing a note")
            .click();
        harness.run();
        assert!(!harness.state().0.auto_jump);
        harness
            .get_by_role_and_label(
                Role::CheckBox,
                "Keep notes where they sound when a BPM changes",
            )
            .click();
        harness.run();
        assert!(!harness.state().0.notes_keep_time);
        harness.get_by_label("Default snap").click();
        harness.run();
        harness.get_by_label("1/24").click();
        harness.run();
        assert_eq!(harness.state().0.snap.get(), 24);

        page(&mut harness, "Display");
        harness.get_by_label("Interface size").click();
        harness.run();
        harness.get_by_label("125%").click();
        harness.run();
        assert!((harness.state().0.scale.factor() - 1.25).abs() < f32::EPSILON);
        harness.get_by_label("Notefield").click();
        harness.run();
        harness
            .get_by_label("Horizontal, notes travel left")
            .click();
        harness.run();
        assert_eq!(harness.state().0.direction, Direction::Left);
        for (name, initial) in [
            ("Waveform", true),
            ("Frequencies", false),
            ("Minimap", true),
        ] {
            harness.get_by_role_and_label(Role::CheckBox, name).click();
            harness.run();
            let value = match name {
                "Waveform" => harness.state().0.waveform,
                "Frequencies" => harness.state().0.frequencies,
                _ => harness.state().0.minimap,
            };
            assert_ne!(value, initial, "{name}");
        }
    }

    #[test]
    fn sounds_and_autosave_pages_apply_their_switches_and_sound_choices() {
        let mut harness = settings_window();
        page(&mut harness, "Sounds");
        for (name, before) in [
            ("Note ticks", false),
            ("Tuned lanes", false),
            ("Metronome", false),
            ("Metronome follows the grid", false),
            ("Keep pitch at other speeds", true),
        ] {
            harness
                .get_by_role_and_label(Role::CheckBox, name)
                .scroll_to_me();
            harness.run();
            harness.get_by_role_and_label(Role::CheckBox, name).click();
            harness.run();
            let after = match name {
                "Note ticks" => harness.state().0.note_ticks,
                "Tuned lanes" => harness.state().0.tuned_lanes,
                "Metronome" => harness.state().0.metronome,
                "Metronome follows the grid" => harness.state().0.metronome_grid,
                _ => harness.state().0.keep_pitch,
            };
            assert_ne!(after, before, "{name}");
        }
        harness.get_by_label("Note tick sound").scroll_to_me();
        harness.run();
        harness.get_by_label("Note tick sound").click();
        harness.run();
        harness.get_by_label("Clap").click();
        harness.run();
        assert_eq!(harness.state().0.tick_sound, Sound::Clap);
        page(&mut harness, "Autosave");
        harness
            .get_by_role_and_label(Role::CheckBox, "Autosave unsaved changes")
            .click();
        harness.run();
        assert_eq!(harness.state().0.autosave_after(), None);
    }

    #[test]
    fn the_ffmpeg_binary_path_can_be_typed_in_settings() {
        let mut harness = settings_window();
        page(&mut harness, "Sounds");
        harness.get_by_label("FFmpeg binary").scroll_to_me();
        harness.run();
        let path = harness.get_by_role_and_label(Role::TextInput, "FFmpeg binary");
        path.focus();
        path.type_text("/tools/ffmpeg");
        harness.run();
        assert_eq!(harness.state().0.ffmpeg_path, "/tools/ffmpeg");
    }

    #[test]
    fn choosing_an_ffmpeg_binary_asks_the_host_for_a_file() {
        let mut harness = Harness::builder().allow_missing_glyphs().build_ui_state(
            |ui, (settings, open, asked): &mut (Settings, bool, Option<Asked>)| {
                *asked = show(ui.ctx(), settings, open, None, &ToolsStatus::default()).or(*asked);
            },
            (Settings::default(), true, None),
        );
        harness.run();
        harness.get_by_label("Sounds").click();
        harness.run();
        harness.get_by_label("Choose FFmpeg").scroll_to_me();
        harness.run();
        harness.get_by_label("Choose FFmpeg").click();
        harness.run();
        assert_eq!(harness.state().2, Some(Asked::ChooseFfmpeg));
    }

    #[test]
    fn snapshots_show_the_chosen_folder_and_default_restores_the_data_folder() {
        let mut harness = Harness::builder().allow_missing_glyphs().build_ui_state(
            |ui, (settings, open, asked): &mut (Settings, bool, Option<Asked>)| {
                *asked = show(
                    ui.ctx(),
                    settings,
                    open,
                    Some(std::path::Path::new("/data/charter")),
                    &ToolsStatus::default(),
                );
            },
            (Settings::default(), true, None),
        );
        harness.run();
        harness.get_by_label("Autosave").click();
        harness.run();
        assert!(harness.query_by_label("/data/charter/snapshots").is_some());
        harness.state_mut().0.snapshot_folder = Some("/music/copies".into());
        harness.run();
        assert!(harness.query_by_label("/music/copies").is_some());
        harness.get_by_label("Default").click();
        harness.run();
        assert_eq!(harness.state().0.snapshot_folder, None);
        assert!(harness.query_by_label("/data/charter/snapshots").is_some());
    }

    #[test]
    #[expect(
        clippy::non_ascii_literal,
        reason = "the test finds the calibration button by its displayed ellipsis"
    )]
    fn sound_preview_and_calibration_buttons_ask_for_their_distinct_actions() {
        let mut harness = Harness::builder().allow_missing_glyphs().build_ui_state(
            |ui, (settings, open, asked): &mut (Settings, bool, Option<Asked>)| {
                *asked = show(ui.ctx(), settings, open, None, &ToolsStatus::default()).or(*asked);
            },
            (Settings::default(), true, None),
        );
        harness.run();
        harness.get_by_label("Sounds").click();
        harness.run();
        harness.get_by_label("Metronome sound").scroll_to_me();
        harness.run();
        harness.get_by_label("Metronome sound").click();
        harness.run();
        harness.get_by_label("Shaker burst").click();
        harness.run();
        assert_eq!(harness.state().0.metronome_sound, Kit::ShakerBurst);
        harness.get_by_label("Preview the metronome").click();
        harness.run();
        assert_eq!(harness.state().2, Some(Asked::Preview(Kit::ShakerBurst)));
        harness.state_mut().2 = None;
        harness.get_by_label("Calibrate…").scroll_to_me();
        harness.run();
        harness.get_by_label("Calibrate…").click();
        harness.run();
        assert_eq!(harness.state().2, Some(Asked::Calibrate));
    }

    #[test]
    fn restoring_defaults_waits_for_confirmation_on_every_page() {
        let changed = Settings {
            auto_jump: false,
            direction: Direction::Left,
            metronome: true,
            autosave: false,
            audio_latency_ms: 12.0.into(),
            input_latency_ms: (-8.0).into(),
            recent: vec![std::path::PathBuf::from("/songs/last.json")],
            ffmpeg_offered: true,
            ..Settings::default()
        };
        let mut harness = Harness::builder().allow_missing_glyphs().build_ui_state(
            |ui, (settings, open): &mut (Settings, bool)| {
                show(ui.ctx(), settings, open, None, &ToolsStatus::default());
            },
            (changed.clone(), true),
        );
        harness.run();
        harness.get_by_label("Restore defaults").click();
        harness.run();
        assert_eq!(harness.state().0, changed, "the first click only asks");
        assert!(
            harness
                .query_by_label_contains("Every setting on every page")
                .is_some()
        );
        assert!(
            harness
                .query_by_label_contains("Latency calibration and recent songs")
                .is_some()
        );

        harness
            .query_all_by_label("Restore defaults")
            .last()
            .unwrap()
            .click();
        harness.run();
        assert_eq!(
            harness.state().0,
            Settings {
                audio_latency_ms: 12.0.into(),
                input_latency_ms: (-8.0).into(),
                recent: vec![std::path::PathBuf::from("/songs/last.json")],
                ffmpeg_offered: true,
                ..Settings::default()
            }
        );
    }

    #[test]
    fn cancel_and_escape_leave_settings_unchanged() {
        let mut harness = settings_window();
        harness.state_mut().0.zoom = 175.0.into();
        harness.run();

        harness.get_by_label("Restore defaults").click();
        harness.run();
        assert!((harness.state().0.zoom.percent() - 175.0).abs() < f32::EPSILON);
        harness.get_by_label("Cancel").click();
        harness.run();
        assert!((harness.state().0.zoom.percent() - 175.0).abs() < f32::EPSILON);

        harness.get_by_label("Restore defaults").click();
        harness.run();
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!((harness.state().0.zoom.percent() - 175.0).abs() < f32::EPSILON);
        assert!(
            harness
                .query_by_label_contains("Every setting on every page")
                .is_none()
        );
    }

    #[test]
    fn restoring_defaults_keeps_the_two_calibrations() {
        let mut harness = Harness::builder().allow_missing_glyphs().build_ui_state(
            |ui, (settings, open): &mut (Settings, bool)| {
                show(ui.ctx(), settings, open, None, &ToolsStatus::default());
            },
            (
                Settings {
                    zoom: 175.0.into(),
                    audio_latency_ms: 12.0.into(),
                    input_latency_ms: (-8.0).into(),
                    ..Settings::default()
                },
                true,
            ),
        );
        harness.run();
        harness.get_by_label("Restore defaults").click();
        harness.run();
        harness
            .query_all_by_label("Restore defaults")
            .last()
            .unwrap()
            .click();
        harness.run();
        assert!((harness.state().0.zoom.percent() - 100.0).abs() < f32::EPSILON);
        assert!((harness.state().0.audio_latency_ms.ms() - 12.0).abs() < f64::EPSILON);
        assert!((harness.state().0.input_latency_ms.ms() + 8.0).abs() < f64::EPSILON);
    }

    #[test]
    fn restoring_defaults_does_not_repeat_the_first_startup_ffmpeg_offer() {
        let mut harness = Harness::builder().allow_missing_glyphs().build_ui_state(
            |ui, (settings, open): &mut (Settings, bool)| {
                show(ui.ctx(), settings, open, None, &ToolsStatus::default());
            },
            (
                Settings {
                    ffmpeg_path: "/tools/ffmpeg".into(),
                    ffmpeg_offered: true,
                    ..Settings::default()
                },
                true,
            ),
        );
        harness.run();
        harness.get_by_label("Restore defaults").click();
        harness.run();
        harness
            .query_all_by_label("Restore defaults")
            .last()
            .unwrap()
            .click();
        harness.run();
        assert!(harness.state().0.ffmpeg_offered);
        assert!(harness.state().0.ffmpeg_path.is_empty());
    }

    #[test]
    fn zoom_speed_and_each_volume_slider_change_their_own_setting() {
        let mut harness = settings_window();
        harness
            .get_by_role_and_label(Role::Slider, "Default zoom")
            .click();
        harness.run();
        assert!((harness.state().0.zoom.percent() - 100.0).abs() > 1.0);

        page(&mut harness, "Sounds");
        harness
            .get_by_role_and_label(Role::Slider, "Alternate speed")
            .scroll_to_me();
        harness.run();
        harness
            .get_by_role_and_label(Role::Slider, "Alternate speed")
            .click();
        harness.run();
        assert!((harness.state().0.rate_b.factor() - 0.6).abs() > 0.01);
        harness
            .get_by_role_and_label(Role::Slider, "Snippet length")
            .scroll_to_me();
        harness.run();
        harness
            .get_by_role_and_label(Role::Slider, "Snippet length")
            .click();
        harness.run();
        assert_ne!(harness.state().0.snippet_ms.get(), 200);
        harness.state_mut().0.volumes.subdivision = Gain::from(0.0);
        harness.run();
        for label in [
            "Music volume",
            "Note tick volume",
            "Metronome volume",
            "Subdivision volume",
        ] {
            let before = match label {
                "Music volume" => harness.state().0.volumes.music,
                "Note tick volume" => harness.state().0.volumes.ticks,
                "Metronome volume" => harness.state().0.volumes.metronome,
                _ => harness.state().0.volumes.subdivision,
            };
            harness
                .get_by_role_and_label(Role::Slider, label)
                .scroll_to_me();
            harness.run();
            harness.get_by_role_and_label(Role::Slider, label).click();
            harness.run();
            let after = match label {
                "Music volume" => harness.state().0.volumes.music,
                "Note tick volume" => harness.state().0.volumes.ticks,
                "Metronome volume" => harness.state().0.volumes.metronome,
                _ => harness.state().0.volumes.subdivision,
            };
            assert_ne!(after, before, "{label}");
        }
    }

    #[test]
    fn autosave_wait_can_change_only_while_autosave_is_on() {
        let mut harness = settings_window();
        page(&mut harness, "Autosave");
        let wait = harness.get_by_label("Wait before saving");
        wait.focus();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        wait.type_text("12");
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert_eq!(harness.state().0.autosave_after(), Some(12.0));
        harness
            .get_by_role_and_label(Role::CheckBox, "Autosave unsaved changes")
            .click();
        harness.run();
        assert_eq!(harness.state().0.autosave_after(), None);
        assert_eq!(harness.state().0.autosave_seconds.get(), 12);
    }
}
