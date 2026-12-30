//! What the microphone hears, kept for a moment, so that a sound can be seen going out from
//! the middle of the grooves.

use std::collections::VecDeque;

/// How many moments are kept: a second and a half of them.
const KEPT: usize = 50;

/// How loud it has been, the newest first.
#[derive(Default)]
pub struct Levels {
    heard: VecDeque<f32>,
    /// The loudest there has been lately, for a quiet room to be seen as well as a loud one.
    loudest: f32,
    /// How many moments there have been.
    moments: u32,
}

impl Levels {
    /// Takes in how loud it is now, from 0 to 1.
    pub fn hear(&mut self, loudness: f32) {
        self.loudest = (self.loudest * 0.996).max(loudness).max(0.2);
        let level = (loudness / self.loudest).clamp(0., 1.);
        // Quick to rise and slow to fall, and never a jump: one line would cross the next.
        let last = self.heard.front().copied().unwrap_or(0.);
        let pace = if level > last { 0.5 } else { 0.16 };
        self.heard.push_front(last + (level - last) * pace);
        self.heard.truncate(KEPT);
        self.moments = self.moments.wrapping_add(1);
    }

    /// How loud it was, from 0 to 1, when what has now got to this line set out.
    pub fn at(&self, line: usize) -> f32 {
        let moment = line * 3 / 2;
        let near = moment.saturating_sub(1)..=moment + 1;
        let count = near.clone().count() as f32;
        near.filter_map(|at| self.heard.get(at)).sum::<f32>() / count
    }

    pub fn moment(&self) -> f32 {
        self.moments as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_starts_in_the_middle_and_moves_out() {
        let mut levels = Levels::default();
        assert_eq!(levels.at(0), 0.);
        for _ in 0..6 {
            levels.hear(0.8);
        }
        assert!(levels.at(0) > 0.9 && levels.at(12) == 0.);
        for _ in 0..18 {
            levels.hear(0.);
        }
        assert!(levels.at(0) < 0.1, "it has gone quiet again");
        assert!(levels.at(12) > 0.8, "and the sound is on its way out");
        for _ in 0..1000 {
            levels.hear(0.1);
        }
        assert_eq!(levels.heard.len(), KEPT);
        // A quiet record is still something to look at.
        assert!((0.4..=1.).contains(&levels.at(0)));
    }

    #[test]
    fn one_line_never_bends_much_more_than_the_next() {
        let mut levels = Levels::default();
        for moment in 0..200 {
            levels.hear(if moment % 9 == 0 { 1. } else { 0. });
            for line in 0..31 {
                assert!((levels.at(line) - levels.at(line + 1)).abs() < 0.5);
            }
        }
    }
}
