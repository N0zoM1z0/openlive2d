//! Where files are that a project leads to.
//!
//! Projects store absolute paths, also those of other systems. Rules:
//! `docs/reverse-engineering/19-animation-editing.md`, 1.8.

use std::path::{Path, PathBuf};

fn is_separator(c: char) -> bool {
    c == '/' || c == '\\'
}

/// The last part of a path of any system.
pub fn file_name(path: &str) -> &str {
    path.rsplit(is_separator).next().unwrap_or(path)
}

/// How one file is reached from the folder of another.
fn relative(from: &str, to: &str) -> Option<PathBuf> {
    let parts = |p| str::split(p, is_separator).filter(|x| !x.is_empty());
    let from: Vec<&str> = parts(from).collect();
    let to: Vec<&str> = parts(to).collect();
    let (_, folder) = from.split_last()?;
    let pairs = folder.iter().zip(&to);
    let same = pairs.take_while(|(a, b)| a == b).count();
    // Another disk, or nothing in common that says anything.
    if same == 0 {
        return None;
    }
    let up = std::iter::repeat_n("..", folder.len() - same);
    Some(up.chain(to[same..].iter().copied()).collect())
}

/// A file or folder of a project: next to it as before, where it was, or in the same
/// folder.
pub fn find(old_project: &str, file: &str, project: &Path) -> Option<PathBuf> {
    let folder = project.parent()?;
    let moved = relative(old_project, file).map(|r| {
        // Without the detours, so that equal files have equal paths.
        let mut path = folder.to_owned();
        for part in r.components() {
            match part {
                std::path::Component::ParentDir => {
                    path.pop();
                }
                other => path.push(other),
            }
        }
        path
    });
    let places = [
        moved,
        Some(PathBuf::from(file)),
        Some(folder.join(file_name(file))),
    ];
    places.into_iter().flatten().find(|p| p.exists())
}

/// Pictures in a folder as the reference finds them: the first name without the
/// number at its end tells which files belong together. A number that is
/// missing gives an empty place.
pub fn numbered(folder: &Path, endings: &[&str]) -> std::io::Result<Vec<Option<PathBuf>>> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        let ending = path.extension().map(|e| e.to_string_lossy().to_lowercase());
        if ending.is_some_and(|e| endings.contains(&e.as_str())) && path.is_file() {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            all.push((stem.into_owned(), path));
        }
    }
    all.sort();
    let bare = |s: &str| {
        let bare = s.trim_end_matches(|c: char| c.is_ascii_digit());
        bare.len()
    };
    let Some((first, _)) = all.first() else {
        return Ok(Vec::new());
    };
    let start = first[..bare(first)].to_owned();
    let number = |s: &str| s[bare(s)..].parse::<u32>().ok();
    all.retain(|(stem, _)| stem.starts_with(&start));
    all.sort_by_key(|(stem, _)| number(stem));
    let mut out = Vec::new();
    let mut before = None;
    for (stem, path) in all {
        let now = number(&stem);
        if let (Some(a), Some(b)) = (before, now) {
            // Not more places than a day of film has.
            let gap = b.saturating_sub(a).clamp(1, 1_000_000) - 1;
            out.extend((0..gap).map(|_| None));
        }
        out.push(Some(path));
        before = now;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_go_by_their_numbers() {
        let folder = std::env::temp_dir().join(format!("l2d-numbered-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for name in ["a9.png", "a10.PNG", "a13.png", "a2.txt", "b1.png"] {
            std::fs::write(folder.join(name), b"").unwrap();
        }
        let found = numbered(&folder, &["png"]).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        let name =
            |p: Option<PathBuf>| p.map(|p| p.file_name().unwrap().to_string_lossy().into_owned());
        let found: Vec<_> = found.into_iter().map(name).collect();
        let found: Vec<_> = found.iter().map(Option::as_deref).collect();
        let want = [Some("a9.png"), Some("a10.PNG"), None, None, Some("a13.png")];
        assert_eq!(found, want);
    }

    #[test]
    fn paths_of_any_system() {
        assert_eq!(file_name(r"C:\a\b.cmo3"), "b.cmo3");
        assert_eq!(file_name("/a/b.cmo3"), "b.cmo3");
        let r = |a, b| relative(a, b).map(|p| p.to_string_lossy().into_owned());
        assert_eq!(r(r"C:\a\x.can3", r"C:\a\b.cmo3").unwrap(), "b.cmo3");
        assert_eq!(r("/a/c/x.can3", "/a/m/b.cmo3").unwrap(), "../m/b.cmo3");
        assert_eq!(r(r"C:\a\x.can3", r"D:\a\b.cmo3"), None);
    }
}
