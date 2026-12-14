// SPDX-License-Identifier: GPL-3.0-or-later
// HYPERPORT (Powered by Zetra) hardware detection: Intel x64 CPUID + RAM + NVIDIA DXGI/D3D12 probe.

use std::fmt::Write;

use serde_json_escape::escape_json;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuReport {
    pub vendor: String,
    pub brand: String,
    pub is_intel: bool,
    pub logical_cores: usize,
    pub sse42: bool,
    pub avx: bool,
    pub avx2: bool,
    pub fma: bool,
    pub bmi1: bool,
    pub bmi2: bool,
    pub hybrid_pe: bool,
    pub meets_baseline: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryReport {
    pub total_ram_bytes: u64,
    pub avail_ram_bytes: u64,
}

pub use larp_gpu::adapter::D3d12Capabilities;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemReport {
    pub cpu: CpuReport,
    pub memory: MemoryReport,
    pub adapters: Vec<larp_gpu::adapter::Listed>,
    pub selected_nvidia: Option<larp_gpu::adapter::Listed>,
    pub d3d12: Option<D3d12Capabilities>,
    pub recommended_profile: &'static str,
}

mod serde_json_escape {
    pub fn escape_json(s: &str) -> String {
        let mut out = String::with_capacity(s.len() + 2);
        out.push('"');
        for ch in s.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => {
                    use std::fmt::Write;
                    let _ = write!(out, "\\u{:04x}", c as u32);
                }
                c => out.push(c),
            }
        }
        out.push('"');
        out
    }
}

pub fn detect_cpu() -> CpuReport {
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::x86_64::{__cpuid, __cpuid_count};
        let leaf0 = __cpuid(0);
        let mut vendor_bytes = [0u8; 12];
        vendor_bytes[0..4].copy_from_slice(&leaf0.ebx.to_le_bytes());
        vendor_bytes[4..8].copy_from_slice(&leaf0.edx.to_le_bytes());
        vendor_bytes[8..12].copy_from_slice(&leaf0.ecx.to_le_bytes());
        let vendor = String::from_utf8_lossy(&vendor_bytes).into_owned();

        let max_ext = __cpuid(0x8000_0000).eax;
        let brand = if max_ext >= 0x8000_0004 {
            let mut raw = [0u8; 48];
            for (idx, leaf) in [0x8000_0002u32, 0x8000_0003, 0x8000_0004].iter().enumerate() {
                let r = __cpuid(*leaf);
                let base = idx * 16;
                raw[base..base + 4].copy_from_slice(&r.eax.to_le_bytes());
                raw[base + 4..base + 8].copy_from_slice(&r.ebx.to_le_bytes());
                raw[base + 8..base + 12].copy_from_slice(&r.ecx.to_le_bytes());
                raw[base + 12..base + 16].copy_from_slice(&r.edx.to_le_bytes());
            }
            let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            String::from_utf8_lossy(&raw[..end]).trim().to_owned()
        } else {
            "Unknown x86_64 CPU".to_owned()
        };

        let hybrid_pe = if leaf0.eax >= 7 {
            (__cpuid_count(7, 0).edx & (1 << 15)) != 0
        } else {
            false
        };
        let logical_cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        let sse42 = std::is_x86_feature_detected!("sse4.2");
        let avx = std::is_x86_feature_detected!("avx");
        let avx2 = std::is_x86_feature_detected!("avx2");
        let fma = std::is_x86_feature_detected!("fma");
        let bmi1 = std::is_x86_feature_detected!("bmi1");
        let bmi2 = std::is_x86_feature_detected!("bmi2");
        let is_intel = vendor == "GenuineIntel";
        let meets_baseline = (is_intel || vendor == "AuthenticAMD") && logical_cores >= 4 && sse42;

        CpuReport {
            vendor,
            brand,
            is_intel,
            logical_cores,
            sse42,
            avx,
            avx2,
            fma,
            bmi1,
            bmi2,
            hybrid_pe,
            meets_baseline,
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        CpuReport {
            vendor: "unsupported".into(),
            brand: "unsupported".into(),
            is_intel: false,
            logical_cores: 1,
            sse42: false,
            avx: false,
            avx2: false,
            fma: false,
            bmi1: false,
            bmi2: false,
            hybrid_pe: false,
            meets_baseline: false,
        }
    }
}

