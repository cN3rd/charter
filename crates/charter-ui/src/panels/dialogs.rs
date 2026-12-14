use super::empty::notice;
use super::{Align, Layout, RichText, Ui, egui, fields, icon, style};

/// What to do with unsaved changes that are about to be lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SaveChanges {
    /// Save the changes before leaving.
    Save,
    /// Leave without saving the changes.
    DontSave,
    /// Stay in the song without losing its changes.
    Cancel,
}

/// Which song metadata to keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OfferTags {
    /// Import the tags.
    Import,
    /// Keep the song's own values.
    KeepMine,
}

/// What to do with unsaved changes from an earlier run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Restore {
    /// Restore the changes.
    Restore,
    /// Discard the changes.
    Discard,
}

/// Whether to download the tracker's weights.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DownloadWeights {
    /// Download the weights.
    Download,
    /// Cancel the request.
    Cancel,
}

/// Answer to help installing `FFmpeg`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FfmpegAnswer {
    /// Copy the package manager's exact install command.
    CopyCommand,
    /// Download a release build into charter's data folder.
    Download,
    /// Dismiss the help.
    Later,
}

/// Whether to run the tracker on the CPU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RunOnCpu {
    /// Run on the CPU.
    Run,
    /// Cancel the request.
    Cancel,
}

/// Whether to use the selected file format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChooseFormat {
    /// Use the selected format.
    Choose,
    /// Cancel the import or export.
    Cancel,
}

/// Whether to reset the open chart's timing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResetTiming {
    /// Reset the timing.
    Reset,
    /// Keep the timing.
    Cancel,
}

/// Whether to replace the open chart's timing with the timing found from its audio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FoundTiming {
    /// Use what the finder found.
    Use,
    /// Leave the current timing alone.
    Keep,
}

/// Asks whether to save the changes to the song in `name` before they are lost. Escape or a
/// click outside cancels.
pub(crate) fn ask_to_save(ui: &Ui, name: &str) -> Option<SaveChanges> {
    let mut answer = None;
    let modal = egui::Modal::new(egui::Id::unique("save changes")).show(ui.ctx(), |ui| {
        ui.set_max_width(380.0);
        ui.label(style::dialog_title(ui, &format!("Save changes to {name}?")));
        ui.add_space(4.0);
        ui.label("Changes are lost unless you save them.");
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if ui.add(style::primary("Save")).clicked() {
                answer = Some(SaveChanges::Save);
            }
            if ui.button("Don't save").clicked() {
                answer = Some(SaveChanges::DontSave);
            }
            if ui.button("Cancel").clicked() {
                answer = Some(SaveChanges::Cancel);
            }
        });
    });
    answer.or_else(|| modal.should_close().then_some(SaveChanges::Cancel))
}

/// Asks whether to take the title and artist an audio file's tags carry over the song's own.
/// Only an answer closes it.
pub(crate) fn offer_tags(ui: &Ui, title: Option<&str>, artist: Option<&str>) -> Option<OfferTags> {
    let mut answer = None;
    egui::Modal::new(egui::Id::unique("offer tags")).show(ui.ctx(), |ui| {
        ui.set_max_width(380.0);
        let heading = style::dialog_title(ui, "Import song metadata?");
        ui.label(heading);
        ui.add_space(4.0);
        ui.label("Do you want to import song metadata from tags?");
        ui.add_space(8.0);
        let rows: Vec<_> = [("Title", title), ("Artist", artist)]
            .into_iter()
            .filter_map(|(name, value)| value.map(|value| (name, value.to_owned())))
            .collect();
        fields(ui, "offered tags", &rows, "");
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if ui.add(style::primary("Import")).clicked() {
                answer = Some(OfferTags::Import);
            }
            if ui.button("Keep mine").clicked() {
                answer = Some(OfferTags::KeepMine);
            }
        });
    });
    answer
}

/// Asks whether to restore the unsaved changes to the song in `name` that an earlier run kept.
/// Only an answer closes it.
pub(crate) fn ask_to_restore(ui: &Ui, name: &str) -> Option<Restore> {
    let mut answer = None;
    egui::Modal::new(egui::Id::unique("restore changes")).show(ui.ctx(), |ui| {
        ui.set_max_width(380.0);
        let question = format!("Restore unsaved changes to {name}?");
        ui.label(style::dialog_title(ui, &question));
        ui.add_space(4.0);
        ui.label("charter closed before they were saved.");
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if ui.add(style::primary("Restore")).clicked() {
                answer = Some(Restore::Restore);
            }
            if ui.button("Discard").clicked() {
                answer = Some(Restore::Discard);
            }
        });
    });
    answer
}

