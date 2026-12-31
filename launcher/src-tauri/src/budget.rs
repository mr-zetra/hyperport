//! Launcher diagnostics use the runtime advisor's integer MiB model.
use crate::{Config, hardware::Hardware, settings::Values};
use serde::Serialize;

const VRAM_MODEL: &str = include_str!("../../src/vram-model.json");
#[path = "../../../crates/larp-gpu/src/vram.rs"]
pub(crate) mod vram;

#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct Segment {
    pub id: &'static str,
    #[serde(rename = "labelKey")]
    label_key: &'static str,
    gb: f32,
    kind: &'static str,
}

#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct Reason {
    key: &'static str,
    params: Vec<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct TrimAction {
    pub key: &'static str,
    pub value: &'static str,
}

#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct ConfigFit {
    pub verdict: &'static str,
    pub estimated_gb: f32,
    pub budget_gb: f32,
    pub total_vram_gb: f32,
    pub arch: String,
    pub segments: Vec<Segment>,
    pub flagged_controls: Vec<&'static str>,
    pub reasons: Vec<Reason>,
    pub trim_actions: Vec<TrimAction>,
}

fn gb(mib: i64) -> f32 {
    mib as f32 / 1024.0
}

fn measure(hw: &Hardware, config: &Config, values: &Values, observed: i64) -> ConfigFit {
    let opt = &config.launch;
    let output = match opt.resolution.as_str() {
        "default" => crate::hardware::auto_output(
            &opt.console,
            opt.ultrawide,
            hw.display_width.zip(hw.display_height),
        ),
        other => other.into(),
    };
    let mut s = vram::Settings::from_choices(&opt.console, &output, |key| {
        values.get(key).cloned().unwrap_or_else(|| "default".into())
    });
    s.dlss_preset.clone_from(&opt.dlss_preset);
    s.dlss_int8.clone_from(&opt.dlss_int8);
    s.stream_budget = opt.stream_budget.unwrap_or_default();
    s.card_budget = opt.card_budget.unwrap_or_default();
    s.kept_mips_mb = opt.kept_mips_mb.unwrap_or_default();
    let total = (hw.vram_bytes.unwrap_or_default() as f64 / 1048576.0).round() as i64;
    let model = vram::model();
    let budget = model.budget(total, observed, s.card_budget);
    let nvidia = hw.vendor_id == Some(0x10de)
        || matches!(
            hw.arch.as_str(),
            "geforce" | "maxwell" | "pascal" | "turing" | "ampere" | "ada" | "blackwell"
        );
    let amd = hw.vendor_id == Some(0x1002)
        || matches!(
            hw.arch.as_str(),
            "polaris" | "vega" | "rdna1" | "rdna2" | "rdna3" | "rdna4"
        );
    let adapter = vram::Adapter {
        dedicated_bytes: hw.vram_bytes.unwrap_or_default() as u64,
        nvidia,
        amd,
        nvidia_wine: false,
    };
    let c = model.costs(&s, budget, adapter);
    let x = opt.console == "series-x";
    let dlss = nvidia && matches!(s.upscaler.as_str(), "dlss" | "default");
    let mut segments = Vec::new();
    let mut add = |id, label_key, cost, kind| {
        if cost > 0 {
            segments.push(Segment {
                id,
                label_key,
                gb: gb(cost),
                kind,
            });
        }
    };
    add(
        "console",
        if x { "Series X" } else { "Series S" },
        c.base,
        "base",
    );
    add("proDetail", "PS5 Pro detail", c.pro, "base");
    add("resolution", "Resolution", c.output, "base");
    add("upscaler_mode", "Upscaler mode", c.internal, "feature");
    add(
        "ray_reconstruction",
        "Ray Reconstruction",
        c.rr,
        "experimental",
    );
    add(
        "neural_rendering",
        "Neural Rendering (DLSS 5)",
        c.neural,
        "experimental",
    );
    add("frame_generation", "Frame generation", c.fg, "feature");
    add("frame_warp", "Reflex 2 Frame Warp", c.warp, "experimental");
    let memory = model.verdict(c.total(), budget, false);
    let mut flagged_controls = Vec::new();
    let mut reasons = Vec::new();
    if memory != "fits" {
        flagged_controls.extend(
            segments
                .iter()
                .map(|s| s.id)
                .filter(|&id| id != "console" || x),
        );
        if s.texture_detail != "2 levels down" {
            flagged_controls.push("texture_detail");
        }
        reasons.push(Reason {
            key: if memory == "over" {
                "Estimated VRAM use meets or exceeds the usable budget."
            } else {
                "Tight VRAM headroom. Distant textures may soften in busy areas."
            },
            params: vec![],
        });
    }
    let (control, preset) = match opt.dlss_int8.as_str() {
        "m-int8" | "m-perf" => ("dlssInt8", "M"),
        "l-int8" | "l-perf" => ("dlssInt8", "L"),
        _ => ("dlssPreset", opt.dlss_preset.as_str()),
    };
    let compute = budget > 0
        && dlss
        && c.rr == 0
        && matches!(hw.arch.as_str(), "turing" | "ampere")
        && matches!(preset, "M" | "L");
    if compute {
        flagged_controls.push(control);
        reasons.push(Reason {
            key: "DLSS preset {0} is demanding on this GPU. Try preset K.",
            params: vec![preset.into()],
        });
    }
    ConfigFit {
        verdict: model.verdict(c.total(), budget, compute),
        estimated_gb: gb(c.total()),
        budget_gb: gb(budget),
        total_vram_gb: gb(total),
        arch: hw.arch.clone(),
        segments,
        flagged_controls,
        reasons,
        trim_actions: Vec::new(),
    }
}

