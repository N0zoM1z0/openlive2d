//! Looks of objects at frames, without parameters.

mod common;

use std::path::PathBuf;

use common::{REN, sample};
use l2d_edit::animation::{Animator, Target, ops};
use l2d_edit::{Editor, Error, compile};
use l2d_eval::{Frame, Model};
use l2d_moc3::Sec;
use l2d_project::animation::{Scene, TrackKind};
use l2d_project::forms::{Fitted, Forms};
use l2d_project::model::Deformer;
use l2d_project::motion::{Settings, motion3};
use l2d_project::{Guid, Project, export};
use serde_json::{Value, json};

fn file() -> Option<PathBuf> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../re-cache/samples");
    let path = PathBuf::from(folder).join(REN);
    path.is_file().then_some(path)
}

fn run(a: &mut Animator, op: Value) -> Result<Value, Error> {
    ops::run(a, &op).map(|mut v| v.remove(0))
}

fn scene(a: &mut Animator) -> Scene {
    let project = Project::read(&a.write(None).unwrap()).unwrap();
    project.animation().unwrap().scenes.remove(0)
}

fn forms(s: &Scene) -> &Forms {
    let mut all = s.tracks.iter();
    let found = all.find_map(|t| match &t.kind {
        TrackKind::Model(m) => Some(&m.forms),
        _ => None,
    });
    found.unwrap()
}

/// A model as players see it.
struct Shown {
    model: Model,
    objects: l2d_project::Model,
}

impl Shown {
    fn new(data: &[u8]) -> Self {
        let (project, model, _) = compile::ready(Project::read(data).unwrap(), false).unwrap();
        let settings = export::Settings {
            version: l2d_moc3::LATEST_VERSION,
            ..export::Settings::of(&model)
        };
        let (made, _) = compile::compile(&project, &model, &settings).unwrap();
        Shown {
            model: Model::new(made.moc),
            objects: made.model,
        }
    }

    fn at(&self, s: &Scene, frame: f64) -> Frame {
        let mut all = s.tracks.iter();
        let track = all.find(|t| matches!(t.kind, TrackKind::Model(_)));
        let mut pose = track.unwrap().pose(&self.model, frame);
        let unit = self.model.moc().canvas.pixels_per_unit;
        let fitted = Fitted::new(forms(s), &self.objects, unit);
        assert!(fitted.notes.is_empty(), "{:?}", fitted.notes);
        pose.changes = fitted.at(frame);
        self.model.evaluate(&pose)
    }

    fn mesh(&self, id: &str) -> usize {
        let ids = self.model.moc().ids(Sec::MeshId);
        ids.iter().position(|i| i == id).unwrap()
    }
}

/// Largest distance of vertices in pixels.
fn far(m: &Shown, a: &Frame, b: &Frame) -> f32 {
    let unit = m.model.moc().canvas.pixels_per_unit;
    let all = a.drawables.iter().zip(&b.drawables);
    let all = all.flat_map(|(a, b)| a.positions.iter().zip(&b.positions));
    all.map(|(a, b)| (a - b).abs() * unit).fold(0.0, f32::max)
}

/// How far a mesh went from one picture to another, when all of it went the
/// same way.
fn way(m: &Shown, id: &str, a: &Frame, b: &Frame) -> [f32; 2] {
    let unit = m.model.moc().canvas.pixels_per_unit;
    let i = m.mesh(id);
    let pairs = a.drawables[i]
        .positions
        .iter()
        .zip(&b.drawables[i].positions);
    let all: Vec<f32> = pairs.map(|(a, b)| (b - a) * unit).collect();
    let first = [all[0], all[1]];
    for v in all.as_chunks::<2>().0 {
        assert!((0..2).all(|k| (v[k] - first[k]).abs() < 0.02), "{v:?}");
    }
    [first[0], -first[1]]
}

fn near(a: [f32; 2], b: [f32; 2]) -> bool {
    (0..2).all(|k| (a[k] - b[k]).abs() < 0.02)
}

/// Things that look the same apart from their places.
fn same_look(a: &Frame, b: &Frame) {
    assert_eq!(a.render_orders, b.render_orders);
    for (i, (x, y)) in a.drawables.iter().zip(&b.drawables).enumerate() {
        assert_eq!((x.visible, x.draw_order), (y.visible, y.draw_order), "{i}");
        assert!((x.opacity - y.opacity).abs() < 1e-5, "{i}");
        for k in 0..3 {
            assert!((x.multiply[k] - y.multiply[k]).abs() < 1e-4, "{i}");
            assert!((x.screen[k] - y.screen[k]).abs() < 1e-4, "{i}");
        }
    }
}

fn animator() -> Option<Animator> {
    let mut a = Animator::new(Target::Unity).unwrap();
    let new = json!({"do": "create_scene", "name": "s", "model": file()?, "length": 41});
    run(&mut a, new).unwrap();
    Some(a)
}

