//! charter's look, shared by every window it draws: a dark theme of layered graphite with a coral
//! primary and an aqua focus, Figtree for words, JetBrains Mono for numbers and Phosphor for
//! icons, the colours that mark what things are on the notefield and the timing window, and the
//! widgets drawn in that look.

use std::sync::Arc;

use egui::{self, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Stroke, Ui, vec2};

#[expect(
    clippy::pub_use,
    clippy::useless_attribute,
    reason = "Phosphor glyph names are part of the shared style's icon vocabulary"
)]
pub use egui_phosphor::regular as icon;

// Every neutral below is a step of one ramp of graphite, grays cooled a touch toward blue, each
// far enough in lightness from the next to tell apart; a test lists the steps and holds every
// neutral token to them. Depth comes from these steps rather than from borders: sunk wells, then
// chrome, the stage, cards and controls, each a step lighter.

/// Ordinary text against the dark surfaces.
pub const TEXT: Color32 = Color32::from_rgb(0xe9, 0xea, 0xec);
/// Secondary text, at least 4.5:1 against every surface it is drawn on.
pub const WEAK_TEXT: Color32 = Color32::from_rgb(0xa3, 0xa6, 0xad);

/// The menu bar, status bar and side panels, the frame around the work.
pub const CHROME: Color32 = Color32::from_rgb(0x17, 0x18, 0x1a);
/// The side panels, of a piece with the chrome around them.
pub const PANEL: Color32 = CHROME;
/// The centre, the stage the notefield and the cards sit on.
pub const CANVAS: Color32 = Color32::from_rgb(0x1c, 0x1d, 0x20);
/// Cards, dialogs and popups, lifted above the stage.
pub const RAISED: Color32 = Color32::from_rgb(0x23, 0x24, 0x27);
/// Text fields and other wells, sunk below everything.
pub const FIELD: Color32 = Color32::from_rgb(0x11, 0x12, 0x14);
/// The toolbar under the menu bar, of a piece with the chrome.
pub const TOOLBAR: Color32 = CHROME;
/// The well around the notefield, between the canvas and the lanes.
pub const STAGE: Color32 = CANVAS;
/// Sunken strips in the toolbar that group its controls.
pub const WELL: Color32 = FIELD;
/// Lines between regions.
pub const EDGE: Color32 = Color32::from_rgb(0x2c, 0x2d, 0x31);
/// The edge of a switch or checkbox that is off, at least 3:1 against the panels behind it: with
/// no fill or text of its own, that edge is all there is to identify the control by.
pub const CONTROL_OFF: Color32 = Color32::from_rgb(0x6f, 0x73, 0x7b);
/// The knob of a switch, on or off.
const KNOB: Color32 = Color32::from_rgb(0xf5, 0xf6, 0xf7);
/// A control at rest.
const CONTROL: Color32 = EDGE;
/// A control hovered, held down or open.
const CONTROL_LIT: Color32 = Color32::from_rgb(0x37, 0x38, 0x3d);
/// The stronger rule: a hovered control's edge and the dividers between lanes.
const RULE: Color32 = Color32::from_rgb(0x3d, 0x3f, 0x44);

/// Coral, the primary: play, the cursor, the chart being edited and the main action.
pub const ACCENT: Color32 = Color32::from_rgb(0xe8, 0x61, 0x6f);
/// Coral as a surface under [`ON_ACCENT`], dark enough for 4.5:1.
pub const ACCENT_FILL: Color32 = Color32::from_rgb(0xcc, 0x45, 0x55);
/// Text and icons drawn on [`ACCENT_FILL`], the one pairing that fill is chosen for.
pub const ON_ACCENT: Color32 = Color32::WHITE;
/// Aqua, what is chosen rather than what is primary: the selection, keyboard focus and the
/// active layer. Its hue sits clear of the teal and blue layers either side of it.
pub const FOCUS: Color32 = Color32::from_rgb(0x40, 0xd2, 0xe4);
/// A row holding the focus, such as the active layer: aqua laid at 12% over a card.
pub const FOCUS_TINT: Color32 = Color32::from_rgb(0x26, 0x39, 0x3e);
/// A row of a list under the pointer, lighter than the panel without reading as a border.
pub const ROW_HOVER: Color32 = CONTROL;
/// Warnings and refusals in words: notices, failed reads, locked layers.
pub const WARN: Color32 = Color32::from_rgb(0xff, 0x9a, 0x3c);
/// An edit the game refuses, flashed on the thing in its way. Far enough from [`TIMING_MARK`]
/// and [`ANCHOR`] to show when it pulses over one, which [`WARN`] is not.
pub const REFUSED: Color32 = Color32::from_rgb(0xe5, 0x48, 0x4d);
/// The strip a notice sits on, tinted from the warning.
pub const NOTICE: Color32 = Color32::from_rgb(0x3a, 0x2a, 0x1c);

/// The notefield's surround behind its lanes.
pub const COLUMN_BG: Color32 = CHROME;
/// The darker interior of each note lane.
pub const LANES_BG: Color32 = FIELD;
/// Separators between adjacent note lanes.
pub const DIVIDER: Color32 = RULE;
/// Ordinary beat guides across the notefield.
pub const BEAT_LINE: Color32 = RAISED;
/// Beat lines among sixteenth lines, a step brighter so each beat still reads.
pub const BEAT_LINE_STRONG: Color32 = CONTROL_LIT;
/// Guides between beats at sixteenth-note spacing.
pub const SIXTEENTH_LINE: Color32 = CHROME;
/// Bar boundaries on the notefield.
pub const MEASURE_LINE: Color32 = Color32::from_rgb(0x5a, 0x5d, 0x64);
/// Timing changes and anchor positions, in the transport's tempo yellow.
pub const TIMING_MARK: Color32 = Color32::from_rgb(0xff, 0xd2, 0x3f);
/// The ground of a lane's key over the notefield: coral laid at 22% over the stage.
pub const KEY_TINT: Color32 = Color32::from_rgb(0x48, 0x2c, 0x31);
/// The cursor's line, in the accent.
pub const NOW_LINE: Color32 = ACCENT;
/// A faint band around the cursor, tinted from the accent.
pub const NOW_BAND: Color32 = Color32::from_rgba_unmultiplied_const(0xe8, 0x61, 0x6f, 14);
/// Playback under way, and listening switched on.
pub const PLAYING: Color32 = SECTION;
/// Section markers on the chart.
pub const SECTION: Color32 = Color32::from_rgb(0x5f, 0xdc, 0x8f);
/// Bookmarks on the chart, a lilac clear of the purple layer.
pub const BOOKMARK: Color32 = Color32::from_rgb(0xb8, 0x9c, 0xf0);
/// Tap notes.
pub const TAP: Color32 = Color32::from_rgb(110, 170, 255);
/// Hold notes.
pub const HOLD: Color32 = Color32::from_rgb(60, 100, 170);
/// Roll notes.
pub const ROLL: Color32 = Color32::from_rgb(230, 140, 70);
/// Mine notes.
pub const MINE: Color32 = Color32::from_rgb(235, 90, 90);
/// Fake notes.
pub const FAKE: Color32 = CONTROL_OFF;
/// Notes without a dedicated colour.
pub const OTHER: Color32 = Color32::from_rgb(170, 170, 120);
/// Highlighted notes in a selection.
pub const SELECTED: Color32 = Color32::from_rgb(200, 224, 255);
/// The outline of a selection marquee, in the focus aqua that marks what is chosen.
pub const MARQUEE: Color32 = FOCUS;
/// The waveform, quieter than the notes it sits beside, on a strip of its own.
pub const WAVE: Color32 = Color32::from_rgb(0x8c, 0x90, 0x98);
/// The strip beneath a waveform.
pub const WAVE_BG: Color32 = CHROME;
/// The translucent interior of a selection marquee, from the same aqua as its outline.
pub const MARQUEE_FILL: Color32 = Color32::from_rgba_unmultiplied_const(0x40, 0xd2, 0xe4, 16);
/// The timing window: onsets, how far they miss the grid either way, and anchors as they stand,
/// focused and selected.
///
/// Early and late differ in lightness as well as hue, and the residual strip draws them in its
/// two halves, so they read without colour.
pub const ONSET: Color32 = Color32::from_rgb(170, 180, 196);
/// A timing estimate before the chart's grid line. Green rather than blue: blue is the
/// waveform these sit on, and orange is the anchors they sit among.
pub const RESIDUAL_EARLY: Color32 = Color32::from_rgb(110, 216, 137);
/// A timing estimate after the chart's grid line, opposite the early one in hue and darker.
pub const RESIDUAL_LATE: Color32 = Color32::from_rgb(215, 115, 208);
/// An ordinary timing anchor.
pub const ANCHOR: Color32 = TIMING_MARK;
/// An anchor under keyboard focus.
pub const ANCHOR_FOCUS: Color32 = Color32::from_rgb(255, 232, 150);
/// A selected timing anchor, in the same light blue as a selected note, which stands out by its
/// lightness from [`TIMING_WAVE`], the waveform an anchor is drawn over.
pub const ANCHOR_SELECTED: Color32 = SELECTED;
/// The area beyond the timing window's editable reach.
pub const REACH_DIM: Color32 = Color32::from_rgba_unmultiplied_const(0, 0, 0, 120);
/// The timing window's waveform, brighter than the notefield waveform because it stands alone.
pub const TIMING_WAVE: Color32 = Color32::from_rgb(118, 158, 210);

