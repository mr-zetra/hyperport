use std::{
    env, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::settings::{self, DEFAULT, SETTINGS};

pub const GAME_EXE: &str = "game_scarlett_master.exe";
pub const THEME_TOKENS: &[&str] = &[
    "bg",
    "bg-elevated",
    "surface",
    "surface-hover",
    "border",
    "border-strong",
    "fg",
    "fg-muted",
    "fg-subtle",
    "accent",
    "accent-fg",
    "ok",
    "warn",
    "danger",
];

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Paths {
    pub game_dir: PathBuf,
    pub larp_exe: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub bindings: PathBuf,
    pub shader_replace: PathBuf,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LaunchOptions {
    pub console: String,
    pub resolution: String,
    pub skip_intro: bool,
    pub stream_budget: Option<u64>,
    pub card_budget: Option<u64>,
    pub kept_mips_mb: Option<u64>,
    pub ultimate_edition: bool,
    pub vice_city_pack: bool,
    pub dlss_preset: String,
    pub dlss_int8: String,
    pub rt: String,
    pub mip_bias: Option<f32>,
    pub subrender_workers: u8,
    pub lazy_pipelines: bool,
    pub perf_overlay: bool,
    pub hide_pipeline_banner: bool,
    pub auto_minimize: bool,
    pub game_language: String,
    pub ultrawide: bool,
    #[serde(default = "default_true")]
    pub allow_tearing: bool,
    pub vsync: bool,
    pub async_compute: bool,
    #[serde(default)]
    pub steadier_sound: bool,
    pub weather_fix: bool,
    /// Restore missing rainfall during free roam.
    #[serde(default)]
    pub rain_fix: bool,
    #[serde(default = "default_ps_input")]
    pub ps_input: String,
    pub ds_triggers: bool,
    pub ds_trigger_strength: String,
    pub ds_lightbar: String,
    pub ds_haptics: bool,
    pub dstorage_cache_gb: Option<u64>,
    pub use_mfg_unlocker: bool,
    pub mfg_unlocker: PathBuf,
    #[serde(default = "default_virtual_memory")]
    pub virtual_memory: String,
    #[serde(default = "default_shader_prep_mode")]
    pub shader_prep_mode: String,
    #[serde(default = "default_resizable_bar")]
    pub resizable_bar: String,
    #[serde(default = "default_true")]
    pub dstorage_nvme: bool,
    #[serde(default = "default_true")]
    pub submit_ahead: bool,
    #[serde(default = "default_true")]
    pub gpu_crash_auto: bool,
    #[serde(default)]
    pub gpu_crash_diagnostics: bool,
    #[serde(default = "default_true")]
    pub discord_rpc: bool,
    #[serde(default)]
    pub discord_app_id: String,
}

fn default_shader_prep_mode() -> String {
    "balanced".into()
}

fn default_ps_input() -> String {
    "auto".into()
}

fn default_virtual_memory() -> String {
    "auto".into()
}

fn default_resizable_bar() -> String {
    "off".into()
}

fn default_true() -> bool {
    true
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            console: "series-x".into(),
            resolution: DEFAULT.into(),
            skip_intro: true,
            stream_budget: None,
            card_budget: None,
            kept_mips_mb: None,
            ultimate_edition: false,
            vice_city_pack: false,
            dlss_preset: DEFAULT.into(),
            dlss_int8: "off".into(),
            rt: "hardware".into(),
            mip_bias: None,
            subrender_workers: 0,
            lazy_pipelines: false,
            perf_overlay: false,
            hide_pipeline_banner: false,
            auto_minimize: true,
            game_language: "auto".into(),
            ultrawide: false,
            allow_tearing: true,
            vsync: false,
            async_compute: true,
            steadier_sound: false,
            weather_fix: false,
            rain_fix: false,
            ps_input: default_ps_input(),
            ds_triggers: true,
            ds_trigger_strength: "strong".into(),
            ds_lightbar: "dynamic".into(),
            ds_haptics: true,
            dstorage_cache_gb: None,
            use_mfg_unlocker: true,
            mfg_unlocker: PathBuf::new(),
            virtual_memory: default_virtual_memory(),
            shader_prep_mode: default_shader_prep_mode(),
            resizable_bar: default_resizable_bar(),
            dstorage_nvme: true,
            submit_ahead: true,
            gpu_crash_auto: true,
            gpu_crash_diagnostics: false,
            discord_rpc: true,
            discord_app_id: String::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Theme {
    pub preset: String,
    pub colors: settings::Values,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            preset: "zetra-green".into(),
            colors: Default::default(),
        }
    }
}

/// Use the Windows display language, which may differ from the regional format.
pub fn system_language() -> Option<String> {
    #[cfg(windows)]
    {
        use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
        let mut name = [0u16; 85];
        // SAFETY: the default sort ID is zero. The binding supplies the buffer length.
        let n = unsafe { LCIDToLocaleName(u32::from(GetUserDefaultUILanguage()), Some(&mut name), 0) };
        if n > 1 {
            return String::from_utf16(&name[..n as usize - 1]).ok();
        }
    }
    None
}

fn default_language() -> String {
    "auto".into()
}

fn default_update_channel() -> String {
    "stable".into()
}

fn default_server_env() -> String {
    "main".into()
}

fn default_server_url() -> String {
    String::new()
}

fn default_audio_volume() -> f32 {
    0.55
}

fn default_sfx_volume() -> f32 {
    0.90
}

fn default_music_volume() -> f32 {
    0.65
}

fn default_music_preset() -> String {
    "emerald".into()
}

pub const SUPPORTED_LANGUAGES: &[&str] = &[
    "auto", "ar", "en", "zh-CN", "zh-TW", "es", "pt-BR", "fr", "de", "ru", "it", "pl", "tr", "ko",
];

pub const SUPPORTED_GAME_LANGUAGES: &[&str] = &[
    "auto", "en-US", "fr-FR", "de-DE", "it-IT", "es-ES", "es-MX", "pt-BR", "pt-PT", "ru-RU",
    "pl-PL", "ko-KR", "zh-CN", "zh-TW",
];

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub paths: Paths,
    pub launch: LaunchOptions,
    pub theme: Theme,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default = "default_update_channel")]
    pub update_channel: String,
    #[serde(default = "default_server_env")]
    pub server_env: String,
    #[serde(default = "default_server_url")]
    pub server_url: String,
    #[serde(default = "default_true")]
    pub telemetry_opt_in: bool,
    #[serde(default)]
    pub migrated_v020_main: bool,
    #[serde(default)]
    pub migrated_v050_fps60: bool,
    #[serde(default)]
    pub migrated_v051_fps60: bool,
    #[serde(default)]
    pub prepared_runtime_stamp: String,
    #[serde(default)]
    pub auto_setup_done: bool,
    #[serde(default = "default_true")]
    pub sfx_enabled: bool,
    #[serde(default)]
    pub music_enabled: bool,
    #[serde(default = "default_audio_volume")]
    pub audio_volume: f32,
    #[serde(default = "default_sfx_volume")]
    pub sfx_volume: f32,
    #[serde(default = "default_music_volume")]
    pub music_volume: f32,
    #[serde(default = "default_music_preset")]
    pub music_preset: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            paths: Paths::default(),
            launch: LaunchOptions::default(),
            theme: Theme::default(),
            language: default_language(),
            update_channel: default_update_channel(),
            server_env: default_server_env(),
            server_url: default_server_url(),
            telemetry_opt_in: true,
            migrated_v020_main: true,
            migrated_v050_fps60: true,
            migrated_v051_fps60: true,
            prepared_runtime_stamp: String::new(),
            auto_setup_done: false,
            sfx_enabled: true,
            music_enabled: false,
            audio_volume: default_audio_volume(),
            sfx_volume: default_sfx_volume(),
            music_volume: default_music_volume(),
            music_preset: default_music_preset(),
        }
    }
}

