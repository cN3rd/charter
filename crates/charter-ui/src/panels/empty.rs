use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use charter_session::{RecentLook, RecentSong};

use super::{Action, NEW_SONG, OPEN, RichText, Ui, egui, style};

/// How wide the column of ways to start grows.
const START_W: f32 = 420.0;
/// A row's height: its name over a line about it.
const ROW_H: f32 = 44.0;
/// Between a row's edge and its text, which titles and lines around the rows line up with.
const PAD: f32 = 10.0;
/// The size of the line under a row's name.
const ABOUT_SIZE: f32 = 11.5;
/// A song card's width at its narrowest, and the gap between cards.
const CARD: (f32, f32) = (220.0, 20.0);
/// The height of a song card's picture, over its name and folder.
const PICTURE_H: f32 = 132.0;
/// Below this width the navigation narrows to its icons, and below the second it leaves.
const NAV_FROM: (f32, f32) = (1180.0, 640.0);

/// Which list the songs page shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    /// The songs opened last.
    Recent,
    /// The ways to start.
    Start,
}

/// What the songs page keeps between frames: the list it shows and the search over it.
#[derive(Clone, Debug)]
struct Home {
    /// The list shown.
    tab: Tab,
    /// What is typed into the search over recent songs.
    query: String,
    /// Whether recent songs show as rows of a list rather than cards.
    listed: bool,
}

/// What the centre shows with no song open: navigation down the left, the songs page, and a bar
/// of the ways to start along the bottom with what can be dropped on the window unless
/// `no_drops`. The page lists the songs opened last as cards, or the ways to start; it opens on
/// the songs while there are any. `games` are those whose songs can be imported.
pub(crate) fn empty(
    ui: &mut Ui,
    (no_drops, games, recent): (bool, &[&str], &[PathBuf]),
    looks: &HashMap<PathBuf, RecentLook>,
    actions: &mut Vec<Action>,
) {
    let width = ui.ctx().content_rect().width();
    let id = egui::Id::unique("songs page");
    let mut home = ui.data(|data| data.get_temp::<Home>(id)).unwrap_or(Home {
        tab: if recent.is_empty() {
            Tab::Start
        } else {
            Tab::Recent
        },
        query: String::new(),
        listed: false,
    });
    egui::Panel::bottom("home actions")
        .exact_size(60.0)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(style::CHROME)
                .inner_margin(egui::Margin::symmetric(style::RAIL, 12)),
        )
        .show(ui, |ui| {
            action_bar(
                ui,
                (no_drops, !games.is_empty(), width >= NAV_FROM.1),
                actions,
            );
        });
    let nav = width >= NAV_FROM.1;
    if nav {
        let labelled = width >= NAV_FROM.0;
        egui::Panel::left("home navigation")
            .exact_size(if labelled { 220.0 } else { 64.0 })
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(style::CHROME)
                    .inner_margin(egui::Margin::symmetric(12, 16)),
            )
            .show(ui, |ui| navigation(ui, labelled, actions));
    }
    let side = if width >= NAV_FROM.0 { 44 } else { 20 };
    egui::CentralPanel::default()
        .frame(egui::Frame::new().inner_margin(egui::Margin {
            left: side,
            right: side,
            top: 32,
            bottom: 12,
        }))
        .show(ui, |ui| {
            songs(ui, &mut home, (games, recent, looks), actions);
            if !nav {
                ui.add_space(12.0);
                ui.label(
                    RichText::new(version())
                        .size(ABOUT_SIZE)
                        .color(style::WEAK_TEXT),
                );
            }
        });
    ui.data_mut(|data| data.insert_temp(id, home));
}

/// The version, commit and build of this charter.
fn version() -> String {
    super::about::version_line(
        env!("CARGO_PKG_VERSION"),
        option_env!("CHARTER_COMMIT"),
        option_env!("CHARTER_BUILD"),
    )
}

/// This charter in a line the navigation has room for: its version and build, or the start of
/// its commit, as in `charter 0.0.0 · ci-412`.
fn short_version() -> String {
    let version = env!("CARGO_PKG_VERSION");
    let build = option_env!("CHARTER_BUILD").filter(|build| !build.is_empty());
    let commit = option_env!("CHARTER_COMMIT").and_then(|commit| commit.get(..7));
    match build.or(commit) {
        Some(which) => format!("charter {version} · {which}"),
        None => format!("charter {version}"),
    }
}

/// The pages down the left: the songs, the guide and the settings, then which charter this is and
/// where to report a problem. Icons alone unless `labelled`.
fn navigation(ui: &mut Ui, labelled: bool, actions: &mut Vec<Action>) {
    ui.spacing_mut().item_spacing.y = 4.0;
    let item = |nav: &mut Ui, name, symbol, chosen| {
        style::nav_item(nav, (name, symbol), (chosen, false, labelled))
    };
    item(ui, "Songs", style::icon::MUSIC_NOTES_SIMPLE, true);
    if item(ui, "Guide", style::icon::BOOK_OPEN, false).clicked() {
        ui.ctx()
            .open_url(egui::OpenUrl::new_tab(super::about::BOOK));
    }
    if item(ui, "Settings", style::icon::GEAR_SIX, false).clicked() {
        actions.push(Action::Settings);
    }
    if labelled {
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let report = format!("{}/issues", super::about::REPOSITORY);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(style::glyph(ui, style::icon::BUG).color(style::WEAK_TEXT));
                ui.hyperlink_to(
                    RichText::new("Report a bug")
                        .size(12.0)
                        .color(style::WEAK_TEXT),
                    report,
                );
            });
            let short = short_version();
            ui.label(
                RichText::new(&short)
                    .monospace()
                    .size(11.0)
                    .color(style::WEAK_TEXT),
            )
            .on_hover_text(version());
        });
    }
}