/// Palette colour legible against the dark panels and note lanes. Each keeps its hue, and the
/// lightness differs from one to the next so every pair stays apart to colour-blind eyes too.
#[must_use]
pub const fn layer_colour(colour: charter_document::LayerColour) -> Color32 {
    use charter_document::LayerColour;
    match colour {
        LayerColour::Red => Color32::from_rgb(219, 86, 93),
        LayerColour::Orange => Color32::from_rgb(213, 130, 59),
        LayerColour::Yellow => Color32::from_rgb(251, 221, 111),
        // Clear of SECTION, which marks a part of the chart rather than a layer.
        LayerColour::Green => Color32::from_rgb(156, 204, 94),
        LayerColour::Teal => Color32::from_rgb(108, 226, 211),
        // Away from the taps and the focus aqua, which mark notes and selection, not a layer.
        LayerColour::Blue => Color32::from_rgb(28, 181, 236),
        // Clear of BOOKMARK, which marks a place in the chart rather than a layer.
        LayerColour::Purple => Color32::from_rgb(127, 129, 224),
        LayerColour::Pink => Color32::from_rgb(232, 137, 192),
    }
}

/// The family for titles and emphasis.
fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

/// The family icons are drawn in, which holds nothing but them.
fn icons() -> FontFamily {
    FontFamily::Name("phosphor".into())
}

/// Scroll bars in `ui` beside what they scroll, not floating over its right edge, where they
/// would hide the end of a row and take the clicks and drags meant for it.
pub fn solid_scroll_bars(ui: &mut Ui) {
    let mut scroll = egui::style::ScrollStyle::solid();
    // Thin, as a rule beside the panel rather than a control of its own.
    scroll.bar_width = 4.0;
    scroll.bar_inner_margin = 2.0;
    ui.spacing_mut().scroll = scroll;
}

/// `family` in `ui`, or the ordinary family on the first frame, before the fonts take.
fn bound(ui: &Ui, family: FontFamily) -> FontFamily {
    if ui.fonts(|fonts| fonts.definitions().families.contains_key(&family)) {
        family
    } else {
        FontFamily::Proportional
    }
}

/// The family for titles in `ui`.
#[must_use]
pub fn titles(ui: &Ui) -> FontFamily {
    bound(ui, semibold())
}

/// `symbol`, one of [`icon`], drawn as the icon it is.
#[must_use]
pub fn glyph(ui: &Ui, symbol: &str) -> RichText {
    RichText::new(symbol).family(bound(ui, icons()))
}

/// Figtree for every word, `SemiBold` for titles, JetBrains Mono for numbers, and Phosphor in a
/// family of its own for icons, which are always asked for by name: Phosphor draws letters as
/// icons, and Figtree has glyphs of its own where Phosphor keeps its icons. `fallbacks`, such as
/// the system's CJK fonts, draw what the bundled fonts and egui's own cannot, in words, titles and
/// monospace alike.
fn fonts(fallbacks: &[(String, Arc<egui::FontData>)]) -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    let bundled = |bytes: &'static [u8]| Arc::new(egui::FontData::from_static(bytes));
    fonts.font_data.insert(
        "figtree".to_owned(),
        bundled(include_bytes!("../assets/fonts/Figtree-Regular.ttf")),
    );
    fonts.font_data.insert(
        "figtree-semibold".to_owned(),
        bundled(include_bytes!("../assets/fonts/Figtree-SemiBold.ttf")),
    );
    fonts.font_data.insert(
        "jetbrains-mono".to_owned(),
        bundled(include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf")),
    );
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.retain(|font| font != "phosphor");
    proportional.insert(0, "figtree".to_owned());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "jetbrains-mono".to_owned());
    for (name, data) in fallbacks {
        fonts.font_data.insert(name.clone(), Arc::clone(data));
    }
    let names = fallbacks.iter().map(|(name, _)| name.clone());
    let text_families = fonts.families.entry(FontFamily::Proportional).or_default();
    text_families.extend(names.clone());
    let mut titles = vec!["figtree-semibold".to_owned()];
    titles.extend(text_families.iter().skip(1).cloned());
    fonts.families.insert(semibold(), titles);
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .extend(names);
    fonts
}

/// Dark whatever the system prefers, with text bright enough to read at small sizes.
///
/// Charting means long sessions against a game's dark playfield. Ctrl+Plus and Ctrl+Minus zoom
/// the notefield, so egui's own use of them to scale the whole window is off. Runs until it has
/// taken. `fallbacks` are fonts for what the bundled ones cannot draw.
pub fn apply(ctx: &egui::Context, fallbacks: &[(String, Arc<egui::FontData>)]) {
    if ctx.global_style().visuals.weak_text_color == Some(WEAK_TEXT) {
        return;
    }
    ctx.options_mut(|options| options.zoom_with_keyboard = false);
    ctx.set_theme(egui::Theme::Dark);
    // The fonts take from the next frame, and the look names them, so it waits until they have.
    let taken = ctx.fonts(|fonts| fonts.definitions().families.contains_key(&semibold()));
    if taken {
        ctx.style_mut_of(egui::Theme::Dark, look);
    } else {
        ctx.set_fonts(fonts(fallbacks));
        ctx.request_repaint();
    }
}

/// The dark theme's spacing, shapes, surfaces and states.
fn look(style: &mut egui::Style) {
    use egui::TextStyle;
    style.text_styles = [
        (TextStyle::Small, FontId::proportional(11.0)),
        (TextStyle::Body, FontId::proportional(13.0)),
        (TextStyle::Button, FontId::proportional(13.0)),
        (TextStyle::Heading, FontId::new(17.0, semibold())),
        (TextStyle::Monospace, FontId::monospace(12.5)),
    ]
    .into();
    let spacing = &mut style.spacing;
    spacing.item_spacing = vec2(8.0, 6.0);
    spacing.button_padding = vec2(10.0, 4.0);
    spacing.interact_size.y = 24.0;
    spacing.menu_margin = Margin::same(6);
    spacing.window_margin = Margin::same(16);

    let visuals = &mut style.visuals;
    visuals.weak_text_color = Some(WEAK_TEXT);
    visuals.panel_fill = PANEL;
    visuals.window_fill = RAISED;
    visuals.window_stroke = Stroke::new(1.0, EDGE);
    visuals.window_corner_radius = CornerRadius::same(6);
    visuals.menu_corner_radius = CornerRadius::same(6);
    let shadow = egui::Shadow {
        offset: [0, 10],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(120),
    };
    visuals.window_shadow = shadow;
    visuals.popup_shadow = egui::Shadow {
        offset: [0, 6],
        blur: 16,
        ..shadow
    };
    visuals.extreme_bg_color = FIELD;
    visuals.faint_bg_color = RAISED;
    // egui draws selected text, chosen rows and keyboard focus from the selection, which is aqua.
    visuals.selection.bg_fill = FOCUS_TINT;
    visuals.selection.stroke = Stroke::new(1.0, FOCUS);
    visuals.hyperlink_color = FOCUS;
    visuals.text_cursor.stroke = Stroke::new(2.0, FOCUS);
    visuals.handle_shape = egui::style::HandleShape::Circle;
    // Windows still resize from their corners; the grip drawn there is the one thing that goes.
    visuals.resize_corner_size = 0.0;
    visuals.slider_trailing_fill = true;

    let radius = CornerRadius::same(4);
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.fg_stroke.color = TEXT;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, EDGE);
    for (state, fill, foreground) in [
        (&mut widgets.inactive, CONTROL, TEXT),
        (&mut widgets.hovered, CONTROL_LIT, KNOB),
        (&mut widgets.active, CONTROL_LIT, KNOB),
        (&mut widgets.open, CONTROL_LIT, KNOB),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::NONE;
        state.fg_stroke.color = foreground;
        state.corner_radius = radius;
        state.expansion = 0.0;
    }
    widgets.hovered.bg_stroke = Stroke::new(1.0, RULE);
    widgets.active.bg_stroke = Stroke::new(1.0, FOCUS);
}