impl Config {
    pub fn initial(base: &Path) -> Self {
        let from_env = |key| {
            env::var_os(key)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let cwd = env::current_dir().ok();
        let launcher = env::current_exe().ok();
        let beside = launcher.as_deref().and_then(Path::parent);
        let game_dir = from_env("HYPERPORT_GAME_DIR")
            .or_else(|| from_env("LARP_GAME_DIR"))
            .unwrap_or_default();
        let larp_exe = [beside, cwd.as_deref(), Some(game_dir.as_path())]
            .into_iter()
            .flatten()
            .filter(|dir| !dir.as_os_str().is_empty())
            .flat_map(|dir| {
                [
                    dir.join("Hyperport.exe"),
                    dir.join("bin").join("Hyperport.exe"),
                    dir.join("vodka.exe"),
                    dir.join("larp.exe"),
                ]
            })
            .find(|file| file.is_file())
            .unwrap_or_default();
        let bindings = from_env("HYPERPORT_MNK_BINDINGS")
            .or_else(|| from_env("LARP_MNK_BINDINGS"))
            .unwrap_or_else(|| base.join("config").join("bindings.ini"));
        let data_dir = from_env("HYPERPORT_DATA_DIR")
            .or_else(|| from_env("LARP_DATA_DIR"))
            .unwrap_or_else(|| base.join("data"));
        Self {
            paths: Paths {
                game_dir,
                larp_exe,
                data_dir,
                bindings,
                cache_dir: from_env("HYPERPORT_CACHE_DIR")
                    .or_else(|| from_env("LARP_CACHE_DIR"))
                    .unwrap_or_else(|| base.join("cache")),
                shader_replace: from_env("HYPERPORT_SHADER_REPLACE")
                    .or_else(|| from_env("LARP_SHADER_REPLACE"))
                    .unwrap_or_else(|| {
                        beside
                            .as_deref()
                            .map(|d| d.join("shader-replace"))
                            .filter(|p| p.is_dir())
                            .unwrap_or_default()
                    }),
            },
            ..Self::default()
        }
    }

    pub fn load(base: &Path) -> Result<Self> {
        let path = base.join("launcher-config.json");
        match fs::read(&path) {
            Ok(bytes) => {
                let mut config: Self = serde_json::from_slice(&bytes)
                    .with_context(|| format!("Reading {}", path.display()))?;
                let beside = env::current_exe()
                    .ok()
                    .and_then(|exe| exe.parent().map(Path::to_owned));
                let mut dirty = migrate_core_exe(&mut config.paths, beside.as_deref());
                if resolve_default_shader_replace(&mut config.paths, beside.as_deref()) {
                    dirty = true;
                }
                let workers = config.launch.subrender_workers;
                if workers != 0 && !(5..=8).contains(&workers) {
                    config.launch.subrender_workers = workers.clamp(5, 8);
                    dirty = true;
                }
                if config.launch.rt != "hardware" {
                    config.launch.rt = "hardware".into();
                    dirty = true;
                }
                if !SUPPORTED_LANGUAGES.contains(&config.language.as_str()) {
                    config.language = default_language();
                    dirty = true;
                }
                if !SUPPORTED_GAME_LANGUAGES.contains(&config.launch.game_language.as_str()) {
                    config.launch.game_language = "auto".into();
                    dirty = true;
                }
                if !matches!(
                    config.launch.virtual_memory.as_str(),
                    "auto" | "balanced" | "high"
                ) {
                    config.launch.virtual_memory = default_virtual_memory();
                    dirty = true;
                }
                if !matches!(config.update_channel.as_str(), "stable" | "rc") {
                    config.update_channel = default_update_channel();
                    dirty = true;
                }
                if !matches!(config.server_env.as_str(), "main" | "testing") {
                    config.server_env = default_server_env();
                    dirty = true;
                }
                if !config.migrated_v020_main {
                    config.server_env = default_server_env();
                    config.update_channel = default_update_channel();
                    config.migrated_v020_main = true;
                    dirty = true;
                }
                let trimmed_url = config.server_url.trim().to_owned();
                if trimmed_url != config.server_url {
                    config.server_url = trimmed_url;
                    dirty = true;
                }
                if !config.audio_volume.is_finite() || !(0.0..=1.0).contains(&config.audio_volume) {
                    config.audio_volume = default_audio_volume();
                    dirty = true;
                }
                if dirty {
                    let _ = config.save(base);
                }
                Ok(config)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::initial(base)),
            Err(error) => Err(error).with_context(|| format!("Opening {}", path.display())),
        }
    }

    pub fn save(&self, base: &Path) -> Result<()> {
        self.validate()?;
        let mut bytes = serde_json::to_vec_pretty(self)?;
        bytes.push(b'\n');
        settings::atomic_write(&base.join("launcher-config.json"), &bytes)
    }

    pub fn validate(&self) -> Result<()> {
        let options = &self.launch;
        ensure!(
            matches!(options.console.as_str(), "series-x" | "series-s"),
            "Choose a console"
        );
        ensure!(
            options.resolution == DEFAULT
                || SETTINGS.iter().any(|def| {
                    def.key == "resolution"
                        && def
                            .choices
                            .iter()
                            .any(|choice| choice.text == options.resolution)
                }),
            "Choose a supported resolution"
        );
        ensure!(
            matches!(
                options.dlss_preset.as_str(),
                "default" | "M" | "L" | "K" | "J" | "E" | "D" | "C" | "B" | "A"
            ),
            "Choose a supported DLSS preset"
        );
        ensure!(
            matches!(
                options.dlss_int8.as_str(),
                "off"
                    | "auto-precision"
                    | "auto-performance"
                    | "m-int8"
                    | "m-perf"
                    | "l-int8"
                    | "l-perf"
            ),
            "Choose a supported DLSS INT8 mode"
        );
        ensure!(
            matches!(options.rt.as_str(), "hardware" | "off"),
            "Choose a ray tracing mode"
        );
        ensure!(
            matches!(
                options.virtual_memory.as_str(),
                "auto" | "balanced" | "high"
            ),
            "Choose a valid Virtual Memory allocation mode"
        );
        ensure!(
            matches!(self.update_channel.as_str(), "stable" | "rc"),
            "Choose a valid update channel"
        );
        ensure!(
            matches!(self.server_env.as_str(), "main" | "testing"),
            "Choose Main or Testing server channel"
        );
        let url_trimmed = self.server_url.trim();
        ensure!(
            url_trimmed.is_empty()
                || ((url_trimmed.starts_with("http://") || url_trimmed.starts_with("https://"))
                    && !url_trimmed.chars().any(char::is_whitespace)),
            "Server URL must start with http:// or https:// without spaces"
        );
        ensure!(
            SUPPORTED_LANGUAGES.contains(&self.language.as_str()),
            "Choose a supported launcher language"
        );
        ensure!(
            SUPPORTED_GAME_LANGUAGES.contains(&options.game_language.as_str()),
            "Choose a supported game language"
        );
        ensure!(
            options.mip_bias.is_none_or(f32::is_finite),
            "Mip bias must be a finite number"
        );
        ensure!(
            matches!(options.subrender_workers, 0 | 5..=8),
            "Choose Auto to match your CPU or select 5 to 8 rendering threads."
        );
        for (label, value) in [
            ("Stream budget", options.stream_budget),
            ("Card budget", options.card_budget),
        ] {
            ensure!(
                value.is_none_or(|amount| (1..=(u64::MAX >> 20)).contains(&amount)),
                "{label} must be a positive number of MB"
            );
        }
        ensure!(
            options
                .dstorage_cache_gb
                .is_none_or(|amount| amount <= (u64::MAX >> 30)),
            "DirectStorage cache cap is too large"
        );
        ensure!(
            matches!(
                self.theme.preset.as_str(),
                "zetra-green" | "ember" | "obsidian" | "paper" | "zinc" | "chalk"
            ),
            "Unknown theme"
        );
        for (key, value) in &self.theme.colors {
            let digits = value.strip_prefix('#').unwrap_or("");
            ensure!(
                THEME_TOKENS.contains(&key.as_str())
                    && digits.len() == 6
                    && digits.bytes().all(|digit| digit.is_ascii_hexdigit()),
                "Invalid theme color {key}"
            );
        }
        Ok(())
    }
}

pub fn absolute(path: &Path) -> Result<PathBuf> {
    ensure!(path.is_absolute(), "Choose an absolute path");
    // Keep the user-facing Windows path syntax for arguments and environment variables.
    Ok(path.to_owned())
}

fn is_in_source_tree(path: &Path) -> bool {
    path.ancestors().any(|dir| dir.join(".larp-root").is_file())
}

pub fn writable_dir(path: &Path) -> Result<PathBuf> {
    let path = absolute(path)?;
    let parent = path
        .ancestors()
        .find(|dir| dir.exists())
        .context("This drive does not exist")?;
    let resolved = parent.canonicalize()?;
    ensure!(resolved.is_dir(), "{} is a file", parent.display());
    ensure!(
        !is_in_source_tree(&resolved),
        "Choose a folder outside the Hyperport source tree"
    );
    Ok(path)
}

pub fn data_dir(path: &Path) -> Result<PathBuf> {
    let dir = writable_dir(path)?;
    writable_dir(&dir.join("7952987A"))?;
    Ok(dir)
}

pub fn is_launcher_exe(path: &Path) -> bool {
    let by_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| {
            n.eq_ignore_ascii_case("HyperportLauncher.exe")
                || n.eq_ignore_ascii_case("vodka-launcher.exe")
                || n.eq_ignore_ascii_case("larp-launcher.exe")
        });
    if by_name {
        return true;
    }
    if let (Ok(given), Ok(current)) = (path.canonicalize(), std::env::current_exe().and_then(|p| p.canonicalize())) {
        return given == current;
    }
    false
}

