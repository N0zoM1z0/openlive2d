//! Objects from another project, with the pictures and parameters they need.
//! The other project can be of another version; the fields that came or went
//! with the versions are known.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use l2d_xml::Node;

use crate::brushes::NO_BRUSH;
use crate::lines::LINE;
use crate::parameters::Place;
use crate::templates::{LOOK, base};
use crate::{Editor, Error, TABLES, fail, next_free};

/// Fields that newer versions added, with the value older projects mean.
const ADDED: [(&str, &str); 6] = [
    (
        "ACLayerEntry",
        r#"<b xs.n="isTransparencyShapesLayer">true</b>"#,
    ),
    (
        "CArtMeshSource",
        r#"<AlphaComposition xs.n="alphaComposition" v="OVER" />"#,
    ),
    (
        "CPartSource",
        r#"<b xs.n="useOffscreen">false</b><carray_list xs.n="clipGuidList" count="0" /><b xs.n="invertClippingMask">false</b>
<ColorComposition xs.n="colorComposition" v="NORMAL" /><AlphaComposition xs.n="alphaComposition" v="OVER" />"#,
    ),
    ("CPartForm", LOOK),
    ("ACDrawableForm", LOOK),
    ("ACDeformerForm", LOOK),
];

/// What came along.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Brought {
    /// Ids there and here.
    pub objects: Vec<(String, String)>,
    /// Parameters that were not here.
    pub parameters: Vec<String>,
    pub notes: Vec<String>,
}