/// The frame of the menu bar and status bar.
pub fn chrome() -> egui::Frame {
    egui::Frame::new().fill(CHROME).inner_margin(Margin {
        left: RAIL,
        right: INSET,
        top: 4,
        bottom: 4,
    })
}

/// The frame of the toolbar under the menu bar.
pub fn toolbar() -> egui::Frame {
    egui::Frame::new().fill(TOOLBAR).inner_margin(Margin {
        left: RAIL,
        right: INSET,
        top: 10,
        bottom: 10,
    })
}

/// Where the chrome's content starts from the window's left edge: the wordmark, the transport,
/// the song panel and the status bar all line up on it.
pub const RAIL: i8 = 22;
/// How far the chrome's content ends from the window's right edge.
pub const INSET: i8 = 16;
/// The height every control in the transport shares, so their edges line up across the bar.
pub const TRANSPORT_HEIGHT: f32 = 40.0;
/// The legend of the tempo fields, and timing everywhere.
pub const KEY_TEMPO: Color32 = TIMING_MARK;
/// The legend of the snap field.
pub const KEY_SNAP: Color32 = WARN;
/// The legend of the playback speed field.
pub const KEY_SPEED: Color32 = SECTION;
/// The legend of the zoom field.
pub const KEY_ZOOM: Color32 = TEXT;
/// The legend of the lane width field.
pub const KEY_LANES: Color32 = BOOKMARK;

/// charter's mark, `size` points square: four lanes with a note on each in a staircase, over
/// the cursor's line, white on the coral fill.
pub fn wordmark_mark(ui: &mut Ui, size: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, size * 0.22, ACCENT_FILL);
        // Drawn on a 24-unit grid, as the design's vector mark is.
        let unit = size / 24.0;
        let at = |x: f32, y: f32| egui::pos2(rect.min.x + x * unit, rect.min.y + y * unit);
        let lane = Stroke::new(unit, ON_ACCENT.gamma_multiply(0.35));
        for x in [7.5, 12.5, 17.5] {
            painter.line_segment([at(x, 3.0), at(x, 19.0)], lane);
        }
        for (x, y) in [(3.0, 3.0), (8.0, 7.0), (13.0, 11.0), (18.0, 15.0)] {
            let note = egui::Rect::from_min_max(at(x, y), at(x + 4.0, y + 2.0));
            painter.rect_filled(note, 0.0, ON_ACCENT);
        }
        painter.line_segment(
            [at(3.0, 20.5), at(21.0, 20.5)],
            Stroke::new(1.5 * unit, ON_ACCENT),
        );
    }
    response
}

/// The mark and the name beside it, as the menu bar and the start screen open with.
pub fn wordmark(ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        wordmark_mark(ui, 18.0);
        ui.label(
            RichText::new("charter")
                .strong()
                .size(14.0)
                .family(titles(ui)),
        );
    });
}

/// A full-height button of the transport showing `symbol`, named `name` and explained by `tip`.
/// `on` is the state a toggle holds, as in [`tool`].
pub fn transport_tool(
    ui: &mut Ui,
    symbol: &str,
    name: &str,
    tip: &str,
    on: Option<bool>,
) -> egui::Response {
    let fill = if on == Some(true) {
        CONTROL_LIT
    } else {
        CONTROL
    };
    let button = egui::Button::new(glyph(ui, symbol).size(17.0).color(TEXT))
        .fill(fill)
        .min_size(egui::Vec2::splat(TRANSPORT_HEIGHT));
    let response = ui.add(button).on_hover_text(tip);
    named(ui, response, name, on)
}

/// The transport's play button, wider than its neighbours: coral while stopped, and green while
/// playing, when it pauses instead.
pub fn play_button(ui: &mut Ui, playing: bool, tip: &str) -> egui::Response {
    let (symbol, fill, ink) = if playing {
        (icon::PAUSE, PLAYING, FIELD)
    } else {
        (icon::PLAY, ACCENT_FILL, ON_ACCENT)
    };
    let button = egui::Button::new(glyph(ui, symbol).size(18.0).color(ink))
        .fill(fill)
        .min_size(vec2(52.0, TRANSPORT_HEIGHT));
    let response = ui.add(button).on_hover_text(tip);
    named(ui, response, "Play", Some(playing))
}

/// A transport field drawn as a hardware display: `legend` on top in its function's `key`
/// colour, and the row `value` draws under it, the two always on the same lines across the bar.
pub fn lcd<R>(ui: &mut Ui, legend: &str, key: Color32, value: impl FnOnce(&mut Ui) -> R) -> R {
    let origin = ui.cursor().min;
    let background = ui.painter().add(egui::Shape::Noop);
    let room = egui::Rect::from_min_size(
        egui::pos2(origin.x + 4.0, origin.y + 16.0),
        vec2(ui.available_width().max(0.0), 20.0),
    );
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(room)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let spacing = row.spacing_mut();
    spacing.item_spacing.x = 0.0;
    spacing.button_padding = vec2(2.0, 0.0);
    spacing.interact_size.y = 20.0;
    let inner = value(&mut row);
    let used = row.min_rect().width();
    let font = FontId::new(10.0, titles(ui));
    let galley = ui.painter().layout_no_wrap(legend.to_owned(), font, key);
    let width = used.max(galley.size().x + 12.0) + 8.0;
    let rect = egui::Rect::from_min_size(origin, vec2(width, TRANSPORT_HEIGHT));
    ui.painter().set(
        background,
        egui::epaint::RectShape::filled(rect, 4.0, RAISED),
    );
    let legend_top = origin.y + 4.0 + (11.0 - galley.size().y) / 2.0;
    ui.painter()
        .galley(egui::pos2(origin.x + 10.0, legend_top), galley, key);
    // Room in the layout only: a widget over the whole field would take the clicks of its own.
    ui.advance_cursor_after_rect(rect);
    inner
}

/// The reading of an [`lcd`] field, at least `width` points wide, named `name` for screen readers
/// and tests, which may say more than the field has room to show.
pub fn lcd_value(ui: &mut Ui, text: &str, width: f32, name: &str) -> egui::Response {
    let label = egui::Label::new(RichText::new(text).monospace().size(13.0).color(TEXT));
    let response = ui.add_sized(vec2(width, 20.0), label);
    let name = name.to_owned();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &name));
    response
}

/// A small step button inside an [`lcd`] field, named `name` and explained by `tip`.
pub fn lcd_step(ui: &mut Ui, symbol: &str, name: &str, tip: &str) -> egui::Response {
    let button = egui::Button::new(glyph(ui, symbol).size(13.0).color(WEAK_TEXT))
        .frame_when_inactive(false)
        .min_size(egui::Vec2::splat(20.0));
    let response = ui.add(button).on_hover_text(tip);
    named(ui, response, name, None)
}

