//! A changed picture for a project that exists already. Meshes, forms and
//! everything else stay; only what they show is new. Rules:
//! `docs/reverse-engineering/12-psd-import.md`, part 5.

use std::collections::{HashMap, HashSet};

use l2d_project::affine::Affine;
use l2d_project::texture::Picture;
use l2d_psd::{Content, Document, Layer};
use l2d_xml::{Node, Object};

use crate::import::{Import, Made, Source};
use crate::templates::{self, escape};
use crate::{Editor, Error, fail};

/// What a picture for an existing project is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role<'a> {
    /// A changed state of the only picture, or of the one with its name.
    Changed,
    /// A changed state of the picture that has a file with this name.
    ChangedFrom(&'a str),
    /// Another picture. All its layers are new.
    Another,
}

/// What a new picture did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Replaced {
    /// Layers that took the place of an old one.
    pub replaced: usize,
    /// Names of new layers, which became meshes in a part of their own.
    pub added: Vec<String>,
    /// Names of layers that meshes still show because the new picture has
    /// nothing for them.
    pub missing: Vec<String>,
    /// Ids of new meshes.
    pub meshes: Vec<String>,
    pub notes: Vec<String>,
}

/// Left, top, width, height.
type Rect = [i64; 4];

/// Old layer, or what is known of a new one.
struct Known {
    name: String,
    id: Option<String>,
    rect: Rect,
}

/// How well two layers cover each other: 1 for the same place.
fn score(a: &Rect, b: &Rect) -> f64 {
    let span = |k: usize| {
        let inner = (a[k] + a[k + 2]).min(b[k] + b[k + 2]) - a[k].max(b[k]);
        let outer = (a[k] + a[k + 2]).max(b[k] + b[k + 2]) - a[k].min(b[k]);
        (inner.max(0) as f64, outer.max(1) as f64)
    };
    let ((w, full_w), (h, full_h)) = (span(0), span(1));
    w * h / (full_w * full_h)
}

/// Less than this is another layer.
const LEAST: f64 = 0.1;
const PERFECT: f64 = 0.95;

/// Pairs of new and old layers with their scores.
type Pairs = Vec<(usize, usize, f64)>;

fn pairs(new: &[Known], old: &[Known], id_first: bool) -> Pairs {
    let good = |n: &Known, o: usize| Some(score(&n.rect, &old[o].rect)).filter(|s| *s > LEAST);
    let same = |f: &dyn Fn(&Known) -> bool| -> Vec<usize> {
        (0..old.len()).filter(|i| f(&old[*i])).collect()
    };
    let mut out = Pairs::new();
    for (i, n) in new.iter().enumerate() {
        let by_id = |out: &mut Pairs| {
            let ids = same(&|o| n.id.is_some() && o.id == n.id);
            let found = ids.iter().filter_map(|o| good(n, *o).map(|s| (i, *o, s)));
            out.extend(found);
            !ids.is_empty()
        };
        let by_name = |out: &mut Pairs| {
            let names = same(&|o| o.name == n.name);
            let best = names
                .iter()
                .filter_map(|o| good(n, *o).map(|s| (i, *o, s)))
                .max_by(|a, b| a.2.total_cmp(&b.2));
            out.extend(best);
            names.len() == 1 || best.is_some()
        };
        if id_first {
            let _ = by_id(&mut out) || by_name(&mut out);
        } else {
            let _ = by_name(&mut out) || by_id(&mut out);
        }
    }
    out
}

/// Pairs of new and old layers that may be the same, the best first.
fn partners(new: &[Known], old: &[Known]) -> Vec<(usize, usize)> {
    let share = |p: &Pairs| {
        let n = p.iter().filter(|(.., s)| *s >= PERFECT).count();
        n as f64 / p.len().max(1) as f64
    };
    let mean = |p: &Pairs| p.iter().map(|(.., s)| s).sum::<f64>() / p.len().max(1) as f64;
    let (ids, names) = (pairs(new, old, true), pairs(new, old, false));
    let (a, b) = (share(&ids), share(&names));
    let by_name = if a.max(b) > 0.5 {
        b > a
    } else {
        mean(&names) > mean(&ids)
    };
    let mut list = if by_name { names } else { ids };
    list.sort_by(|a, b| b.2.total_cmp(&a.2));
    list.into_iter().map(|(n, o, _)| (n, o)).collect()
}

