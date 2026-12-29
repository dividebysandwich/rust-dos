//! The altered f_codes of films made for the card.
//!
//! Most games' films have a frame rate code with bit 3 set, which the
//! standard leaves undefined, and an f_code in each P and B picture that
//! isn't the one the picture was coded with. A usual decoder shows them
//! torn wherever something moves. The card undoes the change with a key
//! the game gives the driver. How the card makes the steps from the key
//! isn't known. These are the steps of the two keys games use, measured on
//! the films of Return to Zork, Lord of the Rings, Flash Traffic (the
//! first) and The Horde (the second) by finding the f_code with which
//! each picture decodes.

/// The key a film plays with unless the game sets another.
pub const DEFAULT_KEY: u32 = 0x4004_4041;
/// The Horde's.
const HORDE_KEY: u32 = 0xC39D_7088;

/// The bit of the frame rate code that marks an altered film. The other
/// three are the true code.
pub const ALTERED: u8 = 8;

/// Whether the steps of `key` are known.
pub fn known(key: u32) -> bool {
    matches!(key, DEFAULT_KEY | HORDE_KEY)
}

/// How far the f_code of the picture `t` (its temporal reference) is moved
/// on, among 1 to 7. A key that isn't known has the default's steps.
fn step(key: u32, t: u16) -> i32 {
    let t = t as i32;
    match key {
        HORDE_KEY => (t ^ 6) + 5,
        _ => ((t & 7) ^ 2) - (t >> 3) + 6,
    }
}

/// The f_code the picture `t` was coded with, from the one it has.
pub fn mend(key: u32, t: u16, f_code: u8) -> u8 {
    ((f_code as i32 - 1 - step(key, t)).rem_euclid(7) + 1) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the films have at a few places in a group, all of them coded
    /// with the f_code given: Return to Zork's and Flash Traffic's 4,
    /// Lord of the Rings' 2 (whose groups are long), The Horde's 4.
    #[test]
    fn the_games_f_codes_are_mended() {
        let default = [
            (
                4,
                &[
                    (1, 6),
                    (2, 3),
                    (3, 4),
                    (4, 2),
                    (5, 3),
                    (6, 7),
                    (7, 1),
                    (8, 4),
                    (9, 5),
                ][..],
            ),
            (
                2,
                &[
                    (1, 4),
                    (2, 1),
                    (3, 2),
                    (4, 7),
                    (16, 1),
                    (18, 6),
                    (24, 7),
                    (27, 6),
                    (29, 5),
                ],
            ),
        ];
        let horde = [(
            4,
            &[
                (0, 1),
                (1, 2),
                (2, 6),
                (3, 7),
                (4, 4),
                (7, 3),
                (8, 2),
                (14, 3),
            ][..],
        )];
        let of = |key, films: &[(u8, &[(u16, u8)])]| {
            for &(coded, pictures) in films {
                for &(t, stored) in pictures {
                    assert_eq!(mend(key, t, stored), coded, "key {key:X}, picture {t}");
                }
            }
        };
        of(DEFAULT_KEY, &default);
        of(HORDE_KEY, &horde);
    }
}
