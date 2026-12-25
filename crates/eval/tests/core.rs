//! Compares the evaluator with results of the reference's runtime library.
//!
//! `scripts/core-oracle.sh` makes them; without them the test does nothing.

use std::path::{Path, PathBuf};

use l2d_eval::{Model, Pose};
use l2d_moc3::Moc3;

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn word(&mut self) -> [u8; 4] {
        let (a, b) = self
            .0
            .split_first_chunk()
            .expect("the oracle file is complete");
        self.0 = b;
        *a
    }
    fn i32(&mut self) -> i32 {
        i32::from_le_bytes(self.word())
    }
    fn f32s(&mut self, n: usize) -> Vec<f32> {
        (0..n).map(|_| f32::from_le_bytes(self.word())).collect()
    }
    fn i32s(&mut self, n: usize) -> Vec<i32> {
        (0..n).map(|_| self.i32()).collect()
    }
}

/// Largest difference and the number of values beyond the tolerance.
#[derive(Default)]
struct Diff {
    max: f32,
    at: String,
    bad: usize,
    all: usize,
}

impl Diff {
    fn add(&mut self, ours: f32, theirs: f32, tolerance: f32, at: impl Fn() -> String) {
        let d = (ours - theirs).abs();
        let d = if d.is_nan() { f32::INFINITY } else { d };
        self.all += 1;
        self.bad += usize::from(d > tolerance);
        if d > self.max {
            self.max = d;
            self.at = format!("{} ours {ours} core {theirs}", at());
        }
    }
}

fn find(dir: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir).ok()?.flatten().find_map(|e| {
        let p = e.path();
        if p.is_dir() {
            find(&p, name)
        } else {
            (p.file_name()? == name).then_some(p)
        }
    })
}

#[test]
fn drawables_equal_cubism_core() {
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re-cache");
    let Ok(results) = std::fs::read_dir(cache.join("oracle/out")) else {
        eprintln!("skipped: no oracle results, run scripts/core-oracle.sh");
        return;
    };
    let mut failed = false;
    let mut paths: Vec<PathBuf> = results.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let moc = find(&cache.join("samples"), &format!("{name}.moc3")).expect("the model exists");
        let model = Model::new(Moc3::read(&std::fs::read(moc).unwrap()).unwrap());
        let data = std::fs::read(&path).unwrap();
        let mut r = Reader(&data);
        assert_eq!(&r.word(), b"L2DO");
        assert_eq!(r.i32(), 1);
        let [poses, params, parts, meshes, offs] = [0; 5].map(|_| r.i32() as usize);
        let vertices = r.i32s(meshes);
        let mut d: [Diff; 9] = Default::default();
        let names = [
            "position",
            "opacity",
            "visible",
            "draw order",
            "render order",
            "multiply",
            "screen",
            "off opacity",
            "off color",
        ];
        for k in 0..poses {
            let pose = Pose {
                parameters: r.f32s(params),
                part_opacities: r.f32s(parts),
                ..Pose::default()
            };
            let f = model.evaluate(&pose);
            let opacity = r.f32s(meshes);
            let draw = r.i32s(meshes);
            let render = r.i32s(meshes + offs);
            assert_eq!(r.i32() as usize, meshes + offs);
            let flags = r.i32s(meshes);
            let multiply = r.f32s(4 * meshes);
            let screen = r.f32s(4 * meshes);
            for (i, m) in f.drawables.iter().enumerate() {
                let at = || format!("pose {k} mesh {i}");
                let shown = flags[i] & 1 != 0;
                d[2].add(
                    f32::from(u8::from(m.visible)),
                    f32::from(u8::from(shown)),
                    0.0,
                    at,
                );
                let core = r.f32s(2 * vertices[i] as usize);
                if !shown {
                    continue; // Core leaves old values in hidden drawables.
                }
                for (v, (a, b)) in m.positions.iter().zip(&core).enumerate() {
                    d[0].add(*a, *b, 1e-4, || format!("pose {k} mesh {i} value {v}"));
                }
                d[1].add(m.opacity, opacity[i], 1e-5, at);
                d[3].add(m.draw_order as f32, draw[i] as f32, 0.0, at);
                d[4].add(f.render_orders[i] as f32, render[i] as f32, 0.0, at);
                for c in 0..3 {
                    d[5].add(m.multiply[c], multiply[4 * i + c], 1e-5, at);
                    d[6].add(m.screen[c], screen[4 * i + c], 1e-5, at);
                }
            }
            if offs > 0 {
                let (o, mul, scr) = (r.f32s(offs), r.f32s(4 * offs), r.f32s(4 * offs));
                for (i, s) in f.offscreens.iter().enumerate() {
                    let at = || format!("pose {k} offscreen {i}");
                    d[4].add(
                        f.render_orders[meshes + i] as f32,
                        render[meshes + i] as f32,
                        0.0,
                        at,
                    );
                    d[7].add(s.opacity, o[i], 1e-5, at);
                    for c in 0..3 {
                        d[8].add(s.multiply[c], mul[4 * i + c], 1e-5, at);
                        d[8].add(s.screen[c], scr[4 * i + c], 1e-5, at);
                    }
                }
            }
        }
        assert!(r.0.is_empty());
        println!("{name}");
        for (d, n) in d.iter().zip(names).filter(|(d, _)| d.all > 0) {
            println!(
                "  {n:12} {:>6} of {:>7} differ, max {:.2e} {}",
                d.bad, d.all, d.max, d.at
            );
            failed |= d.bad > 0;
        }
    }
    assert!(!failed, "the evaluator differs from Cubism Core");
}