/// A segmented well holding listening toggles side by side, as tall as the transport's other
/// controls.
pub fn toggle_well<R>(ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R {
    let origin = ui.cursor().min;
    let background = ui.painter().add(egui::Shape::Noop);
    let room = egui::Rect::from_min_size(
        egui::pos2(origin.x + 3.0, origin.y + 3.0),
        vec2(ui.available_width().max(0.0), TRANSPORT_HEIGHT - 6.0),
    );
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(room)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    row.spacing_mut().item_spacing.x = 2.0;
    let inner = body(&mut row);
    let rect =
        egui::Rect::from_min_size(origin, vec2(row.min_rect().width() + 6.0, TRANSPORT_HEIGHT));
    ui.painter().set(
        background,
        egui::epaint::RectShape::filled(rect, 4.0, RAISED),
    );
    ui.advance_cursor_after_rect(rect);
    inner
}

/// A toggle in a [`toggle_well`]: a small light, green while on, then `symbol` and `caption`,
/// named `name` and explained by `tip`. Without a caption it keeps to its light and icon.
pub fn toggle(
    ui: &mut Ui,
    on: bool,
    (symbol, caption): (&str, Option<&str>),
    name: &str,
    tip: &str,
) -> egui::Response {
    let icon_text: egui::WidgetText = glyph(ui, symbol).size(15.0).into();
    let icon_galley = icon_text.into_galley(ui, None, f32::INFINITY, egui::TextStyle::Button);
    let caption_galley = caption.map(|caption| {
        egui::WidgetText::from(RichText::new(caption).size(13.0)).into_galley(
            ui,
            None,
            f32::INFINITY,
            egui::TextStyle::Button,
        )
    });
    let (led, gap, pad_left, pad_right) = (6.0, 7.0, 9.0, 10.0);
    let caption_width = caption_galley
        .as_ref()
        .map_or(0.0, |galley| gap + galley.size().x);
    let width = pad_left + led + gap + icon_galley.size().x + caption_width + pad_right;
    let size = vec2(width, TRANSPORT_HEIGHT - 6.0);
    let (rect, mut response) = ui.allocate_exact_size(size, egui::Sense::click());
    if response.clicked() {
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let lit = on || response.hovered();
        let painter = ui.painter();
        if on {
            painter.rect_filled(rect, 4.0, CONTROL_LIT);
        } else if response.hovered() {
            painter.rect_filled(rect, 4.0, CONTROL);
        }
        let ink = if lit { TEXT } else { WEAK_TEXT };
        let mut x = rect.left() + pad_left;
        let light = if on { PLAYING } else { CONTROL_LIT };
        painter.circle_filled(egui::pos2(x + led / 2.0, rect.center().y), led / 2.0, light);
        x += led + gap;
        let top = |galley: &egui::Galley| rect.center().y - galley.size().y / 2.0;
        painter.galley(
            egui::pos2(x, top(&icon_galley)),
            Arc::clone(&icon_galley),
            ink,
        );
        x += icon_galley.size().x + gap;
        if let Some(galley) = caption_galley {
            painter.galley(egui::pos2(x, top(&galley)), galley, ink);
        }
    }
    let response = response.on_hover_text(tip);
    named(ui, response, name, Some(on))
}

/// One part of the status bar, ruled off from the part before it unless it is `first`.
pub fn status_part<R>(ui: &mut Ui, first: bool, body: impl FnOnce(&mut Ui) -> R) -> R {
    if !first {
        let rect = ui.available_rect_before_wrap();
        let x = ui.cursor().left();
        ui.painter()
            .vline(x, rect.y_range().expand(4.0), Stroke::new(1.0, EDGE));
        ui.add_space(14.0);
    }
    let inner = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            body(ui)
        })
        .inner;
    ui.add_space(14.0);
    inner
}

/// The frame of a side panel.
pub fn panel() -> egui::Frame {
    egui::Frame::new().fill(PANEL).inner_margin(Margin {
        left: 12,
        right: 8,
        top: 8,
        bottom: 8,
    })
}

/// The frame of the centre.
pub fn canvas() -> egui::Frame {
    egui::Frame::new()
        .fill(CANVAS)
        .inner_margin(Margin::symmetric(16, 10))
}

/// The main action of a screen or dialog, in the accent.
pub fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).color(ON_ACCENT)).fill(ACCENT_FILL)
}

/// Names `response`, a button, `name` for screen readers and tests, reporting `on` as the state
/// it holds. `None` is a button that does something rather than holding a state, which a screen
/// reader then announces without one.
fn named(ui: &Ui, response: egui::Response, name: &str, on: Option<bool>) -> egui::Response {
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::Button, enabled, name);
        info.selected = on;
        info
    });
    response
}

/// A button showing `symbol` before `text`, named `text` alone.
pub fn icon_button(ui: &mut Ui, symbol: &str, text: &str, primary_look: bool) -> egui::Response {
    let button = if primary_look {
        let lit = |label: RichText| label.color(ON_ACCENT);
        egui::Button::new((lit(glyph(ui, symbol)), lit(RichText::new(text)))).fill(ACCENT_FILL)
    } else {
        egui::Button::new((glyph(ui, symbol), RichText::new(text)))
    };
    let response = ui.add(button);
    named(ui, response, text, None)
}

/// An icon that shows its button only on hover, named `name` and explained by `tip`.
pub fn quiet_icon(ui: &mut Ui, symbol: &str, name: &str, tip: &str) -> egui::Response {
    let button = egui::Button::new(glyph(ui, symbol).color(WEAK_TEXT)).frame_when_inactive(false);
    let response = ui.add(button).on_hover_text(tip);
    named(ui, response, name, None)
}

/// An icon button for the toolbar, named `name` and explained by `tip`.
///
/// `on` is the state a toggle holds, lit in the accent while it is `Some(true)`, and `None` for a
/// button that does something instead: the state reaches a screen reader as well as the eye, since
/// the accent alone says nothing to one.
pub fn tool(ui: &mut Ui, symbol: &str, name: &str, tip: &str, on: Option<bool>) -> egui::Response {
    let symbol = glyph(ui, symbol).size(16.0);
    let button = if on == Some(true) {
        egui::Button::new(symbol.color(ON_ACCENT)).fill(ACCENT_FILL)
    } else {
        egui::Button::new(symbol.color(TEXT)).frame_when_inactive(false)
    };
    let response = ui.add(button.min_size(vec2(30.0, 28.0))).on_hover_text(tip);
    named(ui, response, name, on)
}

/// An on and off switch, in the accent while on, named `name` for screen readers and tests.
pub fn switch(ui: &mut Ui, on: &mut bool, name: &str) -> egui::Response {
    let size = vec2(36.0, 20.0);
    let (rect, mut response) = ui.allocate_exact_size(size, egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let state = *on;
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, state, name));
    if ui.is_rect_visible(rect) {
        let lit = ui.ctx().animate_bool_responsive(response.id, *on);
        // Off is a dark well like an empty checkbox, outlined at 3:1 against the panels so it can
        // be found, and so unlit beside the accent fill of a switch that is on.
        let (fill, edge) = if *on {
            (ACCENT_FILL, Color32::TRANSPARENT)
        } else {
            (FIELD, CONTROL_OFF)
        };
        let (fill, edge) = if response.hovered() {
            (fill.gamma_multiply(1.15), edge.gamma_multiply(1.15))
        } else {
            (fill, edge)
        };
        let radius = rect.height() / 2.0;
        ui.painter().rect(
            rect,
            radius,
            fill,
            Stroke::new(1.0, edge),
            egui::StrokeKind::Inside,
        );
        let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), lit);
        let knob = egui::pos2(x, rect.center().y);
        ui.painter().circle_filled(knob, radius - 3.0, KNOB);
        if response.has_focus() {
            let ring = Stroke::new(2.0, ACCENT);
            ui.painter().rect_stroke(
                rect.expand(2.0),
                radius + 2.0,
                ring,
                egui::StrokeKind::Outside,
            );
        }
    }
    response
}

/// A moment of the audio as minutes, seconds and milliseconds, such as `01:23.456`.
#[must_use]
pub fn clock(seconds: f64) -> String {
    if !seconds.is_finite() {
        return "00:00.000".to_owned();
    }
    let sign = if seconds < 0.0 { "-" } else { "" };
    let millis = milliseconds(seconds);
    format!(
        "{sign}{:02}:{:02}.{:03}",
        millis.div_euclid(60_000),
        millis.div_euclid(1000).rem_euclid(60),
        millis.rem_euclid(1000)
    )
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "rounded positive display time saturates on overflow"
)]
/// Absolute `seconds` rounded to whole milliseconds, saturating if out of range.
fn milliseconds(seconds: f64) -> u64 {
    (seconds.abs() * 1000.0).round() as u64
}

