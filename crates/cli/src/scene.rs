//! A model with everything that belongs to it, and how to frame it.

use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use l2d_edit::compile::{compile, ready};
use l2d_eval::{Frame, Model};
use l2d_moc3::Moc3;
use l2d_play::{PoseGroups, Settings};
use l2d_project::settings::{self, Files};
use l2d_project::{Project, export};
use l2d_render::{Image, Texture, View};

use crate::Outcome;

pub struct Scene {
    pub dir: PathBuf,
    /// The project it was made from.
    source: Option<PathBuf>,
    pub settings: Settings,
    pub model: Model,
    /// The objects of a project in the order of the compiled model.
    pub objects: Option<l2d_project::Model>,
    /// Files and textures of a project, which exist nowhere else.
    made: HashMap<String, Vec<u8>>,
    pictures: Vec<Image>,
}

fn read(path: &Path) -> Outcome<Vec<u8>> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()).into())
}

impl Scene {
    /// Open a `.model3.json` or a modeling project.
    pub fn open(model: &Path) -> Outcome<Scene> {
        if model.extension().is_some_and(|e| e == "cmo3") {
            Self::from_project(model)
        } else {
            Self::from_settings(model)
        }
    }

    fn from_project(file: &Path) -> Outcome<Scene> {
        let (project, model, _) = ready(Project::read(&read(file)?)?, false)?;
        // The newest version has everything.
        let version = l2d_moc3::LATEST_VERSION;
        let choices = export::Settings {
            version,
            images: true,
            ..export::Settings::of(&model)
        };
        let (result, _) = compile(&project, &model, &choices)?;
        let mut made = HashMap::new();
        let mut files = Files::default();
        if let Some(v) = settings::physics(&model) {
            made.insert("physics".to_owned(), settings::text(&v).into_bytes());
            files.physics = Some("physics".to_owned());
        }
        let text = settings::text(&settings::model3(&model, &files));
        let pictures = result.textures.iter().map(|atlas| {
            let p = project.atlas(atlas)?;
            Ok(Image::from_straight(p.width, p.height, p.pixels))
        });
        Ok(Scene {
            dir: file.parent().unwrap_or(Path::new(".")).to_owned(),
            source: Some(file.to_owned()),
            settings: Settings::read(text.as_bytes())?,
            pictures: pictures.collect::<Outcome<_>>()?,
            model: Model::new(result.moc),
            objects: Some(result.model),
            made,
        })
    }

    fn from_settings(model3: &Path) -> Outcome<Scene> {
        let settings = Settings::read(&read(model3)?)?;
        let dir = model3.parent().unwrap_or(Path::new(".")).to_owned();
        let model = Model::new(Moc3::read(&read(&dir.join(&settings.moc))?)?);
        Ok(Scene {
            dir,
            source: None,
            settings,
            model,
            objects: None,
            made: HashMap::new(),
            pictures: Vec::new(),
        })
    }

    /// The bytes of the project, if this is one.
    pub fn project(&self) -> Option<Outcome<Vec<u8>>> {
        self.source.as_deref().map(read)
    }

    /// Read a file named in the settings.
    pub fn file(&self, name: &str) -> Outcome<Vec<u8>> {
        match self.made.get(name) {
            Some(data) => Ok(data.clone()),
            None => read(&self.dir.join(name)),
        }
    }

    pub fn pose_groups(&self) -> Outcome<Option<PoseGroups>> {
        let Some(name) = &self.settings.pose else {
            return Ok(None);
        };
        Ok(Some(PoseGroups::read(&self.file(name)?)?))
    }

    pub fn textures(&self) -> Outcome<Vec<Texture>> {
        if !self.pictures.is_empty() {
            return Ok(self.pictures.iter().cloned().map(Texture::layer).collect());
        }
        let read = |name: &String| {
            let path = self.dir.join(name);
            let file = File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(Texture::new(Image::read_png(BufReader::new(file))?))
        };
        self.settings.textures.iter().map(read).collect()
    }
}

pub fn number(name: &str, text: &str) -> Outcome<f32> {
    match text.trim().parse::<f32>() {
        Ok(v) if v.is_finite() => Ok(v),
        _ => Err(format!("{name}: {text:?} is not a number").into()),
    }
}

