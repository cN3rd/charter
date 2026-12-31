//! The About window: what charter is, which build this is, its licence and its credits.

use super::{egui, heading};

/// Where charter's source, releases and issues are.
pub(super) const REPOSITORY: &str = "https://github.com/cN3rd/charter";
/// Where CI publishes the book, user guide first.
pub(super) const BOOK: &str = "https://cn3rd.github.io/charter/";

/// The version, CI build tag and source commit, when available.
pub(super) fn version_line(version: &str, commit: Option<&str>, build: Option<&str>) -> String {
    if let Some(build) = build.filter(|build| !build.is_empty()) {
        return format!(
            "Version {version}, build {build}, commit {}",
            commit.unwrap_or("unknown")
        );
    }
    match commit {
        Some(commit) => format!("Version {version}, commit {commit}"),
        None => format!("Version {version}, development build"),
    }
}

/// The About window, while `open` is set.
#[expect(
    clippy::non_ascii_literal,
    reason = "Jan Schl\u{fc}ter's name is credited as he spells it"
)]
pub(crate) fn about(ctx: &egui::Context, open: &mut bool) {
    let mut shown = *open;
    let mut closed = false;
    egui::Window::new("About charter")
        .open(&mut shown)
        .collapsible(false)
        .resizable(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.heading("charter");
            ui.label(version_line(
                env!("CARGO_PKG_VERSION"),
                option_env!("CHARTER_COMMIT"),
                option_env!("CHARTER_BUILD"),
            ));
            ui.label("A chart editor for rhythm games: StepMania, Tap Tap Revenge and osu!mania.");
            ui.label("Licensed under MIT or Apache-2.0, at your choice.");
            ui.horizontal_wrapped(|ui| {
                ui.hyperlink_to("User guide", BOOK);
                ui.hyperlink_to("Source code", REPOSITORY);
                ui.hyperlink_to("Releases", format!("{REPOSITORY}/releases"));
                ui.hyperlink_to("Report a problem", format!("{REPOSITORY}/issues"));
            });
            ui.add_space(8.0);
            heading(ui, "Credits");
            for credit in [
                "Figtree, by the Figtree Project Authors, and JetBrains Mono, by the JetBrains Mono \
                 Project Authors, under the SIL Open Font License 1.1.",
                "Phosphor icons, by Helena Zhang and Tobias Fried, under the MIT licence.",
                "The metronome and note-tick sounds, made for charter and dedicated to the public \
                 domain (CC0).",
                "Beat This!, by Francesco Foscarin, Jan Schlüter and Gerhard Widmer, reimplemented \
                 in Rust; its weights download from its authors.",
                "Mapperatorinator, by OliBomby, under the MIT licence, ported to Rust; its \
                 weights download from Hugging Face.",
                "The Rust crates charter is built from are listed with their licences in \
                 licenses/THIRD-PARTY.md beside the program.",
            ] {
                ui.label(credit);
            }
            ui.add_space(8.0);
            if ui.button("Close").clicked() {
                closed = true;
            }
        });
    *open = shown && !closed;
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn a_packaged_build_names_its_commit_and_a_development_build_says_so() {
        assert_eq!(
            version_line("0.3.0", Some("1a2b3c4d5e6f"), None),
            "Version 0.3.0, commit 1a2b3c4d5e6f"
        );
        assert_eq!(
            version_line("0.3.0", None, None),
            "Version 0.3.0, development build"
        );
        assert_eq!(
            version_line("0.3.0", Some("1a2b3c4d5e6f"), Some("")),
            "Version 0.3.0, commit 1a2b3c4d5e6f"
        );
    }

    #[test]
    fn ci_builds_name_the_published_release() {
        assert_eq!(
            version_line("0.3.0", Some("1a2b3c4d5e6f"), Some("ci-42")),
            "Version 0.3.0, build ci-42, commit 1a2b3c4d5e6f"
        );
        assert_eq!(
            version_line("0.3.0", None, Some("ci-42")),
            "Version 0.3.0, build ci-42, commit unknown"
        );
    }

    #[test]
    fn the_window_shows_the_commit_version_licence_and_credits_and_closes() {
        let mut harness = Harness::builder()
            .allow_missing_glyphs()
            .build_ui_state(|ui, open: &mut bool| about(ui.ctx(), open), true);
        harness.run();
        let Some(commit) = option_env!("CHARTER_COMMIT") else {
            panic!("Cargo builds must identify their commit, or mark it unknown");
        };
        let version = format!("Version {}", env!("CARGO_PKG_VERSION"));
        let commit = format!("commit {commit}");
        for shown in [
            version.as_str(),
            commit.as_str(),
            "MIT or Apache-2.0",
            "Figtree",
            "JetBrains Mono",
            "Mapperatorinator",
            "Beat This!",
        ] {
            assert!(harness.query_by_label_contains(shown).is_some(), "{shown}");
        }
        if let Some(build) = option_env!("CHARTER_BUILD").filter(|build| !build.is_empty()) {
            let build = format!("build {build}");
            assert!(harness.query_by_label_contains(&build).is_some(), "{build}");
        }
        harness.get_by_label("Close").click();
        harness.run();
        assert!(!*harness.state());
    }
}
