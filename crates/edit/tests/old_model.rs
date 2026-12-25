//! Models of Cubism 2 as projects. The samples were written by the old
//! editor's own classes, and the old runtime drew them at some poses.

mod common;

use std::collections::HashSet;

use l2d_edit::Editor;
use l2d_edit::old_model::{Old, convert_moc};
use l2d_eval::Model;
use l2d_moc2::Kind;
use l2d_moc3::{Moc3, Sec};
use l2d_project::Project;
use l2d_project::export::{Settings, moc3};
use l2d_project::texture::Picture;

fn sample(name: &str) -> Option<Vec<u8>> {
    common::sample(&format!("cubism2/{name}"))
}

/// A picture that is different everywhere.
fn texture(side: usize) -> Picture {
    let pixel = |i: usize| [(i % side) as u8, (i / side) as u8, (i % 251) as u8, 255];
    Picture {
        width: side,
        height: side,
        pixels: (0..side * side).map(pixel).collect(),
    }
}

fn how(count: usize) -> Old {
    Old {
        name: "old".into(),
        textures: (0..count)
            .map(|i| (format!("texture_{i:02}"), texture(64)))
            .collect(),
        ..Old::default()
    }
}

fn export(e: &Editor) -> Moc3 {
    let project = Project::read(&e.write()).unwrap();
    let model = project.model().unwrap();
    let settings = Settings {
        version: 6,
        ..Settings::of(&model)
    };
    moc3(&model, &settings).unwrap().moc
}

/// One line of the old runtime.
struct Drawn {
    opacity: f32,
    points: Vec<f32>,
}

fn drawn(line: &str) -> Option<Drawn> {
    let rest = line.trim().strip_prefix("draw ")?;
    let (settings, points) = rest.split_once("points ")?;
    let opacity = settings.split(' ').find_map(|s| s.strip_prefix("opacity="));
    Some(Drawn {
        opacity: opacity?.parse().ok()?,
        points: points.split(' ').map(|v| v.parse().unwrap()).collect(),
    })
}

fn same_as_before(name: &str, textures: usize, slack: f32) {
    let (Some(moc), Some(text)) = (
        sample(&format!("{name}.moc")),
        sample(&format!("{name}.draw.txt")),
    ) else {
        return;
    };
    let old = l2d_moc2::Model::read(&moc).unwrap();
    let (e, ids, _) = convert_moc(&old, &how(textures)).unwrap();
    let new = export(&e);
    let (canvas, all) = (new.canvas, new.ids(Sec::MeshId).to_vec());
    let parameters = new.ids(Sec::ParameterId).to_vec();
    let model = Model::new(new);
    let text = String::from_utf8(text).unwrap();
    let mut poses = 0;
    for block in text.split("pose ").skip(1) {
        let mut lines = block.lines();
        let values = lines.next().unwrap().split(' ').map(|v| v.parse().unwrap());
        let mut pose = l2d_eval::Pose {
            parameters: vec![0.0; parameters.len()],
            ..model.default_pose()
        };
        for (p, v) in old.parameters.iter().zip(values) {
            let i = parameters
                .iter()
                .position(|id| *id == ids.parameters[&p.id]);
            let v: f32 = v;
            pose.parameters[i.unwrap()] = v.clamp(p.min, p.max);
        }
        let frame = model.evaluate(&pose);
        let lines: Vec<&str> = lines.collect();
        let want: Vec<Drawn> = lines.iter().filter_map(|l| drawn(l)).collect();
        // Draw orders by id; objects that are not there have none.
        let orders = lines.iter().find_map(|l| l.trim().strip_prefix("orders "));
        let words: Vec<&str> = orders.unwrap().split(' ').collect();
        let mut order: Vec<(i32, usize, &str)> = Vec::new();
        for (i, pair) in words.chunks_exact(2).enumerate() {
            let there = all.iter().position(|id| *id == ids.meshes[pair[0]]);
            match pair[1].parse::<i32>() {
                Ok(v) => {
                    order.push((v, i, pair[0]));
                    let Some(k) = there else { continue };
                    // The old runtime cuts to whole numbers after each parameter.
                    let new = frame.drawables[k].draw_order;
                    assert!((new - v).abs() <= 5, "{name}: {} {new} {v}", pair[0]);
                }
                Err(_) => assert!(there.is_none_or(|k| !frame.drawables[k].visible)),
            }
        }
        order.sort_unstable();
        assert_eq!(order.len(), want.len());
        for ((_, _, id), want) in order.iter().zip(&want) {
            let Some(k) = all.iter().position(|x| *x == ids.meshes[*id]) else {
                // Hidden parts are not exported.
                assert_eq!(want.opacity, 0.0, "{id}");
                continue;
            };
            let d = &frame.drawables[k];
            assert!((d.opacity - want.opacity).abs() < 1e-4, "{name}: {id}");
            for (p, q) in d.positions.chunks_exact(2).zip(want.points.chunks_exact(2)) {
                let x = p[0] * canvas.pixels_per_unit + canvas.origin_x;
                let y = canvas.origin_y - p[1] * canvas.pixels_per_unit;
                let miss = (x - q[0]).abs().max((y - q[1]).abs());
                let size = q[0].abs().max(q[1].abs()).max(100.0);
                assert!(miss < slack * size, "{name}: {id} {x},{y} {q:?}");
            }
        }
        poses += 1;
    }
    assert!(poses > 5);
}

