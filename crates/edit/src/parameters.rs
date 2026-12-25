//! Parameters and their groups.

use l2d_xml::{Node, Object};

use crate::{Editor, Error, Keys, fail};

/// Where a parameter stands in its palette.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Place {
    /// At the end, in no group.
    #[default]
    End,
    /// At the end of a group.
    In(String),
    /// Behind another parameter, and behind its pair.
    After(String),
}

/// What to set on a parameter; the rest stays.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Change {
    pub id: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub min: Option<f32>,
    pub max: Option<f32>,
    pub default: Option<f32>,
    /// The end of the range is the beginning again.
    pub repeat: Option<bool>,
    /// Drives blend shapes.
    pub blend: Option<bool>,
    /// Shown as a plane with the parameter behind it.
    pub combined: Option<bool>,
    pub decimals: Option<i32>,
}

impl Editor {
    pub(crate) fn parameters(&self) -> Vec<Node> {
        self.table("parameterSourceSet", "_sources")
    }

    pub(crate) fn groups(&self) -> Vec<Node> {
        self.table("parameterGroupSet", "_groups")
    }

    pub(crate) fn root_group(&self) -> Result<Node, Error> {
        self.need(self.model, "rootParameterGroup")
    }

    pub(crate) fn group(&self, id: &str) -> Result<Node, Error> {
        let mut all = self.groups().into_iter();
        all.find(|g| self.id(*g) == id)
            .ok_or_else(|| Error(format!("there is no parameter group {id}")))
    }

    /// The group that lists a parameter or a group.
    pub(crate) fn group_of(&self, member: Node) -> Option<Node> {
        let guid = self.guid(member, "guid");
        let mut all = self.groups().into_iter();
        all.find(|g| {
            let mut children = self.items(*g, "_childGuids").into_iter();
            children.any(|c| self.o[c].attr("uuid") == Some(guid))
        })
    }

    pub(crate) fn take_out(&mut self, member: Node) {
        let guid = self.guid(member, "guid").to_owned();
        for g in self.groups() {
            self.retain(g, "_childGuids", |e, c| e.o[c].attr("uuid") != Some(&guid));
        }
    }

    pub(crate) fn put(&mut self, member: Node, place: &Place) -> Result<(), Error> {
        let (group, at) = match place {
            Place::End => (self.root_group()?, usize::MAX),
            Place::In(id) => (self.group(id)?, usize::MAX),
            Place::After(id) => {
                let other = self.parameter(id)?;
                if other == member {
                    return fail(format!("{id} cannot stand behind itself"));
                }
                let group = self.group_of(other);
                let group = group.ok_or_else(|| Error(format!("{id} is in no group")))?;
                let guid = self.guid(other, "guid").to_owned();
                let children = self.items(group, "_childGuids");
                let here = |c: &Node| self.o[*c].attr("uuid") == Some(&guid);
                let at = children.iter().position(here).unwrap_or(0) + 1;
                // Do not come between a pair.
                (group, at + usize::from(self.flag(other, "combined")))
            }
        };
        let guid = self.need(member, "guid")?;
        let mut children = self.items(group, "_childGuids");
        children.insert(at.min(children.len()), guid);
        self.set_list(group, "_childGuids", children)?;
        let parent = self.need(group, "guid")?;
        self.o.set_field(member, "parentGroupGuid", parent);
        Ok(())
    }

    fn set_id(&mut self, n: Node, class: &str, id: &str) -> Node {
        let mut o = Object::new(class);
        o.set_attr("idstr", id);
        let o = self.o.add(o);
        self.o.set_field(n, "id", o);
        o
    }

    /// Another id for a parameter or a group that is in the project already.
    pub(crate) fn rename_id(&mut self, n: Node, class: &str, id: &str) -> Result<(), Error> {
        let old = self.id(n).to_owned();
        let new = self.set_id(n, class, id);
        // Random poses know parameters and groups by their ids.
        let manager = self.get(self.model, "randomPoseSetting");
        let settings = manager.map(|m| self.items(m, "_settings"));
        for s in settings.unwrap_or_default() {
            for list in ["parameters.keys", "groups.keys"] {
                let mut keys = self.items(s, list);
                let mut found = false;
                for k in &mut keys {
                    if self.o[*k].attr("idstr") == Some(&old) {
                        *k = new;
                        found = true;
                    }
                }
                if found {
                    self.set_list(s, list, keys)?;
                }
            }
        }
        Ok(())
    }

