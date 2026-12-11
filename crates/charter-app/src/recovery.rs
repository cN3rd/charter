//! Recovery files and dated snapshot copies owned by the native host.

use std::num::NonZeroU32;
use std::path::PathBuf;

use charter_editor::{DeadlineAction, OpenSong, editing::file_name};
use charter_session::{Answer, RecoveryPlan, Session, Settings};

use crate::disk::{self, Disk};
use crate::{is_copy_of, report::chain, stamp};

/// What the host knows about the recovery path.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum RecoveryStatus {
    /// No recovery file is owned by this host.
    #[default]
    Absent,
    /// An intact file can be replaced or removed.
    Recoverable,
    /// An unreadable file may still hold unsaved changes.
    ProtectedUnreadable,
    /// A published or removed path has not passed directory sync.
    DurabilityUncertain,
}

/// Host-owned recovery location and status.
pub(crate) struct Recovery {
    /// The recovery file, when the platform has a data folder.
    path: Option<PathBuf>,
    /// The data folder for default snapshots.
    data_folder: Option<PathBuf>,
    /// State of recovery bytes at the path.
    status: RecoveryStatus,
}

/// Host write results; only successful writes advance the session's deadlines.
struct KeepResult {
    /// Earliest time to request another frame, if any.
    wait: Option<f64>,
    /// Explanation of a failed write or removal, if any.
    failure: Option<String>,
    /// Whether the recovery file passed the platform's supported sync policy.
    autosaved: bool,
    /// Whether the dated snapshot passed the platform's supported sync policy.
    snapshotted: bool,
}

impl Recovery {
    /// Construct recovery storage from the platform's data folder.
    pub(crate) fn new(data_folder: Option<PathBuf>) -> Self {
        Self {
            path: data_folder
                .as_ref()
                .map(|folder| folder.join("recovery.json")),
            data_folder,
            status: RecoveryStatus::Absent,
        }
    }

    /// Keep the current session's recovery and report failures as answers.
    pub(crate) fn keep(
        &mut self,
        session: &mut Session,
        now: f64,
        stamp_at: u64,
        disk: &impl Disk,
        answers: &mut Vec<Answer>,
    ) -> Option<f64> {
        let plan = session.recovery_plan(now)?;
        let generation = plan.generation;
        let revision = plan.revision;
        let result = self.keep_planned(&plan, stamp_at, disk);
        if result.autosaved {
            session.answer(Answer::Autosaved {
                generation,
                revision,
            });
        }
        if result.snapshotted {
            session.answer(Answer::Snapshotted {
                generation,
                revision,
            });
        }
        let (wait, failure) = (result.wait, result.failure);
        if let Some(why) = failure {
            answers.push(Answer::Failed { why });
        }
        wait
    }

    /// Keep a changed song and its snapshots from an immutable session plan.
    fn keep_planned(
        &mut self,
        plan: &RecoveryPlan<'_>,
        stamp_at: u64,
        disk: &impl Disk,
    ) -> KeepResult {
        let mut wait = None;
        let mut failure = None;
        let mut autosaved = false;
        let mut snapshotted = false;
        if plan.dirty {
            match plan.autosave {
                DeadlineAction::Idle => {}
                DeadlineAction::Wait(seconds) => wait = Some(seconds),
                DeadlineAction::Write => {
                    let result = plan
                        .open
                        .autosave()
                        .map_err(|error| error.to_string())
                        .and_then(|bytes| self.write_autosave(disk, &bytes));
                    match result {
                        Ok(()) => autosaved = true,
                        Err(why) => failure = Some(format!("Autosave failed: {why}")),
                    }
                }
            }
        } else if let Err(why) = self.drop(disk) {
            failure = Some(format!("Removing autosave failed: {why}"));
        }
        match plan.snapshot {
            DeadlineAction::Idle => {}
            DeadlineAction::Wait(seconds) => {
                wait = Some(wait.map_or(seconds, |earlier: f64| earlier.min(seconds)));
            }
            DeadlineAction::Write => {
                if let Some((name, folders)) = self.snapshot_folders(plan.open, plan.settings) {
                    let result = plan
                        .open
                        .song
                        .document()
                        .to_json()
                        .map_err(|error| error.to_string())
                        .and_then(|bytes| {
                            Self::snapshot(
                                disk,
                                &name,
                                &bytes,
                                &folders,
                                plan.settings.snapshots_kept.into(),
                                stamp_at,
                            )
                        });
                    match result {
                        Ok(()) => snapshotted = true,
                        Err(why) => {
                            let message = format!("Snapshot failed: {why}");
                            if let Some(previous) = &mut failure {
                                previous.push('\n');
                                previous.push_str(&message);
                            } else {
                                failure = Some(message);
                            }
                        }
                    }
                }
            }
        }
        KeepResult {
            wait,
            failure,
            autosaved,
            snapshotted,
        }
    }

