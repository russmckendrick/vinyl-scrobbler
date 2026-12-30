//! How far along the window's transitions are. Each is timed from when it was set off, and
//! drawn as it is at that moment, so none can set off or cut short another.

use std::time::{Duration, Instant};

use gpui_kit::{App, ease_out_quint};

/// Something that happened, and is shown happening for a while.
#[derive(Clone, Copy, Debug)]
pub struct Change {
    over: Duration,
    /// `None` until the first time: what was there when the window opened just is.
    at: Option<Instant>,
}

impl Change {
    pub const fn over(milliseconds: u64) -> Self {
        Self {
            over: Duration::from_millis(milliseconds),
            at: None,
        }
    }

    pub fn set_off(&mut self, cx: &App) {
        self.set_off_after(Duration::ZERO, cx);
    }

    pub fn set_off_after(&mut self, wait: Duration, cx: &App) {
        self.at = Some(cx.background_executor().now() + wait);
    }

    /// Since it was set off, in seconds. `None` once it is over, or for anybody who has asked
    /// macOS for less motion.
    fn gone(self, cx: &App) -> Option<f32> {
        self.is_on(cx).then(|| {
            let now = cx.background_executor().now();
            let gone = self.at.map(|at| now.saturating_duration_since(at));
            gone.unwrap_or_default().as_secs_f32()
        })
    }

    /// How far it has come, from 0 to 1. Always all the way for anybody who has asked macOS
    /// for less motion.
    pub fn along(self, cx: &App) -> f32 {
        let Some(at) = self.at.filter(|_| !cx.reduce_motion()) else {
            return 1.;
        };
        let gone = cx.background_executor().now().saturating_duration_since(at);
        (gone.as_secs_f32() / self.over.as_secs_f32()).min(1.)
    }

    /// The same, but quick at first and slow at the end.
    pub fn eased(self, cx: &App) -> f32 {
        ease_out_quint()(self.along(cx))
    }

    pub fn is_on(self, cx: &App) -> bool {
        self.along(cx) < 1.
    }
}

/// A slow start and a slow end, from 0 to 1 while `x` goes from `from` to `to`.
pub fn ramp(x: f32, from: f32, to: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// A number on a spring, which goes to wherever it is sent and stops there without going
/// past it. Sent somewhere else on the way it keeps the speed it has, so it never jerks.
/// Sending it where it is already going changes nothing.
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    from: f32,
    to: f32,
    /// How fast it was already going when it was sent, a second.
    speed: f32,
    change: Change,
}

impl Glide {
    pub const fn at(value: f32, change: Change) -> Self {
        Self {
            from: value,
            to: value,
            speed: 0.,
            change,
        }
    }

    pub fn go(&mut self, to: f32, cx: &App) {
        if self.to != to {
            let (from, speed) = self.now(cx);
            (self.from, self.speed, self.to) = (from, speed, to);
            self.change.set_off(cx);
        }
    }

    /// Where it is, and how fast it is going.
    fn now(self, cx: &App) -> (f32, f32) {
        /// How stiff the spring has to be to be there, to one part in a thousand, in one second.
        const STIFF: f32 = 9.2;
        let Some(gone) = self.change.gone(cx) else {
            return (self.to, 0.);
        };
        let stiff = STIFF / self.change.over.as_secs_f32();
        let away = self.from - self.to;
        let push = self.speed + stiff * away;
        let left = (-stiff * gone).exp();
        let off = (away + push * gone) * left;
        (self.to + off, push * left - stiff * off)
    }

    /// Puts it there at once.
    pub fn put(&mut self, to: f32) {
        *self = Self::at(
            to,
            Change {
                at: None,
                ..self.change
            },
        );
    }

    /// Where it was last sent.
    pub fn end(self) -> f32 {
        self.to
    }

    pub fn value(self, cx: &App) -> f32 {
        self.now(cx).0
    }

    pub fn is_on(self, cx: &App) -> bool {
        self.change.is_on(cx)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;

    #[gpui_kit::test]
    fn a_glide_starts_gently_and_never_goes_past(cx: &mut TestAppContext) {
        let mut glide = Glide::at(0., Change::over(600));
        cx.update(|cx| glide.go(100., cx));
        let mut last = 0.;
        let mut steps = Vec::new();
        for _ in 0..60 {
            cx.executor().advance_clock(Duration::from_millis(10));
            let value = cx.update(|cx| glide.value(cx));
            assert!((last..=100.).contains(&value), "{value} after {last}");
            steps.push(value - last);
            last = value;
        }
        assert!(steps[0] < steps[3], "it gathers speed: {steps:?}");
        assert!(last > 99.8);
    }

    #[gpui_kit::test]
    fn a_change_of_mind_carries_on_from_where_it_got_to(cx: &mut TestAppContext) {
        let mut glide = Glide::at(0., Change::over(800));
        cx.update(|cx| {
            assert_eq!(glide.value(cx), 0.);
            assert!(!glide.is_on(cx));
            glide.go(1., cx);
        });
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.update(|cx| {
            let reached = glide.value(cx);
            assert!(
                (0.1..0.9).contains(&reached) && glide.is_on(cx),
                "{reached}"
            );
            let speed = glide.now(cx).1;
            glide.go(0., cx);
            // It is where it was, and going as fast.
            assert!((glide.value(cx) - reached).abs() < 0.0001);
            assert!(speed > 0. && (glide.now(cx).1 - speed).abs() < 0.001);
        });
        cx.executor().advance_clock(Duration::from_millis(800));
        cx.update(|cx| {
            assert!(glide.value(cx).abs() < 0.001 && !glide.is_on(cx));
            glide.go(1., cx);
            cx.set_reduce_motion(true);
            assert_eq!((glide.value(cx), glide.is_on(cx)), (1., false));
        });
    }
}
