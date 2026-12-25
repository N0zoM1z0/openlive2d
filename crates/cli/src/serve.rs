//! `l2d serve`: the editor's interface for other programs, without an editor.
//! Programs such as face trackers register, read parameters and set values; a
//! picture can follow them. Protocol and differences:
//! `docs/reverse-engineering/21-external-api-and-viewer-files.md`, part A.

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use l2d_edit::random_id;
use l2d_moc3::Sec;
use l2d_project::animation::TrackKind;
use l2d_project::{Model, Project};
use l2d_render::Texture;
use serde_json::{Map, Value, json};

use crate::Outcome;
use crate::scene::{Framing, Options, Scene};
use crate::websocket::{self, Message, Writer};

const PORT: u16 = 22033;
const VERSIONS: [&str; 6] = ["0.9.0", "0.9.1", "0.9.2", "0.9.3", "1.0.0", "1.0.1"];
const V090: usize = 0;
const V091: usize = 1;
const V092: usize = 2;
const V093: usize = 3;
const V101: usize = 5;
/// Longest text of a program without permission.
const STRANGER: usize = 3 << 20;
const LONGEST_ICON: usize = 393_216;

/// Which versions of the interface know a method, and which one answers.
const METHODS: [(&str, usize, &[usize]); 22] = [
    ("RegisterPlugin", V090, &[V090]),
    ("GetIsApproval", V090, &[V090]),
    ("GetAPIVersion", V091, &[]),
    ("SetGlobalVersion", V091, &[V091]),
    ("GetCurrentEditMode", V090, &[V090]),
    ("GetCurrentModelUID", V090, &[V090, V091]),
    ("GetCurrentDocumentUID", V093, &[V093]),
    ("GetDocument", V093, &[V093]),
    ("GetDocuments", V090, &[V090, V091]),
    ("GetParameters", V090, &[V090, V091, V101]),
    ("GetParameterGroups", V090, &[V090, V091]),
    ("GetParameterValues", V090, &[V090, V091]),
    ("SetParameterValues", V090, &[V090, V091]),
    ("ClearParameterValues", V091, &[V091]),
    ("GetPhysicsInfo", V092, &[V092]),
    ("SetPhysicsInfo", V092, &[V092]),
    ("SendCubismLog", V093, &[V093]),
    ("NotifyChangeEditMode", V090, &[V090]),
    ("NotifyPhysicsFileExported", V090, &[V090]),
    ("NotifyMotionFileExported", V090, &[V090]),
    ("NotifyMocFileExported", V090, &[V090, V093]),
    ("NotifyMotionSyncFileExported", V090, &[V090]),
];

/// The version that counts for a text like `1.0`: the newest one known that is
/// not above it. Missing numbers mean the newest.
fn version(text: &str) -> Option<usize> {
    let numbers = |t: &str| -> Option<[u32; 3]> {
        let mut out = [99; 3];
        let words: Vec<&str> = t.split('.').collect();
        if words.len() > 3 {
            return None;
        }
        for (o, w) in out.iter_mut().zip(words) {
            *o = w.parse().ok()?;
        }
        Some(out)
    };
    let wanted = numbers(text)?;
    VERSIONS.iter().rposition(|v| numbers(v) <= Some(wanted))
}

// --- Programs that may ask -------------------------------------------------------------

/// Programs by their tokens, in a file that a person can change.
struct Programs {
    file: Option<PathBuf>,
    everyone: bool,
    known: Map<String, Value>,
}

impl Programs {
    /// Read the file again: permission can be given while the server runs.
    fn refresh(&mut self) {
        let Some(file) = &self.file else { return };
        let text = std::fs::read_to_string(file).unwrap_or_default();
        if let Ok(Value::Object(known)) = serde_json::from_str(&text) {
            self.known = known;
        }
    }

    fn save(&self) -> Outcome<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = format!("{:#}\n", Value::Object(self.known.clone()));
        Ok(std::fs::write(file, text)?)
    }

    fn allowed(&mut self, token: &str) -> bool {
        self.refresh();
        self.everyone || self.known.get(token).is_some_and(|p| p["allowed"] == true)
    }
}

fn default_file() -> Option<PathBuf> {
    let set = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = set("XDG_CONFIG_HOME")
        .or_else(|| set("APPDATA"))
        .or_else(|| set("HOME").map(|h| h.join(".config")))?;
    Some(base.join("l2d").join("programs.json"))
}