impl Editor {
    /// Copy objects of another project into this one. Parts bring their
    /// content; `below` also brings what hangs on deformers. Objects whose
    /// deformer stays behind hang on the canvas here, where they were there.
    /// Parameters are matched by id. Pictures come as pictures of layers, so
    /// an atlas has to be made again.
    pub fn bring(
        &mut self,
        mut other: Editor,
        ids: &[String],
        below: bool,
        part: Option<&str>,
    ) -> Result<Brought, Error> {
        let part = match part {
            Some(p) => {
                let n = self.thing(p)?;
                if !self.is_part(n) {
                    return fail(format!("{p} is no part"));
                }
                n
            }
            None => self.root_part()?,
        };
        let mut out = Brought::default();
        for atlas in other.atlases() {
            let name = other.text(atlas, "name").unwrap_or_default().to_owned();
            other.delete_atlas(&name)?;
        }
        let chosen = other.with_content(ids, below)?;
        let among: HashSet<Node> = chosen.iter().copied().collect();
        for n in &chosen {
            let id = other.id(*n).to_owned();
            if other
                .parent_deformer(*n)
                .is_some_and(|d| !among.contains(&d))
            {
                other.set_deformer(&id, None)?;
                out.notes.push(format!("{id} left its deformer behind"));
            }
        }

        // Things of the other project that have a place here already.
        let mut map: HashMap<Node, Node> = HashMap::new();
        map.insert(other.model, self.model);
        let null = self.o.null();
        for n in other.things() {
            if !among.contains(&n) {
                map.insert(n, null);
            }
        }
        let mut guids: HashMap<String, Node> = HashMap::new();
        let mut wanted = Vec::new();
        let used: HashSet<String> = chosen
            .iter()
            .flat_map(|n| other.parameters_of(*n))
            .collect();
        for p in other.table("parameterSourceSet", "_sources") {
            let (id, guid) = (other.id(p).to_owned(), other.guid(p, "guid").to_owned());
            if !used.contains(&guid) {
                map.insert(p, null);
                continue;
            }
            match self.parameter(&id) {
                Ok(here) => {
                    if self.is_blend(here) != other.is_blend(p) {
                        return fail(format!("{id} is of another type in the other project"));
                    }
                    let ends = |e: &Editor, n: Node| -> Result<[f32; 2], Error> {
                        Ok([e.number(n, "minValue")?, e.number(n, "maxValue")?])
                    };
                    let (a, b) = (ends(self, here)?, ends(&other, p)?);
                    if b[0] < a[0] || b[1] > a[1] {
                        out.notes.push(format!(
                            "{id} runs from {} to {} here and from {} to {} there",
                            a[0], a[1], b[0], b[1]
                        ));
                    }
                    map.insert(p, here);
                    guids.insert(guid, self.need(here, "guid")?);
                }
                Err(_) => wanted.push(p),
            }
        }
        for g in other.table("parameterGroupSet", "_groups") {
            map.insert(g, null);
        }

        // Pictures: the ones the meshes use, and the files they come from.
        let mut images: Vec<Node> = Vec::new();
        let there = other.need(other.model, "textureManager")?;
        let mut groups: Vec<(Node, Vec<Node>)> = Vec::new();
        let used: HashSet<String> = chosen
            .iter()
            .filter_map(|n| other.image_input(*n))
            .map(|i| other.guid(i, "_modelImageGuid").to_owned())
            .collect();
        let known: HashMap<String, Node> = self
            .table("textureManager", "_modelImageGroups")
            .into_iter()
            .flat_map(|g| self.items(g, "_modelImages"))
            .filter_map(|i| Some((self.guid(i, "guid").to_owned(), self.get(i, "guid")?)))
            .collect();
        for g in other.items(there, "_modelImageGroups") {
            let mut here = Vec::new();
            for i in other.items(g, "_modelImages") {
                let guid = other.guid(i, "guid").to_owned();
                match (used.contains(&guid), known.get(&guid)) {
                    (true, Some(n)) => {
                        guids.insert(guid, *n);
                        map.insert(i, null);
                    }
                    (true, None) => here.push(i),
                    _ => {
                        map.insert(i, null);
                    }
                }
            }
            if here.is_empty() {
                map.insert(g, null);
            } else {
                images.extend(&here);
                groups.push((g, here));
            }
        }
        let files: HashSet<String> = images
            .iter()
            .flat_map(|i| other.items(*i, "linkedRawImageGuids"))
            .map(|g| other.uuid(g).to_owned())
            .collect();
        let wrappers: Vec<Node> = other
            .items(there, "_rawImages")
            .into_iter()
            .filter(|w| {
                let image = other.get(*w, "image");
                image.is_some_and(|i| files.contains(other.guid(i, "guid")))
            })
            .collect();

        let mut roots = chosen.clone();
        roots.extend(&wanted);
        roots.extend(groups.iter().map(|(g, _)| *g));
        roots.extend(&wrappers);
        self.transplant(&other, &roots, map.clone(), guids, &mut map)?;

        for p in &wanted {
            let new = map[p];
            let id = other.id(*p).to_owned();
            if self.used_ids().contains(&id) {
                return fail(format!("{id} is the id of an object here"));
            }
            let set = self.need(self.model, "parameterSourceSet")?;
            self.append(set, "_sources", new)?;
            self.put(new, &Place::End)?;
            self.set_flag(new, "combined", false);
            out.parameters.push(id);
        }
        self.sync_random_poses()?;
        let textures = self.need(self.model, "textureManager")?;
        let raw: HashSet<String> = wrappers
            .iter()
            .filter_map(|w| self.get(map[w], "image"))
            .map(|i| self.guid(i, "guid").to_owned())
            .collect();
        for (g, images) in &groups {
            let new = map[g];
            let images = images.iter().map(|i| map[i]).collect();
            self.set_list(new, "_modelImages", images)?;
            self.retain(new, "_linkedRawImageGuids", |e, g| raw.contains(e.uuid(g)));
            self.append(textures, "_modelImageGroups", new)?;
        }
        for w in &wrappers {
            self.append(textures, "_rawImages", map[w])?;
        }

        // New objects, with ids that are free here.
        let mut used = self.used_ids();
        let kept: HashSet<String> = chosen
            .iter()
            .map(|n| self.guid(map[n], "guid").to_owned())
            .collect();
        for n in &chosen {
            let copy = map[n];
            let old = other.id(*n).to_owned();
            let new = next_free(&old, &used);
            used.insert(new.clone());
            let id = self.need(copy, "id")?;
            self.o[id].set_attr("idstr", new.clone());
            if self.is_part(copy) {
                self.retain(copy, "_childGuids", |e, c| kept.contains(e.uuid(c)));
            }
            self.drop_extensions(copy);
            if self.tag(copy) == LINE {
                let brush = self.guid(copy, "brushGuid");
                let mut here = self.brushes().into_iter();
                if brush != NO_BRUSH && !here.any(|b| self.guid(b, "guid") == brush) {
                    self.set_line_brush(copy, "")?;
                    out.notes.push(format!("{new} lost its brush"));
                }
            }
            if self.has(copy, "clipGuidList") {
                let before = self.items(copy, "clipGuidList").len();
                self.retain(copy, "clipGuidList", |e, c| kept.contains(e.uuid(c)));
                let lost = before - self.items(copy, "clipGuidList").len();
                if lost > 0 {
                    out.notes.push(format!("{new} lost {lost} masks"));
                }
            }
            out.objects.push((old, new));
        }
        for table in TABLES {
            let sources = other.table(table, "_sources");
            for n in chosen.iter().filter(|n| sources.contains(n)) {
                self.add_source(table, map[n])?;
            }
        }
        let mut top = Vec::new();
        for n in &chosen {
            let inside = other.place_of(*n).ok();
            if !inside.is_some_and(|(p, _)| among.contains(&p)) {
                top.push((inside, map[n]));
            }
        }
        // Things of one part keep their order.
        top.sort();
        for (i, (_, n)) in top.into_iter().enumerate() {
            self.put_in_part(n, part, i)?;
        }
        Ok(out)
    }