/// A mesh with a rotation deformer and a warp somewhere above it that are not
/// on the canvas themselves.
fn chain(model: &l2d_project::Model) -> [String; 3] {
    let glued = |g: &Guid| model.glues.iter().any(|x| x.own.meshes.contains(g));
    for m in &model.meshes {
        let find = |g: &Guid| model.deformers.iter().find(|d| d.guid == *g);
        let first = m.deformer.as_ref().and_then(find);
        let above = std::iter::successors(first, |d| d.deformer.as_ref().and_then(find));
        let above: Vec<_> = above.filter(|d| !d.on_root()).collect();
        let is_warp = |d: &Deformer| matches!(d, Deformer::Warp { .. });
        let warp = above.iter().find(|d| is_warp(&d.own));
        let turning = above.iter().find(|d| !is_warp(&d.own));
        if let (Some(w), Some(r)) = (warp, turning)
            && m.visible
            && !glued(&m.guid)
        {
            return [m.id.clone(), w.id.clone(), r.id.clone()];
        }
    }
    panic!("no such mesh");
}

fn typed(data: &[u8]) -> l2d_project::Model {
    Project::read(data).unwrap().model().unwrap()
}

/// At the default pose a form at a frame is what the same change makes of the
/// forms at the keys. Each change counts for the next one.
#[test]
fn a_form_at_a_frame_is_like_the_same_change_in_the_model() {
    let (Some(mut a), Some(data)) = (animator(), sample(REN)) else {
        return;
    };
    let shown = Shown::new(&data);
    let [mesh, warp, turning] = chain(&typed(&data));
    let mut e = Editor::open(&data).unwrap();
    for (id, change) in [
        (
            &turning,
            json!({"move": [30, -20], "rotate": 12, "scale_by": [1.2, 1.2],
            "opacity": 0.5, "multiply": [0.5, 1, 1]}),
        ),
        (
            &warp,
            json!({"rotate": -9, "scale_by": [1.1, 0.9], "opacity": 0.75,
            "screen": [0.25, 0, 0.5]}),
        ),
        (
            &mesh,
            json!({"move": [-25, 40], "rotate": 20, "opacity": 0.8, "order": 700,
            "multiply": [0.5, 0.25, 1]}),
        ),
        // On top of what is there.
        (&turning, json!({"move": [5, 5]})),
    ] {
        let mut op = change;
        op["object"] = json!(id);
        op["do"] = json!("change_forms");
        l2d_edit::ops::run(&mut e, &op).unwrap();
        op["do"] = json!("set_form");
        op["frame"] = json!(10);
        run(&mut a, op).unwrap();
    }
    let s = scene(&mut a);
    assert_eq!(forms(&s).all.len(), 3);
    let other = Shown::new(&e.write());
    let want = other.model.evaluate(&other.model.default_pose());
    let is = shown.at(&s, 10.0);
    let rest = shown.model.evaluate(&shown.model.default_pose());
    assert!(far(&shown, &rest, &is) > 20.0);
    assert_eq!(is.drawables[shown.mesh(&mesh)].draw_order, 700);
    let miss = far(&shown, &want, &is);
    assert!(miss < 0.05, "{miss}");
    same_look(&want, &is);
    // One form holds for the whole scene.
    assert_eq!(shown.at(&s, 0.0), is);
    assert_eq!(shown.at(&s, 40.0), is);
}