/// `l2d allow`: programs that registered, and who of them may ask.
pub fn allow(options: &[&str]) -> Outcome<Value> {
    let mut programs = Programs {
        file: default_file(),
        everyone: false,
        known: Map::new(),
    };
    let (mut wanted, mut allowed) = (None, true);
    let mut options = Options::new(options);
    while let Some(name) = options.name() {
        match name {
            "--programs" => programs.file = Some(options.value(name)?.into()),
            "--no-longer" => allowed = false,
            _ if name.starts_with("--") => return Err(format!("unknown option {name}").into()),
            _ => wanted = Some(name),
        }
    }
    programs.refresh();
    if let Some(wanted) = wanted {
        let mut found = 0;
        for (token, p) in programs.known.iter_mut() {
            if token == wanted || p["name"] == wanted {
                p["allowed"] = allowed.into();
                found += 1;
            }
        }
        if found == 0 {
            return Err(format!("no program {wanted:?} has registered").into());
        }
        programs.save()?;
    }
    Ok(json!({ "file": programs.file, "programs": programs.known }))
}

// --- Documents ---------------------------------------------------------------------------

/// A model that can be asked for: a project, or a track of an animation.
struct Open {
    uid: String,
    file: PathBuf,
    model: Model,
    /// Values set by programs.
    values: BTreeMap<String, f32>,
    groups: Vec<String>,
}

struct Document {
    uid: String,
    file: PathBuf,
    animation: bool,
    changed: Option<SystemTime>,
    models: Vec<Open>,
    /// Steps per second of the physics, when a program has set them.
    rate: Option<Option<i32>>,
}

fn open_model(file: &Path) -> Outcome<Open> {
    let data = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let model = Project::read(&data)?.model()?;
    Ok(Open {
        uid: random_id(),
        file: file.to_owned(),
        groups: model.groups.iter().map(|_| random_id()).collect(),
        model,
        values: BTreeMap::new(),
    })
}

fn changed(file: &Path) -> Option<SystemTime> {
    std::fs::metadata(file).ok()?.modified().ok()
}

impl Document {
    fn open(file: &Path) -> Outcome<Document> {
        // Windows has its own form of whole paths, which other programs dislike.
        let file = match cfg!(windows) {
            true => std::path::absolute(file)?,
            false => file.canonicalize()?,
        };
        let mut document = Document {
            uid: random_id(),
            animation: file.extension().is_some_and(|e| e == "can3"),
            changed: changed(&file),
            models: Vec::new(),
            rate: None,
            file,
        };
        document.load()?;
        Ok(document)
    }

    fn load(&mut self) -> Outcome<()> {
        if !self.animation {
            self.models = vec![open_model(&self.file)?];
            return Ok(());
        }
        let animation = Project::read(&std::fs::read(&self.file)?)?.animation()?;
        let Some(scene) = animation.scenes.first() else {
            return Ok(());
        };
        let start = f64::from(scene.workspace[0]);
        self.models.clear();
        for track in &scene.tracks {
            let TrackKind::Model(m) = &track.kind else {
                continue;
            };
            let file = crate::timeline::file_of(&animation, &self.file, track)?;
            let mut open = open_model(&file)?;
            // An animation shows its beginning.
            for p in &open.model.parameters {
                let curve = m.parameters.iter().find(|a| a.id == p.id);
                let value = curve.map_or(0.0, |a| m.parameter(a, start - f64::from(track.start)));
                open.values.insert(p.id.clone(), value as f32);
            }
            self.models.push(open);
        }
        Ok(())
    }

    /// Read the project again when somebody has changed it. Names of models
    /// and values stay.
    fn refresh(&mut self) {
        let now = changed(&self.file);
        if now == self.changed || now.is_none() {
            return;
        }
        let old = std::mem::take(&mut self.models);
        match self.load() {
            Ok(()) => {
                self.changed = now;
                for (new, old) in self.models.iter_mut().zip(old) {
                    new.uid = old.uid;
                    if new.groups.len() == old.groups.len() {
                        new.groups = old.groups;
                    }
                    if !self.animation {
                        new.values = old.values;
                    }
                }
            }
            // Half written; the next request tries again.
            Err(_) => self.models = old,
        }
    }

    fn entry(&self) -> Value {
        let path = self.file.to_string_lossy();
        let one = |m: &Open| match self.animation {
            true => json!({ "ModelUID": m.uid, "ModelFilePath": m.file.to_string_lossy() }),
            false => json!({ "ModelUID": m.uid }),
        };
        let views: Vec<Value> = self.models.iter().map(one).collect();
        json!({ "DocumentUID": self.uid, "DocumentFilePath": path, "Views": views })
    }
}

/// Numbers as short as their float is.
fn number(v: f32) -> Value {
    let short: f64 = v.to_string().parse().unwrap_or(f64::from(v));
    json!(short)
}