/// Asks whether to download the missing tracker binary and/or model weights.
pub(crate) fn ask_to_download_weights(
    ui: &Ui,
    tracker: charter_session::Tracker,
    assets: charter_session::TimingAssets,
) -> Option<DownloadWeights> {
    let mut answer = None;
    egui::Modal::new(egui::Id::unique("download weights")).show(ui.ctx(), |ui| {
        ui.set_max_width(420.0);
        let question = "Download the beat tracker?";
        ui.label(style::dialog_title(ui, question));
        ui.add_space(4.0);
        ui.label(match (tracker, assets) {
            (charter_session::Tracker::BeatThis, charter_session::TimingAssets::Weights) => {
                "Finding the timing uses Beat This!, a beat tracker from the Institute of \
                 Computational Perception at JKU Linz, released under the MIT licence. Its \
                 weights are 81 MB, downloaded once from the authors' server, cloud.cp.jku.at, \
                 into charter's data folder. Nothing about the song is sent."
            }
            (charter_session::Tracker::BeatThis, charter_session::TimingAssets::Binary) => {
                "Finding the timing uses beatthis-cli, a standalone Beat This! executable \
                 (about 3 MB), downloaded once from github.com/cN3rd/beatthis-cli into charter's \
                 data folder. Nothing about the song is sent."
            }
            (charter_session::Tracker::BeatThis, charter_session::TimingAssets::Both) => {
                "Finding the timing uses Beat This!, a beat tracker from the Institute of \
                 Computational Perception at JKU Linz, released under the MIT licence. Charter \
                 will download beatthis-cli (about 3 MB) from github.com/cN3rd/beatthis-cli and \
                 its 81 MB weights from cloud.cp.jku.at into charter's data folder. Nothing about \
                 the song is sent."
            }
            (
                charter_session::Tracker::Mapperatorinator,
                charter_session::TimingAssets::Weights,
            ) => {
                "Finding the timing uses the timing model of Mapperatorinator by OliBomby, \
                 released under the MIT licence, and runs on the graphics card. Its weights are \
                 416 MB, downloaded once from Hugging Face, huggingface.co, into charter's data \
                 folder. Nothing about the song is sent."
            }
            (charter_session::Tracker::Mapperatorinator, charter_session::TimingAssets::Binary) => {
                "Finding the timing uses timingator-cli, a standalone Mapperatorinator executable \
                 (about 22 MB), downloaded once from github.com/cN3rd/timingator-cli into \
                 charter's data folder. Nothing about the song is sent."
            }
            (charter_session::Tracker::Mapperatorinator, charter_session::TimingAssets::Both) => {
                "Finding the timing uses the timing model of Mapperatorinator by OliBomby, \
                 released under the MIT licence, and runs on the graphics card. Charter will \
                 download timingator-cli (about 22 MB) from github.com/cN3rd/timingator-cli and \
                 its 416 MB weights from Hugging Face, huggingface.co, into charter's data \
                 folder. Nothing about the song is sent."
            }
        });
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if ui.add(style::primary("Download")).clicked() {
                answer = Some(DownloadWeights::Download);
            }
            if ui.button("Cancel").clicked() {
                answer = Some(DownloadWeights::Cancel);
            }
        });
    });
    answer
}

/// Shows the host's help for getting a standalone timing tracker executable.
pub(crate) fn ask_to_install_tracker(
    ui: &Ui,
    tracker: charter_session::Tracker,
    help: &charter_session::TrackerHelp,
) -> Option<FfmpegAnswer> {
    let mut answer = None;
    let title = match tracker {
        charter_session::Tracker::BeatThis => "Install beatthis-cli?",
        charter_session::Tracker::Mapperatorinator => "Install timingator-cli?",
    };
    let modal =
        egui::Modal::new(egui::Id::unique(("install tracker", tracker))).show(ui.ctx(), |ui| {
            ui.set_max_width(420.0);
            ui.label(style::dialog_title(ui, title));
            ui.add_space(4.0);
            ui.label(help.text.as_str());
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if help.downloadable && ui.add(style::primary("Download")).clicked() {
                    answer = Some(FfmpegAnswer::Download);
                }
                if ui.button("Not now").clicked() {
                    answer = Some(FfmpegAnswer::Later);
                }
            });
        });
    answer.or_else(|| modal.should_close().then_some(FfmpegAnswer::Later))
}