#[test]
fn forms_come_and_go() {
    let (Some(mut a), Some(data)) = (animator(), sample(REN)) else {
        return;
    };
    let shown = Shown::new(&data);
    let [mesh, warp, _] = chain(&typed(&data));
    let rest = shown.at(&scene(&mut a), 0.0);
    let set = |frame: i32, more: Value| {
        let mut op = json!({"do": "set_form", "object": mesh, "frame": frame, "on_canvas": true});
        for (k, v) in more.as_object().unwrap() {
            op[k] = v.clone();
        }
        op
    };
    run(&mut a, set(10, json!({"reset": true}))).unwrap();
    run(&mut a, set(20, json!({"move": [30, -20], "order": 640}))).unwrap();
    run(&mut a, set(30, json!({"reset": true, "curve": "step"}))).unwrap();
    let s = scene(&mut a);
    for (frame, share) in [
        (0, 0.0),
        (10, 0.0),
        (15, 0.5),
        (20, 1.0),
        (28, 0.2),
        (30, 0.0),
        (40, 0.0),
    ] {
        let is = way(&shown, &mesh, &rest, &shown.at(&s, f64::from(frame)));
        assert!(near(is, [30.0 * share, -20.0 * share]), "{frame}: {is:?}");
    }
    let order = |s: &Scene, f| shown.at(s, f).drawables[shown.mesh(&mesh)].draw_order;
    let was = rest.drawables[shown.mesh(&mesh)].draw_order;
    assert_eq!(order(&s, 20.0), 640);
    assert_eq!(order(&s, 15.0), was + (640 - was) / 2);

    // The way to the next form: at once, or slower at its ends.
    run(&mut a, set(10, json!({"curve": "step"}))).unwrap();
    let is = way(&shown, &mesh, &rest, &shown.at(&scene(&mut a), 19.0));
    assert!(near(is, [0.0, 0.0]), "{is:?}");
    run(&mut a, set(10, json!({"curve": "smooth"}))).unwrap();
    let is = way(&shown, &mesh, &rest, &shown.at(&scene(&mut a), 12.0));
    assert!(is[0] > 0.5 && is[0] < 5.9, "{is:?}");

    // Copies, moved ones, and all of them with their track.
    let copy = json!({"do": "move_forms", "frames": [20, 20], "by": 15, "copy": true});
    assert_eq!(run(&mut a, copy).unwrap()["forms"], 1);
    run(
        &mut a,
        json!({"do": "move_forms", "objects": [mesh], "frames": [10, 20], "by": -5}),
    )
    .unwrap();
    run(
        &mut a,
        json!({"do": "copy_scene", "scene": "#1", "name": "other"}),
    )
    .unwrap();
    run(&mut a, json!({"do": "move_track", "scene": "#1", "by": 2})).unwrap();
    let s = scene(&mut a);
    let frames: Vec<i32> = forms(&s).all[0].keys.iter().map(|k| k.0).collect();
    assert_eq!(frames, [7, 17, 32, 37]);
    let times: Vec<_> = forms(&s).all[0]
        .time
        .keys
        .iter()
        .map(|k| (k.frame, k.value))
        .collect();
    assert_eq!(times, [(7, 7.0), (17, 17.0), (32, 32.0), (37, 37.0)]);
    let is = way(&shown, &mesh, &rest, &shown.at(&s, 37.0));
    assert!(near(is, [30.0, -20.0]), "{is:?}");
    // The other scene has its own ones.
    let project = Project::read(&a.write(None).unwrap()).unwrap();
    let scenes = project.animation().unwrap().scenes;
    let frames: Vec<i32> = forms(&scenes[1]).all[0].keys.iter().map(|k| k.0).collect();
    assert_eq!(frames, [5, 15, 30, 35]);

    // A warp that moves on the canvas takes along what is in it, like one that
    // moves in its deformer.
    let mut two = animator().unwrap();
    let untouched = two.write(None).unwrap();
    let mut shapes = Vec::new();
    for on_canvas in [false, true] {
        let op = json!({"do": "set_form", "object": warp, "frame": 3, "move": [12, 7],
            "on_canvas": on_canvas});
        run(&mut two, op).unwrap();
        shapes.push(shown.at(&scene(&mut two), 3.0));
        run(&mut two, json!({"do": "delete_forms"})).unwrap();
    }
    assert!(far(&shown, &rest, &shapes[0]) > 6.0);
    let miss = far(&shown, &shapes[0], &shapes[1]);
    assert!(miss < 0.05, "{miss}");

    // Motions cannot have them.
    let track = s
        .tracks
        .iter()
        .find(|t| matches!(t.kind, TrackKind::Model(_)));
    let made = motion3(&s, track.unwrap(), &Settings::default()).unwrap();
    assert!(
        made.notes.iter().any(|n| n.contains("forms")),
        "{:?}",
        made.notes
    );

    // What is taken away leaves nothing behind.
    assert!(two.write(None).unwrap() == untouched);
    let wrong = json!({"do": "delete_forms", "scene": "#1", "objects": [warp]});
    let error = run(&mut a, wrong).unwrap_err().to_string();
    assert!(error.contains(&mesh), "{error}");
}

/// Forms stay away from objects that are not what they were.
#[test]
fn forms_do_not_fit_other_objects() {
    let (Some(mut a), Some(data)) = (animator(), sample(REN)) else {
        return;
    };
    let [mesh, warp, _] = chain(&typed(&data));
    for id in [&mesh, &warp] {
        run(
            &mut a,
            json!({"do": "set_form", "object": id, "frame": 5, "move": [9, 9]}),
        )
        .unwrap();
    }
    let s = scene(&mut a);
    let mut e = Editor::open(&data).unwrap();
    let ops = json!([{"do": "divide_warp", "warp": warp, "size": [7, 7]},
        {"do": "set_deformer", "object": mesh}]);
    l2d_edit::ops::run(&mut e, &ops).unwrap();
    let other = Shown::new(&e.write());
    let unit = other.model.moc().canvas.pixels_per_unit;
    let fitted = Fitted::new(forms(&s), &other.objects, unit);
    assert_eq!(fitted.notes.len(), 2, "{:?}", fitted.notes);
    assert_eq!(*fitted.at(5.0), l2d_eval::Changes::default());
    // Lines and glues have none; frames lie in the scene.
    for op in [
        json!({"do": "set_form", "object": mesh, "frame": 41}),
        json!({"do": "set_form", "object": "Nobody", "frame": 4}),
        json!({"do": "set_form", "object": mesh, "frame": 4, "opacity": 2}),
        json!({"do": "set_form", "object": mesh, "frame": 4, "angle": 2}),
    ] {
        assert!(run(&mut a, op.clone()).is_err(), "{op}");
    }
}
