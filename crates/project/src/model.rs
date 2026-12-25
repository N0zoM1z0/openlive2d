//! What a modeling project says about its model.

use l2d_play::{Follower, MotionSync, SHAPES, Weight};
use std::collections::HashMap;

use l2d_xml::{Document, Element};

use crate::Error;
use crate::affine::Affine;
use crate::curves::{Curve, CurveKind};
use crate::read::{Guid, Reader, missing};

/// The parent of deformers and meshes that no deformer moves.
pub const ROOT_DEFORMER: &str = "71fae776-e218-4aee-873e-78e8ac0cb48a";

#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub guid: Guid,
    pub id: String,
    pub name: String,
    pub description: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub decimals: i32,
    pub repeat: bool,
    /// Drives blend shapes instead of key grids.
    pub blend: bool,
    /// Shown together with the next parameter as a plane.
    pub combined: bool,
    pub group: Option<Guid>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub parameter: Guid,
    pub keys: Vec<f32>,
}

/// Forms spanned by parameter keys, the first binding running fastest.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Grid {
    pub bindings: Vec<Binding>,
    pub forms: Vec<Guid>,
}

/// A form that is added while a blend parameter leaves zero.
#[derive(Debug, Clone, PartialEq)]
pub struct BlendKey {
    pub parameter: Guid,
    pub key: f32,
    pub form: Guid,
}

/// While `limiter` is at `value`, blend shapes of `parameter` count `weight`.
#[derive(Debug, Clone, PartialEq)]
pub struct Limit {
    pub parameter: Guid,
    pub limiter: Guid,
    pub value: f32,
    pub weight: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Part,
    /// Vertices or lattice points, x and y in turns.
    Points(Vec<f32>),
    Rotation {
        angle: f32,
        x: f32,
        y: f32,
        scale: f32,
        reflect_x: bool,
        reflect_y: bool,
    },
    Glue(f32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub guid: Guid,
    pub order: i32,
    pub opacity: f32,
    pub multiply: [f32; 3],
    pub screen: [f32; 3],
    pub shape: Shape,
}

/// What parts, deformers, meshes and glues have in common.
#[derive(Debug, Clone, PartialEq)]
pub struct Object<K> {
    pub guid: Guid,
    pub id: String,
    pub name: String,
    pub visible: bool,
    pub parent: Option<Guid>,
    pub deformer: Option<Guid>,
    pub grid: Grid,
    pub blends: Vec<BlendKey>,
    pub limits: Vec<Limit>,
    pub forms: Vec<Form>,
    /// Parameters whose keys are connected by curves.
    pub curves: Vec<Curve>,
    pub own: K,
}

impl<K> Object<K> {
    pub fn form(&self, guid: &Guid) -> Option<&Form> {
        self.forms.iter().find(|f| f.guid == *guid)
    }

