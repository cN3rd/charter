//! charter's editor in a native window, opening the song whose path is the first argument, if
//! there is one. Songs of the built-in rulesets can be edited. The window asks this program to
//! read and write files and to show file dialogs, and this program keeps the user's settings and
//! the autosave of unsaved changes between runs.

// A release build on Windows is a window, not a console program with a window beside it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};

mod audio_preparation;
mod binary;
mod disk;
mod ffmpeg;
mod finder;
mod host;
mod player;
mod recovery;
mod report;
mod stretch;

#[cfg(test)]
mod test_support;

use charter_plugin::RulesetPlugin;
use charter_session::{Picture, Settings};
use charter_ui::Window;

use crate::audio_preparation::AudioPreparation;
use crate::ffmpeg::Ffmpeg;
use crate::host::{ClipboardActivity, ExportActivity, Host, Service};
use crate::recovery::Recovery;
#[cfg(test)]
use charter_session::{Answer, Request, Saved};

/// The ruleset plugins built into charter.
const PLUGINS: &[&dyn RulesetPlugin] = &[
    &charter_stepmania::Plugin,
    &charter_ttr::Plugin,
    &charter_osu_mania::Plugin,
];

/// Where the settings are kept in eframe's storage: as the changes from the defaults, and in the
/// whole copy older versions kept, read when there are no changes kept yet.
const SETTINGS: &str = "settings.changes";
/// Legacy storage key used when the changes-only settings are absent.
const OLD_SETTINGS: &str = "settings";

/// The app's name, which also names its folder in the user's data.
const APP: &str = "charter";

/// A native file dialog for charter songs.
/// Where a song saved as `chosen` goes: `<name>/<name>.json` beside it, named after the file
/// chosen without its `.json`, or `chosen` itself when it already is such a file.
fn project_file(chosen: &Path) -> Option<PathBuf> {
    let name = chosen.file_name()?.to_str()?;
    let name = name.strip_suffix(".json").unwrap_or(name);
    if name.is_empty() {
        return None;
    }
    let beside = chosen.parent()?;
    let file = format!("{name}.json");
    if beside.file_name().and_then(|folder| folder.to_str()) == Some(name) {
        return Some(beside.join(file));
    }
    Some(beside.join(name).join(file))
}

/// The system's fonts for Japanese, Chinese and Korean, whatever the locale, since song titles
/// come in any script: each a name and its file's bytes, one of each file, in that order. A font
/// that cannot be read is left out, and a system without any draws those titles as boxes.
fn cjk_fonts() -> Vec<(String, Vec<u8>)> {
    use system_fonts::{FontPreset, FontStyle, FoundFontSource};
    let presets = [
        FontPreset::Japanese,
        FontPreset::SimplifiedChinese,
        FontPreset::TraditionalChinese,
        FontPreset::Korean,
    ];
    let mut seen = std::collections::HashSet::new();
    // ponytail: one CJK collection can run to tens of megabytes, read on the window's thread at
    // start; read it off the thread if startup shows it.
    system_fonts::find_from_presets(presets, FontStyle::Sans)
        .into_iter()
        .filter_map(|font| {
            let bytes = match font.source {
                FoundFontSource::Path(path) => {
                    if !seen.insert(path.clone()) {
                        return None;
                    }
                    std::fs::read(path).ok()?
                }
                FoundFontSource::Bytes(bytes) => bytes.to_vec(),
            };
            Some((font.key, bytes))
        })
        .collect()
}

/// Whether the window opens under Wayland, which winit prefers wherever a Wayland display is set
/// and where it takes no dropped files yet (rust-windowing/winit#1881).
fn on_wayland() -> bool {
    cfg!(target_os = "linux")
        && std::env::var_os("WAYLAND_DISPLAY").is_some_and(|display| !display.is_empty())
}

/// File dialog restricted to charter's JSON song files.
fn song_dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("charter song", &["json"])
}

fn main() -> eframe::Result {
    report::install(eframe::storage_dir(APP));
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]),
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        APP,
        options,
        Box::new(|creation| {
            let settings = creation
                .storage
                .map_or_else(Settings::default, kept_settings);
            let mut session = charter_session::Session::new(PLUGINS).with_settings(settings);
            let window = Window::new()
                .with_ffmpeg_help(ffmpeg::native_help())
                .with_tracker_help(
                    finder::native_help(charter_session::Tracker::BeatThis),
                    finder::native_help(charter_session::Tracker::Mapperatorinator),
                );
            let data_folder = eframe::storage_dir(APP);
            let window = window.with_fallback_fonts(cjk_fonts());
            session = session.with_data_folder(data_folder.clone());
            if on_wayland() {
                session = session.without_file_drops();
            }
            let mut host = Host {
                session,
                window,
                service: Service {
                    recovery: Recovery::new(data_folder),
                    player: player::Player::default(),
                    audio: AudioPreparation::default(),
                    clipboard: ClipboardActivity::new(creation.winit_window().cloned()),
                    finder: finder::Finder::new(eframe::storage_dir(APP)),
                    ffmpeg: Ffmpeg::new(eframe::storage_dir(APP)),
                    disk: disk::Real,
                    export: ExportActivity::default(),
                },
            };
            let mut answers = Vec::new();
            if let Some(path) = song_argument(std::env::args_os()) {
                host.service.read(&path, &mut answers);
            }
            host.service.recover(PLUGINS, &mut answers);
            host.dispatch_answers(answers);
            Ok(Box::new(host))
        }),
    )
}

/// The song the command line names, made absolute, so the recent list and the autosave keep
/// the file it named whatever folder charter is started in next.
fn song_argument(mut args: impl Iterator<Item = std::ffi::OsString>) -> Option<PathBuf> {
    let path = PathBuf::from(args.nth(1)?);
    Some(std::path::absolute(&path).unwrap_or(path))
}

/// The settings `storage` keeps: the changes from the defaults, or the whole copy an older version
/// kept, whose note ticks were on as the sound they made and off as `off`.
fn kept_settings(storage: &dyn eframe::Storage) -> Settings {
    #[derive(Default, serde::Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum OldSound {
        #[default]
        Off,
        Click,
        Beep,
        Hit,
        Clap,
        SoftClap,
        Finish,
    }
    #[derive(serde::Deserialize)]
    struct OldTicks {
        #[serde(default)]
        tick_sound: OldSound,
    }
    if let Some(kept) = storage.get_string(SETTINGS) {
        return Settings::from_kept(&kept);
    }
    let mut settings: Settings = eframe::get_value(storage, OLD_SETTINGS).unwrap_or_default();
    let old: Option<OldTicks> = eframe::get_value(storage, OLD_SETTINGS);
    settings.note_ticks = old.is_some_and(|old| !matches!(old.tick_sound, OldSound::Off));
    settings
}

/// `secs`, seconds since 1970, as a date and time in UTC that sorts as it reads:
/// `2026-09-29 05.40.12 UTC`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "calendar arithmetic is bounded by u64 seconds divided into days"
)]
fn stamp(secs: u64) -> String {
    let days = i64::try_from(secs.div_euclid(86_400)).unwrap_or(i64::MAX);
    let seconds = secs.rem_euclid(86_400);
    // Days to a civil date, after Howard Hinnant's `civil_from_days`.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era.div_euclid(1460) + day_of_era.div_euclid(36_524)
        - day_of_era.div_euclid(146_096))
    .div_euclid(365);
    let day_of_year =
        day_of_era - (365 * year_of_era + year_of_era.div_euclid(4) - year_of_era.div_euclid(100));
    let shifted_month = (5 * day_of_year + 2).div_euclid(153);
    let day = day_of_year - (153 * shifted_month + 2).div_euclid(5) + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}.{:02}.{:02} UTC",
        seconds.div_euclid(3600),
        seconds.div_euclid(60).rem_euclid(60),
        seconds.rem_euclid(60)
    )
}

/// Whether `file` is a snapshot of the song `name`: its name, a date and time, `.json`.
fn is_copy_of(file: &str, name: &str) -> bool {
    file.strip_prefix(name)
        .and_then(|rest| rest.strip_prefix(' '))
        .and_then(|rest| rest.strip_suffix(" UTC.json"))
        .is_some_and(|date| {
            date.len() == 19
                && date
                    .bytes()
                    .all(|b| b.is_ascii_digit() || b" -.".contains(&b))
        })
}

