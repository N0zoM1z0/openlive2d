//! Copies of objects inside a project. A copy has its own forms, keys and
//! extensions; pictures, parameters and what is not copied stay shared.
//! Rules: `docs/reverse-engineering/11-editing.md`, 3.4.

use std::collections::{HashMap, HashSet};

use l2d_xml::Node;

use crate::{Editor, Error, TABLES, fail, next_free};

/// Things that copies share with the original.
const SHARED: [&str; 8] = [
    "null",
    "file",
    "CoordType",
    "GTexture2D",
    "CImageIcon",
    "CImageResource",
    "CWritableImage",
    "CModelSource",
];

/// Extensions that the reference does not copy.
const DROPPED: [&str; 2] = [
    "CSubdivisionExtension",
    "CCurveForRotationDeformerExtension",
];

impl Editor {
    /// Objects with everything that has to come along: the content of parts,
    /// what hangs on deformers (when `below`), glues between two of them.
    pub(crate) fn with_content(&self, ids: &[String], below: bool) -> Result<Vec<Node>, Error> {
        let mut stack: Vec<Node> = ids
            .iter()
            .map(|i| self.thing(i))
            .collect::<Result<_, _>>()?;
        if stack.contains(&self.root_part()?) {
            return fail("the root part cannot be copied");
        }
        let things = self.things();
        let mut by_guid: HashMap<&str, Node> = HashMap::new();
        for n in &things {
            by_guid.insert(self.guid(*n, "guid"), *n);
        }
        let ends = |glue: Node| {
            let guids = ["targetArtMeshA_guid", "targetArtMeshB_guid"].map(|f| self.guid(glue, f));
            guids.map(|g| by_guid.get(g).copied())
        };
        let mut chosen = HashSet::new();
        while let Some(n) = stack.pop() {
            if !chosen.insert(n) {
                continue;
            }
            if self.is_part(n) {
                let inside = self.items(n, "_childGuids").into_iter();
                stack.extend(inside.filter_map(|c| by_guid.get(self.o[c].attr("uuid")?).copied()));
            }
            if self.tag(n) == "CGlueSource" {
                stack.extend(ends(n).into_iter().flatten());
            }
            if below && self.tag(n).ends_with("DeformerSource") {
                let on_it = things
                    .iter()
                    .filter(|x| self.parent_deformer(**x) == Some(n));
                stack.extend(on_it);
            }
        }
        for n in &things {
            if self.tag(*n) == "CGlueSource" {
                let both = ends(*n);
                if both.iter().all(|e| e.is_some_and(|e| chosen.contains(&e))) {
                    chosen.insert(*n);
                }
            }
        }
        Ok(things.into_iter().filter(|n| chosen.contains(n)).collect())
    }

    /// Everything that belongs to these objects alone.
    fn belongings(&self, roots: &[Node]) -> Vec<Node> {
        let mut kept: HashSet<Node> = self.things().into_iter().collect();
        for (table, list) in [
            ("parameterSourceSet", "_sources"),
            ("parameterGroupSet", "_groups"),
        ] {
            kept.extend(self.table(table, list));
        }
        for n in roots {
            kept.remove(n);
        }
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        let mut stack = roots.to_vec();
        while let Some(n) = stack.pop() {
            let tag = &*self.o[n].tag;
            if kept.contains(&n) || tag.ends_with("Guid") || SHARED.contains(&tag) {
                continue;
            }
            if seen.insert(n) {
                out.push(n);
                stack.extend(self.o[n].children.iter().map(|(_, c)| *c));
            }
        }
        out
    }

    pub(crate) fn drop_extensions(&mut self, copy: Node) {
        self.retain(copy, "_extensions", |e, x| {
            let watches = !e.items(x, "observers").is_empty();
            let tag = e.tag(x);
            !DROPPED.contains(&tag) && (tag != "CTopologyObserverExtension" || watches)
        });
    }

    /// Copy objects, each in front of its original. Parts bring their
    /// content; `below` also brings what hangs on deformers. With `rename`,
    /// the first text becomes the second one in ids and names. Returns the
    /// ids of originals and copies.
    pub fn duplicate(
        &mut self,
        ids: &[String],
        below: bool,
        rename: Option<[&str; 2]>,
    ) -> Result<Vec<(String, String)>, Error> {
        let chosen = self.with_content(ids, below)?;
        let own = self.belongings(&chosen);

        // New identities for all that have one.
        let mut guids: HashMap<String, Node> = HashMap::new();
        for n in &own {
            let children = self.o[*n].children.clone();
            for (name, c) in children {
                let class = self.o[c].tag.clone();
                if name.as_deref() == Some("guid") && class.ends_with("Guid") {
                    let old = self.uuid(c).to_owned();
                    let new = self.new_guid(&class);
                    guids.entry(old).or_insert(new);
                }
            }
        }
        let mut copies: HashMap<Node, Node> = HashMap::new();
        for n in &own {
            let copy = self.o[*n].clone().without_number();
            copies.insert(*n, self.o.add(copy));
        }
        for copy in copies.values().copied().collect::<Vec<_>>() {
            let mut children = std::mem::take(&mut self.o[copy].children);
            for (_, c) in &mut children {
                if let Some(new) = copies.get(c) {
                    *c = *new;
                } else if let Some(new) = self.o[*c].attr("uuid").and_then(|u| guids.get(u)) {
                    *c = *new;
                }
            }
            self.o[copy].children = children;
        }

        let new_guids: HashSet<Node> = guids.values().copied().collect();
        let renamed = |text: &str| match rename {
            Some([from, to]) if !from.is_empty() => text.replace(from, to),
            _ => text.to_owned(),
        };
        let mut used = self.used_ids();
        let mut out = Vec::new();
        // Copies with their places, by the part they go to.
        let mut places: Vec<(Node, Vec<(usize, Node)>)> = Vec::new();
        for n in &chosen {
            let copy = copies[n];
            let old = self.id(*n).to_owned();
            let new = next_free(&renamed(&old), &used);
            used.insert(new.clone());
            let id = self.need(copy, "id")?;
            self.o[id].set_attr("idstr", new.clone());
            if let Some(name) = self.text(copy, "localName") {
                let name = renamed(name);
                self.set_text(copy, "localName", "s", name);
            }
            if self.is_part(copy) {
                self.retain(copy, "_childGuids", |_, c| new_guids.contains(&c));
            }
            self.drop_extensions(copy);
            if let Ok((part, at)) = self.place_of(*n)
                && !chosen.contains(&part)
            {
                match places.iter_mut().find(|(p, _)| *p == part) {
                    Some((_, all)) => all.push((at, copy)),
                    None => places.push((part, vec![(at, copy)])),
                }
            }
            out.push((old, new));
        }
        for table in TABLES {
            let sources = self.table(table, "_sources");
            for n in chosen.iter().filter(|n| sources.contains(n)) {
                self.add_source(table, copies[n])?;
            }
        }
        for (part, mut all) in places {
            all.sort_by_key(|(at, _)| *at);
            let first = all.first().map_or(0, |(at, _)| *at);
            for (i, (_, copy)) in all.into_iter().enumerate() {
                self.put_in_part(copy, part, first + i)?;
            }
        }
        Ok(out)
    }
}
