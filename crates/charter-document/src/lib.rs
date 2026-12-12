#![expect(
    clippy::pub_use,
    reason = "the crate re-exports its modules as a flat format API"
)]
//! Charter's chart format: the data model, its JSON form, validation and tick-to-time mapping.

/// Chart data model and the format's default values.
mod document;
/// Locations and rules describing invalid documents.
mod error;
/// Measure boundaries and tick positions derived from meters.
mod grid;
/// Namespaced keys and shared vocabulary for plugin data.
mod ident;
/// JSON reading, writing and version migration.
mod json;
/// Relative resource paths and plain file names.
mod path;
mod properties;
/// Converts audio-based tempo sections into anchored timing.
mod sections;
/// Resolves ticks to audio time using anchors and pauses.
mod timing;
mod unit;
/// Cross-field rules applied before a document becomes valid.
mod validate;

pub use charter_primitives::{Decimal, DecimalError};
pub use document::{
    Anchor, Chart, Child, CurrentFormat, Document, EmptyPoints, EmptySampleId, FORMAT_VERSION,
    Layer, LayerColour, LayerView, Marker, MarkerKey, Metadata, Object, PathPoint, Plugin, Points,
    Position, Preview, Ruleset, SampleId, Settings, Shape, ShapeSpan, Timing, TimingEvent,
    TimingKind,
};
pub use error::{Error, Location, MigrationFailure, Rule, Stream, Violation};
pub use grid::{GridPosition, Measure, Measures};
pub use ident::{
    Ease, EmptyName, Key, KeyError, Kind, LayerName, LayerNameError, MarkerKind, Name, Namespace,
    NamespaceError, VocabularyError,
};
pub use json::{DocumentView, MAX_DOCUMENT_BYTES, TimingView, ValidDocument};
pub use path::{FileName, PathError, ResourcePath};
pub use properties::Extensions;
pub use sections::{Section, SectionError, Sectioned, sectioned};
pub use timing::TimedSpan;
pub use unit::{
    AudioTime, BeatLength, Bpm, LaneCount, LaneIndex, LaneOffset, LaneSpan, NoteValue, Origin,
    ResolvedTime, Seconds, Tick, TickOffset, Ticks, TicksPerBeat, TimeShift, TimeSignature,
    UnitError,
};

/// Property tests run from a fixed seed and keep no regression files, so they repeat exactly
/// and touch no files.
#[cfg(test)]
fn proptest_config() -> proptest::test_runner::Config {
    proptest::test_runner::Config {
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0),
        ..proptest::test_runner::Config::default()
    }
}