/// Shows the host's help for getting `FFmpeg` and the one thing it offers to do.
pub(crate) fn ask_to_install_ffmpeg(
    ui: &Ui,
    help: &charter_session::FfmpegHelp,
) -> Option<FfmpegAnswer> {
    let mut answer = None;
    let modal = egui::Modal::new(egui::Id::unique("install ffmpeg")).show(ui.ctx(), |ui| {
        ui.set_max_width(420.0);
        ui.label(style::dialog_title(ui, "Install ffmpeg?"));
        ui.add_space(4.0);
        ui.label(help.text.as_str());
        if let charter_session::FfmpegOffer::Command(command) = &help.offer {
            ui.label(RichText::new(command).monospace());
        }
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            let offered = match help.offer {
                charter_session::FfmpegOffer::Download => {
                    Some(("Download", FfmpegAnswer::Download))
                }
                charter_session::FfmpegOffer::Command(_) => {
                    Some(("Copy command", FfmpegAnswer::CopyCommand))
                }
                charter_session::FfmpegOffer::Nothing => None,
            };
            if let Some((label, offered)) = offered
                && ui.add(style::primary(label)).clicked()
            {
                answer = Some(offered);
            }
            if ui.button("Not now").clicked() {
                answer = Some(FfmpegAnswer::Later);
            }
        });
    });
    answer.or_else(|| modal.should_close().then_some(FfmpegAnswer::Later))
}

/// Asks whether to find the timing on the CPU when there is no graphics card.
pub(crate) fn ask_to_run_on_cpu(ui: &Ui) -> Option<RunOnCpu> {
    let mut answer = None;
    egui::Modal::new(egui::Id::unique("run on cpu")).show(ui.ctx(), |ui| {
        ui.set_max_width(420.0);
        let question = "No graphics card found";
        ui.label(style::dialog_title(ui, question));
        ui.add_space(4.0);
        ui.label(
            "Mapperatorinator runs on the graphics card, and charter found none it can use. It can \
             run on the CPU instead, but much more slowly: a few minutes of song can take over a \
             quarter of an hour, during which the timing cannot be found again.",
        );
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if ui.add(style::primary("Run on the CPU")).clicked() {
                answer = Some(RunOnCpu::Run);
            }
            if ui.button("Cancel").clicked() {
                answer = Some(RunOnCpu::Cancel);
            }
        });
    });
    answer
}

/// Asks whether to replace the current timing with the one found. Only an answer closes it.
pub(crate) fn ask_to_use_timing(ui: &Ui, summary: &str) -> Option<FoundTiming> {
    let mut answer = None;
    egui::Modal::new(egui::Id::unique("use found timing")).show(ui.ctx(), |ui| {
        ui.set_max_width(420.0);
        ui.label(style::dialog_title(ui, "Use the timing found?"));
        ui.add_space(4.0);
        ui.label(format!(
            "Found {summary}. Using it replaces the open chart's timing; Undo brings the current \
             timing back."
        ));
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if ui.add(style::primary("Use it")).clicked() {
                answer = Some(FoundTiming::Use);
            }
            if ui.button("Keep the current timing").clicked() {
                answer = Some(FoundTiming::Keep);
            }
        });
    });
    answer
}

/// Asks which of `names` a file is, for formats that share its extension.
/// `chosen` is the pick so far.
pub(crate) fn choose_format<'a>(
    ui: &Ui,
    verb: &str,
    names: impl IntoIterator<Item = &'a str>,
    chosen: &mut usize,
) -> Option<ChooseFormat> {
    let mut answer = None;
    egui::Modal::new(egui::Id::unique("choose format")).show(ui.ctx(), |ui| {
        ui.set_max_width(420.0);
        let question = "Which game is the file for?";
        ui.label(style::dialog_title(ui, question));
        ui.add_space(4.0);
        ui.label("Games read the same kind of file their own ways, so the notes depend on which.");
        ui.add_space(8.0);
        for (index, name) in names.into_iter().enumerate() {
            ui.radio_value(chosen, index, name);
        }
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if ui.add(style::primary(verb)).clicked() {
                answer = Some(ChooseFormat::Choose);
            }
            if ui.button("Cancel").clicked() {
                answer = Some(ChooseFormat::Cancel);
            }
        });
    });
    answer
}