    /// Write the current recovery file, if the platform supplied its path.
    fn write_autosave(&mut self, disk: &impl Disk, bytes: &[u8]) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Err("there is no folder to keep it in".to_owned());
        };
        if matches!(
            self.status,
            RecoveryStatus::ProtectedUnreadable | RecoveryStatus::DurabilityUncertain
        ) {
            return Err(format!(
                "{} may contain unsaved changes; check recovery before saving another recovery",
                path.display()
            ));
        }
        let written = path
            .parent()
            .map_or(Ok(()), |folder| disk.make_folder(folder))
            .and_then(|()| disk::write_whole(disk, path, bytes));
        if written.as_ref().is_err_and(disk::was_published) {
            self.status = RecoveryStatus::DurabilityUncertain;
        } else if disk.exists(path) {
            self.status = RecoveryStatus::Recoverable;
        }
        written.map_err(|error| format!("{}: {}", path.display(), chain(&error)))?;
        self.status = RecoveryStatus::Recoverable;
        Ok(())
    }

    /// Drop this run's recovery file after saving or discarding the changes.
    pub(crate) fn drop(&mut self, disk: &impl Disk) -> Result<(), String> {
        if self.status == RecoveryStatus::DurabilityUncertain {
            return Err(
                "recovery durability is uncertain; check recovery before removing it".into(),
            );
        }
        if matches!(self.status, RecoveryStatus::Recoverable) {
            if let Some(path) = &self.path {
                match disk.remove(path) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => {
                        return Err(format!("{}: {}", path.display(), chain(&error)));
                    }
                }
                disk.sync_parent(path).map_err(|error| {
                    self.status = RecoveryStatus::DurabilityUncertain;
                    format!(
                        "{} was removed, but its directory could not be synced; durability is uncertain: {}",
                        path.display(),
                        chain(&error)
                    )
                })?;
            }
            self.status = RecoveryStatus::Absent;
        }
        Ok(())
    }

    /// Read and parse a previous run's file, or set aside one that cannot be parsed.
    pub(crate) fn recover(
        &mut self,
        disk: &impl Disk,
        plugins: &'static [&'static dyn charter_core::RulesetPlugin],
    ) -> Result<Option<charter_editor::recovery::Kept>, String> {
        let Some(path) = &self.path else {
            return Ok(None);
        };
        match disk.read(path) {
            Ok(bytes) => match charter_editor::recovery::read(&bytes, plugins) {
                Ok(saved) => {
                    self.status = RecoveryStatus::Recoverable;
                    Ok(Some(saved))
                }
                Err(error) => {
                    let aside = path.with_file_name(charter_editor::recovery::UNREADABLE_AUTOSAVE);
                    if disk.exists(&aside) {
                        self.status = RecoveryStatus::ProtectedUnreadable;
                        return Err(format!(
                            "Unsaved changes from last time could not be restored: {error}. \
                             {} remains in place because {} already exists",
                            path.display(),
                            aside.display()
                        ));
                    }
                    // ponytail: exists-then-rename is not atomic against another process; use an
                    // exclusive no-replace rename if concurrent hosts ever share this data folder.
                    let moved = disk.rename(disk::Transfer {
                        from: path,
                        to: &aside,
                    });
                    match moved {
                        Ok(()) => {
                            self.status = RecoveryStatus::Absent;
                            if let Err(why) = disk.sync_parent(&aside) {
                                self.status = RecoveryStatus::DurabilityUncertain;
                                return Err(format!(
                                    "Unsaved changes from last time could not be restored: {error}. \
                                     {} was moved to {}, but its directory could not be synced; \
                                     durability is uncertain: {}",
                                    path.display(),
                                    aside.display(),
                                    chain(&why)
                                ));
                            }
                            Err(format!(
                                "Unsaved changes from last time could not be restored: {error}. The file is \
                                 kept as {} in the data folder Settings > Autosave names.",
                                charter_editor::recovery::UNREADABLE_AUTOSAVE
                            ))
                        }
                        Err(why) => {
                            self.status = RecoveryStatus::ProtectedUnreadable;
                            Err(format!(
                                "Unsaved changes from last time could not be restored: {error}. \
                                 {} remains at its original path; moving it aside failed: {}",
                                path.display(),
                                chain(&why)
                            ))
                        }
                    }
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                self.status = RecoveryStatus::Absent;
                Ok(None)
            }
            Err(error) => {
                self.status = RecoveryStatus::ProtectedUnreadable;
                Err(format!("{} did not open: {error}", path.display()))
            }
        }
    }

    /// Snapshot destinations for the current song, if any are available.
    fn snapshot_folders(
        &self,
        open: &OpenSong,
        settings: &Settings,
    ) -> Option<(String, Vec<PathBuf>)> {
        let mut name = file_name(open.path.as_deref(), &open.song);
        if let Some(bare) = name.strip_suffix(".json") {
            name.truncate(bare.len());
        }
        let mut folders = Vec::new();
        if settings.snapshots_in_folder {
            folders.extend(
                settings
                    .snapshot_folder
                    .as_ref()
                    .map(|folder| folder.join(&name))
                    .or_else(|| {
                        self.data_folder
                            .as_ref()
                            .map(|data| data.join("snapshots").join(&name))
                    }),
            );
        }
        if settings.snapshots_beside_song {
            folders.extend(
                open.path
                    .as_ref()
                    .and_then(|path| path.parent())
                    .map(|folder| folder.join("autosaves")),
            );
        }
        (!folders.is_empty()).then_some((name, folders))
    }

    /// Write dated chart copies and prune older copies in each destination.
    fn snapshot(
        disk: &impl Disk,
        name: &str,
        bytes: &[u8],
        folders: &[PathBuf],
        kept: NonZeroU32,
        now: u64,
    ) -> Result<(), String> {
        let file = format!("{name} {}.json", stamp(now));
        let mut failed = Vec::new();
        for folder in folders {
            let written = disk
                .make_folder(folder)
                .and_then(|()| disk::write_whole(disk, &folder.join(&file), bytes));
            if let Err(error) = written {
                failed.push(format!("{}: {}", folder.display(), chain(&error)));
                continue;
            }
            let listed = match disk.list(folder) {
                Ok(listed) => listed,
                Err(error) => {
                    failed.push(format!(
                        "{}: snapshot listing failed: {}",
                        folder.display(),
                        chain(&error)
                    ));
                    continue;
                }
            };
            let mut copies: Vec<PathBuf> = listed
                .into_iter()
                .filter(|path| {
                    path.file_name()
                        .and_then(|file_name| file_name.to_str())
                        .is_some_and(|candidate| is_copy_of(candidate, name))
                })
                .collect();
            copies.sort();
            let extra = copies
                .len()
                .saturating_sub(usize::try_from(kept.get()).unwrap_or(usize::MAX));
            let mut pruned = false;
            for old in copies.iter().take(extra) {
                match disk.remove(old) {
                    Ok(()) => pruned = true,
                    Err(error) => {
                        failed.push(format!("{}: {}", old.display(), chain(&error)));
                    }
                }
            }
            if pruned && let Err(error) = disk.sync_parent(&folder.join(&file)) {
                failed.push(format!(
                    "{}: snapshot pruning durability is uncertain: {}",
                    folder.display(),
                    chain(&error)
                ));
            }
        }
        if failed.is_empty() {
            Ok(())
        } else {
            Err(failed.join("\n"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::memory::Memory;
    use charter_core::RulesetPlugin;
    use std::num::NonZeroU32;
    use std::path::Path;

    impl Recovery {
        /// Drive production write decisions with an in-memory song and clock.
        fn keep_open(
            &mut self,
            open: &mut OpenSong,
            settings: &Settings,
            now: f64,
            stamp_at: u64,
            disk: &impl Disk,
        ) -> (Option<f64>, Option<String>) {
            let revision = open.song.revision();
            let dirty = open.song.is_modified()
                || open
                    .artwork
                    .current
                    .as_ref()
                    .and_then(charter_editor::artwork::Artwork::unsaved)
                    .is_some();
            let autosave = if dirty {
                open.edits.check(now, revision, settings.autosave_after())
            } else {
                open.edits.forget();
                DeadlineAction::Idle
            };
            let snapshot = open
                .snapshots
                .check(now, revision, settings.snapshot_after());
            let result = self.keep_planned(
                &RecoveryPlan {
                    open,
                    settings,
                    dirty,
                    autosave,
                    snapshot,
                    revision,
                    generation: 0,
                },
                stamp_at,
                disk,
            );
            if result.autosaved {
                open.edits.wrote(revision);
            }
            if result.snapshotted {
                open.snapshots.wrote(revision);
            }
            (result.wait, result.failure)
        }
    }

    const PLUGINS: &[&dyn RulesetPlugin] = &[&charter_stepmania::Plugin];

    fn edited(path: Option<&str>) -> OpenSong {
        let mut open = OpenSong::new(
            charter_editor::Song::new(charter_stepmania::demo::song(), PLUGINS),
            path.map(PathBuf::from),
            None,
        );
        open.song.set_song_facts("Four", "charter").unwrap();
        open
    }

    fn keep(
        recovery: &mut Recovery,
        open: &mut OpenSong,
        artwork: Option<&[u8]>,
        settings: &Settings,
        at: f64,
        disk: &Memory,
    ) -> (Option<f64>, Option<String>) {
        if let Some(bytes) = artwork {
            open.artwork.current = Some(charter_editor::artwork::Artwork::taken(
                "cover.png".into(),
                None,
                bytes.to_vec(),
                open.song.history_mark(),
            ));
        }

        recovery.keep_open(open, settings, at, 0, disk)
    }

    #[test]
    fn session_recovery_waits_for_edits_and_pauses_while_leaving() {
        let mut session = Session::new(PLUGINS);
        session.answer(Answer::OpenedDemo);
        let disk = Memory::default();
        let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
        let mut answers = Vec::new();

        assert_eq!(
            recovery.keep(&mut session, 1.0, 0, &disk, &mut answers),
            None
        );
        let metadata = charter_core::Metadata {
            title: "After".to_owned(),
            ..session
                .song()
                .unwrap()
                .document()
                .document()
                .metadata
                .clone()
        };
        session.update(charter_session::Action::SetMetadata(Box::new(metadata)));
        assert_eq!(
            recovery.keep(&mut session, 2.0, 0, &disk, &mut answers),
            Some(30.0)
        );
        session.update(charter_session::Action::CloseSent);
        assert_eq!(
            recovery.keep(&mut session, 40.0, 0, &disk, &mut answers),
            None
        );
        assert!(!disk.exists(Path::new("/data/recovery.json")));
        let mut resumed = Session::new(PLUGINS);
        resumed.answer(Answer::OpenedDemo);
        let resumed_metadata = charter_core::Metadata {
            title: "After".to_owned(),
            ..resumed
                .song()
                .unwrap()
                .document()
                .document()
                .metadata
                .clone()
        };
        resumed.update(charter_session::Action::SetMetadata(Box::new(
            resumed_metadata,
        )));
        assert_eq!(
            recovery.keep(&mut resumed, 2.0, 0, &disk, &mut answers),
            Some(30.0)
        );
        assert_eq!(
            recovery.keep(&mut resumed, 40.0, 0, &disk, &mut answers),
            None
        );
        assert!(disk.exists(Path::new("/data/recovery.json")));
        assert!(answers.is_empty());
    }

    #[test]
    fn session_recovery_emits_failed_answer_when_autosave_has_no_folder() {
        let mut session = Session::new(PLUGINS);
        session.answer(Answer::OpenedDemo);
        let metadata = charter_core::Metadata {
            title: "Changed".to_owned(),
            ..session
                .song()
                .unwrap()
                .document()
                .document()
                .metadata
                .clone()
        };
        session.update(charter_session::Action::SetMetadata(Box::new(metadata)));
        let mut recovery = Recovery::new(None);
        let mut answers = Vec::new();
        let disk = Memory::default();

        assert_eq!(
            recovery.keep(&mut session, 0.0, 0, &disk, &mut answers),
            Some(30.0)
        );
        assert_eq!(
            recovery.keep(&mut session, 30.0, 0, &disk, &mut answers),
            None
        );
        assert!(
            matches!(answers.as_slice(), [Answer::Failed { why }] if why == "Autosave failed: there is no folder to keep it in")
        );
    }

    #[test]
    fn an_edited_song_waits_then_keeps_its_recovery_file() {
        let mut open = OpenSong::new(
            charter_editor::Song::new(charter_stepmania::demo::song(), &[]),
            None,
            None,
        );
        open.song.mark_unsaved();
        let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
        let disk = Memory::default();
        let settings = Settings::default();
        assert_eq!(
            recovery.keep_open(&mut open, &settings, 1.0, 0, &disk).0,
            Some(30.0)
        );
        assert_eq!(
            recovery.keep_open(&mut open, &settings, 31.0, 0, &disk).1,
            None
        );
        assert!(disk.exists(Path::new("/data/recovery.json")));
    }

    #[test]
    fn snapshot_waits_for_a_change_and_copies_both_destinations_only_once() {
        let disk = Memory::default();
        let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
        let settings = Settings {
            autosave: false,
            snapshots_in_folder: true,
            snapshots_beside_song: true,
            snapshot_minutes: 2_u32.into(),
            ..Settings::default()
        };
        let mut open = OpenSong::new(
            charter_editor::Song::new(charter_stepmania::demo::song(), PLUGINS),
            Some(PathBuf::from("/songs/Four/Four.json")),
            None,
        );
        assert_eq!(
            keep(&mut recovery, &mut open, None, &settings, 0.0, &disk).0,
            None
        );
        assert_eq!(
            keep(&mut recovery, &mut open, None, &settings, 500.0, &disk).0,
            None
        );
        open.song.set_song_facts("Four", "charter").unwrap();
        assert_eq!(
            keep(&mut recovery, &mut open, None, &settings, 501.0, &disk).0,
            Some(120.0)
        );
        assert!(!disk.exists(Path::new(
            "/data/snapshots/Four/Four 1970-01-01 00.00.00 UTC.json"
        )));
        assert_eq!(
            keep(&mut recovery, &mut open, None, &settings, 600.0, &disk).0,
            Some(21.0)
        );
        assert_eq!(
            keep(&mut recovery, &mut open, None, &settings, 622.0, &disk).1,
            None
        );
        assert!(disk.exists(Path::new(
            "/data/snapshots/Four/Four 1970-01-01 00.00.00 UTC.json"
        )));
        assert!(disk.exists(Path::new(
            "/songs/Four/autosaves/Four 1970-01-01 00.00.00 UTC.json"
        )));
        assert_eq!(
            keep(&mut recovery, &mut open, None, &settings, 900.0, &disk).0,
            None
        );
        assert_eq!(
            disk.list(Path::new("/data/snapshots/Four")).unwrap().len(),
            1
        );
    }

    #[test]
    fn custom_snapshot_folder_stays_inside_the_sanitized_song_name() {
        let settings = Settings {
            autosave: false,
            snapshots_in_folder: true,
            snapshots_beside_song: true,
            snapshot_folder: Some(PathBuf::from("/backups")),
            snapshot_minutes: 1_u32.into(),
            ..Settings::default()
        };
        for title in ["../../escaped/x", "/etc/passwd", "..", "Re: Zero?"] {
            let mut recovery = Recovery::new(None);
            let disk = Memory::default();
            let mut open = OpenSong::new(
                charter_editor::Song::new(charter_stepmania::demo::song(), PLUGINS),
                None,
                None,
            );
            open.song.set_song_facts(title, "charter").unwrap();
            assert_eq!(
                keep(&mut recovery, &mut open, None, &settings, 101.0, &disk).0,
                Some(60.0)
            );
            keep(&mut recovery, &mut open, None, &settings, 500.0, &disk);
            let (name, folders) = recovery.snapshot_folders(&open, &settings).unwrap();
            assert_eq!(folders, [PathBuf::from("/backups").join(&name)]);
            assert!(
                matches!(
                    Path::new(&name).components().collect::<Vec<_>>().as_slice(),
                    [std::path::Component::Normal(_)]
                ),
                "{title:?} named {name:?}"
            );
            assert!(!name.contains(['\\', ':', '*', '?', '"', '<', '>', '|']));
            assert!(disk.exists(&folders[0].join(format!("{name} 1970-01-01 00.00.00 UTC.json"))));
        }
    }

    #[test]
    fn missing_snapshot_folder_does_not_consume_the_revision() {
        let disk = Memory::default();
        let mut recovery = Recovery::new(None);
        let mut open = edited(Some("four.json"));
        let settings = Settings {
            autosave: false,
            snapshots_in_folder: true,
            snapshot_minutes: 1_u32.into(),
            ..Settings::default()
        };
        keep(&mut recovery, &mut open, None, &settings, 1.0, &disk);
        keep(&mut recovery, &mut open, None, &settings, 70.0, &disk);
        assert!(disk.files.borrow().is_empty());
        recovery.data_folder = Some(PathBuf::from("/data"));
        assert_eq!(
            keep(&mut recovery, &mut open, None, &settings, 71.0, &disk).0,
            Some(60.0)
        );
        keep(&mut recovery, &mut open, None, &settings, 133.0, &disk);
        assert!(disk.exists(Path::new(
            "/data/snapshots/four/four 1970-01-01 00.00.00 UTC.json"
        )));
    }

    #[test]
    fn failed_snapshot_reports_folder_and_retries_after_the_wait() {
        let folder = PathBuf::from("/songs/autosaves");
        let disk = Memory {
            unwritable: vec![folder.join("four 1970-01-01 00.00.00 UTC.json.partial")],
            ..Memory::default()
        };
        let settings = Settings {
            autosave: false,
            snapshots_beside_song: true,
            snapshot_minutes: 1_u32.into(),
            ..Settings::default()
        };
        let mut open = edited(Some("/songs/four.json"));
        let mut recovery = Recovery::new(None);
        keep(&mut recovery, &mut open, None, &settings, 1.0, &disk);
        let (_, failure) = keep(&mut recovery, &mut open, None, &settings, 70.0, &disk);
        assert!(failure.unwrap().contains("/songs/autosaves"));
        assert_eq!(
            keep(&mut recovery, &mut open, None, &settings, 71.0, &disk).0,
            Some(60.0)
        );
        assert!(
            keep(&mut recovery, &mut open, None, &settings, 133.0, &disk)
                .1
                .is_some()
        );
    }

    #[test]
    fn simultaneous_autosave_and_snapshot_failures_both_reach_the_user() {
        let disk = Memory {
            unwritable: vec![
                PathBuf::from("/data/recovery.json.partial"),
                PathBuf::from("/songs/autosaves/four 1970-01-01 00.00.00 UTC.json.partial"),
            ],
            ..Memory::default()
        };
        let settings = Settings {
            snapshots_beside_song: true,
            snapshot_minutes: 1_u32.into(),
            ..Settings::default()
        };
        let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
        let mut open = edited(Some("/songs/four.json"));
        keep(&mut recovery, &mut open, None, &settings, 1.0, &disk);
        let (_, failure) = keep(&mut recovery, &mut open, None, &settings, 70.0, &disk);
        let failure = failure.unwrap();
        assert!(failure.contains("Autosave failed"), "{failure}");
        assert!(failure.contains("Snapshot failed"), "{failure}");
    }

    #[test]
    fn snapshot_reports_every_failed_destination() {
        let disk = Memory {
            uncreatable: vec![PathBuf::from("/one"), PathBuf::from("/two")],
            ..Memory::default()
        };
        let why = Recovery::snapshot(
            &disk,
            "Song",
            b"now",
            &[PathBuf::from("/one"), PathBuf::from("/two")],
            NonZeroU32::new(1).unwrap(),
            0,
        )
        .unwrap_err();
        assert!(why.contains("/one"), "{why}");
        assert!(why.contains("/two"), "{why}");
    }

    #[test]
    fn autosave_respects_delay_and_disabled_setting() {
        let disk = Memory::default();
        let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
        let mut open = edited(Some("four.json"));
        open.song
            .toggle(
                charter_core::Tick::new(1),
                charter_core::LaneIndex::new(3),
                charter_core::Kind::Tap,
            )
            .unwrap();
        let settings = Settings {
            autosave_seconds: 10_u32.into(),
            ..Settings::default()
        };
        assert_eq!(
            keep(&mut recovery, &mut open, None, &settings, 1.0, &disk).0,
            Some(10.0)
        );
        assert_eq!(
            keep(&mut recovery, &mut open, None, &settings, 10.5, &disk).0,
            Some(0.5)
        );
        assert!(!disk.exists(Path::new("/data/recovery.json")));
        keep(&mut recovery, &mut open, None, &settings, 11.5, &disk);
        let saved = disk.read(Path::new("/data/recovery.json")).unwrap();
        let kept = charter_editor::recovery::read(&saved, PLUGINS).unwrap();
        assert_eq!(kept.path.as_deref(), Some(Path::new("four.json")));
        assert_eq!(kept.song.document().document().metadata.title, "Four");
        assert!(
            kept.song
                .starts_at(charter_core::Tick::new(1), charter_core::LaneIndex::new(3))
        );
        assert_eq!(
            keep(&mut recovery, &mut open, None, &settings, 90.0, &disk).0,
            None
        );
        let mut disabled = edited(None);
        let off = Settings {
            autosave: false,
            ..settings
        };
        keep(&mut recovery, &mut disabled, None, &off, 120.0, &disk);
        assert_eq!(
            disabled.edits.check(130.0, disabled.song.revision(), None),
            DeadlineAction::Idle
        );
        assert_eq!(disk.read(Path::new("/data/recovery.json")).unwrap(), saved);
    }

    #[test]
    fn saving_or_undoing_to_unmodified_drops_a_kept_autosave() {
        for saved in [true, false] {
            let disk = Memory::default();
            let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
            let mut open = edited(None);
            let settings = Settings::default();
            keep(&mut recovery, &mut open, None, &settings, 1.0, &disk);
            keep(&mut recovery, &mut open, None, &settings, 32.0, &disk);
            assert!(disk.exists(Path::new("/data/recovery.json")));
            if saved {
                open.song.mark_saved();
            } else {
                open.song.undo().unwrap();
            }
            keep(&mut recovery, &mut open, None, &settings, 33.0, &disk);
            assert!(!disk.exists(Path::new("/data/recovery.json")));
            recovery.drop(&disk).unwrap();
            assert_eq!(recovery.status, RecoveryStatus::Absent);
        }
    }

    #[test]
    fn failed_autosave_reports_why_and_retries_without_losing_the_edit() {
        let disk = Memory {
            unwritable: vec![PathBuf::from("/data/recovery.json.partial")],
            ..Memory::default()
        };
        let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
        let mut open = edited(None);
        let settings = Settings::default();
        keep(&mut recovery, &mut open, None, &settings, 1.0, &disk);
        let (_, failure) = keep(&mut recovery, &mut open, None, &settings, 32.0, &disk);
        assert!(
            failure
                .unwrap()
                .starts_with("Autosave failed: /data/recovery.json: ")
        );
        assert_eq!(
            keep(&mut recovery, &mut open, None, &settings, 33.0, &disk).0,
            Some(30.0)
        );
        assert!(
            keep(&mut recovery, &mut open, None, &settings, 64.0, &disk)
                .1
                .is_some()
        );
        assert_eq!(recovery.status, RecoveryStatus::Absent);
    }

    #[test]
    fn changing_unsaved_artwork_writes_again_even_without_a_song_edit() {
        let disk = Memory::default();
        let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
        let mut open = OpenSong::new(
            charter_editor::Song::new(charter_stepmania::demo::song(), PLUGINS),
            None,
            None,
        );
        let settings = Settings::default();
        keep(
            &mut recovery,
            &mut open,
            Some(b"one"),
            &settings,
            100.0,
            &disk,
        );
        keep(
            &mut recovery,
            &mut open,
            Some(b"one"),
            &settings,
            131.0,
            &disk,
        );
        let saved = disk.read(Path::new("/data/recovery.json")).unwrap();
        assert_eq!(
            charter_editor::recovery::read(&saved, PLUGINS)
                .unwrap()
                .artwork
                .as_deref(),
            Some(&b"one"[..])
        );
        open.edits.retry();
        keep(
            &mut recovery,
            &mut open,
            Some(b"two"),
            &settings,
            140.0,
            &disk,
        );
        keep(
            &mut recovery,
            &mut open,
            Some(b"two"),
            &settings,
            171.0,
            &disk,
        );
        let updated = disk.read(Path::new("/data/recovery.json")).unwrap();
        assert_eq!(
            charter_editor::recovery::read(&updated, PLUGINS)
                .unwrap()
                .artwork
                .as_deref(),
            Some(&b"two"[..])
        );
    }

    #[test]
    fn startup_offers_valid_recovery_and_sets_aside_damaged_content() {
        let open = edited(Some("four.json"));
        let bytes = open.autosave().unwrap();
        let disk = Memory::with(&[("/data/recovery.json", &bytes)]);
        let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
        let kept = recovery.recover(&disk, PLUGINS).unwrap().unwrap();
        assert_eq!(kept.path.as_deref(), Some(Path::new("four.json")));
        assert_eq!(recovery.status, RecoveryStatus::Recoverable);
        recovery.drop(&disk).unwrap();
        assert!(!disk.exists(Path::new("/data/recovery.json")));

        let damaged_disk = Memory::with(&[("/data/recovery.json", b"{ damaged")]);
        assert!(
            recovery
                .recover(&damaged_disk, PLUGINS)
                .unwrap_err()
                .contains("could not be restored")
        );
        assert_eq!(recovery.status, RecoveryStatus::Absent);
        assert!(!damaged_disk.exists(Path::new("/data/recovery.json")));
        assert_eq!(
            damaged_disk
                .read(Path::new("/data/recovery-unreadable.json"))
                .unwrap(),
            b"{ damaged"
        );
        recovery.drop(&damaged_disk).unwrap();
        assert!(!damaged_disk.exists(Path::new("/data/recovery.json")));
        assert_eq!(
            damaged_disk
                .read(Path::new("/data/recovery-unreadable.json"))
                .unwrap(),
            b"{ damaged"
        );
    }

    #[test]
    fn failed_removal_does_not_forget_a_kept_autosave() {
        let disk = Memory {
            unremovable: vec![PathBuf::from("/data/recovery.json")],
            ..Memory::with(&[("/data/recovery.json", b"saved")])
        };
        let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
        recovery.status = RecoveryStatus::Recoverable;
        assert!(recovery.drop(&disk).is_err());
        assert_eq!(recovery.status, RecoveryStatus::Recoverable);
        assert!(disk.exists(Path::new("/data/recovery.json")));
    }

    #[test]
    fn session_plan_reports_failed_removal_without_forgetting_kept_bytes() {
        let disk = Memory {
            unremovable: vec![PathBuf::from("/data/recovery.json")],
            ..Memory::with(&[("/data/recovery.json", b"saved")])
        };
        let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
        recovery.status = RecoveryStatus::Recoverable;
        let mut session = Session::new(PLUGINS);
        session.answer(Answer::OpenedDemo);
        let mut answers = Vec::new();
        recovery.keep(&mut session, 1.0, 0, &disk, &mut answers);
        assert!(
            matches!(answers.as_slice(), [Answer::Failed { why }] if why.contains("remove failed"))
        );
        assert_eq!(recovery.status, RecoveryStatus::Recoverable);
        assert!(disk.exists(Path::new("/data/recovery.json")));
    }

    #[test]
    fn failed_directory_flush_does_not_claim_autosave_removal_survives_restart() {
        let disk = Memory {
            unsyncable_parent: vec![PathBuf::from("/data/recovery.json")],
            ..Memory::with(&[("/data/recovery.json", b"saved")])
        };
        let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
        recovery.status = RecoveryStatus::Recoverable;
        assert!(recovery.drop(&disk).is_err());
        assert_eq!(recovery.status, RecoveryStatus::DurabilityUncertain);
        assert!(
            recovery.drop(&disk).is_err(),
            "uncertain durability persists"
        );
    }

    #[test]
    fn uncertain_removal_blocks_a_new_autosave_until_recovery_is_checked() {
        let disk = Memory {
            unsyncable_parent: vec![PathBuf::from("/data/recovery.json")],
            ..Memory::with(&[("/data/recovery.json", b"saved")])
        };
        let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
        recovery.status = RecoveryStatus::Recoverable;
        assert!(recovery.drop(&disk).is_err());
        assert!(recovery.write_autosave(&disk, b"new song").is_err());
        assert!(!disk.exists(Path::new("/data/recovery.json")));
    }

    #[test]
    fn uncertain_autosave_publication_blocks_another_write() {
        let disk = Memory {
            unsyncable_parent: vec![PathBuf::from("/data/recovery.json")],
            ..Memory::default()
        };
        let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
        assert!(recovery.write_autosave(&disk, b"unsaved").is_err());
        assert_eq!(recovery.status, RecoveryStatus::DurabilityUncertain);
        assert!(recovery.write_autosave(&disk, b"another song").is_err());
        assert_eq!(
            disk.get("/data/recovery.json").as_deref(),
            Some(&b"unsaved"[..])
        );
    }

    #[test]
    fn failed_quarantine_directory_flush_reports_uncertain_persistence() {
        let disk = Memory {
            unsyncable_parent: vec![PathBuf::from("/data/recovery-unreadable.json")],
            ..Memory::with(&[("/data/recovery.json", b"{ damaged")])
        };
        let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
        let why = recovery.recover(&disk, PLUGINS).unwrap_err();
        assert!(why.contains("durability is uncertain"), "{why}");
    }

    #[test]
    fn failed_quarantine_does_not_claim_to_have_kept_the_damaged_bytes_elsewhere() {
        let disk = Memory {
            stuck: true,
            ..Memory::with(&[("/data/recovery.json", b"{ damaged")])
        };
        let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
        let why = recovery.recover(&disk, PLUGINS).unwrap_err();
        assert!(why.contains("move failed"), "{why}");
        assert!(!why.contains("kept as recovery-unreadable.json"), "{why}");
        assert!(disk.exists(Path::new("/data/recovery.json")));
        assert_eq!(recovery.status, RecoveryStatus::ProtectedUnreadable);
        recovery.drop(&disk).unwrap();
        assert!(disk.exists(Path::new("/data/recovery.json")));
        assert!(recovery.write_autosave(&disk, b"new song").is_err());
        assert_eq!(
            disk.get("/data/recovery.json").as_deref(),
            Some(&b"{ damaged"[..])
        );
    }

    #[test]
    fn quarantine_does_not_replace_an_earlier_unreadable_autosave() {
        let disk = Memory::with(&[
            ("/data/recovery.json", b"{ new damage"),
            ("/data/recovery-unreadable.json", b"{ older damage"),
        ]);
        let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
        let why = recovery.recover(&disk, PLUGINS).unwrap_err();
        assert!(why.contains("already"), "{why}");
        assert_eq!(
            disk.get("/data/recovery-unreadable.json").as_deref(),
            Some(&b"{ older damage"[..])
        );
        assert_eq!(
            disk.get("/data/recovery.json").as_deref(),
            Some(&b"{ new damage"[..])
        );
        assert_eq!(recovery.status, RecoveryStatus::ProtectedUnreadable);
        recovery.drop(&disk).unwrap();
        assert!(disk.exists(Path::new("/data/recovery.json")));
        assert!(recovery.write_autosave(&disk, b"new song").is_err());
        assert_eq!(
            disk.get("/data/recovery.json").as_deref(),
            Some(&b"{ new damage"[..])
        );
    }

    #[test]
    fn failed_pruning_is_reported_instead_of_marking_the_snapshot_done() {
        let folder = PathBuf::from("/snaps/Song");
        let disk = Memory {
            unremovable: vec![folder.join("Song 2026-01-01 00.00.00 UTC.json")],
            ..Memory::with(&[
                ("/snaps/Song/Song 2026-01-01 00.00.00 UTC.json", b"old"),
                ("/snaps/Song/Song 2026-01-02 00.00.00 UTC.json", b"newer"),
            ])
        };
        let why = Recovery::snapshot(
            &disk,
            "Song",
            b"now",
            &[folder],
            NonZeroU32::new(2).unwrap(),
            1_790_142_012,
        )
        .unwrap_err();
        assert!(why.contains("remove failed"), "{why}");
    }

    #[test]
    fn missing_unreadable_or_unlocated_recovery_is_reported_as_before() {
        let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
        assert!(
            recovery
                .recover(&Memory::default(), PLUGINS)
                .unwrap()
                .is_none()
        );
        let disk = Memory {
            unreadable: vec![PathBuf::from("/data/recovery.json")],
            ..Memory::with(&[("/data/recovery.json", b"kept")])
        };
        let failure = recovery.recover(&disk, PLUGINS).unwrap_err();
        assert!(failure.contains("recovery.json") && failure.contains("access denied"));
        assert!(recovery.write_autosave(&disk, b"new song").is_err());
        assert_eq!(
            disk.files
                .borrow()
                .get(Path::new("/data/recovery.json"))
                .map(Vec::as_slice),
            Some(&b"kept"[..])
        );
        let mut unlocated = Recovery::new(None);
        assert!(unlocated.recover(&disk, PLUGINS).unwrap().is_none());
        let mut open = edited(None);
        let settings = Settings::default();
        keep(&mut unlocated, &mut open, None, &settings, 1.0, &disk);
        assert_eq!(
            keep(&mut unlocated, &mut open, None, &settings, 32.0, &disk)
                .1
                .as_deref(),
            Some("Autosave failed: there is no folder to keep it in")
        );
    }

    #[test]
    fn stuck_move_preserves_previous_recovery_and_snapshot_pruning_ignores_other_files() {
        let disk = Memory {
            stuck: true,
            ..Memory::with(&[("/data/recovery.json", b"older changes")])
        };
        let mut recovery = Recovery::new(Some(PathBuf::from("/data")));
        assert!(
            recovery
                .write_autosave(&disk, b"new changes")
                .unwrap_err()
                .contains("move failed")
        );
        assert_eq!(
            disk.read(Path::new("/data/recovery.json")).unwrap(),
            b"older changes"
        );
        assert!(!disk.exists(Path::new("/data/recovery.json.partial")));

        let pruning_disk = Memory::with(&[
            ("/snaps/Song/Song 2026-01-01 00.00.00 UTC.json", b"oldest"),
            ("/snaps/Song/Song 2026-01-02 00.00.00 UTC.json", b"older"),
            (
                "/snaps/Song/Other 2020-01-01 00.00.00 UTC.json",
                b"another song",
            ),
            ("/snaps/Song/notes.txt", b"theirs"),
        ]);
        let folders = [
            PathBuf::from("/snaps/Song"),
            PathBuf::from("/s/Song/autosaves"),
        ];
        Recovery::snapshot(
            &pruning_disk,
            "Song",
            b"now",
            &folders,
            NonZeroU32::new(2).unwrap(),
            1_790_142_012,
        )
        .unwrap();
        let copy = "Song 2026-09-23 05.40.12 UTC.json";
        assert_eq!(pruning_disk.read(&folders[0].join(copy)).unwrap(), b"now");
        assert_eq!(pruning_disk.read(&folders[1].join(copy)).unwrap(), b"now");
        assert!(!pruning_disk.exists(Path::new("/snaps/Song/Song 2026-01-01 00.00.00 UTC.json")));
        assert!(pruning_disk.exists(Path::new("/snaps/Song/Song 2026-01-02 00.00.00 UTC.json")));
        assert!(pruning_disk.exists(Path::new("/snaps/Song/Other 2020-01-01 00.00.00 UTC.json")));
        assert!(pruning_disk.exists(Path::new("/snaps/Song/notes.txt")));
    }
}