/// The songs page: its title and search, the tabs, and the list the tab chooses.
fn songs(
    ui: &mut Ui,
    home: &mut Home,
    (games, recent, looks): (&[&str], &[PathBuf], &HashMap<PathBuf, RecentLook>),
    actions: &mut Vec<Action>,
) {
    ui.horizontal(|ui| {
        let title = RichText::new("Songs")
            .size(30.0)
            .strong()
            .family(style::titles(ui));
        ui.label(title);
        if home.tab == Tab::Recent && !recent.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                search(ui, &mut home.query);
            });
        }
    });
    ui.add_space(18.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 22.0;
        for (tab, name) in [(Tab::Recent, "Recent"), (Tab::Start, "Start something new")] {
            if tab_button(ui, name, home.tab == tab).clicked() {
                home.tab = tab;
            }
        }
        if home.tab == Tab::Recent && !recent.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (listed, symbol, name) in [
                    (true, style::icon::LIST, "List view"),
                    (false, style::icon::SQUARES_FOUR, "Card view"),
                ] {
                    let on = home.listed == listed;
                    if style::tool(ui, symbol, name, name, Some(on)).clicked() {
                        home.listed = listed;
                    }
                }
            });
        }
    });
    let line = ui.available_rect_before_wrap();
    ui.painter().hline(
        line.x_range(),
        line.top(),
        egui::Stroke::new(1.0, style::EDGE),
    );
    ui.add_space(20.0);
    style::solid_scroll_bars(ui);
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| match home.tab {
            Tab::Recent => {
                // Ask for what the cards show of songs not read yet; the session asks once.
                if recent.iter().any(|path| !looks.contains_key(path)) {
                    actions.push(Action::LookAtRecent);
                }
                recent_songs(ui, (recent, looks), (&home.query, home.listed), actions);
            }
            Tab::Start => {
                let width = ui.available_width().min(START_W);
                ui.allocate_ui_with_layout(
                    egui::vec2(width, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        start(ui, games, actions);
                    },
                );
            }
        });
}

/// The search over the recent songs' names.
fn search(ui: &mut Ui, query: &mut String) {
    egui::Frame::new()
        .fill(style::FIELD)
        .stroke(egui::Stroke::new(1.0, style::EDGE))
        .corner_radius(4)
        .inner_margin(egui::Margin::symmetric(12, 7))
        .show(ui, |ui| {
            // A fixed width of its own: the header lays out right to left, which a plain row
            // inside it would follow, and a wider one would take the whole header.
            let size = egui::vec2(256.0, 20.0);
            let layout = egui::Layout::left_to_right(egui::Align::Center);
            ui.allocate_ui_with_layout(size, layout, |ui| {
                ui.label(style::glyph(ui, style::icon::MAGNIFYING_GLASS).color(style::WEAK_TEXT));
                let field = egui::TextEdit::singleline(query)
                    .hint_text("Search songs")
                    .frame(egui::Frame::NONE)
                    .desired_width(f32::INFINITY);
                let response = ui.add(field);
                ui.ctx().accesskit_node_builder(response.id, |node| {
                    node.set_label("Search songs");
                });
            });
        });
}

/// A tab over the songs page's list, underlined in coral while `chosen`.
fn tab_button(ui: &mut Ui, name: &str, chosen: bool) -> egui::Response {
    let font = egui::FontId::new(14.0, style::titles(ui));
    let galley = ui
        .painter()
        .layout_no_wrap(name.to_owned(), font, style::TEXT);
    let size = egui::vec2(galley.size().x, galley.size().y + 14.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, chosen, name));
    if ui.is_rect_visible(rect) {
        let ink = if chosen || response.hovered() {
            style::TEXT
        } else {
            style::WEAK_TEXT
        };
        ui.painter().galley(rect.min, galley, ink);
        if chosen {
            let under =
                egui::Rect::from_x_y_ranges(rect.x_range(), rect.bottom() - 2.0..=rect.bottom());
            ui.painter().rect_filled(under, 1.0, style::ACCENT);
        }
    }
    response
}

/// The bar along the bottom: the ways to start, the new song last and in coral, then what can be
/// dropped on the window unless `no_drops` in what room they leave. Import only where
/// `importable`, and the demo and import only when `roomy`; the start tab offers them all.
#[expect(
    clippy::non_ascii_literal,
    reason = "the commands that ask for more end in an ellipsis"
)]
fn action_bar(
    ui: &mut Ui,
    (no_drops, importable, roomy): (bool, bool, bool),
    actions: &mut Vec<Action>,
) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let tall = egui::vec2(0.0, 36.0);
        let new = egui::Button::new((
            style::glyph(ui, style::icon::PLUS).color(style::ON_ACCENT),
            RichText::new("New song").color(style::ON_ACCENT),
        ))
        .fill(style::ACCENT_FILL)
        .min_size(tall);
        let new = ui.add(new);
        new.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "New song"));
        if new.clicked() {
            actions.push(Action::NewSong);
        }
        if ui.add(egui::Button::new("Open…").min_size(tall)).clicked() {
            actions.push(Action::Open);
        }
        if roomy {
            if importable
                && ui
                    .add(egui::Button::new("Import…").min_size(tall))
                    .clicked()
            {
                actions.push(Action::ImportSong);
            }
            let demo = egui::Button::new((
                style::glyph(ui, style::icon::PLAY_CIRCLE),
                RichText::new("Demo song"),
            ))
            .min_size(tall);
            let demo = ui.add(demo);
            demo.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Demo song"));
            if demo.clicked() {
                actions.push(Action::OpenDemo);
            }
        }
        if !no_drops {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.label(style::glyph(ui, style::icon::HAND_POINTING).color(style::WEAK_TEXT));
                let hint =
                    "Drop a charter song on the window to open it, or an audio file to start one.";
                let text = RichText::new(hint).size(12.0).color(style::WEAK_TEXT);
                ui.add(egui::Label::new(text).truncate());
            });
        }
    });
}

