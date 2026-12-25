//! `l2d edit` and `l2d new`: projects changed or made with a list of operations.

use std::io::Read;
use std::path::Path;

use l2d_edit::Editor;
use l2d_edit::animation::{self, Animator, Target};
use l2d_edit::ops::{self, Operation};
use l2d_edit::runtime::{self, Folder};
use serde_json::{Map, Value, json};

use crate::Outcome;
use crate::scene::numbers;

/// Both kinds of projects.
enum Work {
    Model(Box<Editor>),
    Animation(Box<Animator>),
}

fn is_animation(path: &Path) -> Outcome<bool> {
    match path.extension().and_then(|e| e.to_str()) {
        Some("cmo3") => Ok(false),
        Some("can3") => Ok(true),
        _ => Err(format!("{}: projects end with .cmo3 or .can3", path.display()).into()),
    }
}

impl Work {
    fn open(project: &Path) -> Outcome<Self> {
        let data = std::fs::read(project).map_err(|e| format!("{}: {e}", project.display()))?;
        Ok(match is_animation(project)? {
            false => Work::Model(Box::new(Editor::open(&data)?)),
            true => Work::Animation(Box::new(Animator::open(&data, Some(project))?)),
        })
    }

    /// Run a script and write the result. Nothing is written when an operation
    /// fails.
    fn finish(mut self, out: &Path, script: &Value, replace: bool) -> Outcome<Value> {
        let name = out.display();
        if is_animation(out)? != matches!(self, Work::Animation(_)) {
            return Err(format!("{name}: the project is of the other kind").into());
        }
        if out.exists() && !replace {
            return Err(
                format!("{name} exists; allow replacing it, or choose another file").into(),
            );
        }
        let (answers, data) = match &mut self {
            Work::Model(e) => (ops::run(e, script)?, e.write()),
            Work::Animation(a) => {
                let answers = animation::ops::run(a, script)?;
                (answers, a.write(Some(out))?)
            }
        };
        // First a new file, so that a full disk does not cost the old one.
        let temporary = out.with_extension("part");
        std::fs::write(&temporary, data)?;
        std::fs::rename(&temporary, out)?;
        Ok(json!({ "project": out, "answers": answers }))
    }
}

/// Change a project and write it to another file, or to the same one when
/// that is asked for.
pub fn apply(project: &Path, out: &Path, script: &Value, replace: bool) -> Outcome<Value> {
    if project.to_string_lossy().ends_with(".model3.json") {
        return apply_to_folder(project, out, script, replace);
    }
    Work::open(project)?.finish(out, script, replace)
}

/// Change a runtime model. Its files name each other, so the result stays in
/// the same folder.
fn apply_to_folder(model: &Path, out: &Path, script: &Value, replace: bool) -> Outcome<Value> {
    let (from, to) = (std::path::absolute(model)?, std::path::absolute(out)?);
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    if from.parent() != to.parent() || !name.ends_with(".model3.json") {
        return Err("a runtime model stays in its folder; OUT is a .model3.json there".into());
    }
    if to.exists() && !replace {
        let name = out.display();
        return Err(format!("{name} exists; allow replacing it, or choose another name").into());
    }
    let mut folder = Folder::open(&from)?;
    let answers = runtime::run(&mut folder, script)?;
    let files = folder.write(Some(&name))?;
    Ok(json!({ "model": out, "files": files, "answers": answers }))
}

/// What a new project is like.
#[derive(Default)]
pub struct Fresh {
    pub name: Option<String>,
    pub size: Option<[usize; 2]>,
    pub target: Option<Target>,
}

