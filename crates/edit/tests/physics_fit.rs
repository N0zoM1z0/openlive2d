//! Scales of physics outputs from what the pendulums do.

mod common;

use common::sample;
use l2d_edit::{Editor, Fit};

#[test]
fn outputs_just_reach_their_ends() {
    let Some(data) = sample(common::FREE) else {
        return;
    };
    let mut e = Editor::open(&data).unwrap();
    let first = e.fit_physics(None, &[], Fit::Both).unwrap();
    assert!(first.len() > 5);
    for f in &first {
        // The scales of the sample were set by hand.
        assert!((0.3..2.0).contains(&f.reached), "{f:?}");
        let wanted = f.old / f.reached;
        assert!((f.new - wanted).abs() < 2e-3 * wanted.max(1.0), "{f:?}");
    }
    // Fitted once, nothing is left to do but the last decimal.
    for f in e.fit_physics(None, &[], Fit::Both).unwrap() {
        assert!((f.reached - 1.0).abs() < 0.01, "{f:?}");
    }
    let mut e = Editor::open(&data).unwrap();
    let name = first[0].pendulum.clone();
    let some = e.fit_physics(Some(std::slice::from_ref(&name)), &[], Fit::Decrease);
    for f in some.unwrap() {
        assert!(f.pendulum == name && f.new <= f.old, "{f:?}");
    }
}
