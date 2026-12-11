//! In-memory native service fixtures shared by app unit tests.

use std::path::{Path, PathBuf};

use charter_session::{Action, Answer, Preview, Request, Session};

use crate::disk::Disk;
use crate::disk::memory::Memory;
use crate::ffmpeg::Ffmpeg;
use crate::finder::Finder;
use crate::host::Service;
use crate::player::Player;
use crate::recovery::Recovery;

pub(crate) fn song_session(path: &str, bytes: &[u8]) -> Session {
    let mut session = Session::new(&[]);
    open_song(&mut session, path, bytes);
    session
}

pub(crate) fn ticket() -> charter_session::Ticket {
    let mut session = Session::default();
    session.update(Action::InstallFfmpeg);
    let requests = session.take_requests();
    let [Request::InstallFfmpeg { ticket }] = requests.as_slice() else {
        panic!("expected install request");
    };
    *ticket
}

pub(crate) fn start_audio(player: &mut Player, session: &mut Session, answers: &mut Vec<Answer>) {
    let requests = session.take_requests();
    let [Request::LoadAudio { ticket, file }] = requests.as_slice() else {
        panic!("expected an audio-load request");
    };
    player.replace_audio(*ticket, file.clone(), session, answers);
}

pub(crate) fn open_song(session: &mut Session, path: &str, bytes: &[u8]) {
    session.answer(Answer::Opened {
        path: PathBuf::from(path),
        bytes: bytes.to_vec(),
    });
    session.update(Action::EndFrame {
        cursor_before: None,
        pointer_down: false,
    });
}

pub(crate) struct TestHost {
    pub(crate) session: Session,
    pub(crate) service: Service<Memory>,
    pub(crate) answers: Vec<Answer>,
}

impl std::ops::Deref for TestHost {
    type Target = Service<Memory>;

    fn deref(&self) -> &Self::Target {
        &self.service
    }
}

impl std::ops::DerefMut for TestHost {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.service
    }
}

impl TestHost {
    pub(crate) fn open(&mut self, path: &str, bytes: &[u8]) {
        open_song(&mut self.session, path, bytes);
    }

    pub(crate) fn use_artwork(&mut self, name: &str, bytes: Vec<u8>) {
        self.session.answer(Answer::UsedArtwork {
            file: PathBuf::from(name),
            picture: Some((
                bytes,
                Preview {
                    size: [1, 1],
                    rgba: vec![0; 4],
                },
            )),
        });
    }

    pub(crate) fn use_audio(&mut self, file: &Path) {
        self.session.answer(Answer::UsedAudio {
            file: file.to_path_buf(),
        });
    }

    pub(crate) fn answer(&mut self, request: Request) {
        self.service
            .serve(&self.session, request, &mut self.answers);
    }

    pub(crate) fn read(&mut self, path: &Path) {
        self.service.read(path, &mut self.answers);
    }

    pub(crate) fn read_timing(&mut self, path: &Path) {
        self.service.read_timing(path, &mut self.answers);
    }

    pub(crate) fn read_import(&mut self, path: &Path, companions: &[charter_core::FileName]) {
        self.service
            .read_import(path, companions, &mut self.answers);
    }

    pub(crate) fn choose_artwork(&mut self, path: &Path) {
        self.service.choose_artwork(path, &mut self.answers);
    }

    pub(crate) fn write(&mut self, path: PathBuf, bytes: &[u8]) {
        self.service
            .write(&self.session, path, bytes, &mut self.answers);
    }

    pub(crate) fn save_as(&mut self, path: &Path, bytes: &[u8]) {
        self.service
            .save_as(&self.session, path, bytes, &mut self.answers);
    }

    pub(crate) fn handle_requests(&mut self, requests: Vec<Request>) {
        for request in requests {
            self.answer(request);
        }
    }
}

pub(crate) fn host(disk: Memory) -> TestHost {
    TestHost {
        session: Session::new(&[]),
        service: Service {
            recovery: Recovery::new(Some(PathBuf::from("/data"))),
            player: Player::default(),
            finder: Finder::default(),
            ffmpeg: Ffmpeg::default(),
            export: None,
            disk,
        },
        answers: Vec::new(),
    }
}

pub(crate) fn files(host: &TestHost, path: &str) -> bool {
    host.disk.exists(Path::new(path))
}