/// Automatically select the bundled `shader-replace` directory next to the
/// launcher or runtime executable when unset, missing, or pointing at an older install folder.
pub fn resolve_default_shader_replace(paths: &mut Paths, beside: Option<&Path>) -> bool {
    let preferred = [
        beside.map(|d| d.join("shader-replace")),
        paths.larp_exe.parent().map(|d| d.join("shader-replace")),
    ]
    .into_iter()
    .flatten()
    .find(|p| p.is_dir());

    let points_to_bundled = paths.shader_replace.as_os_str().is_empty()
        || !paths.shader_replace.is_dir()
        || paths
            .shader_replace
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("shader-replace"));

    if let Some(found) = preferred
        && points_to_bundled
        && paths.shader_replace != found
    {
        paths.shader_replace = found;
        return true;
    }
    false
}

pub fn has_game_directory_markers(dir: &Path) -> bool {
    dir.join("MicrosoftGame.config").is_file()
        || dir.join("appdata0.rpf").is_file()
        || dir
            .join("data")
            .join("ttdb")
            .join("graphics")
            .join("ttdb_graphics.ttpf")
            .is_file()
}

pub fn validate_path(key: &str, path: &Path) -> Result<()> {
    match key {
        "gameDir" => {
            let dir = absolute(path)?;
            ensure!(
                dir.is_dir() && dir.join(GAME_EXE).is_file(),
                "Select your console package directory containing {GAME_EXE}"
            );
            ensure!(
                has_game_directory_markers(&dir),
                "{GAME_EXE} must be inside your console package directory (missing MicrosoftGame.config and game data files)"
            );
        }
        "larpExe" => {
            ensure!(
                absolute(path)?.is_file()
                    && path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe")),
                "Select the Hyperport runtime executable (Hyperport.exe)"
            );
            ensure!(
                !is_launcher_exe(path),
                "That is the launcher itself (HyperportLauncher.exe). Select Hyperport.exe instead."
            );
        }
        "dataDir" => {
            data_dir(path)?;
        }
        "cacheDir" => {
            writable_dir(path)?;
        }
        "shaderReplace" => {
            ensure!(
                path.as_os_str().is_empty() || absolute(path)?.is_dir(),
                "Select a shader replacement folder"
            );
        }
        "bindings" | "mfgUnlocker" => {
            let ext = if key == "bindings" { "ini" } else { "dll" };
            ensure!(
                path.as_os_str().is_empty()
                    || (absolute(path)?.is_file()
                        && path
                            .extension()
                            .is_some_and(|given| given.eq_ignore_ascii_case(ext))),
                "Select an existing .{ext} file"
            );
        }
        _ => anyhow::bail!("Unknown path field"),
    }
    Ok(())
}

