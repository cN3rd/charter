//! Shared in-memory ruleset for session tests.

use charter_document::ValidDocument;
use charter_plugin::RulesetPlugin;

#[derive(Debug)]
struct AnySm;

#[expect(
    clippy::missing_trait_methods,
    reason = "the test plugin uses the optional ruleset defaults"
)]
impl RulesetPlugin for AnySm {
    fn id(&self) -> &'static str {
        "sm"
    }

    fn check(
        &self,
        _: charter_document::DocumentView<'_>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        Ok(())
    }

    fn demo_song(&self) -> Option<ValidDocument> {
        Some(charter_stepmania::demo::song())
    }
}

pub(crate) const PLUGINS: &[&dyn RulesetPlugin] = &[&AnySm];

pub(crate) fn opened(path: &std::path::Path, bytes: Vec<u8>) -> crate::Session {
    let mut session = crate::Session::new(PLUGINS);
    session.answer(crate::Answer::Opened {
        path: path.to_path_buf(),
        bytes,
    });
    session
}

pub(crate) fn four_taps() -> Vec<u8> {
    let tap = |tick: i32, lane: u16| {
        serde_json::json!({ "tick": tick, "position": { "lane": { "index": lane } },
                            "kind": "tap", "shape": "instant" })
    };
    serde_json::to_vec(&serde_json::json!({
        "format_version": 1,
        "ruleset": { "id": "sm", "version": "1" },
        "metadata": { "title": "Four", "artist": "a", "audio": "a.ogg" },
        "timing": {
            "anchors": [ { "tick": 0, "seconds": 0.0 } ],
            "tempo": 120.0,
            "events": []
        },
        "charts": [ { "name": "Easy", "lanes": 4,
                      "objects": [tap(0, 0), tap(240, 1), tap(480, 2), tap(720, 3)] } ]
    }))
    .unwrap()
}

pub(crate) fn playable(settings: crate::Settings) -> crate::Session {
    let mut session =
        opened(std::path::Path::new("/songs/four.json"), four_taps()).with_settings(settings);
    ready_audio(&mut session, "/songs/a.ogg".into(), 2.0);
    session
}

pub(crate) fn ready_audio(session: &mut crate::Session, file: std::path::PathBuf, seconds: f64) {
    session.update(crate::Action::CheckAudio);
    let ticket = session.audio_ticket().expect("song has audio");
    session.answer(crate::Answer::Audio {
        ticket,
        result: crate::AudioJob::Ready { file, seconds },
    });
    session.take_requests();
}

pub(crate) fn picture(bytes: &[u8]) -> crate::Picture {
    (
        bytes.to_vec(),
        crate::Preview {
            size: [4, 4],
            rgba: [255, 0, 0, 255].repeat(16),
        },
    )
}

#[derive(Debug)]
struct Formats;

#[expect(
    clippy::missing_trait_methods,
    reason = "only the format surface matters to these model tests"
)]
impl RulesetPlugin for Formats {
    fn id(&self) -> &'static str {
        "sm"
    }

    fn check(
        &self,
        _: charter_document::DocumentView<'_>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        Ok(())
    }

    fn demo_song(&self) -> Option<ValidDocument> {
        Some(charter_stepmania::demo::song())
    }

    fn song_formats(&self) -> Vec<charter_plugin::SongFormat> {
        (0..2)
            .map(|index| charter_plugin::SongFormat {
                name: format!("format {index}"),
                extensions: vec!["fmt".to_owned()],
                companions: Vec::new(),
            })
            .collect()
    }

    fn import_song(
        &self,
        format: usize,
        _: &[u8],
        _: &std::collections::BTreeMap<charter_document::FileName, Vec<u8>>,
    ) -> Result<charter_plugin::ImportedSong, Box<dyn std::error::Error + Send + Sync>> {
        Ok(charter_plugin::ImportedSong {
            document: charter_stepmania::demo::song(),
            left_out: vec![format!("format {format} extra")],
        })
    }

    fn export_song(
        &self,
        format: usize,
        _: &ValidDocument,
        _: Option<std::time::Duration>,
    ) -> Result<charter_plugin::ExportedSong, Box<dyn std::error::Error + Send + Sync>> {
        Ok(charter_plugin::ExportedSong {
            bytes: vec![u8::try_from(format)?],
            file_name: None,
            beside: std::collections::BTreeMap::new(),
            copies: Vec::new(),
            left_out: Vec::new(),
        })
    }
}

pub(crate) const FORMAT_PLUGINS: &[&dyn RulesetPlugin] = &[&Formats];
