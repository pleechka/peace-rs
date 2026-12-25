//! Movement of the level bars. Windows reports a new level every 10 to 100 ms;
//! the bar glides towards it on every frame instead of jumping.

const ATTACK: f32 = 0.012;
const RELEASE: f32 = 0.110;
const HOLD: f32 = 1.2;

#[derive(Default, Clone, Copy)]
pub struct Bar {
    pub level: f32,
    pub peak: f32,
    held: f32,
}

impl Bar {
    /// Moves the bar `dt` seconds towards `target`; the speed does not depend on the frame rate.
    pub fn step(&mut self, target: f32, dt: f32) {
        let time = if target > self.level { ATTACK } else { RELEASE };
        self.level += (target - self.level) * (1.0 - (-dt / time).exp());
        if self.level < 0.0005 && target == 0.0 {
            self.level = 0.0;
        }
        self.held += dt;
        if self.level >= self.peak {
            (self.peak, self.held) = (self.level, 0.0);
        } else if self.held > HOLD {
            self.peak = (self.peak - dt * 0.6).max(self.level);
        }
    }

    /// False only at rest in silence. A bar that has just reached its target is not
    /// at rest: with sound playing the next level is already on its way.
    pub fn moving(&self, target: f32) -> bool {
        target > 0.0 || self.level > 0.0 || self.peak > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(fps: f32, seconds: f32, target: f32, from: f32) -> Bar {
        let mut b = Bar { level: from, ..Default::default() };
        for _ in 0..(fps * seconds) as u32 { b.step(target, 1.0 / fps); }
        b
    }

    #[test]
    fn same_movement_at_any_frame_rate() {
        for (target, from) in [(1.0, 0.0), (0.0, 1.0)] {
            assert!((run(60.0, 0.1, target, from).level - run(165.0, 0.1, target, from).level).abs() < 0.02);
        }
    }

    #[test]
    fn rises_fast_and_falls_gently() {
        assert!(run(165.0, 0.05, 1.0, 0.0).level > 0.95);
        let falling = run(165.0, 0.05, 0.0, 1.0).level;
        assert!((0.5..0.8).contains(&falling), "{falling}");
    }

    #[test]
    fn stays_awake_while_sound_plays() {
        assert!(run(60.0, 5.0, 0.3, 0.3).moving(0.3));
    }

    #[test]
    fn comes_to_rest() {
        let b = run(60.0, 5.0, 0.0, 1.0);
        assert!(!b.moving(0.0) && b.level == 0.0 && b.peak == 0.0);
    }
}