impl Fresh {
    fn option(&mut self, name: &str, value: &str) -> Outcome<bool> {
        match name {
            "--name" => self.name = Some(value.to_owned()),
            "--size" => {
                let v = <[f32; 2]>::try_from(numbers(name, value)?).ok();
                let v = v.filter(|v| v.iter().all(|v| (1.0..=100_000.0).contains(v)));
                let v = v.ok_or("--size needs W,H")?;
                self.size = Some(v.map(|v| v as usize));
            }
            "--target" => {
                let found = Target::NAMES.iter().find(|(n, _)| *n == value);
                let names = Target::NAMES.map(|(n, _)| n).join(", ");
                let found = found.ok_or_else(|| format!("--target is one of {names}"))?;
                self.target = Some(found.1);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

pub fn create(out: &Path, fresh: &Fresh, script: &Value, replace: bool) -> Outcome<Value> {
    let work = match is_animation(out)? {
        true if fresh.name.is_some() || fresh.size.is_some() => {
            return Err("a new animation has neither name nor size; its scenes have".into());
        }
        true => Work::Animation(Box::new(Animator::new(
            fresh.target.unwrap_or(Target::Unity),
        )?)),
        false if fresh.target.is_some() => return Err("a new model has no target".into()),
        false => {
            let stem = out.file_stem().unwrap_or_default().to_string_lossy();
            let name = fresh.name.as_deref().unwrap_or(&stem);
            let [w, h] = fresh.size.unwrap_or([1000, 1000]);
            Work::Model(Box::new(Editor::new(name, w, h)?))
        }
    };
    work.finish(out, script, replace)
}

/// Operations from files, arguments and standard input.
fn script(options: &[&str], fresh: &mut Option<Fresh>) -> Outcome<(Value, bool)> {
    let mut script = Vec::new();
    let mut replace = false;
    let mut add = |text: &str| -> Outcome<()> {
        match serde_json::from_str(text)? {
            Value::Array(list) => script.extend(list),
            one => script.push(one),
        }
        Ok(())
    };
    let mut rest = options.iter();
    while let Some(&option) = rest.next() {
        match option {
            "--replace" => replace = true,
            "--do" => add(rest.next().ok_or("--do needs an operation")?)?,
            "--table" => {
                let file = rest.next().ok_or("--table needs a file")?;
                let csv = std::fs::read_to_string(file)?;
                add(&json!({ "do": "import_table", "csv": csv }).to_string())?;
            }
            "-" => {
                let mut text = String::new();
                std::io::stdin().read_to_string(&mut text)?;
                add(&text)?;
            }
            file if !file.starts_with("--") => {
                add(&std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?)?
            }
            other => {
                let known = match fresh {
                    Some(f) => {
                        let value = rest.next().ok_or(format!("{other} needs a value"))?;
                        f.option(other, value)?
                    }
                    None => false,
                };
                if !known {
                    return Err(format!("unknown option {other}").into());
                }
            }
        }
    }
    Ok((Value::Array(script), replace))
}

pub fn run(project: &Path, out: &Path, options: &[&str]) -> Outcome<Value> {
    let (script, replace) = script(options, &mut None)?;
    if script.as_array().is_some_and(Vec::is_empty) {
        return Err("nothing to do; `l2d operations` lists what there is".into());
    }
    apply(project, out, &script, replace)
}

pub fn new(out: &Path, options: &[&str]) -> Outcome<Value> {
    let mut fresh = Some(Fresh::default());
    let (script, replace) = script(options, &mut fresh)?;
    create(out, &fresh.unwrap_or_default(), &script, replace)
}

/// The pendulums of a project, in the form `create_pendulum` takes.
pub fn physics(project: &Path) -> Outcome<Value> {
    let editor = Editor::open(&std::fs::read(project)?)?;
    Ok(ops::pendulums(&editor)?)
}

/// The motion sync settings of a project, in the form `set_motion_sync` takes.
pub fn motion_sync(project: &Path) -> Outcome<Value> {
    let editor = Editor::open(&std::fs::read(project)?)?;
    Ok(ops::motion_sync_list(&editor)?)
}

/// Write a table of objects or parameters.
pub fn table(project: &Path, what: &str, out: &Path) -> Outcome<Value> {
    let editor = Editor::open(&std::fs::read(project)?)?;
    let text = match what {
        "objects" => editor.object_table()?,
        "parameters" => editor.parameter_table()?,
        _ => return Err(format!("{what}: objects or parameters").into()),
    };
    std::fs::write(out, &text)?;
    Ok(json!({ "table": out, "rows": text.lines().count() - 1 }))
}

/// What a script can contain.
pub fn operations(kind: &str) -> Outcome<Value> {
    match kind {
        "model" => Ok(describe(ops::OPERATIONS)),
        "animation" => Ok(describe(animation::ops::OPERATIONS)),
        "runtime" => Ok(describe(runtime::OPERATIONS)),
        other => Err(format!("{other}: model, animation or runtime").into()),
    }
}

fn describe<E>(all: &[Operation<E>]) -> Value {
    let one = |o: &Operation<E>| {
        let arguments = o.arguments.iter().map(|(name, kind, about)| {
            let text = match about.is_empty() {
                true => (*kind).to_owned(),
                false => format!("{kind}: {about}"),
            };
            ((*name).to_owned(), text.into())
        });
        json!({
            "do": o.name,
            "about": o.about,
            "arguments": arguments.collect::<Map<String, Value>>(),
        })
    };
    all.iter().map(one).collect()
}
