use super::song::WIDE;
use super::{Action, RichText, Song, Ui, egui, style, table};

/// The song's markers, each of which jumps the cursor to it when clicked. In a song open for
/// editing, Enter or leaving the field names the section at the cursor, starting one if there
/// is none. Escape cancels the draft, and each marker can be removed.
pub(crate) fn markers(
    ui: &mut Ui,
    song: &Song,
    draft: &mut Option<String>,
    actions: &mut Vec<Action>,
) {
    let count = song.document().document().markers.len();
    let heading = style::Heading::new("Markers").count(count);
    style::headed_section(ui, heading, |ui| markers_body(ui, song, draft, actions));
}

/// The markers, each a row of its kind's dot, its bar and its name, which jumps the cursor
/// there when clicked, then the field for naming the section at the cursor.
#[expect(
    clippy::too_many_lines,
    reason = "each row drawn left to right, then the field"
)]
fn markers_body(ui: &mut Ui, song: &Song, draft: &mut Option<String>, actions: &mut Vec<Action>) {
    let editable = song.read_only().is_none();
    let document = song.document().document();
    if document.markers.is_empty() {
        ui.weak("No markers");
    }
    let timing = song.timing();
    ui.spacing_mut().item_spacing.y = 2.0;
    for marker in &document.markers {
        let text = if marker.text.is_empty() {
            "(unnamed)"
        } else {
            marker.text.as_str()
        };
        let here = marker.tick == song.cursor();
        let size = egui::vec2(ui.available_width(), 28.0);
        let (rect, row) = ui.allocate_exact_size(size, egui::Sense::click());
        row.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, here, text));
        let row = row.on_hover_text(text);
        if row.clicked() {
            actions.push(Action::JumpTo(marker.tick));
        }
        let lit = row.hovered() || ui.rect_contains_pointer(rect);
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            if here || lit {
                let fill = if here {
                    style::CANVAS
                } else {
                    style::ROW_HOVER
                };
                painter.rect_filled(rect, 4.0, fill);
            }
            let dot = egui::pos2(rect.left() + 12.0, rect.center().y);
            match &marker.kind {
                charter_document::MarkerKind::Section => {
                    painter.circle_filled(dot, 4.0, style::SECTION);
                }
                charter_document::MarkerKind::Bookmark => {
                    let ring = egui::Stroke::new(1.5, style::BOOKMARK);
                    painter.circle_stroke(dot, 3.25, ring);
                }
                charter_document::MarkerKind::Other(_) => {
                    painter.circle_filled(dot, 4.0, style::OTHER);
                }
            }
            let bar = timing.grid_position(marker.tick).measure.to_string();
            painter.text(
                egui::pos2(rect.left() + 26.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                bar,
                egui::FontId::monospace(11.0),
                style::WEAK_TEXT,
            );
            let room = (rect.width() - 52.0 - 28.0).max(0.0);
            let name = egui::WidgetText::from(RichText::new(text).size(13.0)).into_galley(
                ui,
                Some(egui::TextWrapMode::Truncate),
                room,
                egui::TextStyle::Body,
            );
            let at = egui::pos2(rect.left() + 52.0, rect.center().y - name.size().y / 2.0);
            ui.painter().galley(at, name, style::TEXT);
        }
        if editable {
            let corner =
                egui::Rect::from_min_max(egui::pos2(rect.right() - 28.0, rect.top()), rect.max);
            let mut slot = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(corner)
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            // Out of the way until the row is under the pointer, as the list reads names.
            if !lit {
                slot.multiply_opacity(0.0);
            }
            let remove = style::quiet_icon(
                &mut slot,
                style::icon::TRASH,
                &format!("Remove marker {text}"),
                "Remove this marker; Ctrl+Z brings it back",
            );
            if remove.clicked() {
                actions.push(Action::RemoveMarker(marker.key()));
            }
        }
    }
    if editable {
        ui.add_space(6.0);
        table(ui, "section here", |ui| {
            let caption = ui.label(
                RichText::new("Section here")
                    .size(12.0)
                    .color(style::WEAK_TEXT),
            );
            let current = song.section().unwrap_or_default();
            let mut text = draft.take().unwrap_or_else(|| current.to_owned());
            let field = ui
                .add(
                    egui::TextEdit::singleline(&mut text)
                        .hint_text("none")
                        .desired_width(WIDE),
                )
                .labelled_by(caption.id);
            let left = field.lost_focus()
                && !ui.input(|input| input.key_pressed(egui::Key::Escape))
                && text.trim() != current;
            if field.has_focus() {
                *draft = Some(text);
            } else if left {
                actions.push(Action::SetSection(text.trim().to_owned()));
            }
            ui.end_row();
        });
    }
}

#[cfg(test)]
mod tests {
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn editable_markers() -> Harness<'static, (Song, Option<String>, Vec<Action>)> {
        let song = Song::new(
            charter_stepmania::demo::song(),
            &[&charter_stepmania::Plugin],
        );
        let mut harness = Harness::builder()
            .allow_missing_glyphs()
            .with_size(egui::vec2(650.0, 900.0))
            .build_ui_state(
                |ui, (song, draft, actions): &mut (Song, Option<String>, Vec<Action>)| {
                    markers(ui, song, draft, actions);
                    ui.button("Elsewhere").clicked();
                },
                (song, None, Vec::new()),
            );
        harness.run();
        harness
    }

    #[test]
    fn leaving_a_changed_section_field_sets_its_name_without_enter() {
        let mut harness = editable_markers();
        harness
            .get_by_role_and_label(Role::TextInput, "Section here")
            .focus();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness
            .get_by_role_and_label(Role::TextInput, "Section here")
            .type_text("Opening");
        harness.run();
        harness.get_by_label("Elsewhere").click();
        harness.run();
        assert_eq!(
            harness.state().2,
            [Action::SetSection("Opening".to_owned())]
        );
    }

    #[test]
    fn leaving_an_unchanged_section_field_sends_no_edit() {
        let mut harness = editable_markers();
        harness
            .get_by_role_and_label(Role::TextInput, "Section here")
            .focus();
        harness.run();
        harness.get_by_label("Elsewhere").click();
        harness.run();
        assert!(harness.state().2.is_empty());
    }

    #[test]
    fn escape_discards_a_section_draft_without_editing_it() {
        let mut harness = editable_markers();
        harness
            .get_by_role_and_label(Role::TextInput, "Section here")
            .focus();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness
            .get_by_role_and_label(Role::TextInput, "Section here")
            .type_text("Opening");
        harness.run();
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(harness.state().2.is_empty());
        assert!(harness.state().1.is_none());
        assert_eq!(
            harness
                .get_by_role_and_label(Role::TextInput, "Section here")
                .value()
                .as_deref(),
            Some("Intro")
        );
    }
}
