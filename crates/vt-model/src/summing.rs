//! How the master sums what reaches it, the master's `Sum` (#175, decision 522): plainly, or
//! through Airwindows' Console9, which encodes each sound on its way in and decodes the sum, so a
//! sound alone comes out as it went in and only where sounds overlap does the sum change.

use serde::{Deserialize, Serialize};

/// How the master sums the tracks, groups, returns and monitored input that reach it.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub enum Summing {
    /// Added up as they are.
    #[default]
    Plain,
    /// Each encoded as it reaches the master and the sum decoded, after Airwindows' Console9.
    Console,
}

impl Summing {
    /// Both, in order.
    pub const ALL: [Self; 2] = [Self::Plain, Self::Console];

    /// Its place in [`Summing::ALL`].
    pub const fn index(self) -> u8 {
        self as u8
    }

    /// The one at a place in [`Summing::ALL`], the last for one past it.
    pub fn from_index(index: u8) -> Self {
        Self::ALL[usize::from(index).min(Self::ALL.len() - 1)]
    }

    /// The name on screen.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Plain => "Plain",
            Self::Console => "Console",
        }
    }

    /// What it does, for a list to choose from.
    pub(crate) const fn meaning(self) -> &'static str {
        match self {
            Self::Plain => "adds the tracks up as they are",
            Self::Console => {
                "Airwindows' Console9: a sound alone is unchanged, sounds together sit differently"
            }
        }
    }

    /// Whether it's `Plain`, as a song starts, which a song doesn't save.
    pub fn is_plain(&self) -> bool {
        *self == Self::Plain
    }
}

crate::listed::listed!(Summing: meaning);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_is_at_its_own_place() {
        for summing in Summing::ALL {
            assert_eq!(Summing::from_index(summing.index()), summing);
        }
        assert_eq!(Summing::from_index(9), Summing::Console);
    }
}
