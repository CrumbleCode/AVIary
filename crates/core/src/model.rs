//! Registry data model: `builds.json`, `mods/<id>.json` and the signed `index.json` built from them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Current schema version of every registry file.
pub const SCHEMA: u32 = 1;

/// `builds.json`: the game builds aVIary knows how to put mods into.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BuildsFile {
    pub schema: u32,
    pub builds: Vec<BuildDef>,
}

/// One kind of build (LarpCity, VODKA, ...).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BuildDef {
    pub id: String,
    pub name: String,
    /// Executable names that identify this build, e.g. `larp.exe`.
    pub exe: Vec<String>,
    /// Folders the build loads mods from. Tokens: `{exe}`, `{root}`, `{localappdata}`.
    /// The first one is where aVIary puts mods (`{mods}` in install rules).
    pub mods_dirs: Vec<String>,
    /// Builds of one family (forks of the same runner, e.g. `larp`) load mods the same way: a mod that
    /// works on one should work on the others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    /// Process names to look for before changing anything ("close the game first").
    #[serde(default)]
    pub processes: Vec<String>,
    /// How to start the build, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play: Option<PlayDef>,
    /// Hints that tell forks sharing one exe name apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detect: Option<DetectHints>,
    /// `false` when the exe sits inside the game folder (Darner, VIctory): mods that need files beside
    /// the exe cannot be installed there, because aVIary never writes into the game folder.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub exe_files: bool,
    /// Environment variable that turns the build's mod loader off, informational.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_mods_env: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayDef {
    /// `file`: open the file at `path` (a launcher or a script next to the build).
    pub kind: String,
    pub path: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DetectHints {
    /// Files that must exist, relative to the exe folder.
    #[serde(default)]
    pub files_near_exe: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
}

/// Localised text: `{ "en": "...", "nl": "..." }`. English is required.
pub type Text = BTreeMap<String, String>;

/// Returns the text in `lang`, falling back to English and then to any language.
pub fn localized<'a>(text: &'a Text, lang: &str) -> &'a str {
    text.get(lang)
        .or_else(|| text.get("en"))
        .or_else(|| text.values().next())
        .map(String::as_str)
        .unwrap_or("")
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ModKind {
    #[default]
    Mod,
    /// A helper program other mods need (VISE, ViceHook).
    Framework,
}

/// `mods/<id>.json`: one mod with all its versions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModEntry {
    pub schema: u32,
    pub id: String,
    pub name: String,
    pub author: String,
    pub homepage: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub kind: ModKind,
    #[serde(default)]
    pub category: Vec<String>,
    pub summary: Text,
    #[serde(default)]
    pub description: Text,
    #[serde(default)]
    pub how_to_use: Text,
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(default)]
    pub claims: Claims,
    #[serde(default)]
    pub requires: Vec<Requirement>,
    #[serde(default)]
    pub conflicts: Vec<String>,
    pub versions: Vec<ModVersion>,
    /// Filled in by CI when building the index: total GitHub downloads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downloads: Option<u64>,
    /// Filled in by CI: when the mod's repo was created (trust panel).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_created: Option<String>,
}

impl ModEntry {
    /// The newest version that is still downloadable, by semver where possible, else by release date.
    pub fn latest(&self) -> Option<&ModVersion> {
        self.versions.iter().filter(|v| v.available).max_by(|a, b| {
            compare_versions(&a.version, &b.version).then(a.released.cmp(&b.released))
        })
    }

    pub fn version(&self, version: &str) -> Option<&ModVersion> {
        self.versions.iter().find(|v| v.version == version)
    }
}

/// Compares two version strings: semver when both parse (a leading `v` is ignored), else plain text.
pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let parse = |s: &str| semver::Version::parse(s.trim_start_matches('v')).ok();
    match (parse(a), parse(b)) {
        (Some(x), Some(y)) => x.cmp(&y),
        _ => a.cmp(b),
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Claims {
    /// Files only one enabled mod may own, e.g. `{exe}/xinput1_4.dll`.
    #[serde(default)]
    pub files: Vec<String>,
    /// Keys the mod uses; overlap is only a warning.
    #[serde(default)]
    pub hotkeys: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Requirement {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BuildStatus {
    Works,
    Untested,
    Broken,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModVersion {
    pub version: String,
    #[serde(default)]
    pub released: String,
    pub asset: Asset,
    #[serde(default)]
    pub builds: BTreeMap<String, BuildStatus>,
    pub install: Vec<InstallRule>,
    #[serde(default)]
    pub keep_on_update: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed: Option<Review>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changelog: Option<Text>,
    /// `false` once CI finds the download link dead. Versions are never removed.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub available: bool,
}

impl ModVersion {
    /// Status for a build; builds that are not listed count as untested.
    pub fn status_for(&self, build_id: &str) -> BuildStatus {
        self.builds
            .get(build_id)
            .copied()
            .unwrap_or(BuildStatus::Untested)
    }
}

fn yes() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Asset {
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

/// Where files from the zip go. `from` is a path or glob inside the zip, `to` starts with `{exe}` or `{mods}`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstallRule {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Review {
    pub by: String,
    pub on: String,
    #[serde(default)]
    pub notes: String,
}

/// `index.json`: everything the app needs in one signed file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Index {
    pub schema: u32,
    pub generated: String,
    pub builds: Vec<BuildDef>,
    pub mods: Vec<ModEntry>,
}
