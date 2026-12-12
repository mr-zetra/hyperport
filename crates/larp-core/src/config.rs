//! Where the user's files live: each from its environment variable, else
//! `%APPDATA%\Zetra\Launcher\...` (outside the repository and outside the game directory).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::policy::{ensure_outside_game_dir, ensure_outside_repo};

#[derive(Debug, Default, Clone)]
pub struct Config {
    /// The user's read-only title directory (`HYPERPORT_GAME_DIR` / `LARP_GAME_DIR`).
    pub game_dir: Option<PathBuf>,
    /// Root for all derived data (`HYPERPORT_CACHE_DIR` / `LARP_CACHE_DIR`).
    pub cache_dir: PathBuf,
    /// Persistent local title storage and saves (`HYPERPORT_DATA_DIR` / `LARP_DATA_DIR`).
    pub data_dir: PathBuf,
    /// Configuration root (`HYPERPORT_CONFIG_DIR`).
    pub config_dir: PathBuf,
    /// Logs root (`HYPERPORT_LOGS_DIR` / `LARP_LOGS_DIR`).
    pub logs_dir: PathBuf,
    /// User mods root (`HYPERPORT_MODS_DIR` / `LARP_MODS_DIR`).
    pub mods_dir: PathBuf,
    /// Companion runtime DLLs root (`HYPERPORT_DLLS_DIR`).
    pub dlls_dir: PathBuf,
    /// Diagnostic reports root.
    pub reports_dir: PathBuf,
    /// Config and save backups root.
    pub backups_dir: PathBuf,
}

impl Config {
    /// Loads configuration from the environment, defaulting to `%APPDATA%\Zetra\Launcher\`.
    pub fn load() -> Result<Self> {
        let env_path = |keys: &[&str]| {
            keys.iter()
                .find_map(|k| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from))
        };
        let root = default_launcher_root()?;
        let game_dir = env_path(&["HYPERPORT_GAME_DIR", "LARP_GAME_DIR"]);
        let cache_dir = env_path(&["HYPERPORT_CACHE_DIR", "LARP_CACHE_DIR"])
            .unwrap_or_else(|| root.join("cache"));
        let data_dir = env_path(&["HYPERPORT_DATA_DIR", "LARP_DATA_DIR"])
            .unwrap_or_else(|| root.join("data"));
        let config_dir = env_path(&["HYPERPORT_CONFIG_DIR"])
            .unwrap_or_else(|| root.join("config"));
        let logs_dir = env_path(&["HYPERPORT_LOGS_DIR", "LARP_LOGS_DIR"])
            .unwrap_or_else(|| root.join("logs"));
        let mods_dir = env_path(&["HYPERPORT_MODS_DIR", "LARP_MODS_DIR"])
            .unwrap_or_else(|| root.join("mods"));
        let dlls_dir = env_path(&["HYPERPORT_DLLS_DIR"])
            .unwrap_or_else(|| root.join("dlls"));
        let reports_dir = root.join("reports");
        let backups_dir = root.join("backups");