/// How many moments a sheet shows.
pub fn moments(name: &str, text: &str) -> Outcome<f32> {
    let count = number(name, text)?;
    if count.fract() != 0.0 || !(1.0..=200.0).contains(&count) {
        return Err(format!("{name}: {text} is not a whole number from 1 to 200").into());
    }
    Ok(count)
}

pub fn numbers(name: &str, text: &str) -> Outcome<Vec<f32>> {
    text.split(',').map(|v| number(name, v)).collect()
}

/// Index and value for `ID=VALUE`.
pub fn assignment(name: &str, text: &str, ids: &[String]) -> Outcome<(usize, f32)> {
    let (id, value) = text
        .split_once('=')
        .ok_or(format!("{name} needs ID=VALUE, not {text:?}"))?;
    let i = ids
        .iter()
        .position(|x| x == id)
        .ok_or(format!("{name}: the model has no {id:?}"))?;
    Ok((i, number(name, value)?))
}

/// Walks over options; most of them take a value.
pub struct Options<'a>(std::slice::Iter<'a, &'a str>);

impl<'a> Options<'a> {
    pub fn new(options: &'a [&'a str]) -> Self {
        Options(options.iter())
    }

    pub fn name(&mut self) -> Option<&'a str> {
        self.0.next().copied()
    }

    pub fn value(&mut self, name: &str) -> Outcome<&'a str> {
        match self.0.next() {
            Some(v) => Ok(v),
            None => Err(format!("{name} needs a value").into()),
        }
    }
}

enum Area {
    Canvas,
    Figure,
    Fixed([f32; 4]),
}

/// Options for the size and the background of pictures.
pub struct Framing {
    pub width: Option<usize>,
    area: Area,
    /// `Some(None)` asks for a transparent picture.
    pub background: Option<Option<[u8; 3]>>,
}

impl Default for Framing {
    fn default() -> Self {
        Framing {
            width: None,
            area: Area::Canvas,
            background: None,
        }
    }
}

fn color(text: &str) -> Outcome<Option<[u8; 3]>> {
    if text == "none" {
        return Ok(None);
    }
    let hex = text.trim_start_matches('#');
    let v = u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6);
    let [_, r, g, b] = v
        .ok_or(format!("--background: {text:?} is not RRGGBB or none"))?
        .to_be_bytes();
    Ok(Some([r, g, b]))
}

impl Framing {
    /// Take an option if it is one about framing.
    pub fn option(&mut self, name: &str, options: &mut Options) -> Outcome<bool> {
        match name {
            "--width" => {
                let v = options.value(name)?;
                let v = v.parse().ok().filter(|&w| w > 0);
                self.width = Some(v.ok_or("--width needs a number of pixels")?);
            }
            "--area" => {
                self.area = match options.value(name)? {
                    "canvas" => Area::Canvas,
                    "figure" => Area::Figure,
                    v => Area::Fixed(
                        <[f32; 4]>::try_from(numbers(name, v)?)
                            .ok()
                            .filter(|a| a[2] > 0.0 && a[3] > 0.0)
                            .ok_or("--area needs canvas, figure or X,Y,W,H")?,
                    ),
                }
            }
            "--background" => self.background = Some(color(options.value(name)?)?),
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// An area given in numbers; there is no figure in a scene of tracks.
    pub fn fixed(&self) -> Outcome<Option<[f32; 4]>> {
        match self.area {
            Area::Canvas => Ok(None),
            Area::Fixed(area) => Ok(Some(area)),
            Area::Figure => Err("--area of a scene is canvas or X,Y,W,H".into()),
        }
    }

    pub fn view(&self, moc: &Moc3, frames: &[Frame], width: usize) -> View {
        let width = self.width.unwrap_or(width);
        match self.area {
            Area::Canvas => View::canvas(moc, width),
            Area::Figure => View::figure(moc, frames, width),
            Area::Fixed(area) => View {
                area,
                scale: width as f32 / area[2],
                ..View::canvas(moc, width)
            },
        }
    }
}
