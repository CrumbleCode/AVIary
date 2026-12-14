//! The operations: install, switch on/off, update, roll back, uninstall, manually placed files, safe mode
//! and repair. Every change to a build folder runs inside one journaled transaction (`tx`).

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::catalog::{Catalog, CatalogMod, Trust};
use crate::compat::Fit;
use crate::config::Install;
use crate::crypto::sha256_file;
use crate::error::{Error, Result};
use crate::guess::{PROXY_NAMES, guess};
use crate::library::{self, Item};
use crate::model::{BuildDef, ModKind, ModVersion, compare_versions, localized};
use crate::net::{Http, Progress};
use crate::paths::{DataDirs, RootToken, Roots, TokenPath};
use crate::rules::{self, Placement};
use crate::state::{
    BackupRecord, FileRecord, IniRecord, InstallState, InstalledMod, InstallerRecord,
    ProgramRecord, SafeMode, off_path, parked_path,
};
use crate::tx::{self, Recovery, Tx};

/// Tells whether game processes are running.
pub trait ProcessProbe: Send + Sync {
    fn running(&self, names: &[String]) -> Vec<String>;
}

/// The real probe, using the process list.
pub struct SystemProbe;

impl ProcessProbe for SystemProbe {
    fn running(&self, names: &[String]) -> Vec<String> {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
        let mut sys = System::new();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing(),
        );
        let mut out: Vec<String> = sys
            .processes()
            .values()
            .map(|p| p.name().to_string_lossy().to_string())
            .filter(|n| names.iter().any(|w| w.eq_ignore_ascii_case(n)))
            .collect();
        out.sort();
        out.dedup();
        out
    }
}

pub struct Engine {
    pub dirs: DataDirs,
    pub http: Arc<dyn Http>,
    pub probe: Arc<dyn ProcessProbe>,
}

/// The build an operation works on.
#[derive(Clone, Copy)]
pub struct Target<'a> {
    pub install: &'a Install,
    pub build: &'a BuildDef,
}