    /// Guids of the parameters an object has keys or limits on.
    fn parameters_of(&self, n: Node) -> HashSet<String> {
        let mut out: HashSet<String> = HashSet::new();
        if let Some(grid) = self.get(n, "keyformGridSource") {
            let all = self.items(grid, "keyformBindings").into_iter();
            out.extend(all.map(|b| self.guid(b, "parameterGuid").to_owned()));
        }
        let all = self.blend_targets(n).into_iter();
        out.extend(all.map(|t| self.guid(t, "parameterGuid").to_owned()));
        for l in self.limits(n) {
            for field in ["morphTargetParameterGuid", "constraintParameterGuid"] {
                out.insert(self.guid(l, field).to_owned());
            }
        }
        out
    }

    /// Copy everything below some nodes of another document. `known` says
    /// what stands for which node here, `guids` the same for identities. All
    /// that has an identity gets a new one. Adds the copies to `map`.
    pub(crate) fn transplant(
        &mut self,
        other: &Editor,
        roots: &[Node],
        known: HashMap<Node, Node>,
        mut guids: HashMap<String, Node>,
        map: &mut HashMap<Node, Node>,
    ) -> Result<(), Error> {
        let mut order = Vec::new();
        let mut seen: HashSet<Node> = known.keys().copied().collect();
        let mut stack = roots.to_vec();
        while let Some(n) = stack.pop() {
            if seen.insert(n) {
                order.push(n);
                stack.extend(other.o[n].children.iter().map(|(_, c)| *c));
            }
        }
        // Constants like the guid of the root deformer are the same here.
        let mut here: HashMap<String, Node> = HashMap::new();
        for n in self.o.reachable() {
            if let Some(uuid) = self.o[n].attr("uuid") {
                here.entry(uuid.to_owned()).or_insert(n);
            }
        }
        for n in &order {
            let own = other.o[*n].children.iter();
            for (name, c) in own.filter(|(k, _)| matches!(k.as_deref(), Some("guid" | "meshGuid")))
            {
                let class = other.o[*c].tag.clone();
                if class.ends_with("Guid") && other.o[*c].attr("uuid").is_some() {
                    let uuid = other.uuid(*c).to_owned();
                    if name.is_some() && !guids.contains_key(&uuid) {
                        let new = self.new_guid(&class);
                        guids.insert(uuid, new);
                    }
                }
            }
        }
        for n in &order {
            let o = &other.o[*n];
            let new = match o.attr("uuid") {
                Some(uuid) if o.tag.ends_with("Guid") => match guids.get(uuid).or(here.get(uuid)) {
                    Some(new) => *new,
                    None => {
                        let new = self.o.add(o.clone().without_number());
                        guids.insert(uuid.to_owned(), new);
                        new
                    }
                },
                _ => {
                    let mut o = o.clone().without_number();
                    if &*o.tag == "file"
                        && let Some(path) = o.attr("path").map(str::to_owned)
                    {
                        let mut all = other.archive.entries.iter();
                        if let Some(entry) = all.find(|e| e.name == path) {
                            let stem = path.trim_end_matches(".png");
                            let stem = stem.trim_end_matches(|c: char| c.is_ascii_digit());
                            let stem = stem.trim_end_matches('_').to_owned();
                            let name = self.add_file(&stem, entry.data.clone());
                            o.set_attr("path", name);
                        }
                    }
                    self.o.add(o)
                }
            };
            map.insert(*n, new);
        }
        let null = self.o.null();
        for n in &order {
            let new = map[n];
            // Some classes are only called that, and have fields like any other.
            let o = &other.o[*n];
            if o.tag.ends_with("Guid") && o.attr("uuid").is_some() {
                continue;
            }
            let children = other.o[*n].children.iter();
            let children = children.map(|(k, c)| (k.clone(), map.get(c).copied().unwrap_or(null)));
            self.o[new].children = children.collect();
        }
        // Objects of this project show what its version knows.
        let mut siblings: HashMap<Rc<str>, Node> = HashMap::new();
        for n in self.o.reachable() {
            siblings.entry(self.o[n].tag.clone()).or_insert(n);
        }
        for n in &order {
            let sibling = siblings.get(&other.o[*n].tag).copied();
            self.adapt(map[n], sibling)?;
        }
        Ok(())
    }