impl Open {
    /// Parameters as the palette lists them, group by group.
    fn parameters(&self) -> Vec<(usize, usize)> {
        let m = &self.model;
        let mut out = Vec::new();
        let place = |guid: &l2d_project::Guid| m.groups.iter().position(|g| g.guid == *guid);
        let mut stack: Vec<(usize, l2d_project::Guid)> = Vec::new();
        let Some(root) = place(&m.root_group) else {
            return (0..m.parameters.len()).map(|i| (i, 0)).collect();
        };
        let push = |stack: &mut Vec<_>, g: usize| {
            stack.extend(m.groups[g].children.iter().rev().map(|c| (g, c.clone())));
        };
        push(&mut stack, root);
        let mut seen = HashSet::new();
        while let Some((group, guid)) = stack.pop() {
            if let Some(i) = m.parameters.iter().position(|p| p.guid == guid) {
                out.push((i, group));
            } else if let Some(g) = place(&guid).filter(|g| seen.insert(*g)) {
                push(&mut stack, g);
            }
        }
        out
    }

    fn keys(&self, guid: &l2d_project::Guid) -> Vec<f32> {
        let m = &self.model;
        let mut keys = Vec::new();
        let mut take = |grid: &l2d_project::model::Grid,
                        blends: &[l2d_project::model::BlendKey]| {
            let own = grid.bindings.iter().filter(|b| b.parameter == *guid);
            keys.extend(own.flat_map(|b| b.keys.iter().copied()));
            let own = blends.iter().filter(|b| b.parameter == *guid);
            keys.extend(own.map(|b| b.key));
        };
        m.meshes.iter().for_each(|o| take(&o.grid, &o.blends));
        m.lines.iter().for_each(|o| take(&o.grid, &o.blends));
        m.deformers.iter().for_each(|o| take(&o.grid, &o.blends));
        m.parts.iter().for_each(|o| take(&o.grid, &o.blends));
        m.glues.iter().for_each(|o| take(&o.grid, &o.blends));
        keys.sort_by(f32::total_cmp);
        keys.dedup();
        keys
    }

    fn describe(&self, version: usize) -> Value {
        let one = |(i, group): (usize, usize)| {
            let p = &self.model.parameters[i];
            let mut v = json!({
                "Id": p.id, "Name": p.name, "GroupUID": self.groups[group],
                "Default": number(p.default), "Max": number(p.max), "Min": number(p.min),
                "Repeat": p.repeat, "Type": i32::from(p.blend),
            });
            if version >= V101 {
                let keys = self.keys(&p.guid).into_iter();
                v["Keyform"] = keys.map(|k| json!({ "Value": number(k) })).collect();
            }
            v
        };
        let all: Vec<Value> = self.parameters().into_iter().map(one).collect();
        json!({ "Parameters": all })
    }

    fn describe_groups(&self) -> Value {
        let m = &self.model;
        let mut order: Vec<usize> = (0..m.groups.len()).collect();
        // The root is the first one.
        order.sort_by_key(|i| m.groups[*i].guid != m.root_group);
        let one = |i: usize| {
            let name = match m.groups[i].guid == m.root_group {
                true => "Root Parameter Group",
                false => &m.groups[i].name,
            };
            json!({ "GroupUID": self.groups[i], "GroupName": name })
        };
        let all: Vec<Value> = order.into_iter().map(one).collect();
        json!({ "Groups": all })
    }

    fn values(&self, wanted: Option<&[String]>) -> Value {
        let all = self
            .parameters()
            .into_iter()
            .map(|(i, _)| &self.model.parameters[i]);
        let mut out = Vec::new();
        for p in all {
            if wanted.is_none_or(|w| w.is_empty() || w.contains(&p.id)) {
                let v = self.values.get(&p.id).copied().unwrap_or(p.default);
                out.push(json!({ "Id": p.id, "Value": number(v) }));
            }
        }
        json!({ "Parameters": out })
    }
}

// --- Connections ---------------------------------------------------------------------------

struct Session {
    writer: Writer,
    origin: Option<String>,
    token: Option<String>,
    version: Option<usize>,
    events: HashSet<&'static str>,
}

enum Event {
    Opened(u64, Writer, Option<String>),
    Text(u64, String),
    Ping(u64, Vec<u8>),
    Closed(u64),
}

struct Server {
    documents: Vec<Document>,
    programs: Programs,
    sessions: BTreeMap<u64, Session>,
    /// A model whose values have changed since its picture was made.
    dirty: bool,
}

/// What a handler says: several answers, or the kind of a mistake.
type Said = Result<Vec<Value>, &'static str>;

struct Request {
    version: Option<String>,
    id: Option<String>,
    method: Option<String>,
}

impl Request {
    fn message(&self, kind: &str, version: Option<&str>, data: Value) -> Value {
        let mut out = Map::new();
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.map_or(0, |d| d.as_millis() as u64);
        if let Some(v) = version {
            out.insert("Version".into(), v.into());
        }
        out.insert("Timestamp".into(), now.into());
        if let Some(id) = &self.id {
            out.insert("RequestId".into(), id.as_str().into());
        }
        out.insert("Type".into(), kind.into());
        if let Some(m) = &self.method {
            out.insert("Method".into(), m.as_str().into());
        }
        out.insert("Data".into(), data);
        Value::Object(out)
    }