/// Asks whether to reset the open chart's timing.
pub(crate) fn ask_to_reset_timing(ui: &Ui) -> Option<ResetTiming> {
    let mut answer = None;
    egui::Modal::new(egui::Id::unique("reset timing")).show(ui.ctx(), |ui| {
        ui.set_max_width(400.0);
        let question = "Reset the timing?";
        ui.label(style::dialog_title(ui, question));
        ui.add_space(4.0);
        ui.label(
            "Every BPM change, meter, stop and game timing event of the open chart's timing goes, \
             and it plays at 120 BPM in 4/4 from 0 ms. Notes keep their beats. Undo brings the \
             timing back.",
        );
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if ui.add(style::primary("Reset")).clicked() {
                answer = Some(ResetTiming::Reset);
            }
            if ui.button("Cancel").clicked() {
                answer = Some(ResetTiming::Cancel);
            }
        });
    });
    answer
}

/// Why the last file did not open, or the last edit was refused, floating at the foot of the
/// area `ui` fills. Says whether the user dismissed it.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "egui position offsets use vector subtraction"
)]
pub(crate) fn toast(ui: &Ui, message: &str) -> bool {
    let area = ui.max_rect();
    let width = (area.width() - 32.0).clamp(160.0, 640.0);
    egui::Area::new(ui.scope_id().with("toast"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_BOTTOM)
        .fixed_pos(area.center_bottom() - egui::vec2(0.0, 16.0))
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style())
                .fill(style::NOTICE)
                .corner_radius(8)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.horizontal(|ui| {
                        ui.label(style::glyph(ui, icon::WARNING).color(style::WARN));
                        let text = ui.add(
                            egui::Label::new(RichText::new(message).color(style::WARN)).wrap(),
                        );
                        // An assertive live alert, so a screen reader reads the failure out when it
                        // appears: AccessKit announces live nodes, whatever their role. Both go on
                        // the text itself, which is what there is to announce, and name it: egui
                        // files a label's text under the value an alert does not carry.
                        ui.ctx().accesskit_node_builder(text.id, |node| {
                            node.set_role(egui::accesskit::Role::Alert);
                            node.set_live(egui::accesskit::Live::Assertive);
                            node.set_label(message.to_owned());
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let tip = "Dismiss this message";
                            style::quiet_icon(ui, icon::X, "Dismiss", tip).clicked()
                        })
                        .inner
                    })
                    .inner
                })
                .inner
        })
        .inner
}

/// Why the open song cannot be edited.
pub(crate) fn read_only(ui: &mut Ui, why: &charter_editor::ReadOnly) {
    notice(ui, icon::LOCK_SIMPLE, |ui| {
        ui.label(format!("Read only: {why}"));
    });
    ui.add_space(4.0);
}

#[cfg(test)]
mod tests {
    use egui::accesskit::{Live, Role};
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    use super::*;