    /// Give an object of another version the fields its class has here.
    fn adapt(&mut self, n: Node, sibling: Option<Node>) -> Result<(), Error> {
        let tag = self.o[n].tag.clone();
        let missing: Option<Node> = match &*tag {
            "ACParameterControllableSource" => {
                let form = self.o.null();
                let text = base("").replace(r#"xs.n="super""#, "");
                Some(self.build(&text, &[("form", form)])?)
            }
            "MeshGenerateSetting" => {
                // One density became two.
                if let Some(both) = self.get(n, "polygonDensity") {
                    self.o[n].children.retain(|(_, c)| *c != both);
                    for (i, name) in ["polygonOuterDensity", "polygonInnerDensity"]
                        .into_iter()
                        .enumerate()
                    {
                        self.o[n].children.insert(i, (Some(name.into()), both));
                    }
                }
                None
            }
            _ => match ADDED.iter().find(|(t, _)| *t == &*tag) {
                Some((_, text)) => Some(self.build(&format!("<{tag}>{text}</{tag}>"), &[])?),
                None => None,
            },
        };
        let Some(missing) = missing else {
            return Ok(());
        };
        let fits = |e: &Self, name: &str| sibling.is_none_or(|s| e.has(s, name));
        for (name, value) in self.o[missing].children.clone() {
            let Some(name) = name else { continue };
            if !self.has(n, &name) && fits(self, &name) {
                self.o[n].children.push((Some(name), value));
            }
        }
        let gone = |name: &str| match &*tag {
            "ACParameterControllableSource" => name == "internalColor_indirect_argb",
            "CPartSource" => name == "targetDeformerGuid",
            _ => false,
        };
        let added: Vec<_> = self.o[missing].children.clone();
        let mut children = std::mem::take(&mut self.o[n].children);
        children.retain(|(k, _)| {
            let Some(k) = k.as_deref() else { return true };
            let new = added.iter().any(|(a, _)| a.as_deref() == Some(k));
            if new {
                fits(self, k)
            } else {
                !gone(k) || sibling.is_some_and(|s| self.has(s, k))
            }
        });
        // Fields that were added stand where they stand in other objects.
        if let Some(sibling) = sibling.filter(|_| !added.is_empty()) {
            let order = &self.o[sibling].children;
            let place = |k: &Option<Rc<str>>| order.iter().position(|(o, _)| o == k);
            let mut last = None;
            let mut places = Vec::new();
            for (k, _) in &children {
                last = place(k).or(last);
                places.push(last);
            }
            let mut sorted: Vec<_> = places.into_iter().zip(children).collect();
            sorted.sort_by_key(|(p, _)| *p);
            children = sorted.into_iter().map(|(_, c)| c).collect();
        }
        self.o[n].children = children;
        Ok(())
    }
}