/// `value` to `places` decimal places, without trailing zeroes.
#[must_use]
pub fn trimmed_decimal(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A one-line text field showing `current`, kept in `draft` while it has keyboard focus.
///
/// Returns the trimmed text once the field is entered or left, unless Escape cancelled the edit
/// or the text still matches `current`.
#[must_use]
pub fn text_field(
    ui: &mut Ui,
    caption: egui::Id,
    current: &str,
    draft: &mut Option<String>,
    take_focus: bool,
) -> Option<String> {
    let mut text = draft.take().unwrap_or_else(|| current.to_owned());
    let response = ui
        .add(egui::TextEdit::singleline(&mut text).desired_width(84.0))
        .labelled_by(caption);
    if take_focus {
        response.request_focus();
    }
    let left = response.lost_focus()
        && !ui.input(|input| input.key_pressed(egui::Key::Escape))
        && text.trim() != current;
    if response.has_focus() {
        *draft = Some(text);
        None
    } else if left {
        Some(text.trim().to_owned())
    } else {
        None
    }
}

/// A checkbox before `text`, both one target: a sunken square with an edge when off, filled in
/// the accent with a white tick when on.
pub fn check(ui: &mut Ui, on: &mut bool, text: &str) -> egui::Response {
    let square_w = 14.0;
    let galley = egui::WidgetText::from(text).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Body,
    );
    let gap = 7.0;
    let size = vec2(
        square_w + gap + galley.size().x,
        ui.spacing().interact_size.y.max(galley.size().y),
    );
    let (rect, mut response) = ui.allocate_exact_size(size, egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let (state, enabled) = (*on, ui.is_enabled());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, state, text));
    if ui.is_rect_visible(rect) {
        let square = egui::Rect::from_min_size(
            egui::pos2(rect.left(), rect.center().y - square_w / 2.0),
            vec2(square_w, square_w),
        );
        let hovered = response.hovered() && enabled;
        let painter = ui.painter();
        if *on {
            let fill = if hovered {
                ACCENT_FILL.gamma_multiply(1.15)
            } else {
                ACCENT_FILL
            };
            painter.rect_filled(square, 3.0, fill);
            #[expect(
                clippy::arithmetic_side_effects,
                reason = "egui position and vector arithmetic is floating-point"
            )]
            let at = |x: f32, y: f32| square.min + vec2(x, y) * square_w;
            painter.line(
                vec![at(0.24, 0.52), at(0.43, 0.7), at(0.76, 0.32)],
                Stroke::new(1.8, ON_ACCENT),
            );
        } else {
            // 3:1 against the panels behind it, since the edge is what identifies an empty box.
            let edge = if hovered {
                CONTROL_OFF.gamma_multiply(1.15)
            } else {
                CONTROL_OFF
            };
            painter.rect_filled(square, 3.0, FIELD);
            painter.rect_stroke(
                square,
                3.0,
                Stroke::new(1.0, edge),
                egui::StrokeKind::Inside,
            );
        }
        if response.has_focus() {
            let ring = Stroke::new(2.0, ACCENT);
            painter.rect_stroke(square.expand(2.0), 5.0, ring, egui::StrokeKind::Outside);
        }
        let color = if enabled { TEXT } else { WEAK_TEXT };
        let text_at = egui::pos2(
            square.right() + gap,
            rect.center().y - galley.size().y / 2.0,
        );
        painter.galley(text_at, galley, color);
    }
    response
}

/// A group of toolbar controls on a sunken strip, like a section of a hardware panel.
pub fn chip<R>(ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(WELL)
        .corner_radius(7)
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.horizontal(body).inner
        })
        .inner
}

/// A collapsible panel section, open to start with, under a title in small capitals.
pub fn section(ui: &mut Ui, text: &str, body: impl FnOnce(&mut Ui)) {
    headed_section(ui, Heading::new(text), body);
}

/// What a section's header says: its name, and beside it how many things it holds and a note,
/// where it has them.
#[derive(Clone, Copy, Debug)]
pub struct Heading<'a> {
    /// The section's name, which also names its fold to screen readers.
    text: &'a str,
    /// How many things the section holds, in a badge after its name.
    count: Option<usize>,
    /// A word on the section after the count, in the secondary grey.
    note: Option<&'a str>,
}

impl<'a> Heading<'a> {
    /// A header saying only `text`.
    #[must_use]
    pub const fn new(text: &'a str) -> Self {
        Self {
            text,
            count: None,
            note: None,
        }
    }

    /// This header with `count` in a badge after the name.
    #[must_use]
    pub const fn count(self, count: usize) -> Self {
        Self {
            count: Some(count),
            ..self
        }
    }

    /// This header with `note` after the name and count.
    #[must_use]
    pub const fn note(self, note: &'a str) -> Self {
        Self {
            note: Some(note),
            ..self
        }
    }
}

/// A [`section`] whose header says what `heading` does.
pub fn headed_section(ui: &mut Ui, heading: Heading<'_>, body: impl FnOnce(&mut Ui)) {
    card(ui, |ui| {
        let header = fold_header(ui, (heading, true), |_| {});
        fold_body(ui, header, body);
    });
}

/// A [`section`] folded to start with, for what is read more than changed.
pub fn folded_section(ui: &mut Ui, text: &str, body: impl FnOnce(&mut Ui)) {
    card(ui, |ui| {
        let header = fold_header(ui, (Heading::new(text), false), |_| {});
        fold_body(ui, header, body);
    });
}

/// A section whose header also holds controls at the trailing edge.
pub fn section_with_actions(
    ui: &mut Ui,
    heading: Heading<'_>,
    mut contents: impl FnMut(&mut Ui, bool),
) {
    card(ui, |ui| {
        let header = fold_header(ui, (heading, true), |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                contents(ui, true);
            });
        });
        fold_body(ui, header, |ui| contents(ui, false));
    });
}

/// A card, the raised surface each section of a panel sits on, with a gap under it before the
/// next.
pub fn card(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(RAISED)
        .corner_radius(6)
        .inner_margin(Margin {
            left: 10,
            right: 10,
            top: 4,
            bottom: 6,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui);
        });
    ui.add_space(8.0);
}

/// An entry of a navigation list, `symbol` and `name`.
///
/// It is lit with a coral edge and icon while `chosen` and faded while `dim`. Without `labelled`
/// it keeps to its icon, as a narrow rail does, and names itself in a tip.
pub fn nav_item(
    ui: &mut Ui,
    (name, symbol): (&str, &str),
    (chosen, dim, labelled): (bool, bool, bool),
) -> egui::Response {
    let size = vec2(ui.available_width(), 34.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, chosen, name));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if chosen || response.hovered() {
            painter.rect_filled(rect, 4.0, RAISED);
        }
        if chosen {
            let edge = egui::Rect::from_min_size(rect.min, vec2(2.0, rect.height()));
            painter.rect_filled(edge, 1.0, ACCENT);
        }
        let fade = |colour: Color32| {
            if dim {
                colour.gamma_multiply(0.45)
            } else {
                colour
            }
        };
        let lit = chosen || response.hovered();
        let ink = fade(if lit { TEXT } else { WEAK_TEXT });
        let mark = fade(if chosen { ACCENT } else { WEAK_TEXT });
        let icon_x = if labelled {
            rect.left() + 12.0
        } else {
            rect.center().x - 8.0
        };
        painter.text(
            egui::pos2(icon_x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            symbol,
            FontId::new(16.0, bound(ui, icons())),
            mark,
        );
        if labelled {
            painter.text(
                egui::pos2(rect.left() + 38.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                name,
                FontId::new(13.0, titles(ui)),
                ink,
            );
        }
    }
    if labelled {
        response
    } else {
        response.on_hover_text(name)
    }
}