#[test]
fn converted_models_move_as_before() {
    for v in 7..=11 {
        same_as_before(&format!("sample-v{v}"), 2, 1e-5);
    }
    same_as_before("chain-v11", 2, 1e-4);
}

/// Models that people made; what they should look like was computed by another
/// program from the same notes.
#[test]
fn real_models_move_as_before() {
    for name in ["haru01", "hijiki", "koharu", "miku", "shizuku"] {
        same_as_before(&format!("real-{name}"), 6, 1e-4);
    }
}

#[test]
fn what_the_files_hold() {
    let Some(data) = sample("sample-v11.moc") else {
        return;
    };
    let m = l2d_moc2::Model::read(&data).unwrap();
    assert_eq!((m.version, m.width, m.height), (11, 400, 300));
    let names: Vec<&str> = m.parameters.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(names, ["PARAM_ANGLE_X", "PARAM_ANGLE_Y", "PARAM_BREATH"]);
    assert_eq!(m.parameters[1].default, 5.0);
    assert_eq!(m.parts.len(), 3);
    assert!(m.parts[2].locked && !m.parts[0].locked && m.parts[0].visible);
    let joint = &m.parts[1].deformers[0];
    assert_eq!(joint.parent.as_deref(), Some("B FACE.01"));
    assert_eq!(joint.opacities, [1.0, 0.5, 1.0]);
    let Kind::Rotation(forms) = &joint.kind else {
        panic!("no rotation deformer")
    };
    assert_eq!((forms[2].origin, forms[2].scale), ([0.5, 0.75], 2.0));
    assert_eq!(forms[2].angle, 45.0);
    let face = m.meshes().find(|m| m.id == "D_FACE").unwrap();
    assert_eq!(face.masks, ["D_MASK", "D_TOP"]);
    assert_eq!((face.composition, face.culling), (1, false));
    assert_eq!(face.orders, [500, 601, 702, 803]);
    assert_eq!((face.keys.len(), face.forms.len()), (2, 4));

    // Damaged files are refused, wherever they end.
    for end in 0..data.len() {
        assert!(l2d_moc2::Model::read(&data[..end]).is_err(), "{end}");
    }
    let mut newer = data.clone();
    newer[3] = 12;
    assert!(l2d_moc2::Model::read(&newer).is_err());
    for i in 4..data.len() {
        // No panic, whatever comes out.
        let mut bad = data.clone();
        bad[i] ^= 0x55;
        let _ = l2d_moc2::Model::read(&bad);
    }
}

