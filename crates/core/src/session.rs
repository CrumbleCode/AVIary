//! Everything a front end needs in one place: the config, the engine and the catalog. Shared by
//! `aviary-cli` and the desktop app so both behave the same.

use std::path::PathBuf;
use std::sync::Arc;

use crate::catalog::{self, Catalog, default_builds};
use crate::config::{AppConfig, Install, Origin};
use crate::detect::{self, Detected};
use crate::engine::{Engine, ProcessProbe, SystemProbe, Target};
use crate::error::{Error, Result};
use crate::model::BuildDef;
use crate::net::{Http, Net};
use crate::paths::{DataDirs, data_home};

pub struct Session {
    pub dirs: DataDirs,
    pub config: AppConfig,
    pub engine: Engine,
}

impl Session {
    /// Opens AVIary's data folder (`AVIARY_HOME` or `%LOCALAPPDATA%\aviary`).
    pub fn open() -> Result<Self> {
        Self::open_at(data_home(), Arc::new(Net::new()?), Arc::new(SystemProbe))
    }

    pub fn open_at(
        home: PathBuf,
        http: Arc<dyn Http>,
        probe: Arc<dyn ProcessProbe>,
    ) -> Result<Self> {
        let dirs = DataDirs::new(home);
        let config = AppConfig::load(&dirs.config_file())?;
        let engine = Engine::new(dirs.clone(), http, probe);
        Ok(Self {
            dirs,
            config,
            engine,
        })
    }

    pub fn save(&self) -> Result<()> {
        self.config.save(&self.dirs.config_file())
    }

    /// Loads every source. Never fails: problems are listed in the catalog.
    pub fn catalog(&self) -> Catalog {
        let build = self.config.active_install().map(|i| i.build_id.clone());
        catalog::load(
            self.engine.http.as_ref(),
            &self.dirs,
            &self.config,
            build.as_deref(),
        )
    }

    /// Build definitions without going online (cached index, else built-in).
    pub fn builds_offline(&self) -> Vec<BuildDef> {
        let cached = self.dirs.cache().join("official-index.json");
        if let Ok(bytes) = std::fs::read(cached)
            && let Ok(index) = serde_json::from_slice::<crate::model::Index>(&bytes)
            && !index.builds.is_empty()
        {
            let mut b = default_builds();
            for nb in index.builds {
                match b.iter_mut().find(|x| x.id == nb.id) {
                    Some(x) => *x = nb,
                    None => b.push(nb),
                }
            }
            return b;
        }
        default_builds()
    }

    pub fn install(&self, id: Option<&str>) -> Result<&Install> {
        match id {
            Some(id) => self
                .config
                .installs
                .iter()
                .find(|i| i.id == id || i.label.eq_ignore_ascii_case(id)),
            None => self.config.active_install(),
        }
        .ok_or_else(|| Error::NotFound("no game chosen yet".into()))
    }

    /// Resolves an install and its build definition.
    pub fn target<'a>(&'a self, builds: &'a [BuildDef], id: Option<&str>) -> Result<Target<'a>> {
        let install = self.install(id)?;
        let build = builds
            .iter()
            .find(|b| b.id == install.build_id)
            .ok_or_else(|| Error::NotFound(format!("unknown build '{}'", install.build_id)))?;
        Ok(Target { install, build })
    }

    /// Adds a detected build as an install and returns its id.
    pub fn add_detected(
        &mut self,
        d: &Detected,
        origin: Origin,
        mods_dir: Option<PathBuf>,
        version: Option<String>,
    ) -> String {
        let install = Install {
            id: Install::id_for(&d.exe),
            build_id: d.build_id.clone(),
            exe: d.exe.clone(),
            label: d.label.clone(),
            origin,
            mods_dir,
            version,
        };
        self.config.upsert_install(install)
    }

    /// Imports the builds Americas Launcher set up. Returns the ids added; makes the launcher's preferred
    /// build active. Takes the launcher's language when AVIary has none yet.
    pub fn import_americas(&mut self) -> Result<Vec<String>> {
        let imp = crate::americas::detect()
            .ok_or_else(|| Error::NotFound("Americas Launcher settings".into()))?;
        let builds = self.builds_offline();
        let mut ids = vec![];
        let mut preferred = None;
        for c in &imp.candidates {
            let Some(b) = builds.iter().find(|b| b.id == c.build_id) else {
                continue;
            };
            let label = format!("{} (Americas Launcher)", c.label);
            let d = Detected {
                build_id: c.build_id.clone(),
                build_name: b.name.clone(),
                exe: c.exe.clone(),
                label,
                has_mods_dir: false,
            };
            let id = self.add_detected(
                &d,
                Origin::AmericasLauncher,
                c.mods_dir.clone(),
                c.version.clone(),
            );
            if c.preferred && preferred.is_none() {
                preferred = Some(id.clone());
            }
            ids.push(id);
        }
        if let Some(p) = preferred.or_else(|| ids.first().cloned()) {
            self.config.active = Some(p);
        }
        if self.config.language.is_none()
            && let Some(l) = imp.language.filter(|l| l == "nl" || l == "en")
        {
            self.config.language = Some(l);
        }
        self.config.americas_import = Some(crate::config::ImportChoice::Imported);
        Ok(ids)
    }

    /// Finds builds in a folder the user picked.
    pub fn resolve_folder(&self, folder: &std::path::Path) -> Vec<Detected> {
        detect::resolve_folder(folder, &self.builds_offline())
    }

    /// Removes an install from AVIary (its mods stay in the game unless removed first).
    pub fn remove_install(&mut self, id: &str) -> Result<()> {
        self.config.installs.retain(|i| i.id != id);
        if self.config.active.as_deref() == Some(id) {
            self.config.active = self.config.installs.first().map(|i| i.id.clone());
        }
        crate::state::forget(&self.dirs, id)
    }
}
