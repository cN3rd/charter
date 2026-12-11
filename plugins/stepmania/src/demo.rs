//! A StepMania example with two difficulties over varied timing.

use charter_document::ValidDocument;
use serde_json::{Value, json};

/// Ticks in a sixteenth note, at the resolution the demo uses.
const SIXTEENTH: i64 = 240;
/// Ticks in a 4/4 measure.
const MEASURE: i64 = 16 * SIXTEENTH;
/// Ticks in a 7/8 measure.
const SEVEN_EIGHT_MEASURE: i64 = 14 * SIXTEENTH;
/// Where the verse begins, after eight 4/4 measures.
const VERSE: i64 = 8 * MEASURE;
/// Where the chorus begins, after sixteen 4/4 measures.
const CHORUS: i64 = 16 * MEASURE;
/// Where 7/8 begins, after twenty-four 4/4 measures.
const BRIDGE: i64 = 24 * MEASURE;
/// Where 4/4 returns, after four 7/8 measures.
const OUTRO: i64 = BRIDGE + 4 * SEVEN_EIGHT_MEASURE;
/// End of the four 4/4 outro measures.
const END: i64 = OUTRO + 4 * MEASURE;

/// Two dance-single charts over a tempo change, a stop and a spell of 7/8.
///
/// # Panics
///
/// Never: the fixed example data is checked by the plugin's tests.
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "fixed example data is checked by a test"
)]
pub fn song() -> ValidDocument {
    let document = json!({
        "format_version": 1,
        "ruleset": { "id": "sm", "version": "0.1.0" },
        "metadata": { "title": "Demo", "artist": "charter", "audio": "demo.ogg" },
        "samples": { "clap": "clap.wav" },
        "timing": {
          "anchors": [
            { "tick": 0, "seconds": 0.0 },
            { "tick": CHORUS, "seconds": 26.1 }
          ],
          "tempo": 180.0,
          "events": [
            { "tick": VERSE, "kind": { "stop": 0.5 } },
            { "tick": BRIDGE, "kind": { "time_signature": [7, 8] } },
            { "tick": OUTRO, "kind": { "time_signature": [4, 4] } },
        ] },
        "markers": [
            { "tick": 0, "kind": "section", "text": "Intro" },
            { "tick": VERSE, "kind": "section", "text": "Verse" },
            { "tick": CHORUS, "kind": "section", "text": "Chorus" },
            { "tick": CHORUS + 4 * MEASURE, "kind": "bookmark", "text": "Check the stream" },
            { "tick": BRIDGE, "kind": "section", "text": "Bridge" },
            { "tick": OUTRO, "kind": "section", "text": "Outro" },
        ],
        "charts": [
            { "name": "Easy", "lanes": 4,
              "settings": { "style": "dance-single", "difficulty": "easy", "meter": 3 },
              "objects": easy() },
            { "name": "Hard", "lanes": 4,
              "settings": { "style": "dance-single", "difficulty": "hard", "meter": 9 },
              "objects": hard() },
        ],
    });
    ValidDocument::from_json(&serde_json::to_vec(&document).expect("json values serialize"))
        .expect("the demo song is valid")
}

/// Quarter notes walking across the lanes, with a hold at each section.
fn easy() -> Vec<Value> {
    let mut chart = Placer::default();
    for tick in (0..END).filter(|tick| tick.rem_euclid(4 * SIXTEENTH) == 0) {
        let beat = tick.div_euclid(4 * SIXTEENTH);
        if [0, VERSE, CHORUS, BRIDGE, OUTRO].contains(&tick) {
            chart.place(tick, 3, "hold", 8 * SIXTEENTH, false);
        } else {
            chart.place(tick, walk(beat, &[0, 1, 2, 3, 2, 1]), "tap", 0, false);
        }
    }
    chart.objects
}