    pub fn on_root(&self) -> bool {
        self.deformer.as_deref() == Some(ROOT_DEFORMER)
    }
}

/// How something is put on the picture below.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Compose {
    /// Names as the project stores them.
    pub color: String,
    pub alpha: String,
    pub masks: Vec<Guid>,
    pub invert: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub group: bool,
    /// Draw order of a part that is no group.
    pub default_order: i32,
    pub sketch: bool,
    pub children: Vec<Guid>,
    pub offscreen: bool,
    pub compose: Compose,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Deformer {
    Warp { rows: i32, cols: i32, quad: bool },
    Rotation { base_angle: f32 },
}

/// Place of a mesh on a texture atlas.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub atlas: Guid,
    /// From atlas pixels to the canvas.
    pub to_canvas: Affine,
    /// Another transform on the canvas behind it.
    pub extra: Affine,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    /// Vertices where the picture was cut out.
    pub positions: Vec<f32>,
    /// Texture coordinates of the texture in use, not always the atlas.
    pub uvs: Vec<f32>,
    pub indices: Vec<i32>,
    /// Lasting numbers of the vertices, for glues.
    pub vertex_ids: Vec<i64>,
    pub culling: bool,
    pub compose: Compose,
    pub placement: Option<Placement>,
    /// The same for the picture of its layer, one of [`Model::images`].
    pub image: Option<Placement>,
    pub user_data: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub points: usize,
    pub closed: bool,
    pub masks: Vec<Guid>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Glue {
    pub meshes: [Guid; 2],
    /// Pairs of vertices, one of each mesh.
    pub vertex_ids: Vec<i64>,
    pub weights: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Atlas {
    pub guid: Guid,
    pub name: String,
    pub width: i32,
    pub height: i32,
    /// The archive entry with the finished picture.
    pub picture: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub guid: Guid,
    pub id: String,
    pub name: String,
    pub parent: Option<Guid>,
    pub children: Vec<Guid>,
}

/// What a pendulum input or output is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    X,
    Y,
    Angle,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhysicsInput {
    pub parameter: Option<Guid>,
    pub kind: Motion,
    pub weight: f32,
    pub reflect: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhysicsOutput {
    pub parameter: Option<Guid>,
    pub vertex: i32,
    pub kind: Motion,
    pub scale: f32,
    pub weight: f32,
    pub reflect: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhysicsVertex {
    pub position: [f32; 2],
    pub mobility: f32,
    pub delay: f32,
    pub acceleration: f32,
    pub radius: f32,
}

/// One pendulum.
#[derive(Debug, Clone, PartialEq)]
pub struct Pendulum {
    pub name: String,
    pub inputs: Vec<PhysicsInput>,
    pub outputs: Vec<PhysicsOutput>,
    pub vertices: Vec<PhysicsVertex>,
    /// Minimum, default and maximum that inputs are normalized to.
    pub position_range: [f32; 3],
    pub angle_range: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Physics {
    pub pendulums: Vec<Pendulum>,
    pub fps: Option<i32>,
}

/// The choices of the last export, stored in the project.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportChoices {
    /// moc3 version.
    pub version: u8,
    pub pixels_per_unit: f32,
    /// Position of the origin as a fraction of the canvas.
    pub origin: [f32; 2],
    pub hidden_parts: bool,
    pub hidden_meshes: bool,
    pub sketches: bool,
    /// The reference divides the size of the textures by this.
    pub texture_scale: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub name: String,
    pub width: i32,
    pub height: i32,
    pub parameters: Vec<Parameter>,
    pub groups: Vec<Group>,
    pub root_group: Guid,
    pub parts: Vec<Object<Part>>,
    pub root_part: Guid,
    pub deformers: Vec<Object<Deformer>>,
    pub meshes: Vec<Object<Mesh>>,
    pub glues: Vec<Object<Glue>>,
    /// Line art, which players do not know.
    pub lines: Vec<Object<Line>>,
    pub aliases: Vec<Guid>,
    pub atlases: Vec<Atlas>,
    /// Pictures of layers, which meshes use while they are on no atlas.
    pub images: Vec<Atlas>,
    pub physics: Physics,
    /// Parameters that blinking and lip sync move.
    pub eye_blink: Vec<Guid>,
    pub lip_sync: Vec<Guid>,
    pub motion_sync: Vec<MotionSync>,
    pub export: Option<ExportChoices>,
}

impl Model {
    pub fn read(doc: &Document) -> Result<Self, Error> {
        let source = doc
            .main()
            .filter(|e| &*e.tag == "CModelSource")
            .ok_or(Error::NotAModel)?;
        let r = Reader { graph: doc.graph() };
        let canvas = r.need(source, "canvas")?;
        let set = |name: &'static str| {
            r.object(source, name)
                .map(|s| r.list(s, "_sources").collect::<Vec<_>>())
                .unwrap_or_default()
        };
        let guid = |e, name| r.guid(e, name).ok_or_else(|| missing(e, name));

        let textures = r.need(source, "textureManager")?;
        let mut images = Vec::new();
        let mut image_places = HashMap::new();
        for group in r.list(textures, "_modelImageGroups") {
            for e in r.list(group, "_modelImages") {
                let Some(picture) = r.object(e, "_filteredImage") else {
                    continue;
                };
                let guid = guid(e, "guid")?;
                if let Some(t) = r.object(e, "_materialLocalToCanvasTransform") {
                    image_places.insert(guid.clone(), affine(&r, t)?);
                }
                images.push(Atlas {
                    guid,
                    name: r.string(e, "name"),
                    width: r.number(picture, "width")?,
                    height: r.number(picture, "height")?,
                    picture: r
                        .object(picture, "imageFileBuf")
                        .and_then(|f| f.attr("path"))
                        .map(str::to_owned),
                });
            }
        }

        let mut meshes = Vec::new();
        let mut lines = Vec::new();
        for e in set("drawableSourceSet") {
            if &*e.tag == "CArtMeshSource" {
                meshes.push(r.with_forms(e, mesh(&r, e, &image_places)?)?);
            } else {
                let form = r.list(e, "keyforms").next();
                let own = Line {
                    points: form.map_or(0, |f| r.list(f, "positions").count()),
                    closed: r.flag(e, "isClosed"),
                    masks: r.guids(e, "clipGuidList"),
                };
                lines.push(r.with_forms(e, own)?);
            }
        }
        let mut glues = Vec::new();
        for e in set("affecterSourceSet") {
            if &*e.tag == "CGlueSource" {
                let own = Glue {
                    meshes: [
                        guid(e, "targetArtMeshA_guid")?,
                        guid(e, "targetArtMeshB_guid")?,
                    ],
                    vertex_ids: r.numbers(e, "bindVertexUids")?,
                    weights: r.numbers(e, "weights")?,
                };
                glues.push(r.with_forms(e, own)?);
            }
        }
        Ok(Model {
            name: r.string(source, "name"),
            width: r.number(canvas, "pixelWidth")?,
            height: r.number(canvas, "pixelHeight")?,
            parameters: set("parameterSourceSet")
                .into_iter()
                .map(|e| parameter(&r, e))
                .collect::<Result<_, _>>()?,
            groups: r
                .list(r.need(source, "parameterGroupSet")?, "_groups")
                .map(|e| {
                    Ok(Group {
                        guid: guid(e, "guid")?,
                        id: r.id(e, "id").unwrap_or_default(),
                        name: r.string(e, "name"),
                        parent: r.guid(e, "parentGroupGuid"),
                        children: r.guids(e, "_childGuids"),
                    })
                })
                .collect::<Result<_, Error>>()?,
            root_group: guid(r.need(source, "rootParameterGroup")?, "guid")?,
            parts: set("partSourceSet")
                .into_iter()
                .map(|e| {
                    let own = Part {
                        group: r.flag(e, "enableDrawOrderGroup"),
                        default_order: r.number(e, "defaultOrder_forEditor")?,
                        sketch: r.flag(e, "isSketch"),
                        children: r.guids(e, "_childGuids"),
                        offscreen: r.flag(e, "useOffscreen"),
                        compose: compose(&r, e),
                    };
                    r.with_forms(e, own)
                })
                .collect::<Result<_, _>>()?,
            root_part: guid(r.need(source, "rootPart")?, "guid")?,
            deformers: set("deformerSourceSet")
                .into_iter()
                .map(|e| {
                    let own = match &*e.tag {
                        "CWarpDeformerSource" => Deformer::Warp {
                            rows: r.number(e, "row")?,
                            cols: r.number(e, "col")?,
                            quad: r.flag(e, "isQuadTransform"),
                        },
                        "CRotationDeformerSource" => Deformer::Rotation {
                            base_angle: r.value(e, "baseAngle")?.unwrap_or(0.0),
                        },
                        _ => return Err(Error::Class(e.tag.to_string())),
                    };
                    r.with_forms(e, own)
                })
                .collect::<Result<_, _>>()?,
            meshes,
            glues,
            lines,
            aliases: set("aliasSourceSet")
                .into_iter()
                .filter_map(|e| r.guid(e, "guid"))
                .collect(),
            atlases: r
                .list(textures, "_textureAtlases")
                .map(|e| {
                    Ok(Atlas {
                        guid: guid(e, "guid")?,
                        name: r.string(e, "name"),
                        width: r.number(e, "width")?,
                        height: r.number(e, "height")?,
                        picture: r
                            .object(e, "cachedAtlasImage")
                            .and_then(|i| r.object(i, "imageFileBuf"))
                            .and_then(|f| f.attr("path"))
                            .map(str::to_owned),
                    })
                })
                .collect::<Result<_, Error>>()?,
            images,
            physics: match r.object(source, "physicsSettingsSourceSet") {
                Some(e) => physics(&r, e)?,
                None => Physics::default(),
            },
            eye_blink: effect(&r, source, "EYE_BLINK"),
            lip_sync: effect(&r, source, "LIPSYNC"),
            motion_sync: r
                .object(source, "motionSyncSettingsSet")
                .into_iter()
                .flat_map(|e| r.list(e, "_settingSourceSetMotionSync"))
                .map(|e| motion_sync(&r, e))
                .collect::<Result<_, Error>>()?,
            export: match r
                .object(source, "modelOptions")
                .and_then(|o| r.object(o, "MODEL_EXPORT_SETTING_KEY"))
            {
                Some(e) => Some(choices(&r, e)?),
                None => None,
            },
        })
    }

    /// Parameters in the order of their groups.
    pub fn parameter_order(&self) -> Vec<usize> {
        fn walk(model: &Model, group: &Guid, depth: usize, out: &mut Vec<Guid>) {
            let Some(group) = model.groups.iter().find(|g| g.guid == *group) else {
                return;
            };
            for child in &group.children {
                if depth < model.groups.len() && model.groups.iter().any(|g| g.guid == *child) {
                    walk(model, child, depth + 1, out);
                } else {
                    out.push(child.clone());
                }
            }
        }
        let mut order = Vec::new();
        walk(self, &self.root_group, 0, &mut order);
        sorted_by(&order, self.parameters.iter().map(|p| &p.guid))
    }

    /// Parameter groups without the root, each before its members.
    pub fn group_order(&self) -> Vec<usize> {
        fn walk(model: &Model, group: &Guid, out: &mut Vec<usize>) {
            let Some(group) = model.groups.iter().find(|g| g.guid == *group) else {
                return;
            };
            for child in &group.children {
                if let Some(i) = model.groups.iter().position(|g| g.guid == *child)
                    && !out.contains(&i)
                {
                    out.push(i);
                    walk(model, child, out);
                }
            }
        }
        let mut order = Vec::new();
        walk(self, &self.root_group, &mut order);
        order
    }

    /// Parts from the root down, one level after the other. The root comes
    /// first.
    pub fn part_order(&self) -> Vec<usize> {
        let at: HashMap<&Guid, usize> = index(self.parts.iter().map(|p| &p.guid));
        let mut order = vec![self.root_part.clone()];
        let mut next = 0;
        while let Some(guid) = order.get(next) {
            next += 1;
            let Some(&part) = at.get(guid) else { continue };
            let children = &self.parts[part].own.children;
            let below: Vec<Guid> = children
                .iter()
                .filter(|c| at.contains_key(c) && !order.contains(c))
                .cloned()
                .collect();
            order.extend(below);
        }
        sorted_by(&order, self.parts.iter().map(|p| &p.guid))
    }
}

pub(crate) fn index<'a>(guids: impl Iterator<Item = &'a Guid>) -> HashMap<&'a Guid, usize> {
    guids.enumerate().map(|(i, g)| (g, i)).collect()
}

/// Numbers of `items`, sorted by their place in `order`; strangers first.
fn sorted_by<'a>(order: &[Guid], items: impl Iterator<Item = &'a Guid>) -> Vec<usize> {
    let rank = index(order.iter());
    let mut out: Vec<(Option<usize>, usize)> = items
        .enumerate()
        .map(|(i, g)| (rank.get(g).copied(), i))
        .collect();
    out.sort();
    out.into_iter().map(|(_, i)| i).collect()
}

