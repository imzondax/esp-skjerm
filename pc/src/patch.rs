//! Finds what changed on the screen and packs only that as a JPEG, so a lit button reaches the ESP32 quickly.

use std::sync::Arc;

use anyhow::Result;
use image::RgbImage;
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};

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

/// JPEG blocks are 16 x 16 with this colour sampling. Whole blocks leave no visible seams.
const BLOCK: u32 = 16;

/// Returns the difference between what the ESP32 shows and the new frame, or None if there is none.
pub fn between(shown: Option<&Frame>, new: &Frame) -> Result<Option<Patch>> {
    let (width, height) = new.dimensions();
    let (mut left, mut top, mut right, mut bottom) = (0, 0, width, height);
    if let Some(shown) = shown.filter(|s| s.dimensions() == new.dimensions()) {
        (left, top, right, bottom) = (width, height, 0, 0);
        for ((x, y, a), b) in shown.enumerate_pixels().zip(new.pixels()) {
            if a != b {
                (left, top) = (left.min(x), top.min(y));
                (right, bottom) = (right.max(x + 1), bottom.max(y + 1));
            }
        }
        if right == 0 {
            return Ok(None);
        }
        (left, top) = (left / BLOCK * BLOCK, top / BLOCK * BLOCK);
        right = right.next_multiple_of(BLOCK).min(width);
        bottom = bottom.next_multiple_of(BLOCK).min(height);
    }
    cut(new, [left, top, right - left, bottom - top], 0).map(Some)
}

/// One step of sliding a new page in: a strip of it, and how far the screen has then scrolled.
fn slide(new: &Frame, step: u32, dir: i32) -> Result<Patch> {
    let (width, height) = new.dimensions();
    let (x, scroll) = if dir > 0 { (step * BLOCK, (step + 1) * BLOCK % width) } else { (width - (step + 1) * BLOCK, width - (step + 1) * BLOCK) };
    cut(new, [x, 0, BLOCK, height], scroll as u16)
}

/// Decides what to send next, so the ESP32 ends up showing the newest picture.
#[derive(Default)]
pub struct Painter {
    /// What the ESP32 has on its screen; None = unknown.
    shown: Option<Frame>,
    turn: u32,
    sliding: Option<(Shot, u32)>,
}

impl Painter {
    pub fn busy(&self) -> bool {
        self.sliding.is_some()
    }

    /// `newest` is not looked at during a slide.
    pub fn next(&mut self, newest: Option<Shot>) -> Result<Option<Patch>> {
        if self.sliding.is_none() {
            let Some(shot) = newest else { return Ok(None) };
            let turned = std::mem::replace(&mut self.turn, shot.turn) != shot.turn;
            if !turned || self.shown.is_none() {
                let patch = between(self.shown.as_ref(), &shot.image)?;
                self.shown = Some(shot.image);
                return Ok(patch);
            }
            self.sliding = Some((shot, 0));
        }
        let Some((shot, step)) = &mut self.sliding else { return Ok(None) };
        let patch = slide(&shot.image, *step, shot.dir)?;
        *step += 1;
        if *step * BLOCK >= shot.image.width() {
            self.shown = Some(shot.image.clone());
            self.sliding = None;
        }
        Ok(Some(patch))
    }
}

fn cut(new: &Frame, [left, top, w, h]: [u32; 4], scroll: u16) -> Result<Patch> {
    let part = image::imageops::crop_imm(&**new, left, top, w, h).to_image();
    let mut jpeg = Vec::new();
    let mut encoder = Encoder::new(&mut jpeg, 88);
    encoder.set_sampling_factor(SamplingFactor::F_2_2);
    encoder.encode(&part, w as u16, h as u16, ColorType::Rgb)?;
    Ok(Patch { x: left as u16, y: top as u16, scroll, jpeg })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_changed_blocks_are_sent() {
        let old = Frame::new(RgbImage::new(320, 240));
        let full = between(None, &old).unwrap().unwrap();
        assert_eq!((full.x, full.y), (0, 0));
        assert!(between(Some(&old), &old).unwrap().is_none());

        let mut new = (*old).clone();
        new.put_pixel(100, 50, image::Rgb([255; 3]));
        new.put_pixel(319, 239, image::Rgb([255; 3]));
        let patch = between(Some(&old), &Frame::new(new)).unwrap().unwrap();
        assert_eq!((patch.x, patch.y), (96, 48));
        // Height and width in the JPEG header.
        let at = patch.jpeg.windows(2).position(|m| m == [0xFF, 0xC0]).unwrap() + 5;
        assert_eq!(patch.jpeg[at..at + 4], [0, 192, 0, 224]);
    }

    /// Plays the ESP32: draws every strip, scrolls, and looks at what a person would see.
    #[test]
    fn a_new_page_slides_in_whole() {
        let page = |shade| Frame::new(RgbImage::from_pixel(320, 240, image::Rgb([shade; 3])));
        for dir in [1, -1] {
            let mut painter = Painter::default();
            painter.next(Some(Shot { image: page(0), turn: 0, dir: 0 })).unwrap().unwrap();
            let mut memory = [0u8; 320];
            let mut newest = Some(Shot { image: page(255), turn: 1, dir });
            for step in 1..=20 {
                let p = painter.next(newest.take()).unwrap().unwrap();
                memory[p.x as usize..p.x as usize + 16].fill(255);
                let mut seen = memory;
                seen.rotate_left(p.scroll.into());
                let new = step * 16;
                let (inside, outside) = if dir > 0 { (320 - new..320, 0..320 - new) } else { (0..new, new..320) };
                assert!(seen[inside].iter().all(|c| *c == 255) && seen[outside].iter().all(|c| *c == 0));
                assert_eq!(painter.busy(), step < 20);
            }
            // The screen is back at its normal position, so ordinary patches fit again.
            assert!(painter.next(Some(Shot { image: page(255), turn: 1, dir })).unwrap().is_none());
        }
    }
}