    fn answer<T: Copy + std::fmt::Debug + PartialEq + 'static>(
        dialog: fn(&Ui) -> Option<T>,
        button: &str,
        expected: T,
    ) {
        let mut harness = Harness::builder().allow_missing_glyphs().build_ui_state(
            move |ui, result: &mut Option<T>| *result = dialog(ui).or(*result),
            None,
        );
        harness.run();
        assert_eq!(harness.state(), &None);
        harness.get_by_label(button).click();
        harness.run();
        assert_eq!(harness.state(), &Some(expected), "{button}");
    }

    #[test]
    fn every_question_returns_the_choice_named_by_its_button() {
        answer(|ui| ask_to_restore(ui, "Demo"), "Restore", Restore::Restore);
        answer(|ui| ask_to_restore(ui, "Demo"), "Discard", Restore::Discard);
        answer(
            |ui| offer_tags(ui, Some("Title"), Some("Artist")),
            "Import",
            OfferTags::Import,
        );
        answer(
            |ui| offer_tags(ui, Some("Title"), Some("Artist")),
            "Keep mine",
            OfferTags::KeepMine,
        );
        answer(
            |ui| {
                ask_to_download_weights(
                    ui,
                    charter_session::Tracker::BeatThis,
                    charter_session::TimingAssets::Weights,
                )
            },
            "Download",
            DownloadWeights::Download,
        );
        answer(
            |ui| {
                ask_to_download_weights(
                    ui,
                    charter_session::Tracker::BeatThis,
                    charter_session::TimingAssets::Weights,
                )
            },
            "Cancel",
            DownloadWeights::Cancel,
        );
        answer(
            |ui| {
                ask_to_install_tracker(
                    ui,
                    charter_session::Tracker::BeatThis,
                    &charter_session::TrackerHelp {
                        text: "Download beatthis-cli?".into(),
                        downloadable: true,
                    },
                )
            },
            "Download",
            FfmpegAnswer::Download,
        );
        answer(
            |ui| {
                ask_to_install_tracker(
                    ui,
                    charter_session::Tracker::Mapperatorinator,
                    &charter_session::TrackerHelp::default(),
                )
            },
            "Not now",
            FfmpegAnswer::Later,
        );
        answer(ask_to_run_on_cpu, "Run on the CPU", RunOnCpu::Run);
        answer(ask_to_run_on_cpu, "Cancel", RunOnCpu::Cancel);
        answer(ask_to_reset_timing, "Reset", ResetTiming::Reset);
        answer(ask_to_reset_timing, "Cancel", ResetTiming::Cancel);
        answer(|ui| ask_to_save(ui, "Demo"), "Save", SaveChanges::Save);
        answer(
            |ui| ask_to_save(ui, "Demo"),
            "Don't save",
            SaveChanges::DontSave,
        );
        answer(|ui| ask_to_save(ui, "Demo"), "Cancel", SaveChanges::Cancel);
    }

    #[test]
    fn choosing_a_format_reports_choose_or_cancel_and_keeps_the_selection() {
        for (button, expected) in [
            ("Import", ChooseFormat::Choose),
            ("Cancel", ChooseFormat::Cancel),
        ] {
            let mut harness = Harness::builder().allow_missing_glyphs().build_ui_state(
                |ui, (chosen, answer): &mut (usize, Option<ChooseFormat>)| {
                    *answer = choose_format(ui, "Import", ["First", "Second"], chosen).or(*answer);
                },
                (0, None),
            );
            harness.run();
            harness.get_by_label("Second").click();
            harness.run();
            harness.get_by_label(button).click();
            harness.run();
            assert_eq!(harness.state(), &(1, Some(expected)), "{button}");
        }
    }

    fn ffmpeg_help(offer: charter_session::FfmpegOffer) -> Harness<'static, Option<FfmpegAnswer>> {
        let help = charter_session::FfmpegHelp {
            text: "The host's help".to_owned(),
            offer,
        };
        let mut harness = Harness::builder().allow_missing_glyphs().build_ui_state(
            move |ui, answer: &mut Option<FfmpegAnswer>| {
                *answer = ask_to_install_ffmpeg(ui, &help).or(*answer);
            },
            None,
        );
        harness.run();
        assert!(harness.query_by_label("The host's help").is_some());
        harness
    }

    #[test]
    fn ffmpeg_help_shows_a_command_to_copy() {
        let mut harness = ffmpeg_help(charter_session::FfmpegOffer::Command(
            "sudo apt install ffmpeg".to_owned(),
        ));
        assert!(harness.query_by_label("sudo apt install ffmpeg").is_some());
        harness.get_by_label("Copy command").click();
        harness.run();
        assert_eq!(harness.state(), &Some(FfmpegAnswer::CopyCommand));
    }

    #[test]
    fn ffmpeg_help_offers_the_hosts_download() {
        let mut harness = ffmpeg_help(charter_session::FfmpegOffer::Download);
        harness.get_by_label("Download").click();
        harness.run();
        assert_eq!(harness.state(), &Some(FfmpegAnswer::Download));
    }

    #[test]
    fn ffmpeg_help_without_an_offer_only_dismisses() {
        let mut harness = ffmpeg_help(charter_session::FfmpegOffer::Nothing);
        assert!(harness.query_by_label("Download").is_none());
        assert!(harness.query_by_label("Copy command").is_none());
        harness.get_by_label("Not now").click();
        harness.run();
        assert_eq!(harness.state(), &Some(FfmpegAnswer::Later));
    }

    #[test]
    fn a_failure_toast_is_an_alert_so_a_screen_reader_reads_it_out() {
        let message = "Could not save: the disk is full";
        let mut harness = Harness::builder().allow_missing_glyphs().build_ui_state(
            |ui, dismissed: &mut bool| *dismissed |= toast(ui, message),
            false,
        );
        harness.run();
        // The node carrying the failure text is itself the alert, so there is one thing to read,
        // and it is live, since AccessKit announces live nodes whatever their role.
        let alert = harness.get_by_label(message);
        assert_eq!(alert.accesskit_node().role(), Role::Alert);
        assert_eq!(alert.accesskit_node().live(), Live::Assertive);
        harness.get_by_label("Dismiss").click();
        harness.run();
        assert!(harness.state());
    }
}