pub fn migrate_core_exe(paths: &mut Paths, beside: Option<&Path>) -> bool {
    // Always bind to the sibling Hyperport.exe in the launcher's own folder so
    // copying or moving the build never checks runtimes in a stale folder.
    if let Some(dir) = beside {
        let beside_runtime = dir.join("Hyperport.exe");
        if beside_runtime.is_file() && paths.larp_exe != beside_runtime {
            paths.larp_exe = beside_runtime;
            return true;
        }
    }
    let is_legacy_name = paths
        .larp_exe
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("larp.exe") || n.eq_ignore_ascii_case("vodka.exe"));
    if is_legacy_name
        && let Some(parent) = paths.larp_exe.parent()
    {
        let sibling = parent.join("Hyperport.exe");
        if sibling.is_file() {
            paths.larp_exe = sibling;
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dlss_int8_defaults_to_off_and_validates_modes() {
        let mut config: Config =
            serde_json::from_str(r#"{"launch": {"dlssPreset": "K"}}"#).unwrap();
        assert_eq!(config.launch.dlss_int8, "off");
        for mode in [
            "off",
            "auto-precision",
            "auto-performance",
            "m-int8",
            "m-perf",
            "l-int8",
            "l-perf",
        ] {
            config.launch.dlss_int8 = mode.into();
            config.validate().unwrap();
        }
        config.launch.dlss_int8 = "unsupported".into();
        assert_eq!(
            config.validate().unwrap_err().to_string(),
            "Choose a supported DLSS INT8 mode"
        );
    }

    #[test]
    fn launcher_language_follows_windows_unless_explicitly_chosen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("launcher-config.json");
        for (json, expected) in [
            ("{}", "auto"),
            (r#"{"language":"en"}"#, "en"),
            (r#"{"language":"ar"}"#, "ar"),
            (r#"{"language":"unknown"}"#, "auto"),
        ] {
            fs::write(&path, json).unwrap();
            let config = Config::load(dir.path()).unwrap();
            assert_eq!(config.language, expected);
            assert_eq!(config.launch.game_language, "auto");
            config.validate().unwrap();
        }
    }

    #[test]
    fn migrates_legacy_rt_off_to_hardware() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("launcher-config.json"),
            r#"{"launch": {"rt": "off"}}"#,
        )
        .unwrap();
        let loaded = Config::load(dir.path()).unwrap();
        assert_eq!(loaded.launch.rt, "hardware");
    }

    #[test]
    fn migrates_legacy_larp_exe_to_hyperport_exe() {
        let dir = tempfile::tempdir().unwrap();
        let legacy = dir.path().join("larp.exe");
        let hyperport = dir.path().join("Hyperport.exe");
        fs::write(&legacy, b"old").unwrap();
        fs::write(&hyperport, b"new").unwrap();
        let mut paths = Paths {
            larp_exe: legacy,
            ..Paths::default()
        };
        assert!(migrate_core_exe(&mut paths, None));
        assert_eq!(paths.larp_exe, hyperport);
    }

    #[test]
    fn launcher_prefers_sibling_runtime_in_its_own_folder() {
        let dir = tempfile::tempdir().unwrap();
        let old_dir = dir.path().join("old");
        let new_dir = dir.path().join("new");
        fs::create_dir_all(&old_dir).unwrap();
        fs::create_dir_all(&new_dir).unwrap();
        let old_exe = old_dir.join("Hyperport.exe");
        let new_exe = new_dir.join("Hyperport.exe");
        fs::write(&old_exe, b"old").unwrap();
        fs::write(&new_exe, b"new").unwrap();
        let mut paths = Paths {
            larp_exe: old_exe,
            ..Paths::default()
        };
        assert!(migrate_core_exe(&mut paths, Some(&new_dir)));
        assert_eq!(paths.larp_exe, new_exe);
    }

    #[test]
    fn config_round_trips_paths_launch_and_palette() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::initial(dir.path());
        config.launch.resolution = "2560x1440".into();
        config.launch.card_budget = Some(6144);
        config.theme.preset = "paper".into();
        config
            .theme
            .colors
            .insert("accent".into(), "#333333".into());
        config.save(dir.path()).unwrap();
        assert_eq!(Config::load(dir.path()).unwrap(), config);
        config
            .theme
            .colors
            .insert("accent".into(), "#xyzxyz".into());
        assert!(config.save(dir.path()).is_err());
        assert_eq!(
            Config::load(dir.path()).unwrap().theme.colors["accent"],
            "#333333"
        );
    }

    #[test]
    fn initial_config_leaves_game_dir_for_user_and_rejects_standalone_exe_folder() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(GAME_EXE), b"exe").unwrap();
        let err = validate_path("gameDir", dir.path()).unwrap_err();
        assert!(err.to_string().contains("must be inside your console package directory"));

        fs::write(dir.path().join("appdata0.rpf"), b"rpf").unwrap();
        validate_path("gameDir", dir.path()).unwrap();

        let config = Config::initial(dir.path());
        if env::var_os("HYPERPORT_GAME_DIR").is_none() && env::var_os("LARP_GAME_DIR").is_none() {
            assert!(config.paths.game_dir.as_os_str().is_empty());
        }
    }

    #[test]
    fn legacy_testing_config_migrates_once_to_main_stable() {
        let dir = tempfile::tempdir().unwrap();
        let legacy = serde_json::json!({
            "updateChannel": "rc",
            "serverEnv": "testing"
        });
        fs::write(
            dir.path().join("launcher-config.json"),
            serde_json::to_vec_pretty(&legacy).unwrap(),
        )
        .unwrap();

        let loaded = Config::load(dir.path()).unwrap();
        assert_eq!(loaded.server_env, "main");
        assert_eq!(loaded.update_channel, "stable");
        assert!(loaded.migrated_v020_main);

        let mut manual = loaded;
        manual.server_env = "testing".into();
        manual.update_channel = "rc".into();
        manual.save(dir.path()).unwrap();
        let reloaded = Config::load(dir.path()).unwrap();
        assert_eq!(reloaded.server_env, "testing");
        assert_eq!(reloaded.update_channel, "rc");
    }
}
