//! Compares with the meshes stored in a sample project of the vendor. Needs
//! `re-cache/work/ren_t01`, made with `l2d extract`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use l2d_mesh::{Settings, generate, triangles};
use l2d_xml::{Document, Element, Graph};

/// The files of the project by the ends of their names.
fn file(end: &str) -> Option<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re-cache/work/ren_t01");
    let mut files = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path());
    files.find(|p| p.to_string_lossy().ends_with(end))
}

fn document() -> Option<Document> {
    let Some(main) = file("_main.xml") else {
        eprintln!("no sample, skipped");
        return None;
    };
    Some(Document::parse(&std::fs::read_to_string(main).ok()?).unwrap())
}

fn numbers<'a, T: FromStr>(g: &Graph<'a>, e: &'a Element, name: &str) -> Vec<T> {
    let text = g.field(e, name).map_or("", |f| f.text.as_str());
    text.split_ascii_whitespace()
        .filter_map(|w| w.parse().ok())
        .collect()
}

/// Every mesh with its id, its extension for editing, and the others.
fn meshes(doc: &Document) -> Vec<(String, &Element)> {
    let g = doc.graph();
    let mut all = Vec::new();
    doc.root.walk(&mut |e| {
        if &*e.tag == "CArtMeshSource" && !e.children.is_empty() {
            let id = g.field(e, "id").and_then(|i| i.attr("idstr"));
            all.push((id.unwrap_or_default().to_owned(), e));
        }
    });
    all
}

fn extension<'a>(g: &Graph<'a>, mesh: &'a Element, tag: &str) -> Option<&'a Element> {
    let list = g.field(mesh, "_extensions")?;
    let mut all = list.children.iter().filter_map(|c| g.resolve(c));
    all.find(|e| &*e.tag == tag)
}

struct Stored {
    points: Vec<[f32; 2]>,
    /// Without those a triangulation added.
    edges: Vec<[usize; 2]>,
    all_edges: usize,
    indices: Vec<usize>,
}

fn stored<'a>(g: &Graph<'a>, mesh: &'a Element) -> Option<Stored> {
    let edit = g.field(
        extension(g, mesh, "CEditableMeshExtension")?,
        "editableMesh",
    )?;
    let points: Vec<f32> = numbers(g, edit, "point");
    let edges: Vec<usize> = numbers(g, edit, "edge");
    let kinds: Vec<i32> = numbers(g, edit, "edgePriority");
    let set = edges.chunks(2).zip(&kinds).filter(|(_, k)| **k != 10);
    Some(Stored {
        points: points.as_chunks::<2>().0.to_vec(),
        edges: set.map(|(e, _)| [e[0], e[1]]).collect(),
        all_edges: kinds.len(),
        indices: numbers(g, mesh, "indices"),
    })
}

fn set(triangles: impl Iterator<Item = [usize; 3]>) -> BTreeSet<[usize; 3]> {
    let sorted = |mut t: [usize; 3]| {
        t.sort_unstable();
        t
    };
    triangles.map(sorted).collect()
}

#[test]
fn stored_meshes_get_their_triangles_again() {
    let Some(doc) = document() else { return };
    let g = doc.graph();
    let (mut count, mut in_order) = (0, 0);
    for (id, mesh) in meshes(&doc) {
        let s = stored(&g, mesh).unwrap();
        let theirs = s.indices.as_chunks::<3>().0;
        let ours = triangles(&s.points, &s.edges);
        assert_eq!(
            set(ours.iter().copied()),
            set(theirs.iter().copied()),
            "{id}"
        );
        count += 1;
        in_order += usize::from(ours == theirs);
    }
    println!("{in_order} of {count} in the same order");
    assert!(count >= 195 && in_order >= 144, "{in_order} of {count}");
}

/// This mesh was generated and never touched.
#[test]
fn a_generated_mesh_comes_out_again() {
    let Some(doc) = document() else { return };
    let g = doc.graph();
    let all = meshes(&doc);
    let (_, mesh) = all.iter().find(|(id, _)| id == "ArtMesh129").unwrap();
    let s = stored(&g, mesh).unwrap();
    let setting = extension(&g, mesh, "CMeshGeneratorExtension").unwrap();
    let setting = g.field(setting, "meshGenerateSetting").unwrap();
    let n = |name: &str| numbers::<i32>(&g, setting, name)[0];
    let settings = Settings {
        outer: n("polygonOuterDensity"),
        inner: n("polygonInnerDensity"),
        margin: n("polygonMargin"),
        inner_margin: n("polygonInnerMargin"),
        min_margin: n("polygonMinMargin"),
        min_points: n("polygonMinBoundsPt"),
        threshold: n("thresholdAlpha"),
    };

    // Its picture, through the model image.
    let inputs = extension(&g, mesh, "CTextureInputExtension").unwrap();
    let inputs = g.field(inputs, "_textureInputs").unwrap();
    let mut inputs = inputs.children.iter().filter_map(|c| g.resolve(c));
    let input = inputs
        .find(|i| &*i.tag == "CTextureInput_ModelImage")
        .unwrap();
    let guid = g.field(input, "_modelImageGuid").unwrap().attr("uuid");
    let mut image = None;
    doc.root.walk(&mut |e| {
        if &*e.tag == "CModelImage" && g.field(e, "guid").and_then(|x| x.attr("uuid")) == guid {
            image = Some(e);
        }
    });
    let image = image.unwrap();
    let place = g.field(image, "_materialLocalToCanvasTransform").unwrap();
    let shift = ["m02", "m12"].map(|k| place.attr(k).unwrap().parse::<f64>().unwrap());
    let picture = g.field(image, "_filteredImage").unwrap();
    let path = g
        .field(picture, "imageFileBuf")
        .unwrap()
        .attr("path")
        .unwrap();
    let png = std::fs::File::open(file(&format!("_{path}")).unwrap()).unwrap();
    let mut png = png::Decoder::new(std::io::BufReader::new(png))
        .read_info()
        .unwrap();
    let mut data = vec![0; png.output_buffer_size()];
    let info = png.next_frame(&mut data).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    let alpha: Vec<u8> = data.as_chunks::<4>().0.iter().map(|p| p[3]).collect();

    let made = generate(&alpha, info.width as usize, info.height as usize, &settings).unwrap();
    let points: Vec<[f32; 2]> = made
        .points
        .iter()
        .map(|p| [0, 1].map(|k| (p[k] + shift[k]) as f32))
        .collect();
    assert_eq!(points.len(), s.points.len());
    let mut most = 0.0f32;
    for (a, b) in points.iter().zip(&s.points) {
        most = most.max((a[0] - b[0]).abs()).max((a[1] - b[1]).abs());
    }
    println!("largest difference {most} of {} points", points.len());
    assert!(most < 2e-3, "{most}");
    let edges = |e: &[[usize; 2]]| {
        e.iter()
            .map(|e| [e[0].min(e[1]), e[0].max(e[1])])
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(edges(&made.edges), edges(&s.edges));
    let ours = triangles(&points, &made.edges);
    assert_eq!(
        set(ours.into_iter()),
        set(s.indices.as_chunks::<3>().0.iter().copied())
    );
    assert!(s.all_edges >= made.edges.len());
}
