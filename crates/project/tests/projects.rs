//! Reads the vendor's sample projects, asks for objects, writes them again.

use std::path::Path;

use l2d_project::Project;
use l2d_project::query::{Filter, Kind, find};

fn sample(name: &str) -> Option<Vec<u8>> {
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re-cache/samples");
    let data = std::fs::read(samples.join(name)).ok();
    if data.is_none() {
        eprintln!("no sample, skipped");
    }
    data
}

#[test]
fn a_project_is_written_with_the_same_contents() {
    let Some(data) = sample("simple/simple_t01.cmo3") else {
        return;
    };
    let project = Project::read(&data).unwrap();
    let again = Project::read(&project.write()).unwrap();
    assert!(again.archive == project.archive);
}

#[test]
fn objects_are_found_by_what_is_known() {
    let Some(data) = sample("proj/ren_en/ren_t01.cmo3") else {
        return;
    };
    let model = Project::read(&data).unwrap().model().unwrap();
    let count = |f: Filter| find(&model, &f).len();
    let all = Filter::default();
    let kinds = [198, 128, 22, 13, 51];
    let names = [
        Kind::Mesh,
        Kind::Warp,
        Kind::Rotation,
        Kind::Glue,
        Kind::Part,
    ];
    for (kind, n) in names.into_iter().zip(kinds) {
        let kind = Some(kind);
        assert_eq!(
            count(Filter {
                kind,
                ..all.clone()
            }),
            n
        );
    }
    assert_eq!(count(all.clone()), kinds.iter().sum::<usize>());

    // Everything is in this part, and both halves are the whole.
    let part = Some("PartAll".to_owned());
    assert_eq!(
        count(Filter {
            part,
            ..all.clone()
        }),
        411
    );
    let seen = |v| {
        count(Filter {
            visible: Some(v),
            ..all.clone()
        })
    };
    assert_eq!(seen(true) + seen(false), 412);

    // A key counts only where it is.
    let at = |key| {
        let parameter = Some(("ParamAngleX".to_owned(), key));
        find(
            &model,
            &Filter {
                parameter,
                ..all.clone()
            },
        )
    };
    assert!(at(Some(30.0)).len() <= at(None).len());
    assert!(at(Some(12.5)).is_empty());
    for e in at(Some(30.0)) {
        let mut keys = e.keys.iter().chain(&e.blend_keys);
        assert!(keys.any(|(p, k)| p == "ParamAngleX" && k.contains(&30.0)));
    }
}
