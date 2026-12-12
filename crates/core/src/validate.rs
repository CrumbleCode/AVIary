//! Checks for registry files. The CLI and CI print every problem, not just the first.

use std::collections::HashSet;
use std::path::Path;

use crate::archive;
use crate::crypto::sha256_file;
use crate::model::{BuildsFile, ModEntry, SCHEMA};
use crate::paths::TokenPath;
use crate::rules;

/// Problems found in one file; empty means valid.
pub type Problems = Vec<String>;

fn is_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}

/// Splits a GitHub URL into (owner, repo).
pub fn github_owner_repo(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("https://github.com/")?;
    let mut it = rest.split('/');
    let owner = it.next()?.to_string();
    let repo = it.next()?.trim_end_matches(".git").to_string();
    (!owner.is_empty() && !repo.is_empty()).then_some((owner, repo))
}

pub fn check_builds(b: &BuildsFile) -> Problems {
    let mut p = Problems::new();
    if b.schema != SCHEMA {
        p.push(format!("schema must be {SCHEMA}"));
    }
    let mut ids = HashSet::new();
    for d in &b.builds {
        if !is_id(&d.id) {
            p.push(format!(
                "build id '{}' must be lower-case letters, digits and '-'",
                d.id
            ));
        }
        if !ids.insert(&d.id) {
            p.push(format!("build id '{}' appears twice", d.id));
        }
        if d.exe.is_empty() {
            p.push(format!("{}: needs at least one exe name", d.id));
        }
        if d.mods_dirs.is_empty() {
            p.push(format!("{}: needs at least one mods_dirs entry", d.id));
        }
        for m in &d.mods_dirs {
            if !(m.starts_with("{exe}")
                || m.starts_with("{root}")
                || m.starts_with("{localappdata}"))
            {
                p.push(format!(
                    "{}: mods dir '{m}' must start with {{exe}}, {{root}} or {{localappdata}}",
                    d.id
                ));
            }
            if m.split(['/', '\\']).any(|s| s == "..") {
                p.push(format!("{}: mods dir '{m}' must not contain '..'", d.id));
            }
        }
    }
    p
}

/// Checks an entry without downloading anything. `known_builds` are the ids from `builds.json`.
pub fn check_entry(m: &ModEntry, known_builds: &[String], file_stem: Option<&str>) -> Problems {
    let mut p = Problems::new();
    if m.schema != SCHEMA {
        p.push(format!("schema must be {SCHEMA}"));
    }
    if !is_id(&m.id) {
        p.push(format!(
            "id '{}' must be lower-case letters, digits and '-'",
            m.id
        ));
    }
    if let Some(stem) = file_stem
        && stem != m.id
    {
        p.push(format!(
            "file name '{stem}.json' must match the id '{}'",
            m.id
        ));
    }
    if m.name.trim().is_empty() {
        p.push("name is empty".into());
    }
    if m.author.trim().is_empty() {
        p.push("author is empty".into());
    }
    if github_owner_repo(&m.homepage).is_none() {
        p.push(format!(
            "homepage '{}' must be a https://github.com/<owner>/<repo> link",
            m.homepage
        ));
    }
    if m.license.trim().is_empty() {
        p.push("license is missing".into());
    }
    if !m.summary.contains_key("en") || m.summary.get("en").is_some_and(|s| s.trim().is_empty()) {
        p.push("summary needs English text ('en')".into());
    }
    for img in &m.images {
        if !IMAGE_HOSTS.iter().any(|h| img.starts_with(h)) {
            p.push(format!(
                "image '{img}' must be on raw.githubusercontent.com (a file in the repository)"
            ));
        }
    }
    for c in &m.claims.files {
        if let Err(e) = TokenPath::parse(c) {
            p.push(format!("claims.files: {e}"));
        }
    }
    for r in &m.requires {
        if r.id == m.id {
            p.push("a mod cannot require itself".into());
        }
    }
    if m.versions.is_empty() {
        p.push("needs at least one version".into());
    }
    let mut versions = HashSet::new();
    let owner_repo = github_owner_repo(&m.homepage);
    for v in &m.versions {
        let tag = format!("version {}", v.version);
        if !versions.insert(&v.version) {
            p.push(format!("{tag}: appears twice"));
        }
        if !v.asset.url.starts_with("https://") {
            p.push(format!("{tag}: asset url must be https"));
        }
        if let Some((owner, repo)) = &owner_repo {
            // A release file, or the source zip of a tag (for script mods that publish no zip).
            let url = v.asset.url.to_lowercase();
            let release =
                format!("https://github.com/{owner}/{repo}/releases/download/").to_lowercase();
            let tag_zip =
                format!("https://github.com/{owner}/{repo}/archive/refs/tags/").to_lowercase();
            // A repository without releases: the zip of one exact commit (it never changes).
            let commit_zip = format!("https://github.com/{owner}/{repo}/archive/").to_lowercase();
            let is_commit_zip = url
                .strip_prefix(&commit_zip)
                .and_then(|r| r.strip_suffix(".zip"))
                .is_some_and(|sha| sha.len() == 40 && sha.chars().all(|c| c.is_ascii_hexdigit()));
            if !url.starts_with(&release)
                && !(url.starts_with(&tag_zip) && url.ends_with(".zip"))
                && !is_commit_zip
            {
                p.push(format!(
                    "{tag}: asset must be a release download from {owner}/{repo}"
                ));
            }
        }
        if v.asset.sha256.len() != 64
            || !v
                .asset
                .sha256
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        {
            p.push(format!(
                "{tag}: sha256 must be 64 lower-case hex characters"
            ));
        }
        if v.asset.size == 0 || v.asset.size > archive::MAX_ARCHIVE_BYTES {
            p.push(format!("{tag}: size must be between 1 byte and 300 MB"));
        }
        match &v.installer {
            None if v.install.is_empty() => p.push(format!("{tag}: needs install rules")),
            Some(_) if !v.install.is_empty() || !v.launch.is_empty() || !v.ini.is_empty() => p
                .push(format!(
                    "{tag}: a mod with its own installer has no install rules, launch or ini"
                )),
            Some(i) if !archive::is_program(&i.file) => {
                p.push(format!("{tag}: installer '{}' must be an .exe", i.file))
            }
            _ => {}
        }
        for l in &v.launch {
            if !archive::is_program(&l.from) {
                p.push(format!("{tag}: launch '{}' must be an .exe", l.from));
            }
            if !l.label.contains_key("en") {
                p.push(format!("{tag}: launch '{}' needs an English label", l.from));
            }
        }
        for s in &v.ini {
            match TokenPath::parse(&s.file) {
                Ok(t) if !t.rel.to_ascii_lowercase().ends_with(".ini") => {
                    p.push(format!("{tag}: ini file '{}' must end in .ini", s.file))
                }
                Err(e) => p.push(format!("{tag}: ini: {e}")),
                _ => {}
            }
            let bad = |x: &str| x.contains(['\n', '\r', '[', ']', '=', ';']);
            if s.key.trim().is_empty()
                || bad(&s.key)
                || bad(&s.section)
                || s.value.contains(['\n', '\r'])
            {
                p.push(format!(
                    "{tag}: ini setting '{}' is not a plain key = value",
                    s.key
                ));
            }
        }
        for r in &v.install {
            if let Err(e) = rules::check_rule(r) {
                p.push(format!("{tag}: {e}"));
            }
        }
        for k in &v.keep_on_update {
            if let Err(e) = TokenPath::parse(k) {
                p.push(format!("{tag}: keep_on_update: {e}"));
            }
        }
        for b in v.builds.keys() {
            if !known_builds.is_empty() && !known_builds.contains(b) {
                p.push(format!("{tag}: unknown build '{b}'"));
            }
        }
    }
    p
}

