//! Reads the documents of the vendor's sample projects and writes them again.

use std::path::{Path, PathBuf};

use l2d_xml::{Document, Objects, java_f32, java_f64};

fn documents(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            documents(&p, out);
        } else if p.to_string_lossy().ends_with("main.xml") {
            out.push(p);
        }
    }
}

/// `re-cache/work` holds unpacked projects (`l2d extract`).
fn each(check: impl Fn(&Path, &str)) {
    let mut all = Vec::new();
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re-cache/work");
    documents(&cache, &mut all);
    if all.is_empty() {
        eprintln!("no samples, skipped");
    }
    for p in all {
        check(&p, &std::fs::read_to_string(&p).unwrap());
    }
}

#[test]
fn documents_follow_from_their_objects() {
    each(|p, text| {
        let doc = Document::parse(text).unwrap();
        let again = Objects::read(doc).unwrap().document().write();
        assert!(again == text, "{}", p.display());
    });
}

/// Java 17 sometimes prints a digit more than needed, and rounds a tie the
/// other way. Both read back to the same number, so that is only counted.
#[test]
fn numbers_are_printed_like_java() {
    each(|p, text| {
        let (mut all, mut other) = (0, 0);
        let doc = Document::parse(text).unwrap();
        doc.root.walk(&mut |e| {
            let single = match &*e.tag {
                "f" | "float-array" => true,
                "d" | "double-array" => false,
                _ => return,
            };
            for s in e.text.split_ascii_whitespace() {
                let ours = if single {
                    let v: f32 = s.parse().unwrap();
                    let ours = java_f32(v);
                    assert_eq!(ours.parse::<f32>().unwrap().to_bits(), v.to_bits());
                    ours
                } else {
                    let v: f64 = s.parse().unwrap();
                    let ours = java_f64(v);
                    assert_eq!(ours.parse::<f64>().unwrap().to_bits(), v.to_bits());
                    ours
                };
                all += 1;
                if ours != s {
                    other += 1;
                    assert!(ours.len() <= s.len(), "{ours} for {s}");
                }
            }
        });
        println!("{}: {other} of {all}", p.display());
        assert!(other * 25 <= all, "{}: {other} of {all}", p.display());
    });
}