    fn error(&self, version: Option<&str>, why: &str) -> Value {
        let version = version.or(self.version.as_deref());
        self.message("Error", version, json!({ "ErrorType": why }))
    }
}

/// A text that may be missing.
fn text<'a>(data: &'a Value, name: &str) -> Result<Option<&'a str>, &'static str> {
    match &data[name] {
        Value::Null => Ok(None),
        Value::String(s) => Ok(Some(s)),
        _ => Err("InvalidData"),
    }
}

fn needed<'a>(data: &'a Value, name: &str) -> Result<&'a str, &'static str> {
    text(data, name)?.ok_or("InvalidData")
}

impl Server {
    /// Handle one message; says whether the connection ends.
    fn receive(&mut self, from: u64, message: &str) -> (Vec<Value>, bool) {
        let Some(session) = self.sessions.get(&from) else {
            return (Vec::new(), false);
        };
        let registered = session.token.clone();
        let own_version = session.version;
        let allowed = registered
            .as_deref()
            .is_some_and(|t| self.programs.allowed(t));
        if !allowed && message.len() > STRANGER {
            return (Vec::new(), true);
        }
        let mut request = Request {
            version: None,
            id: None,
            method: None,
        };
        // Mistakes in the form of a message end a connection that is not
        // registered.
        let end = registered.is_none();
        let Ok(Value::Object(m)) = serde_json::from_str(message) else {
            return (vec![request.error(None, "InvalidJson")], end);
        };
        let field = |name: &str| m.get(name).unwrap_or(&Value::Null);
        let own = |name: &str| field(name).as_str().map(str::to_owned);
        (request.version, request.id, request.method) =
            (own("Version"), own("RequestId"), own("Method"));
        let fits = |name: &str, ok: fn(&Value) -> bool| field(name).is_null() || ok(field(name));
        let data = field("Data");
        let wrong = if data.is_null() || !fits("Version", Value::is_string) {
            Some("InvalidJson")
        } else if request.version.as_deref() == Some("") {
            Some("UnsupportedVersion")
        } else if !fits("Timestamp", Value::is_number)
            || !fits("RequestId", Value::is_string)
            || !fits("Type", Value::is_string)
        {
            Some("InvalidJson")
        } else if !matches!(
            field("Type").as_str(),
            Some("Request" | "Response" | "Error" | "Event")
        ) {
            Some("InvalidType")
        } else if !fits("Method", Value::is_string) {
            Some("InvalidJson")
        } else if request.method.as_deref().unwrap_or_default().is_empty() {
            Some("MethodNotFound")
        } else if !data.is_object() {
            Some("InvalidJson")
        } else {
            None
        };
        if let Some(why) = wrong {
            return (vec![request.error(None, why)], end);
        }
        let method = request.method.clone().unwrap_or_default();
        if end && method != "RegisterPlugin" {
            return (vec![request.error(None, "PluginNotRegistered")], false);
        }
        let version = match &request.version {
            Some(v) => version(v),
            None => Some(own_version.unwrap_or(VERSIONS.len() - 1)),
        };
        let Some(version) = version else {
            return (vec![request.error(None, "UnsupportedVersion")], end);
        };
        if !allowed && !matches!(&*method, "RegisterPlugin" | "GetIsApproval") {
            return (vec![request.error(None, "PluginNotRegistered")], false);
        }
        if allowed && field("Type") != "Request" {
            return (vec![request.error(None, "InvalidType")], false);
        }
        let known = METHODS.iter().find(|(n, _, _)| *n == method);
        let Some((name, since, answers)) = known else {
            return (vec![request.error(None, "MethodNotFound")], false);
        };
        if version < *since {
            return (vec![request.error(None, "UnsupportedVersion")], false);
        }
        let answers = answers.iter().rev().find(|v| **v <= version);
        let answer = answers.map_or(VERSIONS[version], |v| VERSIONS[*v]);
        let answer = match (*name, &request.version) {
            ("GetAPIVersion", v) => v.as_deref(),
            _ => Some(answer),
        };
        let said = self.answer(from, name, version, data);
        match said {
            Ok(all) => {
                let all = all.into_iter();
                let all = all
                    .map(|d| request.message("Response", answer, d))
                    .collect();
                (all, false)
            }
            Err(why) => {
                let fatal = *name == "RegisterPlugin";
                (vec![request.error(answer, why)], fatal && end)
            }
        }
    }

