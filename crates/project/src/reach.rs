//! Parameters that bring points of a model to where they belong: damped least
//! squares over small steps. Rules: `docs/reverse-engineering/24-animation-targets.md`.

/// A parameter that may move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Joint {
    pub value: f32,
    pub range: [f32; 2],
    /// The end of the range is its beginning.
    pub wraps: bool,
}

/// Where a point is, and where it belongs. The canvas is 1024 wide and high.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Goal {
    pub is: [f32; 2],
    pub want: [f32; 2],
}

impl Goal {
    fn way(&self) -> [f32; 2] {
        [self.want[0] - self.is[0], self.want[1] - self.is[1]]
    }

    fn miss(&self) -> f32 {
        length(self.way())
    }
}

const ROUNDS: usize = 50;
/// Closer than this nobody sees a difference.
const CLOSE: f32 = 0.1;
/// Longer ways are gone in parts.
const FAR: f32 = 102.4;
/// Largest step of a parameter, in shares of its range.
const STRIDE: f32 = 0.1;
/// Steps that are too small to go on.
const STILL: f32 = 0.001;

fn length(v: [f32; 2]) -> f32 {
    (v[0] * v[0] + v[1] * v[1]).sqrt()
}

impl Joint {
    fn wide(&self) -> f32 {
        self.range[1] - self.range[0]
    }

    /// Is the value still inside?
    fn go(&mut self, by: f32) -> bool {
        let v = self.value + by;
        let [low, high] = self.range;
        if self.wraps && self.wide() > 0.0 {
            self.value = low + (v - low).rem_euclid(high - low);
            return true;
        }
        self.value = v.clamp(low, high);
        (low..=high).contains(&v)
    }
}

type Matrix = Vec<Vec<f32>>;

fn times(a: &Matrix, b: &Matrix) -> Matrix {
    let cell = |row: &Vec<f32>, k: usize| row.iter().zip(b).map(|(v, r)| v * r[k]).sum();
    let wide = b.first().map_or(0, Vec::len);
    a.iter()
        .map(|row| (0..wide).map(|k| cell(row, k)).collect())
        .collect()
}

/// `m + add`, inverted. `m` has to be positive.
fn inverse(mut m: Matrix, add: f32) -> Matrix {
    let n = m.len();
    for i in 0..n {
        m[i][i] += add;
        let by = 1.0 / m[i][i];
        m[i][i] = 1.0;
        m[i].iter_mut().for_each(|v| *v *= by);
        let pivot = m[i].clone();
        for (_, row) in m.iter_mut().enumerate().filter(|(j, _)| *j != i) {
            let by = std::mem::take(&mut row[i]);
            row.iter_mut().zip(&pivot).for_each(|(v, p)| *v -= by * p);
        }
    }
    m
}

/// Move the parameters until all points are where they belong, or as close as
/// they get. `look` says where they are; the first look is at the values as
/// given. Gives back the largest distance that is left.
pub fn reach(joints: &mut [Joint], mut look: impl FnMut(&[f32]) -> Vec<Goal>) -> f32 {
    let values = |joints: &[Joint]| joints.iter().map(|j| j.value).collect::<Vec<f32>>();
    // Parameters that hit an end get heavier.
    let mut weights = vec![1.0f32; joints.len()];
    let mut feel = 1.0;
    let mut round = 0;
    for _ in 0..ROUNDS {
        let goals = look(&values(joints));
        let miss = goals.iter().map(Goal::miss).fold(0.0, f32::max);
        if miss < CLOSE || joints.is_empty() {
            return miss;
        }
        let changes = changes(joints, &goals, feel, &mut look);
        if changes.iter().flatten().all(|v| *v == 0.0) {
            // Nothing moves here: feel further.
            feel *= 2.0;
            continue;
        }
        feel = 1.0;
        let steps = steps(joints, &goals, &changes, &weights, round);
        round += 1;
        let mut still = true;
        for ((j, by), w) in joints.iter_mut().zip(&steps).zip(&mut weights) {
            if !j.go(*by) && *w < 65536.0 {
                *w *= 2.0;
            }
            still &= (by / j.wide()).abs() < STILL;
        }
        if still {
            break;
        }
    }
    let goals = look(&values(joints));
    goals.iter().map(Goal::miss).fold(0.0, f32::max)
}