    /// A new parameter; it returns the id.
    pub fn create_parameter(&mut self, change: &Change, place: &Place) -> Result<String, Error> {
        let Some(&model) = self.parameters().first() else {
            return fail("projects without any parameter are not supported yet");
        };
        let id = match &change.id {
            Some(id) => {
                self.check_new_id(id)?;
                id.clone()
            }
            None => self.free_id("Param"),
        };
        let count = self.parameters().len();
        // The other parameters show which fields this version has.
        let n = self.copy(model);
        let guid = self.new_guid("CParameterGuid");
        self.o.set_field(n, "guid", guid);
        self.set_id(n, "CParameterId", &id);
        self.set_constant(n, "paramType", "Type", "NORMAL");
        for (name, v) in [
            ("minValue", -30.0),
            ("maxValue", 30.0),
            ("defaultValue", 0.0),
        ] {
            self.set_f32(n, name, v);
        }
        self.set_i32(n, "decimalPlaces", 3);
        self.set_f32(n, "snapEpsilon", 0.001);
        self.set_flag(n, "isRepeat", false);
        self.set_flag(n, "combined", false);
        self.set_text(n, "name", "s", format!("Parameter {count}"));
        self.set_text(n, "description", "s", "");
        let set = self.need(self.model, "parameterSourceSet")?;
        self.append(set, "_sources", n)?;
        self.put(n, place)?;
        let rest = Change {
            id: None,
            ..change.clone()
        };
        self.apply(n, &rest)?;
        self.sync_random_poses()?;
        Ok(id)
    }

    /// Change a parameter. Keys stay where they are, also outside of a new
    /// range; the answer names the objects that have such keys.
    pub fn change_parameter(&mut self, id: &str, change: &Change) -> Result<Vec<String>, Error> {
        let n = self.parameter(id)?;
        self.apply(n, change)?;
        self.sync_random_poses()?;
        let (min, max): (f32, f32) = (self.number(n, "minValue")?, self.number(n, "maxValue")?);
        let guid = self.guid(n, "guid").to_owned();
        let outside = |object: &Node| {
            let grid = self.binding(*object, &guid).map(|b| self.keys_of(b));
            let blend = self.blend_targets(*object).into_iter();
            let blend = blend
                .filter(|t| self.guid(*t, "parameterGuid") == guid)
                .filter_map(|t| self.number(t, "keyValue").ok());
            let mut keys = grid.into_iter().flatten().chain(blend);
            keys.any(|k| !(min..=max).contains(&k))
        };
        let objects = self.things().into_iter().filter(outside);
        Ok(objects.map(|o| self.id(o).to_owned()).collect())
    }

