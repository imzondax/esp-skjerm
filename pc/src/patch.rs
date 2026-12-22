//! Finds what changed on the screen and packs only that as a JPEG, so a lit button reaches the ESP32 quickly.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use image::RgbImage;
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};

use crate::protocol::{MAX_FRAME, TABLES};

pub type Frame = Arc<RgbImage>;

/// What the page looks like now, and how it got there.
#[derive(Clone)]
pub struct Shot {
    pub image: Frame,
    /// Goes up by one for every change of page.
    pub turn: u32,
    /// 1 = the new page comes in from the right, -1 = from the left.
    pub dir: i32,
}

pub struct Patch {
    pub x: u16,
    pub y: u16,
    pub scroll: u16,
    pub jpeg: Vec<u8>,
}

/// JPEG blocks are 16 x 16 when the colours are halved. Whole blocks leave no visible seams.
const BLOCK: u32 = 16;

/// Two areas are sent as one when that adds at most this many blocks. About what the start of another JPEG costs.
const JOIN: u32 = 4;

/// How long a part of the screen must stand still before it is sent in full quality.
const STILL: Duration = Duration::from_millis(150);

/// Big changes closer together than this are motion. Longer than a sharp full picture takes on the cable (200 ms).
const MOTION: Duration = Duration::from_millis(400);

/// Row and column of every block that differs. All of them when nothing is known.
fn changed(shown: Option<&Frame>, new: &Frame) -> Vec<(u32, u32)> {
    let (width, height) = new.dimensions();
    let shown = shown.filter(|s| s.dimensions() == new.dimensions());
    let differs = |row: u32, col: u32| {
        let Some(shown) = shown else { return true };
        (row * BLOCK..((row + 1) * BLOCK).min(height)).any(|y| {
            let at = |x: u32| ((y * width + x.min(width)) * 3) as usize;
            let part = at(col * BLOCK)..at((col + 1) * BLOCK);
            shown.as_raw()[part.clone()] != new.as_raw()[part]
        })
    };
    (0..height.div_ceil(BLOCK)).flat_map(|row| (0..width.div_ceil(BLOCK)).map(move |col| (row, col))).filter(|(row, col)| differs(*row, *col)).collect()
}

/// Left, top, right and bottom in blocks.
type Area = [u32; 4];

/// Few areas that cover all the blocks, without much around them.
fn areas(blocks: impl IntoIterator<Item = (u32, u32)>) -> Vec<Area> {
    let size = |a: Area| (a[2] - a[0]) * (a[3] - a[1]);
    let both = |a: Area, b: Area| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
    let mut found: Vec<Area> = Vec::new();
    for (row, col) in blocks {
        let mut area = [col, row, col + 1, row + 1];
        while let Some(i) = found.iter().position(|f| size(both(*f, area)) <= size(*f) + size(area) + JOIN) {
            area = both(found.swap_remove(i), area);
        }
        found.push(area);
    }
    found
}

/// Decides what to send next, so the ESP32 ends up showing the newest picture.
#[derive(Default)]
pub struct Painter {
    /// What the ESP32 shows when everything in `queue` is sent; None = unknown.
    shown: Option<Frame>,
    turn: u32,
    sliding: Option<(Shot, u32)>,
    queue: VecDeque<Patch>,
    /// The last time a big part of the screen changed.
    moved: Option<Instant>,
    /// Blocks sent in low quality, and when.
    rough: BTreeMap<(u32, u32), Instant>,
}

impl Painter {
    /// In the middle of a picture, so it cannot take a new one yet.
    pub fn busy(&self) -> bool {
        self.sliding.is_some() || !self.queue.is_empty()
    }

    /// There is more to send, now or soon, even if the page stays the same.
    pub fn unfinished(&self) -> bool {
        self.busy() || !self.rough.is_empty()
    }