#[test]
fn ids_pictures_and_what_is_lost() {
    let Some(data) = sample("sample-v11.moc") else {
        return;
    };
    let mut old = l2d_moc2::Model::read(&data).unwrap();
    // Two ids that become the same, a parent that is not there, a parameter
    // that nobody defined, and a part that something else shows.
    old.parameters[2].id = "PARAM.ANGLE.X".into();
    old.parts[2].visible = false;
    let mut lost = old.parts[2].meshes[0].clone();
    (lost.id, lost.parent) = ("D_LOST".into(), Some("NOWHERE".into()));
    old.parts[0].meshes.push(lost);
    let settings = Old {
        needed: HashSet::from(["PARTS_02.BACK".to_owned()]),
        ..how(2)
    };
    let (e, ids, notes) = convert_moc(&old, &settings).unwrap();
    assert_eq!(ids.parameters["PARAM_ANGLE_X"], "ParamAngleX");
    assert_eq!(ids.parameters["PARAM.ANGLE.X"], "Param_angle_x");
    assert_eq!(ids.parameters["PARAM_BREATH"], "ParamBreath");
    assert_eq!(ids.deformers["B FACE.01"], "B_FACE_01");
    assert_eq!(ids.parts["PARTS_01_FACE_001"], "Part01Face001");
    let has = |text: &str| notes.iter().any(|n| n.contains(text));
    assert!(
        has("D_LOST") && has("PARAM_BREATH was not defined"),
        "{notes:?}"
    );
    assert!(!has("PARTS_02.BACK is hidden"));

    // The atlas is the old texture; each mesh has a picture of its own.
    let project = Project::read(&e.write()).unwrap();
    let model = project.model().unwrap();
    assert_eq!(model.atlases.len(), 2);
    let new = export(&e);
    let at = |id: &str| new.ids(Sec::MeshId).iter().position(|x| x == id).unwrap();
    assert_eq!(new.i32(Sec::MeshTexture)[at("D_MASK")], 1);
    let first = new.i32(Sec::MeshUvBegin)[at("D_FACE")] as usize;
    let uvs = &new.f32(Sec::Uv)[first..first + 4];
    assert_eq!(uvs, [0.125, 0.25, 0.625, 0.25]);

    let keep = Old {
        keep_ids: true,
        ..how(2)
    };
    let (_, ids, _) = convert_moc(&old, &keep).unwrap();
    assert_eq!(ids.parameters["PARAM_ANGLE_X"], "PARAM_ANGLE_X");
    assert_eq!(ids.parameters["PARAM.ANGLE.X"], "PARAM_ANGLE_X__0");
}

/// The old editor's classes wrote the same model as a project and as a `.moc`.
#[test]
fn a_project_of_the_old_editor_is_the_model_it_exports() {
    let (Some(project), Some(moc)) = (sample("project.cmox"), sample("project.moc")) else {
        return;
    };
    let p = l2d_moc2::Project::read(&project).unwrap();
    let mut made = p.model.clone();
    let real = l2d_moc2::Model::read(&moc).unwrap();
    for (a, b) in made.parts.iter_mut().zip(&real.parts) {
        for (a, b) in a.deformers.iter_mut().zip(&b.deformers) {
            let (Kind::Warp { forms: x, .. }, Kind::Warp { forms: y, .. }) = (&mut a.kind, &b.kind)
            else {
                continue;
            };
            // The old editor cuts curved cells into flat pieces, we do not.
            for (x, y) in x.iter_mut().flatten().zip(y.iter().flatten()) {
                assert!((*x - y).abs() < 0.02, "{}: {x} {y}", b.id);
                *x = *y;
            }
        }
    }
    made.version = real.version;
    assert_eq!(made, real);
    let sizes: Vec<usize> = p
        .textures
        .iter()
        .map(|(_, png)| Picture::read_png(png).unwrap().width)
        .collect();
    assert_eq!(sizes, [64, 32]);

    let (e, ids, notes) = convert_moc(&p.model, &Old::of(&p).unwrap()).unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    let new = Project::read(&e.write()).unwrap().model().unwrap();
    assert_eq!(new.name, "sample");
    let of = |old: &str| ids.parameters[old].clone();
    let p = new.parameters.iter().find(|p| p.id == of("PARAM_ANGLE_X"));
    assert_eq!(p.unwrap().name, "angle x");
    let part = |old: &str| new.parts.iter().find(|p| p.id == ids.parts[old]).unwrap();
    assert!(part("PARTS_01_SKETCH").own.sketch);
    assert_eq!(part("PARTS_01_FACE_001").name, "the face");
    let mesh = new.meshes.iter().find(|m| m.id == ids.meshes["D_FACE"]);
    assert_eq!(mesh.unwrap().name, "name of D_FACE");

    let damaged = [&project[..200], &[7; 40], &project[240..]].concat();
    for bad in [&damaged[..], &project[..project.len() / 2], &project[..4]] {
        assert!(l2d_moc2::Project::read(bad).is_err());
    }
}
