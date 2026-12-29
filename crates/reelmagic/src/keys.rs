//! Where a film shows: the card replaces the VGA's picture by the film's,
//! pixel by pixel, by the VGA's palette index or its colour there.

/// Item 40Eh's values: how the film and the VGA's picture lie.
pub const HIDDEN: u32 = 1;
pub const ON_TOP: u32 = 2;
/// The film shows where the VGA's index is the key's.
pub const BY_INDEX: u32 = 4;
/// The film shows where the VGA's colour is in the key's range.
pub const BY_COLOUR: u32 = 8;

/// The key of a film, as items 40Ah to 40Eh have it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys {
    pub order: u32,
    /// The highest and the lowest colour: red, green and blue from the low
    /// byte up.
    pub high: u32,
    pub low: u32,
    /// The bits of the index that don't count.
    pub ignored: u8,
    pub index: u8,
}

impl Keys {
    /// Whether the film shows where the VGA has the palette index `index`
    /// and the colour `rgb`. Without an index (a mode of direct colour)
    /// only the colour can say so.
    pub fn show(&self, index: Option<u8>, rgb: [u8; 3]) -> bool {
        let by_index = || index.is_some_and(|i| (i ^ self.index) & !self.ignored == 0);
        // The card compares five bits of each colour.
        let by_colour = || {
            (0..3).all(|c| {
                let bits = |v: u32| (v >> (8 * c + 3)) as u8 & 31;
                (bits(self.low)..=bits(self.high)).contains(&(rgb[c] >> 3))
            })
        };
        match self.order {
            HIDDEN => false,
            BY_INDEX => by_index(),
            BY_COLOUR => by_colour(),
            12 => by_index() && by_colour(),
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys as games set them: Return to Zork's index 0, Crime
    /// Patrol's palette index, Entity's black with index 0.
    #[test]
    fn the_film_shows_through_the_key_alone() {
        let zork = Keys {
            order: BY_INDEX,
            high: 0,
            low: 0,
            ignored: 0,
            index: 0,
        };
        let (black, white) = ([0; 3], [255; 3]);
        assert!(zork.show(Some(0), white));
        assert!(
            !zork.show(Some(16), black),
            "another index of the same colour"
        );
        assert!(!zork.show(None, black));

        let entity = Keys { order: 12, ..zork };
        assert!(entity.show(Some(0), black));
        assert!(!entity.show(Some(0), white) && !entity.show(Some(1), black));

        let masked = Keys {
            index: 0xF0,
            ignored: 0x0F,
            ..zork
        };
        assert!(masked.show(Some(0xF7), white) && !masked.show(Some(0xE7), white));

        let grey = Keys {
            order: BY_COLOUR,
            low: 0x40_40_40,
            high: 0x80_80_80,
            ..zork
        };
        assert!(grey.show(None, [0x50; 3]) && grey.show(None, [0x87; 3]));
        assert!(!grey.show(None, [0x50, 0x50, 0x90]));

        assert!(
            Keys {
                order: ON_TOP,
                ..zork
            }
            .show(Some(9), white)
        );
        assert!(
            !Keys {
                order: HIDDEN,
                ..zork
            }
            .show(Some(0), black)
        );
    }
}
