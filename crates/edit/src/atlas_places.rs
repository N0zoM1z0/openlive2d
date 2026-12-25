//! Places on a texture atlas, by hand.

use std::collections::HashSet;

use l2d_project::affine::Affine;
use l2d_xml::Node;

use crate::{Editor, Error, fail};

/// Where the picture of some meshes lies on an atlas.
#[derive(Debug, Clone, PartialEq)]
pub struct Spot {
    pub atlas: String,
    pub meshes: Vec<String>,
    /// Left, top, width and height of the box around what the meshes use.
    pub area: [f32; 4],
    /// Atlas pixels per pixel of the picture.
    pub scale: f32,
    /// Degrees, clockwise.
    pub turn: f32,
}

/// Another place for the picture of a mesh. What is not given stays.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Move {
    pub mesh: String,
    pub atlas: Option<String>,
    /// Left top corner of its box.
    pub at: Option<[f32; 2]>,
    pub scale: Option<f32>,
    pub turn: Option<f32>,
}

/// An entry of an atlas with its picture.
struct Entry {
    atlas: Node,
    node: Node,
    image: Node,
    guid: String,
    to_canvas: Affine,
    /// From the picture to the atlas.
    place: Affine,
    /// The used part of the picture.
    used: [f32; 4],
}

/// The box around a box that was moved.
fn moved(t: &Affine, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
    let corners = [[x, y], [x + w, y], [x, y + h], [x + w, y + h]].map(|[x, y]| t.apply(x, y));
    let least = |a: usize| corners.iter().map(|c| c[a]).fold(f32::MAX, f32::min);
    let most = |a: usize| corners.iter().map(|c| c[a]).fold(f32::MIN, f32::max);
    [least(0), least(1), most(0) - least(0), most(1) - least(1)]
}

/// Where two boxes lie on each other.
fn common(a: [f32; 4], b: [f32; 4]) -> Option<[f32; 4]> {
    let [x, y] = [0, 1].map(|k| a[k].max(b[k]));
    let [r, d] = [0, 1].map(|k| (a[k] + a[k + 2]).min(b[k] + b[k + 2]));
    (r > x && d > y).then_some([x, y, r - x, d - y])
}

impl Entry {
    fn scale(&self) -> f32 {
        self.place.m00.hypot(self.place.m10) as f32
    }

    fn turn(&self) -> f32 {
        self.place.m10.atan2(self.place.m00).to_degrees() as f32
    }

    /// Whether left and right are swapped.
    fn mirrored(&self) -> bool {
        self.place.m00 * self.place.m11 - self.place.m01 * self.place.m10 < 0.0
    }
}

impl Editor {
    fn entries(&self) -> Result<Vec<Entry>, Error> {
        let images = self.model_images();
        let mut out = Vec::new();
        for atlas in self.atlases() {
            for node in self.items(atlas, "modelImages") {
                let guid = self.guid(node, "modelImageGuid").to_owned();
                // Some projects list pictures that were deleted.
                let Some(image) = images.iter().find(|i| self.guid(**i, "guid") == guid) else {
                    continue;
                };
                let picture = self.need(*image, "_filteredImage")?;
                let size = [
                    self.number(picture, "width")?,
                    self.number(picture, "height")?,
                ];
                let to_canvas = self.affine(*image, "_materialLocalToCanvasTransform")?;
                let back = self.affine(node, "atlasLocalToCanvasTransform")?.inverse();
                let back = back.ok_or_else(|| Error("a picture on an atlas has no size".into()))?;
                let used = self.area(&guid, &to_canvas, size)?;
                out.push(Entry {
                    atlas,
                    node,
                    image: *image,
                    guid,
                    to_canvas,
                    place: back.after(&to_canvas),
                    used,
                });
            }
        }
        Ok(out)
    }

    /// What lies where on all atlases.
    pub fn atlas_places(&self) -> Result<Vec<Spot>, Error> {
        let entries = self.entries()?;
        Ok(entries.iter().map(|e| self.spot(e)).collect())
    }

    fn spot(&self, e: &Entry) -> Spot {
        let users = self.meshes().into_iter().filter(|m| {
            let input = self.image_input(*m);
            input.is_some_and(|i| self.guid(i, "_modelImageGuid") == e.guid)
        });
        Spot {
            atlas: self.text(e.atlas, "name").unwrap_or_default().to_owned(),
            meshes: users.map(|m| self.id(m).to_owned()).collect(),
            area: moved(&e.place, e.used),
            scale: e.scale(),
            turn: e.turn(),
        }
    }

