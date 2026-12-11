//! Finding the `FFmpeg` binary used when a game export needs converted audio.

use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use charter_session::{Answer, FfmpegHelp, FfmpegOffer, InstallJob, Session, Ticket};
use ureq::ResponseExt;

use crate::binary::{
    Install, InstallProgress, InstallUpdate, Platform, Probe, ProbeUpdate, activate_staged,
    cleanup_partials, copy_verified, extract_zip_binary, installed_with_dirs, native_platform,
    publish_binary, set_executable,
};
use crate::report::chain;

/// Probe and installation activities serving the host's `FFmpeg` setting.
#[derive(Debug, Default)]
pub(crate) struct Ffmpeg {
    /// Resolution of the current configured executable.
    probe: Probe,
    /// Charter's data folder, or none when the host has no place for a release.
    folder: Option<PathBuf>,
    /// Download worker, while one is running.
    install: Install,
}

impl Ffmpeg {
    /// Probe a changed setting on a worker; polling `update` delivers its answer.
    pub(crate) fn refresh_async(
        &mut self,
        session: &Session,
        find: impl FnOnce(&str) -> Option<PathBuf> + Send + 'static,
    ) -> bool {
        self.probe.start(&session.settings().ffmpeg_path, find)
    }

    /// Identity of the installation whose receiver is still active.
    pub(crate) const fn ticket(&self) -> Option<Ticket> {
        self.install.ticket()
    }

    /// Validated executable for exports, or none while probing and when unavailable.
    pub(crate) fn binary(&self) -> Option<&Path> {
        self.probe.binary()
    }

    /// Cancel an installation while retaining its worker until exit.
    pub(crate) fn cancel(&mut self) {
        self.install.cancel();
    }

    /// A host keeping optional release builds in `folder`.
    pub(crate) fn new(folder: Option<PathBuf>) -> Self {
        Self {
            folder,
            ..Self::default()
        }
    }

    /// Install the release for `platform` on a worker after the user agreed.
    pub(crate) fn start(&mut self, ticket: Ticket, platform: Platform, answers: &mut Vec<Answer>) {
        if self.install.ticket().is_some() {
            answers.push(Answer::Ffmpeg {
                ticket,
                result: InstallJob::Failed {
                    why: "an ffmpeg installation is already running".to_owned(),
                },
            });
            return;
        }
        if self.binary().is_some() {
            answers.push(Answer::Ffmpeg {
                ticket,
                result: InstallJob::Failed {
                    why: "ffmpeg is already available".to_owned(),
                },
            });
            return;
        }
        let Some(source) = source_for(platform, std::env::consts::ARCH) else {
            answers.push(Answer::Ffmpeg {
                ticket,
                result: InstallJob::Failed {
                    why: "no ffmpeg download is available for this system".to_owned(),
                },
            });
            return;
        };
        let Some(folder) = self.folder.clone() else {
            answers.push(Answer::Ffmpeg {
                ticket,
                result: InstallJob::Failed {
                    why: "charter has no data folder to keep ffmpeg in".to_owned(),
                },
            });
            return;
        };
        if let Err(why) = self
            .install
            .start(ticket, "ffmpeg", move |send, cancelled| {
                fetch_and_install(&folder, source, send, cancelled)
            })
        {
            answers.push(Answer::Ffmpeg {
                ticket,
                result: InstallJob::Failed { why },
            });
            return;
        }
        answers.push(Answer::Ffmpeg {
            ticket,
            result: InstallJob::Progress(0.0),
        });
    }

    /// Relay worker progress and results; true while the worker is still active.
    pub(crate) fn update(&mut self, answers: &mut Vec<Answer>) -> bool {
        let checking = match self.probe.poll() {
            ProbeUpdate::Idle => false,
            ProbeUpdate::Checking => true,
            ProbeUpdate::Resolved(binary) => {
                if binary.is_some() {
                    self.install.cancel();
                }
                answers.push(Answer::FfmpegFound { binary });
                false
            }
            ProbeUpdate::Stopped => {
                answers.push(Answer::FfmpegFound { binary: None });
                answers.push(Answer::Failed {
                    why: "the ffmpeg probe stopped before reporting its result".to_owned(),
                });
                false
            }
        };
        self.update_download(answers) | checking
    }

    /// Poll installation progress separately from the executable probe.
    fn update_download(&mut self, answers: &mut Vec<Answer>) -> bool {
        loop {
            match self.install.poll() {
                InstallUpdate::Progress(ticket, share) => {
                    if self.binary().is_none() {
                        answers.push(Answer::Ffmpeg {
                            ticket,
                            result: InstallJob::Progress(share),
                        });
                    }
                }
                InstallUpdate::Finished(ticket, Ok(path)) => {
                    if let Some(binary) = self.binary() {
                        answers.push(Answer::FfmpegFound {
                            binary: Some(binary.to_path_buf()),
                        });
                    } else {
                        answers.push(Answer::Ffmpeg {
                            ticket,
                            result: InstallJob::Installed { path },
                        });
                    }
                    return false;
                }
                InstallUpdate::Finished(ticket, Err(why)) => {
                    answers.push(Answer::Ffmpeg {
                        ticket,
                        result: InstallJob::Failed { why },
                    });
                    return false;
                }
                InstallUpdate::Running => return true,
                InstallUpdate::Idle => return false,
            }
        }
    }
}