impl<'a> Reader<'a> {
    fn with_forms<K>(&self, e: &'a Element, own: K) -> Result<Object<K>, Error> {
        let grid = match self.object(e, "keyformGridSource") {
            Some(g) => self.grid(g)?,
            None => Grid::default(),
        };
        let blend_set = self.object(e, "keyformMorphTargetSet");
        let limits = blend_set
            .and_then(|s| self.object(s, "blendWeightConstraintSet"))
            .map(|s| self.limits(s))
            .transpose()?;
        let blends = blend_set
            .map(|s| self.blend_keys(s))
            .transpose()?
            .unwrap_or_default();
        // Without the extension nothing is curved, whatever the bindings say.
        let extensions = self.list(e, "_extensions");
        let mut curves = Vec::new();
        for x in extensions.filter(|x| &*x.tag == "CExtendedInterpolationExtension") {
            let own = self.object(e, "keyformGridSource");
            let bindings = own
                .into_iter()
                .flat_map(|g| self.list(g, "keyformBindings"));
            for b in bindings {
                let parameter = self.guid(b, "parameterGuid");
                curves.extend(self.curve(b, parameter, "extendedInterpolationType")?);
            }
            let set = self.object(x, "_extendedKeyformMorphTargetSet");
            let settings = set.and_then(|s| self.object(s, "extendedInterpolationSettings"));
            for entry in settings.iter().flat_map(|s| &s.children) {
                let parameter = self.guid(entry, "key");
                if let Some(setting) = self.object(entry, "value") {
                    curves.extend(self.curve(setting, parameter, "type")?);
                }
            }
        }
        Ok(Object {
            guid: self.guid(e, "guid").ok_or_else(|| missing(e, "guid"))?,
            id: self.id(e, "id").ok_or_else(|| missing(e, "id"))?,
            name: self.string(e, "localName"),
            visible: self.flag(e, "isVisible"),
            parent: self.guid(e, "parentGuid"),
            deformer: self.guid(e, "targetDeformerGuid"),
            grid,
            blends,
            limits: limits.unwrap_or_default(),
            forms: self.forms(e, "keyforms")?,
            curves,
            own,
        })
    }

