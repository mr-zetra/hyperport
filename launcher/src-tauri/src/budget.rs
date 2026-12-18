//! Approximate graphics memory in hundredths of a GB, matching src/budget.ts.
//! This is advisory only and never overrides user choices without an explicit click.
use crate::{Config, hardware::Hardware, settings::Values};
use serde::Serialize;

const TIGHT_MARGIN: u64 = 55;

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

fn gb(units: u64) -> f32 {
    units as f32 / 100.0
}

fn output_cost(output: &str) -> u64 {
    let Some((w, h)) = output.split_once('x') else {
        return 0;
    };
    let (Ok(w), Ok(h)) = (w.parse::<u16>(), h.parse::<u16>()) else {
        return 0;
    };
    let pixels = u64::from(w) * u64::from(h);
    let linear = |pixels: u64, cost: u64, span: u64| (pixels * cost + span / 2) / span;
    if pixels <= 3_686_400 {
        linear(pixels.saturating_sub(2_073_600), 50, 1_612_800)
    } else {
        50 + linear(pixels - 3_686_400, 60, 4_608_000)
    }
}

fn measure(hw: &Hardware, config: &Config, values: &Values) -> ConfigFit {
    let opt = &config.launch;
    let value = |key: &str| values.get(key).map_or("default", String::as_str);
    let x = opt.console == "series-x";
    let output = match opt.resolution.as_str() {
        "default" if x => "3840x2160",
        "default" => "1920x1080",
        other => other,
    };
    let nvidia = hw.vendor_id == Some(0x10de)
        || matches!(hw.arch.as_str(), "turing" | "ampere" | "ada" | "blackwell");
    let dlss = nvidia && matches!(value("upscaler"), "dlss" | "default");
    let rr = dlss && value("ray_reconstruction") == "on";
    let mode = match value("upscaler_mode") {
        "default" | "auto" if !x => "quality",
        "native"
            if !x
                && !matches!(
                    output,
                    "1280x720"
                        | "1280x800"
                        | "1664x936"
                        | "1680x1050"
                        | "1920x1080"
                        | "1920x1200"
                        | "2560x1440"
                ) =>
        {
            "quality"
        }
        other => other,
    };
    let fg = match value("frame_generation") {
        "2x" => 45,
        "3x" => 60,
        "4x" => 75,
        "5x" => 90,
        "6x" => 105,
        _ => 0,
    };
    let mut segments = Vec::new();
    let mut estimate = 0;
    let mut add = |id, label_key, cost, kind| {
        if cost > 0 {
            estimate += cost;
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
        if x { 570 } else { 540 },
        "base",
    );
    add("resolution", "Resolution", output_cost(output), "base");
    if rr {
        add(
            "ray_reconstruction",
            "Ray Reconstruction",
            90,
            "experimental",
        );
    }
    if nvidia && value("upscaler") != "off" && value("neural_rendering") == "on" {
        add(
            "neural_rendering",
            "Neural Rendering (DLSS 5)",
            80,
            "experimental",
        );
    }
    add("frame_generation", "Frame generation", fg, "feature");
    if nvidia
        && value("upscaler") != "off"
        && value("frame_warp") == "on"
        && (fg == 0 || matches!(value("frame_generator"), "default" | "dlss"))
    {
        add("frame_warp", "Reflex 2 Frame Warp", 25, "experimental");
    }
    if dlss {
        add(
            "upscaler_mode",
            "Upscaler mode",
            match mode {
                "quality" => 15,
                "ultra quality" => 30,
                "native" => 45,
                _ => 0,
            },
            "feature",
        );
    }

    let total = (hw.vram_bytes.unwrap_or_default() as f64 * 100.0 / 1_073_741_824.0).round() as u64;
    let budget = (total * 88 + 50) / 100;
    let over = budget > 0 && estimate >= budget;
    let tight = budget > 0 && estimate + TIGHT_MARGIN >= budget;
    let mut flagged_controls = Vec::new();
    let mut reasons = Vec::new();
    if tight {
        flagged_controls.extend(
            segments
                .iter()
                .map(|s| s.id)
                .filter(|&id| id != "console" || x),
        );
        reasons.push(Reason {
            key: if over {
                "Estimated VRAM use meets or exceeds the usable budget of {0} GB."
            } else {
                "At most {0} GB of VRAM headroom."
            },
            params: vec![if over {
                gb(budget).to_string()
            } else {
                gb(TIGHT_MARGIN).to_string()
            }],
        });
    }
    let (control, preset) = match opt.dlss_int8.as_str() {
        "m-int8" | "m-perf" => ("dlssInt8", "M"),
        "l-int8" | "l-perf" => ("dlssInt8", "L"),
        _ => ("dlssPreset", opt.dlss_preset.as_str()),
    };
    let compute = budget > 0
        && dlss
        && !rr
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
        verdict: if over {
            "over"
        } else if tight || compute {
            "tight"
        } else {
            "fits"
        },
        estimated_gb: gb(estimate),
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
    let mut values = settings.clone();
    let fit = measure(hw, config, &values);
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
        ("frame_generation", "off"),
        ("upscaler_mode", "performance"),
        ("console", "series-s"),
    ] {
        let current = updated.as_ref().unwrap_or(&fit);
        if current.verdict == "fits" {
            break;
        }
        // Stop reducing memory as soon as we're below budget. Only a remaining
        // compute advisory can still require clearing a preset (including after RR).
        if current.verdict != "over" && !matches!(key, "dlssInt8" | "dlssPreset") {
            continue;
        }
        if !current.flagged_controls.contains(&key) {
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
        updated = Some(measure(hw, &next, &values));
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
            logical_cores: 16,
            os: "Windows 11".into(),
            driver: Some("572.16".into()),
        };
        let mut config = Config::default();
        config.launch.console = "series-x".into();
        config.launch.dlss_preset = "M".into();
        let mut settings = Values::new();
        settings.insert("ray_reconstruction".into(), "on".into());
        settings.insert("frame_generation".into(), "4x".into());
        let fit = evaluate_config_fit(&hw, &config, &settings);
        assert_eq!(fit.verdict, "over");
        assert!(!fit.trim_actions.is_empty());
        assert!(fit.trim_actions.iter().any(|a| a.key == "ray_reconstruction"));
    }
}