    fn apply(&mut self, n: Node, c: &Change) -> Result<(), Error> {
        let guid = self.guid(n, "guid").to_owned();
        let now = |name: &'static str| self.number::<f32>(n, name);
        let min = c.min.map_or_else(|| now("minValue"), Ok)?;
        let max = c.max.map_or_else(|| now("maxValue"), Ok)?;
        let default = c.default.map_or_else(|| now("defaultValue"), Ok)?;
        // Written so that numbers that are none fail, too.
        let ordered = min < max && min <= default && default <= max;
        if !ordered || min < -999_999.9 || max > 999_999.9 {
            return fail(format!(
                "the range {min} to {max} with the default {default} is not possible"
            ));
        }
        if let Some(id) = &c.id
            && id != self.id(n)
        {
            self.check_new_id(id)?;
            self.rename_id(n, "CParameterId", id)?;
        }
        if let Some(name) = &c.name {
            if name.trim().is_empty() {
                return fail("a parameter needs a name");
            }
            self.set_text(n, "name", "s", name);
        }
        if let Some(text) = &c.description {
            self.set_text(n, "description", "s", text);
        }
        for (name, new, v) in [
            ("minValue", c.min, min),
            ("maxValue", c.max, max),
            ("defaultValue", c.default, default),
        ] {
            if new.is_some() {
                self.set_f32(n, name, v);
            }
        }
        if let Some(places) = c.decimals {
            if !(1..=5).contains(&places) {
                return fail("a parameter shows 1 to 5 decimals");
            }
            self.set_i32(n, "decimalPlaces", places);
            self.set_f32(n, "snapEpsilon", 0.1f64.powi(places) as f32);
        }
        let in_effect = self.effects_with(&guid).next().is_some();
        if let Some(blend) = c.blend
            && blend != self.is_blend(n)
        {
            let used = self.things().into_iter().any(|o| {
                let targets = self.blend_targets(o);
                self.binding(o, &guid).is_some()
                    || targets
                        .iter()
                        .any(|t| self.guid(*t, "parameterGuid") == guid)
            });
            if used {
                return fail("the type can only change while no object has keys on it");
            }
            if in_effect {
                return fail("parameters for blinking and lip sync cannot drive blend shapes");
            }
            let kind = if blend { "MORPH_TARGET" } else { "NORMAL" };
            self.set_constant(n, "paramType", "Type", kind);
        }
        if let Some(combined) = c.combined {
            self.set_flag(n, "combined", combined);
        }
        if let Some(repeat) = c.repeat {
            if repeat && in_effect {
                return fail("parameters for blinking and lip sync cannot repeat");
            }
            self.set_flag(n, "isRepeat", repeat);
        }
        // Whatever goes around needs keys at both ends.
        if self.flag(n, "isRepeat") && !self.is_blend(n) {
            let id = self.id(n).to_owned();
            for o in self.things() {
                if self.binding(o, &guid).is_some() {
                    let object = self.id(o).to_owned();
                    self.add_keys(&object, &id, &Keys::Two)?;
                }
            }
        }
        Ok(())
    }

    /// Delete a parameter. Objects keep the look they have at its default.
    pub fn delete_parameter(&mut self, id: &str) -> Result<(), Error> {
        let n = self.parameter(id)?;
        let guid = self.guid(n, "guid").to_owned();
        self.cut_off_all(id)?;
        let physics = self.get(self.model, "physicsSettingsSourceSet");
        let pendulums = physics.map(|p| self.items(p, "_sourceCubismPhysics"));
        for p in pendulums.unwrap_or_default() {
            self.retain(p, "inputs", |e, i| e.guid(i, "source") != guid);
            self.retain(p, "outputs", |e, o| e.guid(o, "destination") != guid);
        }
        // Without this the parameter in front would pair with the next one.
        if let Some(group) = self.group_of(n) {
            let children = self.items(group, "_childGuids");
            let here = |c: &Node| self.o[*c].attr("uuid") == Some(&guid);
            let before = children
                .iter()
                .position(here)
                .and_then(|i| i.checked_sub(1));
            let before = before.and_then(|i| self.o[children[i]].attr("uuid").map(str::to_owned));
            if let Some(p) = before.and_then(|g| self.parameter_by_guid(&g))
                && self.flag(p, "combined")
            {
                self.set_flag(p, "combined", false);
            }
        }
        self.take_out(n);
        let set = self.need(self.model, "parameterSourceSet")?;
        self.retain(set, "_sources", |_, p| p != n);
        let lists: Vec<Node> = self.effects_with(&guid).collect();
        for list in lists {
            let left = self.o.items(list);
            let left = left.filter(|g| self.o[*g].attr("uuid") != Some(&guid));
            let left = left.collect();
            self.o.set_items(list, left);
        }
        self.sync_random_poses()
    }