/// What new layers get: the model images of their partners. Every old layer
/// and every model image goes to one new layer, the one that fits best. A new
/// layer with an empty list had a partner without a mesh.
fn shares(
    pairs: &[(usize, usize)],
    shows: impl Fn(usize) -> Vec<Node>,
) -> HashMap<usize, Vec<Node>> {
    let (mut taken, mut given) = (HashSet::new(), HashSet::new());
    let mut out: HashMap<usize, Vec<Node>> = HashMap::new();
    for (n, o) in pairs {
        if !taken.insert(*o) {
            continue;
        }
        let images = shows(*o);
        let free: Vec<Node> = images
            .iter()
            .copied()
            .filter(|i| given.insert(*i))
            .collect();
        if images.is_empty() || !free.is_empty() || out.contains_key(n) {
            out.entry(*n).or_default().extend(free);
        }
    }
    out
}

/// All layers with pixels, from front to back.
fn flat<'a>(layers: &'a [Layer], out: &mut Vec<&'a Layer>) {
    for l in layers {
        match &l.content {
            Content::Group(inside) => flat(inside, out),
            Content::Picture(p) if p.width > 0 && p.height > 0 => out.push(l),
            Content::Picture(_) => {}
        }
    }
}

impl Editor {
    /// Picture files with their names. Those that the same mesh has shown are
    /// states of one picture and stay together, the newest last.
    fn picture_files(&self) -> Vec<Vec<(Node, String)>> {
        let mut sets: Vec<HashSet<String>> = Vec::new();
        for m in self.model_images() {
            let files = self.choices(m).into_iter();
            let mut one: HashSet<String> = files
                .filter_map(|(g, _)| self.o[g].attr("uuid").map(str::to_owned))
                .collect();
            sets.retain(|s| {
                let apart = s.is_disjoint(&one);
                if !apart {
                    one.extend(s.iter().cloned());
                }
                apart
            });
            sets.push(one);
        }
        let wrappers = self.table("textureManager", "_rawImages").into_iter();
        let images: Vec<Node> = wrappers.filter_map(|w| self.get(w, "image")).collect();
        let files = |set: &HashSet<String>| -> Vec<(Node, String)> {
            let of_set = images
                .iter()
                .filter(|i| set.contains(self.guid(**i, "guid")));
            of_set
                .map(|i| (*i, self.text(*i, "name").unwrap_or_default().to_owned()))
                .collect()
        };
        let all = sets.iter().map(files);
        all.filter(|f: &Vec<_>| !f.is_empty()).collect()
    }

    /// A value of the filter that picks the layer for a model image.
    fn filter_value(&self, image: Node, key: &str) -> Option<Node> {
        let env = self.get(image, "inputFilterEnv")?;
        let entries = self.items(env, "envValues").into_iter();
        let mut values = entries.filter_map(|e| self.get(e, "value"));
        values.find(|v| {
            let id = self.get(*v, "id").and_then(|i| self.o[i].attr("idstr"));
            id == Some(key)
        })
    }

    fn current_file(&self, image: Node) -> Option<Node> {
        self.get(self.filter_value(image, "mi_currentImageGuid")?, "value")
    }

    /// Entries that say which layer of which file a model image can show.
    fn choices(&self, image: Node) -> Vec<(Node, Node)> {
        let map = self.filter_value(image, "mi_input_layerInputData");
        let map = map.and_then(|v| self.get(v, "value"));
        let entries = map.map(|m| self.items(m, "_imageToLayerInput"));
        let entries = entries.unwrap_or_default().into_iter();
        entries
            .filter_map(|e| {
                let input = self.items(e, "value").first().copied()?;
                Some((self.get(e, "key")?, input))
            })
            .collect()
    }

    /// Let a model image show the layer of a new file.
    pub(crate) fn new_picture(
        &mut self,
        s: &Source,
        image: Node,
        layer: Node,
        p: &l2d_psd::Picture,
        resource: Node,
        picture: &Picture,
    ) -> Result<(), Error> {
        let current = self.current_file(image);
        let current = current.and_then(|g| self.o[g].attr("uuid").map(str::to_owned));
        let choices = self.choices(image);
        let old = choices
            .iter()
            .find(|(g, _)| self.o[*g].attr("uuid") == current.as_deref());
        let old = old.or(choices.first()).map(|(_, input)| *input);
        let Some(old) = old else {
            return fail("a picture has lost its layer");
        };
        let affine = self.affine(old, "affine")?;
        let input = self.o[old].clone();
        let input = self.o.add(input.without_number());
        self.o.set_field(input, "layer", layer);
        let null = self.o.null();
        self.o.set_field(input, "clippingOnTexturePx", null);
        let entry = self.build(
            r#"<entry><CLayeredImageGuid xs.n="key" xs.ref="file" /><array_list xs.n="value" count="1">
<CLayerInputData xs.ref="input" /></array_list></entry>"#,
            &[("file", s.guid), ("input", input)],
        )?;
        let missing = || Error("a picture has lost its filter".into());
        let map = self
            .filter_value(image, "mi_input_layerInputData")
            .ok_or_else(missing)?;
        let map = self.need(map, "value")?;
        self.append(map, "_imageToLayerInput", entry)?;
        let current = self
            .filter_value(image, "mi_currentImageGuid")
            .ok_or_else(missing)?;
        self.o.set_field(current, "value", s.guid);

        self.o.set_field(image, "_filteredImage", resource);
        let icon = self.add_icon(picture, 16)?;
        self.o.set_field(image, "icon16", icon);
        let place = Affine {
            m02: f64::from(p.x),
            m12: f64::from(p.y),
            ..Affine::IDENTITY
        };
        let place = crate::atlas::affine_text("place", &place.after(&affine));
        let place = self.build(&place, &[])?;
        self.o
            .set_field(image, "_materialLocalToCanvasTransform", place);
        if let Some(cache) = self.get(image, "cachedImageManager") {
            self.o.set_field(cache, "rawImage", resource);
            self.set_list(cache, "cachedImages", Vec::new())?;
        }
        let version: i32 = self.number(image, "modelImageVersion").unwrap_or(0);
        self.set_i32(image, "modelImageVersion", version + 1);
        let files = self.choices(image).into_iter().map(|(g, _)| g).collect();
        self.set_list(image, "linkedRawImageGuids", files)
    }