/// The ways to start: a new song, a saved one, another game's, or the demo.
#[expect(
    clippy::non_ascii_literal,
    reason = "the commands that ask for more end in an ellipsis"
)]
fn start(ui: &mut Ui, games: &[&str], actions: &mut Vec<Action>) {
    let (new_keys, open_keys) = (
        ui.ctx().format_shortcut(&NEW_SONG),
        ui.ctx().format_shortcut(&OPEN),
    );
    let way = |icon, name, about, keys, primary| Row {
        icon: Some(icon),
        name,
        about,
        said: about,
        keys,
        primary,
    };
    let about_new = "Pick the game, its charts and the audio";
    let new = way(
        style::icon::FILE_PLUS,
        "New song…",
        about_new,
        Some(new_keys),
        true,
    );
    if row(ui, new).clicked() {
        actions.push(Action::NewSong);
    }
    let about_open = "A charter song (.json)";
    let open = way(
        style::icon::FOLDER_OPEN,
        "Open song…",
        about_open,
        Some(open_keys),
        false,
    );
    if row(ui, open).clicked() {
        actions.push(Action::Open);
    }
    let from = format!("From {}", listed(games));
    if !games.is_empty() {
        let import = way(
            style::icon::ARROW_SQUARE_IN,
            "Import song…",
            &from,
            None,
            false,
        );
        if row(ui, import).clicked() {
            actions.push(Action::ImportSong);
        }
    }
    let about_demo = "A song with two charts, to try things on";
    let demo = way(
        style::icon::MUSIC_NOTES,
        "Open the demo song",
        about_demo,
        None,
        false,
    );
    if row(ui, demo).clicked() {
        actions.push(Action::OpenDemo);
    }
}

/// `names` as a sentence lists them: `A`, `A or B`, `A, B or C`.
fn listed(names: &[&str]) -> String {
    match names.split_last() {
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// The songs opened last, newest first, as cards: each named over its folder, with its whole
/// path on hover, those whose name holds `query` only; or where they will be, before there are
/// any.
fn recent_songs(
    ui: &mut Ui,
    (recent, looks): (&[PathBuf], &HashMap<PathBuf, RecentLook>),
    (query, listed): (&str, bool),
    actions: &mut Vec<Action>,
) {
    if recent.is_empty() {
        ui.weak("Songs you open or save show up here.");
        return;
    }
    let needle = query.trim().to_lowercase();
    let shown: Vec<_> = recent
        .iter()
        .filter(|path| {
            let name = shown_name(path, looks.get(*path)).to_lowercase();
            name.contains(&needle) || song_name(path).to_lowercase().contains(&needle)
        })
        .collect();
    if shown.is_empty() {
        ui.weak(format!(
            "No recent song is called anything like {}.",
            query.trim()
        ));
        return;
    }
    if listed {
        ui.spacing_mut().item_spacing.y = 6.0;
        for path in shown {
            if song_row(ui, path, looks.get(path)).clicked() {
                actions.push(Action::OpenRecent(path.clone()));
            }
        }
        return;
    }
    let room = ui.available_width();
    let (narrowest, gap) = CARD;
    let fits =
        |count: u8| f32::from(count) * narrowest + f32::from(count.saturating_sub(1)) * gap <= room;
    let across = (1..=16_u8).rev().find(|count| fits(*count)).unwrap_or(1);
    let count = f32::from(across);
    let width = ((room - gap * (count - 1.0)) / count).min(room);
    let per_row = usize::from(across);
    for row_of in shown.chunks(per_row) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for path in row_of {
                if card(ui, path, (width, looks.get(*path)), actions).clicked() {
                    actions.push(Action::OpenRecent((*path).clone()));
                }
            }
        });
        ui.add_space(gap);
    }
}

/// A recent song as a row of the list across the page: a small picture, its name, and its
/// folder at the trailing end.
fn song_row(ui: &mut Ui, path: &Path, look: Option<&RecentLook>) -> egui::Response {
    let name = shown_name(path, look);
    let folder = path.parent().unwrap_or_else(|| Path::new(""));
    let whole = folder.display().to_string();
    let size = egui::vec2(ui.available_width(), 52.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &name));
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_description(whole.clone());
    });
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let lit = response.hovered() || response.has_focus();
        let fill = if lit { style::ROW_HOVER } else { style::RAISED };
        painter.rect_filled(rect, 6.0, fill);
        let art = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 8.0, rect.top() + 8.0),
            egui::Vec2::splat(36.0),
        );
        painter.rect_filled(art, 4.0, style::FIELD);
        painter.text(
            art.center(),
            egui::Align2::CENTER_CENTER,
            style::icon::IMAGE,
            egui::FontId::new(15.0, egui::FontFamily::Name("phosphor".into())),
            style::WEAK_TEXT,
        );
        painter.text(
            egui::pos2(art.right() + 14.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            &name,
            egui::FontId::new(14.0, style::titles(ui)),
            style::TEXT,
        );
        let room = (rect.width() * 0.45).max(80.0);
        let shown = elided(folder, |text| {
            let text = egui::WidgetText::from(RichText::new(text).monospace().size(11.0));
            let galley = text.into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Body,
            );
            galley.size().x <= room
        });
        painter.text(
            egui::pos2(rect.right() - 16.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            &shown,
            egui::FontId::monospace(11.0),
            style::WEAK_TEXT,
        );
        if response.has_focus() {
            let ring = egui::Stroke::new(2.0, style::FOCUS);
            painter.rect_stroke(rect.expand(2.0), 8.0, ring, egui::StrokeKind::Outside);
        }
    }
    response.on_hover_text(path.display().to_string())
}

