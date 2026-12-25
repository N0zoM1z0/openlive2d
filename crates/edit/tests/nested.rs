//! Scenes in scenes and numbered pictures: made, read back, copied.

use std::path::{Path, PathBuf};

use l2d_edit::Error;
use l2d_edit::animation::{Animator, Target, ops};
use l2d_project::Project;
use l2d_project::animation::{Animation, Inner, Scene, Track, TrackKind};
use l2d_render::Image;
use serde_json::{Value, json};

/// A folder that is gone afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("l2d-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn pictures(folder: &Path, numbers: &[u32]) {
    for n in numbers {
        let mut image = Image::new(8, 6);
        image.data.fill([*n as u8, 0, 0, 255]);
        let file = std::fs::File::create(folder.join(format!("spark{n:02}.png"))).unwrap();
        image.write_png(file).unwrap();
    }
}

fn run(a: &mut Animator, op: Value) -> Result<Value, Error> {
    ops::run(a, &op).map(|mut v| v.remove(0))
}

fn view(a: &mut Animator) -> Animation {
    let data = a.write(None).unwrap();
    Project::read(&data).unwrap().animation().unwrap()
}

fn track<'a>(all: &'a Animation, scene: &str, name: &str) -> (&'a Scene, &'a Track) {
    let scene = all.scenes.iter().find(|s| s.name == scene).unwrap();
    (scene, scene.tracks.iter().find(|t| t.name == name).unwrap())
}

fn inner(t: &Track) -> &Inner {
    match &t.kind {
        TrackKind::Scene(i) => i,
        other => panic!("{other:?}"),
    }
}

fn two_scenes() -> Animator {
    let mut a = Animator::new(Target::Unity).unwrap();
    for (name, length) in [("outer", 100), ("spark", 20)] {
        let op = json!({"do": "create_scene", "name": name, "length": length, "size": [80, 60]});
        run(&mut a, op).unwrap();
    }
    a
}

#[test]
fn pictures_play_at_their_rate() {
    let folder = Folder::new("pictures");
    pictures(&folder.0, &[3, 4, 6]);
    let mut a = two_scenes();
    let op = json!({"do": "add_pictures", "scene": "spark", "folder": folder.0, "name": "sparks",
        "start": 2, "fps": 15, "repeat": true});
    let answer = run(&mut a, op).unwrap();
    assert_eq!(
        (&answer["pictures"], &answer["frames"]),
        (&json!(4), &json!(18))
    );
    let all = view(&mut a);
    let (_, t) = track(&all, "spark", "sparks");
    let TrackKind::Pictures { number, guide } = &t.kind else {
        panic!("{:?}", t.kind);
    };
    assert!(!guide);
    let shown: Vec<i32> = (2..12).map(|f| number.value(f64::from(f)) as i32).collect();
    assert_eq!(shown, [0, 0, 1, 1, 2, 2, 3, 3, 0, 0]);
    let place = t.placement.as_ref().unwrap();
    assert_eq!(place.anchor.value(0.0), [4.0, 3.0]);
    // The project remembers the folder.
    let stored = all.files.iter().find(|f| Some(&f.0) == t.file.as_ref());
    assert_eq!(Path::new(&stored.unwrap().1), folder.0);

    let nothing = json!({"do": "add_pictures", "scene": "spark", "folder": std::env::temp_dir()
        .join("l2d-no-such-folder")});
    assert!(run(&mut a, nothing).is_err());
}

#[test]
fn a_scene_plays_in_another_one() {
    let mut a = two_scenes();
    let add = |more: Value| {
        let mut op = json!({"do": "add_scene", "scene": "outer", "shows": "spark"});
        let more = more.as_object().unwrap().clone();
        op.as_object_mut().unwrap().extend(more);
        op
    };
    run(&mut a, add(json!({"start": 5}))).unwrap();
    run(
        &mut a,
        add(json!({"name": "again", "start": 5, "repeat": true})),
    )
    .unwrap();
    let work = json!({"do": "change_scene", "scene": "spark", "work_area": [4, 9]});
    run(&mut a, work).unwrap();
    run(
        &mut a,
        add(json!({"name": "part", "start": 10, "work_area": true})),
    )
    .unwrap();
    let back = json!({"name": "back", "remap": [[0, 19], [38, 0]]});
    run(&mut a, add(back)).unwrap();

    let all = view(&mut a);
    let spark = track(&all, "outer", "spark").1;
    let shown = |name: &str, frame: f64| {
        let t = track(&all, "outer", name).1;
        let scene = all.scenes.iter().find(|s| s.name == "spark").unwrap();
        assert_eq!(inner(t).scene, scene.guid);
        let there = t.covers(frame).then(|| inner(t).frame(scene, t, frame));
        there.flatten()
    };
    assert_eq!((spark.start, spark.duration), (5, 20));
    let at = |name| [4.0, 5.0, 24.0, 25.0, 45.0].map(|f| shown(name, f));
    assert_eq!(at("spark"), [None, Some(0.0), Some(19.0), None, None]);
    assert_eq!(
        at("again"),
        [None, Some(0.0), Some(19.0), Some(0.0), Some(0.0)]
    );
    let part = [9.0, 10.0, 15.0, 16.0].map(|f| shown("part", f));
    assert_eq!(part, [None, Some(4.0), Some(9.0), None]);
    let back = [0.0, 10.0, 38.0, 39.0].map(|f| shown("back", f));
    assert_eq!(back, [Some(19.0), Some(14.0), Some(0.0), None]);
    assert!(track(&all, "outer", "back").1.mute && !spark.mute);

    // Never in a circle, and nothing that is shown can go.
    let circle = json!({"do": "add_scene", "scene": "spark", "shows": "outer"});
    assert!(run(&mut a, circle).is_err());
    let itself = json!({"do": "add_scene", "scene": "spark", "shows": "spark"});
    assert!(run(&mut a, itself).is_err());
    assert!(run(&mut a, json!({"do": "delete_scene", "scene": "spark"})).is_err());

    // A copy shows the same scene; another project gets both.
    let copy = json!({"do": "copy_scene", "scene": "outer", "name": "copy"});
    run(&mut a, copy).unwrap();
    let all = view(&mut a);
    let guid = |s: &str| {
        all.scenes
            .iter()
            .find(|x| x.name == s)
            .unwrap()
            .guid
            .clone()
    };
    assert_eq!(inner(track(&all, "copy", "again").1).scene, guid("spark"));
    assert_ne!(guid("copy"), guid("outer"));

    let folder = Folder::new("nested");
    let file = folder.0.join("a.can3");
    std::fs::write(&file, a.write(None).unwrap()).unwrap();
    let mut b = Animator::new(Target::Unity).unwrap();
    let op = json!({"do": "import_scenes", "file": file, "scenes": ["outer"]});
    run(&mut b, op).unwrap();
    let all = view(&mut b);
    let names: Vec<&str> = all.scenes.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["outer", "spark"]);
    assert_eq!(
        inner(track(&all, "outer", "again").1).scene,
        all.scenes[1].guid
    );
    run(&mut a, json!({"do": "delete_scene", "scene": "copy"})).unwrap();
}
