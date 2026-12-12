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
        if !img.starts_with("https://") {
            p.push(format!("image '{img}' must be an https link"));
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
            let prefix = format!("https://github.com/{owner}/{repo}/releases/download/");
            if !v
                .asset
                .url
                .to_lowercase()
                .starts_with(&prefix.to_lowercase())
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
        if v.install.is_empty() {
            p.push(format!("{tag}: needs install rules"));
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
    match archive::list(zip) {
        Ok(entries) => {
            if let Err(e) = rules::plan(&v.install, &entries) {
                p.push(format!("version {version}: {e}"));
            }
        }
        Err(e) => p.push(format!("version {version}: {e}")),
    }
    p
}