pub fn detect_memory() -> MemoryReport {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct MemoryStatusEx {
            length: u32,
            memory_load: u32,
            total_phys: u64,
            avail_phys: u64,
            total_page_file: u64,
            avail_page_file: u64,
            total_virtual: u64,
            avail_virtual: u64,
            avail_extended_virtual: u64,
        }
        unsafe extern "system" {
            fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
        }
        let mut status = MemoryStatusEx {
            length: std::mem::size_of::<MemoryStatusEx>() as u32,
            memory_load: 0,
            total_phys: 0,
            avail_phys: 0,
            total_page_file: 0,
            avail_page_file: 0,
            total_virtual: 0,
            avail_virtual: 0,
            avail_extended_virtual: 0,
        };
        // SAFETY: `status.length` is set to the exact struct size.
        if unsafe { GlobalMemoryStatusEx(&mut status) } != 0 {
            return MemoryReport {
                total_ram_bytes: status.total_phys,
                avail_ram_bytes: status.avail_phys,
            };
        }
    }
    MemoryReport {
        total_ram_bytes: 0,
        avail_ram_bytes: 0,
    }
}

pub fn probe_nvidia_d3d12(luid_low: u32, luid_high: i32) -> Option<D3d12Capabilities> {
    larp_gpu::adapter::probe_nvidia_d3d12(luid_low, luid_high)
}

pub fn recommend_profile(total_ram_bytes: u64, dedicated_vram_bytes: u64) -> &'static str {
    let ram_gb = total_ram_bytes >> 30;
    let vram_mb = dedicated_vram_bytes >> 20;
    if vram_mb < 7168 || ram_gb < 15 {
        "low-memory"
    } else if vram_mb >= 11000 && ram_gb >= 24 {
        "quality"
    } else {
        "balanced"
    }
}

pub fn collect_system_report() -> SystemReport {
    let cpu = detect_cpu();
    let memory = detect_memory();
    let adapters = larp_gpu::adapter::enumerate_adapters();
    let selected_nvidia = larp_gpu::adapter::select_best_gpu();
    let d3d12 = selected_nvidia
        .as_ref()
        .and_then(|a| probe_nvidia_d3d12(a.luid_low, a.luid_high));
    let vram = selected_nvidia.as_ref().map_or(0, |a| a.dedicated);
    let recommended_profile = recommend_profile(memory.total_ram_bytes, vram);

    SystemReport {
        cpu,
        memory,
        adapters,
        selected_nvidia,
        d3d12,
        recommended_profile,
    }
}

pub fn format_text_report(r: &SystemReport) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "HYPERPORT | Hardware & Capability Report");
    let _ = writeln!(out, "CPU vendor          : {}", r.cpu.vendor);
    let _ = writeln!(out, "CPU model           : {}", r.cpu.brand);
    let _ = writeln!(out, "Logical cores       : {}", r.cpu.logical_cores);
    let _ = writeln!(
        out,
        "CPU ISA             : SSE4.2={} AVX={} AVX2={} FMA={} BMI1={} BMI2={} HybridPE={}",
        r.cpu.sse42, r.cpu.avx, r.cpu.avx2, r.cpu.fma, r.cpu.bmi1, r.cpu.bmi2, r.cpu.hybrid_pe
    );
    let _ = writeln!(
        out,
        "CPU baseline        : {}",
        if r.cpu.meets_baseline { "PASS" } else { "FAIL (Intel or AMD 4+ cores with SSE4.2 required)" }
    );
    let _ = writeln!(
        out,
        "System RAM          : {} MiB total ({} MiB available)",
        r.memory.total_ram_bytes >> 20,
        r.memory.avail_ram_bytes >> 20
    );
    match &r.selected_nvidia {
        Some(gpu) => {
            let _ = writeln!(out, "Primary GPU         : {}", gpu.name);
            let _ = writeln!(out, "PCI vendor / device : {:#06x} / {:#06x}", gpu.vendor, gpu.device_id);
            let _ = writeln!(out, "Dedicated VRAM      : {} MiB ({} bytes)", gpu.dedicated >> 20, gpu.dedicated);
            let _ = writeln!(out, "Adapter LUID        : {:#010x}:{:#010x}", gpu.luid_high as u32, gpu.luid_low);
        }
        None => {
            let _ = writeln!(out, "Primary GPU         : NOT FOUND (discrete D3D12 GPU required)");
        }
    }
    if let Some(d) = &r.d3d12 {
        let _ = writeln!(
            out,
            "D3D12 capabilities  : FL12_1={} SM6.6={} Tier3={} WaveLanes={}..{} DXR_Tier={}",
            d.feature_level_12_1,
            d.shader_model_6_6,
            d.binding_tier_3,
            d.wave_lane_min,
            d.wave_lane_max,
            d.raytracing_tier
        );
        let _ = writeln!(
            out,
            "Resizable BAR       : {}",
            if d.gpu_upload_heap_supported {
                "Supported (GPUUploadHeapSupported=true)"
            } else {
                "Unavailable (GPUUploadHeapSupported=false)"
            }
        );
    }
    let _ = writeln!(out, "Recommended profile : {}", r.recommended_profile);
    out
}

