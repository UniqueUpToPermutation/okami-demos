use okami_ecs::Entity;
use okami_sim::{Cx, behaviour};
use okami_visual::{InstanceValues, Light, Param, ParticleEmitter};

use crate::{Crystal, Signal};

/// How bright it is with all of its crystals but one, to 1 for burning.
const NEARLY: f32 = 0.4;

/// Shines brighter with every [`Crystal`] of its scene that's taken. With all of them it burns, then
/// sends them home. It's where they circle; its parts are entities found by name: `beacon gem` (its
/// material's `glow`), `beacon light` (a `Light`) and `beacon sparks` (a `ParticleEmitter`, its
/// `rate` 0 in the scene).
#[behaviour]
#[derive(Debug)]
pub struct Beacon {
    /// How long it burns, seconds.
    pub burns_for: f32,
    /// Its light's intensity while it burns.
    pub intensity: f32,
    /// Sparks a second while it burns.
    pub sparks: f32,
    /// How bright it is now: 0 to 1.
    #[state]
    pub lit: f32,
    #[state]
    pub burning: bool,
}

impl Default for Beacon {
    fn default() -> Self {
        Self { burns_for: 12.0, intensity: 14.0, sparks: 160.0, lit: 0.0, burning: false }
    }
}

#[behaviour]
impl Beacon {
    #[on(start)]
    fn begin(&mut self, cx: &mut Cx) {
        self.show(cx);
    }

    #[on(tick)]
    fn shine(&mut self, cx: &mut Cx) {
        let (taken, all) = counted(cx);
        let goal = match self.burning {
            true => 1.0,
            false => NEARLY * taken as f32 / all.max(1) as f32,
        };
        if (goal - self.lit).abs() > 1e-4 {
            self.lit += (goal - self.lit) * (1.0 - (-2.5 * cx.dt()).exp());
            self.show(cx);
        }
    }

    #[on(tick)]
    async fn burn(&mut self, cx: &mut Cx) {
        let (taken, all) = counted(cx);
        if self.burning || all == 0 || taken < all {
            return;
        }
        log::info!("ruins: all {all} crystals, the beacon burns");
        self.burning = true;
        sparks(cx, self.sparks);
        cx.wait(self.burns_for).await;
        sparks(cx, 0.0);
        let crystals: Vec<Entity> = cx.in_scene::<Crystal>().map(|(crystal, _)| crystal).collect();
        for crystal in crystals {
            cx.send(crystal, Signal::CrystalHome);
        }
        // They hear it in this step; only then is it out, or it would burn again.
        cx.wait(0.5).await;
        self.burning = false;
    }

    fn show(&self, cx: &mut Cx) {
        if let Some(gem) = cx.named("beacon gem") {
            cx.set(gem, InstanceValues::new().with(Param::<f32>::new("glow"), self.lit));
        }
        if let Some((entity, light)) = cx.named("beacon light").and_then(|e| Some((e, *cx.get::<Light>(e)?))) {
            cx.set(entity, Light { intensity: self.intensity * self.lit, ..light });
        }
    }
}

/// How many crystals are taken, and how many there are.
fn counted(cx: &Cx) -> (usize, usize) {
    cx.in_scene::<Crystal>().fold((0, 0), |(taken, all), (_, crystal)| (taken + usize::from(crystal.taken), all + 1))
}

fn sparks(cx: &mut Cx, rate: f32) {
    let Some(sparks) = cx.named("beacon sparks") else { return };
    if let Some(emitter) = cx.get::<ParticleEmitter>(sparks) {
        cx.set(sparks, ParticleEmitter { rate: Some(rate), ..emitter.clone() });
    }
}