/// What a recent song is called on the songs page: its title, once read, or its file's name.
fn shown_name(path: &Path, look: Option<&RecentLook>) -> String {
    match look {
        Some(RecentLook::Read(song)) if !song.title.trim().is_empty() => song.title.clone(),
        _ => song_name(path),
    }
}

/// A recent song as a card `width` wide: a glimpse of its first chart under its game, then its
/// title, artist, charts and folder, once `look` has them; and, where it could not be read, why,
/// with a button that asks for it again.
#[expect(clippy::too_many_lines, reason = "one card, drawn top to bottom")]
fn card(
    ui: &mut Ui,
    path: &Path,
    (width, look): (f32, Option<&RecentLook>),
    actions: &mut Vec<Action>,
) -> egui::Response {
    let name = shown_name(path, look);
    let read = match look {
        Some(RecentLook::Read(song)) => Some(song),
        _ => None,
    };
    let folder = path.parent().unwrap_or_else(|| Path::new(""));
    let whole = folder.display().to_string();
    let size = egui::vec2(width, PICTURE_H + 100.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &name));
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_description(whole.clone());
    });
    let picture = egui::Rect::from_min_size(rect.min, egui::vec2(width, PICTURE_H));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let lit = response.hovered() || response.has_focus();
        let unreachable = matches!(look, Some(RecentLook::Unreachable(_)));
        painter.rect_filled(
            rect,
            6.0,
            if lit { style::ROW_HOVER } else { style::RAISED },
        );
        painter.rect_filled(
            picture,
            egui::CornerRadius {
                nw: 6,
                ne: 6,
                sw: 0,
                se: 0,
            },
            style::FIELD,
        );
        glimpse(painter, picture, read);
        if let Some(song) = read
            && let Some(game) = &song.game
        {
            let tag = match song.lanes {
                Some(lanes) => format!("{game} \u{b7} {lanes}K"),
                None => game.clone(),
            };
            // Up to the glimpse, whose lanes start 20 points left of the picture's middle.
            let tag_room = picture.center().x - 28.0 - (picture.left() + 12.0);
            let tag =
                egui::WidgetText::from(RichText::new(tag).size(11.0).family(style::titles(ui)))
                    .into_galley(
                        ui,
                        Some(egui::TextWrapMode::Truncate),
                        tag_room,
                        egui::TextStyle::Body,
                    );
            painter.galley(
                egui::pos2(picture.left() + 12.0, picture.top() + 12.0),
                tag,
                style::TEXT,
            );
        }
        let art = egui::Rect::from_min_size(
            egui::pos2(picture.left() + 12.0, picture.bottom() - 56.0),
            egui::Vec2::splat(44.0),
        );
        painter.rect_filled(art, 4.0, style::ROW_HOVER);
        painter.text(
            art.center(),
            egui::Align2::CENTER_CENTER,
            style::icon::IMAGE,
            egui::FontId::new(18.0, egui::FontFamily::Name("phosphor".into())),
            style::WEAK_TEXT,
        );
        let left = rect.left() + 14.0;
        let room = width - 28.0;
        let ink = if unreachable {
            style::WEAK_TEXT
        } else {
            style::TEXT
        };
        let title =
            egui::WidgetText::from(RichText::new(&name).size(14.0).family(style::titles(ui)))
                .into_galley(
                    ui,
                    Some(egui::TextWrapMode::Truncate),
                    room,
                    egui::TextStyle::Body,
                );
        painter.galley(egui::pos2(left, picture.bottom() + 12.0), title, ink);
        if let Some(song) = read {
            let artist = egui::WidgetText::from(RichText::new(&song.artist).size(13.0))
                .into_galley(
                    ui,
                    Some(egui::TextWrapMode::Truncate),
                    room,
                    egui::TextStyle::Body,
                );
            painter.galley(
                egui::pos2(left, picture.bottom() + 34.0),
                artist,
                style::WEAK_TEXT,
            );
            let mut x = left;
            for chart in song.charts.iter().take(3) {
                let chip = painter.layout_no_wrap(
                    chart.clone(),
                    egui::FontId::proportional(11.0),
                    style::TEXT,
                );
                let chip_rect = egui::Rect::from_min_size(
                    egui::pos2(x, picture.bottom() + 56.0),
                    egui::vec2(chip.size().x + 12.0, 18.0),
                );
                if chip_rect.right() > rect.right() - 14.0 {
                    break;
                }
                painter.rect_filled(chip_rect, 3.0, style::ROW_HOVER);
                let at = egui::pos2(
                    chip_rect.left() + 6.0,
                    chip_rect.center().y - chip.size().y / 2.0,
                );
                painter.galley(at, chip, style::TEXT);
                x = chip_rect.right() + 6.0;
            }
        }
        let shown = elided(folder, |text| {
            let text = egui::WidgetText::from(RichText::new(text).monospace().size(11.0));
            let galley = text.into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Body,
            );
            galley.size().x <= room - 18.0
        });
        let line = rect.bottom() - 16.0;
        painter.text(
            egui::pos2(left, line),
            egui::Align2::LEFT_CENTER,
            style::icon::FOLDER_SIMPLE,
            egui::FontId::new(12.0, egui::FontFamily::Name("phosphor".into())),
            style::WEAK_TEXT,
        );
        let shown = egui::WidgetText::from(RichText::new(shown).monospace().size(11.0))
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Truncate),
                room - 18.0,
                egui::TextStyle::Body,
            );
        painter.galley(
            egui::pos2(left + 18.0, line - shown.size().y / 2.0),
            shown,
            style::WEAK_TEXT,
        );
        if response.has_focus() {
            let ring = egui::Stroke::new(2.0, style::FOCUS);
            painter.rect_stroke(rect.expand(2.0), 8.0, ring, egui::StrokeKind::Outside);
        }
    }
    if let Some(RecentLook::Unreachable(why)) = look {
        // Over the picture, and above the card in the order of clicks, so it asks again
        // rather than opening the song.
        let notice = egui::Rect::from_center_size(picture.center(), egui::vec2(width - 24.0, 52.0));
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(notice)
                .layout(egui::Layout::top_down(egui::Align::Center)),
            |ui| {
                ui.label(
                    RichText::new("Can't read this song")
                        .size(12.0)
                        .color(style::WARN),
                )
                .on_hover_text(why);
                let again = ui.add(
                    egui::Button::new(RichText::new("Try again").size(12.0).color(style::WARN))
                        .frame_when_inactive(false),
                );
                again.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Try {name} again"))
                });
                if again.clicked() {
                    actions.push(Action::RetryRecent(path.to_path_buf()));
                }
            },
        );
    }
    response.on_hover_text(path.display().to_string())
}

