//! The solver for animation targets against the reference's own, with the
//! results of `scripts/reach-oracle.sh`.

use l2d_project::reach::{Goal, Joint, reach};

#[test]
fn arms_end_as_in_the_reference() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../re-cache/oracle/reach");
    let read = |name: &str| std::fs::read_to_string(format!("{folder}/{name}"));
    let (Ok(cases), Ok(wants)) = (read("cases.txt"), read("want.txt")) else {
        return;
    };
    let mut count = 0;
    let mut close = 0;
    for (line, want) in cases.lines().zip(wants.lines()) {
        let (name, rest) = line.split_once(' ').unwrap();
        let v: Vec<f32> = rest.split(' ').map(|x| x.parse().unwrap()).collect();
        let (wide, high, n) = (v[0], v[1], v[2] as usize);
        let parts: Vec<&[f32]> = v[3..3 + 5 * n].chunks(5).collect();
        let goals: Vec<&[f32]> = v[4 + 5 * n..].chunks(3).collect();
        let joint = |p: &&[f32]| Joint {
            value: p[0],
            range: [p[1], p[2]],
            wraps: false,
        };
        let mut joints: Vec<Joint> = parts.iter().map(joint).collect();
        let look = |v: &[f32]| -> Vec<Goal> {
            let one = |g: &&[f32]| {
                let mut angle = -90.0f64;
                let (mut x, mut y) = (f64::from(wide / 2.0), f64::from(high) * 0.8);
                for (v, p) in v.iter().zip(&parts).take(g[0] as usize + 1) {
                    angle += f64::from(v * p[4]);
                    x += f64::from(p[3]) * angle.to_radians().cos();
                    y += f64::from(p[3]) * angle.to_radians().sin();
                }
                let scaled = |x: f32, y: f32| [x / wide * 1024.0, y / high * 1024.0];
                Goal {
                    is: scaled(x as f32, y as f32),
                    want: scaled(g[1], g[2]),
                }
            };
            goals.iter().map(one).collect()
        };
        reach(&mut joints, look);
        let mut want = want.split(' ');
        assert_eq!(want.next(), Some(name));
        let miss = joints.iter().zip(want).map(|(j, w)| {
            let w: f32 = w.parse().unwrap();
            (j.value - w).abs() / (j.range[1] - j.range[0])
        });
        let miss = miss.fold(0.0, f32::max);
        // Places out of reach end on a flat ground, where rounding shows.
        assert!(miss < 0.02, "{name}: {miss} of the range");
        close += usize::from(miss < 1e-3);
        count += 1;
    }
    assert!(
        count > 200 && close * 100 >= count * 97,
        "{close} of {count}"
    );
}
