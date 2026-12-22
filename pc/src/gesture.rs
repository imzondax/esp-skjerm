//! Tells taps, held buttons and swipes apart.

use std::time::Instant;

use crate::{
    Phase,
    pages::{self, Zone},
};

/// shortcut: every long horizontal drag changes page, add a per-plugin opt-out when one needs a wide slider.
const MIN_SWIPE: i32 = 80;

#[derive(Default)]
struct Swipe {
    start: Option<(i32, i32)>,
}

impl Swipe {
    /// Returns +1 (next page) or -1 (previous page) when a touch ends as a horizontal swipe.
    fn feed(&mut self, phase: Phase, x: i32, y: i32) -> Option<isize> {
        if phase == Phase::Down {
            self.start = Some((x, y));
        }
        if phase != Phase::Up {
            return None;
        }
        let (sx, sy) = self.start.take()?;
        let (dx, dy) = (x - sx, y - sy);
        (dx.abs() >= MIN_SWIPE && dx.abs() > 2 * dy.abs()).then(|| if dx < 0 { 1 } else { -1 })
    }
}

#[derive(Debug, PartialEq)]
pub enum Meaning {
    Nothing,
    /// +1 = next page, -1 = previous page.
    Swipe(isize),
    /// A button, and when the finger went down on it.
    Press(Zone, Instant),
}

#[derive(Default)]
pub struct Touch {
    swipe: Swipe,
    pressed: Option<(Zone, Instant)>,
}

impl Touch {
    /// `zone`: the button the finger went down on. `at_once`: it counts now, and not when the finger is lifted.
    pub fn feed(&mut self, phase: Phase, x: i32, y: i32, zone: Option<Zone>, at_once: bool) -> Meaning {
        if phase == Phase::Down {
            self.pressed = zone.map(|z| (z, Instant::now()));
        }
        if let Some(dir) = self.swipe.feed(phase, x, y) {
            self.cancel();
            return Meaning::Swipe(dir);
        }
        let counts = match phase {
            Phase::Down => at_once,
            Phase::Move => false,
            Phase::Up => true,
        };
        match self.pressed.take_if(|_| counts) {
            Some((zone, down)) if pages::hit(std::slice::from_ref(&zone), x, y).is_some() => Meaning::Press(zone, down),
            _ => Meaning::Nothing,
        }
    }

    /// The page changed, so the button under the finger is gone.
    pub fn cancel(&mut self) {
        self.pressed = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_button_counts_once_and_never_in_a_swipe() {
        let button = || Some(Zone { btn: "pit".into(), label: String::new(), x: 0.0, y: 0.0, w: 200.0, h: 80.0, media: None });
        // Down at 150, 40, a small move, and up at `end`. Returns what the down and the up meant.
        let run = |at_once, end, cancel| {
            let mut touch = Touch::default();
            let down = touch.feed(Phase::Down, 150, 40, button(), at_once);
            assert_eq!(touch.feed(Phase::Move, 151, 40, None, false), Meaning::Nothing);
            if cancel {
                touch.cancel();
            }
            let up = touch.feed(Phase::Up, end, 40, None, false);
            assert_eq!(touch.feed(Phase::Up, end, 40, None, false), Meaning::Nothing);
            [down, up].map(|m| match m {
                Meaning::Nothing => "",
                Meaning::Swipe(_) => "swipe",
                Meaning::Press(..) => "press",
            })
        };
        assert_eq!(run(false, 152, false), ["", "press"]);
        assert_eq!(run(true, 152, false), ["press", ""]); // locked page
        assert_eq!(run(false, 20, false), ["", "swipe"]);
        assert_eq!(run(false, 205, false), ["", "press"]); // rolled a little off the button
        assert_eq!(run(false, 220, false), ["", ""]); // slid off the button
        assert_eq!(run(false, 152, true), ["", ""]); // the page changed
    }

    fn drag(from: (i32, i32), to: (i32, i32)) -> Option<isize> {
        let mut s = Swipe::default();
        assert_eq!(s.feed(Phase::Down, from.0, from.1), None);
        assert_eq!(s.feed(Phase::Move, to.0, to.1), None);
        s.feed(Phase::Up, to.0, to.1)
    }

    #[test]
    fn only_long_horizontal_drags_are_swipes() {
        assert_eq!(drag((250, 100), (100, 110)), Some(1));
        assert_eq!(drag((100, 100), (250, 90)), Some(-1));
        assert_eq!(drag((100, 100), (103, 101)), None);
        assert_eq!(drag((100, 20), (190, 200)), None);
        assert_eq!(Swipe::default().feed(Phase::Up, 300, 0), None);
    }
}