/// A slider over `range` in coral up to a white knob, with the value in a box beside it.
///
/// The box can be typed into and shows `suffix` after its number, to `decimals` places. Arrow
/// keys step the slider by a hundredth of its range once it has the keyboard. Returns the
/// slider's response, changed when either changed the value.
pub fn slider(
    ui: &mut Ui,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    (suffix, decimals): (&str, usize),
) -> egui::Response {
    let (low, high) = (*range.start(), *range.end());
    let span = (high - low).max(f64::EPSILON);
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(vec2(284.0, 28.0), layout, |ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let (rect, mut response) =
            ui.allocate_exact_size(vec2(200.0, 20.0), egui::Sense::click_and_drag());
        let rail = egui::Rangef::new(rect.left() + 7.0, rect.right() - 7.0);
        let before = *value;
        if let Some(pos) = response.interact_pointer_pos()
            && (response.is_pointer_button_down_on() || response.clicked())
        {
            let along = f64::from(((pos.x - rail.min) / rail.span()).clamp(0.0, 1.0));
            *value = low + along * span;
        }
        if response.has_focus() {
            let (left, right) = ui.input(|input| {
                (
                    input.key_pressed(egui::Key::ArrowLeft),
                    input.key_pressed(egui::Key::ArrowRight),
                )
            });
            let step = span / 100.0;
            if left {
                *value = (*value - step).max(low);
            }
            if right {
                *value = (*value + step).min(high);
            }
        }
        let enabled = ui.is_enabled();
        let shown = *value;
        response.widget_info(|| egui::WidgetInfo::slider(enabled, shown, ""));
        if ui.is_rect_visible(rect) {
            let fade = |colour: Color32| {
                if enabled {
                    colour
                } else {
                    colour.gamma_multiply(0.4)
                }
            };
            let along = ((*value - low) / span).clamp(0.0, 1.0);
            #[expect(
                clippy::as_conversions,
                clippy::cast_possible_truncation,
                reason = "a fraction of the rail, from 0 to 1, narrowed to the precision egui draws with"
            )]
            let knob_x = rail.min + rail.span() * along as f32;
            let y = rect.center().y;
            let painter = ui.painter();
            let track = |from: f32, to: f32, colour: Color32| {
                let bar = egui::Rect::from_x_y_ranges(from..=to, (y - 2.0)..=(y + 2.0));
                painter.rect_filled(bar, 2.0, fade(colour));
            };
            track(rect.left(), rect.right(), CONTROL_LIT);
            track(rect.left(), knob_x, ACCENT);
            let knob = egui::pos2(knob_x, y);
            painter.circle_filled(knob, 10.0, CANVAS);
            painter.circle_filled(knob, 7.0, fade(TEXT));
            if response.has_focus() {
                painter.circle_stroke(knob, 10.0, Stroke::new(2.0, FOCUS));
            }
        }
        let number = egui::DragValue::new(value)
            .range(range)
            .suffix(suffix)
            .fixed_decimals(decimals)
            .speed(span / 200.0);
        let typed = egui::Frame::new()
            .fill(RAISED)
            .corner_radius(4)
            .inner_margin(Margin::symmetric(6, 3))
            .show(ui, |ui| {
                ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                ui.visuals_mut().widgets.inactive.bg_fill = Color32::TRANSPARENT;
                ui.add_sized(vec2(52.0, 20.0), number)
            })
            .inner;
        if (*value - before).abs() > f64::EPSILON || typed.changed() {
            response.mark_changed();
        }
        response
    })
    .inner
}

/// A combo box's icon: a thin chevron pointing down, in the secondary grey.
pub fn chevron_icon(ui: &Ui, rect: egui::Rect, _visuals: &egui::style::WidgetVisuals, _open: bool) {
    let centre = rect.center();
    let points = vec![
        egui::pos2(centre.x - 4.0, centre.y - 2.0),
        egui::pos2(centre.x, centre.y + 2.0),
        egui::pos2(centre.x + 4.0, centre.y - 2.0),
    ];
    ui.painter().line(points, Stroke::new(1.25, WEAK_TEXT));
}

/// A row of a list naming `name` with `detail` at its trailing edge, the full width of the list,
/// filled in the accent while it is the one `chosen`.
pub fn list_row(ui: &mut Ui, (name, detail): (&str, &str), chosen: bool) -> egui::Response {
    let size = vec2(ui.available_width(), 32.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let enabled = ui.is_enabled();
    let named = name.to_owned();
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, chosen, &named));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter().clone();
        let (fill, ink, weak) = if chosen {
            (ACCENT_FILL, ON_ACCENT, ON_ACCENT.gamma_multiply(0.8))
        } else if response.hovered() {
            (CONTROL, TEXT, WEAK_TEXT)
        } else {
            (CANVAS, TEXT, WEAK_TEXT)
        };
        painter.rect_filled(rect, 4.0, fill);
        let font = FontId::new(13.0, titles(ui));
        let name_galley = painter.layout_no_wrap(name.to_owned(), font, ink);
        let middle = |galley: &egui::Galley| rect.center().y - galley.size().y / 2.0;
        painter.galley(
            egui::pos2(rect.left() + 10.0, middle(&name_galley)),
            name_galley,
            ink,
        );
        let room = rect.shrink2(vec2(10.0, 0.0));
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(room)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
            |ui| {
                let text = RichText::new(detail).size(12.5).color(weak);
                ui.add(egui::Label::new(text).selectable(false));
            },
        );
        if response.has_focus() {
            let ring = Stroke::new(2.0, FOCUS);
            painter.rect_stroke(rect.expand(2.0), 5.0, ring, egui::StrokeKind::Outside);
        }
    }
    response
}

/// A section's header: its chevron and `text`, either of which folds and unfolds the section,
/// then `actions`. Starts open when `open`. Returns the fold, for [`fold_body`].
fn fold_header(
    ui: &mut Ui,
    (heading, open): (Heading<'_>, bool),
    actions: impl FnOnce(&mut Ui),
) -> egui::collapsing_header::CollapsingState {
    let text = heading.text;
    let id = ui.make_persistent_id(("section", text));
    let mut fold =
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, open);
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        let indent = 18.0;
        let name = RichText::new(text).family(titles(ui)).size(14.0);
        let galley = egui::WidgetText::from(name).into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        );
        let size = vec2(
            indent + galley.size().x,
            galley.size().y.max(ui.spacing().icon_width),
        );
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        if response.clicked() {
            fold.toggle(ui);
        }
        let enabled = ui.is_enabled();
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::DisclosureTriangle, enabled, text)
        });
        let expanded = fold.is_open();
        // A disclosure, as screen readers announce folds, rather than egui's plain button, and
        // so apart from the menu of the same name.
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_role(egui::accesskit::Role::DisclosureTriangle);
            node.set_expanded(expanded);
        });
        if ui.is_rect_visible(rect) {
            // A thin chevron, pointing down while open and turning to the right as it folds.
            let openness = fold.openness(ui.ctx());
            let centre = egui::pos2(rect.left() + 5.0, rect.center().y);
            let (sin, cos) = ((openness - 1.0) * std::f32::consts::FRAC_PI_2).sin_cos();
            let points = [(-4.0, -2.0), (0.0, 2.0), (4.0, -2.0)].map(|(x, y): (f32, f32)| {
                egui::pos2(centre.x + cos * x - sin * y, centre.y + sin * x + cos * y)
            });
            let chevron = Stroke::new(1.25, WEAK_TEXT);
            ui.painter().line(points.to_vec(), chevron);
            let at = egui::pos2(
                rect.left() + indent,
                rect.center().y - galley.size().y / 2.0,
            );
            ui.painter()
                .galley_with_override_text_color(at, galley, TEXT);
            if response.has_focus() {
                let ring = Stroke::new(2.0, FOCUS);
                ui.painter()
                    .rect_stroke(rect.expand(2.0), 4.0, ring, egui::StrokeKind::Outside);
            }
        }
        if let Some(count) = heading.count {
            egui::Frame::new()
                .fill(CONTROL)
                .corner_radius(3)
                .inner_margin(Margin::symmetric(6, 1))
                .show(ui, |ui| {
                    let number = RichText::new(count.to_string())
                        .monospace()
                        .size(11.0)
                        .color(WEAK_TEXT);
                    ui.label(number);
                });
        }
        if let Some(note) = heading.note {
            ui.label(RichText::new(note).size(12.0).color(WEAK_TEXT));
        }
        actions(ui);
    });
    fold
}

/// The body of a section under its [`fold_header`], while unfolded.
fn fold_body(
    ui: &mut Ui,
    mut fold: egui::collapsing_header::CollapsingState,
    body: impl FnOnce(&mut Ui),
) {
    fold.show_body_unindented(ui, |ui| {
        ui.add_space(4.0);
        body(ui);
        ui.add_space(4.0);
    });
}

/// The stage the notefield sits on, of a piece with the canvas around it.
pub fn stage() -> egui::Frame {
    egui::Frame::new().fill(STAGE).inner_margin(Margin::same(8))
}

