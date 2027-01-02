use okami_sim::{Cx, KinematicBody, behaviour};
use okami_visual::glam::Vec3;

/// Goes to and fro, waiting at each end: on an entity with a `KinematicBody` of infinite mass,
/// which carries who stands on it.
#[behaviour]
#[derive(Debug)]
pub struct Ferry {
    /// From where it's placed to the other end, metres.
    pub to: Vec3,
    /// One way takes this long, seconds,
    pub takes: f32,
    /// and it waits this long at each end.
    pub waits: f32,
    /// Where it was placed.
    #[state]
    home: Vec3,
}

impl Default for Ferry {
    fn default() -> Self {
        Self { to: Vec3::ZERO, takes: 4.0, waits: 2.0, home: Vec3::ZERO }
    }
}

#[behaviour]
impl Ferry {
    #[on(start)]
    fn begin(&mut self, cx: &mut Cx) {
        self.home = cx.transform(cx.me()).map_or(Vec3::ZERO, |(at, ..)| at);
    }

    #[on(tick)]
    fn go(&mut self, cx: &mut Cx) {
        let (me, dt) = (cx.me(), cx.dt());
        let (Some((at, ..)), Some(body)) = (cx.transform(me), cx.get::<KinematicBody>(me)) else { return };
        if dt <= 0.0 {
            return;
        }
        // By where it belongs at the step's end, not by adding up: it never drifts.
        let goal = self.home + self.to * along(cx.time() + f64::from(dt), self.takes, self.waits);
        cx.add_velocity(me, (goal - at) / dt - body.velocity);
    }
}

/// How far along it is at `time`: 0 where it's placed, 1 at the other end, starting and stopping gently.
fn along(time: f64, takes: f32, waits: f32) -> f32 {
    let (takes, waits) = (takes.max(0.1), waits.max(0.0));
    let leg = f64::from(takes) + f64::from(waits);
    let now = time.rem_euclid(2.0 * leg);
    let back = now >= leg;
    // In `f64` to here: rounded to `f32` first, the very end of a round would be the start of another way.
    let into = if back { now - leg } else { now } as f32;
    let gone = ((into - waits) / takes).clamp(0.0, 1.0);
    let gone = gone * gone * (3.0 - 2.0 * gone);
    if back { 1.0 - gone } else { gone }
}

#[cfg(test)]
mod tests {
    use super::along;

    #[test]
    fn it_waits_at_both_ends_and_goes_gently_between() {
        for (time, place) in [(0.0, 0.0), (1.9, 0.0), (4.0, 0.5), (6.0, 1.0), (7.9, 1.0), (10.0, 0.5), (11.99, 0.0), (16.0, 0.5)] {
            assert!((along(time, 4.0, 2.0) - place).abs() < 1e-3, "at {time}: {}", along(time, 4.0, 2.0));
        }
        // Never a jump, whatever it's set to.
        for (takes, waits) in [(4.0, 2.0), (1.0, 0.0), (0.0, -1.0)] {
            let places: Vec<f32> = (0..3000).map(|i| along(f64::from(i) * 0.005, takes, waits)).collect();
            assert!(places.windows(2).all(|w| (w[1] - w[0]).abs() < 0.1), "{takes} {waits}");
        }
    }
}