/// A notefield in small on `picture`: the opening notes of the song's first chart where it has
/// been read, otherwise four empty lanes, under the cursor's coral line.
fn glimpse(painter: &egui::Painter, picture: egui::Rect, read: Option<&RecentSong>) {
    let lanes_across = egui::Rangef::new(picture.center().x - 20.0, picture.right() - 12.0);
    let rows = picture.y_range().shrink(12.0);
    let count = read
        .and_then(|song| song.lanes)
        .or_else(|| {
            read.and_then(|song| song.glimpse.iter().map(|(lane, _)| *lane).max())
                .map(|lane| lane.saturating_add(1))
        })
        .unwrap_or(4)
        .clamp(1, 16);
    let lane_w = lanes_across.span() / f32::from(count);
    for step in 0..=count {
        let x = lanes_across.min + lane_w * f32::from(step);
        painter.vline(x, rows, egui::Stroke::new(1.0, style::EDGE));
    }
    if let Some(song) = read {
        for (lane, at) in &song.glimpse {
            if *lane >= count {
                continue;
            }
            let left = lanes_across.min + lane_w * f32::from(*lane) + 3.0;
            let y = rows.min + rows.span() * at;
            let note = egui::Rect::from_min_size(
                egui::pos2(left, y - 1.5),
                egui::vec2((lane_w - 6.0).max(2.0), 3.0),
            );
            painter.rect_filled(note, 1.0, style::TAP);
        }
    }
    let now = picture.top() + PICTURE_H * 0.4;
    painter.hline(lanes_across, now, egui::Stroke::new(1.5, style::ACCENT));
}

/// What a recent song is called: its file's name without `.json`, or its whole path where it
/// has no file name.
pub(super) fn song_name(path: &Path) -> String {
    match (path.file_stem(), path.extension()) {
        (Some(stem), Some(extension)) if extension == "json" => stem.to_string_lossy().into_owned(),
        _ => path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        ),
    }
}

/// `folder` as `fits` takes it: whole, or without folders from its start, so those nearest the
/// song stay, as in `…/Spring Pack/Hanami`. Where even its last does not fit, egui cuts it short.
fn elided(folder: &Path, fits: impl Fn(&str) -> bool) -> String {
    let whole = folder.display().to_string();
    if fits(&whole) {
        return whole;
    }
    let names: Vec<_> = folder
        .components()
        .filter(|part| matches!(part, Component::Normal(_)))
        .collect();
    let from = |first: usize| {
        let rest: PathBuf = names.iter().skip(first).collect();
        format!("…{}{}", std::path::MAIN_SEPARATOR, rest.display())
    };
    (0..names.len())
        .map(from)
        .find(|shown| fits(shown))
        .unwrap_or_else(|| from(names.len().saturating_sub(1)))
}

/// A way to start: one row of the songs page.
struct Row<'a> {
    /// The icon before a way to start.
    icon: Option<&'a str>,
    /// What it is, which names it to screen readers too.
    name: &'a str,
    /// The line under its name, as shown.
    about: &'a str,
    /// The line under its name, whole, for screen readers.
    said: &'a str,
    /// Its keyboard shortcut, at its trailing end.
    keys: Option<String>,
    /// Whether it is the screen's main action, filled with the accent.
    primary: bool,
}