pub(crate) fn evaluate_config_fit(hw: &Hardware, config: &Config, settings: &Values) -> ConfigFit {
    let observed = config
        .paths
        .data_dir
        .is_absolute()
        .then(|| crate::settings::load_vram_observed(&config.paths.data_dir))
        .flatten()
        .filter(|o| {
            Some(o.gpu.as_str()) == hw.gpu.as_deref()
                && hw
                    .driver
                    .as_deref()
                    .is_some_and(|d| d == o.driver_version)
        })
        .map_or(0, |o| i64::from(o.median_budget_mb));
    evaluate(hw, config, settings, observed)
}

fn evaluate(hw: &Hardware, config: &Config, settings: &Values, observed: i64) -> ConfigFit {
    let mut values = settings.clone();
    let fit = measure(hw, config, &values, observed);
    if fit.verdict == "fits" {
        return fit;
    }
    let mut next = config.clone();
    let mut actions = Vec::new();
    let mut updated = None;
    for (key, value) in [
        ("neural_rendering", "off"),
        ("ray_reconstruction", "off"),
        ("frame_warp", "off"),
        ("dlssInt8", "off"),
        ("dlssPreset", "default"),
        ("texture_detail", "1 level down"),
        ("texture_detail", "2 levels down"),
        ("frame_generation", "off"),
        ("upscaler_mode", "performance"),
        ("console", "series-s"),
    ] {
        let current = updated.as_ref().unwrap_or(&fit);
        if current.verdict == "fits" {
            break;
        }
        if current.verdict != "over" && !matches!(key, "dlssInt8" | "dlssPreset") {
            continue;
        }
        if !current.flagged_controls.contains(&key) {
            continue;
        }
        if key == "texture_detail" && values.get(key).is_some_and(|v| v == value) {
            continue;
        }
        match key {
            "console" => next.launch.console = value.into(),
            "dlssInt8" => next.launch.dlss_int8 = value.into(),
            "dlssPreset" => next.launch.dlss_preset = value.into(),
            _ => {
                values.insert(key.into(), value.into());
            }
        }
        actions.push(TrimAction { key, value });
        updated = Some(measure(hw, &next, &values, observed));
    }
    ConfigFit {
        trim_actions: actions,
        ..fit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_vram_configurations_trim_down_cleanly() {
        let hw = Hardware {
            gpu: Some("NVIDIA GeForce RTX 3070".into()),
            arch: "ampere".into(),
            vendor_id: Some(0x10de),
            vram_bytes: Some(8usize << 30),
            display_width: Some(2560),
            display_height: Some(1440),
            logical_cores: 16,
            os: "Windows 11".into(),
            driver: Some("572.16".into()),
            platform_label: None,
        };
        let mut config = Config::default();
        config.launch.console = "series-x".into();
        config.launch.dlss_preset = "M".into();
        let mut settings = Values::new();
        settings.insert("upscaler_mode".into(), "native".into());
        settings.insert("ray_reconstruction".into(), "on".into());
        settings.insert("neural_rendering".into(), "on".into());
        settings.insert("frame_generation".into(), "6x".into());
        let fit = evaluate_config_fit(&hw, &config, &settings);
        assert_eq!(fit.verdict, "over");
        assert!(!fit.trim_actions.is_empty());
        assert!(fit.trim_actions.iter().any(|a| a.key == "neural_rendering"));
    }
}