    fn model(&mut self, uid: Option<&str>) -> Option<(&mut Open, bool)> {
        let mut all = self.documents.iter_mut();
        all.find_map(|d| {
            let animation = d.animation;
            let m = d.models.iter_mut().find(|m| Some(m.uid.as_str()) == uid)?;
            Some((m, animation))
        })
    }

    /// Models that are named by their own name or that of their document.
    fn named(&self, data: &Value, version: usize) -> Result<Vec<&Open>, &'static str> {
        let (model, document) = (text(data, "ModelUID")?, text(data, "DocumentUID")?);
        let mut out = Vec::new();
        for d in &self.documents {
            if d.animation && version < V091 {
                continue;
            }
            let whole = document == Some(&d.uid);
            let fits = d.models.iter().filter(|m| whole || model == Some(&m.uid));
            out.extend(fits);
        }
        match out.is_empty() {
            true => Err("InvalidModel"),
            false => Ok(out),
        }
    }

    fn answer(&mut self, from: u64, method: &'static str, version: usize, data: &Value) -> Said {
        self.documents.iter_mut().for_each(Document::refresh);
        let current = self.documents.first();
        let one = |v: Value| Ok(vec![v]);
        match method {
            "RegisterPlugin" => self.register(from, data),
            "GetIsApproval" => {
                let token = self.sessions[&from].token.clone().unwrap_or_default();
                let allowed = self.programs.allowed(&token);
                one(json!({ "Result": allowed }))
            }
            "GetAPIVersion" => one(json!({ "Version": VERSIONS[VERSIONS.len() - 1] })),
            "SetGlobalVersion" => {
                let wanted = text(data, "Version")?;
                let wanted = match wanted {
                    None => None,
                    Some(v) => {
                        let place = VERSIONS.iter().position(|k| *k == v);
                        Some(place.ok_or("UnsupportedVersion")?)
                    }
                };
                if let Some(s) = self.sessions.get_mut(&from) {
                    s.version = wanted;
                }
                one(json!({}))
            }
            "GetCurrentEditMode" => one(json!({ "EditMode": match current {
                Some(d) if d.animation => "Animation",
                Some(_) => "Modeling",
                None => "",
            }})),
            "GetCurrentModelUID" => {
                let d = current.filter(|d| !d.animation || version >= V091);
                let m = d.and_then(|d| d.models.first()).ok_or("InvalidModel")?;
                one(json!({ "ModelUID": m.uid }))
            }
            "GetCurrentDocumentUID" => {
                let d = current.ok_or("InvalidDocument")?;
                one(json!({ "DocumentUID": d.uid }))
            }
            "GetDocuments" => {
                let list = |animation: bool| -> Vec<Value> {
                    let all = self.documents.iter().filter(|d| d.animation == animation);
                    all.map(|d| d.entry()).collect()
                };
                let mut out = json!({ "PhysicsDocuments": [], "ModelingDocuments": list(false) });
                if version >= V091 {
                    out["AnimationDocuments"] = list(true).into();
                }
                one(out)
            }
            "GetDocument" => {
                let uid = needed(data, "DocumentUID")?;
                let mut out = json!({});
                if let Some(d) = self.documents.iter().find(|d| d.uid == uid) {
                    let list = match d.animation {
                        true => "AnimationDocuments",
                        false => "ModelingDocuments",
                    };
                    let mut entry = d.entry();
                    entry.as_object_mut().map(|e| e.shift_remove("DocumentUID"));
                    out[list] = json!([entry]);
                }
                one(out)
            }
            "GetParameters" => {
                let models = self.named(data, version)?;
                Ok(models.iter().map(|m| m.describe(version)).collect())
            }
            "GetParameterGroups" => {
                let models = self.named(data, version)?;
                Ok(models.iter().map(|m| m.describe_groups()).collect())
            }
            "GetParameterValues" => {
                let uid = needed(data, "ModelUID")?;
                let ids = match &data["Ids"] {
                    Value::Null => None,
                    Value::Array(all) => {
                        let ids = all.iter().map(|v| v.as_str().map(str::to_owned));
                        Some(ids.collect::<Option<Vec<_>>>().ok_or("InvalidData")?)
                    }
                    _ => return Err("InvalidData"),
                };
                let (m, animation) = self.model(Some(uid)).ok_or("InvalidModel")?;
                if animation && version < V091 {
                    return Err("InvalidModel");
                }
                one(m.values(ids.as_deref()))
            }
            "SetParameterValues" => {
                let uid = needed(data, "ModelUID")?;
                let (m, _) = self.model(Some(uid)).ok_or("InvalidModel")?;
                let list = data["Parameters"].as_array().ok_or("InvalidData")?;
                let mut values = Vec::new();
                for p in list {
                    let id = p["Id"].as_str().ok_or("InvalidData")?;
                    let v = p["Value"].as_f64().ok_or("InvalidData")?;
                    values.push((id, v as f32));
                }
                for (id, v) in values {
                    let known = m.model.parameters.iter().find(|p| p.id == id);
                    if let Some(p) = known.filter(|_| v.is_finite()) {
                        let v = if p.repeat { v } else { v.max(p.min).min(p.max) };
                        m.values.insert(id.to_owned(), v);
                    }
                }
                self.dirty = true;
                one(json!({}))
            }
            "ClearParameterValues" => {
                let uid = needed(data, "ModelUID")?;
                if let Some((m, false)) = self.model(Some(uid)) {
                    m.values.clear();
                    self.dirty = true;
                }
                one(json!({}))
            }
            "GetPhysicsInfo" | "SetPhysicsInfo" => {
                let uid = needed(data, "ModelUID")?;
                let mut all = self.documents.iter_mut();
                let d = all.find(|d| !d.animation && d.models.iter().any(|m| m.uid == uid));
                let d = d.ok_or("InvalidModel")?;
                let physics = &d.models[0].model.physics;
                if physics.pendulums.is_empty() {
                    return Err("InvalidModel");
                }
                if method == "GetPhysicsInfo" {
                    let rate = d.rate.unwrap_or(physics.fps);
                    return one(rate.map_or(json!({}), |fps| json!({ "Fps": fps })));
                }
                d.rate = Some(match &data["Fps"] {
                    Value::Null => None,
                    v => {
                        let v = v.as_i64().filter(|v| (10..=120).contains(v));
                        Some(v.ok_or("InvalidData")? as i32)
                    }
                });
                one(json!({}))
            }
            "SendCubismLog" => {
                let message = needed(data, "Message")?;
                text(data, "Type")?;
                let display = &data["Display"];
                if message.chars().count() > 5000 || !(display.is_null() || display.is_boolean()) {
                    return Err("InvalidData");
                }
                if display != false {
                    let kind = if data["Type"] == "warning" {
                        "warning"
                    } else {
                        "info"
                    };
                    say(&json!({ "event": "log", "type": kind, "message": message }));
                }
                one(json!({}))
            }
            _ => {
                let on = data["Enabled"].as_bool().ok_or("InvalidData")?;
                if let Some(s) = self.sessions.get_mut(&from) {
                    match on {
                        true => s.events.insert(method),
                        false => s.events.remove(method),
                    };
                }
                one(json!({ "Accepted": true }))
            }
        }
    }

    fn register(&mut self, from: u64, data: &Value) -> Said {
        let name = needed(data, "Name")?.to_owned();
        let icon = text(data, "Icon")?;
        text(data, "Path")?;
        let token = text(data, "Token")?.map(str::to_owned);
        if icon.is_some_and(|i| i.len() > LONGEST_ICON) {
            return Err("InvalidData");
        }
        self.programs.refresh();
        let Some(session) = self.sessions.get_mut(&from) else {
            return Err("InvalidJson");
        };
        // A token is only good for the page or program that got it.
        let origin = session.origin.clone();
        let same = |p: &Value| p["allowed"] == true && p["origin"].as_str() == origin.as_deref();
        let known = token.filter(|t| self.programs.known.get(t).is_some_and(same));
        let token = known.unwrap_or_else(random_id);
        let allowed = self.programs.known.get(&token).is_some_and(same);
        session.token = Some(token.clone());
        session.version = None;
        session.events.clear();
        self.programs.known.insert(
            token.clone(),
            json!({ "name": name, "origin": origin, "allowed": allowed }),
        );
        if let Err(e) = self.programs.save() {
            say(&json!({ "event": "problem", "message": e.to_string() }));
        }
        let allowed = allowed || self.programs.everyone;
        say(&json!({ "event": "registered", "name": name, "token": token, "allowed": allowed }));
        Ok(vec![json!({ "Token": token })])
    }
}