/// `row` across `ui`, lit on hover and ringed while it has the keyboard, as the panel's rows and
/// controls are. Clicked, or Enter while focused, it does what it names.
fn row(ui: &mut Ui, row: Row<'_>) -> egui::Response {
    let size = egui::vec2(ui.available_width(), ROW_H);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, row.name));
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_description(row.said.to_owned());
        if let Some(keys) = &row.keys {
            node.set_keyboard_shortcut(keys.clone());
        }
    });
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let lit = response.hovered() || response.has_focus();
    let (fill, ink, weak) = if row.primary {
        (style::ACCENT_FILL, style::ON_ACCENT, style::ON_ACCENT)
    } else if lit {
        (style::ROW_HOVER, style::TEXT, style::WEAK_TEXT)
    } else {
        (egui::Color32::TRANSPARENT, style::TEXT, style::WEAK_TEXT)
    };
    ui.painter().rect_filled(rect, 6.0, fill);
    if row.primary && lit {
        // An edge for the accent row, since a lighter fill would leave its white text under 4.5:1.
        let edge = egui::Stroke::new(1.0, style::ACCENT);
        ui.painter()
            .rect_stroke(rect, 6.0, edge, egui::StrokeKind::Inside);
    }
    let galley = |text: RichText, room: f32| {
        egui::WidgetText::from(text).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            room.max(0.0),
            egui::TextStyle::Body,
        )
    };
    let mut left = rect.left() + PAD;
    if let Some(icon) = row.icon {
        let glyph = galley(style::glyph(ui, icon).size(17.0).color(ink), f32::INFINITY);
        let at = egui::pos2(left, rect.center().y - glyph.size().y / 2.0);
        ui.painter().galley(at, glyph, ink);
        left += 28.0;
    }
    let right = rect.right() - PAD;
    let keys = row.keys.map(|keys| {
        galley(
            RichText::new(keys).size(ABOUT_SIZE).color(weak),
            f32::INFINITY,
        )
    });
    let keys_room = keys.as_ref().map_or(0.0, |keys| keys.size().x + 12.0);
    let name = galley(RichText::new(row.name).color(ink), right - keys_room - left);
    let about = galley(
        RichText::new(row.about).size(ABOUT_SIZE).color(weak),
        right - left,
    );
    let top = rect.center().y - (name.size().y + 1.0 + about.size().y) / 2.0;
    if let Some(keys) = keys {
        let at = egui::pos2(
            right - keys.size().x,
            top + (name.size().y - keys.size().y) / 2.0,
        );
        ui.painter().galley(at, keys, weak);
    }
    let under = top + name.size().y + 1.0;
    ui.painter().galley(egui::pos2(left, top), name, ink);
    ui.painter().galley(egui::pos2(left, under), about, weak);
    if response.has_focus() {
        let ring = egui::Stroke::new(2.0, style::ACCENT);
        ui.painter()
            .rect_stroke(rect.expand(2.0), 8.0, ring, egui::StrokeKind::Outside);
    }
    response
}

/// That the open song has no audio yet, and how to give an editable one some: choosing a file,
/// or dropping one unless `no_drops`.
#[expect(
    clippy::non_ascii_literal,
    reason = "the missing-audio chooser button displays an ellipsis"
)]
pub(crate) fn no_audio(ui: &mut Ui, no_drops: bool, editable: bool, actions: &mut Vec<Action>) {
    notice(ui, style::icon::MUSIC_NOTES, |ui| {
        if no_drops || !editable {
            ui.label("No audio yet (.ogg, .mp3, .wav, .flac).");
        } else {
            ui.label(
                "No audio yet. Drop an audio file (.ogg, .mp3, .wav, .flac) on the window, or",
            );
        }
        let choose = ui
            .add_enabled_ui(editable, |ui| {
                style::icon_button(ui, style::icon::FOLDER_OPEN, "Choose audio…", true)
            })
            .inner
            .on_disabled_hover_text("The song is read-only; its audio cannot be changed.");
        let choose = if no_drops {
            choose.on_hover_text(NO_DROPS)
        } else {
            choose
        };
        if choose.clicked() {
            actions.push(Action::ChooseAudio);
        }
    });
}

/// Why files cannot be dragged onto the window, where they cannot.
pub(crate) const NO_DROPS: &str = "Dragging files in doesn't work under Wayland yet: the windowing library charter uses does \
     not take drops there.";

/// A strip across the top of the centre that says something about the song, led by `symbol`.
pub(super) fn notice<R>(ui: &mut Ui, symbol: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(style::NOTICE)
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(style::glyph(ui, symbol).color(style::WARN));
                body(ui)
            })
            .inner
        })
        .inner
}

#[cfg(test)]
#[expect(
    clippy::non_ascii_literal,
    reason = "the welcome screen's commands that ask for more end in an ellipsis"
)]
mod tests {
    use super::{elided, empty};
    use crate::window::test_support::*;
    use charter_session::Action;