    /// Say which parameters an effect moves: `EYE_BLINK` or `LIPSYNC`.
    pub fn set_effect(&mut self, effect: &str, parameters: &[String]) -> Result<(), Error> {
        let mut guids = Vec::new();
        for id in parameters {
            let p = self.parameter(id)?;
            if self.is_blend(p) || self.flag(p, "isRepeat") {
                return fail(format!(
                    "{id} drives blend shapes or repeats, so no effect can move it"
                ));
            }
            guids.push(self.need(p, "guid")?);
        }
        let info = self.need(self.model, "modelInfo")?;
        let groups = self.need(info, "_effectParameterGroups")?;
        let mut entries = self.items(groups, "_parameterGroups");
        entries.retain(|e| self.constant(*e, "key") != effect);
        if !guids.is_empty() {
            let entry = self.o.add(Object::new("entry"));
            self.set_constant(entry, "key", "EffectParameterType", effect);
            let list = self.o.add(Object::new("carray_list"));
            self.o.set_items(list, guids);
            self.o.set_field(entry, "value", list);
            entries.push(entry);
        }
        let map = self.need(groups, "_parameterGroups")?;
        self.o[map].attrs.retain(|(k, _)| &**k != "keyType");
        self.o.set_items(map, entries.clone());
        if entries.is_empty() {
            self.o[map].set_attr("keyType", "string");
        }
        Ok(())
    }

    /// Ids of the parameters that `EYE_BLINK` or `LIPSYNC` moves, in the order
    /// of the parameters.
    pub(crate) fn effect_group(&self, effect: &str) -> Result<Vec<String>, Error> {
        let info = self.need(self.model, "modelInfo")?;
        let groups = self.get(info, "_effectParameterGroups");
        let entries = groups.map(|g| self.items(g, "_parameterGroups"));
        let mut entries = entries.unwrap_or_default().into_iter();
        let Some(entry) = entries.find(|e| self.constant(*e, "key") == effect) else {
            return Ok(Vec::new());
        };
        let guids = self.items(entry, "value");
        let guids: Vec<&str> = guids.iter().map(|g| self.uuid(*g)).collect();
        let all = self.parameters().into_iter();
        let inside = all.filter(|p| guids.contains(&self.guid(*p, "guid")));
        Ok(inside.map(|p| self.id(p).to_owned()).collect())
    }

    /// Lists of parameters that blinking or lip sync moves, with this one.
    fn effects_with(&self, guid: &str) -> impl Iterator<Item = Node> {
        let info = self.get(self.model, "modelInfo");
        let groups = info.and_then(|i| self.get(i, "_effectParameterGroups"));
        let entries = groups.map(|g| self.items(g, "_parameterGroups"));
        let lists = entries.unwrap_or_default().into_iter();
        let lists = lists.filter_map(|e| self.get(e, "value"));
        let with = |l: &Node| {
            let mut all = self.o.items(*l);
            all.any(|g| self.o[g].attr("uuid") == Some(guid))
        };
        lists.filter(with).collect::<Vec<_>>().into_iter()
    }

    /// A new parameter with the same settings, but without keys.
    pub fn duplicate_parameter(&mut self, id: &str) -> Result<String, Error> {
        let n = self.parameter(id)?;
        let new = self.free_id(id);
        let change = Change {
            id: Some(new.clone()),
            name: self.text(n, "name").map(str::to_owned),
            description: self.text(n, "description").map(str::to_owned),
            min: Some(self.number(n, "minValue")?),
            max: Some(self.number(n, "maxValue")?),
            default: Some(self.number(n, "defaultValue")?),
            blend: Some(self.is_blend(n)),
            ..Change::default()
        };
        self.create_parameter(&change, &Place::After(id.to_owned()))?;
        Ok(new)
    }

    pub fn move_parameter(&mut self, id: &str, place: &Place) -> Result<(), Error> {
        let n = self.parameter(id)?;
        // A place that does not exist must not lose the parameter.
        match place {
            Place::In(g) => _ = self.group(g)?,
            Place::After(p) => _ = self.parameter(p)?,
            Place::End => {}
        }
        if *place == Place::After(id.to_owned()) {
            return fail(format!("{id} cannot stand behind itself"));
        }
        self.take_out(n);
        self.put(n, place)
    }