    /// `newest` must be None while busy. `smooth` = the link is fast enough to slide pages in.
    pub fn next(&mut self, mut newest: Option<Shot>, smooth: bool, now: Instant) -> Result<Option<Patch>> {
        if !smooth && let Some((shot, _)) = self.sliding.take() {
            self.shown = None; // a full picture also puts the scrolling back
            newest = Some(shot);
        }
        if let Some(shot) = newest {
            let turned = std::mem::replace(&mut self.turn, shot.turn) != shot.turn;
            if turned && smooth && self.shown.is_some() {
                self.sliding = Some((shot, 0));
            } else {
                self.change(shot.image, now)?;
            }
        }
        if let Some(patch) = self.queue.pop_front() {
            return Ok(Some(patch));
        }
        let Some((shot, step)) = &mut self.sliding else { return self.sharpen(now) };
        let (image, dir, at) = (shot.image.clone(), shot.dir, *step);
        *step += 1;
        let blocks = image.width() / BLOCK;
        let col = if dir > 0 { at } else { blocks - 1 - at };
        let scroll = if dir > 0 { (col + 1) % blocks } else { col } * BLOCK;
        if at + 1 == blocks {
            self.shown = Some(image.clone());
            self.sliding = None;
        }
        self.cut(&image, [col, 0, col + 1, image.height().div_ceil(BLOCK)], scroll, Some(now)).map(Some)
    }

    fn change(&mut self, image: Frame, now: Instant) -> Result<()> {
        let blocks = changed(self.shown.as_ref(), &image);
        let mut rough = None;
        if blocks.len() as u32 * BLOCK * BLOCK * 4 > image.width() * image.height() {
            // Big changes right after each other are motion: many pictures matter more than sharp ones.
            rough = self.moved.replace(now).filter(|last| now - *last < MOTION).map(|_| now);
        }
        for area in areas(blocks) {
            let patch = self.cut(&image, area, 0, rough)?;
            self.queue.push_back(patch);
        }
        self.shown = Some(image);
        Ok(())
    }

    /// Sends a part that was sent in low quality once more. Not all at once, or a tap would have to wait for it.
    fn sharpen(&mut self, now: Instant) -> Result<Option<Patch>> {
        let still = self.rough.iter().filter(|(_, sent)| now - **sent >= STILL).map(|(block, _)| *block);
        let (Some(area), Some(image)) = (areas(still).first().copied(), self.shown.clone()) else { return Ok(None) };
        let [left, top, right, bottom] = area;
        self.cut(&image, [left, top, right, bottom.min(top + 3)], 0, None).map(Some)
    }

    /// `rough` = now, for low quality.
    fn cut(&mut self, image: &Frame, area: Area, scroll: u32, rough: Option<Instant>) -> Result<Patch> {
        let [left, top, right, bottom] = area.map(|n| n * BLOCK);
        let part = image::imageops::crop_imm(&**image, left, top, right - left, bottom - top).to_image();
        let mut jpeg = encode(&part, rough.is_some())?;
        if jpeg.len() > MAX_FRAME {
            jpeg = encode(&part, true)?;
        }
        for block in (area[1]..area[3]).flat_map(|row| (area[0]..area[2]).map(move |col| (row, col))) {
            match rough {
                Some(now) => self.rough.insert(block, now),
                None => self.rough.remove(&block),
            };
        }
        Ok(Patch { x: left as u16, y: top as u16, scroll: scroll as u16, jpeg })
    }
}