    /// Replace a picture by a changed one, or add another one.
    pub fn reimport_psd(
        &mut self,
        psd: &Document,
        how: &Import,
        role: Role,
    ) -> Result<Replaced, Error> {
        let mut pictures = self.picture_files();
        let wanted = match role {
            Role::Another => {
                pictures = vec![Vec::new()];
                None
            }
            Role::Changed if pictures.len() == 1 => None,
            Role::Changed => Some(how.file.as_str()),
            Role::ChangedFrom(name) => Some(name),
        };
        if let Some(name) = wanted {
            let names = pictures.iter().map(|p| p.last().map_or("", |(_, n)| n));
            let names = names.collect::<Vec<_>>().join(", ");
            pictures.retain(|p| p.iter().any(|(_, n)| n == name));
            if pictures.len() != 1 {
                return fail(format!("which picture is it? The project has {names}"));
            }
        }
        let Some(files) = pictures.pop() else {
            return fail("the project has no picture");
        };
        let old_guids: HashSet<String> = files
            .iter()
            .map(|(f, _)| self.guid(*f, "guid").to_owned())
            .collect();

        // What there was, and what there is now.
        let mut old_nodes = Vec::new();
        for (file, _) in &files {
            let set = self.need(*file, "layerSet")?;
            old_nodes.extend(self.items(set, "_layerEntryList"));
        }
        old_nodes.retain(|n| self.tag(*n) == "CLayer");
        let old: Vec<Known> = old_nodes
            .iter()
            .map(|n| {
                let (id, rect) = (
                    self.need(*n, "layerIdentifier")?,
                    self.need(*n, "boundsOnImageDoc")?,
                );
                let side = |k: &str| self.number::<i64>(rect, k);
                Ok(Known {
                    name: self.text(id, "layerName").unwrap_or_default().to_owned(),
                    id: self.get(id, "layerId").map(|i| self.o[i].text.clone()),
                    rect: [side("x")?, side("y")?, side("width")?, side("height")?],
                })
            })
            .collect::<Result<_, Error>>()?;
        let mut layers = Vec::new();
        flat(&psd.layers, &mut layers);
        let new: Vec<Known> = layers
            .iter()
            .filter_map(|l| match &l.content {
                Content::Picture(p) => Some(Known {
                    name: l.name.clone(),
                    id: l.id.map(crate::import::id_text),
                    rect: [p.x.into(), p.y.into(), p.width as i64, p.height as i64],
                }),
                Content::Group(_) => None,
            })
            .collect();

        // Which model images show an old layer or have shown it, and the name
        // of what they show now.
        let mut shows: HashMap<Node, Vec<Node>> = HashMap::new();
        let mut now: Vec<(Node, Node)> = Vec::new();
        for image in self.model_images() {
            let current = self.current_file(image);
            let current = current.and_then(|g| self.o[g].attr("uuid"));
            for (file, input) in self.choices(image) {
                let uuid = self.o[file].attr("uuid");
                if uuid.is_some_and(|u| old_guids.contains(u)) {
                    let layer = self.need(input, "layer")?;
                    shows.entry(layer).or_default().push(image);
                    if uuid == current {
                        now.push((image, layer));
                    }
                }
            }
        }
        let mut found = partners(&new, &old);
        let shown: HashSet<Node> = now.iter().map(|(_, layer)| *layer).collect();
        found.sort_by_key(|(_, o)| !shown.contains(&old_nodes[*o]));
        let of_layer = |o: usize| shows.get(&old_nodes[o]).cloned().unwrap_or_default();
        let found = shares(&found, of_layer);

        let mut out = Replaced {
            notes: psd.notes.clone(),
            replaced: found.values().filter(|i| !i.is_empty()).count(),
            ..Replaced::default()
        };
        let given: HashSet<Node> = found.values().flatten().copied().collect();
        for (image, layer) in &now {
            if !given.contains(image) {
                let at = old_nodes.iter().position(|n| n == layer);
                out.missing.extend(at.map(|i| old[i].name.clone()));
            }
        }
        for (i, layer) in new.iter().enumerate() {
            match found.get(&i) {
                None => out.added.push(layer.name.clone()),
                Some(images) if images.is_empty() => {
                    let name = &layer.name;
                    out.notes
                        .push(format!("the mesh of {name} was deleted; it gets none"));
                }
                Some(_) => {}
            }
        }
        let changed = given.iter().map(|i| self.guid(*i, "guid").to_owned());
        let changed: HashSet<String> = changed.collect();
        let (mut s, root) = self.source()?;
        s.partners = found;

        let made = self.layers(&mut s, root, &psd.layers, &mut out.notes)?;
        self.layered_image(&s, root, psd, how)?;
        for w in self.table("textureManager", "_rawImages") {
            let image = self.get(w, "image");
            if files.iter().any(|(f, _)| image == Some(*f)) {
                self.set_flag(w, "isReplaced", true);
            }
        }
        // New pictures join the group of the old file.
        let groups = self.table("textureManager", "_modelImageGroups");
        let group = groups.iter().find(|g| {
            let mut links = self.items(**g, "_linkedRawImageGuids").into_iter();
            links.any(|l| {
                self.o[l]
                    .attr("uuid")
                    .is_some_and(|u| old_guids.contains(u))
            })
        });
        match group {
            Some(group) => {
                let group = *group;
                self.append(group, "_linkedRawImageGuids", s.guid)?;
                for i in &s.model_images {
                    self.o.set_field(*i, "_group", group);
                    self.append(group, "_modelImages", *i)?;
                }
            }
            None => self.image_group(&s, how)?,
        }

        if !made.is_empty() {
            let name = match role {
                Role::Another => how.name.clone(),
                _ => format!("{} (new layers)", how.file),
            };
            let id = self.id_from(&name, "Part", "id");
            let owner = self.o.add(Object::new("CPartSource"));
            let (form, guid) = (self.new_guid("CFormGuid"), self.new_guid("CPartGuid"));
            let parent = self.root_part()?;
            let text = templates::part(&escape(&name), &id, true);
            let part = self.settle(owner, &text, form, guid, Some(parent))?;
            self.settle_in(part, &made)?;
            self.add_source("partSourceSet", part)?;
            self.put_in_part(part, parent, 0)?;
            if how.clipping {
                self.clip(&made, &mut out.notes)?;
            }
            let mut meshes = Vec::new();
            made.iter().for_each(|m: &Made| m.meshes(&mut meshes));
            out.meshes = meshes.iter().map(|m| self.id(*m).to_owned()).collect();
        }
        self.pending.clear();
        self.pictures_changed(&changed)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(name: &str, id: Option<&str>, rect: Rect) -> Known {
        Known {
            name: name.into(),
            id: id.map(str::to_owned),
            rect,
        }
    }

    #[test]
    fn layers_are_found_by_id_name_and_place() {
        let old = [
            known("eye", Some("1"), [0, 0, 100, 100]),
            known("mouth", Some("2"), [200, 200, 50, 50]),
            known("hair", Some("3"), [0, 0, 500, 500]),
        ];
        // Renamed, a little moved, and one that only has the same name.
        let new = [
            known("eye L", Some("1"), [2, 0, 100, 100]),
            known("mouth", Some("2"), [201, 200, 50, 50]),
            known("hair", None, [900, 900, 40, 40]),
            known("hat", Some("9"), [0, 0, 100, 100]),
        ];
        assert_eq!(partners(&new, &old), [(0, 0), (1, 1)]);
    }

    #[test]
    fn a_program_that_changes_ids_leaves_names() {
        let old = [
            known("a", Some("1"), [0, 0, 10, 10]),
            known("b", Some("2"), [50, 0, 10, 10]),
        ];
        let new = [
            known("a", Some("2"), [0, 0, 10, 10]),
            known("b", Some("1"), [50, 0, 10, 10]),
            known("a", None, [0, 0, 9, 9]),
        ];
        // The second "a" fits less.
        assert_eq!(partners(&new, &old), [(0, 0), (1, 1), (2, 0)]);
    }
}