/// Eighth notes with holds and rolls, a chorus stream and bridge mines.
fn hard() -> Vec<Value> {
    let mut chart = Placer::default();
    for tick in (0..END).filter(|tick| tick.rem_euclid(SIXTEENTH) == 0) {
        let step = tick.div_euclid(SIXTEENTH);
        if (CHORUS..BRIDGE).contains(&tick) {
            let lane = walk(
                step.saturating_mul(3).saturating_add(step.div_euclid(4)),
                &[0, 1, 2, 3],
            );
            chart.place(tick, lane, "tap", 0, step.rem_euclid(16) == 0);
        } else if (BRIDGE..OUTRO).contains(&tick) {
            if step.rem_euclid(2) == 0 {
                chart.place(
                    tick,
                    walk(step.div_euclid(2), &[0, 3, 1, 2]),
                    "tap",
                    0,
                    false,
                );
            } else if step.rem_euclid(4) == 3 {
                chart.place(
                    tick,
                    walk(step.div_euclid(4), &[0, 1, 2, 3]),
                    "mine",
                    0,
                    false,
                );
            }
        } else if step.rem_euclid(2) == 0 {
            let lane = walk(step.div_euclid(2), &[0, 2, 1, 3]);
            chart.place(tick, lane, "tap", 0, false);
            if (VERSE..CHORUS).contains(&tick) && step.rem_euclid(16) == 0 {
                chart.place(tick, 3_usize.saturating_sub(lane), "tap", 0, false);
            }
            if step.rem_euclid(32) == 8 {
                chart.place(tick, 3, "hold", 2 * SIXTEENTH, false);
            }
            if step.rem_euclid(64) == 40 {
                chart.place(tick, 1, "roll", 3 * SIXTEENTH, false);
            }
        }
    }
    chart.objects
}

/// The lane `step` lands on when walking `lanes` over and over.
fn walk(step: i64, lanes: &[usize]) -> usize {
    let at = usize::try_from(step)
        .unwrap_or(0)
        .rem_euclid(lanes.len().max(1));
    lanes.get(at).copied().unwrap_or(0)
}

/// Places notes in tick order without overlaps on any lane.
#[derive(Default)]
struct Placer {
    /// Notes already placed.
    objects: Vec<Value>,
    /// First available tick on each lane.
    free_from: [i64; 4],
}

impl Placer {
    /// Places a note unless its lane is busy.
    fn place(&mut self, tick: i64, lane: usize, kind: &str, length: i64, clap: bool) {
        let Some(free_from) = self.free_from.get_mut(lane) else {
            return;
        };
        if tick < *free_from {
            return;
        }
        let shape = if length > 0 {
            json!({ "sustain": { "duration": length } })
        } else {
            json!("instant")
        };
        let mut object = serde_json::Map::new();
        object.insert("tick".into(), json!(tick));
        object.insert("position".into(), json!({ "lane": { "index": lane } }));
        object.insert("kind".into(), json!(kind));
        object.insert("shape".into(), shape);
        if clap {
            object.insert("sample".into(), json!("clap"));
        }
        self.objects.push(Value::Object(object));
        *free_from = tick.saturating_add(length).saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use charter_document::{Kind, Shape, TimingKind};
    use charter_plugin::RulesetPlugin;

    #[test]
    fn example_song_is_editable_with_stepmania_rules() {
        let demo = crate::Plugin
            .demo_song()
            .expect("StepMania offers an example");
        crate::Plugin.check(demo.view()).unwrap();
        assert_eq!(
            demo.charts
                .iter()
                .map(|chart| chart.name.as_str())
                .collect::<Vec<_>>(),
            ["Easy", "Hard"]
        );
    }

    #[test]
    fn example_has_varied_timing_and_gesture_kinds() {
        let document = song();
        let timing = &document.timing;
        assert!(timing.anchors.len() > 1);
        assert!(
            timing
                .events
                .iter()
                .any(|event| matches!(event.kind, TimingKind::Stop(_)))
        );
        assert!(
            timing
                .events
                .iter()
                .any(|event| matches!(event.kind, TimingKind::TimeSignature(_)))
        );
        let hard = &document.charts[1].objects;
        assert!(hard.len() > 200);
        for kind in [Kind::Tap, Kind::Hold, Kind::Roll, Kind::Mine] {
            assert!(hard.iter().any(|object| object.kind == kind));
        }
        assert!(
            hard.iter()
                .any(|object| matches!(object.shape, Shape::Sustain { .. }))
        );
    }
}