/// Where images may come from: the hosts the app's content policy lets it load.
pub const IMAGE_HOSTS: &[&str] = &[
    "https://raw.githubusercontent.com/",
    "https://user-images.githubusercontent.com/",
];

/// Extra rules for entries a mod author submits (not a curator): files only, all of them
/// switchable. No programs, launch buttons, own installers or ini changes.
pub fn check_community(m: &ModEntry) -> Problems {
    let mut p = Problems::new();
    for v in &m.versions {
        let tag = format!("version {}", v.version);
        if v.install.iter().any(|r| r.program) || !v.launch.is_empty() {
            p.push(format!(
                "{tag}: programs (.exe) are only added by aVIary's curators"
            ));
        }
        if v.installer.is_some() {
            p.push(format!(
                "{tag}: own installers are only added by aVIary's curators"
            ));
        }
        if !v.ini.is_empty() {
            p.push(format!(
                "{tag}: ini changes are only added by aVIary's curators"
            ));
        }
    }
    p
}

/// Checks one version's downloaded archive: hash, size, zip safety and that every rule matches.
pub fn check_asset(m: &ModEntry, version: &str, zip: &Path) -> Problems {
    let mut p = Problems::new();
    let Some(v) = m.version(version) else {
        return vec![format!("no version {version}")];
    };
    match sha256_file(zip) {
        Ok(h) if h == v.asset.sha256 => {}
        Ok(h) => p.push(format!(
            "version {version}: sha256 is {h}, the entry says {}",
            v.asset.sha256
        )),
        Err(e) => p.push(e.to_string()),
    }
    match std::fs::metadata(zip) {
        Ok(meta) if meta.len() == v.asset.size => {}
        Ok(meta) => p.push(format!(
            "version {version}: size is {}, the entry says {}",
            meta.len(),
            v.asset.size
        )),
        Err(e) => p.push(e.to_string()),
    }
    match archive::list_any(zip, &v.asset.url) {
        Ok(entries) => {
            if let Some(i) = &v.installer {
                if !entries.iter().any(|e| e.path.eq_ignore_ascii_case(&i.file)) {
                    p.push(format!(
                        "version {version}: installer '{}' is not in the download",
                        i.file
                    ));
                }
            } else {
                match rules::plan(&v.install, &entries) {
                    Ok(placed) => {
                        for l in &v.launch {
                            if !placed.iter().any(|x| x.from.eq_ignore_ascii_case(&l.from)) {
                                p.push(format!("version {version}: launch '{}' is not placed by a program rule", l.from));
                            }
                        }
                    }
                    Err(e) => p.push(format!("version {version}: {e}")),
                }
            }
        }
        Err(e) => p.push(format!("version {version}: {e}")),
    }
    p
}