    /// The curve a binding or a setting asks for, if any.
    fn curve(
        &self,
        e: &'a Element,
        parameter: Option<Guid>,
        kind: &str,
    ) -> Result<Option<Curve>, Error> {
        let kind = match self.constant(e, kind) {
            Some("ELLIPSE") => CurveKind::Ellipse,
            Some("SNS_CURVE") => CurveKind::Smooth,
            _ => return Ok(None),
        };
        Ok(parameter.map(|parameter| Curve {
            parameter,
            kind,
            count: self
                .value(e, "insertPointCount")
                .ok()
                .flatten()
                .unwrap_or(1),
            scale: self
                .value(e, "extendedInterpolationScale")
                .ok()
                .flatten()
                .unwrap_or(1.0),
        }))
    }

    fn grid(&self, e: &'a Element) -> Result<Grid, Error> {
        Ok(Grid {
            bindings: self
                .list(e, "keyformBindings")
                .map(|b| {
                    Ok(Binding {
                        parameter: self
                            .guid(b, "parameterGuid")
                            .ok_or_else(|| missing(b, "parameterGuid"))?,
                        keys: self
                            .list(b, "keys")
                            .map(|k| {
                                k.text.trim().parse().map_err(|_| Error::Value {
                                    class: b.tag.to_string(),
                                    field: "keys",
                                    value: k.text.clone(),
                                })
                            })
                            .collect::<Result<_, _>>()?,
                    })
                })
                .collect::<Result<_, Error>>()?,
            forms: self
                .list(e, "keyformsOnGrid")
                .map(|k| {
                    self.guid(k, "keyformGuid")
                        .ok_or_else(|| missing(k, "keyformGuid"))
                })
                .collect::<Result<_, _>>()?,
        })
    }