pub fn format_json_report(r: &SystemReport) -> String {
    let nv_json = match &r.selected_nvidia {
        Some(nv) => format!(
            "{{\"name\":{},\"vendor\":{},\"deviceId\":{},\"dedicatedVramBytes\":{},\"luidLow\":{},\"luidHigh\":{}}}",
            escape_json(&nv.name),
            nv.vendor,
            nv.device_id,
            nv.dedicated,
            nv.luid_low,
            nv.luid_high
        ),
        None => "null".to_owned(),
    };
    let d3d_json = match &r.d3d12 {
        Some(d) => format!(
            "{{\"featureLevel12_1\":{},\"shaderModel6_6\":{},\"bindingTier3\":{},\"waveLaneMin\":{},\"waveLaneMax\":{},\"raytracingTier\":{},\"gpuUploadHeapSupported\":{}}}",
            d.feature_level_12_1,
            d.shader_model_6_6,
            d.binding_tier_3,
            d.wave_lane_min,
            d.wave_lane_max,
            d.raytracing_tier,
            d.gpu_upload_heap_supported
        ),
        None => "null".to_owned(),
    };
    format!(
        "{{\"cpu\":{{\"vendor\":{},\"brand\":{},\"isIntel\":{},\"logicalCores\":{},\"sse42\":{},\"avx\":{},\"avx2\":{},\"fma\":{},\"bmi1\":{},\"bmi2\":{},\"hybridPe\":{},\"meetsBaseline\":{}}},\"memory\":{{\"totalRamBytes\":{},\"availRamBytes\":{}}},\"selectedNvidia\":{},\"d3d12\":{},\"recommendedProfile\":{}}}",
        escape_json(&r.cpu.vendor),
        escape_json(&r.cpu.brand),
        r.cpu.is_intel,
        r.cpu.logical_cores,
        r.cpu.sse42,
        r.cpu.avx,
        r.cpu.avx2,
        r.cpu.fma,
        r.cpu.bmi1,
        r.cpu.bmi2,
        r.cpu.hybrid_pe,
        r.cpu.meets_baseline,
        r.memory.total_ram_bytes,
        r.memory.avail_ram_bytes,
        nv_json,
        d3d_json,
        escape_json(r.recommended_profile)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_recommendation_respects_ram_and_vram_budgets() {
        assert_eq!(recommend_profile(16 << 30, 6144 << 20), "low-memory");
        assert_eq!(recommend_profile(16 << 30, 8192 << 20), "balanced");
        assert_eq!(recommend_profile(32 << 30, 12288 << 20), "quality");
    }

    #[test]
    fn cpu_detection_reports_sane_counts() {
        let cpu = detect_cpu();
        assert!(cpu.logical_cores >= 1);
        assert!(!cpu.vendor.is_empty());
    }
}