/// Check whether a candidate executable can print its `FFmpeg` version.
fn runs(candidate: &Path) -> bool {
    crate::binary::runs(candidate, "-version")
}

/// Check that a candidate file runs `-version`, preferring the setting over the PATH.
pub(crate) fn installed(configured: &str) -> Option<PathBuf> {
    let executable = if cfg!(target_os = "windows") {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    installed_with_dirs(configured, executable, "-version", [])
}

/// Prefer a working configured binary; otherwise find the first working `FFmpeg` on the PATH.
#[cfg(test)]
fn resolve_ffmpeg(
    configured: &str,
    paths: impl IntoIterator<Item = PathBuf>,
    exists: impl Fn(&Path) -> bool,
    runs: impl Fn(&Path) -> bool,
    executable: &str,
) -> Option<PathBuf> {
    crate::binary::resolve(configured, [], paths, exists, runs, executable)
}

/// Install command for the first Linux package manager available on the PATH.
fn package_manager(available: impl Fn(&str) -> bool) -> Option<&'static str> {
    [
        ("apt", "sudo apt install ffmpeg"),
        ("dnf", "sudo dnf install ffmpeg"),
        ("pacman", "sudo pacman -S ffmpeg"),
        ("zypper", "sudo zypper install ffmpeg"),
        ("apk", "sudo apk add ffmpeg"),
        ("xbps-install", "sudo xbps-install -S ffmpeg"),
        ("emerge", "sudo emerge --ask media-video/ffmpeg"),
    ]
    .into_iter()
    .find_map(|(tool, command)| available(tool).then_some(command))
}

/// Only Linux offers an install command for a package manager on the PATH.
fn install_command(platform: Platform, available: impl Fn(&str) -> bool) -> Option<String> {
    (platform == Platform::Linux)
        .then(|| package_manager(available))
        .flatten()
        .map(str::to_owned)
}

/// The help this system's window shows for getting `FFmpeg`.
pub(crate) fn native_help() -> FfmpegHelp {
    let platform = native_platform();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let folders: Vec<_> = std::env::split_paths(&path).collect();
    let command = install_command(platform, |tool| {
        folders.iter().any(|folder| folder.join(tool).is_file())
    });
    help(platform, command)
}

/// What to tell the user on `platform`, and what charter can do there.
fn help(platform: Platform, command: Option<String>) -> FfmpegHelp {
    const ELSEWHERE: &str = "If ffmpeg is elsewhere, set its path in Settings > Sounds.";
    let download = |from: &str| FfmpegHelp {
        text: format!(
            "Download ffmpeg from {from} into charter's data folder? Nothing about your songs is \
             sent. {ELSEWHERE}"
        ),
        offer: FfmpegOffer::Download,
    };
    match platform {
        Platform::Windows => download("gyan.dev (about 115 MB)"),
        Platform::MacOs => download("ffmpeg.martin-riedl.de"),
        Platform::Linux => FfmpegHelp {
            text: format!("Install ffmpeg with your system's package manager. {ELSEWHERE}"),
            offer: command.map_or(FfmpegOffer::Nothing, FfmpegOffer::Command),
        },
        Platform::Other => FfmpegHelp::default(),
    }
}

/// The release archive the host's platform and processor can run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    /// Gyan's Windows release essentials.
    Windows,
    /// Martin Riedl's Apple Silicon release.
    MacArm64,
    /// Martin Riedl's Intel Mac release.
    MacAmd64,
}

impl Source {
    /// Where to download its ZIP, with redirects followed by the HTTP client.
    const fn url(self) -> &'static str {
        match self {
            Self::Windows => "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip",
            Self::MacArm64 => {
                "https://ffmpeg.martin-riedl.de/redirect/latest/macos/arm64/release/ffmpeg.zip"
            }
            Self::MacAmd64 => {
                "https://ffmpeg.martin-riedl.de/redirect/latest/macos/amd64/release/ffmpeg.zip"
            }
        }
    }

    /// The checksum URL. macOS keeps it beside the *redirected* ZIP, not beside the alias.
    fn checksum_url(self, final_url: &str) -> Result<String, String> {
        match self {
            Self::Windows => Ok(
                "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip.sha256"
                    .to_owned(),
            ),
            Self::MacArm64 | Self::MacAmd64 => {
                let archive = final_url.rsplit('/').next();
                if !final_url.starts_with("https://")
                    || !archive.is_some_and(|name| name.eq_ignore_ascii_case("ffmpeg.zip"))
                {
                    return Err("the ffmpeg archive redirected to an unexpected address".into());
                }
                Ok(format!("{final_url}.sha256"))
            }
        }
    }

    /// Name of the binary to keep in charter's data folder.
    const fn binary_name(self) -> &'static str {
        match self {
            Self::Windows => "ffmpeg.exe",
            Self::MacArm64 | Self::MacAmd64 => "ffmpeg",
        }
    }
}

