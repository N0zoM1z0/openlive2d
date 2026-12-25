//! Where objects are, for drawing them over a picture.

use l2d_xml::Node;

use crate::{Editor, Error, fail};

/// A deformer in some pose.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    pub id: String,
    /// How many deformers are above it.
    pub depth: usize,
    /// On the canvas. A lattice has its points row by row, a joint its origin
    /// and the end of its handle.
    pub points: Vec<[f32; 2]>,
    /// Columns and rows of a lattice; none for a joint.
    pub cells: Option<[usize; 2]>,
}

impl Editor {
    /// Deformers at some parameter values: those with these ids, or all that
    /// can be seen.
    pub fn outlines(
        &self,
        ids: Option<&[String]>,
        at: &[(String, f32)],
    ) -> Result<Vec<Outline>, Error> {
        let nodes: Vec<Node> = match ids {
            Some(ids) => ids
                .iter()
                .map(|i| self.deformer(i))
                .collect::<Result<_, _>>()?,
            None => {
                let mut all = self.table("deformerSourceSet", "_sources");
                all.retain(|n| self.flag(*n, "isVisible"));
                all
            }
        };
        let values = self.pose(at)?;
        let mut out = Vec::new();
        for n in nodes {
            let id = self.id(n).to_owned();
            let depth = self.deformers_above(n).len();
            let space = self.space(n, &values)?;
            let (points, cells) = match space.shape {
                l2d_eval::space::Shape::Warp {
                    cols, rows, points, ..
                } => (points.as_chunks::<2>().0.to_vec(), Some([cols, rows])),
                l2d_eval::space::Shape::Rotation { angle, origin, .. } => {
                    let long: f32 = self.number(n, "handleLengthOnCanvas").unwrap_or(100.0);
                    let (sin, cos) = angle.to_radians().sin_cos();
                    let tip = [origin[0] + sin * long, origin[1] - cos * long];
                    (vec![origin, tip], None)
                }
            };
            if points.is_empty() {
                return fail(format!("{id} has no shape"));
            }
            out.push(Outline {
                id,
                depth,
                points,
                cells,
            });
        }
        Ok(out)
    }
}
