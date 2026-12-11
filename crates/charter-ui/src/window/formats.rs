//! The session chooses formats and plans imports and exports; this view shows the choice.

use super::{Action, Window};
use crate::panels;
use charter_session::Ticket;

impl Window {
    /// Whether the session's plugins read songs from another program.
    pub(super) fn songs_importable(session: &super::Session) -> bool {
        session.songs_importable()
    }

    /// Whether the open song's plugin writes another format.
    pub(super) fn song_exportable(session: &super::Session) -> bool {
        session.song_exportable()
    }

    /// Show the pending format choices, sending the decision back to the session.
    pub(super) fn choose_format(
        &mut self,
        session: &mut super::Session,
        ui: &egui::Ui,
        id: Ticket,
        importing: bool,
    ) {
        let verb = if importing { "Import" } else { "Export" };
        let Some(choice) = session.files().choosing() else {
            return;
        };
        let names = choice.formats.iter().map(|(_, _, name)| name.as_str());
        let Some(answer) =
            panels::choose_format(ui, verb, names, self.activities.format_choice(id))
        else {
            return;
        };
        let action = match answer {
            panels::ChooseFormat::Choose => Action::ChooseFormat(charter_session::FormatId(
                *self.activities.format_choice(id),
            )),
            panels::ChooseFormat::Cancel => Action::CancelFormat,
        };
        self.activities.finish_format();
        self.apply(session, action);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::num::NonZeroU32;
    use std::path::PathBuf;

    use egui_kittest::Harness;

    use charter_document::Metadata;
    use charter_document::{FileName, ResourcePath};
    use charter_plugin::{NewChart, NewSong, RulesetPlugin, SongResource};

    use crate::window::test_support::*;
    use crate::window::{Action, Note, Request};

    /// A new Tap Tap Revenge song on its Extreme level, as its plugin starts one.
    fn ttr_song() -> ValidDocument {
        let song = NewSong {
            metadata: Metadata {
                title: "sudo".to_owned(),
                artist: "Mr. Bill".to_owned(),
                audio: ResourcePath::new("audio.ogg").unwrap(),
                preview: None,
                artwork: None,
                genre: None,
                ext: charter_document::Extensions::new(),
            },
            layout: 0,
            charts: vec![NewChart {
                name: "Extreme".to_owned(),
                level: Some(3),
            }],
        };
        charter_ttr::Plugin.new_song(&song).unwrap()
    }

    /// A window of the games that start songs, with `song` open from `/songs/sudo.json`.
    fn opened(song: &ValidDocument) -> Editor {
        let mut app = Editor::new(GAMES);
        app.answer(Answer::Opened {
            path: (Path::new("/songs/sudo.json")).to_path_buf(),
            bytes: song.to_json().unwrap(),
        });
        app
    }

    /// Picks `format` in the dialog asking which game a file is for, then `verb`.
    fn pick(harness: &mut Harness<'_, Editor>, format: &str, verb: &str) {
        harness.run();
        harness.get_by_label(format).click();
        harness.run();
        harness.get_by_label(verb).click();
        harness.run();
    }

    /// The open song's first chart's note kinds, as the document names them.
    fn kinds(app: &Editor) -> Vec<String> {
        let song = app.song().unwrap();
        song.document().charts[0]
            .objects
            .iter()
            .map(|object| object.kind.to_string())
            .collect()
    }

    #[test]
    fn importing_asks_for_any_format_a_game_reads_and_the_files_beside_it() {
        let mut app = Editor::new(GAMES);
        assert!(app.songs_importable());
        assert!(!Editor::new(PLUGINS).songs_importable());
        app.apply(Action::ImportSong);
        let requests = app.take_requests();
        let [
            Request::ChooseImport {
                formats,
                companions,
            },
        ] = requests.as_slice()
        else {
            panic!("an import asks for a file");
        };
        let names: Vec<&str> = formats.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Tap Tap Revenge track",
                "Tap Tap Revenge: Tour track",
                "Tap Tap Revenge track, custom tap theme",
                "Editor on Fire MIDI",
                "Tap Tap Reloaded MIDI",
            ]
        );
        assert_eq!(companions, &[FileName::new("info.plist").unwrap()]);
    }

    #[test]
    fn a_track_opens_as_the_game_picked_for_it_unsaved_with_its_audio_beside_it() {
        let mut song = opened(&ttr_song());
        song.apply(Action::Place {
            tick: Tick::new(0),
            lane: LaneIndex::new(2),
            note: Note::Tap,
        });
        song.apply(Action::Place {
            tick: Tick::new(960),
            lane: LaneIndex::new(1),
            note: Note::Tap,
        });
        let track = charter_ttr::Plugin
            .export_song(0, song.song().unwrap().document(), None)
            .unwrap()
            .bytes;
        let mut harness = window(Editor::new(GAMES));
        let path = PathBuf::from("/tracks/sudo.track/taptrack.TTR2_TRACK");
        harness.state_mut().answer(Answer::ImportedSong {
            path,
            bytes: track,
            companions: BTreeMap::new(),
        });
        assert!(
            harness.state().session.opened().is_none(),
            "it waits on the game"
        );
        pick(&mut harness, "Tap Tap Revenge: Tour track", "Import");
        let app = harness.state();
        let opened = app.song().unwrap();
        assert_eq!(opened.document().document().metadata.title, "sudo");
        assert!(opened.read_only().is_none());
        assert_eq!(app.path().map(Path::to_path_buf), None);
        assert_eq!(
            app.audio_file(),
            Some(PathBuf::from("/tracks/sudo.track/audio.m4a"))
        );
        assert_eq!(
            app.message(),
            Some("Imported Tap Tap Revenge: Tour track as a Tap Tap Revenge song.")
        );
        assert_eq!(kinds(app), ["tap", "tap"]);
    }

    #[test]
    fn cancelling_the_game_leaves_the_song_open() {
        let mut harness = window(opened(&ttr_song()));
        harness.state_mut().answer(Answer::ImportedSong {
            path: (Path::new("/a/b.mid")).to_path_buf(),
            bytes: (b"MThd").to_vec(),
            companions: BTreeMap::new(),
        });
        harness.run();
        harness.get_by_label("Cancel").click();
        harness.run();
        assert!(harness.state().session.files().choosing().is_none());
        assert_eq!(
            harness.state().path().map(Path::to_path_buf),
            Some(PathBuf::from("/songs/sudo.json"))
        );
        assert_eq!(harness.state().message(), None);
    }

    #[test]
    fn another_file_with_the_same_formats_starts_at_the_first_game() {
        let mut harness = window(opened(&ttr_song()));
        for path in ["/a/first.mid", "/b/second.mid"] {
            harness.state_mut().answer(Answer::ImportedSong {
                path: PathBuf::from(path),
                bytes: b"MThd".to_vec(),
                companions: BTreeMap::new(),
            });
            harness.run();
            if path == "/a/first.mid" {
                harness.get_by_label("Tap Tap Reloaded MIDI").click();
                harness.run();
            }
        }
        assert_eq!(
            harness
                .get_by_role_and_label(Role::RadioButton, "Editor on Fire MIDI")
                .accesskit_node()
                .toggled(),
            Some(egui::accesskit::Toggled::True)
        );
    }

    #[test]
    fn a_file_no_game_reads_or_that_does_not_read_is_refused_and_leaves_the_song_open() {
        let mut harness = window(opened(&ttr_song()));
        harness.state_mut().answer(Answer::ImportedSong {
            path: (Path::new("/a/b.osu")).to_path_buf(),
            bytes: (b"").to_vec(),
            companions: BTreeMap::new(),
        });
        assert_eq!(
            harness.state().message(),
            Some("/a/b.osu did not import: no game reads that kind of file")
        );
        harness.state_mut().answer(Answer::ImportedSong {
            path: (Path::new("/a/b.mid")).to_path_buf(),
            bytes: (b"not midi").to_vec(),
            companions: BTreeMap::new(),
        });
        pick(&mut harness, "Tap Tap Reloaded MIDI", "Import");
        assert!(
            harness
                .state()
                .message()
                .unwrap()
                .starts_with("/a/b.mid did not import: not a MIDI file")
        );
        assert_eq!(
            harness.state().path().map(Path::to_path_buf),
            Some(PathBuf::from("/songs/sudo.json"))
        );
    }

    #[test]
    fn an_import_says_what_it_left_out_even_after_asking_about_unsaved_changes() {
        let mut app = opened(&ttr_song());
        app.apply(Action::Place {
            tick: Tick::new(0),
            lane: LaneIndex::new(0),
            note: Note::Tap,
        });
        assert!(app.modified());
        let midi = charter_ttr::Plugin.export_song(3, app.song().unwrap().document(), None);
        let mut harness = window(app);
        harness.state_mut().answer(Answer::ImportedSong {
            path: (Path::new("/eof/notes.mid")).to_path_buf(),
            bytes: midi.unwrap().bytes,
            companions: BTreeMap::new(),
        });
        pick(&mut harness, "Editor on Fire MIDI", "Import");
        harness.get_by_label("Don't save").click();
        harness.run();
        assert_eq!(
            harness.state().message(),
            Some("Imported Editor on Fire MIDI as a Tap Tap Revenge song.")
        );
        let song = harness.state().song().unwrap();
        assert_eq!(song.document().document().metadata.artist, "");
    }

    #[test]
    fn exporting_reports_success_and_omissions_only_after_the_host_confirms_the_write() {
        let mut app = opened(&ttr_song());
        assert!(app.song_exportable());
        app.apply(Action::ExportSong);
        let requests = app.take_requests();
        let [Request::ChooseExport { name, formats }] = requests.as_slice() else {
            panic!("an export asks where");
        };
        assert_eq!(name, "sudo");
        assert_eq!(formats.len(), 5);
        let mut harness = window(app);
        harness.state_mut().answer(Answer::ExportedSong {
            path: (Path::new("/out/notes.mid")).to_path_buf(),
        });
        pick(&mut harness, "Editor on Fire MIDI", "Export");
        let taken = harness.state_mut().take_requests();
        let written: Vec<_> = taken
            .iter()
            .filter_map(|request| {
                if let Request::WriteExport {
                    ticket,
                    path,
                    bytes,
                    ..
                } = request
                {
                    Some((path, bytes, ticket))
                } else {
                    None
                }
            })
            .collect();
        let [(path, bytes, ticket)] = written.as_slice() else {
            panic!("an export writes a file: {taken:?}");
        };
        assert_eq!(*path, &PathBuf::from("/out/notes.mid"));
        assert!(bytes.starts_with(b"MThd"));
        assert_eq!(
            harness.state().message(),
            Some("Exporting Editor on Fire MIDI\u{2026}")
        );
        harness.state_mut().answer(Answer::ExportWritten {
            ticket: **ticket,
            path: PathBuf::from("/out/notes.mid"),
        });
        assert_eq!(
            harness.state().message(),
            Some(
                "Exported Editor on Fire MIDI to /out/notes.mid, leaving out layer names, order, \
                 colours, visibility and locks (1 layer across 1 chart); the artist, which a \
                 MIDI file has no place for; the theme, which a MIDI file has no place for."
            )
        );
    }

    #[test]
    fn a_plugin_cannot_export_a_file_outside_the_chosen_folder() {
        #[derive(Debug)]
        struct Escaping;

        #[expect(
            clippy::missing_trait_methods,
            reason = "the test plugin uses the trait's defaults for unrelated methods"
        )]
        impl RulesetPlugin for Escaping {
            fn id(&self) -> &'static str {
                "ttr"
            }

            fn check(
                &self,
                _: charter_document::DocumentView<'_>,
            ) -> Result<(), Box<dyn Error + Send + Sync>> {
                Ok(())
            }

            fn song_formats(&self) -> Vec<charter_plugin::SongFormat> {
                vec![charter_plugin::SongFormat {
                    name: "track".to_owned(),
                    extensions: vec!["ttr2_track".to_owned()],
                    companions: Vec::new(),
                }]
            }

            fn export_song(
                &self,
                _: usize,
                _: &ValidDocument,
                _: Option<std::time::Duration>,
            ) -> Result<charter_plugin::ExportedSong, Box<dyn Error + Send + Sync>> {
                Ok(charter_plugin::ExportedSong {
                    bytes: Vec::new(),
                    file_name: None,
                    beside: BTreeMap::from([(FileName::new("../escape.txt")?, b"escape".to_vec())]),
                    copies: Vec::new(),
                    left_out: Vec::new(),
                })
            }
        }

        let mut app = Editor::new(&[&Escaping]);
        let song = ttr_song();
        app.answer(Answer::Opened {
            path: (Path::new("/songs/sudo.json")).to_path_buf(),
            bytes: song.to_json().unwrap(),
        });
        app.answer(Answer::ExportedSong {
            path: (Path::new("/chosen/song.ttr2_track")).to_path_buf(),
        });

        let requests = app.take_requests();
        assert!(
            !requests
                .iter()
                .any(|request| matches!(request, Request::WriteExport { .. })),
            "{requests:?}"
        );
        assert!(app.message().unwrap().contains("../escape.txt"));
    }

    #[test]
    fn a_file_named_for_no_format_is_written_as_the_first_with_its_extension() {
        let mut app = opened(&ttr_song());
        app.answer(Answer::ExportedSong {
            path: (Path::new("/out/taptrack")).to_path_buf(),
        });
        let requests = app.take_requests();
        let [
            Request::WriteExport {
                ticket,
                path,
                bytes,
                ..
            },
        ] = requests.as_slice()
        else {
            panic!("an export writes a file");
        };
        assert_eq!(path, &PathBuf::from("/out/taptrack.ttr2_track"));
        assert!(bytes.starts_with(b"bplist00"));
        app.answer(Answer::ExportFailed {
            ticket: *ticket,
            path: path.clone(),
            why: ("disk full").to_owned(),
        });
        assert_eq!(
            app.message(),
            Some("/out/taptrack.ttr2_track was not written: disk full")
        );
    }

    #[test]
    fn a_track_is_written_as_the_game_s_folder_with_its_info_audio_and_artwork() {
        let mut song = ttr_song().document().clone();
        song.metadata.audio = ResourcePath::new("song.mp3").unwrap();
        song.metadata.artwork = Some(ResourcePath::new("cover.jpg").unwrap());
        song.metadata.preview = Some(charter_document::Preview {
            start_seconds: charter_document::AudioTime::try_from(30.0).unwrap(),
            length_seconds: None,
        });
        let mut app = opened(&ValidDocument::new(song).unwrap());
        app.answer_audio(AudioJob::Ready {
            file: (Path::new("/songs/song.mp3")).to_path_buf(),
            seconds: 129.5,
        });
        app.answer(Answer::ExportedSong {
            path: (Path::new("/out/sudo.track/sudo.ttr2_track")).to_path_buf(),
        });
        let mut harness = window(app);
        pick(&mut harness, "Tap Tap Revenge track", "Export");
        let requests = harness.state_mut().take_requests();
        let Some(Request::WriteExport {
            ticket,
            path,
            bytes,
            beside,
            resources,
        }) = requests
            .iter()
            .find(|request| matches!(request, Request::WriteExport { .. }))
        else {
            panic!("an export writes a file: {requests:?}");
        };
        let folder = PathBuf::from("/out/sudo.track");
        assert_eq!(path, &folder.join("taptrack.ttr2_track"));
        assert!(bytes.starts_with(b"bplist00"));
        let [(info, plist)] = beside.as_slice() else {
            panic!("one file beside: {beside:?}");
        };
        assert_eq!(info, &folder.join("info.plist"));
        let plist = String::from_utf8_lossy(plist);
        assert!(plist.contains("<real>129.5</real>"), "{plist}");
        assert!(plist.contains("<string>TTRDJ</string>"), "{plist}");
        assert_eq!(
            resources,
            &[
                (
                    PathBuf::from("/songs/song.mp3"),
                    folder.join("audio.m4a"),
                    SongResource::M4aAudio
                ),
                (
                    PathBuf::from("/songs/cover.jpg"),
                    folder.join("artwork.png"),
                    SongResource::SquareArtwork {
                        side: NonZeroU32::new(80).unwrap()
                    }
                ),
                (
                    PathBuf::from("/songs/cover.jpg"),
                    folder.join("artwork@2x.png"),
                    SongResource::SquareArtwork {
                        side: NonZeroU32::new(160).unwrap()
                    }
                ),
            ]
        );
        assert_eq!(
            harness.state().message(),
            Some("Exporting Tap Tap Revenge track\u{2026}")
        );
        harness.state_mut().answer(Answer::ExportWritten {
            ticket: *ticket,
            path: folder.join("taptrack.ttr2_track"),
        });
        assert_eq!(
            harness.state().message(),
            Some(
                "Exported Tap Tap Revenge track to /out/sudo.track/taptrack.ttr2_track, leaving \
                 out layer names, order, colours, visibility and locks (1 layer across 1 chart); \
                 the preview, which the game has no place for."
            )
        );
    }

    #[test]
    fn a_song_whose_game_writes_no_other_format_does_not_export() {
        let mut app = Editor::new(PLUGINS);
        app.apply(Action::OpenDemo);
        assert!(!app.song_exportable());
        app.apply(Action::ExportSong);
        app.answer(Answer::ExportedSong {
            path: (Path::new("/out/song.mid")).to_path_buf(),
        });
        assert_eq!(app.take_requests(), []);
    }
}
