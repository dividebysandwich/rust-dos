//! How a game is best played with a finger on a touchscreen: `[touch]` in
//! its profile, and what the almanac has of it. The libretro core plays
//! with it on a device with a touchscreen, below its core options. Nowhere
//! else does it do anything: `rust-dos` has no Direct touch.
//!
//! ```ini
//! [touch]
//! direct_touch=on
//! touch_hold=right
//! ```

/// Where a tap goes (`direct_touch`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direct {
    /// The frontend's mouse, which a finger moves as on a trackpad.
    Off,
    /// The pointer goes where the player taps.
    On,
    /// So it does, and the pointer that Rust-DOS draws doesn't show.
    Hidden,
}

/// What a long press does with Direct touch on (`touch_hold`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Holds the left button.
    Left,
    /// Clicks right.
    Right,
}

const DIRECT: [(&str, Direct); 3] = [
    ("off", Direct::Off),
    ("on", Direct::On),
    ("hidden", Direct::Hidden),
];
const HOLD: [(&str, Hold); 2] = [("left", Hold::Left), ("right", Hold::Right)];

/// The value of `values` that `text` names.
fn named<T: Copy>(values: &[(&str, T)], text: &str) -> Option<T> {
    let of = |(name, _): &&(&str, T)| name.eq_ignore_ascii_case(text.trim());
    values.iter().find(of).map(|&(_, value)| value)
}

fn name<T: PartialEq>(values: &[(&'static str, T)], value: T) -> &'static str {
    let of = |(_, v): &&(&str, T)| *v == value;
    values.iter().find(of).map_or("", |(name, _)| name)
}

/// The settings, each None where nobody chose it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Touch {
    pub direct: Option<Direct>,
    pub hold: Option<Hold>,
}

impl Touch {
    /// Take the line `key=value` of a `[touch]` section. A value that isn't
    /// one of the key's leaves it as it is, as a key does that a newer
    /// Rust-DOS wrote.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let known = match key.to_ascii_lowercase().as_str() {
            "direct_touch" => named(&DIRECT, value).map(|direct| self.direct = Some(direct)),
            "touch_hold" => named(&HOLD, value).map(|hold| self.hold = Some(hold)),
            _ => return Err(format!("unknown setting '{key}'")),
        };
        let values = match key.eq_ignore_ascii_case("touch_hold") {
            true => "left or right",
            false => "off, on or hidden",
        };
        known.ok_or_else(|| format!("invalid {key} '{value}' ({values})"))
    }

    /// The lines of its section, which `set` takes.
    pub fn lines(self) -> Vec<(&'static str, &'static str)> {
        let direct = self.direct.map(|v| ("direct_touch", name(&DIRECT, v)));
        let hold = self.hold.map(|v| ("touch_hold", name(&HOLD, v)));
        direct.into_iter().chain(hold).collect()
    }

    pub fn is_empty(self) -> bool {
        self == Touch::default()
    }

    /// This, and `below`'s value for each setting that this leaves open.
    pub fn over(self, below: Touch) -> Touch {
        Touch {
            direct: self.direct.or(below.direct),
            hold: self.hold.or(below.hold),
        }
    }

    /// Whether the pointer goes where the player taps.
    pub fn taps(self) -> bool {
        matches!(self.direct, Some(Direct::On | Direct::Hidden))
    }

    /// What this has to offer a player whose own settings for the game are
    /// `own`: what those leave open, and nothing for a game that isn't
    /// tapped then, which plays so without it.
    pub fn offered_over(self, own: Touch) -> Touch {
        match own.over(self).taps() {
            true => self.left_open_by(own),
            false => Touch::default(),
        }
    }

    /// This, without what `own` decides.
    pub fn left_open_by(self, own: Touch) -> Touch {
        Touch {
            direct: self.direct.filter(|_| own.direct.is_none()),
            hold: self.hold.filter(|_| own.hold.is_none()),
        }
    }

    /// Whether this is news to a player whose own settings for the game are
    /// `own`, and who took `taken` from the almanac before.
    pub fn is_news(self, own: Touch, taken: Touch) -> bool {
        !self.offered_over(own).is_empty() && own.over(self) != own.over(taken)
    }

    /// What of this a report can carry: a long press says nothing of a game
    /// that isn't tapped, and the almanac keeps none without that.
    pub fn reported(self) -> Touch {
        Touch {
            hold: self.hold.filter(|_| self.taps()),
            ..self
        }
    }

    /// What it does, for the player.
    pub fn summary(self) -> String {
        let direct = self.direct.map(|direct| match direct {
            Direct::Off => "a finger moves the pointer",
            Direct::On => "the pointer goes where you tap",
            Direct::Hidden => "the pointer goes where you tap, and is hidden",
        });
        let hold = self.hold.map(|hold| match hold {
            Hold::Left => "a long press holds the left button",
            Hold::Right => "a long press clicks right",
        });
        let said: Vec<&str> = direct.into_iter().chain(hold).collect();
        said.join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(direct: Option<Direct>, hold: Option<Hold>) -> Touch {
        Touch { direct, hold }
    }

    #[test]
    fn its_lines_read_back_and_unknown_ones_change_nothing() {
        for (_, direct) in DIRECT {
            for (_, hold) in HOLD {
                let written = touch(Some(direct), Some(hold));
                let mut read = Touch::default();
                for (key, value) in written.lines() {
                    read.set(key, value).unwrap();
                }
                assert_eq!(read, written);
                assert!(read.set("direct_touch", "later").is_err());
                assert!(read.set("touch_scroll", "two").is_err());
                assert_eq!(read, written);
            }
        }
        assert!(Touch::default().lines().is_empty());
    }

    /// The player's own value goes first, for each setting by itself, and
    /// nothing is offered that changes nothing.
    #[test]
    fn only_what_the_player_left_open_is_offered() {
        let almanac = touch(Some(Direct::On), Some(Hold::Right));
        assert_eq!(almanac.offered_over(Touch::default()), almanac);
        let own_hold = touch(None, Some(Hold::Left));
        let direct = touch(Some(Direct::On), None);
        assert_eq!(almanac.offered_over(own_hold), direct);
        assert_eq!(own_hold.over(almanac).hold, Some(Hold::Left));
        let hidden = touch(Some(Direct::Hidden), None);
        let hold = touch(None, Some(Hold::Right));
        assert_eq!(almanac.offered_over(hidden), hold);
        for own in [touch(Some(Direct::Off), None), almanac] {
            assert!(almanac.offered_over(own).is_empty(), "{own:?}");
        }
        let off = touch(Some(Direct::Off), None);
        assert!(off.offered_over(Touch::default()).is_empty());
    }

    /// The player isn't asked twice about what they took, not after they
    /// have chosen a part of it themselves either.
    #[test]
    fn what_the_player_took_isnt_news() {
        let almanac = touch(Some(Direct::On), Some(Hold::Right));
        let none = Touch::default();
        assert!(almanac.is_news(none, none));
        assert!(!almanac.is_news(none, almanac));
        assert!(!almanac.is_news(touch(None, Some(Hold::Left)), almanac));
        assert!(almanac.is_news(none, touch(Some(Direct::On), None)));
    }

    #[test]
    fn a_long_press_is_reported_with_a_tap_alone() {
        let hold = Some(Hold::Right);
        let on = touch(Some(Direct::On), hold);
        assert_eq!(on.reported(), on);
        assert!(touch(None, hold).reported().is_empty());
        let off = touch(Some(Direct::Off), None);
        assert_eq!(touch(Some(Direct::Off), hold).reported(), off);
    }
}