impl Target<'_> {
    pub fn roots(&self) -> Roots {
        self.install.roots(self.build)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Install,
    Update,
    Enable,
    Nothing,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlannedMod {
    pub key: String,
    pub name: String,
    pub version: String,
    pub action: Action,
    pub dependency: bool,
    pub trust: Trust,
    pub kind: ModKind,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PlanConflict {
    pub new_key: String,
    pub new_name: String,
    pub other_key: String,
    pub other_name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlanWarning {
    Untested {
        key: String,
        name: String,
    },
    /// Works on a build of the same family (`via`), not confirmed on this one.
    Likely {
        key: String,
        name: String,
        via: String,
    },
    /// Made for builds of another family; may still work.
    MadeFor {
        key: String,
        name: String,
        builds: Vec<String>,
    },
    Unverified {
        key: String,
        name: String,
        source: String,
    },
    Hotkey {
        key: String,
        name: String,
        other: String,
        hotkey: String,
    },
    ForeignFile {
        path: String,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct InstallPlan {
    pub steps: Vec<PlannedMod>,
    pub conflicts: Vec<PlanConflict>,
    pub warnings: Vec<PlanWarning>,
    /// Why this cannot be installed at all, when it cannot.
    pub blocked: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    pub done: Vec<String>,
    /// Files the user changed, which aVIary left alone or kept in backups.
    pub changed_files: Vec<String>,
    /// Manually placed files moved aside to make room.
    pub backed_up: Vec<String>,
    pub how_to_use: BTreeMap<String, BTreeMap<String, String>>,
    /// Mods whose own installer must run now (the app starts it and waits).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub run_installers: Vec<String>,
}

/// A program aVIary may start for the user, checked against what was installed.
#[derive(Debug, Clone, Serialize)]
pub struct RunProgram {
    pub path: PathBuf,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ForeignFile {
    pub path: String,
    pub name: String,
    pub enabled: bool,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProblemKind {
    Missing,
    Changed,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Problem {
    pub key: String,
    pub name: String,
    pub path: String,
    pub kind: ProblemKind,
}

#[derive(Debug, Clone, Serialize)]
pub struct RepairReport {
    pub recovery: Option<Recovery>,
    pub problems: Vec<Problem>,
    pub roots_missing: bool,
}

fn lower(t: &TokenPath) -> String {
    t.to_string().to_lowercase()
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// Converts a folder inside the roots back to a token path (for folders aVIary creates).
fn to_token(roots: &Roots, p: &Path) -> Option<TokenPath> {
    let mk = |root: RootToken, base: &Path| -> Option<TokenPath> {
        let rel = p.strip_prefix(base).ok()?;
        let rel: Vec<String> = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect();
        Some(TokenPath {
            root,
            rel: rel.join("/"),
        })
    };
    mk(RootToken::Mods, &roots.mods).or_else(|| mk(RootToken::Exe, &roots.exe))
}

impl Engine {
    pub fn new(dirs: DataDirs, http: Arc<dyn Http>, probe: Arc<dyn ProcessProbe>) -> Self {
        Self { dirs, http, probe }
    }

    pub fn state(&self, t: Target) -> Result<InstallState> {
        InstallState::load(&self.dirs, &t.install.id)
    }

    /// Refuses to change anything while the game runs.
    pub fn guard(&self, t: Target) -> Result<()> {
        let running = self.probe.running(&t.build.processes);
        if running.is_empty() {
            Ok(())
        } else {
            Err(Error::GameRunning(running.join(", ")))
        }
    }

    fn check_roots(&self, t: Target) -> Result<Roots> {
        let roots = t.roots();
        if !t.install.exe.is_file() {
            return Err(Error::FolderMissing(t.install.exe_dir()));
        }
        Ok(roots)
    }

    fn prepare(&self, t: Target) -> Result<(Roots, InstallState)> {
        self.guard(t)?;
        let roots = self.check_roots(t)?;
        tx::recover(&self.dirs, &t.install.id)?;
        Ok((roots, self.state(t)?))
    }

    // ----- planning -------------------------------------------------------------------------------

    /// Works out what installing `key` (at `version`, default newest) involves: helpers it needs,
    /// conflicts with mods that are on, and warnings.
    pub fn plan_install(
        &self,
        t: Target,
        catalog: &Catalog,
        key: &str,
        version: Option<&str>,
    ) -> Result<InstallPlan> {
        let state = self.state(t)?;
        let mut plan = InstallPlan {
            steps: vec![],
            conflicts: vec![],
            warnings: vec![],
            blocked: None,
        };
        let root = catalog
            .get(key)
            .ok_or_else(|| Error::NotFound(key.into()))?;
        let mut visiting = HashSet::new();
        self.plan_one(
            t,
            catalog,
            &state,
            root,
            version,
            false,
            &mut plan,
            &mut visiting,
        )?;

        // Conflicts: claimed files and literal targets against mods that are on and not being replaced.
        let planned: HashSet<&str> = plan.steps.iter().map(|s| s.key.as_str()).collect();
        for step in plan
            .steps
            .iter()
            .filter(|s| matches!(s.action, Action::Install | Action::Update | Action::Enable))
        {
            let Some(cm) = catalog.get(&step.key) else {
                continue;
            };
            let targets = claimed_targets(cm, &step.version, &state);
            for m in state
                .mods
                .values()
                .filter(|m| m.enabled && !planned.contains(m.key.as_str()))
            {
                let theirs: HashSet<String> = m
                    .claims
                    .iter()
                    .map(lower)
                    .chain(m.files.iter().map(|f| lower(&f.path)))
                    .collect();
                if let Some(p) = targets.iter().find(|p| theirs.contains(*p)) {
                    plan.conflicts.push(PlanConflict {
                        new_key: step.key.clone(),
                        new_name: step.name.clone(),
                        other_key: m.key.clone(),
                        other_name: m.name.clone(),
                        path: p.clone(),
                    });
                }
                for c in &cm.entry.conflicts {
                    if m.id == *c && !plan.conflicts.iter().any(|x| x.other_key == m.key) {
                        plan.conflicts.push(PlanConflict {
                            new_key: step.key.clone(),
                            new_name: step.name.clone(),
                            other_key: m.key.clone(),
                            other_name: m.name.clone(),
                            path: String::new(),
                        });
                    }
                }
            }
            // Hotkeys: warning only.
            for hk in &cm.entry.claims.hotkeys {
                for m in state
                    .mods
                    .values()
                    .filter(|m| m.enabled && m.key != step.key)
                {
                    if let Some(other) = catalog.get(&m.key)
                        && other
                            .entry
                            .claims
                            .hotkeys
                            .iter()
                            .any(|h| h.eq_ignore_ascii_case(hk))
                    {
                        plan.warnings.push(PlanWarning::Hotkey {
                            key: step.key.clone(),
                            name: step.name.clone(),
                            other: m.name.clone(),
                            hotkey: hk.clone(),
                        });
                    }
                }
            }
            // Files already there that are not ours.
            let roots = t.roots();
            for p in &targets {
                let Ok(tp) = TokenPath::parse(p) else {
                    continue;
                };
                if tp.is_dir() || state.owner_of(&tp).is_some() {
                    continue;
                }
                let on = tp.resolve(&roots);
                if on.exists() || off_path(&on).exists() {
                    plan.warnings.push(PlanWarning::ForeignFile {
                        path: tp.to_string(),
                    });
                }
            }
        }
        Ok(plan)
    }

    #[allow(clippy::too_many_arguments)]
    fn plan_one<'c>(
        &self,
        t: Target,
        catalog: &'c Catalog,
        state: &InstallState,
        cm: &'c CatalogMod,
        version: Option<&str>,
        dependency: bool,
        plan: &mut InstallPlan,
        visiting: &mut HashSet<String>,
    ) -> Result<()> {
        if !visiting.insert(cm.key.clone()) {
            return Ok(());
        }
        let v = match version {
            Some(v) => cm
                .entry
                .version(v)
                .ok_or_else(|| Error::NotFound(format!("{} {v}", cm.key)))?,
            None => cm.entry.latest().ok_or_else(|| {
                Error::NotFound(format!("{} has no downloadable version", cm.key))
            })?,
        };
        let checked = cm.trust != Trust::Unverified;
        match crate::compat::fit_version(v, t.build, &catalog.builds) {
            Fit::Works => {}
            Fit::Broken => {
                if plan.blocked.is_none() {
                    plan.blocked = Some(format!(
                        "{} does not work with {}",
                        cm.entry.name, t.build.name
                    ));
                }
            }
            Fit::Impossible { .. } => {
                if plan.blocked.is_none() {
                    plan.blocked = Some(format!(
                        "{} needs files beside the game, which is not possible with {}",
                        cm.entry.name, t.build.name
                    ));
                }
            }
            Fit::Likely { via } if checked => plan.warnings.push(PlanWarning::Likely {
                key: cm.key.clone(),
                name: cm.entry.name.clone(),
                via,
            }),
            Fit::MadeFor { builds } if checked => plan.warnings.push(PlanWarning::MadeFor {
                key: cm.key.clone(),
                name: cm.entry.name.clone(),
                builds,
            }),
            Fit::Untested if checked => plan.warnings.push(PlanWarning::Untested {
                key: cm.key.clone(),
                name: cm.entry.name.clone(),
            }),
            _ => {}
        }
        if cm.trust == Trust::Unverified {
            plan.warnings.push(PlanWarning::Unverified {
                key: cm.key.clone(),
                name: cm.entry.name.clone(),
                source: cm.source_name.clone(),
            });
        }
        // Helpers first.
        for req in &cm.entry.requires {
            let dep = catalog
                .resolve_requirement(&cm.source_id, &req.id)
                .ok_or_else(|| {
                    Error::NotFound(format!(
                        "{} needs '{}', which is not in any list",
                        cm.entry.name, req.id
                    ))
                })?;
            let need_min = req.min.as_deref();
            let installed = state.mods.get(&dep.key);
            let ok_version = |ver: &str| {
                need_min.is_none_or(|min| compare_versions(ver, min) != std::cmp::Ordering::Less)
            };
            match installed {
                Some(m) if ok_version(&m.version) => {
                    if !m.enabled {
                        plan.steps.push(PlannedMod {
                            key: dep.key.clone(),
                            name: dep.entry.name.clone(),
                            version: m.version.clone(),
                            action: Action::Enable,
                            dependency: true,
                            trust: dep.trust,
                            kind: dep.entry.kind,
                        });
                    }
                }
                _ => self.plan_one(t, catalog, state, dep, None, true, plan, visiting)?,
            }
        }
        let action = match state.mods.get(&cm.key) {
            None => Action::Install,
            Some(m) if m.version != v.version => Action::Update,
            Some(m) if !m.enabled => Action::Enable,
            Some(_) => Action::Nothing,
        };
        plan.steps.push(PlannedMod {
            key: cm.key.clone(),
            name: cm.entry.name.clone(),
            version: v.version.clone(),
            action,
            dependency,
            trust: cm.trust,
            kind: cm.entry.kind,
        });
        Ok(())
    }

    // ----- applying -------------------------------------------------------------------------------

    /// Carries out a plan: switches off `disable_first` (the user's answer to a conflict), then installs,
    /// updates or switches on each step, all in one transaction.
    pub fn apply(
        &self,
        t: Target,
        catalog: &Catalog,
        steps: &[PlannedMod],
        disable_first: &[String],
        progress: Progress,
    ) -> Result<Report> {
        let (roots, mut state) = self.prepare(t)?;
        // Download and verify everything before touching the build.
        let mut items: BTreeMap<String, (Item, ModVersion)> = BTreeMap::new();
        for s in steps
            .iter()
            .filter(|s| matches!(s.action, Action::Install | Action::Update))
        {
            let cm = catalog
                .get(&s.key)
                .ok_or_else(|| Error::NotFound(s.key.clone()))?;
            let v = cm
                .entry
                .version(&s.version)
                .ok_or_else(|| Error::NotFound(format!("{} {}", s.key, s.version)))?
                .clone();
            let item = library::ensure(
                self.http.as_ref(),
                &self.dirs,
                &s.key,
                &s.version,
                &v.asset,
                progress,
            )?;
            items.insert(s.key.clone(), (item, v));
        }

        let mut report = Report::default();
        let mut tx = Tx::begin(&self.dirs, &t.install.id, "apply")?;
        for key in disable_first {
            if let Some(mut m) = state.mods.get(key).cloned()
                && m.enabled
            {
                report
                    .changed_files
                    .extend(toggle(&mut tx, &roots, &mut m, false)?);
                state.mods.insert(key.clone(), m);
                report.done.push(format!("off:{key}"));
            }
        }
        for s in steps {
            let cm = catalog
                .get(&s.key)
                .ok_or_else(|| Error::NotFound(s.key.clone()))?;
            match s.action {
                Action::Nothing => {}
                Action::Enable => {
                    let mut m = state
                        .mods
                        .get(&s.key)
                        .cloned()
                        .ok_or_else(|| Error::NotFound(s.key.clone()))?;
                    check_enable_conflicts(&state, &m)?;
                    report
                        .changed_files
                        .extend(toggle(&mut tx, &roots, &mut m, true)?);
                    state.mods.insert(s.key.clone(), m);
                    report.done.push(format!("on:{}", s.key));
                }
                Action::Install | Action::Update => {
                    let (item, v) = items.get(&s.key).expect("downloaded above");
                    let old = state.mods.get(&s.key).cloned();
                    let mut keep = HashSet::new();
                    if let Some(old) = &old {
                        keep.extend(old.keep_on_update.iter().map(lower));
                        for k in &v.keep_on_update {
                            if let Ok(tp) = TokenPath::parse(k) {
                                keep.insert(lower(&tp));
                            }
                        }
                        report.changed_files.extend(remove_files(
                            &mut tx, &self.dirs, &mut state, &roots, old, &keep,
                        )?);
                        state.mods.remove(&s.key);
                    }
                    let enabled = old.as_ref().is_none_or(|o| o.enabled);
                    let mut m = deploy(
                        &mut tx,
                        &self.dirs,
                        &mut state,
                        &roots,
                        t.build,
                        cm,
                        v,
                        item,
                        enabled,
                        &keep,
                        &mut report,
                    )?;
                    // Parts set up for the old version stay (in aVIary's data folder).
                    if let Some(o) = &old {
                        m.extras = o.extras.clone();
                    }
                    report
                        .how_to_use
                        .insert(s.key.clone(), m.how_to_use.clone());
                    if m.installer.is_some() {
                        report.run_installers.push(s.key.clone());
                    }
                    // An older version chosen on purpose stays: no update is offered for it.
                    if cm.entry.latest().map(|l| l.version.as_str()) == Some(s.version.as_str()) {
                        state.pinned.remove(&s.key);
                    } else {
                        state.pinned.insert(s.key.clone());
                    }
                    state.mods.insert(s.key.clone(), m);
                    report.done.push(format!(
                        "{}:{}",
                        if old.is_some() { "update" } else { "install" },
                        s.key
                    ));
                }
            }
        }
        tx.commit(&state)?;
        // Keep the two newest library versions of what changed.
        for s in steps.iter().filter(|s| s.action == Action::Update) {
            let _ = library::prune(&self.dirs, &s.key, &[&s.version], 2);
            // Files an extra copies from the mod (a service script) follow the new version.
            self.refresh_extra_copies(t, catalog, &s.key);
        }
        Ok(report)
    }

    /// Installs a mod with its helpers, answering conflicts by switching the other mods off.
    pub fn install(
        &self,
        t: Target,
        catalog: &Catalog,
        key: &str,
        version: Option<&str>,
        progress: Progress,
    ) -> Result<Report> {
        let plan = self.plan_install(t, catalog, key, version)?;
        if let Some(why) = plan.blocked {
            return Err(Error::Invalid(why));
        }
        if let Some(c) = plan.conflicts.first() {
            return Err(Error::Conflict(format!(
                "{} and {} use the same file ({})",
                c.new_name, c.other_name, c.path
            )));
        }
        self.apply(t, catalog, &plan.steps, &[], progress)
    }

    /// Switches a mod on or off. Switching off a helper that others need switches those off too when
    /// `cascade` is set; otherwise it fails with a conflict naming them.
    pub fn set_enabled(
        &self,
        t: Target,
        key: &str,
        enabled: bool,
        cascade: bool,
        disable_first: &[String],
    ) -> Result<Report> {
        let (roots, mut state) = self.prepare(t)?;
        let mut report = Report::default();
        let mut tx = Tx::begin(
            &self.dirs,
            &t.install.id,
            if enabled { "enable" } else { "disable" },
        )?;
        for k in disable_first {
            if let Some(mut m) = state.mods.get(k).cloned().filter(|m| m.enabled) {
                report
                    .changed_files
                    .extend(toggle(&mut tx, &roots, &mut m, false)?);
                state.mods.insert(k.clone(), m);
            }
        }
        let mut m = state
            .mods
            .get(key)
            .cloned()
            .ok_or_else(|| Error::NotFound(key.into()))?;
        if m.installer.is_some() {
            return Err(Error::Invalid(format!(
                "{} was put in place by its own installer and cannot be switched off; remove it instead",
                m.name
            )));
        }
        if enabled {
            // Helpers it needs come on too.
            for r in m.requires.clone() {
                if let Some(mut dep) = state.mods.get(&r).cloned().filter(|d| !d.enabled) {
                    check_enable_conflicts(&state, &dep)?;
                    report
                        .changed_files
                        .extend(toggle(&mut tx, &roots, &mut dep, true)?);
                    state.mods.insert(r.clone(), dep);
                }
            }
            check_enable_conflicts(&state, &m)?;
        } else {
            let dependents: Vec<String> = state
                .dependents(key)
                .iter()
                .filter(|d| d.enabled)
                .map(|d| d.key.clone())
                .collect();
            if !dependents.is_empty() && !cascade {
                let names: Vec<String> = dependents
                    .iter()
                    .filter_map(|k| state.mods.get(k).map(|m| m.name.clone()))
                    .collect();
                return Err(Error::Conflict(format!("needed by: {}", names.join(", "))));
            }
            for d in dependents {
                let mut dm = state.mods[&d].clone();
                report
                    .changed_files
                    .extend(toggle(&mut tx, &roots, &mut dm, false)?);
                state.mods.insert(d, dm);
            }
        }
        report
            .changed_files
            .extend(toggle(&mut tx, &roots, &mut m, enabled)?);
        state.mods.insert(key.into(), m);
        tx.commit(&state)?;
        report
            .done
            .push(format!("{}:{key}", if enabled { "on" } else { "off" }));
        Ok(report)
    }

    /// Updates to `version` (default: newest). The same call with an older version is "restore previous".
    pub fn update(
        &self,
        t: Target,
        catalog: &Catalog,
        key: &str,
        version: Option<&str>,
        progress: Progress,
    ) -> Result<Report> {
        let plan = self.plan_install(t, catalog, key, version)?;
        if let Some(why) = plan.blocked {
            return Err(Error::Invalid(why));
        }
        self.apply(t, catalog, &plan.steps, &[], progress)
    }

    /// The version to go back to: the newest one older than the installed one.
    pub fn previous_version(
        &self,
        t: Target,
        catalog: &Catalog,
        key: &str,
    ) -> Result<Option<String>> {
        let state = self.state(t)?;
        let Some(m) = state.mods.get(key) else {
            return Ok(None);
        };
        let Some(cm) = catalog.get(key) else {
            return Ok(None);
        };
        Ok(cm
            .entry
            .versions
            .iter()
            .filter(|v| compare_versions(&v.version, &m.version) == std::cmp::Ordering::Less)
            .filter(|v| v.available || library::get(&self.dirs, key, &v.version).is_some())
            .max_by(|a, b| compare_versions(&a.version, &b.version))
            .map(|v| v.version.clone()))
    }

    /// Removes a mod: only files that still match what aVIary put there; changed files go to backups.
    /// Files that were in the way are put back. Fails if other mods need it, unless `cascade`.
    pub fn uninstall(&self, t: Target, key: &str, cascade: bool) -> Result<Report> {
        let (roots, mut state) = self.prepare(t)?;
        let m = state
            .mods
            .get(key)
            .cloned()
            .ok_or_else(|| Error::NotFound(key.into()))?;
        let dependents: Vec<String> = state
            .dependents(key)
            .iter()
            .map(|d| d.key.clone())
            .collect();
        if !dependents.is_empty() && !cascade {
            let names: Vec<String> = dependents
                .iter()
                .filter_map(|k| state.mods.get(k).map(|m| m.name.clone()))
                .collect();
            return Err(Error::Conflict(format!("needed by: {}", names.join(", "))));
        }
        let mut report = Report::default();
        let mut tx = Tx::begin(&self.dirs, &t.install.id, "uninstall")?;
        let mut extra_dirs = vec![];
        for k in dependents.iter().chain(std::iter::once(&key.to_string())) {
            let mm = if k == key {
                m.clone()
            } else {
                state.mods[k].clone()
            };
            report.changed_files.extend(remove_files(
                &mut tx,
                &self.dirs,
                &mut state,
                &roots,
                &mm,
                &HashSet::new(),
            )?);
            restore_backups(&mut tx, &self.dirs, &mut state, &roots, k)?;
            for mut x in mm.extras.clone() {
                crate::ini::apply(&mut tx, &roots, &mut x.ini, false)?;
                extra_dirs.push(x.dir);
            }
            state.mods.remove(k);
            for l in state.lists.iter_mut() {
                l.mods.retain(|x| x != k);
            }
            state.pinned.remove(k);
            report.done.push(format!("uninstall:{k}"));
        }
        remove_empty_dirs(&mut tx, &mut state, &roots)?;
        if let Some(sm) = state.safe_mode.as_mut() {
            sm.ours.retain(|k| state.mods.contains_key(k));
        }
        tx.commit(&state)?;
        for d in extra_dirs {
            if let Err(e) = crate::extras::remove_extra_dir(&self.dirs, &d) {
                tracing::warn!("could not remove an extra's folder: {e}");
            }
        }
        Ok(report)
    }

    // ----- manually placed files -------------------------------------------------------------------

    /// Mod files in the build that aVIary did not put there: `.dll`/`.asi` in the mods folder and known
    /// loader names beside the exe. Nothing else is ever shown or touched.
    pub fn foreign(&self, t: Target) -> Result<Vec<ForeignFile>> {
        let state = self.state(t)?;
        let roots = t.roots();
        let ours: HashSet<String> = state
            .mods
            .values()
            .flat_map(|m| m.files.iter().map(|f| lower(&f.path)))
            .collect();
        let mut out = vec![];
        let mut consider = |tp: TokenPath, path: &Path| {
            let name = tp.file_name().to_string();
            let (base, enabled) = match name.strip_suffix(".off") {
                Some(b) => (
                    TokenPath {
                        root: tp.root,
                        rel: tp.rel.trim_end_matches(".off").to_string(),
                    },
                    b.is_empty(),
                ),
                None => (tp.clone(), true),
            };
            let enabled = enabled && !name.ends_with(".off");
            if ours.contains(&lower(&base)) {
                return;
            }
            let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            out.push(ForeignFile {
                path: base.to_string(),
                name: base.file_name().to_string(),
                enabled,
                size,
            });
        };
        let loadable = |n: &str| {
            let n = n.to_lowercase();
            let n = n.trim_end_matches(".off");
            n.ends_with(".dll") || n.ends_with(".asi")
        };
        if roots.mods.is_dir() {
            for e in walkdir::WalkDir::new(&roots.mods)
                .max_depth(2)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if e.file_type().is_file()
                    && loadable(&e.file_name().to_string_lossy())
                    && let Some(tp) = to_token(&roots, e.path())
                {
                    consider(tp, e.path());
                }
            }
        }
        if t.build.exe_files
            && let Ok(rd) = std::fs::read_dir(&roots.exe)
        {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_lowercase();
                let bare = n.trim_end_matches(".off");
                if PROXY_NAMES.contains(&bare) && e.path().is_file() {
                    consider(
                        TokenPath {
                            root: RootToken::Exe,
                            rel: e.file_name().to_string_lossy().to_string(),
                        },
                        &e.path(),
                    );
                }
            }
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        out.dedup_by(|a, b| a.path.eq_ignore_ascii_case(&b.path));
        Ok(out)
    }

    /// Switches a manually placed file on or off by renaming it to/from `.off`.
    pub fn set_foreign_enabled(&self, t: Target, path: &str, enabled: bool) -> Result<()> {
        let (roots, mut state) = self.prepare(t)?;
        let tp = TokenPath::parse(path)?;
        if state.owner_of(&tp).is_some() {
            return Err(Error::Invalid(format!(
                "{path} belongs to an installed mod"
            )));
        }
        let name = tp.file_name().to_lowercase();
        let allowed = (tp.root == RootToken::Mods
            && (name.ends_with(".dll") || name.ends_with(".asi")))
            || (tp.root == RootToken::Exe
                && t.build.exe_files
                && PROXY_NAMES.contains(&name.as_str()));
        if !allowed {
            return Err(Error::Invalid(format!(
                "{path} is not a mod file aVIary may touch"
            )));
        }
        let on = tp.resolve(&roots);
        let off = off_path(&on);
        let mut tx = Tx::begin(&self.dirs, &t.install.id, "foreign")?;
        if enabled && off.exists() && !on.exists() {
            tx.mv(&off, &on)?;
            state.foreign_disabled.retain(|p| lower(p) != lower(&tp));
        } else if !enabled && on.exists() && !off.exists() {
            tx.mv(&on, &off)?;
            if !state
                .foreign_disabled
                .iter()
                .any(|p| lower(p) == lower(&tp))
            {
                state.foreign_disabled.push(tp);
            }
        }
        tx.commit(&state)
    }

    // ----- safe mode --------------------------------------------------------------------------------

    /// "Play without mods": switches every mod off (ours and manually placed) and remembers which.
    pub fn safe_mode_on(&self, t: Target) -> Result<SafeMode> {
        let foreign = self.foreign(t)?;
        let (roots, mut state) = self.prepare(t)?;
        if let Some(sm) = &state.safe_mode {
            return Ok(sm.clone());
        }
        let mut sm = SafeMode {
            since: now(),
            ..Default::default()
        };
        let mut tx = Tx::begin(&self.dirs, &t.install.id, "safe_mode_on")?;
        let keys: Vec<String> = state
            .mods
            .values()
            .filter(|m| m.enabled)
            .map(|m| m.key.clone())
            .collect();
        for k in keys {
            let mut m = state.mods[&k].clone();
            toggle(&mut tx, &roots, &mut m, false)?;
            state.mods.insert(k.clone(), m);
            sm.ours.push(k);
        }
        for f in foreign.iter().filter(|f| f.enabled) {
            let tp = TokenPath::parse(&f.path)?;
            let on = tp.resolve(&roots);
            let off = off_path(&on);
            if on.exists() && !off.exists() {
                tx.mv(&on, &off)?;
                sm.foreign.push(tp);
            }
        }
        state.safe_mode = Some(sm.clone());
        tx.commit(&state)?;
        Ok(sm)
    }

    /// Switches back on what safe mode switched off.
    pub fn safe_mode_off(&self, t: Target) -> Result<()> {
        let (roots, mut state) = self.prepare(t)?;
        let Some(sm) = state.safe_mode.clone() else {
            return Ok(());
        };
        let mut tx = Tx::begin(&self.dirs, &t.install.id, "safe_mode_off")?;
        for k in &sm.ours {
            if let Some(mut m) = state.mods.get(k).cloned().filter(|m| !m.enabled) {
                toggle(&mut tx, &roots, &mut m, true)?;
                state.mods.insert(k.clone(), m);
            }
        }
        for tp in &sm.foreign {
            let on = tp.resolve(&roots);
            let off = off_path(&on);
            if off.exists() && !on.exists() {
                tx.mv(&off, &on)?;
            }
        }
        state.safe_mode = None;
        tx.commit(&state)
    }

    // ----- repair ----------------------------------------------------------------------------------

    /// Finishes or undoes an interrupted change, then compares the state with the disk.
    pub fn repair(&self, t: Target) -> Result<RepairReport> {
        let recovery = tx::recover(&self.dirs, &t.install.id)?;
        let state = self.state(t)?;
        let roots = t.roots();
        let roots_missing = !t.install.exe.is_file();
        let mut problems = vec![];
        if !roots_missing {
            for m in state.mods.values() {
                for f in &m.files {
                    let p = current_copy(&self.dirs, &state, &roots, m, f);
                    let kind = if !p.exists() {
                        Some(ProblemKind::Missing)
                    } else if m.keep_on_update.iter().any(|k| lower(k) == lower(&f.path)) {
                        None
                    } else if sha256_file(&p).ok().as_deref() != Some(f.sha256.as_str()) {
                        Some(ProblemKind::Changed)
                    } else {
                        None
                    };
                    if let Some(kind) = kind {
                        problems.push(Problem {
                            key: m.key.clone(),
                            name: m.name.clone(),
                            path: f.path.to_string(),
                            kind,
                        });
                    }
                }
            }
        }
        Ok(RepairReport {
            recovery,
            problems,
            roots_missing,
        })
    }

    /// Puts back missing files of a mod from the library (downloading again if needed).
    pub fn fix(
        &self,
        t: Target,
        catalog: &Catalog,
        key: &str,
        progress: Progress,
    ) -> Result<Report> {
        let (roots, mut state) = self.prepare(t)?;
        let m = state
            .mods
            .get(key)
            .cloned()
            .ok_or_else(|| Error::NotFound(key.into()))?;
        let item = match library::get(&self.dirs, key, &m.version) {
            Some(i) => i,
            None => {
                let cm = catalog
                    .get(key)
                    .ok_or_else(|| Error::NotFound(key.into()))?;
                let v = cm
                    .entry
                    .version(&m.version)
                    .ok_or_else(|| Error::NotFound(format!("{key} {}", m.version)))?;
                library::ensure(
                    self.http.as_ref(),
                    &self.dirs,
                    key,
                    &m.version,
                    &v.asset,
                    progress,
                )?
            }
        };
        let mut report = Report::default();
        let mut tx = Tx::begin(&self.dirs, &t.install.id, "fix")?;
        let mut updated = m.clone();
        for f in updated.files.iter_mut() {
            let p = current_copy(&self.dirs, &state, &roots, &m, f);
            if p.exists() {
                continue;
            }
            // A copy aVIary set aside by mistake as someone else's file (an earlier clash over a
            // shared name such as `ViceHook.dll`): it is this mod's own, so it goes back.
            let found = state.backups.iter().position(|b| {
                b.sha256 == f.sha256
                    && (lower(&b.original) == lower(&f.path)
                        || lower(&b.original) == format!("{}.off", lower(&f.path)))
            });
            if let Some(i) = found {
                let b = state.backups.remove(i);
                let src = self
                    .dirs
                    .backups()
                    .join(&state.install_id)
                    .join(b.stored.replace('/', std::path::MAIN_SEPARATOR_STR));
                if src.exists() {
                    tx.mv(&src, &p)?;
                    report.done.push(format!("restored:{}", f.path));
                    continue;
                }
            }
            if !f.from.is_empty() {
                let src = item.file(&f.from);
                if let Some(parent) = p.parent() {
                    for d in tx.mkdirs(parent)? {
                        if let Some(tp) = to_token(&roots, &d) {
                            state.created_dirs.push(tp);
                        }
                    }
                }
                tx.copy(&src, &p)?;
                f.sha256 = item
                    .meta
                    .file_hashes
                    .get(&f.from)
                    .cloned()
                    .unwrap_or_default();
                report.done.push(format!("restored:{}", f.path));
            }
        }
        state.mods.insert(key.into(), updated);
        tx.commit(&state)?;
        Ok(report)
    }

    // ----- mod lists ------------------------------------------------------------------------------

    /// The install's mod lists; the active one shows what is on now.
    pub fn lists(&self, t: Target) -> Result<crate::lists::ListsView> {
        Ok(crate::lists::view(&self.state(t)?))
    }

    /// Saves a list: `mods` given, or what is on right now. Changes no files.
    pub fn save_list(
        &self,
        t: Target,
        name: &str,
        mods: Option<Vec<String>>,
    ) -> Result<crate::lists::ListsView> {
        let name = crate::lists::check_name(name)?;
        let mut state = self.state(t)?; // no files change: fine while the game runs
        let mods = mods.unwrap_or_else(|| crate::lists::current(&state));
        Self::keep_active_list(&mut state);
        match state.lists.iter_mut().find(|l| l.name == name) {
            Some(l) => l.mods = mods,
            None => state.lists.push(crate::lists::ModList { name, mods }),
        }
        state.save(&self.dirs)?;
        Ok(crate::lists::view(&state))
    }

    pub fn rename_list(&self, t: Target, from: &str, to: &str) -> Result<crate::lists::ListsView> {
        let to = crate::lists::check_name(to)?;
        let mut state = self.state(t)?;
        Self::keep_active_list(&mut state);
        if state.lists.iter().any(|l| l.name == to) {
            return Err(Error::Conflict(format!(
                "there is already a list called {to}"
            )));
        }
        let l = state
            .lists
            .iter_mut()
            .find(|l| l.name == from)
            .ok_or_else(|| Error::NotFound(from.into()))?;
        l.name = to.clone();
        if crate::lists::active_name(&state) == from {
            state.active_list = Some(to);
        }
        state.save(&self.dirs)?;
        Ok(crate::lists::view(&state))
    }

    /// Deletes a list (not the active one; switch first). Mods stay installed.
    pub fn delete_list(&self, t: Target, name: &str) -> Result<crate::lists::ListsView> {
        let mut state = self.state(t)?;
        if crate::lists::active_name(&state) == name {
            return Err(Error::Invalid(
                "switch to another list before deleting this one".into(),
            ));
        }
        state.lists.retain(|l| l.name != name);
        state.save(&self.dirs)?;
        Ok(crate::lists::view(&state))
    }

    /// Keeps a mod at its version (no updates offered) or offers updates again. Changes no files.
    pub fn set_pinned(&self, t: Target, key: &str, pinned: bool) -> Result<()> {
        let mut state = self.state(t)?;
        if !state.mods.contains_key(key) {
            return Err(Error::NotFound(key.into()));
        }
        if pinned {
            state.pinned.insert(key.into());
        } else {
            state.pinned.remove(key);
        }
        state.save(&self.dirs)
    }

    /// Stores what is on now in the active list, so switching back restores it.
    fn keep_active_list(state: &mut InstallState) {
        let active = crate::lists::active_name(state);
        let now = crate::lists::current(state);
        match state.lists.iter_mut().find(|l| l.name == active) {
            Some(l) => l.mods = now,
            None => state.lists.insert(
                0,
                crate::lists::ModList {
                    name: active,
                    mods: now,
                },
            ),
        }
    }

    /// Switches to a list: its mods (and the helpers they need) on, every other switchable mod off.
    /// Mods in the list that are not installed are reported as `missing:<key>`.
    pub fn switch_list(&self, t: Target, name: &str) -> Result<Report> {
        let (roots, mut state) = self.prepare(t)?;
        if state.safe_mode.is_some() {
            return Err(Error::Invalid(
                "\"Play without mods\" is on; switch it off first".into(),
            ));
        }
        Self::keep_active_list(&mut state);
        let list = state
            .lists
            .iter()
            .find(|l| l.name == name)
            .cloned()
            .ok_or_else(|| Error::NotFound(name.into()))?;
        let mut report = Report::default();
        // What must be on: the list's mods and, recursively, what they need.
        let mut want: Vec<String> = vec![];
        let mut todo: Vec<String> = list.mods.clone();
        while let Some(k) = todo.pop() {
            if want.contains(&k) {
                continue;
            }
            match state.mods.get(&k) {
                Some(m) => {
                    todo.extend(m.requires.iter().cloned());
                    want.push(k);
                }
                None => report.done.push(format!("missing:{k}")),
            }
        }
        let mut tx = Tx::begin(&self.dirs, &t.install.id, "switch_list")?;
        let keys: Vec<String> = crate::lists::switchable(&state)
            .map(|m| m.key.clone())
            .collect();
        for k in keys.iter().filter(|k| !want.contains(k)) {
            let mut m = state.mods[k].clone();
            if m.enabled {
                report
                    .changed_files
                    .extend(toggle(&mut tx, &roots, &mut m, false)?);
                report.done.push(format!("off:{k}"));
                state.mods.insert(k.clone(), m);
            }
        }
        for k in &want {
            let mut m = state.mods[k].clone();
            if !m.enabled {
                check_enable_conflicts(&state, &m)?;
                report
                    .changed_files
                    .extend(toggle(&mut tx, &roots, &mut m, true)?);
                report.done.push(format!("on:{k}"));
                state.mods.insert(k.clone(), m);
            }
        }
        state.active_list = Some(name.to_string());
        tx.commit(&state)?;
        Ok(report)
    }

    /// One of a mod's programs, ready to start: only a file aVIary placed for that mod, while the
    /// mod is on, and only if it is still the exact file that was placed.
    pub fn program(&self, t: Target, key: &str, index: usize) -> Result<RunProgram> {
        let roots = self.check_roots(t)?;
        let state = self.state(t)?;
        let m = state
            .mods
            .get(key)
            .ok_or_else(|| Error::NotFound(key.into()))?;
        if !m.enabled {
            return Err(Error::Invalid(format!("{} is switched off", m.name)));
        }
        let p = m
            .programs
            .get(index)
            .ok_or_else(|| Error::NotFound(format!("program {index} of {key}")))?;
        let f = m
            .files
            .iter()
            .find(|f| f.path == p.path)
            .ok_or_else(|| Error::NotFound(p.path.to_string()))?;
        let path = p.path.resolve(&roots);
        if !crate::archive::is_program(&path.to_string_lossy()) || sha256_file(&path)? != f.sha256 {
            return Err(Error::Invalid(format!(
                "{} changed since aVIary placed it; repair or reinstall {} first",
                p.path, m.name
            )));
        }
        Ok(RunProgram { path, args: vec![] })
    }

    /// The installer of a mod that its own installer puts in place, from aVIary's checked library
    /// copy: to install (`uninstall` false, the version in the catalog) or to take it out.
    pub fn installer(
        &self,
        t: Target,
        catalog: &Catalog,
        key: &str,
        uninstall: bool,
    ) -> Result<RunProgram> {
        let state = self.state(t)?;
        let m = state
            .mods
            .get(key)
            .ok_or_else(|| Error::NotFound(key.into()))?;
        let rec = m
            .installer
            .as_ref()
            .ok_or_else(|| Error::Invalid(format!("{} has no installer", m.name)))?;
        let item = library::get(&self.dirs, key, &m.version)
            .ok_or_else(|| Error::NotFound(format!("the download of {} {}", m.name, m.version)))?;
        let path = item.file(&rec.file);
        let want = item
            .meta
            .file_hashes
            .get(&rec.file)
            .cloned()
            .unwrap_or_default();
        if !archive_is_program(&rec.file) || want.is_empty() || sha256_file(&path)? != want {
            return Err(Error::Invalid(format!(
                "the installer of {} is not the file aVIary checked",
                m.name
            )));
        }
        let args = if uninstall {
            rec.uninstall_args.clone()
        } else {
            catalog
                .get(key)
                .and_then(|cm| cm.entry.version(&m.version))
                .and_then(|v| v.installer.as_ref())
                .map(|i| i.install_args.clone())
                .unwrap_or_default()
        };
        Ok(RunProgram { path, args })
    }

    /// Where the "Play" button should point: the build's own launcher when known.
    pub fn play_target(&self, t: Target) -> Option<PathBuf> {
        let play = t.build.play.as_ref()?;
        let roots = t.roots();
        let p = crate::paths::expand_build_template(&play.path, &roots.exe, &roots.root);
        p.is_file().then_some(p)
    }
}

fn archive_is_program(p: &str) -> bool {
    crate::archive::is_program(p)
}

/// The targets a version will claim, known before download: claimed files and literal `to` paths.
fn claimed_targets(cm: &CatalogMod, version: &str, state: &InstallState) -> Vec<String> {
    let mut out: Vec<String> = cm
        .entry
        .claims
        .files
        .iter()
        .filter_map(|c| TokenPath::parse(c).ok())
        .map(|t| lower(&t))
        .collect();
    if let Some(v) = cm.entry.version(version) {
        for r in &v.install {
            if let Ok(tp) = TokenPath::parse(&r.to)
                && !tp.is_dir()
            {
                out.push(lower(&tp));
            }
        }
    }
    // A mod already installed also claims what it has on disk.
    if let Some(m) = state.mods.get(&cm.key) {
        out.extend(m.claims.iter().map(lower));
    }
    out.sort();
    out.dedup();
    out
}

fn check_enable_conflicts(state: &InstallState, m: &InstalledMod) -> Result<()> {
    let mine: HashSet<String> = m
        .claims
        .iter()
        .map(lower)
        .chain(m.files.iter().map(|f| lower(&f.path)))
        .collect();
    for other in state.mods.values().filter(|o| o.enabled && o.key != m.key) {
        let clash = other
            .claims
            .iter()
            .map(lower)
            .chain(other.files.iter().map(|f| lower(&f.path)))
            .find(|p| mine.contains(p));
        if let Some(p) = clash {
            return Err(Error::Conflict(format!(
                "{} and {} use the same file ({p})",
                m.name, other.name
            )));
        }
    }
    Ok(())
}

/// Where a mod's own copy of a file is now: the name itself while the mod is on; while it is off,
/// `.off`, or its parked copy when `.off` holds another mod's copy (or is missing and a parked one exists).
fn current_copy(
    dirs: &DataDirs,
    state: &InstallState,
    roots: &Roots,
    m: &InstalledMod,
    f: &FileRecord,
) -> PathBuf {
    let on = f.path.resolve(roots);
    if m.enabled {
        return on;
    }
    let off = off_path(&on);
    let parked = parked_path(dirs, &state.install_id, &m.key, &f.path);
    if parked.exists() || (off.exists() && off_taken_by_other(state, m, f, &off)) {
        parked
    } else {
        off
    }
}

/// Whether the `.off` file at `off` is another switched-off mod's copy rather than `m`'s.
fn off_taken_by_other(state: &InstallState, m: &InstalledMod, f: &FileRecord, off: &Path) -> bool {
    let others: Vec<&FileRecord> = state
        .mods
        .values()
        .filter(|o| o.key != m.key && !o.enabled)
        .flat_map(|o| o.files.iter())
        .filter(|g| lower(&g.path) == lower(&f.path))
        .collect();
    if others.is_empty() {
        return false;
    }
    let sha = sha256_file(off).ok();
    sha.as_deref() != Some(f.sha256.as_str())
}

/// Renames a mod's files to/from `.off`, checking each file's hash. Returns files left alone.
fn toggle(tx: &mut Tx, roots: &Roots, m: &mut InstalledMod, enable: bool) -> Result<Vec<String>> {
    let mut skipped = vec![];
    // A mod its own installer put in place cannot be switched; it stays as it is.
    if m.enabled == enable || m.installer.is_some() {
        return Ok(skipped);
    }
    if !enable {
        crate::ini::apply(tx, roots, &mut m.ini, false)?;
    }
    for f in &m.files {
        let on = f.path.resolve(roots);
        let off = off_path(&on);
        // When `.off` holds another mod's copy of the same file, this mod's copy is parked instead.
        let parked = tx.parked(&m.key, &f.path);
        let keep = m.keep_on_update.iter().any(|k| lower(k) == lower(&f.path));
        let ours = |p: &Path| -> Result<bool> { Ok(keep || sha256_file(p)? == f.sha256) };
        if enable {
            let from = if off.exists() && ours(&off)? {
                Some(off)
            } else if parked.exists() {
                Some(parked)
            } else {
                None
            };
            let Some(from) = from else {
                if !on.exists() {
                    skipped.push(f.path.to_string());
                }
                continue;
            };
            if !ours(&from)? || on.exists() {
                skipped.push(f.path.to_string());
                continue;
            }
            tx.mv(&from, &on)?;
        } else {
            if !on.exists() {
                if !off.exists() && !parked.exists() {
                    skipped.push(f.path.to_string());
                }
                continue;
            }
            let to = if off.exists() { parked } else { off };
            if !ours(&on)? || to.exists() {
                skipped.push(f.path.to_string());
                continue;
            }
            tx.mv(&on, &to)?;
        }
    }
    if enable {
        crate::ini::apply(tx, roots, &mut m.ini, true)?;
    }
    m.enabled = enable;
    Ok(skipped)
}

/// Removes a mod's files (into the trash), except `keep`. Files whose hash changed go to backups.
fn remove_files(
    tx: &mut Tx,
    dirs: &DataDirs,
    state: &mut InstallState,
    roots: &Roots,
    m: &InstalledMod,
    keep: &HashSet<String>,
) -> Result<Vec<String>> {
    let mut changed = vec![];
    let mut ini = m.ini.clone();
    crate::ini::apply(tx, roots, &mut ini, false)?;
    for f in &m.files {
        if keep.contains(&lower(&f.path)) {
            continue;
        }
        let on = f.path.resolve(roots);
        let rel = format!(
            "{}{}",
            if f.path.root == RootToken::Exe {
                "exe/"
            } else {
                "mods/"
            },
            f.path.rel
        );
        // A copy parked because `.off` was taken is only ever this mod's.
        let parked = tx.parked(&m.key, &f.path);
        if parked.exists() {
            tx.trash(&parked, &format!("parked/{rel}"))?;
            continue;
        }
        // Where this mod's file should be first, then the other name (a changed file that could not be
        // renamed) unless another mod holds that name and the file is not this mod's copy.
        let held_by_other = |p: &Path, at_on: bool| {
            let others: Vec<&FileRecord> = state
                .mods
                .values()
                .filter(|o| o.key != m.key && o.enabled == at_on)
                .flat_map(|o| o.files.iter())
                .filter(|g| lower(&g.path) == lower(&f.path))
                .collect();
            if others.is_empty() {
                return false;
            }
            // Ours only when it has our hash and no other owner's.
            let sha = sha256_file(p).ok();
            sha.as_deref() != Some(f.sha256.as_str())
                || others
                    .iter()
                    .any(|g| Some(g.sha256.as_str()) == sha.as_deref())
        };
        let candidates = if m.enabled {
            [(on.clone(), true), (off_path(&on), false)]
        } else {
            [(off_path(&on), false), (on.clone(), true)]
        };
        let Some(p) = candidates
            .into_iter()
            .find(|(p, at_on)| p.exists() && !held_by_other(p, *at_on))
            .map(|(p, _)| p)
        else {
            continue;
        };
        if sha256_file(&p)? == f.sha256 {
            tx.trash(&p, &rel)?;
        } else {
            let stored = format!("changed/{}/{}", tx.id(), rel);
            let dest = dirs
                .backups()
                .join(&state.install_id)
                .join(stored.replace('/', std::path::MAIN_SEPARATOR_STR));
            tx.mv(&p, &dest)?;
            changed.push(f.path.to_string());
        }
    }
    Ok(changed)
}

/// Puts back the files a mod's install moved aside.
fn restore_backups(
    tx: &mut Tx,
    dirs: &DataDirs,
    state: &mut InstallState,
    roots: &Roots,
    key: &str,
) -> Result<()> {
    let mine: Vec<BackupRecord> = state
        .backups
        .iter()
        .filter(|b| b.for_mod == key)
        .cloned()
        .collect();
    for b in mine {
        let src = dirs
            .backups()
            .join(&state.install_id)
            .join(b.stored.replace('/', std::path::MAIN_SEPARATOR_STR));
        let dst = b.original.resolve(roots);
        if src.exists() && !dst.exists() {
            if let Some(parent) = dst.parent() {
                tx.mkdirs(parent)?;
            }
            tx.mv(&src, &dst)?;
            state.backups.retain(|x| x != &b);
        }
    }
    Ok(())
}

/// Removes folders aVIary created that are now empty, deepest first.
fn remove_empty_dirs(tx: &mut Tx, state: &mut InstallState, roots: &Roots) -> Result<()> {
    let mut dirs = state.created_dirs.clone();
    dirs.sort_by_key(|d| {
        std::cmp::Reverse((
            d.root == RootToken::Mods,
            d.rel.matches('/').count(),
            d.rel.len(),
        ))
    });
    // Folders under {mods} before {mods} itself, and {mods} before folders under {exe} that contain it.
    dirs.sort_by_key(|d| std::cmp::Reverse(d.resolve(roots).components().count()));
    for d in dirs {
        let p = d.resolve(roots);
        if !p.exists() || tx.rmdir_if_empty(&p)? {
            state.created_dirs.retain(|x| x != &d);
        }
    }
    Ok(())
}

/// Copies one version's files into the build and returns its state record.
#[allow(clippy::too_many_arguments)]
fn deploy(
    tx: &mut Tx,
    dirs: &DataDirs,
    state: &mut InstallState,
    roots: &Roots,
    build: &BuildDef,
    cm: &CatalogMod,
    v: &ModVersion,
    item: &Item,
    enabled: bool,
    keep: &HashSet<String>,
    report: &mut Report,
) -> Result<InstalledMod> {
    if let Some(i) = &v.installer {
        if !item.file(&i.file).is_file() {
            return Err(Error::Invalid(format!(
                "the installer of {} is not in its download",
                cm.entry.name
            )));
        }
        let mut m = record(cm, v, enabled, vec![], vec![]);
        m.installer = Some(InstallerRecord {
            file: i.file.clone(),
            uninstall_args: i.uninstall_args.clone(),
            uninstall_help: i.uninstall_help.clone(),
        });
        // Only its installer knows what it changes: there is nothing to switch off.
        m.enabled = true;
        return Ok(m);
    }
    let (rules_used, mut claims): (Vec<_>, Vec<TokenPath>) = if v.install.is_empty() {
        let g = guess(&item.meta.entries);
        if g.uncertain {
            return Err(Error::Invalid(format!(
                "could not work out where the files of {} go",
                cm.entry.name
            )));
        }
        (
            g.rules,
            g.claims
                .iter()
                .filter_map(|c| TokenPath::parse(c).ok())
                .collect(),
        )
    } else {
        (v.install.clone(), vec![])
    };
    claims.extend(
        cm.entry
            .claims
            .files
            .iter()
            .filter_map(|c| TokenPath::parse(c).ok()),
    );
    let placements: Vec<Placement> = rules::plan(&rules_used, &item.meta.entries)?;
    if !build.exe_files && placements.iter().any(|p| p.to.root == RootToken::Exe) {
        return Err(Error::Invalid(format!(
            "{} needs files beside the game, which is not possible with {}",
            cm.entry.name, build.name
        )));
    }
    let mut files = vec![];
    for p in &placements {
        // Another installed mod may own this path while it is switched off (its file is `.off`); then the
        // name without `.off` is free. Two mods can never sit on the same name at the same time.
        let other_owners: Vec<&InstalledMod> = state
            .mods
            .values()
            .filter(|m| m.key != cm.key && m.files.iter().any(|f| lower(&f.path) == lower(&p.to)))
            .collect();
        if let Some(owner) = other_owners.iter().find(|o| o.enabled == enabled) {
            return Err(Error::Conflict(format!(
                "{} and {} use the same file ({})",
                cm.entry.name, owner.name, p.to
            )));
        }
        let owned_on = other_owners.iter().any(|o| o.enabled);
        let owned_off = other_owners.iter().any(|o| !o.enabled);
        let on = p.to.resolve(roots);
        let dst = if enabled {
            on.clone()
        } else if owned_off && off_path(&on).exists() {
            tx.parked(&cm.key, &p.to)
        } else {
            off_path(&on)
        };
        let hash = item
            .meta
            .file_hashes
            .get(&p.from)
            .cloned()
            .unwrap_or_default();
        let size = item
            .meta
            .entries
            .iter()
            .find(|e| e.path == p.from)
            .map(|e| e.size)
            .unwrap_or(0);

        if keep.contains(&lower(&p.to)) && (on.exists() || off_path(&on).exists()) {
            // A settings file kept from the previous version: leave it, record what is there.
            let existing = if on.exists() {
                on.clone()
            } else {
                off_path(&on)
            };
            files.push(FileRecord {
                path: p.to.clone(),
                from: p.from.clone(),
                sha256: sha256_file(&existing)?,
                size,
            });
            continue;
        }
        // Something already there that is not ours: set it aside, to be put back on uninstall.
        for (existing, owned) in [(on.clone(), owned_on), (off_path(&on), owned_off)] {
            if existing.exists() && !owned {
                let actual_rel = if existing == on {
                    p.to.clone()
                } else {
                    TokenPath {
                        root: p.to.root,
                        rel: format!("{}.off", p.to.rel),
                    }
                };
                let stored = format!(
                    "foreign/{}/{}{}",
                    tx.id(),
                    if p.to.root == RootToken::Exe {
                        "exe/"
                    } else {
                        "mods/"
                    },
                    actual_rel.rel
                );
                let sha = sha256_file(&existing)?;
                // A switched-off mod's own copy left under the name (an earlier clash over a shared
                // name): it goes to that mod's parked place, not to the backups.
                let parked_owner = other_owners
                    .iter()
                    .filter(|o| !o.enabled)
                    .find(|o| {
                        o.files
                            .iter()
                            .any(|g| lower(&g.path) == lower(&p.to) && g.sha256 == sha)
                            && !parked_path(dirs, &state.install_id, &o.key, &p.to).exists()
                    })
                    .map(|o| o.key.clone());
                if let Some(owner) = parked_owner {
                    tx.mv(&existing, &tx.parked(&owner, &p.to))?;
                    continue;
                }
                let dest = dirs
                    .backups()
                    .join(&state.install_id)
                    .join(stored.replace('/', std::path::MAIN_SEPARATOR_STR));
                tx.mv(&existing, &dest)?;
                state.backups.push(BackupRecord {
                    original: actual_rel.clone(),
                    stored,
                    sha256: sha,
                    for_mod: cm.key.clone(),
                });
                state.foreign_disabled.retain(|x| lower(x) != lower(&p.to));
                report.backed_up.push(actual_rel.to_string());
            }
        }
        if let Some(parent) = dst.parent() {
            for d in tx.mkdirs(parent)? {
                if let Some(tp) = to_token(roots, &d) {
                    state.created_dirs.push(tp);
                }
            }
        }
        tx.copy(&item.file(&p.from), &dst)?;
        files.push(FileRecord {
            path: p.to.clone(),
            from: p.from.clone(),
            sha256: hash,
            size,
        });
    }
    claims.sort();
    claims.dedup();
    let mut m = record(cm, v, enabled, files, claims);
    m.programs = v
        .launch
        .iter()
        .filter_map(|l| {
            m.files
                .iter()
                .find(|f| f.from.eq_ignore_ascii_case(&l.from))
                .map(|f| ProgramRecord {
                    label: l.label.clone(),
                    path: f.path.clone(),
                })
        })
        .collect();
    m.ini = v
        .ini
        .iter()
        .filter_map(|s| {
            Some(IniRecord {
                file: TokenPath::parse(&s.file).ok()?,
                section: s.section.clone(),
                key: s.key.clone(),
                value: s.value.clone(),
                previous: None,
                applied: false,
            })
        })
        .collect();
    if enabled {
        crate::ini::apply(tx, roots, &mut m.ini, true)?;
    }
    Ok(m)
}

/// The state record of a mod about to be placed (files and claims already worked out).
fn record(
    cm: &CatalogMod,
    v: &ModVersion,
    enabled: bool,
    files: Vec<FileRecord>,
    claims: Vec<TokenPath>,
) -> InstalledMod {
    let requires = cm
        .entry
        .requires
        .iter()
        .map(|r| r.id.clone())
        .collect::<Vec<_>>();
    let requires = requires
        .iter()
        .map(|id| {
            if cm.source_id == crate::catalog::OFFICIAL_ID {
                id.clone()
            } else {
                format!("{}/{id}", cm.source_id)
            }
        })
        .collect::<Vec<_>>();
    let mut how = BTreeMap::new();
    for lang in ["en", "nl"] {
        let s = localized(&cm.entry.how_to_use, lang);
        if !s.is_empty() {
            how.insert(lang.to_string(), s.to_string());
        }
    }
    InstalledMod {
        key: cm.key.clone(),
        id: cm.entry.id.clone(),
        name: cm.entry.name.clone(),
        source: cm.source_id.clone(),
        version: v.version.clone(),
        enabled,
        kind: cm.entry.kind,
        files,
        claims,
        requires,
        keep_on_update: v
            .keep_on_update
            .iter()
            .filter_map(|k| TokenPath::parse(k).ok())
            .collect(),
        installed_at: now(),
        how_to_use: how,
        programs: vec![],
        installer: None,
        ini: vec![],
        extras: vec![],
    }
}
