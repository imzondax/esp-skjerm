use crate::Phase;

/// shortcut: every long horizontal drag changes page, add a per-plugin opt-out when one needs a wide slider.
const MIN_SWIPE: i32 = 80;

#[derive(Default)]
pub struct Swipe {
    start: Option<(i32, i32)>,
}

impl Swipe {
    /// Returns +1 (next page) or -1 (previous page) when a touch ends as a horizontal swipe.
    pub fn feed(&mut self, phase: Phase, x: i32, y: i32) -> Option<isize> {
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

#[cfg(test)]
mod tests {
    use super::*;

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