/// Release for this host, if a download is supported.
fn source_for(platform: Platform, arch: &str) -> Option<Source> {
    match (platform, arch) {
        (Platform::Windows, _) => Some(Source::Windows),
        (Platform::MacOs, "aarch64") => Some(Source::MacArm64),
        (Platform::MacOs, "x86_64") => Some(Source::MacAmd64),
        (Platform::MacOs | Platform::Linux | Platform::Other, _) => None,
    }
}

/// Read the SHA-256 digest from a bare line or a line followed by the ZIP's name.
fn parse_checksum(body: &str) -> Result<String, String> {
    let Some(digest) = body.split_whitespace().next() else {
        return Err("the ffmpeg checksum is empty".into());
    };
    if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("the ffmpeg checksum is invalid".into());
    }
    Ok(digest.to_ascii_lowercase())
}

/// Write only this platform's `FFmpeg` entry, never an archive-supplied path.
fn extract_binary(
    archive: impl Read + Seek,
    output: &mut impl Write,
    source: Source,
) -> Result<(), String> {
    let wanted = match source {
        Source::Windows => "bin/ffmpeg.exe",
        Source::MacArm64 | Source::MacAmd64 => "ffmpeg",
    };
    extract_zip_binary(
        archive,
        output,
        |name| match source {
            Source::Windows => name.ends_with("/bin/ffmpeg.exe"),
            Source::MacArm64 | Source::MacAmd64 => name == "ffmpeg",
        },
        512 * 1024 * 1024,
        wanted,
        "ffmpeg",
    )
}

/// Download, verify and extract only the executable into charter's data folder.
fn fetch_and_install(
    folder: &Path,
    source: Source,
    progress: &Sender<InstallProgress>,
    cancelled: &AtomicBool,
) -> Result<PathBuf, String> {
    const MAX_ARCHIVE_BYTES: u64 = 512 * 1024 * 1024;

    let directory = folder.join("ffmpeg");
    std::fs::create_dir_all(&directory).map_err(|why| format!("{}: {why}", directory.display()))?;
    let archive = crate::disk::partial_path(&directory.join("archive.zip"));
    let binary = directory.join(source.binary_name());
    let binary_partial = crate::disk::partial_path(&binary);

    let result = (|| {
        if cancelled.load(Ordering::Relaxed) {
            return Err("ffmpeg download cancelled".into());
        }
        let mut response = ureq::get(source.url())
            .call()
            .map_err(|why| format!("getting the ffmpeg archive: {}", chain(&why)))?;
        let checksum_url = source.checksum_url(&response.get_uri().to_string())?;
        let mut checksum_response = ureq::get(checksum_url.as_str())
            .call()
            .map_err(|why| format!("getting the ffmpeg checksum: {}", chain(&why)))?;
        let mut checksum_body = String::new();
        let size = checksum_response
            .body_mut()
            .as_reader()
            .take(1025)
            .read_to_string(&mut checksum_body)
            .map_err(|why| format!("reading the ffmpeg checksum: {why}"))?;
        if size > 1024 {
            return Err("the ffmpeg checksum response is too large".into());
        }
        let checksum = parse_checksum(&checksum_body)?;

        let body = response.body_mut();
        let length = body.content_length();
        if length.is_some_and(|length| length > MAX_ARCHIVE_BYTES) {
            return Err("the ffmpeg archive is too large".into());
        }
        let mut file = std::fs::File::create(&archive)
            .map_err(|why| format!("{}: {why}", archive.display()))?;
        copy_verified(
            &mut body.as_reader(),
            &mut file,
            &checksum,
            length,
            MAX_ARCHIVE_BYTES,
            "ffmpeg",
            || !cancelled.load(Ordering::Relaxed),
            |share| {
                !cancelled.load(Ordering::Relaxed)
                    && progress.send(InstallProgress::Downloaded(share)).is_ok()
            },
        )?;
        file.sync_all()
            .map_err(|why| format!("{}: {why}", archive.display()))?;
        drop(file);

        if cancelled.load(Ordering::Relaxed) {
            return Err("ffmpeg download cancelled".into());
        }
        let zip =
            std::fs::File::open(&archive).map_err(|why| format!("{}: {why}", archive.display()))?;
        let mut executable = std::fs::File::create(&binary_partial)
            .map_err(|why| format!("{}: {why}", binary_partial.display()))?;
        extract_binary(zip, &mut executable, source)?;
        executable
            .sync_all()
            .map_err(|why| format!("{}: {why}", binary_partial.display()))?;
        drop(executable);

        set_executable(&binary_partial)?;
        if cancelled.load(Ordering::Relaxed) {
            return Err("ffmpeg download cancelled".into());
        }
        activate_staged(
            &binary_partial,
            &binary,
            "ffmpeg",
            runs,
            |partial, installed| {
                if cancelled.load(Ordering::Relaxed) {
                    return Err("ffmpeg download cancelled".into());
                }
                publish_binary(partial, installed, "ffmpeg.previous", &directory, "ffmpeg")
            },
        )?;
        Ok(binary)
    })();
    cleanup_partials(result, &archive, &binary_partial, |path| {
        std::fs::remove_file(path)
    })
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::{Ffmpeg, PathBuf};

    pub(crate) fn set_binary(ffmpeg: &mut Ffmpeg, binary: PathBuf) {
        ffmpeg.probe.set_checked(Some(binary));
    }
}

