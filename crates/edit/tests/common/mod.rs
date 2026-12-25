//! What the tests of this crate share: samples, and a player for edited models.

use std::path::Path;

use l2d_edit::{Editor, Removal};
use l2d_eval::{Frame, Model, Pose};
use l2d_moc3::Sec;
use l2d_project::Project;
use l2d_project::export::{Settings, moc3};

#[allow(dead_code)]
pub fn sample(name: &str) -> Option<Vec<u8>> {
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re-cache/samples");
    let data = std::fs::read(samples.join(name)).ok();
    if data.is_none() {
        eprintln!("no sample, skipped");
    }
    data
}

#[allow(dead_code)]
pub const FREE: &str = "proj/hiyori_en/hiyori_free/hiyori_free_t08.cmo3";
#[allow(dead_code)]
pub const REN: &str = "proj/ren_en/ren_t01.cmo3";
/// A folder with a runtime model.
#[allow(dead_code)]
pub const RUNTIME: &str = "native/Hiyori";

#[allow(dead_code)]
pub struct Player {
    pub model: Model,
    pub ids: Vec<String>,
    pub defaults: Vec<f32>,
    pub ranges: Vec<[f32; 2]>,
}

#[allow(dead_code)]
impl Player {
    pub fn new(e: &Editor) -> Self {
        let project = Project::read(&e.write()).unwrap();
        let model = project.model().unwrap();
        let settings = Settings {
            version: 6,
            ..Settings::of(&model)
        };
        let moc = moc3(&model, &settings).unwrap().moc;
        let both = |a: Sec, b: Sec| {
            let pairs = moc.f32(a).iter().zip(moc.f32(b));
            pairs.map(|(a, b)| [*a, *b]).collect()
        };
        Player {
            ids: moc.ids(Sec::ParameterId).to_vec(),
            defaults: moc.f32(Sec::ParameterDefault).to_vec(),
            ranges: both(Sec::ParameterMin, Sec::ParameterMax),
            model: Model::new(moc),
        }
    }

    /// Values by id for some poses; the same ones every time.
    pub fn poses(&self, count: usize) -> Vec<Vec<(String, f32)>> {
        let mut seed = 12345u64;
        let mut random = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 40) as f32 / (1u64 << 24) as f32
        };
        let one = |r: &mut dyn FnMut() -> f32| {
            let all = self.ids.iter().zip(&self.ranges);
            let all = all.map(|(id, [a, b])| (id.clone(), a + (b - a) * r()));
            all.collect()
        };
        (0..count).map(|_| one(&mut random)).collect()
    }

    pub fn at(&self, pose: &[(String, f32)]) -> Frame {
        let mut values = self.defaults.clone();
        for (id, v) in pose {
            if let Some(i) = self.ids.iter().position(|x| x == id) {
                values[i] = *v;
            }
        }
        self.model.evaluate(&Pose {
            parameters: values,
            ..self.model.default_pose()
        })
    }
}

#[allow(dead_code)]
/// Largest distance of vertices, opacities and colors, in units of the model.
pub fn distance(a: &Frame, b: &Frame) -> f32 {
    assert_eq!(a.drawables.len(), b.drawables.len());
    let mut most = 0.0f32;
    for (a, b) in a.drawables.iter().zip(&b.drawables) {
        assert_eq!(a.visible, b.visible);
        let points = a.positions.iter().zip(&b.positions);
        points.for_each(|(a, b)| most = most.max((a - b).abs()));
        most = most.max((a.opacity - b.opacity).abs());
    }
    most
}

#[allow(dead_code)]
pub type Points = Vec<(String, Vec<[f32; 2]>)>;

/// Vertices of all meshes in canvas pixels.
#[allow(dead_code)]
pub struct Canvas {
    pub player: Player,
    pub ids: Vec<String>,
    pub unit: f32,
    pub origin: [f32; 2],
    pub middle: [f32; 2],
}

#[allow(dead_code)]
impl Canvas {
    pub fn new(e: &Editor) -> Self {
        let model = Project::read(&e.write()).unwrap().model().unwrap();
        let settings = l2d_project::export::Settings::of(&model);
        let moc = l2d_project::export::moc3(&model, &settings).unwrap().moc;
        Canvas {
            player: Player::new(e),
            ids: moc.ids(l2d_moc3::Sec::MeshId).to_vec(),
            unit: moc.canvas.pixels_per_unit,
            origin: [moc.canvas.origin_x, moc.canvas.origin_y],
            middle: [model.width as f32 / 2.0, model.height as f32 / 2.0],
        }
    }

    pub fn at(&self, pose: &[(String, f32)]) -> Points {
        let frame = self.player.at(pose);
        // Up is positive in runtime files.
        let place = |p: &[f32; 2]| {
            let [x, y] = p.map(|v| v * self.unit);
            [self.origin[0] + x, self.origin[1] - y]
        };
        let points =
            |d: &l2d_eval::Drawable| d.positions.as_chunks::<2>().0.iter().map(place).collect();
        let meshes = frame.drawables.iter().map(points);
        self.ids.iter().cloned().zip(meshes).collect()
    }

    pub fn pose(&self, at: &[(&str, f32)]) -> Points {
        let at: Vec<(String, f32)> = at.iter().map(|(i, v)| ((*i).to_owned(), *v)).collect();
        self.at(&at)
    }
}

/// Largest distance of vertices in pixels.
#[allow(dead_code)]
pub fn largest(a: &Points, b: &Points) -> f32 {
    assert_eq!(a.len(), b.len());
    let mut most = 0.0f32;
    for ((id, a), (other, b)) in a.iter().zip(b) {
        assert_eq!((id, a.len()), (other, b.len()));
        for (a, b) in a.iter().zip(b) {
            most = most.max((a[0] - b[0]).abs()).max((a[1] - b[1]).abs());
        }
    }
    most
}

/// Every object is in one part, and the part and the object agree on it.
#[allow(dead_code)]
pub fn tree_is_whole(e: &Editor) {
    let model = Project::read(&e.write()).unwrap().model().unwrap();
    let mut seen = std::collections::HashMap::new();
    for p in &model.parts {
        for c in &p.own.children {
            let other = seen.insert(c.clone(), &p.guid);
            assert!(other.is_none(), "{c:?} is in two parts");
        }
    }
    let meshes = model.meshes.iter().map(|o| (&o.id, &o.guid, &o.parent));
    let parts = model.parts.iter().map(|o| (&o.id, &o.guid, &o.parent));
    let deformers = model.deformers.iter().map(|o| (&o.id, &o.guid, &o.parent));
    for (id, guid, parent) in meshes.chain(parts).chain(deformers) {
        if *guid != model.root_part {
            assert_eq!(seen.get(guid).copied(), parent.as_ref(), "{id}");
        }
    }
}

/// The drawing of a model alone: every mesh as it is at the default values,
/// without deformers, keys and masks.
#[allow(dead_code)]
pub fn bare(data: &[u8]) -> Editor {
    let mut e = Editor::open(data).unwrap();
    let model = Project::read(data).unwrap().model().unwrap();
    let deformers: Vec<String> = model.deformers.iter().map(|d| d.id.clone()).collect();
    e.delete_objects(&deformers, Removal::Keep).unwrap();
    e
}
