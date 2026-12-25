//! Ids, names and ranges as CSV files, for people with a spreadsheet. The
//! columns are those of the reference (`docs/reverse-engineering/16-modeling-tools.md`,
//! 4.5 to 4.7).

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use l2d_xml::{Node, Object, java_f32};

use crate::parameters::{Change, Place};
use crate::{Editor, Error, fail, is_valid_id};

const OBJECTS: [&str; 5] = ["GUID", "Types", "ID", "Name", "Label color"];
const PARAMETERS: [&str; 11] = [
    "GUID",
    "Types",
    "ID",
    "Name",
    "Group",
    "Minimum Value",
    "Default Value",
    "Maximum Value",
    "Repeat",
    "Description",
    "Label color",
];

const KINDS: [(&str, &str); 7] = [
    ("PART", "CPartSource"),
    ("WARP_DEFORMER", "CWarpDeformerSource"),
    ("ROTATION_DEFORMER", "CRotationDeformerSource"),
    ("ARTMESH", "CArtMeshSource"),
    ("ARTPATH", "CArtPathSource"),
    ("GLUE", "CGlueSource"),
    ("ALIAS", "CAliasSource"),
];

const LABELS: [&str; 9] = [
    "CUSTOM",
    "UNDEFINED",
    "RED",
    "ORANGE",
    "YELLOW",
    "GREEN",
    "BLUE",
    "PURPLE",
    "GRAY",
];

/// What a table did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Imported {
    /// Rows about things that were there.
    pub changed: usize,
    /// Ids of new parameters and groups.
    pub created: Vec<String>,
}

fn line(out: &mut String, fields: &[&str]) {
    for (i, f) in fields.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        if f.contains([',', '"', '\n', '\r']) {
            let _ = write!(out, "\"{}\"", f.replace('"', "\"\""));
        } else {
            out.push_str(f);
        }
    }
    out.push('\n');
}

/// Rows of a CSV file. Empty lines are left out.
fn rows(text: &str) -> Result<Vec<Vec<String>>, Error> {
    let mut out = Vec::new();
    let mut row = vec![String::new()];
    let mut quoted = false;
    let mut letters = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = letters.next() {
        let Some(field) = row.last_mut() else { break };
        match c {
            '"' if quoted && letters.peek() == Some(&'"') => {
                letters.next();
                field.push('"');
            }
            '"' if quoted || field.is_empty() => quoted = !quoted,
            ',' if !quoted => row.push(String::new()),
            '\r' if !quoted => {}
            '\n' if !quoted => out.push(std::mem::replace(&mut row, vec![String::new()])),
            c => field.push(c),
        }
    }
    if quoted {
        return fail("the table ends inside of a quoted text");
    }
    out.push(row);
    out.retain(|r| r.iter().any(|f| !f.trim().is_empty()));
    Ok(out)
}

/// A checked row.
struct Row {
    line: usize,
    /// Nothing for something new.
    node: Option<Node>,
    fields: Vec<String>,
}

impl Editor {
    fn label(&self, n: Node) -> String {
        let Some(label) = self.get(n, "labelColor") else {
            return String::new();
        };
        let kind = self.constant(label, "labelType");
        let color: i32 = self.number(label, "customizedColorInt").unwrap_or(-1);
        let color = color as u32;
        match color >> 24 {
            255 => format!("{kind}:#{:06X}", color & 0xFF_FFFF),
            _ => format!("{kind}:#{color:08X}"),
        }
    }

    fn set_label(&mut self, n: Node, text: &str) {
        let Some(label) = self.get(n, "labelColor") else {
            return;
        };
        let Some((kind, color)) = text.split_once(':') else {
            return;
        };
        let kind = match LABELS.contains(&kind) {
            true => kind,
            false => "UNDEFINED",
        };
        self.set_constant(label, "labelType", "CLabelColorType", kind);
        let digits = color.trim_start_matches('#');
        let value = u32::from_str_radix(digits, 16).unwrap_or(u32::MAX);
        let value = if digits.len() > 6 {
            value
        } else {
            value | 0xFF00_0000
        };
        self.set_i32(label, "customizedColorInt", value as i32);
    }

    /// Parts with their content, a part first; without the root part.
    fn tree(&self) -> Result<Vec<Node>, Error> {
        let things = self.things();
        let by_guid: HashMap<&str, Node> =
            things.iter().map(|n| (self.guid(*n, "guid"), *n)).collect();
        let inside = |p: Node| {
            let children = self.items(p, "_childGuids").into_iter().rev();
            let nodes = children.filter_map(|c| by_guid.get(self.uuid(c)).copied());
            nodes.collect::<Vec<_>>()
        };
        let mut stack = inside(self.root_part()?);
        let mut out = Vec::new();
        while let Some(n) = stack.pop() {
            if out.len() > things.len() {
                return fail("a part is inside of itself");
            }
            out.push(n);
            if self.is_part(n) {
                stack.extend(inside(n));
            }
        }
        Ok(out)
    }