/// A section title in small capitals.
#[must_use]
pub fn title(ui: &Ui, text: &str) -> RichText {
    RichText::new(text.to_uppercase())
        .family(titles(ui))
        .size(10.5)
        .color(WEAK_TEXT)
        .extra_letter_spacing(0.9)
}

/// The title of a dialog or a settings page, above the line that explains it.
#[must_use]
pub fn dialog_title(ui: &Ui, text: &str) -> RichText {
    RichText::new(text).family(titles(ui)).size(15.0)
}

/// Starts a panel section, with more room above its title than below.
pub fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(14.0);
    let text = title(ui, text);
    ui.label(text);
    ui.add_space(4.0);
}

/// Wide enough for every label in the side panels, so their values line up.
const LABEL_W: f32 = 84.0;

/// Labels and values, or `empty` when there are none.
pub fn fields(ui: &mut Ui, id: &str, rows: &[(&str, String)], empty: &str) {
    if rows.is_empty() {
        ui.weak(empty);
        return;
    }
    table(ui, id, |ui| {
        for (name, value) in rows {
            ui.weak(*name);
            ui.label(value);
            ui.end_row();
        }
    });
}

/// Two columns whose second starts at the same place in every section.
pub fn table(ui: &mut Ui, id: &str, rows: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id)
        .num_columns(2)
        .min_col_width(LABEL_W)
        .spacing([12.0, 6.0])
        .show(ui, rows);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `colour`'s red, green and blue in linear light.
    fn linear(colour: Color32) -> [f64; 3] {
        let channel = |value: u8| {
            let value = f64::from(value) / 255.0;
            if value <= 0.040_45 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        [
            channel(colour.r()),
            channel(colour.g()),
            channel(colour.b()),
        ]
    }

    /// WCAG relative luminance of `colour`, drawn opaque.
    fn luminance(colour: Color32) -> f64 {
        let [red, green, blue] = linear(colour);
        0.2126 * red + 0.7152 * green + 0.0722 * blue
    }

    /// The contrast ratio between `a` and `b`, from 1.0 to 21.0.
    fn contrast(a: Color32, b: Color32) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn an_off_control_stays_three_to_one_against_every_surface_it_sits_on() {
        // WCAG 1.4.11: a switch or checkbox that is off has no fill or text, so its edge is the
        // only thing that says a control is there.
        for surface in [PANEL, RAISED, CHROME, TOOLBAR, CANVAS] {
            let ratio = contrast(CONTROL_OFF, surface);
            assert!(ratio >= 3.0, "{CONTROL_OFF:?} on {surface:?} is {ratio:.2}");
        }
    }

    /// The track a switch draws while `on`, its fill and outline in the one shape.
    fn track(on: bool) -> egui::epaint::RectShape {
        let mut state = on;
        let mut output = egui::Context::default().run_ui(egui::RawInput::default(), |ui| {
            switch(ui, &mut state, "Switch");
        });
        output.textures_delta.clear();
        output
            .shapes
            .into_iter()
            .find_map(|clipped| {
                if let egui::Shape::Rect(rect) = clipped.shape
                    && (rect.rect.height() - 20.0).abs() < 0.01
                {
                    Some(rect)
                } else {
                    None
                }
            })
            .unwrap()
    }

    #[test]
    fn an_off_switch_is_an_outlined_well_dimmer_than_a_lit_one() {
        let (off, on) = (track(false), track(true));
        // Off has to look unlit beside on by its brightness, not by its hue alone.
        let apart = contrast(on.fill, off.fill);
        assert!(
            apart >= 2.0 && luminance(off.fill) < luminance(on.fill),
            "the on and off tracks are {apart:.2}:1 apart"
        );
        // The outline is what finds it on a panel, held at 3:1 by the test above.
        assert_eq!(off.stroke.color, CONTROL_OFF);
    }

    #[test]
    fn text_stays_readable_on_every_surface_it_is_drawn_on() {
        for surface in [
            CHROME, PANEL, CANVAS, RAISED, FIELD, TOOLBAR, STAGE, WELL, ROW_HOVER, FOCUS_TINT,
        ] {
            for (name, text) in [("TEXT", TEXT), ("WEAK_TEXT", WEAK_TEXT)] {
                let ratio = contrast(text, surface);
                assert!(ratio >= 4.5, "{name} on {surface:?} is {ratio:.2}");
            }
        }
        let on_fill = contrast(ON_ACCENT, ACCENT_FILL);
        assert!(on_fill >= 4.5, "ON_ACCENT on ACCENT_FILL is {on_fill:.2}");
    }

    /// The graphite every neutral token is one of, darkest first: grays cooled a touch toward
    /// blue, as the design's surfaces are.
    const RAMP: [Color32; 12] = [
        Color32::from_rgb(0x11, 0x12, 0x14),
        Color32::from_rgb(0x17, 0x18, 0x1a),
        Color32::from_rgb(0x1c, 0x1d, 0x20),
        Color32::from_rgb(0x23, 0x24, 0x27),
        Color32::from_rgb(0x2c, 0x2d, 0x31),
        Color32::from_rgb(0x37, 0x38, 0x3d),
        Color32::from_rgb(0x3d, 0x3f, 0x44),
        Color32::from_rgb(0x5a, 0x5d, 0x64),
        Color32::from_rgb(0x6f, 0x73, 0x7b),
        Color32::from_rgb(0xa3, 0xa6, 0xad),
        Color32::from_rgb(0xe9, 0xea, 0xec),
        Color32::from_rgb(0xf5, 0xf6, 0xf7),
    ];

    #[test]
    fn every_neutral_token_is_a_step_of_a_ramp_whose_steps_tell_apart() {
        // Two grays a hair apart read as one, and only multiply the names for it.
        for pair in RAMP.windows(2) {
            let lightness = |colour| oklab(linear(colour))[0];
            let step = lightness(pair[1]) - lightness(pair[0]);
            assert!(
                step >= 0.012,
                "{:?} and {:?} are {step:.3} apart",
                pair[0],
                pair[1]
            );
            // Cool, never coloured: the hue lives in the accents.
            let [_, green_red, blue_yellow] = oklab(linear(pair[1]));
            assert!(
                green_red.hypot(blue_yellow) < 0.02,
                "{:?} is tinted",
                pair[1]
            );
        }
        for (name, colour) in [
            ("TEXT", TEXT),
            ("WEAK_TEXT", WEAK_TEXT),
            ("CHROME", CHROME),
            ("PANEL", PANEL),
            ("CANVAS", CANVAS),
            ("RAISED", RAISED),
            ("FIELD", FIELD),
            ("TOOLBAR", TOOLBAR),
            ("STAGE", STAGE),
            ("WELL", WELL),
            ("EDGE", EDGE),
            ("CONTROL_OFF", CONTROL_OFF),
            ("ROW_HOVER", ROW_HOVER),
            ("COLUMN_BG", COLUMN_BG),
            ("LANES_BG", LANES_BG),
            ("DIVIDER", DIVIDER),
            ("BEAT_LINE", BEAT_LINE),
            ("BEAT_LINE_STRONG", BEAT_LINE_STRONG),
            ("SIXTEENTH_LINE", SIXTEENTH_LINE),
            ("MEASURE_LINE", MEASURE_LINE),
            ("FAKE", FAKE),
            ("WAVE_BG", WAVE_BG),
            ("KNOB", KNOB),
        ] {
            assert!(RAMP.contains(&colour), "{name} is {colour:?}, off the ramp");
        }
    }

    /// Oklab lightness, green–red and blue–yellow of the linear-light `[red, green, blue]`.
    fn oklab([red, green, blue]: [f64; 3]) -> [f64; 3] {
        let long = (0.412_221_47 * red + 0.536_332_54 * green + 0.051_445_993 * blue).cbrt();
        let medium = (0.211_903_5 * red + 0.680_699_55 * green + 0.107_396_96 * blue).cbrt();
        let short = (0.088_302_46 * red + 0.281_718_84 * green + 0.629_978_7 * blue).cbrt();
        [
            0.210_454_26 * long + 0.793_617_8 * medium - 0.004_072_047 * short,
            1.977_998_5 * long - 2.428_592_2 * medium + 0.450_593_7 * short,
            0.025_904_037 * long + 0.782_771_77 * medium - 0.808_675_77 * short,
        ]
    }

    /// OKLCH hue of `colour` in degrees.
    fn hue(colour: Color32) -> f64 {
        let [_, green_red, blue_yellow] = oklab(linear(colour));
        blue_yellow.atan2(green_red).to_degrees().rem_euclid(360.0)
    }

    /// Degrees between the hues of `a` and `b`, at most 180.
    fn apart(a: Color32, b: Color32) -> f64 {
        let gap = (hue(a) - hue(b)).abs();
        gap.min(360.0 - gap)
    }

    #[test]
    fn every_layer_colour_is_told_apart_from_what_shares_the_notefield_with_it() {
        // A layer's colour lands beside the markers, the taps and the outline of a selected note,
        // so inside 15 degrees of hue it stops saying which layer a note is on. The other note
        // kinds are left out: a mine's ring and a hold's or roll's body tell them apart, and a
        // layer's stripe sits on a lane-dark gutter beside the head it marks. So is ACCENT: it
        // draws the cursor's line across the lanes and the chart being edited, never a note.
        for colour in charter_document::LayerColour::ALL {
            for (name, other) in [
                ("SECTION", SECTION),
                ("BOOKMARK", BOOKMARK),
                ("TAP", TAP),
                ("FOCUS", FOCUS),
            ] {
                let gap = apart(layer_colour(colour), other);
                assert!(gap >= 15.0, "{colour:?} is {gap:.1} degrees from {name}");
            }
        }
    }

    #[test]
    fn the_layer_palette_keeps_its_entries_apart_from_each_other() {
        for one in charter_document::LayerColour::ALL {
            for two in charter_document::LayerColour::ALL {
                if one == two {
                    continue;
                }
                let gap = apart(layer_colour(one), layer_colour(two));
                assert!(gap >= 15.0, "{one:?} is {gap:.1} degrees from {two:?}");
            }
        }
    }

    /// Colour vision as matrices on linear light, after Machado, Oliveira and Fernandes (2009)
    /// at full severity: typical vision, then the three kinds of colour blindness.
    const VISIONS: [(&str, [[f64; 3]; 3]); 4] = [
        (
            "typical",
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        ),
        (
            "protanopia",
            [
                [0.152_286, 1.052_583, -0.204_868],
                [0.114_503, 0.786_281, 0.099_216],
                [-0.003_882, -0.048_116, 1.051_998],
            ],
        ),
        (
            "deuteranopia",
            [
                [0.367_322, 0.860_646, -0.227_968],
                [0.280_085, 0.672_501, 0.047_413],
                [-0.011_82, 0.042_94, 0.968_881],
            ],
        ),
        (
            "tritanopia",
            [
                [1.255_528, -0.076_749, -0.178_779],
                [-0.078_411, 0.930_809, 0.147_602],
                [0.004_733, 0.691_367, 0.303_9],
            ],
        ),
    ];

    #[test]
    fn every_pair_of_layer_colours_stays_apart_to_colour_blind_eyes() {
        // Hue is what colour blindness takes, so the palette spends lightness to keep each pair
        // at least 6 apart in OKLab (×100), some six just-noticeable steps, whatever the vision.
        let colours = charter_document::LayerColour::ALL;
        for (vision, matrix) in VISIONS {
            let seen = |colour| {
                let light = linear(layer_colour(colour));
                oklab(matrix.map(|row| {
                    (row[0] * light[0] + row[1] * light[1] + row[2] * light[2]).clamp(0.0, 1.0)
                }))
            };
            for (index, one) in colours.iter().enumerate() {
                for two in &colours[index + 1..] {
                    let (a, b) = (seen(*one), seen(*two));
                    let gap = 100.0
                        * ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2))
                            .sqrt();
                    assert!(
                        gap >= 6.0,
                        "{one:?} and {two:?} are {gap:.1} apart to {vision}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_refused_anchor_pulses_to_a_colour_an_anchor_is_not_already() {
        // rows.rs lerps an anchor toward REFUSED, so the two must not already match.
        for (name, anchor) in [("ANCHOR", ANCHOR), ("ANCHOR_FOCUS", ANCHOR_FOCUS)] {
            let gap = apart(REFUSED, anchor);
            assert!(gap >= 15.0, "REFUSED is {gap:.1} degrees from {name}");
        }
    }

    #[test]
    fn the_timing_window_separates_its_markers_from_the_waveform_under_them() {
        // Either hue or lightness has to carry each pair; the residuals do it by hue and a
        // selected anchor by lightness.
        for (name, marker) in [
            ("RESIDUAL_EARLY", RESIDUAL_EARLY),
            ("RESIDUAL_LATE", RESIDUAL_LATE),
            ("ANCHOR_SELECTED", ANCHOR_SELECTED),
        ] {
            let split = apart(marker, TIMING_WAVE) >= 15.0
                || (luminance(marker) - luminance(TIMING_WAVE)).abs() > 0.2;
            assert!(split, "{name} does not separate from TIMING_WAVE");
        }
    }

    #[test]
    fn figtree_and_jetbrains_mono_lead_and_fallback_fonts_come_last() {
        let cjk = ("cjk".to_owned(), Arc::new(egui::FontData::from_static(&[])));
        let fonts = fonts(std::slice::from_ref(&cjk));
        assert!(fonts.font_data.contains_key("cjk"));
        for family in [FontFamily::Proportional, semibold(), FontFamily::Monospace] {
            let names = &fonts.families[&family];
            assert_eq!(names.last().map(String::as_str), Some("cjk"), "{family:?}");
        }

        let text = &fonts.families[&FontFamily::Proportional];
        assert_eq!(text.first().map(String::as_str), Some("figtree"));
        let titles = &fonts.families[&semibold()];
        assert_eq!(titles.first().map(String::as_str), Some("figtree-semibold"));
        let numbers = &fonts.families[&FontFamily::Monospace];
        assert_eq!(numbers.first().map(String::as_str), Some("jetbrains-mono"));
        assert!(!fonts.families[&icons()].contains(&"cjk".to_owned()));
    }

    #[test]
    fn a_clock_rounds_across_minute_boundaries_and_keeps_negative_times() {
        assert_eq!(clock(59.9995), "01:00.000");
        assert_eq!(clock(-61.234), "-01:01.234");
        assert_eq!(clock(0.0004), "00:00.000");
    }

    #[test]
    fn a_clock_treats_non_finite_times_as_zero() {
        assert_eq!(clock(f64::NAN), "00:00.000");
        assert_eq!(clock(f64::INFINITY), "00:00.000");
        assert_eq!(clock(f64::NEG_INFINITY), "00:00.000");
    }

    #[test]
    fn a_trimmed_decimal_keeps_requested_precision_without_trailing_zeroes() {
        assert_eq!(trimmed_decimal(120.0, 3), "120");
        assert_eq!(trimmed_decimal(1.25, 3), "1.25");
        assert_eq!(trimmed_decimal(-0.001, 3), "-0.001");
    }

    #[test]
    fn empty_fields_show_the_placeholder_instead_of_a_value_grid() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            fields(ui, "empty", &[], "No values");
        });
        output.textures_delta.clear();
        assert!(output.shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == "No values")
        }));
    }

    #[test]
    fn palette_entries_have_distinct_visible_colours() {
        let colours: Vec<_> = charter_document::LayerColour::ALL
            .into_iter()
            .map(layer_colour)
            .collect();
        assert_eq!(colours.len(), 8);
        for colour in &colours {
            assert!(colour.r().max(colour.g()).max(colour.b()) >= 160);
        }
        for (index, colour) in colours.iter().enumerate() {
            assert!(!colours[index + 1..].contains(colour));
        }
    }
}

/// Proofs for Kani, run with `cargo kani -p charter-style`.
#[cfg(kani)]
mod proofs {
    #[kani::proof]
    fn every_short_millisecond_count_splits_into_minutes_seconds_and_millis() {
        let millis: u16 = kani::any();
        let minutes = millis / 60_000;
        let seconds = (millis / 1000) % 60;
        let remainder = millis % 1000;
        assert!(seconds < 60 && remainder < 1000);
        assert_eq!(
            u32::from(minutes) * 60_000 + u32::from(seconds) * 1000 + u32::from(remainder),
            u32::from(millis)
        );
    }
}
