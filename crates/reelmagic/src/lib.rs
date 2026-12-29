//! Sigma Designs' ReelMagic, the MPEG-1 card for DOS games of 1993 to
//! 1995: a decoder that plays a film with its sound and lays it over the
//! VGA's picture. Games never touch the card. They call its driver,
//! FMPDRV.EXE, through a software interrupt, and `driver` does what that
//! driver does. `film` plays one film on the machine's clock, `keys` says
//! where the film shows in the VGA's picture, and `fcode` mends the films
//! that were altered so that only this card played them.
//!
//! Nothing here knows the machine: src/reelmagic/ brings the calls, the
//! files and the program's memory, and takes the picture and the sound.

pub mod driver;
pub mod fcode;
pub mod film;
pub mod keys;
#[cfg(feature = "test-util")]
pub mod sample;
#[cfg(test)]
mod tests;

/// Ticks of the machine's clock (the PIT's) in a second, which every
/// `now` here counts.
pub const TICKS: u64 = 1_193_182;

/// The rate of the sound given out, in frames a second.
pub const RATE: u32 = 44_100;