    /// Ids, names and label colors of all objects.
    pub fn object_table(&self) -> Result<String, Error> {
        let mut out = String::new();
        line(&mut out, &OBJECTS);
        for n in self.tree()? {
            let kind = KINDS.iter().find(|(_, tag)| *tag == self.tag(n));
            let id = self.id(n);
            let name = self.text(n, "localName").filter(|s| !s.is_empty());
            let fields = [
                self.guid(n, "guid"),
                kind.map_or("", |(k, _)| k),
                id,
                name.unwrap_or(id),
                &self.label(n),
            ];
            line(&mut out, &fields);
        }
        Ok(out)
    }

    /// Parameter groups, then parameters, in the order of the palette.
    pub fn parameter_table(&self) -> Result<String, Error> {
        let mut out = String::new();
        line(&mut out, &PARAMETERS);
        let mut parameters = Vec::new();
        let root = self.root_group()?;
        let mut stack = vec![root];
        let mut seen = HashSet::new();
        while let Some(g) = stack.pop() {
            if !seen.insert(g) {
                continue;
            }
            if g != root {
                let mut fields = [""; 11];
                let label = self.label(g);
                fields[0] = self.guid(g, "guid");
                fields[1] = "PARAMETER_GROUP";
                fields[2] = self.id(g);
                fields[3] = self.text(g, "name").unwrap_or_default();
                fields[10] = &label;
                line(&mut out, &fields);
            }
            let children = self.items(g, "_childGuids");
            for c in children.iter().rev() {
                let mut groups = self.groups().into_iter();
                stack.extend(groups.find(|x| self.guid(*x, "guid") == self.uuid(*c)));
            }
            for c in children {
                let p = self.parameter_by_guid(self.uuid(c));
                parameters.extend(p.map(|p| (g, p)));
            }
        }
        for (g, p) in parameters {
            let number = |name: &str| self.number(p, name).map(java_f32);
            let (min, default, max) = (
                number("minValue")?,
                number("defaultValue")?,
                number("maxValue")?,
            );
            let fields = [
                self.guid(p, "guid"),
                "PARAMETER",
                self.id(p),
                self.text(p, "name").unwrap_or_default(),
                self.id(g),
                &min,
                &default,
                &max,
                if self.flag(p, "isRepeat") {
                    "true"
                } else {
                    "false"
                },
                self.text(p, "description").unwrap_or_default(),
                "",
            ];
            line(&mut out, &fields);
        }
        Ok(out)
    }

    /// Take ids, names and ranges from a table. Things are found by their
    /// GUID; parameters and groups without one are new. Things without a row
    /// stay as they are. Nothing changes when any row is wrong.
    pub fn import_table(&mut self, text: &str) -> Result<Imported, Error> {
        let rows = rows(text)?;
        if rows.len() < 2 {
            return fail("the table has no rows");
        }
        let mut errors: Vec<String> = Vec::new();
        let mut good: Vec<Row> = Vec::new();
        let mut nodes: HashMap<String, Node> = HashMap::new();
        let mut all = self.things();
        all.extend(self.parameters());
        all.extend(self.groups());
        for n in &all {
            nodes.insert(self.guid(*n, "guid").to_owned(), *n);
        }
        for (i, mut fields) in rows.into_iter().enumerate().skip(1) {
            let line = i + 1;
            let mut wrong = |what: String| errors.push(format!("row {line}: {what}"));
            let kind = fields.get(1).cloned().unwrap_or_default();
            let about = kind.starts_with("PARAMETER");
            let width = if about {
                PARAMETERS.len()
            } else {
                OBJECTS.len()
            };
            if fields.len() + 1 < width || fields.len() > width {
                wrong(format!("{} columns, not {width}", fields.len()));
                continue;
            }
            fields.resize(width, String::new());
            let tag = match kind.as_str() {
                "PARAMETER" => "CParameterSource",
                "PARAMETER_GROUP" => "CParameterGroup",
                other => match KINDS.iter().find(|(k, _)| *k == other) {
                    Some((_, tag)) => tag,
                    None => {
                        wrong(format!("the type {kind:?} is not known"));
                        continue;
                    }
                },
            };
            let node = nodes.get(&fields[0].trim().to_lowercase()).copied();
            if node.is_none() && !(about && fields[0].trim().is_empty()) {
                wrong(format!("nothing has the GUID {:?}", fields[0]));
                continue;
            }
            if node.is_some_and(|n| self.tag(n) != tag) {
                wrong(format!("this GUID belongs to something that is no {kind}"));
                continue;
            }
            if !is_valid_id(&fields[2]) {
                wrong(format!("{:?} cannot be an id", fields[2]));
            }
            if fields[3].trim().is_empty() {
                wrong("the name is empty".into());
            }
            if kind == "PARAMETER" {
                for v in &fields[5..8] {
                    if !v.trim().parse::<f32>().is_ok_and(f32::is_finite) {
                        wrong(format!("{v:?} is no number"));
                    }
                }
            }
            good.push(Row { line, node, fields });
        }

        // Two things can exchange their ids: only the end counts.
        let mut owners: HashMap<String, usize> = HashMap::new();
        let named: HashSet<Node> = good.iter().filter_map(|r| r.node).collect();
        for n in all.iter().filter(|n| !named.contains(n)) {
            owners.insert(self.id(*n).to_owned(), 0);
        }
        for r in &good {
            match owners.insert(r.fields[2].clone(), r.line) {
                Some(0) => errors.push(format!("row {}: the id {} is in use", r.line, r.fields[2])),
                Some(other) => errors.push(format!(
                    "row {}: the id {} is in row {other}, too",
                    r.line, r.fields[2]
                )),
                None => {}
            }
        }
        if !errors.is_empty() {
            let more = errors.len().saturating_sub(10);
            errors.truncate(10);
            if more > 0 {
                errors.push(format!("and {more} more"));
            }
            return fail(errors.join("; "));
        }
        self.apply_rows(&good)
    }