    /// Lay pictures elsewhere on their atlas, or on another one, and draw the
    /// atlases again. Returns the new places and those that now overlap.
    pub fn place_on_atlas(
        &mut self,
        moves: &[Move],
    ) -> Result<(Vec<Spot>, Vec<[String; 2]>), Error> {
        let mut changed = HashSet::new();
        for m in moves {
            let n = self.art_mesh(&m.mesh)?;
            let input = self.image_input(n);
            let guid = input.map(|i| self.guid(i, "_modelImageGuid").to_owned());
            let mut entries = self.entries()?.into_iter();
            let Some(e) = entries.find(|e| Some(&e.guid) == guid.as_ref()) else {
                return fail(format!("the picture of {} is on no atlas", m.mesh));
            };
            let to = match &m.atlas {
                Some(name) => self.atlas(name)?,
                None => e.atlas,
            };
            let scale = m.scale.unwrap_or(e.scale());
            if !(0.01..=16.0).contains(&scale) {
                return fail("the scale lies between 0.01 and 16");
            }
            let turn = f64::from(m.turn.unwrap_or(e.turn())).to_radians();
            // Quarter turns stay exact.
            let [sin, cos] = [turn.sin(), turn.cos()].map(|v| (v * 1e9).round() / 1e9);
            let k = f64::from(scale);
            let side = if e.mirrored() { -k } else { k };
            let mut place = Affine {
                m00: cos * k,
                m01: -sin * side,
                m02: 0.0,
                m10: sin * k,
                m11: cos * side,
                m12: 0.0,
            };
            let old = moved(&e.place, e.used);
            let [x, y, w, h] = moved(&place, e.used);
            let at = m.at.unwrap_or([old[0], old[1]]);
            place.m02 = f64::from(at[0] - x);
            place.m12 = f64::from(at[1] - y);
            let size: [f32; 2] = [self.number(to, "width")?, self.number(to, "height")?];
            if at[0] < 0.0
                || at[1] < 0.0
                || at[0] + w > size[0] + 0.01
                || at[1] + h > size[1] + 0.01
            {
                return fail(format!(
                    "{} would reach from {at:?} to {:?}, but the atlas ends at {size:?}",
                    m.mesh,
                    [at[0] + w, at[1] + h]
                ));
            }
            let image = self.need(e.image, "guid")?;
            let entry = self.atlas_entry(to, image, &e.to_canvas, &place)?;
            let mut list = self.items(e.atlas, "modelImages");
            if to == e.atlas {
                list.iter_mut()
                    .filter(|n| **n == e.node)
                    .for_each(|n| *n = entry);
                self.set_list(to, "modelImages", list)?;
            } else {
                list.retain(|n| *n != e.node);
                self.set_list(e.atlas, "modelImages", list)?;
                self.append(to, "modelImages", entry)?;
            }
            changed.extend([e.atlas, to]);
        }
        for atlas in changed {
            // Even one that was painted by hand: its pictures are elsewhere now.
            self.redraw_atlas(atlas)?;
        }
        self.use_atlases(&HashSet::new(), None)?;

        let entries = self.entries()?;
        let spots: Vec<Spot> = entries.iter().map(|e| self.spot(e)).collect();
        let is_moved = |s: &Spot| moves.iter().any(|m| s.meshes.contains(&m.mesh));
        let name = |s: &Spot| s.meshes.first().cloned().unwrap_or_default();
        let mut over = Vec::new();
        for (i, a) in spots.iter().enumerate() {
            for (k, b) in spots.iter().enumerate().skip(i + 1) {
                if a.atlas == b.atlas
                    && (is_moved(a) || is_moved(b))
                    && let Some(both) = common(a.area, b.area)
                    && self.touch(&entries[i], &entries[k], both)?
                {
                    over.push([name(a), name(b)]);
                }
            }
        }
        Ok((spots.into_iter().filter(is_moved).collect(), over))
    }

    /// Whether two pictures both have something at a pixel of an area.
    fn touch(&self, a: &Entry, b: &Entry, [x, y, w, h]: [f32; 4]) -> Result<bool, Error> {
        let open = |e: &Entry| -> Result<_, Error> {
            let picture = self.picture(self.need(e.image, "_filteredImage")?)?;
            let back = e.place.inverse();
            let back = back.ok_or_else(|| Error("a picture on an atlas has no size".into()))?;
            Ok((picture, back))
        };
        let both = [open(a)?, open(b)?];
        let from = [x, y].map(|v| v.max(0.0) as usize);
        let to = [x + w, y + h].map(|v| v.max(0.0).ceil() as usize);
        let mut all = (from[1]..to[1]).flat_map(|y| (from[0]..to[0]).map(move |x| [x, y]));
        Ok(all.any(|p| {
            both.iter().all(|(picture, back)| {
                let [x, y] = back.apply_f64(p.map(|v| v as f64 + 0.5));
                let inside = x >= 0.0 && y >= 0.0 && x < picture.width as f64;
                let place = y as usize * picture.width + x as usize;
                inside && picture.pixels.get(place).is_some_and(|p| p[3] > 0)
            })
        }))
    }
}