/// One line on standard output for whoever watches.
fn say(v: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}").and_then(|()| out.flush());
}

/// A picture that follows the values of the first document.
struct Picture {
    file: PathBuf,
    framing: Framing,
    every: Duration,
    scene: Option<(Scene, Vec<Texture>, Option<SystemTime>)>,
}

impl Picture {
    fn draw(&mut self, d: &Document) -> Outcome<()> {
        let open = d.models.first().ok_or("there is no model")?;
        let now = changed(&open.file);
        if self.scene.as_ref().is_none_or(|(_, _, at)| *at != now) {
            let scene = Scene::open(&open.file)?;
            let textures = scene.textures()?;
            self.scene = Some((scene, textures, now));
        }
        let Some((scene, textures, _)) = &self.scene else {
            return Ok(());
        };
        let moc = scene.model.moc();
        let mut pose = scene.model.default_pose();
        for (id, v) in moc.ids(Sec::ParameterId).iter().zip(&mut pose.parameters) {
            *v = open.values.get(id).copied().unwrap_or(*v);
        }
        let frame = scene.model.evaluate(&pose);
        let view = self.framing.view(moc, std::slice::from_ref(&frame), 800);
        let mut image = l2d_render::render(moc, &frame, textures, &view)?;
        if let Some(Some(b)) = self.framing.background {
            image = image.on(b);
        }
        // Whoever looks at the file never sees half of it.
        let part = self.file.with_extension("part");
        image.write_png(BufWriter::new(File::create(&part)?))?;
        Ok(std::fs::rename(&part, &self.file)?)
    }
}

