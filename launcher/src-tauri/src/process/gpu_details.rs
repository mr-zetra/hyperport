//! Light GPU crash details (LARP_D3D12_DRED=hw) for up to three clean runs
//! after a graphics failure.

use super::*;
use std::ffi::OsStr;

pub(super) const SWITCH: &str = "LARP_D3D12_DRED";
const CLEAN_RUNS: u8 = 3;

fn file(base: &Path) -> PathBuf {
    base.join("gpu-details.txt")
}

fn runs_left(base: &Path) -> u8 {
    fs::read_to_string(file(base))
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0)
        .min(CLEAN_RUNS)
}

pub(super) fn apply_full(child: &mut Command, launch: &config::LaunchOptions, user_value: Option<&OsStr>) {
    if launch.gpu_crash_diagnostics && user_value.is_none() {
        child.env(SWITCH, "1");
    }
}

fn allowed(launch: &config::LaunchOptions, user_value: Option<&OsStr>) -> bool {
    launch.gpu_crash_auto && !launch.gpu_crash_diagnostics && user_value.is_none()
}

pub(super) fn apply(
    child: &mut Command,
    kind: Kind,
    launch: &config::LaunchOptions,
    base: &Path,
    user_value: Option<&OsStr>,
) -> bool {
    let on = kind == Kind::Play && allowed(launch, user_value) && runs_left(base) != 0;
    if on {
        child.env(SWITCH, "hw");
    }
    on
}

pub(super) fn after_run(
    base: &Path,
    launch: &config::LaunchOptions,
    user_value: Option<&OsStr>,
    gpu_failure: bool,
    clean_exit: bool,
) -> bool {
    let left = runs_left(base);
    let next = if !launch.gpu_crash_auto {
        0
    } else if gpu_failure && allowed(launch, user_value) {
        CLEAN_RUNS
    } else {
        left.saturating_sub(u8::from(clean_exit))
    };
    if next != left {
        let path = file(base);
        let result = match next {
            0 => fs::remove_file(&path),
            _ => fs::write(&path, next.to_string()),
        };
        if let Err(error) = result {
            eprintln!("could not update {}: {error}", path.display());
        }
    }
    gpu_failure && allowed(launch, user_value) && runs_left(base) != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn switch(launch: &config::LaunchOptions, base: &Path, kind: Kind, user: Option<&str>) -> Option<String> {
        let mut child = Command::new("Hyperport.exe");
        let on = apply(&mut child, kind, launch, base, user.map(OsStr::new));
        let value = child
            .get_envs()
            .find(|(key, _)| *key == SWITCH)
            .and_then(|(_, value)| value.map(|v| v.to_string_lossy().into_owned()));
        assert_eq!(on, value.is_some());
        value
    }

    #[test]
    fn gpu_failure_arms_light_dred_for_three_clean_runs() {
        let temp = tempfile::tempdir().unwrap();
        let (base, launch) = (temp.path(), config::LaunchOptions::default());
        assert_eq!(switch(&launch, base, Kind::Play, None), None);
        assert!(after_run(base, &launch, None, true, false));
        assert_eq!(switch(&launch, base, Kind::Shaders, None), None);
        for _ in 0..CLEAN_RUNS {
            assert_eq!(switch(&launch, base, Kind::Play, None).as_deref(), Some("hw"));
            assert!(!after_run(base, &launch, None, false, true));
        }
        assert_eq!(switch(&launch, base, Kind::Play, None), None);
        assert!(!file(base).exists());
    }

    #[test]
    fn explicit_env_or_full_diagnostics_wins() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path();
        let mut launch = config::LaunchOptions::default();
        assert!(after_run(base, &launch, None, true, false));
        assert_eq!(switch(&launch, base, Kind::Play, Some("0")), None);
        launch.gpu_crash_diagnostics = true;
        let mut child = Command::new("Hyperport.exe");
        apply_full(&mut child, &launch, None);
        assert!(child.get_envs().any(|(k, v)| k == SWITCH && v == Some(OsStr::new("1"))));
        assert_eq!(switch(&launch, base, Kind::Play, None), None);
    }
}
