# Performance Results & PortWatch Benchmark Protocol

Per Section 23 (`https://portwatch-vi.xyz/` methodology), live game performance comparisons record metrics first at **native resolution with Frame Generation disabled**, measuring native FPS, frame time, 1% lows, system RAM, and dedicated VRAM separately from generated FPS.

## Current Measured Baseline

- **Native Gameplay FPS / Frame Time / 1% Lows:** **NOT TESTED** — awaiting controlled public benchmark runs on target hardware.
- **Verified Automated & Capability Checks:**
  - `Hyperport.exe hardware-report` validates Intel CPU ISA features (`SSE4.2`, `AVX`, `AVX2`, `FMA`, `BMI1`, `BMI2`), memory budgets, and NVIDIA GeForce D3D12 capabilities dynamically at runtime.
  - Automated unit test suites across core runtime crates (`646` passed) and launcher backend (`65` passed) passed with zero failures.