    fn blend_keys(&self, e: &'a Element) -> Result<Vec<BlendKey>, Error> {
        let mut out = Vec::new();
        for t in self.list(e, "_morphTargets") {
            if let (Some(parameter), Some(form), Some(key)) = (
                self.guid(t, "parameterGuid"),
                self.guid(t, "keyformGuid"),
                self.value(t, "keyValue")?,
            ) {
                out.push(BlendKey {
                    parameter,
                    key,
                    form,
                });
            }
        }
        Ok(out)
    }

    fn limits(&self, e: &'a Element) -> Result<Vec<Limit>, Error> {
        let mut out = Vec::new();
        for l in self.list(e, "_constraints") {
            if let (Some(parameter), Some(limiter)) = (
                self.guid(l, "morphTargetParameterGuid"),
                self.guid(l, "constraintParameterGuid"),
            ) {
                out.push(Limit {
                    parameter,
                    limiter,
                    value: self.number(l, "constraintParameterValue")?,
                    weight: self.number(l, "blendWeight")?,
                });
            }
        }
        Ok(out)
    }

    fn forms(&self, e: &'a Element, name: &'static str) -> Result<Vec<Form>, Error> {
        self.list(e, name).map(|f| self.form(f)).collect()
    }

    pub(crate) fn form(&self, e: &'a Element) -> Result<Form, Error> {
        let color = |name: &'static str, missing: f32| -> Result<[f32; 3], Error> {
            match self.object(e, name) {
                Some(c) => Ok([
                    self.number(c, "red")?,
                    self.number(c, "green")?,
                    self.number(c, "blue")?,
                ]),
                None => Ok([missing; 3]),
            }
        };
        let shape = match &*e.tag {
            "CArtMeshForm" | "CWarpDeformerForm" => Shape::Points(self.numbers(e, "positions")?),
            "CArtPathForm" => {
                let mut places = Vec::new();
                for p in self.list(e, "positions") {
                    let at = self.need(self.need(p, "curvePointPosition")?, "point")?;
                    places.push(self.number(at, "x")?);
                    places.push(self.number(at, "y")?);
                }
                Shape::Points(places)
            }
            "CRotationDeformerForm" => Shape::Rotation {
                angle: self.number(e, "angle")?,
                x: self.number(e, "originX")?,
                y: self.number(e, "originY")?,
                scale: self.number(e, "scale")?,
                reflect_x: self.flag(e, "isReflectX"),
                reflect_y: self.flag(e, "isReflectY"),
            },
            "CPartForm" => Shape::Part,
            "CGlueForm" => Shape::Glue(self.number(e, "intensity")?),
            other => return Err(Error::Class(other.to_owned())),
        };
        Ok(Form {
            guid: self.guid(e, "guid").ok_or_else(|| missing(e, "guid"))?,
            order: self.value(e, "drawOrder")?.unwrap_or(500),
            opacity: self.value(e, "opacity")?.unwrap_or(1.0),
            multiply: color("multiplyColor", 1.0)?,
            screen: color("screenColor", 0.0)?,
            shape,
        })
    }
}

