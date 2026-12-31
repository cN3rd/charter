//! What the songs page shows of each recent song: read by the host when asked, kept for as long
//! as the session lasts, and read again on request when it could not be.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::Session;
use crate::Request;

/// A recent song as the songs page shows it.
#[derive(Clone, Debug, PartialEq)]
pub enum RecentLook {
    /// What the song says of itself.
    Read(RecentSong),
    /// Why the song could not be read, such as a drive not plugged in.
    Unreachable(String),
}

/// What the songs page shows of a song it could read.
#[derive(Clone, Debug, PartialEq)]
pub struct RecentSong {
    /// The song's title.
    pub title: String,
    /// The song's artist.
    pub artist: String,
    /// The game's name, where charter has its plugin.
    pub game: Option<String>,
    /// Each chart's name, in the song's order.
    pub charts: Vec<String>,
    /// How many lanes the first chart has, when it has lanes.
    pub lanes: Option<u16>,
    /// The first chart's opening notes: each one's lane, and how far through them it falls,
    /// from 0 to 1.
    pub glimpse: Vec<(u16, f32)>,
}

/// How many notes of a chart its glimpse holds.
const GLIMPSE_NOTES: usize = 40;

/// The looks read so far and the songs asked for and not yet answered.
#[derive(Debug, Default)]
pub(crate) struct RecentLooks {
    /// What each recent song read as.
    looks: HashMap<PathBuf, RecentLook>,
    /// Songs the host has been asked to read.
    asked: HashSet<PathBuf>,
}

impl Session {
    /// What the songs page shows of each recent song read so far.
    #[must_use]
    pub const fn recent_looks(&self) -> &HashMap<PathBuf, RecentLook> {
        &self.recent_looks.looks
    }

    /// Asks the host for each recent song neither read nor asked for yet.
    pub(crate) fn look_at_recent(&mut self) {
        let unread: Vec<PathBuf> = self
            .settings
            .recent
            .iter()
            .filter(|path| {
                !self.recent_looks.looks.contains_key(*path)
                    && !self.recent_looks.asked.contains(*path)
            })
            .cloned()
            .collect();
        for path in unread {
            self.recent_looks.asked.insert(path.clone());
            self.request(Request::LookAtSong { path });
        }
    }

    /// Forgets what `path` read as and asks for it again.
    pub(crate) fn retry_recent(&mut self, path: &Path) {
        self.recent_looks.looks.remove(path);
        if self.recent_looks.asked.insert(path.to_path_buf()) {
            self.request(Request::LookAtSong {
                path: path.to_path_buf(),
            });
        }
    }

    /// Keeps what the host read of `path`, when it was asked for.
    pub(crate) fn looked(&mut self, path: PathBuf, bytes: Result<Vec<u8>, String>) {
        if !self.recent_looks.asked.remove(&path) {
            return;
        }
        let look = match bytes {
            Ok(bytes) => match charter_document::ValidDocument::from_json(&bytes) {
                Ok(document) => RecentLook::Read(summary(&document, self.plugins)),
                Err(why) => RecentLook::Unreachable(format!("not a charter song: {why}")),
            },
            Err(why) => RecentLook::Unreachable(why),
        };
        self.recent_looks.looks.insert(path, look);
    }
}

/// What the songs page shows of `document`, its game named by the plugin among `plugins` that
/// owns its ruleset.
fn summary(
    document: &charter_document::ValidDocument,
    plugins: &[&dyn charter_plugin::RulesetPlugin],
) -> RecentSong {
    let song = document.document();
    let game = plugins
        .iter()
        .find(|plugin| plugin.id() == song.ruleset.id.as_str())
        .map(|plugin| plugin.name().to_owned());
    let first = song.charts.first();
    let lanes = first.and_then(|chart| chart.lanes).map(u16::from);
    let notes: Vec<(u16, i64)> = first
        .map(|chart| {
            chart
                .objects
                .iter()
                .filter_map(|object| match object.position {
                    charter_document::Position::Lane { index, .. } => Some((
                        u16::from(index),
                        charter_document::Tick::new(0).offset_to(object.tick).get(),
                    )),
                    charter_document::Position::Plane { .. } => None,
                })
                .take(GLIMPSE_NOTES)
                .collect()
        })
        .unwrap_or_default();
    let start = notes.first().map_or(0, |note| note.1);
    let span = notes
        .last()
        .map_or(1, |note| note.1.saturating_sub(start).max(1));
    let glimpse = notes
        .iter()
        .map(|(lane, tick)| (*lane, fraction(tick.saturating_sub(start), span)))
        .collect();
    RecentSong {
        title: song.metadata.title.clone(),
        artist: song.metadata.artist.clone(),
        game,
        charts: song.charts.iter().map(|chart| chart.name.clone()).collect(),
        lanes,
        glimpse,
    }
}

