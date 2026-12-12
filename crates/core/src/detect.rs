//! Finding game builds on the PC: a quick scan of the usual places, or a folder the user picks.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::config::build_root;
use crate::model::BuildDef;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Detected {
    pub build_id: String,
    pub build_name: String,
    pub exe: PathBuf,
    pub label: String,
    pub has_mods_dir: bool,
}

/// Folder names never worth descending into.
const SKIP: [&str; 14] = [
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "$recycle.bin",
    "system volume information",
    "appdata",
    "node_modules",
    ".git",
    "target",
    "msocache",
    "recovery",
    "$windows.~bt",
    "perflogs",
];

/// Where the quick scan looks.
pub fn default_scan_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        for d in ["Desktop", "Downloads", "Documents", "Games"] {
            roots.push(home.join(d));
        }
    }
    for letter in b'C'..=b'Z' {
        let drive = PathBuf::from(format!("{}:\\", letter as char));
        if drive.exists() {
            roots.push(drive.join("Games"));
            roots.push(drive);
        }
    }
    roots
}

/// Scans `roots` up to `max_depth` folders deep (files inside the deepest folder count) for exe names from `builds`. Stops when `stop` is set or
/// after `budget`. `progress` gets each folder as it is visited.
pub fn scan(
    roots: &[PathBuf],
    builds: &[BuildDef],
    max_depth: usize,
    budget: Duration,
    stop: &AtomicBool,
    progress: &dyn Fn(&Path),
) -> Vec<Detected> {
    let started = Instant::now();
    let mut found: Vec<Detected> = Vec::new();
    let mut seen_dirs = std::collections::HashSet::new();
    for root in roots {
        let walker = walkdir::WalkDir::new(root)
            // `max_depth` counts folders; the exe inside the deepest folder is one level further.
            .max_depth(max_depth + 1)
            .follow_links(false)
            .into_iter();
        let mut it = walker.filter_entry(|e| {
            !(e.file_type().is_dir()
                && e.depth() > 0
                && SKIP.contains(&e.file_name().to_string_lossy().to_lowercase().as_str()))
        });
        while let Some(entry) = it.next() {
            if stop.load(Ordering::Relaxed) || started.elapsed() > budget {
                return found;
            }
            let Ok(entry) = entry else { continue };
            if entry.file_type().is_dir() {
                if !seen_dirs.insert(entry.path().to_string_lossy().to_lowercase()) {
                    it.skip_current_dir();
                    continue;
                }
                progress(entry.path());
                continue;
            }
            if let Some(d) = identify(entry.path(), builds)
                && !found
                    .iter()
                    .any(|f| f.exe.as_os_str().eq_ignore_ascii_case(d.exe.as_os_str()))
            {
                found.push(d);
            }
        }
    }
    found
}

/// Recognises a file as a build exe.
pub fn identify(path: &Path, builds: &[BuildDef]) -> Option<Detected> {
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    let build = builds
        .iter()
        .find(|b| b.exe.iter().any(|e| e.eq_ignore_ascii_case(&name)))?;
    if !path.is_file() {
        return None;
    }
    let exe_dir = path.parent()?;
    Some(Detected {
        build_id: build.id.clone(),
        build_name: build.name.clone(),
        exe: path.to_path_buf(),
        label: label_for(path, build),
        has_mods_dir: exe_dir.join("mods").is_dir(),
    })
}

/// "LarpCeption (LarpCity)", or just "VODKA" when the folder is named after the build.
pub fn label_for(exe: &Path, build: &BuildDef) -> String {
    let exe_dir = exe.parent().unwrap_or(Path::new(""));
    let mut dir = build_root(exe_dir);
    // A build compiled from source: <name>\target\release\x.exe → <name>.
    let comps: Vec<String> = dir
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect();
    if comps.len() >= 2 && comps[comps.len() - 1] == "release" && comps[comps.len() - 2] == "target"
    {
        dir = dir
            .parent()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .unwrap_or(dir);
    }
    let folder = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let simple = |s: &str| s.to_lowercase().replace(['-', '_', ' '], "");
    if folder.is_empty()
        || simple(&folder).contains(&simple(&build.name))
        || simple(&build.name).contains(&simple(&folder))
    {
        if folder.is_empty() {
            build.name.clone()
        } else {
            folder
        }
    } else {
        format!("{folder} ({})", build.name)
    }
}

/// Finds build exes in a folder the user picked: the folder itself, `bin`, a few levels down, or one up.
pub fn resolve_folder(folder: &Path, builds: &[BuildDef]) -> Vec<Detected> {
    let stop = AtomicBool::new(false);
    let mut roots = vec![folder.to_path_buf()];
    if let Some(parent) = folder.parent() {
        roots.push(parent.to_path_buf());
    }
    let mut found = scan(
        &roots[..1],
        builds,
        3,
        Duration::from_secs(10),
        &stop,
        &|_| {},
    );
    if found.is_empty() {
        // Also accept the exe folder's parent level (user picked `bin\..\something`).
        found = scan(
            &roots[1..],
            builds,
            1,
            Duration::from_secs(5),
            &stop,
            &|_| {},
        );
    }
    // An exe compiled from source sits in target\release, which the scan skips.
    for rel in ["target/release", "target/x86_64-pc-windows-msvc/release"] {
        if let Ok(rd) = std::fs::read_dir(folder.join(rel)) {
            for e in rd.flatten() {
                if let Some(d) = identify(&e.path(), builds)
                    && !found.iter().any(|f| f.exe == d.exe)
                {
                    found.push(d);
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::BuildsFile;
    use std::fs;

    fn builds() -> Vec<BuildDef> {
        serde_json::from_str::<BuildsFile>(crate::DEFAULT_BUILDS)
            .unwrap()
            .builds
    }

    #[test]
    fn labels() {
        let b = builds();
        let larp = b.iter().find(|x| x.id == "larpcity").unwrap();
        assert_eq!(
            label_for(Path::new("D:/G/LarpCeption/bin/larp.exe"), larp),
            "LarpCeption (LarpCity)"
        );
        let vodka = b.iter().find(|x| x.id == "vodka").unwrap();
        assert_eq!(
            label_for(Path::new("D:/G/vodka-win64/vodka.exe"), vodka),
            "vodka-win64"
        );
        assert_eq!(
            label_for(
                Path::new("C:/x/sources/vodka/target/release/vodka.exe"),
                vodka
            ),
            "vodka"
        );
    }

    #[test]
    fn scans_and_skips() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        fs::create_dir_all(r.join("LarpCeption/bin")).unwrap();
        fs::write(r.join("LarpCeption/bin/larp.exe"), b"x").unwrap();
        fs::create_dir_all(r.join("src/target/release")).unwrap();
        fs::write(r.join("src/target/release/larp.exe"), b"x").unwrap();
        fs::create_dir_all(r.join("a/b/c/d/e")).unwrap();
        fs::write(r.join("a/b/c/d/e/vodka.exe"), b"x").unwrap();
        let stop = AtomicBool::new(false);
        let found = scan(
            &[r.to_path_buf()],
            &builds(),
            4,
            Duration::from_secs(10),
            &stop,
            &|_| {},
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].build_id, "larpcity");
    }

    #[test]
    fn resolves_picked_root_or_bin() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path().join("MyLarp");
        fs::create_dir_all(r.join("bin")).unwrap();
        fs::write(r.join("bin/larp.exe"), b"x").unwrap();
        assert_eq!(resolve_folder(&r, &builds()).len(), 1);
        assert_eq!(resolve_folder(&r.join("bin"), &builds()).len(), 1);
    }
}