    /// A new group at the end; it returns the id.
    pub fn create_group(&mut self, name: &str, id: Option<&str>) -> Result<String, Error> {
        let id = match id {
            Some(id) => {
                self.check_new_id(id)?;
                id.to_owned()
            }
            None => self.free_id("ParamGroup"),
        };
        let root = self.root_group()?;
        let g = self.copy(root);
        let guid = self.new_guid("CParameterGroupGuid");
        self.o.set_field(g, "guid", guid);
        self.set_id(g, "CParameterGroupId", &id);
        self.set_text(g, "name", "s", name);
        self.set_text(g, "description", "s", "");
        self.set_flag(g, "folderIsOpened", true);
        self.set_list(g, "_childGuids", Vec::new())?;
        let set = self.need(self.model, "parameterGroupSet")?;
        self.append(set, "_groups", g)?;
        self.put(g, &Place::End)?;
        self.sync_random_poses()?;
        Ok(id)
    }

    pub fn change_group(
        &mut self,
        id: &str,
        name: Option<&str>,
        new_id: Option<&str>,
    ) -> Result<(), Error> {
        let g = self.group(id)?;
        if let Some(name) = name {
            self.set_text(g, "name", "s", name);
        }
        if let Some(new) = new_id.filter(|new| *new != id) {
            self.check_new_id(new)?;
            self.rename_id(g, "CParameterGroupId", new)?;
        }
        self.sync_random_poses()
    }

    /// Delete a group with all its parameters.
    pub fn delete_group(&mut self, id: &str) -> Result<Vec<String>, Error> {
        let g = self.group(id)?;
        if g == self.root_group()? {
            return fail("the root group cannot be deleted");
        }
        let mut gone = Vec::new();
        for child in self.items(g, "_childGuids") {
            let guid = self.o[child].attr("uuid").unwrap_or_default().to_owned();
            if let Some(p) = self.parameter_by_guid(&guid) {
                let id = self.id(p).to_owned();
                self.delete_parameter(&id)?;
                gone.push(id);
            }
        }
        self.take_out(g);
        let set = self.need(self.model, "parameterGroupSet")?;
        self.retain(set, "_groups", |_, x| x != g);
        self.sync_random_poses()?;
        Ok(gone)
    }

    /// The tables for random poses list every parameter and group by id.
    pub(crate) fn sync_random_poses(&mut self) -> Result<(), Error> {
        let manager = self.get(self.model, "randomPoseSetting");
        let settings = manager.map(|m| self.items(m, "_settings"));
        let settings = settings.unwrap_or_default();
        let ids = |list: Vec<Node>| -> Vec<(String, Option<Node>)> {
            let id = |n: Node| (self.id(n).to_owned(), self.get(n, "id"));
            list.into_iter().map(id).collect()
        };
        let parameters = ids(self.parameters());
        let groups = ids(self.groups());
        for s in settings {
            for (table, wanted, class, flag) in [
                (
                    "parameters",
                    &parameters,
                    "CRandomPoseParamData",
                    "isEnable",
                ),
                ("groups", &groups, "CRandomPoseGroupData", "isExpand"),
            ] {
                let (keys, values) = (format!("{table}.keys"), format!("{table}.values"));
                if self.get(s, &keys).is_none() {
                    continue;
                }
                let old = self.items(s, &keys);
                let mut pairs: Vec<(Node, Node)> =
                    old.into_iter().zip(self.items(s, &values)).collect();
                let id_of = |e: &Self, n: Node| e.o[n].attr("idstr").map(str::to_owned);
                pairs.retain(|(k, _)| {
                    let id = id_of(self, *k);
                    wanted.iter().any(|(w, _)| Some(w) == id.as_ref())
                });
                let on = pairs.is_empty() || pairs.iter().any(|(_, v)| self.flag(*v, flag));
                for (id, node) in wanted {
                    let known = pairs
                        .iter()
                        .any(|(k, _)| id_of(self, *k).as_ref() == Some(id));
                    if let (false, Some(node)) = (known, node) {
                        let v = self.o.add(Object::new(class));
                        self.set_flag(v, flag, on || table == "groups");
                        pairs.push((*node, v));
                    }
                }
                let (k, v) = pairs.into_iter().unzip();
                self.set_list(s, &keys, k)?;
                self.set_list(s, &values, v)?;
            }
        }
        Ok(())
    }
}