        Ok(Config {
            game_dir,
            cache_dir,
            data_dir,
            config_dir,
            logs_dir,
            mods_dir,
            dlls_dir,
            reports_dir,
            backups_dir,
        })
    }

    /// Returns `<cache>/<sub>`, creating it after checking repository and game-dir isolation.
    pub fn cache_subdir(&self, sub: &str) -> Result<PathBuf> {
        subdir(&self.cache_dir, sub, self.game_dir.as_deref())
    }

    /// Returns `<data>/<sub>`, creating it after checking repository and game-dir isolation.
    pub fn data_subdir(&self, sub: &str) -> Result<PathBuf> {
        subdir(&self.data_dir, sub, self.game_dir.as_deref())
    }

    /// Returns `<logs>/<sub>`, creating it after checking repository and game-dir isolation.
    pub fn logs_subdir(&self, sub: &str) -> Result<PathBuf> {
        subdir(&self.logs_dir, sub, self.game_dir.as_deref())
    }

    /// Ensures the full `%APPDATA%\Zetra\Launcher\` directory structure exists.
    pub fn ensure_zetra_layout(&self) -> Result<()> {
        let dirs = [
            self.config_dir.clone(),
            self.data_dir.clone(),
            self.mods_dir.clone(),
            self.dlls_dir.clone(),
            self.reports_dir.clone(),
            self.backups_dir.clone(),
            self.cache_dir.join("shaders/translated"),
            self.cache_dir.join("shaders/replacement"),
            self.cache_dir.join("shaders/compiled"),
            self.cache_dir.join("pipelines/graphics"),
            self.cache_dir.join("pipelines/compute"),
            self.cache_dir.join("pipelines/raytracing"),
            self.cache_dir.join("pipelines/warmup"),
            self.cache_dir.join("graphics/textures"),
            self.cache_dir.join("graphics/geometry"),
            self.cache_dir.join("graphics/metadata"),
            self.cache_dir.join("assets/indexes"),
            self.cache_dir.join("assets/manifests"),
            self.cache_dir.join("runtime"),
            self.cache_dir.join("launcher"),
            self.cache_dir.join("downloads"),
            self.logs_dir.join("launcher"),
            self.logs_dir.join("runtime"),
            self.logs_dir.join("shader"),
            self.logs_dir.join("gpu"),
            self.logs_dir.join("crash"),
        ];
        if let Some(parent) = self.config_dir.parent() {
            for profile in ["auto", "low-memory", "balanced", "quality", "custom"] {
                let dir = parent.join("profiles").join(profile);
                ensure_outside_repo(&dir)?;
                ensure_outside_game_dir(&dir, self.game_dir.as_deref())?;
                std::fs::create_dir_all(&dir)
                    .with_context(|| format!("creating {}", dir.display()))?;
            }
            let temp = parent.join("temp");
            ensure_outside_repo(&temp)?;
            ensure_outside_game_dir(&temp, self.game_dir.as_deref())?;
            std::fs::create_dir_all(&temp)
                .with_context(|| format!("creating {}", temp.display()))?;
        }
        for dir in &dirs {
            ensure_outside_repo(dir)?;
            ensure_outside_game_dir(dir, self.game_dir.as_deref())?;
            std::fs::create_dir_all(dir)
                .with_context(|| format!("creating {}", dir.display()))?;
        }
        Ok(())
    }
}

fn subdir(root: &Path, sub: &str, game_dir: Option<&Path>) -> Result<PathBuf> {
    let dir = root.join(sub);
    ensure_outside_repo(&dir)?;
    ensure_outside_game_dir(&dir, game_dir)?;
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

/// `%APPDATA%\Zetra\Launcher` on Windows (respecting `HYPERPORT_HOME` / `ZETRA_LAUNCHER_HOME` overrides).
pub fn default_launcher_root() -> Result<PathBuf> {
    if let Some(home) = std::env::var_os("HYPERPORT_HOME")
        .or_else(|| std::env::var_os("ZETRA_LAUNCHER_HOME"))
        .filter(|v| !v.is_empty())
    {
        return Ok(PathBuf::from(home));
    }
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("LOCALAPPDATA"))
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .context("cannot determine %APPDATA%; set HYPERPORT_HOME or HYPERPORT_CACHE_DIR and HYPERPORT_DATA_DIR")?;
    Ok(base.join("Zetra").join("Launcher"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_root_ends_with_zetra_launcher() {
        // When HYPERPORT_HOME is unset, root lands under Zetra\Launcher.
        let root = default_launcher_root().unwrap();
        if std::env::var_os("HYPERPORT_HOME").is_none()
            && std::env::var_os("ZETRA_LAUNCHER_HOME").is_none()
        {
            assert_eq!(root.file_name().and_then(|n| n.to_str()), Some("Launcher"));
            assert_eq!(
                root.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()),
                Some("Zetra")
            );
        }
    }

    #[test]
    fn config_rejects_cache_inside_game_dir() {
        let game = std::env::temp_dir().join("hyperport-cfg-game-dir");
        let cfg = Config {
            game_dir: Some(game.clone()),
            cache_dir: game.join("cache"),
            data_dir: std::env::temp_dir().join("hyperport-cfg-data"),
            ..Config::default()
        };
        assert!(cfg.cache_subdir("shaders").is_err());
    }
}
