//! One model for a web page: bytes in, vertices out. The page draws them, see
//! `web/mascot.js`; `web/build.sh` makes the WebAssembly file.

use l2d_eval::Model;
use l2d_moc3::{Count, Moc3, Sec};
use l2d_play::{Blink, Breath, Expression, Motion, Physics, PhysicsFile, Player, State};
use std::rc::Rc;

#[cfg(target_arch = "wasm32")]
mod exports;

/// Numbers in `Stage::meshes` for each mesh: texture, first vertex, vertices, first index,
/// indices, flags, first mask, masks, blend mode, first texture coordinate.
pub const FACTS: usize = 10;

pub struct Stage {
    model: Model,
    player: Player,
    /// x, y of all vertices in pixels of the canvas, mesh after mesh.
    pub points: Vec<f32>,
    /// For each mesh: visible, opacity, multiply color, screen color.
    pub looks: Vec<f32>,
    /// The meshes from back to front.
    pub order: Vec<u32>,
    /// What the page asks for, by parameter; NaN: nothing.
    pub wanted: Vec<f32>,
    /// What the page adds to motions and expressions, by parameter.
    pub added: Vec<f32>,
    pub meshes: Vec<i32>,
    /// JSON: size of the canvas, number of offscreens, names of the parameters.
    pub text: String,
}

impl Stage {
    /// `physics` is empty for a model without. `seed` decides when the eyes blink.
    pub fn open(moc: &[u8], physics: &[u8], seed: u32) -> Option<Stage> {
        let moc = Moc3::read(moc).ok()?;
        let mut player = Player::new(State::new(&moc));
        if !physics.is_empty() {
            let file = PhysicsFile::read(physics).ok()?;
            player.physics = Some(Physics::new(&file, &player.state));
        }
        let eyes = ["ParamEyeLOpen", "ParamEyeROpen"];
        let eyes = eyes
            .iter()
            .filter_map(|id| player.state.known_parameter(id))
            .collect();
        player.blink = Some(Blink::new(eyes, l2d_play::random_numbers(seed.into())));
        player.breath = Some(Breath::new(&mut player.state));
        let n = moc.count(Count::Meshes);
        let mut meshes = Vec::with_capacity(FACTS * n);
        let mut first = 0;
        for i in 0..n {
            let of = |s: Sec| moc.i32(s)[i];
            let flags = i32::from(moc.u8(Sec::MeshFlags)[i]);
            let mode = moc
                .i32(Sec::MeshBlendMode)
                .get(i)
                .copied()
                .unwrap_or(flags & 3);
            meshes.extend([of(Sec::MeshTexture), first, of(Sec::MeshVertexLen)]);
            meshes.extend([of(Sec::MeshIndexBegin), of(Sec::MeshIndexLen), flags]);
            meshes.extend([
                of(Sec::MeshMaskBegin),
                of(Sec::MeshMaskLen),
                mode,
                of(Sec::MeshUvBegin),
            ]);
            first += of(Sec::MeshVertexLen);
        }
        let ids: Vec<String> = moc
            .ids(Sec::ParameterId)
            .iter()
            .map(|v| format!("{v:?}"))
            .collect();
        let text = format!(
            "{{\"canvas\":[{},{}],\"offscreens\":{},\"parameters\":[{}]}}",
            moc.canvas.width,
            moc.canvas.height,
            moc.count(Count::Offscreens),
            ids.join(",")
        );
        let count = player.state.parameter_count();
        Some(Stage {
            model: Model::new(moc),
            player,
            points: vec![0.0; 2 * first as usize],
            looks: vec![0.0; 8 * n],
            order: vec![0; n],
            wanted: vec![f32::NAN; count],
            added: vec![0.0; count],
            meshes,
            text,
        })
    }

    /// Go on by `dt` seconds and lay out the vertices.
    pub fn step(&mut self, dt: f32) {
        let p = &mut self.player;
        p.held.clear();
        p.held.extend(
            self.wanted
                .iter()
                .copied()
                .enumerate()
                .filter(|(_, v)| !v.is_nan()),
        );
        p.added.clear();
        p.added.extend(
            self.added
                .iter()
                .copied()
                .enumerate()
                .filter(|(_, v)| *v != 0.0),
        );
        p.advance(dt);
        let frame = self.model.evaluate(&p.state.pose());
        let c = self.model.moc().canvas;
        let mut out = self.points.chunks_exact_mut(2);
        for (d, look) in frame.drawables.iter().zip(self.looks.chunks_exact_mut(8)) {
            for (p, to) in d.positions.chunks_exact(2).zip(&mut out) {
                to[0] = p[0] * c.pixels_per_unit + c.origin_x;
                to[1] = c.origin_y - p[1] * c.pixels_per_unit;
            }
            look[0] = f32::from(d.visible);
            look[1] = d.opacity;
            look[2..5].copy_from_slice(&d.multiply);
            look[5..8].copy_from_slice(&d.screen);
        }
        for (i, to) in self.order.iter_mut().enumerate() {
            *to = i as u32;
        }
        self.order.sort_by_key(|&i| frame.render_orders[i as usize]);
    }

    /// Play a motion3.json file; false when it cannot be read.
    pub fn motion(&mut self, file: &[u8], looped: bool) -> bool {
        let Ok(m) = Motion::read(file) else {
            return false;
        };
        self.player.start_motion(Rc::new(m), looped);
        true
    }

    /// Show an exp3.json file until the next one; false when it cannot be read.
    pub fn expression(&mut self, file: &[u8]) -> bool {
        let Ok(e) = Expression::read(file) else {
            return false;
        };
        self.player.start_expression(Rc::new(e));
        true
    }

    /// Whether a motion plays.
    pub fn busy(&self) -> bool {
        !self.player.motions.is_idle()
    }

    pub fn moc(&self) -> &Moc3 {
        self.model.moc()
    }

    /// The parameters after the last step.
    pub fn values(&self) -> &[f32] {
        &self.player.state.parameters
    }
}