#[cfg(test)]
mod tests {
    use std::io::{self, Cursor};
    use std::sync::Arc;
    use std::sync::mpsc::Receiver;

    use super::*;
    use crate::disk::{Disk, memory::Memory};

    type Progress = InstallProgress;

    fn running(receive: Receiver<Progress>) -> Install {
        Install::Running {
            ticket: crate::test_support::ticket(),
            work: receive,
            cancelled: Arc::default(),
        }
    }

    fn archive(entries: &[(&str, &[u8])]) -> Cursor<Vec<u8>> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for &(name, bytes) in entries {
            zip.start_file(
                name,
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated),
            )
            .unwrap();
            zip.write_all(bytes).unwrap();
        }
        Cursor::new(zip.finish().unwrap().into_inner())
    }

    #[test]
    fn a_valid_configured_ffmpeg_takes_precedence_over_the_path() {
        let selected = resolve_ffmpeg(
            "/tools/ffmpeg",
            [PathBuf::from("/usr/bin")],
            |path| path == Path::new("/tools/ffmpeg") || path == Path::new("/usr/bin/ffmpeg"),
            |_| true,
            "ffmpeg",
        );
        assert_eq!(selected, Some(PathBuf::from("/tools/ffmpeg")));
    }

    #[test]
    fn an_unusable_configured_ffmpeg_falls_back_to_a_working_path_binary() {
        let selected = resolve_ffmpeg(
            "/old/ffmpeg",
            [PathBuf::from("/broken"), PathBuf::from("/working")],
            |path| path != Path::new("/broken/ffmpeg"),
            |path| path != Path::new("/old/ffmpeg"),
            "ffmpeg",
        );
        assert_eq!(selected, Some(PathBuf::from("/working/ffmpeg")));
    }

    #[test]
    fn no_valid_binary_on_the_path_or_in_settings_returns_none() {
        assert_eq!(
            resolve_ffmpeg(
                "/missing/ffmpeg",
                [PathBuf::from("/not-executable")],
                |path| path == Path::new("/not-executable/ffmpeg"),
                |_| false,
                "ffmpeg",
            ),
            None
        );
    }

    #[test]
    fn the_path_lookup_uses_the_platforms_binary_name() {
        let selected = resolve_ffmpeg(
            "",
            [PathBuf::from("/bin")],
            |path| path == Path::new("/bin/ffmpeg.exe"),
            |_| true,
            "ffmpeg.exe",
        );
        assert_eq!(selected, Some(PathBuf::from("/bin/ffmpeg.exe")));
    }

    #[test]
    fn the_host_checks_again_after_the_binary_setting_changes() {
        let mut session = Session::default();
        let mut answers = Vec::new();
        let mut ffmpeg = Ffmpeg::default();
        let (ready, called) = std::sync::mpsc::channel();
        assert!(ffmpeg.refresh_async(&session, move |configured| {
            assert!(configured.is_empty());
            ready.send(()).unwrap();
            Some(PathBuf::from("/usr/bin/ffmpeg"))
        }));
        called.recv().unwrap();
        while ffmpeg.update(&mut answers) {
            std::thread::yield_now();
        }
        assert_eq!(ffmpeg.binary(), Some(Path::new("/usr/bin/ffmpeg")));
        assert!(
            matches!(answers.pop(), Some(Answer::FfmpegFound { binary: Some(path) }) if path == Path::new("/usr/bin/ffmpeg"))
        );
        assert!(!ffmpeg.refresh_async(&session, |_| panic!("already checked")));
        assert!(answers.is_empty());

        session.answer(Answer::UsedFfmpegPath {
            path: Path::new("/tools/ffmpeg").to_path_buf(),
        });
        let (ready_again, called_again) = std::sync::mpsc::channel();
        assert!(ffmpeg.refresh_async(&session, move |configured| {
            assert_eq!(configured, "/tools/ffmpeg");
            ready_again.send(()).unwrap();
            Some(PathBuf::from("/tools/ffmpeg"))
        }));
        called_again.recv().unwrap();
        while ffmpeg.update(&mut answers) {
            std::thread::yield_now();
        }
        assert_eq!(ffmpeg.binary(), Some(Path::new("/tools/ffmpeg")));
        assert!(
            matches!(answers.pop(), Some(Answer::FfmpegFound { binary: Some(path) }) if path == Path::new("/tools/ffmpeg"))
        );
    }

    #[test]
    fn reverting_a_setting_while_a_probe_runs_ignores_the_obsolete_result() {
        let mut session = Session::default();
        session.answer(Answer::UsedFfmpegPath {
            path: PathBuf::from("/tools/a"),
        });
        let mut ffmpeg = Ffmpeg::default();
        let mut answers = Vec::new();
        let (ready, called) = std::sync::mpsc::channel();
        assert!(ffmpeg.refresh_async(&session, move |_| {
            ready.send(()).unwrap();
            Some(PathBuf::from("/tools/a"))
        }));
        called.recv().unwrap();
        while ffmpeg.update(&mut answers) {
            std::thread::yield_now();
        }
        assert_eq!(ffmpeg.binary(), Some(Path::new("/tools/a")));
        answers.clear();

        session.answer(Answer::UsedFfmpegPath {
            path: PathBuf::from("/tools/b"),
        });
        let (release, blocked) = std::sync::mpsc::channel();
        let (entered, running) = std::sync::mpsc::channel();
        assert!(ffmpeg.refresh_async(&session, move |_| {
            entered.send(()).unwrap();
            if blocked.recv().is_err() {
                return None;
            }
            Some(PathBuf::from("/tools/b"))
        }));
        running.recv().unwrap();
        session.answer(Answer::UsedFfmpegPath {
            path: PathBuf::from("/tools/a"),
        });
        let (ready_again, called_again) = std::sync::mpsc::channel();
        let restarted = ffmpeg.refresh_async(&session, move |_| {
            ready_again.send(()).unwrap();
            Some(PathBuf::from("/tools/a"))
        });
        release.send(()).unwrap();
        assert!(
            restarted,
            "the current setting must supersede the in-flight probe"
        );
        called_again.recv().unwrap();
        while ffmpeg.update(&mut answers) {
            std::thread::yield_now();
        }
        assert_eq!(ffmpeg.binary(), Some(Path::new("/tools/a")));
        assert!(
            matches!(answers.as_slice(), [Answer::FfmpegFound { binary: Some(path) }]
                if path == Path::new("/tools/a"))
        );
    }

    #[test]
    fn checking_ffmpeg_does_not_run_the_probe_on_the_frame_thread() {
        let session = Session::default();
        let (send, receive) = std::sync::mpsc::channel();
        let mut ffmpeg = Ffmpeg::default();
        ffmpeg.refresh_async(&session, move |_| {
            send.send(std::thread::current().id()).unwrap();
            None
        });
        assert_ne!(receive.recv().unwrap(), std::thread::current().id());
    }

    #[test]
    fn a_new_setting_stops_exports_from_using_the_old_binary_during_the_probe() {
        let session = Session::default();
        let mut ffmpeg = Ffmpeg {
            probe: Probe::Checked {
                configured: "/old/ffmpeg".into(),
                binary: Some(PathBuf::from("/old/ffmpeg")),
            },
            ..Ffmpeg::default()
        };
        assert!(ffmpeg.refresh_async(&session, |_| None));
        assert_eq!(ffmpeg.binary(), None);
    }

    #[test]
    fn a_stopped_ffmpeg_probe_reports_an_error() {
        let (send, receive) = std::sync::mpsc::channel();
        drop(send);
        let mut ffmpeg = Ffmpeg {
            probe: Probe::Checking {
                configured: String::new(),
                work: receive,
            },
            ..Ffmpeg::default()
        };
        let mut answers = Vec::new();
        assert!(!ffmpeg.update(&mut answers));
        assert!(answers.iter().any(
            |answer| matches!(answer, Answer::Failed { why } if why.contains("probe stopped"))
        ));
    }

    #[test]
    fn available_linux_package_managers_give_their_install_commands() {
        for (available, expected) in [
            (&["apt"][..], Some("sudo apt install ffmpeg")),
            (&["dnf"][..], Some("sudo dnf install ffmpeg")),
            (&["pacman"][..], Some("sudo pacman -S ffmpeg")),
            (&["zypper"][..], Some("sudo zypper install ffmpeg")),
            (&["apk"][..], Some("sudo apk add ffmpeg")),
            (&["xbps-install"][..], Some("sudo xbps-install -S ffmpeg")),
            (
                &["emerge"][..],
                Some("sudo emerge --ask media-video/ffmpeg"),
            ),
            (&["dnf", "apt"][..], Some("sudo apt install ffmpeg")),
            (&["other-tool"][..], None),
        ] {
            assert_eq!(
                package_manager(|tool| available.contains(&tool)),
                expected,
                "{available:?}"
            );
        }
    }

    #[test]
    fn linux_package_commands_are_not_offered_on_other_platforms() {
        for platform in [Platform::Windows, Platform::MacOs, Platform::Other] {
            assert_eq!(install_command(platform, |_| true), None, "{platform:?}");
        }
        assert_eq!(
            install_command(Platform::Linux, |tool| tool == "apt"),
            Some("sudo apt install ffmpeg".to_owned())
        );
    }

    #[test]
    fn help_names_the_download_source_or_the_package_command() {
        for (platform, from) in [
            (Platform::Windows, "gyan.dev"),
            (Platform::MacOs, "ffmpeg.martin-riedl.de"),
        ] {
            let shown = help(platform, None);
            assert!(shown.text.contains(from), "{platform:?}");
            assert_eq!(shown.offer, FfmpegOffer::Download, "{platform:?}");
        }
        let command = "sudo apt install ffmpeg".to_owned();
        assert_eq!(
            help(Platform::Linux, Some(command.clone())).offer,
            FfmpegOffer::Command(command)
        );
        assert_eq!(help(Platform::Linux, None).offer, FfmpegOffer::Nothing);
        assert_eq!(help(Platform::Other, None), FfmpegHelp::default());
    }

    #[test]
    fn release_sources_use_the_hosts_platform_and_macs_architecture() {
        let windows = source_for(Platform::Windows, "x86_64").unwrap();
        assert_eq!(
            windows.url(),
            "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip"
        );
        assert_eq!(
            windows
                .checksum_url("https://www.gyan.dev/ffmpeg/builds/ffmpeg-9.zip")
                .unwrap(),
            "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip.sha256"
        );
        assert_eq!(windows.binary_name(), "ffmpeg.exe");

        for (arch, url, checksum) in [
            (
                "aarch64",
                "https://ffmpeg.martin-riedl.de/redirect/latest/macos/arm64/release/ffmpeg.zip",
                "https://ffmpeg.martin-riedl.de/download/macos/arm64/1789931890_9.0.2/ffmpeg.zip.sha256",
            ),
            (
                "x86_64",
                "https://ffmpeg.martin-riedl.de/redirect/latest/macos/amd64/release/ffmpeg.zip",
                "https://ffmpeg.martin-riedl.de/download/macos/amd64/1789931890_9.0.2/ffmpeg.zip.sha256",
            ),
        ] {
            let mac = source_for(Platform::MacOs, arch).unwrap();
            assert_eq!(mac.url(), url);
            let final_url = checksum.strip_suffix(".sha256").unwrap();
            assert_eq!(mac.checksum_url(final_url).unwrap(), checksum);
            assert_eq!(mac.binary_name(), "ffmpeg");
        }
        let mac = source_for(Platform::MacOs, "aarch64").unwrap();
        assert!(
            mac.checksum_url("https://ffmpeg.martin-riedl.de/download/other.zip")
                .unwrap_err()
                .contains("unexpected")
        );
        assert!(source_for(Platform::Linux, "x86_64").is_none());
        assert!(source_for(Platform::Other, "x86_64").is_none());
        assert!(source_for(Platform::MacOs, "armv7").is_none());
    }

    #[test]
    fn checksum_responses_require_a_complete_hex_digest_with_optional_filename() {
        const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        assert_eq!(parse_checksum(DIGEST).unwrap(), DIGEST);
        assert_eq!(
            parse_checksum(&format!("{DIGEST}  ffmpeg.zip\n")).unwrap(),
            DIGEST
        );
        assert!(parse_checksum("").unwrap_err().contains("empty"));
        assert!(
            parse_checksum("0123456789abcdef")
                .unwrap_err()
                .contains("invalid")
        );
        assert!(
            parse_checksum(
                "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdeg ffmpeg.zip"
            )
            .unwrap_err()
            .contains("invalid")
        );
    }

    #[test]
    fn a_verified_ffmpeg_archive_stream_preserves_bytes_and_reports_progress() {
        let mut output = Vec::new();
        let mut progress = Vec::new();
        copy_verified(
            &mut Cursor::new(b"abc"),
            &mut output,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            Some(3),
            512 * 1024 * 1024,
            "ffmpeg",
            || true,
            |share| {
                progress.push(share);
                true
            },
        )
        .unwrap();
        assert_eq!(output, b"abc");
        assert_eq!(progress, [1.0]);
    }

    #[test]
    fn a_disconnected_download_stops_before_reading_the_rest_of_the_archive() {
        let body = vec![b'a'; 128 * 1024];
        let mut reader = Cursor::new(body.as_slice());
        let mut output = Vec::new();
        let error = copy_verified(
            &mut reader,
            &mut output,
            "",
            Some(u64::try_from(body.len()).unwrap()),
            u64::try_from(body.len()).unwrap(),
            "ffmpeg",
            || true,
            |_| false,
        )
        .unwrap_err();
        assert!(error.contains("cancelled"), "{error}");
        assert!(reader.position() < u64::try_from(body.len()).unwrap());
    }

    #[test]
    fn unknown_length_download_checks_cancellation_before_another_read() {
        let body = vec![b'a'; 128 * 1024];
        let mut reader = Cursor::new(body.as_slice());
        let mut checkpoints = 0;
        let error = copy_verified(
            &mut reader,
            &mut io::sink(),
            "",
            None,
            512 * 1024 * 1024,
            "ffmpeg",
            || {
                checkpoints += 1;
                checkpoints == 1
            },
            |_| true,
        )
        .unwrap_err();
        assert!(error.contains("cancelled"), "{error}");
        assert_eq!(reader.position(), 1 << 16);
    }

    #[test]
    fn a_mismatched_or_incomplete_archive_is_refused() {
        let mut output = Vec::new();
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let mismatch = copy_verified(
            &mut Cursor::new(b"abd"),
            &mut output,
            expected,
            Some(3),
            512 * 1024 * 1024,
            "ffmpeg",
            || true,
            |_| true,
        )
        .unwrap_err();
        assert!(mismatch.contains("checksum"), "{mismatch}");

        let incomplete = copy_verified(
            &mut Cursor::new(b"abc"),
            &mut output,
            expected,
            Some(4),
            512 * 1024 * 1024,
            "ffmpeg",
            || true,
            |_| true,
        )
        .unwrap_err();
        assert!(incomplete.contains("incomplete"), "{incomplete}");
    }

    #[test]
    fn an_oversized_ffmpeg_archive_is_refused_while_streaming() {
        let error = copy_verified(
            &mut Cursor::new(b"abc"),
            &mut io::sink(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            Some(3),
            2,
            "ffmpeg",
            || true,
            |_| true,
        )
        .unwrap_err();
        assert!(error.contains("too large"), "{error}");
    }

    #[test]
    fn windows_zip_extracts_only_the_versioned_bin_ffmpeg_exe() {
        let archive = archive(&[
            ("ffmpeg.exe", b"wrong file"),
            ("ffmpeg-9.0.2-essentials_build/bin/ffmpeg.exe", b"MZ ffmpeg"),
            ("ffmpeg-9.0.2-essentials_build/bin/ffplay.exe", b"MZ ffplay"),
        ]);
        let mut output = Vec::new();
        extract_binary(archive, &mut output, Source::Windows).unwrap();
        assert_eq!(output, b"MZ ffmpeg");
    }

    #[test]
    fn mac_zip_extracts_only_the_root_ffmpeg_binary() {
        let archive = archive(&[("docs/ffmpeg", b"wrong"), ("ffmpeg", b"Mach-O ffmpeg")]);
        for source in [Source::MacArm64, Source::MacAmd64] {
            let mut output = Vec::new();
            extract_binary(archive.clone(), &mut output, source).unwrap();
            assert_eq!(output, b"Mach-O ffmpeg");
        }
    }

    #[test]
    fn zip_without_the_required_ffmpeg_entry_is_refused() {
        let archive = archive(&[("readme.txt", b"no executable")]);
        let mut output = Vec::new();
        let error = extract_binary(archive, &mut output, Source::Windows).unwrap_err();
        assert!(error.contains("bin/ffmpeg.exe"), "{error}");
        assert!(output.is_empty());
    }

    #[test]
    fn a_failed_install_removes_both_partials_without_touching_an_old_binary() {
        let disk = Memory::with(&[
            ("/data/ffmpeg/archive.zip.partial", b"incomplete archive"),
            ("/data/ffmpeg/ffmpeg.partial", b"incomplete executable"),
            ("/data/ffmpeg/ffmpeg", b"earlier executable"),
        ]);
        let error = cleanup_partials::<()>(
            Err("checksum mismatch".into()),
            Path::new("/data/ffmpeg/archive.zip.partial"),
            Path::new("/data/ffmpeg/ffmpeg.partial"),
            |path| disk.remove(path),
        )
        .unwrap_err();
        assert_eq!(error, "checksum mismatch");
        assert!(!disk.exists(Path::new("/data/ffmpeg/archive.zip.partial")));
        assert!(!disk.exists(Path::new("/data/ffmpeg/ffmpeg.partial")));
        assert_eq!(
            disk.get("/data/ffmpeg/ffmpeg").as_deref(),
            Some(&b"earlier executable"[..])
        );
    }

    #[test]
    fn invalid_staged_binary_does_not_replace_the_installed_binary() {
        let disk = Memory::with(&[
            ("/data/ffmpeg/ffmpeg", b"earlier executable"),
            ("/data/ffmpeg/ffmpeg.partial", b"invalid executable"),
        ]);
        let result = activate_staged(
            Path::new("/data/ffmpeg/ffmpeg.partial"),
            Path::new("/data/ffmpeg/ffmpeg"),
            "ffmpeg",
            |_| false,
            |from, to| {
                disk.rename(crate::disk::Transfer { from, to })
                    .map_err(|why| why.to_string())
            },
        );
        assert!(result.unwrap_err().contains("could not run"));
        assert_eq!(
            disk.get("/data/ffmpeg/ffmpeg").as_deref(),
            Some(&b"earlier executable"[..])
        );
    }

    #[test]
    fn a_download_worker_reports_failure_and_stops_without_network_access() {
        let (send, receive) = std::sync::mpsc::channel();
        let mut ffmpeg = Ffmpeg {
            install: running(receive),
            ..Ffmpeg::default()
        };
        let mut session = Session::default();
        session.update(charter_session::Action::InstallFfmpeg);
        let mut answers = Vec::new();
        send.send(Progress::Downloaded(0.4)).unwrap();
        assert!(ffmpeg.update(&mut answers));
        send.send(Progress::Finished(Err("checksum mismatch".into())))
            .unwrap();
        assert!(!ffmpeg.update(&mut answers));
        assert!(matches!(ffmpeg.install, Install::Idle));
        for answer in answers {
            session.answer(answer);
        }

        assert!(session.message().unwrap().contains("checksum mismatch"));
    }

    #[test]
    fn superseded_ffmpeg_download_retains_its_worker_until_exit() {
        let (send, receive) = std::sync::mpsc::channel();
        let mut ffmpeg = Ffmpeg {
            install: running(receive),
            ..Ffmpeg::default()
        };
        ffmpeg.cancel();
        assert!(ffmpeg.ticket().is_some());
        ffmpeg.cancel();
        let mut start_answers = Vec::new();
        ffmpeg.start(
            crate::test_support::ticket(),
            Platform::Windows,
            &mut start_answers,
        );
        assert!(
            matches!(start_answers.as_slice(), [Answer::Ffmpeg { result: InstallJob::Failed { why }, .. }] if why.contains("already"))
        );
        send.send(Progress::Downloaded(0.5)).unwrap();
        let mut answers = Vec::new();
        assert!(ffmpeg.update(&mut answers));
        assert!(answers.is_empty());
        drop(send);
        assert!(!ffmpeg.update(&mut answers));
    }

    #[test]
    fn successful_probe_cancels_the_concurrent_installer_without_delivering_its_result() {
        let (probe_send, probe_receive) = std::sync::mpsc::channel();
        let (install_send, install_receive) = std::sync::mpsc::channel();
        let mut ffmpeg = Ffmpeg {
            probe: Probe::Checking {
                configured: "/tools/ffmpeg".into(),
                work: probe_receive,
            },
            install: running(install_receive),
            ..Ffmpeg::default()
        };
        probe_send.send(Some("/tools/ffmpeg".into())).unwrap();
        let mut answers = Vec::new();
        assert!(ffmpeg.update(&mut answers));
        assert!(
            matches!(answers.as_slice(), [Answer::FfmpegFound { binary: Some(path) }] if path == Path::new("/tools/ffmpeg"))
        );
        assert!(matches!(ffmpeg.install, Install::Stopping { .. }));
        install_send
            .send(Progress::Finished(Ok("/data/ffmpeg/ffmpeg".into())))
            .unwrap();
        drop(install_send);
        assert!(!ffmpeg.update(&mut answers));
        assert_eq!(answers.len(), 1);
    }

    #[test]
    fn worker_answers_preserve_progress_before_failure() {
        let (send, receive) = std::sync::mpsc::channel();
        let mut ffmpeg = Ffmpeg {
            install: running(receive),
            ..Ffmpeg::default()
        };
        let mut answers = Vec::new();
        send.send(Progress::Downloaded(0.4)).unwrap();
        assert!(ffmpeg.update(&mut answers));
        assert!(
            matches!(answers.as_slice(), [Answer::Ffmpeg { result: InstallJob::Progress(share), .. }] if (*share - 0.4).abs() < f32::EPSILON)
        );
        send.send(Progress::Finished(Err("checksum mismatch".into())))
            .unwrap();
        assert!(!ffmpeg.update(&mut answers));
        assert!(
            matches!(answers.last(), Some(Answer::Ffmpeg { result: InstallJob::Failed { why }, .. }) if why == "checksum mismatch")
        );
    }

    #[test]
    fn a_download_worker_keeps_the_installed_binary_as_the_setting() {
        let (send, receive) = std::sync::mpsc::channel();
        let mut ffmpeg = Ffmpeg {
            install: running(receive),
            ..Ffmpeg::default()
        };
        let mut session = Session::default();
        session.update(charter_session::Action::InstallFfmpeg);
        let mut answers = Vec::new();
        send.send(Progress::Finished(Ok("/data/ffmpeg/ffmpeg.exe".into())))
            .unwrap();
        assert!(!ffmpeg.update(&mut answers));
        for answer in answers {
            session.answer(answer);
        }
        assert_eq!(session.settings().ffmpeg_path, "/data/ffmpeg/ffmpeg.exe");
        assert!(matches!(ffmpeg.install, Install::Idle));
    }

    #[test]
    fn finishing_a_download_does_not_replace_a_valid_binary_chosen_in_the_meantime() {
        let (send, receive) = std::sync::mpsc::channel();
        let mut ffmpeg = Ffmpeg {
            probe: Probe::Checked {
                configured: "/tools/ffmpeg".into(),
                binary: Some("/tools/ffmpeg".into()),
            },
            install: running(receive),
            ..Ffmpeg::default()
        };
        let mut session = Session::default();
        let mut answers = Vec::new();
        session.answer(Answer::UsedFfmpegPath {
            path: Path::new("/tools/ffmpeg").to_path_buf(),
        });
        send.send(Progress::Finished(Ok("/data/ffmpeg/ffmpeg".into())))
            .unwrap();
        assert!(!ffmpeg.update(&mut answers));
        for answer in answers {
            session.answer(answer);
        }
        assert_eq!(session.settings().ffmpeg_path, "/tools/ffmpeg");
        assert!(matches!(ffmpeg.install, Install::Idle));
    }

    #[test]
    fn download_does_not_start_without_a_data_folder() {
        let mut ffmpeg = Ffmpeg::default();
        let mut session = Session::default();
        let mut answers = Vec::new();
        session.update(charter_session::Action::InstallFfmpeg);
        ffmpeg.start(
            session.ffmpeg_ticket().unwrap(),
            Platform::Windows,
            &mut answers,
        );
        for answer in answers {
            session.answer(answer);
        }
        assert!(session.message().unwrap().contains("no data folder"));
        assert!(matches!(ffmpeg.install, Install::Idle));
    }
}
