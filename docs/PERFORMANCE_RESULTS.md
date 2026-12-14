# Performance Methodology & Telemetry

Hyperport measures baseline performance before enabling frame generation so native rendering stability, 1% lows, frame pacing, RAM, and VRAM behavior are evaluated independently from generated frame multipliers.

## In-Game Measurement Tools

- **`F9` Performance & Memory Overlay:** Displays base FPS alongside `(shown)` generated FPS, frame time (`ms`), `1%` / `0.1%` lows, CPU/GPU utilization, system RAM, Virtual Memory commit usage, DXGI VRAM budget vs. live memory pools, copy throughput (`MB/frame`), and compiled pipeline count.
- **Upscaling & Frame Generation Controls (`F10` & Launcher):**
  - Upscalers: **DLSS**, **FSR 3.1.6**, **XeSS 2.0.2**, and **Game Default (TAAU)** (`Ultra Performance` through `Native`).
  - Frame Generation: **2× FG** and **3×–6× Multi-Frame Generation** paired with **NVIDIA Reflex / Anti-Lag** cadence pacing and even frame-start timing.
- **Multitasking & Capture Isolation:** Non-Streamline paths use triple-buffered presentation, render/submit-ahead threads run elevated above Windows `EcoQoS` power throttling, and transient window switches preserve Frame Generation motion history.