fn parameter<'a>(r: &Reader<'a>, e: &'a Element) -> Result<Parameter, Error> {
    Ok(Parameter {
        guid: r.guid(e, "guid").ok_or_else(|| missing(e, "guid"))?,
        id: r.id(e, "id").ok_or_else(|| missing(e, "id"))?,
        name: r.string(e, "name"),
        description: r.string(e, "description"),
        min: r.number(e, "minValue")?,
        max: r.number(e, "maxValue")?,
        default: r.number(e, "defaultValue")?,
        decimals: r.number(e, "decimalPlaces")?,
        repeat: r.flag(e, "isRepeat"),
        blend: r.constant(e, "paramType").is_some_and(|t| t != "NORMAL"),
        combined: r.flag(e, "combined"),
        group: r.guid(e, "parentGroupGuid"),
    })
}

fn compose<'a>(r: &Reader<'a>, e: &'a Element) -> Compose {
    let name = |field, normal: &str| r.constant(e, field).unwrap_or(normal).to_owned();
    Compose {
        color: name("colorComposition", "NORMAL"),
        alpha: name("alphaComposition", "OVER"),
        masks: r.guids(e, "clipGuidList"),
        invert: r.flag(e, "invertClippingMask"),
    }
}

fn mesh<'a>(r: &Reader<'a>, e: &'a Element, images: &HashMap<Guid, Affine>) -> Result<Mesh, Error> {
    let mut vertex_ids = Vec::new();
    let (mut placement, mut image) = (None, None);
    for x in r.list(e, "_extensions") {
        match &*x.tag {
            "CEditableMeshExtension" => {
                let mesh = r.need(x, "editableMesh")?;
                if r.object(mesh, "pointUid").is_some() {
                    vertex_ids = r.numbers(mesh, "pointUid")?;
                }
            }
            "CTextureInputExtension" => {
                for input in r.list(x, "_textureInputs") {
                    let extra = match r.object(input, "optionalTransformOnCanvas") {
                        Some(t) => affine(r, t)?,
                        None => Affine::IDENTITY,
                    };
                    let place = |atlas, to_canvas| Placement {
                        atlas,
                        to_canvas,
                        extra,
                    };
                    match &*input.tag {
                        "CTextureInput_TextureAtlasRegion" => {
                            let t = r.need(input, "inputImageLocalToCanvasTransform")?;
                            let t = affine(r, t)?;
                            placement = r.guid(input, "textureAtlasGuid").map(|g| place(g, t));
                        }
                        "CTextureInput_ModelImage" => {
                            let guid = r.guid(input, "_modelImageGuid");
                            let found = guid.and_then(|g| images.get(&g).map(|t| (g, *t)));
                            image = found.map(|(g, t)| place(g, t));
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    Ok(Mesh {
        positions: r.numbers(e, "positions")?,
        uvs: r.numbers(e, "uvs")?,
        indices: r.numbers(e, "indices")?,
        vertex_ids,
        culling: r.flag(e, "culling"),
        compose: compose(r, e),
        placement,
        image,
        user_data: r.string(e, "userData"),
    })
}

/// The parameters of an effect; the project keeps them in a map.
fn effect<'a>(r: &Reader<'a>, source: &'a Element, name: &str) -> Vec<Guid> {
    let groups = r
        .object(source, "modelInfo")
        .and_then(|i| r.object(i, "_effectParameterGroups"));
    groups
        .into_iter()
        .flat_map(|g| r.list(g, "_parameterGroups"))
        .filter(|e| r.constant(e, "key") == Some(name))
        .flat_map(|e| r.guids(e, "value"))
        .collect()
}

fn physics<'a>(r: &Reader<'a>, e: &'a Element) -> Result<Physics, Error> {
    let kind = |e: &'a Element| match r.constant(e, "type") {
        Some("SRC_TO_X") => Ok(Motion::X),
        Some("SRC_TO_Y") => Ok(Motion::Y),
        Some("SRC_TO_G_ANGLE") => Ok(Motion::Angle),
        _ => Err(missing(e, "type")),
    };
    let input = |e| {
        Ok(PhysicsInput {
            parameter: r.guid(e, "source"),
            kind: kind(e)?,
            weight: r.number(e, "weight")?,
            reflect: r.flag(e, "isReverse"),
        })
    };
    let output = |e| {
        let kind = kind(e)?;
        let shift = r.need(e, "translationScale")?;
        Ok(PhysicsOutput {
            parameter: r.guid(e, "destination"),
            vertex: r.number(e, "vertexIndex")?,
            kind,
            scale: match kind {
                Motion::X => r.number(shift, "x")?,
                Motion::Y => r.number(shift, "y")?,
                Motion::Angle => r.number(e, "angleScale")?,
            },
            weight: r.number(e, "weight")?,
            reflect: r.flag(e, "isReverse"),
        })
    };
    let vertex = |e| {
        let position = r.need(e, "position")?;
        Ok(PhysicsVertex {
            position: [r.number(position, "x")?, r.number(position, "y")?],
            mobility: r.number(e, "mobility")?,
            delay: r.number(e, "delay")?,
            acceleration: r.number(e, "acceleration")?,
            radius: r.number(e, "radius")?,
        })
    };
    let pendulum = |e| {
        Ok(Pendulum {
            name: r.string(e, "name"),
            inputs: r
                .list(e, "inputs")
                .map(input)
                .collect::<Result<_, Error>>()?,
            outputs: r
                .list(e, "outputs")
                .map(output)
                .collect::<Result<_, Error>>()?,
            vertices: r
                .list(e, "vertices")
                .map(vertex)
                .collect::<Result<_, Error>>()?,
            position_range: [
                r.number(e, "normalizedPositionValueMin")?,
                r.number(e, "normalizedPositionDefaultValue")?,
                r.number(e, "normalizedPositionValueMax")?,
            ],
            angle_range: [
                r.number(e, "normalizedAngleValueMin")?,
                r.number(e, "normalizedAngleDefaultValue")?,
                r.number(e, "normalizedAngleValueMax")?,
            ],
        })
    };
    Ok(Physics {
        pendulums: r
            .list(e, "_sourceCubismPhysics")
            .map(pendulum)
            .collect::<Result<_, Error>>()?,
        fps: r.value(e, "settingFPS")?,
    })
}

fn motion_sync<'a>(r: &Reader<'a>, e: &'a Element) -> Result<MotionSync, Error> {
    let id = r.id(e, "id").unwrap_or_default();
    let mut out = MotionSync::new(&id, &r.string(e, "name"));
    if let Some(p) = r.object(e, "postProcessingSetting") {
        out.blend = r.value(p, "blendPercentage")?.unwrap_or(out.blend);
        out.smoothing = r.value(p, "smoothAmount")?.unwrap_or(out.smoothing);
        out.rate = r.value(p, "sampleRate")?.unwrap_or(out.rate);
    }
    if r.constant(e, "motionSyncVersion") != Some("MOTION_SYNC_1") {
        // Editor 5.0.00 blended twice as much.
        out.blend /= 2.0;
    }
    let mapping = r.need(e, "mapping")?;
    let items = r.object(mapping, "mappingMap");
    let target = |shape: &str, id: &str| {
        let details = r.object(r.object(items?, shape)?, "details")?;
        r.value(r.object(details, id)?, "target").ok().flatten()
    };
    for p in r.list(mapping, "cubismParameters") {
        let id = r.string(p, "parameterId");
        out.followers.push(Follower {
            // Without a target the setting does not pass its check.
            targets: SHAPES.map(|s| target(s, &id).unwrap_or(f32::NAN)),
            name: r.string(p, "name"),
            min: r.number(p, "min")?,
            max: r.number(p, "max")?,
            damper: r.number(p, "damper")?,
            smooth: r.number(p, "smooth")?,
            id,
        });
    }
    for a in r.list(mapping, "audioParameters") {
        let id = r.string(a, "audioId");
        let Some(at) = SHAPES.iter().position(|s| *s == id) else {
            continue;
        };
        out.weights[at] = Weight {
            name: r.string(a, "name"),
            // These can be null.
            min: r.value(a, "min").unwrap_or_default(),
            max: r.value(a, "max").unwrap_or_default(),
            scale: r.value(a, "scale")?.unwrap_or(1.0),
            enabled: r.flag(a, "enabled"),
        };
    }
    Ok(out)
}

fn affine<'a>(r: &Reader<'a>, e: &'a Element) -> Result<Affine, Error> {
    // Stored and read in single precision, used in double precision.
    let v = |name| r.number::<f32>(e, name).map(f64::from);
    Ok(Affine {
        m00: v("m00")?,
        m01: v("m01")?,
        m02: v("m02")?,
        m10: v("m10")?,
        m11: v("m11")?,
        m12: v("m12")?,
    })
}

fn choices<'a>(r: &Reader<'a>, e: &'a Element) -> Result<ExportChoices, Error> {
    let version = match r.constant(e, "version") {
        Some("VERSION_30" | "VERSION_32") => 1,
        Some("VERSION_33") => 2,
        Some("VERSION_40") => 3,
        Some("VERSION_42") => 4,
        Some("VERSION_50") => 5,
        _ => 6,
    };
    Ok(ExportChoices {
        version,
        pixels_per_unit: r.number(e, "pixelsPerUnit")?,
        origin: [r.number(e, "normalOriginX")?, r.number(e, "normalOriginY")?],
        hidden_parts: r.flag(e, "exportInvisiblePart"),
        hidden_meshes: r.flag(e, "exportInvisibleArtMesh"),
        sketches: r.flag(e, "exportSketchPart"),
        texture_scale: r.value(e, "exportTextureScale")?.unwrap_or(1),
    })
}