/// The picture `bytes` encode, with a preview of it no larger than a song panel needs, unless
/// they are not a PNG or a JPEG.
fn picture(bytes: Vec<u8>) -> Option<Picture> {
    let preview = image::load_from_memory(&bytes)
        .ok()?
        .thumbnail(512, 512)
        .to_rgba8();
    let size =
        [preview.width(), preview.height()].map(|side| usize::try_from(side).unwrap_or(usize::MAX));
    Some((
        bytes,
        charter_session::Preview {
            size,
            rgba: preview.into_raw(),
        },
    ))
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;
    use std::sync::{Arc, Mutex, mpsc};

    use charter_document::{Extensions, Metadata};
    use charter_document::{FileName, ResourcePath};
    use charter_plugin::{NewChart, NewSong, SongResource};

    use super::*;
    use crate::disk::Disk;
    use crate::disk::memory::Memory;

    /// A song in `sm`, which needs no plugin to open read-only, naming `a.ogg`.
    const SONG: &[u8] = br#"{ "format_version": 0, "ruleset": { "id": "sm", "version": "0" },
        "metadata": { "title": "t", "artist": "a", "audio": "a.ogg" },
        "timing": { "offset_seconds": 0.0, "events": [ { "tick": 0, "kind": { "bpm": 120.0 } } ] },
        "charts": [ { "name": "Easy", "lanes": 4 } ] }"#;

    use crate::test_support::{files, host};

    #[derive(Debug, Clone)]
    struct WorkerDisk {
        files: Arc<Mutex<Memory>>,
        started: mpsc::Sender<std::thread::ThreadId>,
        release: Arc<Mutex<mpsc::Receiver<()>>>,
        finished: mpsc::Sender<()>,
    }

    impl Drop for WorkerDisk {
        fn drop(&mut self) {
            self.finished.send(()).unwrap_or(());
        }
    }

    #[expect(
        clippy::unwrap_in_result,
        reason = "a poisoned test lock or a dropped test gate should fail the worker test immediately"
    )]
    impl Disk for WorkerDisk {
        fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
            self.files.lock().unwrap().read(path)
        }
        fn write(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
            self.started.send(std::thread::current().id()).unwrap();
            self.release.lock().unwrap().recv().unwrap();
            self.files.lock().unwrap().write(path, bytes)
        }
        fn sync_file(&self, path: &Path) -> std::io::Result<()> {
            self.files.lock().unwrap().sync_file(path)
        }
        fn sync_parent(&self, path: &Path) -> std::io::Result<()> {
            self.files.lock().unwrap().sync_parent(path)
        }
        fn export_worker(&self) -> Option<Box<dyn Disk + Send>> {
            Some(Box::new(self.clone()))
        }
        fn rename(&self, transfer: disk::Transfer<'_>) -> std::io::Result<()> {
            self.files.lock().unwrap().rename(transfer)
        }
        fn remove(&self, path: &Path) -> std::io::Result<()> {
            self.files.lock().unwrap().remove(path)
        }
        fn copy(&self, transfer: disk::Transfer<'_>) -> std::io::Result<()> {
            self.files.lock().unwrap().copy(transfer)
        }
        fn make_folder(&self, path: &Path) -> std::io::Result<()> {
            self.files.lock().unwrap().make_folder(path)
        }
        fn exists(&self, path: &Path) -> bool {
            self.files.lock().unwrap().exists(path)
        }
        fn list(&self, folder: &Path) -> std::io::Result<Vec<PathBuf>> {
            self.files.lock().unwrap().list(folder)
        }
        fn convert_m4a(
            &self,
            ffmpeg: Option<&Path>,
            transfer: disk::Transfer<'_>,
            conversion: disk::M4aConversion,
        ) -> std::io::Result<()> {
            self.files
                .lock()
                .unwrap()
                .convert_m4a(ffmpeg, transfer, conversion)
        }
    }

    #[test]
    fn a_song_named_on_the_command_line_opens_by_its_absolute_path() {
        let args = ["charter", "songs/demo.json"].map(std::ffi::OsString::from);
        let path = song_argument(args.into_iter()).unwrap();
        assert!(path.is_absolute(), "{path:?}");
        assert!(path.ends_with("songs/demo.json"), "{path:?}");
        assert_eq!(song_argument(std::iter::once("charter".into())), None);
    }

    #[test]
    fn audio_is_copied_beside_the_song_but_different_existing_audio_is_reported() {
        let mut host = host(Memory::with(&[
            ("/m/a.ogg", b"audio"),
            ("/s/b.ogg", b"mine"),
        ]));
        host.answer(Request::CopyAudio {
            from: PathBuf::from("/m/a.ogg"),
            to: PathBuf::from("/s/a.ogg"),
        });
        assert!(files(&host, "/s/a.ogg"));
        host.answer(Request::CopyAudio {
            from: PathBuf::from("/m/a.ogg"),
            to: PathBuf::from("/s/b.ogg"),
        });
        assert_eq!(host.disk.read(Path::new("/s/b.ogg")).unwrap(), b"mine");
        assert!(host.answers.iter().any(|answer| matches!(answer, Answer::AudioNotCopied { why } if why.contains("already holds different audio"))));
    }

    #[test]
    fn audio_that_cannot_be_copied_says_why() {
        let mut host = host(Memory::default());
        host.answer(Request::CopyAudio {
            from: PathBuf::from("/m/gone.ogg"),
            to: PathBuf::from("/s/gone.ogg"),
        });
        assert!(host.answers.iter().any(|answer| matches!(answer, Answer::AudioNotCopied { why } if why.contains("gone.ogg is not there"))));
    }

    #[test]
    fn saving_as_a_name_makes_a_project_folder_holding_the_song_and_its_audio() {
        let mut host = host(Memory::with(&[("/m/a.ogg", b"audio")]));
        host.open("/m/t.json", SONG);
        host.save_as(Path::new("/s/My Song.json"), b"{}");
        assert!(files(&host, "/s/My Song/My Song.json"));
        assert!(!files(&host, "/s/My Song.json"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::To(path))] if path == Path::new("/s/My Song/My Song.json"))
        );
        assert!(files(&host, "/s/My Song/a.ogg"));
    }

    #[test]
    fn saving_a_song_handles_its_audio_copy_before_returning_to_the_ui() {
        let mut host = host(Memory::with(&[("/m/a.ogg", b"audio")]));
        host.open("/m/t.json", SONG);
        host.handle_requests(vec![Request::Write {
            path: PathBuf::from("/s/Song/Song.json"),
            bytes: SONG.to_vec(),
        }]);
        assert!(files(&host, "/s/Song/Song.json"));
        assert!(files(&host, "/s/Song/a.ogg"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::To(path))] if path == Path::new("/s/Song/Song.json"))
        );
    }

    #[test]
    fn a_name_without_an_extension_names_the_folder_and_the_file() {
        let mut host = host(Memory::default());
        host.save_as(Path::new("/s/Song"), b"{}");
        assert!(files(&host, "/s/Song/Song.json"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::To(path))] if path == Path::new("/s/Song/Song.json"))
        );
    }

    #[test]
    fn saving_as_the_song_in_its_own_project_folder_writes_it_there() {
        let mut host = host(Memory::with(&[("/s/Song/Song.json", b"old")]));
        host.save_as(Path::new("/s/Song/Song.json"), b"new");
        assert_eq!(
            host.disk.read(Path::new("/s/Song/Song.json")).unwrap(),
            b"new"
        );
        assert!(!files(&host, "/s/Song/Song/Song.json"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::To(path))] if path == Path::new("/s/Song/Song.json"))
        );
    }

    #[test]
    fn a_project_folder_already_holding_a_song_is_left_alone() {
        let mut host = host(Memory::with(&[("/s/Song/Song.json", b"theirs")]));
        host.save_as(Path::new("/s/Song.json"), b"mine");
        assert_eq!(
            host.disk.read(Path::new("/s/Song/Song.json")).unwrap(),
            b"theirs"
        );
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::Failed(why))] if why.contains("already holds a song"))
        );
    }

    #[test]
    fn saving_as_does_not_commit_a_song_over_different_project_audio() {
        let mut host = host(Memory::with(&[
            ("/m/a.ogg", b"mine"),
            ("/s/Song/a.ogg", b"theirs"),
        ]));
        host.open("/m/t.json", SONG);
        host.save_as(Path::new("/s/Song.json"), SONG);
        assert!(!files(&host, "/s/Song/Song.json"));
        assert_eq!(
            host.session.opened().unwrap().editing.path.as_deref(),
            Some(Path::new("/m/t.json"))
        );
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::Failed(why))] if why.contains("different audio"))
        );
    }

    #[test]
    fn saving_as_does_not_commit_a_song_when_audio_copy_fails_midway() {
        let mut host = host(Memory {
            partial_copy_fail: true,
            ..Memory::with(&[("/m/a.ogg", b"the whole recording")])
        });
        host.open("/m/t.json", SONG);
        host.save_as(Path::new("/s/Song.json"), SONG);
        assert!(!files(&host, "/s/Song/Song.json"));
        assert!(!files(&host, "/s/Song/a.ogg"));
        assert!(!files(&host, "/s/Song/a.ogg.partial"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::Failed(why))] if why.contains("the disk is full"))
        );
    }

    #[test]
    fn a_timing_file_is_read_into_the_window_and_one_missing_says_why() {
        let mut host = host(Memory::with(&[(
            "/m/map.osu",
            b"[TimingPoints]\n0,500,4,1,0,100,1,0",
        )]));
        host.read_timing(Path::new("/m/map.osu"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::TimingFileRead { text }] if text == "[TimingPoints]\n0,500,4,1,0,100,1,0")
        );
        host.answers.clear();
        host.read_timing(Path::new("/m/gone.osu"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::TimingFileFailed { why }] if why.contains("gone.osu"))
        );
    }

    #[test]
    fn a_write_that_fails_says_why() {
        let mut host = host(Memory {
            unwritable: vec![PathBuf::from("/s/song.json.partial")],
            ..Memory::default()
        });
        host.answer(Request::Write {
            path: PathBuf::from("/s/song.json"),
            bytes: b"{}".to_vec(),
        });
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::Failed(why))] if why.contains("the disk is full"))
        );
    }

    /// A PNG of `width` by `height` red pixels.
    fn png(width: u32, height: u32) -> Vec<u8> {
        let image = image::RgbaImage::from_pixel(width, height, image::Rgba([255, 0, 0, 255]));
        let mut bytes = std::io::Cursor::new(Vec::new());
        image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn a_picture_previews_no_larger_than_512_and_anything_else_is_none() {
        let (bytes, preview) = picture(png(1024, 256)).unwrap();
        assert_eq!(bytes, png(1024, 256));
        assert_eq!(preview.size, [512, 128]);
        assert!(picture(b"not a picture".to_vec()).is_none());
    }

    /// An empty StepMania song the plugin accepts, as its file holds it.
    fn sm_song() -> Vec<u8> {
        sm_song_with(None)
    }

    /// An empty StepMania song naming `artwork` beside it.
    fn sm_song_with(artwork: Option<&str>) -> Vec<u8> {
        let metadata = Metadata {
            title: "t".to_owned(),
            artist: "a".to_owned(),
            audio: ResourcePath::new("a.ogg").unwrap(),
            preview: None,
            artwork: artwork.map(|name| ResourcePath::new(name).unwrap()),
            genre: None,
            ext: Extensions::new(),
        };
        charter_stepmania::Plugin
            .new_song(&NewSong {
                metadata,
                layout: 0,
                charts: vec![NewChart::named("Easy")],
            })
            .unwrap()
            .to_json()
            .unwrap()
    }

    #[test]
    fn saving_writes_chosen_artwork_beside_the_song() {
        let mut host = host(Memory::with(&[("/m/a.ogg", b"audio")]));
        host.session = charter_session::Session::new(PLUGINS);
        let song = sm_song();
        host.open("/m/t.json", &song);
        host.use_artwork("art.png", png(2, 2));
        assert_eq!(host.session.message(), None);
        host.handle_requests(vec![Request::Write {
            path: PathBuf::from("/s/Song/Song.json"),
            bytes: SONG.to_vec(),
        }]);
        assert_eq!(
            host.disk.read(Path::new("/s/Song/art.png")).unwrap(),
            png(2, 2)
        );
        assert!(files(&host, "/s/Song/Song.json"));
    }

    #[test]
    fn a_picture_chosen_as_artwork_is_taken_by_its_own_name() {
        let mut host = host(Memory::with(&[("/p/art.png", &png(2, 2))]));
        host.session = charter_session::Session::new(PLUGINS);
        host.session.answer(Answer::Opened {
            path: PathBuf::from("/s/Song/Song.json"),
            bytes: sm_song(),
        });
        host.choose_artwork(Path::new("/p/art.png"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::UsedArtwork { file, picture: Some((bytes, preview)) }] if file == Path::new("/p/art.png") && bytes == &png(2, 2) && preview.size == [512, 512])
        );
        for answer in std::mem::take(&mut host.answers) {
            host.session.answer(answer);
        }
        assert_eq!(
            host.session
                .artwork_write_for(Path::new("/s/Song/Song.json")),
            Some((PathBuf::from("/s/Song/art.png"), png(2, 2)))
        );
    }

    #[test]
    fn an_audio_file_chosen_as_artwork_is_read_for_its_cover() {
        let mut host = host(Memory::with(&[("/m/track.flac", b"not tagged")]));
        host.session = charter_session::Session::new(PLUGINS);
        host.open("/s/Song/Song.json", &sm_song());
        host.choose_artwork(Path::new("/m/track.flac"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::ArtworkRipped { file, cover: None }] if file == Path::new("/m/track.flac"))
        );
    }

    #[test]
    fn m4a_audio_chosen_as_artwork_is_read_for_its_cover() {
        let mut host = host(Memory::with(&[("/m/track.m4a", b"not tagged")]));
        host.session = charter_session::Session::new(PLUGINS);
        host.open("/s/Song/Song.json", &sm_song());
        host.choose_artwork(Path::new("/m/track.m4a"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::ArtworkRipped { file, cover: None }] if file == Path::new("/m/track.m4a"))
        );
    }

    #[test]
    fn saving_writes_the_cover_new_audio_holds_into_the_song_folder() {
        let mut host = host(Memory::with(&[("/m/track.flac", b"audio")]));
        host.session = charter_session::Session::new(PLUGINS);
        let song = sm_song();
        host.open("/s/Song/Song.json", &song);
        host.use_audio(Path::new("/m/track.flac"));
        host.use_artwork("cover.png", png(2, 2));
        host.handle_requests(vec![Request::Write {
            path: PathBuf::from("/s/Song/Song.json"),
            bytes: song,
        }]);
        assert_eq!(host.session.message(), None);
        assert_eq!(
            host.disk.read(Path::new("/s/Song/cover.png")).unwrap(),
            png(2, 2)
        );
        assert!(files(&host, "/s/Song/track.flac"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::To(path))] if path == Path::new("/s/Song/Song.json"))
        );
    }

    #[test]
    fn saving_leaves_another_picture_of_the_artwork_s_name_alone() {
        let mut host = host(Memory::with(&[
            ("/m/track.flac", b"audio"),
            ("/s/Song/cover.png", b"theirs"),
        ]));
        host.session = charter_session::Session::new(PLUGINS);
        let song = sm_song();
        host.open("/s/Song/Song.json", &song);
        host.use_audio(Path::new("/m/track.flac"));
        host.use_artwork("cover.png", png(2, 2));
        host.handle_requests(vec![Request::Write {
            path: PathBuf::from("/s/Song/Song.json"),
            bytes: song,
        }]);
        assert_eq!(
            host.disk.read(Path::new("/s/Song/cover.png")).unwrap(),
            b"theirs"
        );
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::Failed(why))] if why.contains("another picture named cover.png"))
        );
    }

    /// eframe's storage, in memory.
    #[derive(Default)]
    struct Kept(std::collections::HashMap<String, String>);

    impl eframe::Storage for Kept {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }

        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }

        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }

        fn flush(&mut self) {}
    }

    #[test]
    fn settings_an_older_version_kept_whole_keep_their_note_ticks_on_or_off() {
        #[derive(Clone, Copy, Debug, serde::Serialize)]
        #[serde(rename_all = "snake_case")]
        enum Sound {
            Beep,
            Off,
        }
        #[derive(serde::Serialize)]
        struct Old {
            tick_sound: Sound,
            metronome: bool,
        }
        for (sound, on) in [(Sound::Beep, true), (Sound::Off, false)] {
            let mut storage = Kept::default();
            let old = Old {
                tick_sound: sound,
                metronome: true,
            };
            eframe::set_value(&mut storage, OLD_SETTINGS, &old);
            let settings = kept_settings(&storage);
            assert_eq!(settings.note_ticks, on, "{sound:?}");
            assert!(settings.metronome);
        }
        let mut storage = Kept::default();
        eframe::Storage::set_string(&mut storage, SETTINGS, r#"{ "zoom": 150.0 }"#.to_owned());
        assert!((kept_settings(&storage).zoom.percent() - 150.0).abs() < f32::EPSILON);
    }

    #[test]
    fn settings_an_older_version_kept_whole_bound_numeric_choices() {
        #[derive(serde::Serialize)]
        struct Old {
            zoom: f32,
            rate_b: f64,
            snapshots_kept: u32,
        }
        let mut storage = Kept::default();
        eframe::set_value(
            &mut storage,
            OLD_SETTINGS,
            &Old {
                zoom: 1_000_000_000.0,
                rate_b: -5.0,
                snapshots_kept: 0,
            },
        );
        let settings = kept_settings(&storage);
        let zoom: f32 = settings.zoom.into();
        let rate: f64 = settings.rate_b.into();
        let kept: u32 = settings.snapshots_kept.into();
        assert_eq!(zoom, 1250.0);
        assert_eq!(rate, 0.1);
        assert_eq!(kept, 1);
    }

    #[test]
    fn a_save_that_fails_puts_the_artwork_file_back_as_it_was() {
        let mut host = host(Memory {
            unwritable: vec![PathBuf::from("/s/Song/Song.json.partial")],
            ..Memory::with(&[("/s/Song/art.png", b"the old picture")])
        });
        host.session = charter_session::Session::new(PLUGINS);
        let song = sm_song_with(Some("art.png"));
        host.open("/s/Song/Song.json", &song);
        host.use_artwork("art.png", png(2, 2));
        host.write(PathBuf::from("/s/Song/Song.json"), &song);
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::Failed(why))] if why.contains("disk is full"))
        );
        assert_eq!(
            host.disk.read(Path::new("/s/Song/art.png")).unwrap(),
            b"the old picture"
        );
        host.use_artwork("new.png", png(2, 2));
        host.write(PathBuf::from("/s/Song/Song.json"), &song);
        assert!(!files(&host, "/s/Song/new.png"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::Failed(first)), Answer::Saved(Saved::Failed(second))] if first.contains("disk is full") && second.contains("disk is full"))
        );
    }

    #[test]
    fn a_stamp_reads_as_the_date_and_time_in_utc() {
        assert_eq!(stamp(0), "1970-01-01 00.00.00 UTC");
        assert_eq!(stamp(951_782_400), "2000-02-29 00.00.00 UTC");
        assert_eq!(stamp(1_790_142_012), "2026-09-23 05.40.12 UTC");
        assert!(is_copy_of("Song 2026-09-23 05.40.12 UTC.json", "Song"));
        assert!(!is_copy_of("Song B 2026-09-23 05.40.12 UTC.json", "Song"));
        assert!(!is_copy_of("Song.json", "Song"));
    }

    #[test]
    fn the_host_reads_a_recent_song_for_the_songs_page_or_says_why_it_cannot() {
        let mut host = host(Memory::with(&[("/s/song.json", SONG)]));
        host.answer(Request::LookAtSong {
            path: PathBuf::from("/s/song.json"),
        });
        host.answer(Request::LookAtSong {
            path: PathBuf::from("/usb/gone.json"),
        });
        assert!(matches!(
            host.answers.as_slice(),
            [
                Answer::Looked { path, bytes: Ok(bytes) },
                Answer::Looked { bytes: Err(_), .. },
            ] if path == Path::new("/s/song.json") && bytes == SONG
        ));
    }

    #[test]
    fn a_recent_song_opens_through_the_host_and_one_gone_leaves_the_list() {
        let mut host = host(Memory::with(&[("/s/song.json", SONG)]));
        host.answer(Request::OpenPath {
            path: PathBuf::from("/s/song.json"),
        });
        assert!(
            matches!(host.answers.as_slice(), [Answer::Opened { path, bytes }] if path == Path::new("/s/song.json") && bytes == SONG)
        );
        for answer in std::mem::take(&mut host.answers) {
            host.session.answer(answer);
        }
        assert_eq!(
            host.session.opened().unwrap().editing.path.as_deref(),
            Some(Path::new("/s/song.json"))
        );
        assert_eq!(
            host.session.settings().recent,
            [PathBuf::from("/s/song.json")]
        );
        host.answer(Request::OpenPath {
            path: PathBuf::from("/s/gone.json"),
        });
        assert!(
            matches!(host.answers.as_slice(), [Answer::Refused { path, not_found: true, .. }] if path == Path::new("/s/gone.json"))
        );
        for answer in std::mem::take(&mut host.answers) {
            host.session.answer(answer);
        }
        assert!(host.session.message().unwrap().contains("did not open"));
        assert_eq!(
            host.session.settings().recent,
            [PathBuf::from("/s/song.json")]
        );
    }

    #[test]
    fn only_a_missing_song_is_removed_from_recent_after_a_failed_open() {
        let retry = PathBuf::from("/s/retry.json");
        let broken = PathBuf::from("/s/broken.json");
        let gone = PathBuf::from("/s/gone.json");
        let recent = vec![retry.clone(), broken.clone(), gone.clone()];
        let mut host = host(Memory {
            unreadable: vec![retry.clone()],
            ..Memory::with(&[("/s/retry.json", SONG), ("/s/broken.json", b"{ broken")])
        });
        host.session = charter_session::Session::new(PLUGINS).with_settings(Settings {
            recent: recent.clone(),
            ..Settings::default()
        });
        host.read(&retry);
        assert!(matches!(
            host.answers.as_slice(),
            [Answer::Refused {
                not_found: false,
                ..
            }]
        ));
        for answer in std::mem::take(&mut host.answers) {
            host.session.answer(answer);
        }
        assert!(host.session.message().unwrap().contains("access denied"));
        assert_eq!(host.session.settings().recent, recent);
        host.read(&broken);
        assert!(
            matches!(host.answers.as_slice(), [Answer::Opened { bytes, .. }] if bytes == b"{ broken")
        );
        for answer in std::mem::take(&mut host.answers) {
            host.session.answer(answer);
        }
        assert!(host.session.message().unwrap().contains("did not open"));
        assert_eq!(host.session.settings().recent, recent);
        host.read(&gone);
        assert!(matches!(
            host.answers.as_slice(),
            [Answer::Refused {
                not_found: true,
                ..
            }]
        ));
        for answer in std::mem::take(&mut host.answers) {
            host.session.answer(answer);
        }
        assert!(host.session.message().unwrap().contains("did not open"));
        assert_eq!(host.session.settings().recent, [retry, broken]);
    }

    #[test]
    fn tags_of_audio_that_cannot_be_read_leave_the_song_alone() {
        let mut host = host(Memory::with(&[("/s/song.json", SONG)]));
        host.open("/s/song.json", SONG);
        host.answer(Request::ReadTags {
            file: PathBuf::from("/s/gone.ogg"),
        });
        assert_eq!(host.session.message(), None);
        assert!(host.answers.is_empty());
        assert_eq!(
            host.session.opened().unwrap().editing.path.as_deref(),
            Some(Path::new("/s/song.json"))
        );
    }

    #[test]
    #[expect(
        clippy::little_endian_bytes,
        reason = "Vorbis comments encode lengths in little-endian order"
    )]
    #[expect(
        clippy::big_endian_bytes,
        reason = "FLAC metadata and frame fields encode lengths and values in big-endian order"
    )]
    fn tagged_audio_offers_its_embedded_cover_beside_the_song() {
        let comment = b"TITLE=Track";
        let mut vorbis = Vec::new();
        vorbis.extend_from_slice(&0_u32.to_le_bytes());
        vorbis.extend_from_slice(&1_u32.to_le_bytes());
        vorbis.extend_from_slice(&u32::try_from(comment.len()).unwrap().to_le_bytes());
        vorbis.extend_from_slice(comment);
        let mut audio = b"fLaC".to_vec();
        audio.extend_from_slice(&[0, 0, 0, 34]);
        let mut info = [0; 34];
        info[..2].copy_from_slice(&4096_u16.to_be_bytes());
        info[2..4].copy_from_slice(&4096_u16.to_be_bytes());
        info[10..18].copy_from_slice(&((8000_u64 << 44) | (15_u64 << 36)).to_be_bytes());
        audio.extend_from_slice(&info);
        audio.extend_from_slice(&[4, 0, 0, u8::try_from(vorbis.len()).unwrap()]);
        audio.extend(vorbis);
        let cover = png(2, 3);
        let mut picture_block = 3_u32.to_be_bytes().to_vec();
        picture_block.extend_from_slice(&9_u32.to_be_bytes());
        picture_block.extend_from_slice(b"image/png");
        picture_block.extend_from_slice(&0_u32.to_be_bytes());
        picture_block.extend_from_slice(&[0; 16]);
        picture_block.extend_from_slice(&u32::try_from(cover.len()).unwrap().to_be_bytes());
        picture_block.extend_from_slice(&cover);
        let length = u32::try_from(picture_block.len()).unwrap().to_be_bytes();
        audio.extend_from_slice(&[0x86, length[1], length[2], length[3]]);
        audio.extend(picture_block);
        let mut frame = vec![0xFF, 0xF8, 0x60, 0x08, 0x00, 15];
        let crc8 = frame.iter().fold(0_u8, |crc, byte| {
            (0..8).fold(crc ^ byte, |crc, _| {
                if crc & 0x80 == 0 {
                    crc << 1
                } else {
                    (crc << 1) ^ 0x07
                }
            })
        });
        frame.push(crc8);
        frame.extend_from_slice(&[0, 0, 0]);
        let crc16 = frame.iter().fold(0_u16, |crc, byte| {
            (0..8).fold(crc ^ (u16::from(*byte) << 8), |crc, _| {
                if crc & 0x8000 == 0 {
                    crc << 1
                } else {
                    (crc << 1) ^ 0x8005
                }
            })
        });
        frame.extend_from_slice(&crc16.to_be_bytes());
        audio.extend(frame);
        assert_eq!(
            charter_audio::tags(audio.clone(), Some("flac"))
                .artwork
                .map(|artwork| artwork.bytes),
            Some(cover.clone())
        );
        let mut host = host(Memory::with(&[("/m/track.flac", &audio)]));
        host.session = charter_session::Session::new(PLUGINS);
        host.open("/s/Song/Song.json", &sm_song());

        host.answer(Request::ReadTags {
            file: PathBuf::from("/m/track.flac"),
        });

        assert!(host.answers.iter().any(|answer| matches!(answer, Answer::TagsRead { file, title, .. } if file == Path::new("/m/track.flac") && title.as_deref() == Some("Track"))));
        assert!(host.answers.iter().any(|answer| matches!(answer, Answer::ArtworkEmbedded { file, extension, picture: (bytes, preview) } if file == Path::new("/m/track.flac") && extension == "png" && bytes == &cover && preview.size[0] < preview.size[1] && preview.size[1] == 512)));
    }

    #[test]
    fn a_song_read_from_the_disk_opens_and_one_missing_says_why() {
        let mut host = host(Memory::with(&[("/s/song.json", SONG)]));
        host.read(Path::new("/s/song.json"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::Opened { path, bytes }] if path == Path::new("/s/song.json") && bytes == SONG)
        );
        for answer in std::mem::take(&mut host.answers) {
            host.session.answer(answer);
        }
        assert_eq!(
            host.session.opened().unwrap().editing.path.as_deref(),
            Some(Path::new("/s/song.json"))
        );
        host.read(Path::new("/s/other.json"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::Refused { path, not_found: true, .. }] if path == Path::new("/s/other.json"))
        );
        for answer in std::mem::take(&mut host.answers) {
            host.session.answer(answer);
        }
        assert!(host.session.message().unwrap().contains("did not open"));
    }

    #[test]
    fn an_unreadable_song_does_not_replace_the_open_song() {
        let mut host = host(Memory {
            unreadable: vec![PathBuf::from("/s/other.json")],
            ..Memory::with(&[("/s/song.json", SONG), ("/s/other.json", SONG)])
        });
        host.open("/s/song.json", SONG);
        host.read(Path::new("/s/other.json"));
        assert_eq!(
            host.session.opened().unwrap().editing.path.as_deref(),
            Some(Path::new("/s/song.json"))
        );
        assert!(
            matches!(host.answers.as_slice(), [Answer::Refused { path, why, not_found: false }] if path == Path::new("/s/other.json") && why.contains("access denied"))
        );
        host.session.answer(host.answers.pop().unwrap());
        assert_eq!(
            host.session.opened().unwrap().editing.path.as_deref(),
            Some(Path::new("/s/song.json"))
        );
        assert!(host.session.message().unwrap().contains("access denied"));
    }

    #[test]
    fn saving_as_a_name_that_cannot_name_a_song_leaves_no_project_file() {
        let mut host = host(Memory::default());
        host.save_as(Path::new("/s/.json"), b"mine");
        assert!(!files(&host, "/s/.json"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::Failed(why))] if why.contains("cannot name a song"))
        );
    }

    #[test]
    fn saving_as_when_the_project_folder_cannot_be_made_preserves_the_song() {
        let mut host = host(Memory {
            uncreatable: vec![PathBuf::from("/s/Song")],
            ..Memory::default()
        });
        host.save_as(Path::new("/s/Song.json"), b"new");
        assert!(!files(&host, "/s/Song/Song.json"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::Failed(why))] if why.contains("folder cannot be created"))
        );
    }

    #[test]
    fn saving_as_a_project_with_a_stuck_move_keeps_the_old_song() {
        let mut host = host(Memory {
            stuck: true,
            ..Memory::with(&[("/s/Song/Song.json", b"old")])
        });
        host.save_as(Path::new("/s/Song/Song.json"), b"new");
        assert_eq!(
            host.disk.read(Path::new("/s/Song/Song.json")).unwrap(),
            b"old"
        );
        assert!(!files(&host, "/s/Song/Song.json.partial"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::Failed(why))] if why.contains("move failed"))
        );
    }

    #[test]
    fn an_unreadable_existing_artwork_is_not_overwritten_by_a_new_picture() {
        let mut host = host(Memory {
            unreadable: vec![PathBuf::from("/s/Song/art.png")],
            ..Memory::with(&[("/s/Song/art.png", b"their picture")])
        });
        host.session = charter_session::Session::new(PLUGINS);
        host.open("/s/Song/Song.json", &sm_song());
        host.use_artwork("art.png", png(2, 2));
        host.write(PathBuf::from("/s/Song/Song.json"), &sm_song());
        assert!(!files(&host, "/s/Song/Song.json"));
        assert!(!files(&host, "/s/Song/art.png.partial"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::Failed(why))] if why.contains("access denied"))
        );
    }

    #[test]
    fn a_save_cannot_replace_unreadable_artwork_it_could_not_back_up() {
        let mut host = host(Memory {
            unreadable: vec![PathBuf::from("/s/Song/art.png")],
            unwritable: vec![PathBuf::from("/s/Song/Song.json.partial")],
            ..Memory::with(&[
                ("/s/Song/Song.json", b"old song"),
                ("/s/Song/art.png", b"old picture"),
            ])
        });
        host.session = charter_session::Session::new(PLUGINS);
        let song = sm_song_with(Some("art.png"));
        host.open("/s/Song/Song.json", &song);
        host.use_artwork("art.png", png(2, 2));
        host.write(PathBuf::from("/s/Song/Song.json"), &song);
        assert_eq!(
            host.disk.read(Path::new("/s/Song/Song.json")).unwrap(),
            b"old song"
        );
        assert!(files(&host, "/s/Song/art.png"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::Failed(why))] if why.contains("access denied"))
        );
    }

    #[test]
    fn an_unwritable_artwork_prevents_the_song_from_being_saved() {
        let mut host = host(Memory {
            unwritable: vec![PathBuf::from("/s/Song/art.png.partial")],
            ..Memory::default()
        });
        host.session = charter_session::Session::new(PLUGINS);
        host.open("/s/Song/Song.json", &sm_song());
        host.use_artwork("art.png", png(2, 2));
        host.write(PathBuf::from("/s/Song/Song.json"), &sm_song());
        assert!(!files(&host, "/s/Song/Song.json"));
        assert!(!files(&host, "/s/Song/art.png"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::Failed(why))] if why.contains("disk is full"))
        );
    }

    #[test]
    fn a_failed_song_write_removes_new_artwork_and_preserves_the_old_song() {
        let mut host = host(Memory {
            unwritable: vec![PathBuf::from("/s/Song/Song.json.partial")],
            ..Memory::with(&[("/s/Song/Song.json", b"old song")])
        });
        host.session = charter_session::Session::new(PLUGINS);
        host.open("/s/Song/Song.json", &sm_song());
        host.use_artwork("art.png", png(2, 2));
        host.write(PathBuf::from("/s/Song/Song.json"), &sm_song());
        assert_eq!(
            host.disk.read(Path::new("/s/Song/Song.json")).unwrap(),
            b"old song"
        );
        assert!(!files(&host, "/s/Song/art.png"));
        assert!(!files(&host, "/s/Song/Song.json.partial"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::Failed(why))] if why.contains("disk is full"))
        );
    }

    #[test]
    fn a_published_song_with_unsynced_directory_keeps_its_new_artwork() {
        let song = sm_song_with(Some("art.png"));
        let image = png(2, 2);
        let mut host = host(Memory {
            unsyncable_parent: vec![PathBuf::from("/s/Song/Song.json")],
            ..Memory::with(&[
                ("/s/Song/Song.json", b"old song"),
                ("/s/Song/art.png", b"old picture"),
            ])
        });
        host.session = charter_session::Session::new(PLUGINS);
        host.open("/s/Song/Song.json", &song);
        host.use_artwork("art.png", image.clone());
        host.write(PathBuf::from("/s/Song/Song.json"), &song);
        assert_eq!(host.disk.get("/s/Song/Song.json"), Some(song));
        assert_eq!(host.disk.get("/s/Song/art.png"), Some(image));
        assert!(
            matches!(host.answers.as_slice(), [Answer::Saved(Saved::Failed(why))]
                if why.contains("published") && why.contains("directory"))
        );
    }

    #[test]
    fn an_unreadable_timing_file_reports_the_failure_without_importing_it() {
        let mut host = host(Memory {
            unreadable: vec![PathBuf::from("/m/map.osu")],
            ..Memory::with(&[("/m/map.osu", b"[TimingPoints]\n0,500,4,1,0,100,1,0")])
        });
        host.read_timing(Path::new("/m/map.osu"));
        assert!(
            matches!(host.answers.as_slice(), [Answer::TimingFileFailed { why }] if why.contains("map.osu") && why.contains("access denied"))
        );
    }

    /// A new Tap Tap Revenge song as its game's own track file.
    fn ttr2_track() -> Vec<u8> {
        let song = NewSong {
            metadata: Metadata {
                title: "sudo".to_owned(),
                artist: "Mr. Bill".to_owned(),
                audio: ResourcePath::new("audio.ogg").unwrap(),
                preview: None,
                artwork: None,
                genre: None,
                ext: Extensions::new(),
            },
            layout: 0,
            charts: vec![NewChart {
                name: "Extreme".to_owned(),
                level: Some(3),
            }],
        };
        let document = charter_ttr::Plugin.new_song(&song).unwrap();
        charter_ttr::Plugin
            .export_song(0, &document, None)
            .unwrap()
            .bytes
    }

    /// A plugin with one song format, read with an `info.plist` beside it, whose import fails
    /// naming the companions it was handed.
    #[derive(Debug)]
    struct Companions;

    #[expect(
        clippy::missing_trait_methods,
        reason = "a test plugin: the trait's defaults for everything but importing"
    )]
    impl RulesetPlugin for Companions {
        fn id(&self) -> &'static str {
            "companions"
        }

        fn check(
            &self,
            _: charter_document::DocumentView<'_>,
        ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
            Ok(())
        }

        fn song_formats(&self) -> Vec<charter_plugin::SongFormat> {
            vec![charter_plugin::SongFormat {
                name: "track".to_owned(),
                extensions: vec!["ttr2_track".to_owned()],
                companions: vec![
                    FileName::new("info.plist").unwrap(),
                    FileName::new("missing.plist").unwrap(),
                ],
            }]
        }

        fn import_song(
            &self,
            _: usize,
            bytes: &[u8],
            companions: &std::collections::BTreeMap<FileName, Vec<u8>>,
        ) -> Result<charter_plugin::ImportedSong, Box<dyn std::error::Error + Send + Sync>>
        {
            let found: Vec<String> = companions
                .iter()
                .map(|(name, beside)| format!("{name} {}", String::from_utf8_lossy(beside)))
                .collect();
            Err(format!("{} with {found:?}", String::from_utf8_lossy(bytes)).into())
        }
    }

    #[test]
    fn an_import_is_read_from_disk_with_the_companions_found_beside_it() {
        let path = "/t/sudo.track/taptrack.ttr2_track";
        let mut host = host(Memory::with(&[
            (path, b"notes"),
            ("/t/sudo.track/info.plist", b"columns"),
        ]));
        host.session = charter_session::Session::new(&[&Companions]);
        host.read_import(
            Path::new(path),
            &[
                FileName::new("info.plist").unwrap(),
                FileName::new("missing.plist").unwrap(),
            ],
        );
        assert!(
            matches!(host.answers.as_slice(), [Answer::ImportedSong { path: found, bytes, companions }]
            if found == Path::new(path) && bytes == b"notes" && companions.len() == 1 && companions.get(&FileName::new("info.plist").unwrap()).is_some_and(|beside| beside == b"columns"))
        );
        for answer in std::mem::take(&mut host.answers) {
            host.session.answer(answer);
        }
        assert_eq!(
            host.session.message(),
            Some(
                "/t/sudo.track/taptrack.ttr2_track did not import: notes with [\"info.plist columns\"]"
            )
        );
    }

    #[test]
    fn a_track_several_games_read_waits_on_which_before_opening() {
        let path = "/t/sudo.track/taptrack.ttr2_track";
        let mut host = host(Memory::with(&[(path, &ttr2_track())]));
        host.session = charter_session::Session::new(PLUGINS);
        host.read_import(Path::new(path), &[FileName::new("info.plist").unwrap()]);
        assert!(
            matches!(host.answers.as_slice(), [Answer::ImportedSong { path: found, bytes, companions }] if found == Path::new(path) && bytes == &ttr2_track() && companions.is_empty())
        );
        for answer in std::mem::take(&mut host.answers) {
            host.session.answer(answer);
        }
        assert_eq!(host.session.message(), None);
        assert!(host.session.opened().is_none());
    }

    #[test]
    fn an_unreadable_import_says_why_and_opens_nothing() {
        let path = "/t/notes.mid";
        let mut host = host(Memory {
            unreadable: vec![PathBuf::from(path)],
            ..Memory::with(&[(path, b"MThd")])
        });
        host.session = charter_session::Session::new(PLUGINS);
        host.read_import(Path::new(path), &[]);
        assert!(
            matches!(host.answers.as_slice(), [Answer::Refused { path: refused, why, not_found: false }] if refused == Path::new(path) && why.contains("access denied"))
        );
        assert!(host.session.opened().is_none());
    }

    #[test]
    fn an_unreadable_companion_refuses_the_import_instead_of_omitting_it() {
        let path = "/t/notes.mid";
        let companion = "/t/info.plist";
        let mut host = host(Memory {
            unreadable: vec![PathBuf::from(companion)],
            ..Memory::with(&[(path, b"MThd"), (companion, b"private")])
        });
        host.read_import(Path::new(path), &[FileName::new("info.plist").unwrap()]);
        assert!(
            matches!(host.answers.as_slice(), [Answer::Refused { path: refused, why, not_found: false }]
                if refused == Path::new(companion) && why.contains("access denied"))
        );
    }

    #[test]
    fn an_export_is_written_whole_or_its_failure_reported() {
        let mut host = host(Memory {
            unwritable: vec![PathBuf::from("/full/notes.mid.partial")],
            ..Memory::default()
        });
        let export = |path: &str| Request::WriteExport {
            ticket: test_support::ticket(),
            path: PathBuf::from(path),
            bytes: b"MThd".to_vec(),
            beside: Vec::new(),
            resources: Vec::new(),
        };
        host.handle_requests(vec![export("/out/notes.mid")]);
        assert_eq!(
            host.disk.read(Path::new("/out/notes.mid")).unwrap(),
            b"MThd"
        );
        assert!(
            matches!(host.answers.as_slice(), [Answer::ExportWritten { path, .. }] if path == Path::new("/out/notes.mid"))
        );
        host.answers.clear();
        host.handle_requests(vec![export("/full/notes.mid")]);
        assert!(
            matches!(host.answers.as_slice(), [Answer::ExportFailed { path, why, .. }] if path == Path::new("/full/notes.mid") && why.contains("the disk is full"))
        );
    }

    #[test]
    fn a_disconnected_export_worker_reports_failure_instead_of_waiting_forever() {
        let mut host = host(Memory::default());
        let (send, receive) = mpsc::channel();
        drop(send);
        let ticket = test_support::ticket();
        host.export = ExportActivity::Writing {
            ticket,
            path: PathBuf::from("/out/notes.mid"),
            receive,
        };
        let mut answers = Vec::new();
        assert!(!host.export.poll(&mut answers));
        assert!(!host.export.is_running());
        assert!(
            matches!(answers.as_slice(), [Answer::ExportFailed { ticket: failed, path, why }]
                if *failed == ticket && path == Path::new("/out/notes.mid") && why.contains("worker stopped"))
        );
    }

    #[test]
    fn an_owned_export_worker_finishes_off_thread_and_rejects_a_busy_export() {
        let (started, entered) = mpsc::channel();
        let (release, proceed) = mpsc::channel();
        let (finished, done) = mpsc::channel();
        let disk = WorkerDisk {
            files: Arc::new(Mutex::new(Memory::default())),
            started,
            release: Arc::new(Mutex::new(proceed)),
            finished,
        };
        let mut service = Service {
            recovery: Recovery::new(Some(PathBuf::from("/data"))),
            player: player::Player::default(),
            audio: AudioPreparation::default(),
            clipboard: ClipboardActivity::default(),
            finder: finder::Finder::default(),
            ffmpeg: Ffmpeg::default(),
            disk,
            export: ExportActivity::default(),
        };
        let session = charter_session::Session::default();
        let first = test_support::ticket();
        let second = test_support::ticket();
        let mut answers = Vec::new();
        let request = |ticket, path: &str| Request::WriteExport {
            ticket,
            path: PathBuf::from(path),
            bytes: b"MThd".to_vec(),
            beside: Vec::new(),
            resources: Vec::new(),
        };
        service.serve(&session, request(first, "/out/first.mid"), &mut answers);
        assert_ne!(entered.recv().unwrap(), std::thread::current().id());
        assert!(answers.is_empty());
        service.serve(&session, request(second, "/out/second.mid"), &mut answers);
        assert!(
            matches!(answers.as_slice(), [Answer::ExportFailed { path, why, .. }]
                if path == Path::new("/out/second.mid") && why.contains("still running"))
        );
        assert!(service.export.is_running());
        assert!(service.export.poll(&mut answers));
        assert!(service.export.is_running());
        release.send(()).unwrap();
        done.recv().unwrap();
        assert!(!service.export.poll(&mut answers));
        assert!(!service.export.is_running());
        assert_eq!(
            service.disk.read(Path::new("/out/first.mid")).unwrap(),
            b"MThd"
        );
        assert!(!service.disk.exists(Path::new("/out/second.mid")));
        assert!(
            matches!(answers.last(), Some(Answer::ExportWritten { path, .. })
                if path == Path::new("/out/first.mid"))
        );
    }

    #[test]
    fn an_existing_export_stage_is_not_overwritten_or_removed() {
        let mut host = host(Memory::with(&[
            ("/out/notes.mid", b"old"),
            ("/out/notes.mid.partial", b"another export"),
        ]));
        host.handle_requests(vec![Request::WriteExport {
            ticket: test_support::ticket(),
            path: PathBuf::from("/out/notes.mid"),
            bytes: b"new".to_vec(),
            beside: Vec::new(),
            resources: Vec::new(),
        }]);
        assert_eq!(
            host.disk.get("/out/notes.mid").as_deref(),
            Some(&b"old"[..])
        );
        assert_eq!(
            host.disk.get("/out/notes.mid.partial").as_deref(),
            Some(&b"another export"[..])
        );
        assert!(matches!(
            host.answers.as_slice(),
            [Answer::ExportFailed { .. }]
        ));
    }

    #[test]
    fn undeletable_export_stage_reports_original_preparation_error_and_leftover() {
        let stage = "/out/notes.mid.partial";
        let mut host = host(Memory {
            unremovable: vec![PathBuf::from(stage)],
            ..Memory::with(&[("/out/notes.mid", b"old track")])
        });
        host.handle_requests(vec![Request::WriteExport {
            ticket: test_support::ticket(),
            path: PathBuf::from("/out/notes.mid"),
            bytes: b"new track".to_vec(),
            beside: Vec::new(),
            resources: vec![(
                PathBuf::from("/songs/gone.png"),
                PathBuf::from("/out/artwork.png"),
                SongResource::Artwork,
            )],
        }]);
        assert_eq!(
            host.disk.get("/out/notes.mid").as_deref(),
            Some(&b"old track"[..])
        );
        assert_eq!(host.disk.get(stage).as_deref(), Some(&b"new track"[..]));
        assert!(
            matches!(host.answers.as_slice(), [Answer::ExportFailed { path, why, .. }]
                if path == Path::new("/out/artwork.png")
                    && why.contains("gone.png is not there")
                    && why.contains(stage)
                    && why.contains("remove failed"))
        );
    }

    #[test]
    fn undeletable_nested_export_stage_reports_its_leftover() {
        let nested = "/out/audio.m4a.partial.partial";
        let mut host = host(Memory {
            partial_copy_fail: true,
            unremovable: vec![PathBuf::from(nested)],
            ..Memory::with(&[
                ("/out/notes.mid", b"old track"),
                ("/songs/audio.ogg", b"audio"),
            ])
        });
        host.handle_requests(vec![Request::WriteExport {
            ticket: test_support::ticket(),
            path: PathBuf::from("/out/notes.mid"),
            bytes: b"new track".to_vec(),
            beside: Vec::new(),
            resources: vec![(
                PathBuf::from("/songs/audio.ogg"),
                PathBuf::from("/out/audio.m4a"),
                SongResource::Audio,
            )],
        }]);
        assert_eq!(
            host.disk.get("/out/notes.mid").as_deref(),
            Some(&b"old track"[..])
        );
        assert!(host.disk.get(nested).is_some());
        assert!(
            matches!(host.answers.as_slice(), [Answer::ExportFailed { path, why, .. }]
                if path == Path::new("/out/audio.m4a")
                    && why.contains("disk is full")
                    && why.contains(nested)
                    && why.contains("remove failed"))
        );
    }

    #[test]
    fn preexisting_nested_export_stage_is_preserved() {
        let nested = "/out/audio.m4a.partial.partial";
        let mut host = host(Memory::with(&[
            ("/out/notes.mid", b"old track"),
            ("/songs/audio.ogg", b"audio"),
            (nested, b"other job"),
        ]));
        host.handle_requests(vec![Request::WriteExport {
            ticket: test_support::ticket(),
            path: PathBuf::from("/out/notes.mid"),
            bytes: b"new track".to_vec(),
            beside: Vec::new(),
            resources: vec![(
                PathBuf::from("/songs/audio.ogg"),
                PathBuf::from("/out/audio.m4a"),
                SongResource::Audio,
            )],
        }]);
        assert_eq!(host.disk.get(nested).as_deref(), Some(&b"other job"[..]));
        assert_eq!(
            host.disk.get("/out/notes.mid").as_deref(),
            Some(&b"old track"[..])
        );
        assert!(matches!(
            host.answers.as_slice(),
            [Answer::ExportFailed { .. }]
        ));
    }

    #[test]
    fn undeletable_export_stage_reports_publication_error_and_leftover() {
        let stage = "/out/notes.mid.partial";
        let mut host = host(Memory {
            stuck: true,
            unremovable: vec![PathBuf::from(stage)],
            ..Memory::with(&[("/out/notes.mid", b"old track")])
        });
        host.handle_requests(vec![Request::WriteExport {
            ticket: test_support::ticket(),
            path: PathBuf::from("/out/notes.mid"),
            bytes: b"new track".to_vec(),
            beside: Vec::new(),
            resources: Vec::new(),
        }]);
        assert_eq!(
            host.disk.get("/out/notes.mid").as_deref(),
            Some(&b"old track"[..])
        );
        assert_eq!(host.disk.get(stage).as_deref(), Some(&b"new track"[..]));
        assert!(
            matches!(host.answers.as_slice(), [Answer::ExportFailed { path, why, .. }]
                if path == Path::new("/out/notes.mid")
                    && why.contains("move failed")
                    && why.contains(stage)
                    && why.contains("remove failed"))
        );
    }

    #[test]
    fn an_export_is_confirmed_only_after_all_its_files_are_written() {
        let document = charter_ttr::Plugin
            .new_song(&NewSong {
                metadata: Metadata {
                    title: "sudo".to_owned(),
                    artist: "Mr. Bill".to_owned(),
                    audio: ResourcePath::new("audio.ogg").unwrap(),
                    preview: None,
                    artwork: None,
                    genre: None,
                    ext: Extensions::new(),
                },
                layout: 0,
                charts: vec![NewChart {
                    name: "Extreme".to_owned(),
                    level: Some(3),
                }],
            })
            .unwrap();
        let mut host = host(Memory::with(&[("/songs/audio.ogg", b"vorbis")]));
        ffmpeg::test_support::set_binary(&mut host.ffmpeg, PathBuf::from("/tools/ffmpeg"));
        host.session = charter_session::Session::new(PLUGINS);
        host.session.answer(Answer::Opened {
            path: PathBuf::from("/songs/sudo.json"),
            bytes: document.to_json().unwrap(),
        });
        host.session.answer(Answer::ExportedSong {
            path: PathBuf::from("/out/sudo"),
        });
        assert!(
            host.session
                .message()
                .unwrap()
                .starts_with("Exporting Tap Tap Revenge track")
        );
        let requests = host.session.take_requests();
        assert!(matches!(requests.as_slice(), [Request::WriteExport { .. }]));
        host.handle_requests(requests);
        for answer in std::mem::take(&mut host.answers) {
            host.session.answer(answer);
        }
        assert!(files(&host, "/out/taptrack.ttr2_track"));
        assert!(files(&host, "/out/info.plist"));
        assert!(files(&host, "/out/audio.m4a"));
        assert!(
            host.session
                .message()
                .unwrap()
                .starts_with("Exported Tap Tap Revenge track to /out/taptrack.ttr2_track")
        );

        host.disk.remove(Path::new("/songs/audio.ogg")).unwrap();
        host.session.answer(Answer::ExportedSong {
            path: PathBuf::from("/second/sudo"),
        });
        let second_requests = host.session.take_requests();
        host.handle_requests(second_requests);
        for answer in std::mem::take(&mut host.answers) {
            host.session.answer(answer);
        }
        assert!(!files(&host, "/second/taptrack.ttr2_track"));
        assert!(
            host.session
                .message()
                .unwrap()
                .starts_with("/second/audio.m4a was not written")
        );
    }

    #[test]
    fn a_track_folder_is_made_with_its_files_and_copies_replacing_old_ones() {
        let mut host = host(Memory::with(&[
            ("/songs/song.mp3", b"new audio"),
            ("/out/sudo.track/audio.m4a", b"old audio"),
            ("/out/sudo.track/taptrack.ttr2_track", b"old track"),
            ("/out/sudo.track/info.plist", b"old info"),
        ]));
        let folder = PathBuf::from("/out/sudo.track");
        ffmpeg::test_support::set_binary(&mut host.ffmpeg, "/tools/ffmpeg".into());
        host.handle_requests(vec![Request::WriteExport {
            ticket: test_support::ticket(),
            path: folder.join("taptrack.ttr2_track"),
            bytes: b"bplist00".to_vec(),
            beside: vec![(folder.join("info.plist"), b"<plist/>".to_vec())],
            resources: vec![
                (
                    PathBuf::from("/songs/gone.png"),
                    folder.join("artwork.png"),
                    SongResource::Artwork,
                ),
                (
                    PathBuf::from("/songs/song.mp3"),
                    folder.join("audio.m4a"),
                    SongResource::M4aAudio,
                ),
            ],
        }]);
        let read = |name: &str| host.disk.read(&folder.join(name)).unwrap();
        assert_eq!(read("taptrack.ttr2_track"), b"old track");
        assert_eq!(read("info.plist"), b"old info");
        assert_eq!(read("audio.m4a"), b"old audio");
        assert!(
            matches!(host.answers.as_slice(), [Answer::ExportFailed { path, .. }] if path == &folder.join("artwork.png"))
        );
    }

    #[test]
    fn a_track_export_writes_both_square_pngs_from_jpeg_artwork() {
        let image = image::RgbImage::from_pixel(320, 80, image::Rgb([255, 0, 0]));
        let mut encoded = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut encoded, image::ImageFormat::Jpeg)
            .unwrap();
        let mut host = host(Memory::with(&[("/songs/cover.jpg", &encoded.into_inner())]));
        let folder = PathBuf::from("/out/track");
        host.handle_requests(vec![Request::WriteExport {
            ticket: test_support::ticket(),
            path: folder.join("taptrack.ttr2_track"),
            bytes: b"bplist00".to_vec(),
            beside: Vec::new(),
            resources: [("artwork.png", 80), ("artwork@2x.png", 160)]
                .into_iter()
                .map(|(name, side)| {
                    (
                        PathBuf::from("/songs/cover.jpg"),
                        folder.join(name),
                        SongResource::SquareArtwork {
                            side: NonZeroU32::new(side).unwrap(),
                        },
                    )
                })
                .collect(),
        }]);
        for (name, side) in [("artwork.png", 80), ("artwork@2x.png", 160)] {
            let png = host.disk.read(&folder.join(name)).unwrap();
            assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
            let canvas = image::load_from_memory(&png).unwrap().to_rgba8();
            assert_eq!(canvas.dimensions(), (side, side));
            let centre = side.div_euclid(2);
            assert_eq!(canvas.get_pixel(centre, 0).0, [0, 0, 0, 0]);
            assert_eq!(canvas.get_pixel(centre, centre).0[3], 255);
        }
        assert!(
            matches!(host.answers.as_slice(), [Answer::ExportWritten { path, .. }] if path == &folder.join("taptrack.ttr2_track"))
        );
    }

    #[test]
    fn audio_that_cannot_be_encoded_is_reported_and_leaves_no_partial_file() {
        let mut host = host(Memory::with(&[("/songs/song.ogg", b"vorbis")]));
        host.handle_requests(vec![Request::WriteExport {
            ticket: test_support::ticket(),
            path: PathBuf::from("/out/taptrack.ttr2_track"),
            bytes: b"bplist00".to_vec(),
            beside: Vec::new(),
            resources: vec![(
                PathBuf::from("/songs/song.ogg"),
                PathBuf::from("/out/audio.m4a"),
                SongResource::M4aAudio,
            )],
        }]);
        assert!(
            matches!(host.answers.as_slice(), [Answer::ExportFailed { path, why, .. }] if path == Path::new("/out/audio.m4a") && why == "ffmpeg was found neither at the configured path nor on the PATH")
        );
        assert!(!host.disk.exists(Path::new("/out/audio.m4a.partial")));
        assert!(!host.disk.exists(Path::new("/out/taptrack.ttr2_track")));
    }

    #[test]
    fn a_track_export_passes_the_resolved_binary_to_the_audio_encoder() {
        let mut host = host(Memory::with(&[("/songs/song.ogg", b"vorbis")]));
        ffmpeg::test_support::set_binary(&mut host.ffmpeg, "/tools/ffmpeg".into());
        host.handle_requests(vec![Request::WriteExport {
            ticket: test_support::ticket(),
            path: PathBuf::from("/out/taptrack.ttr2_track"),
            bytes: b"bplist00".to_vec(),
            beside: Vec::new(),
            resources: vec![(
                PathBuf::from("/songs/song.ogg"),
                PathBuf::from("/out/audio.m4a"),
                SongResource::M4aAudio,
            )],
        }]);
        assert_eq!(
            host.disk.converted_with.borrow().as_deref(),
            Some(Path::new("/tools/ffmpeg"))
        );
        assert_eq!(
            host.disk.get("/out/audio.m4a").as_deref(),
            Some(&b"aac:vorbis"[..])
        );
    }

    #[test]
    fn a_track_export_remuxes_mp3_even_when_its_name_says_m4a() {
        let mut frame = vec![0xff, 0xfb, 0x90, 0x64];
        frame.resize(417, 0);
        let mp3 = [frame.clone(), frame].concat();
        let mut host = host(Memory::with(&[("/songs/song.m4a", &mp3)]));
        ffmpeg::test_support::set_binary(&mut host.ffmpeg, "/tools/ffmpeg".into());
        host.handle_requests(vec![Request::WriteExport {
            ticket: test_support::ticket(),
            path: PathBuf::from("/out/taptrack.ttr2_track"),
            bytes: b"bplist00".to_vec(),
            beside: Vec::new(),
            resources: vec![(
                PathBuf::from("/songs/song.m4a"),
                PathBuf::from("/out/audio.m4a"),
                SongResource::M4aAudio,
            )],
        }]);
        let mut expected = b"remux:".to_vec();
        expected.extend(mp3);
        assert_eq!(host.disk.get("/out/audio.m4a"), Some(expected));
        assert_eq!(
            host.disk.converted_with.borrow().as_deref(),
            Some(Path::new("/tools/ffmpeg"))
        );
    }

    #[test]
    fn an_install_request_that_cannot_start_says_so_and_downloads_nothing() {
        // No data folder, and on Linux no release either: the host's platform decides which
        // stops it, so this checks only the hand-off. ffmpeg's own tests pick the platform.
        let mut host = host(Memory::default());
        host.session.update(charter_session::Action::InstallFfmpeg);
        let requests = host.session.take_requests();
        host.handle_requests(requests);
        assert!(
            matches!(host.answers.as_slice(), [Answer::Ffmpeg { result: charter_session::InstallJob::Failed { why }, .. }] if why == "no ffmpeg download is available for this system" || why == "charter has no data folder to keep ffmpeg in")
        );
        let mut answers = Vec::new();
        assert!(!host.ffmpeg.update(&mut answers));
        assert!(answers.is_empty());
    }

    #[test]
    fn project_file_keeps_names_with_dots_and_does_not_nest_an_existing_project() {
        assert_eq!(
            project_file(Path::new("/s/A.B.json")),
            Some(PathBuf::from("/s/A.B/A.B.json"))
        );
        assert_eq!(
            project_file(Path::new("/s/A.B/A.B.json")),
            Some(PathBuf::from("/s/A.B/A.B.json"))
        );
        assert_eq!(project_file(Path::new("/s/.json")), None);
        assert_eq!(project_file(Path::new("/")), None);
    }

    #[test]
    fn reading_artwork_from_disk_makes_its_original_bytes_available_for_a_new_project() {
        let image = png(2, 3);
        let mut host = host(Memory::with(&[("/s/Song/art.png", &image)]));
        host.session = charter_session::Session::new(PLUGINS);
        host.open("/s/Song/Song.json", &sm_song_with(Some("art.png")));
        host.session.answer(Answer::UsedArtwork {
            file: PathBuf::from("/p/art.png"),
            picture: picture(png(1, 1)),
        });
        host.session.update(charter_session::Action::Save);
        host.session.take_requests();
        host.session
            .answer(Answer::Saved(Saved::To(PathBuf::from("/s/Song/Song.json"))));
        host.answer(Request::ReadArtwork {
            file: PathBuf::from("/s/Song/art.png"),
        });
        assert!(
            matches!(host.answers.as_slice(), [Answer::ArtworkRead { file, picture: Some((bytes, preview)) }] if file == Path::new("/s/Song/art.png") && bytes == &image && preview.size[0] < preview.size[1] && preview.size[1] == 512)
        );
        for answer in std::mem::take(&mut host.answers) {
            host.session.answer(answer);
        }
        assert_eq!(
            host.session
                .artwork_write_for(Path::new("/other/Song.json")),
            Some((PathBuf::from("/other/art.png"), image))
        );
    }

    #[test]
    fn unreadable_artwork_is_not_offered_for_copying_to_a_new_project() {
        let mut host = host(Memory {
            unreadable: vec![PathBuf::from("/s/Song/art.png")],
            ..Memory::with(&[("/s/Song/art.png", b"not readable")])
        });
        host.session = charter_session::Session::new(PLUGINS);
        host.open("/s/Song/Song.json", &sm_song_with(Some("art.png")));
        host.session.answer(Answer::UsedArtwork {
            file: PathBuf::from("/p/art.png"),
            picture: picture(png(1, 1)),
        });
        host.session.update(charter_session::Action::Save);
        host.session.take_requests();
        host.session
            .answer(Answer::Saved(Saved::To(PathBuf::from("/s/Song/Song.json"))));
        host.answer(Request::ReadArtwork {
            file: PathBuf::from("/s/Song/art.png"),
        });
        assert!(
            matches!(host.answers.as_slice(), [Answer::ArtworkRead { file, picture: None }] if file == Path::new("/s/Song/art.png"))
        );
        for answer in std::mem::take(&mut host.answers) {
            host.session.answer(answer);
        }
        assert_eq!(
            host.session
                .artwork_write_for(Path::new("/other/Song.json")),
            None
        );
    }

    #[test]
    fn decoding_artwork_does_not_replace_pending_file_and_bytes() {
        let image = png(2, 3);
        let mut host = host(Memory::default());
        host.session = charter_session::Session::new(PLUGINS);
        host.open("/s/Song/Song.json", &sm_song_with(Some("art.png")));
        host.session.answer(Answer::UsedArtwork {
            file: PathBuf::from("/pictures/art.png"),
            picture: picture(image.clone()),
        });
        host.answer(Request::DecodeArtwork {
            bytes: image.clone(),
        });
        assert!(
            matches!(host.answers.as_slice(), [Answer::ArtworkRestored { picture: Some((bytes, preview)) }] if bytes == &image && preview.size[0] < preview.size[1] && preview.size[1] == 512)
        );
        for answer in std::mem::take(&mut host.answers) {
            host.session.answer(answer);
        }
        assert_eq!(
            host.session
                .artwork_write_for(Path::new("/s/Song/Song.json")),
            Some((PathBuf::from("/s/Song/art.png"), image))
        );
    }

    #[test]
    fn changed_settings_take_precedence_over_the_older_whole_copy() {
        let mut storage = Kept::default();
        eframe::Storage::set_string(
            &mut storage,
            OLD_SETTINGS,
            r#"{"zoom":125.0,"tick_sound":"beep"}"#.to_owned(),
        );
        eframe::Storage::set_string(&mut storage, SETTINGS, r#"{"zoom":175.0}"#.to_owned());
        let settings = kept_settings(&storage);
        assert!((settings.zoom.percent() - 175.0).abs() < f32::EPSILON);
        assert!(!settings.note_ticks);
    }

    #[test]
    fn saving_settings_keeps_only_changes_for_the_next_run() {
        let session = charter_session::Session::new(&[]).with_settings(Settings {
            zoom: 175.0.into(),
            ..Settings::default()
        });
        let mut storage = Kept::default();
        host::save_settings(&session, &mut storage);
        assert_eq!(
            eframe::Storage::get_string(&storage, SETTINGS).as_deref(),
            Some(r#"{"zoom":175.0}"#)
        );
        assert!((kept_settings(&storage).zoom.percent() - 175.0).abs() < f32::EPSILON);
    }
}