    /// The welcome screen `width` points wide, where files dropped on the window arrive when
    /// `drops`, offering to import the songs of `games` and to open `recent`.
    fn welcome(
        width: f32,
        (drops, games): (bool, &'static [&'static str]),
        recent: Vec<PathBuf>,
    ) -> Harness<'static, (Vec<PathBuf>, Vec<Action>)> {
        let mut harness = Harness::builder()
            .allow_missing_glyphs()
            .with_size(egui::vec2(width, 720.0))
            .build_ui_state(
                move |ui, (recent, actions): &mut (Vec<PathBuf>, Vec<Action>)| {
                    crate::style::apply(ui.ctx(), &[]);
                    empty(
                        ui,
                        (!drops, games, recent),
                        &std::collections::HashMap::new(),
                        actions,
                    );
                },
                (recent, Vec::new()),
            );
        harness.run();
        harness
    }

    /// What the page asked for besides reading the songs it shows.
    fn opened(harness: &Harness<'_, (Vec<PathBuf>, Vec<Action>)>) -> Vec<Action> {
        harness
            .state()
            .1
            .iter()
            .filter(|action| **action != Action::LookAtRecent)
            .cloned()
            .collect()
    }

    /// The songs page over `recent`, each read as `looks` says.
    fn looked_at(
        recent: Vec<PathBuf>,
        looks: std::collections::HashMap<PathBuf, charter_session::RecentLook>,
    ) -> Harness<'static, (Vec<PathBuf>, Vec<Action>)> {
        let mut harness = Harness::builder()
            .allow_missing_glyphs()
            .with_size(egui::vec2(1280.0, 720.0))
            .build_ui_state(
                move |ui, (recent, actions): &mut (Vec<PathBuf>, Vec<Action>)| {
                    crate::style::apply(ui.ctx(), &[]);
                    empty(ui, (false, &[], recent), &looks, actions);
                },
                (recent, Vec::new()),
            );
        harness.run();
        harness
    }

    #[test]
    fn songs_not_yet_read_are_asked_for_and_a_read_song_shows_its_title() {
        let path = PathBuf::from("/charts/anthem.json");
        let mut unread = looked_at(vec![path.clone()], std::collections::HashMap::new());
        assert!(unread.state().1.contains(&Action::LookAtRecent));
        unread.state_mut().1.clear();
        let song = charter_session::RecentSong {
            title: "Anthem of the Seas".to_owned(),
            artist: "Kiri".to_owned(),
            game: Some("StepMania".to_owned()),
            charts: vec!["Hard".to_owned()],
            lanes: Some(4),
            glimpse: vec![(0, 0.0), (3, 1.0)],
        };
        let looks = std::collections::HashMap::from([(
            path.clone(),
            charter_session::RecentLook::Read(song),
        )]);
        let mut read = looked_at(vec![path.clone()], looks);
        assert!(!read.state().1.contains(&Action::LookAtRecent));
        read.get_by_role_and_label(Role::Button, "Anthem of the Seas")
            .click();
        read.run();
        assert!(read.state().1.contains(&Action::OpenRecent(path)));
    }

    #[test]
    fn a_card_keeps_a_long_folder_and_game_inside_itself_and_off_its_glimpse() {
        let long = "Last Train To Paradise (Dr. Fresch Remix) extended version";
        let path = PathBuf::from(format!("/charts/{long}/{long}.json"));
        let song = charter_session::RecentSong {
            title: long.to_owned(),
            artist: "KDrew".to_owned(),
            game: Some("A Game With A Rather Long Name Indeed".to_owned()),
            charts: vec!["Extreme".to_owned()],
            lanes: Some(3),
            glimpse: vec![(0, 0.0)],
        };
        let looks = std::collections::HashMap::from([(
            path.clone(),
            charter_session::RecentLook::Read(song),
        )]);
        let harness = looked_at(vec![path], looks);
        let card = harness.get_by_role_and_label(Role::Button, long).rect();
        // The glimpse's lanes start 20 points left of the card's middle.
        let glimpse_left = card.center().x - 20.0;
        let mut texts = Vec::new();
        let mut pending: Vec<_> = harness
            .output()
            .shapes
            .iter()
            .map(|clipped| clipped.shape.clone())
            .collect();
        while let Some(shape) = pending.pop() {
            match shape {
                egui::Shape::Vec(inner) => pending.extend(inner),
                egui::Shape::Text(text) => texts.push(text),
                egui::Shape::Noop
                | egui::Shape::Circle(_)
                | egui::Shape::Ellipse(_)
                | egui::Shape::LineSegment { .. }
                | egui::Shape::Path(_)
                | egui::Shape::Rect(_)
                | egui::Shape::Mesh(_)
                | egui::Shape::QuadraticBezier(_)
                | egui::Shape::CubicBezier(_)
                | egui::Shape::Band(_)
                | egui::Shape::Clear(_)
                | egui::Shape::Callback(_) => {}
            }
        }
        let on_card: Vec<_> = texts
            .iter()
            .map(egui::epaint::TextShape::visual_bounding_rect)
            .filter(|bounds| card.contains(bounds.left_center()))
            .collect();
        assert!(on_card.len() >= 4, "{on_card:?}");
        for bounds in &on_card {
            assert!(
                bounds.right() <= card.right() - 12.0,
                "{bounds:?} leaves {card:?}"
            );
        }
        let tag = on_card
            .iter()
            .find(|bounds| bounds.top() < card.top() + 30.0)
            .expect("the game tag");
        assert!(tag.right() <= glimpse_left, "{tag:?} runs into the glimpse");
    }

    #[test]
    fn a_song_that_could_not_be_read_offers_to_try_again() {
        let path = PathBuf::from("/usb/song.json");
        let looks = std::collections::HashMap::from([(
            path.clone(),
            charter_session::RecentLook::Unreachable("no such device".to_owned()),
        )]);
        let mut harness = looked_at(vec![path.clone()], looks);
        harness.get_by_label("Try song again").click();
        harness.run();
        assert_eq!(harness.state().1, [Action::RetryRecent(path)]);
    }

    #[test]
    fn each_way_to_start_names_its_shortcut_and_does_what_it_says() {
        let mut harness = welcome(1280.0, (true, &["StepMania"]), Vec::new());
        for (label, keys, action) in [
            ("New song…", Some("Ctrl+N"), Action::NewSong),
            ("Open song…", Some("Ctrl+O"), Action::Open),
            ("Import song…", None, Action::ImportSong),
            ("Open the demo song", None, Action::OpenDemo),
        ] {
            let row = harness.get_by_role_and_label(Role::Button, label);
            assert_eq!(row.accesskit_node().data().keyboard_shortcut(), keys);
            row.click();
            harness.run();
            assert_eq!(harness.state_mut().1.pop(), Some(action), "{label}");
        }
    }

    #[test]
    fn import_is_offered_only_for_games_charter_reads_and_names_them() {
        let none = welcome(1280.0, (true, &[]), Vec::new());
        assert!(none.query_by_label("Import song…").is_none());
        let games = &["StepMania", "osu!mania", "Tap Tap Revenge"];
        let three = welcome(1280.0, (true, games), Vec::new());
        let import = three.get_by_role_and_label(Role::Button, "Import song…");
        assert_eq!(
            import.accesskit_node().data().description(),
            Some("From StepMania, osu!mania or Tap Tap Revenge")
        );
    }

    #[test]
    fn every_recent_song_shows_its_name_and_folder_and_opens_on_a_click() {
        let recent: Vec<_> = (0..10)
            .map(|n| PathBuf::from(format!("/charts/Song {n}/Song {n}.json")))
            .collect();
        let mut harness = welcome(1280.0, (true, &[]), recent.clone());
        for n in 0..10 {
            let name = format!("Song {n}");
            let row = harness.get_by_role_and_label(Role::Button, &name);
            let folder = format!("/charts/Song {n}");
            assert_eq!(
                row.accesskit_node().data().description(),
                Some(folder.as_str())
            );
        }
        harness
            .get_by_role_and_label(Role::Button, "Song 9")
            .scroll_to_me();
        harness.run();
        harness
            .get_by_role_and_label(Role::Button, "Song 9")
            .click();
        harness.run();
        assert_eq!(opened(&harness), [Action::OpenRecent(recent[9].clone())]);
    }

    #[test]
    fn with_no_recent_songs_the_welcome_screen_says_where_they_will_appear() {
        let mut harness = welcome(1280.0, (true, &[]), Vec::new());
        harness.get_by_label("Recent").click();
        harness.run();
        assert!(harness.query_by_label_contains("Songs you open").is_some());
    }

    #[test]
    fn the_songs_page_keeps_its_songs_and_new_song_inside_narrow_windows() {
        let recent = vec![PathBuf::from("/charts/Anthem/Anthem.json")];
        // 427 points is the default window at the largest interface size the settings allow.
        for width in [1280.0_f32, 640.0, 427.0, 360.0] {
            let harness = welcome(width, (true, &["StepMania"]), recent.clone());
            for name in ["Anthem", "New song"] {
                let rect = harness.get_by_role_and_label(Role::Button, name).rect();
                assert!(
                    rect.left() >= 0.0 && rect.right() <= width,
                    "at {width} wide, {name} sits at {rect:?}"
                );
            }
            let navigation = harness.query_by_label("Settings").is_some();
            assert_eq!(navigation, width >= 640.0, "at {width} wide");
        }
    }

    #[test]
    fn the_list_view_shows_each_recent_song_as_a_row_across_the_page() {
        let recent = vec![
            PathBuf::from("/charts/Anthem/Anthem.json"),
            PathBuf::from("/charts/Ballad/Ballad.json"),
        ];
        let mut harness = welcome(1280.0, (true, &[]), recent.clone());
        let card = harness.get_by_role_and_label(Role::Button, "Anthem").rect();
        harness.get_by_label("List view").click();
        harness.run();
        let anthem = harness.get_by_role_and_label(Role::Button, "Anthem").rect();
        let ballad = harness.get_by_role_and_label(Role::Button, "Ballad").rect();
        assert!(
            anthem.width() > 2.0 * card.width(),
            "{anthem:?} against {card:?}"
        );
        assert!(
            anthem.height() < card.height() / 2.0,
            "{anthem:?} against {card:?}"
        );
        assert!(
            ballad.top() >= anthem.bottom(),
            "{ballad:?} under {anthem:?}"
        );
        harness
            .get_by_role_and_label(Role::Button, "Ballad")
            .click();
        harness.run();
        assert_eq!(opened(&harness), [Action::OpenRecent(recent[1].clone())]);
    }

    #[test]
    fn the_drop_hint_shows_only_where_dropped_files_arrive() {
        let drops = welcome(1280.0, (true, &[]), Vec::new());
        assert!(
            drops
                .query_by_label_contains("Drop a charter song")
                .is_some()
        );
        let none = welcome(1280.0, (false, &[]), Vec::new());
        assert!(
            none.query_by_label_contains("Drop a charter song")
                .is_none()
        );
    }

    #[test]
    fn the_welcome_screen_says_which_version_this_is() {
        let harness = welcome(1280.0, (true, &[]), Vec::new());
        let version = env!("CARGO_PKG_VERSION");
        assert!(harness.query_by_label_contains(version).is_some());
    }

    #[test]
    fn a_long_folder_loses_folders_from_its_start_not_those_nearest_the_song() {
        let folder = Path::new("/home/sam/Downloads/packs/Spring Pack 2026/Hanami");
        let fits = |shown: &str| shown.chars().count() <= 26;
        assert_eq!(elided(folder, fits), "…/Spring Pack 2026/Hanami");
        assert_eq!(elided(folder, |_| true), folder.display().to_string());
    }

    #[test]
    fn read_only_song_without_audio_offers_neither_drops_nor_chooser() {
        let mut document: serde_json::Value = serde_json::from_slice(&four_taps()).unwrap();
        document["metadata"]["audio"] = serde_json::json!(crate::new_song::NO_AUDIO);
        let mut app = Editor::new(&[]);
        app.answer(charter_session::Answer::Opened {
            path: (Path::new("/songs/no-audio.json")).to_path_buf(),
            bytes: serde_json::to_vec(&document).unwrap(),
        });
        let harness = window(app);

        assert!(harness.query_by_label_contains("Read only:").is_some());
        assert!(
            harness
                .query_by_label_contains("Drop an audio file")
                .is_none()
        );
        assert!(
            harness
                .get_by_label_contains("Choose audio")
                .accesskit_node()
                .is_disabled()
        );
    }
}