/// How far the points go for one unit of each parameter: two rows for a goal.
fn changes(
    joints: &[Joint],
    goals: &[Goal],
    feel: f32,
    look: &mut impl FnMut(&[f32]) -> Vec<Goal>,
) -> Matrix {
    let mut out = vec![vec![0.0; joints.len()]; goals.len() * 2];
    let mut values: Vec<f32> = joints.iter().map(|j| j.value).collect();
    for (k, j) in joints.iter().enumerate() {
        let mut by = j.wide() * 0.01 * feel;
        if by <= 0.0 {
            continue;
        }
        if j.value + by >= j.range[1] {
            by = -by;
        }
        values[k] = (j.value + by).clamp(j.range[0], j.range[1]);
        for (i, (new, old)) in look(&values).iter().zip(goals).enumerate() {
            out[2 * i][k] = (new.is[0] - old.is[0]) / by;
            out[2 * i + 1][k] = (new.is[1] - old.is[1]) / by;
        }
        values[k] = j.value;
    }
    out
}

fn steps(
    joints: &[Joint],
    goals: &[Goal],
    changes: &Matrix,
    weights: &[f32],
    round: usize,
) -> Vec<f32> {
    // Damping grows late, so that what cannot be reached comes to rest.
    let late = (round as f64 / ROUNDS as f64).clamp(0.0, 1.0).powi(5);
    let soft = if goals.len() == 1 { 2.0 } else { 125.0 };
    let damping = (soft + (2400.0 - soft) * late) as f32;
    let strength = |k: usize| length([changes[0][k], changes[1][k]]) / joints[k].wide();
    let strongest = (0..joints.len()).map(strength).fold(1e-6, f32::max);
    // Changes with their rows and columns swapped, divided by the weights.
    let turned = |heavy: bool| -> Matrix {
        let row = |k: usize| {
            let by = if heavy {
                1.0 / (weights[k] * strongest)
            } else {
                1.0
            };
            changes.iter().map(|r| r[k] * by).collect()
        };
        (0..joints.len()).map(row).collect()
    };
    let light = turned(true);
    let square = inverse(times(changes, &light), damping);
    let ways = goals.iter().flat_map(|g| {
        let far = g.miss();
        let by = match far > FAR {
            true => (1.0 - FAR / far + 1.0) * FAR / far,
            false => 1.0,
        };
        g.way().map(|v| vec![v * by])
    });
    let steps = times(&times(&light, &square), &ways.collect());
    let share = |(k, s): (usize, &Vec<f32>)| {
        let share = (s[0] / joints[k].wide()).abs();
        if share < STRIDE { 1.0 } else { STRIDE / share }
    };
    let slower = steps.iter().enumerate().map(share).fold(1.0, f32::min);
    steps.iter().map(|s| s[0] * slower).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An arm with three parts, and a bend that depends on two parameters.
    fn arm(v: &[f32]) -> [[f32; 2]; 2] {
        let mut at = [512.0, 800.0f32];
        let mut angle = -90.0f32;
        let mut out = [[0.0; 2]; 2];
        for (i, long) in [300.0, 220.0, 100.0f32].into_iter().enumerate() {
            angle += v[i] * [1.0, 1.5, 0.8][i];
            let (s, c) = angle.to_radians().sin_cos();
            at = [at[0] + long * c, at[1] + long * s];
            if i > 0 {
                out[i - 1] = at;
            }
        }
        out
    }

    fn joints() -> [Joint; 3] {
        let one = |value, low, high| Joint {
            value,
            range: [low, high],
            wraps: false,
        };
        [
            one(0.0, -30.0, 30.0),
            one(5.0, 0.0, 60.0),
            one(-1.0, -40.0, 40.0),
        ]
    }

    #[test]
    fn a_hand_goes_where_it_can() {
        for (want, rest) in [([700.0, 300.0], 0.1), ([100.0, 400.0], 220.0)] {
            let mut all = joints();
            let left = reach(&mut all, |v| {
                vec![Goal {
                    is: arm(v)[1],
                    want,
                }]
            });
            assert!(left <= rest, "{left}");
            for j in all {
                assert!((j.range[0]..=j.range[1]).contains(&j.value));
            }
        }
    }

    #[test]
    fn what_wraps_may_go_past_the_end() {
        let wheel = |v: &[f32]| {
            let (s, c) = v[0].to_radians().sin_cos();
            vec![Goal {
                is: [512.0 + 200.0 * c, 512.0 + 200.0 * s],
                want: [512.0 + 200.0 * 0.98f32.cos(), 512.0 + 200.0 * 0.98f32.sin()],
            }]
        };
        let mut all = [Joint {
            value: 340.0,
            range: [0.0, 360.0],
            wraps: true,
        }];
        assert!(reach(&mut all, wheel) < 0.1);
        assert!((all[0].value - 0.98f32.to_degrees()).abs() < 0.1);
    }
}