/// A JPEG without TABLES. Low quality is about two thirds of the size; it also halves the colours, which blurs thin coloured text.
fn encode(part: &RgbImage, rough: bool) -> Result<Vec<u8>> {
    let mut jpeg = Vec::new();
    let mut encoder = Encoder::new(&mut jpeg, if rough { 75 } else { 88 });
    encoder.set_sampling_factor(if rough { SamplingFactor::F_2_2 } else { SamplingFactor::F_1_1 });
    encoder.encode(part, part.width() as u16, part.height() as u16, ColorType::Rgb)?;
    let (start, huffman) = TABLES.split_at(2);
    let at = jpeg.windows(huffman.len()).position(|part| part == huffman).context("unknown JPEG tables")?;
    jpeg.drain(at..at + huffman.len());
    jpeg.drain(..start.len());
    Ok(jpeg)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(shade: u8) -> Frame {
        Frame::new(RgbImage::from_pixel(320, 240, image::Rgb([shade; 3])))
    }

    fn shot(image: &Frame, turn: u32, dir: i32) -> Option<Shot> {
        Some(Shot { image: image.clone(), turn, dir })
    }

    /// Width and height in the JPEG header.
    fn size(p: &Patch) -> (u16, u16) {
        let at = p.jpeg.windows(2).position(|m| m == [0xFF, 0xC0]).unwrap() + 5;
        (u16::from_be_bytes([p.jpeg[at + 2], p.jpeg[at + 3]]), u16::from_be_bytes([p.jpeg[at], p.jpeg[at + 1]]))
    }

    #[test]
    fn only_the_changed_parts_are_sent() {
        let (old, now, mut painter) = (page(0), Instant::now(), Painter::default());
        let full = painter.next(shot(&old, 0, 0), true, now).unwrap().unwrap();
        assert_eq!((full.x, full.y, size(&full)), (0, 0, (320, 240)));
        assert!(painter.next(shot(&old, 0, 0), true, now).unwrap().is_none());

        let mut new = (*old).clone();
        for (x, y) in [(100, 50), (120, 50), (319, 239)] {
            new.put_pixel(x, y, image::Rgb([255; 3]));
        }
        let near = painter.next(shot(&Frame::new(new), 0, 0), true, now).unwrap().unwrap();
        assert_eq!((near.x, near.y, size(&near), painter.busy()), (96, 48, (32, 16), true));
        let far = painter.next(None, true, now).unwrap().unwrap();
        assert_eq!((far.x, far.y, size(&far), painter.unfinished()), (304, 224, (16, 16), false));
    }

    #[test]
    fn motion_is_rough_and_gets_sharp_when_it_stops() {
        let (start, mut painter) = (Instant::now(), Painter::default());
        let at = |ms| start + Duration::from_millis(ms);
        painter.next(shot(&page(0), 0, 0), true, at(0)).unwrap().unwrap();
        // A page that changes completely now and then is not motion.
        painter.next(shot(&page(1), 0, 0), true, at(1000)).unwrap().unwrap();
        assert!(!painter.unfinished());
        painter.next(shot(&page(2), 0, 0), true, at(1100)).unwrap().unwrap();
        assert!(painter.unfinished() && painter.next(None, true, at(1240)).unwrap().is_none());
        // A small change elsewhere does not hold the rest back.
        let mut dot = (*page(2)).clone();
        dot.put_pixel(0, 0, image::Rgb([255; 3]));
        painter.next(shot(&Frame::new(dot), 0, 0), true, at(1340)).unwrap().unwrap();
        let mut covered = 0;
        while let Some(p) = painter.next(None, true, at(1350)).unwrap() {
            assert!(size(&p).1 <= 48);
            covered += u32::from(size(&p).0) * u32::from(size(&p).1);
        }
        assert!(covered >= 320 * 240 - 256 && !painter.unfinished());
    }

    /// Plays the ESP32: draws every strip, scrolls, and looks at what a person would see.
    #[test]
    fn a_new_page_slides_in_whole() {
        let now = Instant::now();
        for dir in [1, -1] {
            let mut painter = Painter::default();
            painter.next(shot(&page(0), 0, 0), true, now).unwrap().unwrap();
            let mut memory = [0u8; 320];
            let mut newest = shot(&page(255), 1, dir);
            for step in 1..=20 {
                let p = painter.next(newest.take(), true, now).unwrap().unwrap();
                memory[p.x as usize..p.x as usize + 16].fill(255);
                let mut seen = memory;
                seen.rotate_left(p.scroll.into());
                let new = step * 16;
                let (inside, outside) = if dir > 0 { (320 - new..320, 0..320 - new) } else { (0..new, new..320) };
                assert!(seen[inside].iter().all(|c| *c == 255) && seen[outside].iter().all(|c| *c == 0));
                assert_eq!(painter.busy(), step < 20);
            }
            // The screen is back at its normal position, so ordinary patches fit again.
            assert!(painter.next(shot(&page(255), 1, dir), true, now).unwrap().is_none());
        }
    }

    #[test]
    fn a_slide_is_dropped_when_the_link_gets_slow() {
        let (now, mut painter) = (Instant::now(), Painter::default());
        painter.next(shot(&page(0), 0, 0), true, now).unwrap().unwrap();
        painter.next(shot(&page(255), 1, 1), true, now).unwrap().unwrap();
        let p = painter.next(None, false, now).unwrap().unwrap();
        assert_eq!((size(&p), p.scroll, painter.busy()), ((320, 240), 0, false));
        // And on a slow link the next page does not slide at all.
        let p = painter.next(shot(&page(0), 2, 1), false, now).unwrap().unwrap();
        assert_eq!(size(&p), (320, 240));
    }
}