/// `part` of `whole`, from 0 to 1, for laying a note out in a glimpse.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "a share from 0 to 1 narrowed to the precision the page draws with"
)]
fn fraction(part: i64, whole: i64) -> f32 {
    let share = f64::from(i32::try_from(part).unwrap_or(i32::MAX))
        / f64::from(i32::try_from(whole).unwrap_or(i32::MAX).max(1));
    share.clamp(0.0, 1.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action, Answer};

    fn songs(session: &mut Session, paths: &[&str]) {
        let mut settings = session.settings().clone();
        settings.recent = paths.iter().map(PathBuf::from).collect();
        session.update(Action::ReplaceSettings(Box::new(settings)));
    }

    #[test]
    fn each_recent_song_is_asked_for_once_until_it_answers() {
        let mut session = Session::new(&[&charter_stepmania::Plugin]);
        songs(&mut session, &["/a.json", "/b.json"]);
        session.take_requests();
        session.update(Action::LookAtRecent);
        session.update(Action::LookAtRecent);
        assert_eq!(
            session.take_requests(),
            [
                Request::LookAtSong {
                    path: PathBuf::from("/a.json")
                },
                Request::LookAtSong {
                    path: PathBuf::from("/b.json")
                },
            ]
        );
    }

    #[test]
    fn a_song_read_shows_its_title_game_charts_and_opening_notes() {
        let mut session = Session::new(&[&charter_stepmania::Plugin]);
        songs(&mut session, &["/demo.json"]);
        session.update(Action::LookAtRecent);
        let bytes = charter_stepmania::demo::song().to_json().unwrap();
        session.answer(Answer::Looked {
            path: PathBuf::from("/demo.json"),
            bytes: Ok(bytes),
        });
        let Some(RecentLook::Read(song)) = session.recent_looks().get(Path::new("/demo.json"))
        else {
            panic!("{:?}", session.recent_looks());
        };
        assert_eq!(song.title, "Demo");
        assert_eq!(song.game.as_deref(), Some("StepMania"));
        assert_eq!(song.charts, ["Easy", "Hard"]);
        assert_eq!(song.lanes, Some(4));
        assert!(!song.glimpse.is_empty() && song.glimpse.len() <= GLIMPSE_NOTES);
        assert!(
            song.glimpse
                .iter()
                .all(|(lane, at)| *lane < 4 && (0.0..=1.0).contains(at))
        );
    }

    #[test]
    fn an_unreadable_song_says_why_and_is_read_again_when_retried() {
        let mut session = Session::new(&[&charter_stepmania::Plugin]);
        songs(&mut session, &["/usb/song.json"]);
        session.update(Action::LookAtRecent);
        session.take_requests();
        session.answer(Answer::Looked {
            path: PathBuf::from("/usb/song.json"),
            bytes: Err("no such device".to_owned()),
        });
        assert_eq!(
            session.recent_looks().get(Path::new("/usb/song.json")),
            Some(&RecentLook::Unreachable("no such device".to_owned()))
        );
        session.update(Action::RetryRecent(PathBuf::from("/usb/song.json")));
        assert!(session.recent_looks().is_empty());
        assert_eq!(
            session.take_requests(),
            [Request::LookAtSong {
                path: PathBuf::from("/usb/song.json")
            }]
        );
    }

    #[test]
    fn an_answer_nobody_asked_for_is_dropped() {
        let mut session = Session::new(&[&charter_stepmania::Plugin]);
        session.answer(Answer::Looked {
            path: PathBuf::from("/never.json"),
            bytes: Err("gone".to_owned()),
        });
        assert!(session.recent_looks().is_empty());
    }
}
