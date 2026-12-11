//! Persisted orientation of the note field.

use serde::{Deserialize, Serialize};

/// Which way notes travel past the now line as the song plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// Later notes below, as StepMania scrolls.
    #[default]
    Up,
    /// Later notes above, as guitar games scroll.
    Down,
    /// Later notes to the right, as Taiko scrolls.
    Left,
    /// Later notes to the left.
    Right,
}

impl Direction {
    /// Directions offered in the display settings, in menu order.
    pub const ALL: [Self; 4] = [Self::Up, Self::Down, Self::Left, Self::Right];

    /// What the settings call it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Up => "Vertical, notes travel up",
            Self::Down => "Vertical, notes travel down",
            Self::Left => "Horizontal, notes travel left",
            Self::Right => "Horizontal, notes travel right",
        }
    }

    /// Whether time runs across the screen rather than down it.
    #[must_use]
    pub const fn across(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}