fn listen(listener: TcpListener, remote: bool, to: Sender<Event>) {
    for (n, stream) in (1..).zip(listener.incoming()) {
        let Ok(stream) = stream else { continue };
        let local = stream.peer_addr().is_ok_and(|a| a.ip().is_loopback());
        if !local && !remote {
            continue;
        }
        let to = to.clone();
        std::thread::spawn(move || {
            let Ok((mut reader, writer, origin)) = websocket::accept(stream) else {
                return;
            };
            let _ = to.send(Event::Opened(n, writer, origin));
            loop {
                let mut pong = |data| {
                    let _ = to.send(Event::Ping(n, data));
                };
                let event = match reader.next(&mut pong) {
                    Message::Text(text) => Event::Text(n, text),
                    Message::Closed => Event::Closed(n),
                };
                let last = matches!(event, Event::Closed(_));
                if to.send(event).is_err() || last {
                    break;
                }
            }
        });
    }
}

pub fn run(arguments: &[&str]) -> Outcome<Value> {
    let (mut port, mut remote) = (PORT, false);
    let mut files = Vec::new();
    let mut programs = Programs {
        file: default_file(),
        everyone: false,
        known: Map::new(),
    };
    let mut picture: Option<PathBuf> = None;
    let mut framing = Framing::default();
    let (mut fps, mut seconds) = (10.0, None);
    let mut options = Options::new(arguments);
    while let Some(name) = options.name() {
        match name {
            "--port" => {
                port = options
                    .value(name)?
                    .parse()
                    .map_err(|_| "--port needs a number")?
            }
            "--remote" => remote = true,
            "--programs" => programs.file = Some(options.value(name)?.into()),
            "--allow-all" => programs.everyone = true,
            "--picture" => picture = Some(options.value(name)?.into()),
            "--fps" => fps = crate::scene::number(name, options.value(name)?)?.clamp(0.1, 60.0),
            "--seconds" => seconds = Some(crate::scene::number(name, options.value(name)?)?),
            _ if framing.option(name, &mut options)? => {}
            _ if name.starts_with("--") => return Err(format!("unknown option {name}").into()),
            _ => files.push(Path::new(name)),
        }
    }
    let documents = files.iter().map(|f| Document::open(f));
    let documents = documents.collect::<Outcome<Vec<_>>>()?;
    let mut picture = picture.map(|file| Picture {
        file,
        framing,
        every: Duration::from_secs_f32(1.0 / fps),
        scene: None,
    });
    let address = if remote {
        Ipv4Addr::UNSPECIFIED
    } else {
        Ipv4Addr::LOCALHOST
    };
    let listener = TcpListener::bind((address, port)).map_err(|e| format!("port {port}: {e}"))?;
    let port = listener.local_addr()?.port();
    say(&json!({
        "event": "ready", "url": format!("ws://127.0.0.1:{port}"), "documents": files,
        "programs": programs.file,
    }));
    let (to, events) = mpsc::channel();
    std::thread::spawn(move || listen(listener, remote, to));

    let mut server = Server {
        documents,
        programs,
        sessions: BTreeMap::new(),
        dirty: picture.is_some(),
    };
    let start = Instant::now();
    let end = seconds.map(|s| start + Duration::from_secs_f32(s.max(0.0)));
    let mut drawn: Option<Instant> = None;
    let mut messages = 0u64;
    loop {
        let now = Instant::now();
        if end.is_some_and(|e| now >= e) {
            break;
        }
        let mut wait = Duration::from_secs(1);
        if let (Some(p), true) = (&mut picture, server.dirty) {
            let next = drawn.map_or(now, |d| d + p.every);
            if next <= now {
                server.dirty = false;
                drawn = Some(now);
                if let Some(d) = server.documents.first()
                    && let Err(e) = p.draw(d)
                {
                    say(&json!({ "event": "problem", "message": e.to_string() }));
                }
                continue;
            }
            wait = next - now;
        }
        if let Some(e) = end {
            wait = wait.min(e - now);
        }
        match events.recv_timeout(wait) {
            Ok(Event::Opened(n, writer, origin)) => {
                let session = Session {
                    writer,
                    origin,
                    token: None,
                    version: None,
                    events: HashSet::new(),
                };
                server.sessions.insert(n, session);
            }
            Ok(Event::Text(n, text)) => {
                messages += 1;
                let (answers, end) = server.receive(n, &text);
                let Some(s) = server.sessions.get_mut(&n) else {
                    continue;
                };
                let sent = answers
                    .iter()
                    .all(|a| s.writer.text(&a.to_string()).is_ok());
                if end || !sent {
                    s.writer.close(1000);
                    server.sessions.remove(&n);
                }
            }
            Ok(Event::Ping(n, data)) => {
                if let Some(s) = server.sessions.get_mut(&n) {
                    let _ = s.writer.pong(&data);
                }
            }
            Ok(Event::Closed(n)) => {
                if let Some(mut s) = server.sessions.remove(&n) {
                    s.writer.close(1000);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    server
        .sessions
        .values_mut()
        .for_each(|s| s.writer.close(1001));
    Ok(json!({ "messages": messages, "seconds": start.elapsed().as_secs_f32() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_act_as_the_newest_one_not_above_them() {
        let cases = [
            ("0.9.5", Some(V093)),
            ("0.9", Some(V093)),
            ("1", Some(V101)),
            ("1.0", Some(V101)),
            ("1.0.0", Some(4)),
            ("9.9.9", Some(V101)),
            ("0.8.9", None),
            ("1.0.0.0", None),
            ("x", None),
        ];
        for (text, want) in cases {
            assert_eq!(version(text), want, "{text}");
        }
    }

    /// A server with a project, and one connection to it.
    fn server() -> Option<Server> {
        let project = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../re-cache/samples/proj/hiyori_en/hiyori_free/hiyori_free_t08.cmo3");
        if !project.exists() {
            eprintln!("no sample, skipped");
            return None;
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let stream = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let session = Session {
            writer: Writer(stream),
            origin: None,
            token: None,
            version: None,
            events: HashSet::new(),
        };
        Some(Server {
            documents: vec![Document::open(&project).unwrap()],
            programs: Programs {
                file: None,
                everyone: false,
                known: Map::new(),
            },
            sessions: BTreeMap::from([(1, session)]),
            dirty: false,
        })
    }

    fn ask(server: &mut Server, method: &str, data: Value) -> Result<Value, String> {
        let message = json!({
            "Version": "1.0.1", "RequestId": "7", "Type": "Request", "Method": method, "Data": data,
        });
        let (answers, _) = server.receive(1, &message.to_string());
        let answer = answers.first().ok_or("silence")?;
        assert_eq!(answer["RequestId"], "7");
        match answer["Type"].as_str() {
            Some("Response") => Ok(answer["Data"].clone()),
            _ => Err(answer["Data"]["ErrorType"].as_str().unwrap().to_owned()),
        }
    }

    #[test]
    fn programs_ask_after_a_person_has_allowed_them() {
        let Some(mut s) = server() else { return };
        let not_yet = Err("PluginNotRegistered".to_owned());
        assert_eq!(ask(&mut s, "GetDocuments", json!({})), not_yet);
        let token = ask(&mut s, "RegisterPlugin", json!({ "Name": "tracker" })).unwrap();
        let token = token["Token"].as_str().unwrap().to_owned();
        assert_eq!(ask(&mut s, "GetDocuments", json!({})), not_yet);
        let approval =
            |s: &mut Server| ask(s, "GetIsApproval", json!({})).unwrap()["Result"].clone();
        assert_eq!(approval(&mut s), false);
        s.programs.known[&token]["allowed"] = true.into();
        assert_eq!(approval(&mut s), true);

        let uid = ask(&mut s, "GetCurrentModelUID", json!({})).unwrap()["ModelUID"].clone();
        let values =
            json!([{ "Id": "ParamAngleX", "Value": 12 }, { "Id": "ParamAngleY", "Value": -99 }]);
        let set = json!({ "ModelUID": uid, "Parameters": values });
        assert_eq!(ask(&mut s, "SetParameterValues", set), Ok(json!({})));
        let get = json!({ "ModelUID": uid, "Ids": ["ParamAngleX", "ParamAngleY", "Nope"] });
        assert_eq!(
            ask(&mut s, "GetParameterValues", get).unwrap()["Parameters"],
            json!([{ "Id": "ParamAngleX", "Value": 12.0 }, { "Id": "ParamAngleY", "Value": -30.0 }])
        );
        let wrong = ask(&mut s, "GetParameters", json!({ "ModelUID": "x" }));
        assert_eq!(wrong, Err("InvalidModel".to_owned()));
        assert_eq!(
            ask(&mut s, "Nonsense", json!({})),
            Err("MethodNotFound".to_owned())
        );
    }
}