    fn apply_rows(&mut self, rows: &[Row]) -> Result<Imported, Error> {
        let mut out = Imported::default();
        // Through names that nobody has, because ids can change places.
        let renamed: Vec<(&Row, Node)> = rows
            .iter()
            .filter_map(|r| Some((r, r.node?)))
            .filter(|(r, n)| self.id(*n) != r.fields[2])
            .collect();
        for last in [false, true] {
            for (r, n) in &renamed {
                let n = *n;
                let id = match last {
                    true => r.fields[2].clone(),
                    false => format!("row{}@", r.line),
                };
                let old = self.need(n, "id")?;
                let class = self.o[old].tag.clone();
                if class.starts_with("CParameter") {
                    self.rename_id(n, &class, &id)?;
                } else {
                    let mut new = Object::new(&class);
                    new.set_attr("idstr", id);
                    let new = self.o.add(new);
                    self.o.set_field(n, "id", new);
                }
            }
        }
        // Groups first, because parameters name them.
        for r in rows.iter().filter(|r| r.fields[1] != "PARAMETER") {
            let name = r.fields[3].as_str();
            let n = match r.node {
                Some(n) => {
                    let field = match self.has(n, "localName") {
                        true => "localName",
                        false => "name",
                    };
                    if self.text(n, field) != Some(name) {
                        self.set_text(n, field, "s", name);
                    }
                    out.changed += 1;
                    n
                }
                None => {
                    let id = self.create_group(name, Some(&r.fields[2]))?;
                    let n = self.group(&id)?;
                    out.created.push(id);
                    n
                }
            };
            if let Some(label) = r.fields.last().filter(|l| **l != self.label(n)) {
                self.set_label(n, label);
            }
        }
        for r in rows.iter().filter(|r| r.fields[1] == "PARAMETER") {
            let f = &r.fields;
            let number = |i: usize| f[i].trim().parse().ok();
            let root = self.root_group()?;
            let place = match f[4].trim() {
                "" => Place::End,
                g if g == self.id(root) => Place::End,
                g => Place::In(g.to_owned()),
            };
            let change = Change {
                name: Some(f[3].clone()),
                min: number(5),
                default: number(6),
                max: number(7),
                repeat: Some(f[8].trim().eq_ignore_ascii_case("true")),
                description: Some(f[9].clone()),
                ..Change::default()
            };
            let done = match r.node {
                Some(n) => {
                    out.changed += 1;
                    let now = self.group_of(n);
                    let wanted = match &place {
                        Place::In(g) => self.group(g).map(Some),
                        _ => Ok(Some(root)),
                    };
                    wanted.and_then(|wanted| {
                        if now != wanted {
                            self.take_out(n);
                            self.put(n, &place)?;
                        }
                        self.change_parameter(&f[2], &change).map(|_| ())
                    })
                }
                None => {
                    let change = Change {
                        id: Some(f[2].clone()),
                        ..change
                    };
                    let made = self.create_parameter(&change, &place);
                    made.map(|id| out.created.push(id))
                }
            };
            done.map_err(|e| Error(format!("row {}: {e}", r.line)))?;
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_with_anything_in_them_come_back() {
        let odd = ["a,b", "say \"hi\"", "two\nlines", "C:\\x", ""];
        let mut text = String::new();
        line(&mut text, &["1", "2", "3", "4", "5"]);
        line(&mut text, &odd);
        assert_eq!(rows(&text).unwrap()[1], odd);
        assert_eq!(
            rows("\u{feff}a,b\r\n\r\nc,\"d\"\r\n").unwrap(),
            [["a", "b"], ["c", "d"]]
        );
        assert!(rows("a,\"b").is_err());
    }
}
