#!/usr/bin/env bash
# Hyperport Reborn v0.7.2 — Experimental Linux Runner (Proton / Wine / VKD3D-Proton)
# Usage:
#   ./scripts/launch-linux-experimental.sh /path/to/Hyperport.exe [args...]
#
# Notes:
# - EXPERIMENTAL: wine/vkd3d-proton behavior varies by kernel, Mesa/NVIDIA driver, and Proton version.
# - Keeps Wine-safe defaults (disables Windows-only direct upload heap and native AMD join-edges CFG).

set -euo pipefail

if [[ $# -lt 1 ]]; then
  echo "Usage: $0 /path/to/Hyperport.exe [runtime args...]" >&2
  exit 1
fi

RUNTIME_EXE="$1"
shift

if [[ ! -f "$RUNTIME_EXE" ]]; then
  echo "Error: Hyperport.exe not found at: $RUNTIME_EXE" >&2
  exit 1
fi

CACHE_BASE="${XDG_CACHE_HOME:-$HOME/.cache}/hyperport"
mkdir -p "$CACHE_BASE/vkd3d" "$CACHE_BASE/shaders"

# Wine / VKD3D-Proton safe experimental defaults
export LARP_HEAP_DIRECT="${LARP_HEAP_DIRECT:-0}"
export LARP_OBJECT_DIRECT="${LARP_OBJECT_DIRECT:-0}"
export LARP_JOIN_EDGES="${LARP_JOIN_EDGES:-0}"
export LARP_FG_ARTIFACT_GUARDS="${LARP_FG_ARTIFACT_GUARDS:-balanced}"
export VKD3D_CONFIG="${VKD3D_CONFIG:-dxr11,force_raw_va_cbv}"
export VKD3D_SHADER_CACHE_PATH="${VKD3D_SHADER_CACHE_PATH:-$CACHE_BASE/vkd3d}"
export WINEDEBUG="${WINEDEBUG:--all}"

RUNNER="${HYPERPORT_WINE:-wine}"
if ! command -v "$RUNNER" >/dev/null 2>&1; then
  echo "Error: '$RUNNER' not found. Install Wine Staging / Proton or set HYPERPORT_WINE." >&2
  exit 1
fi

echo "[Hyperport Experimental Linux] runner=$RUNNER exe=$RUNTIME_EXE"
echo "[Hyperport Experimental Linux] LARP_HEAP_DIRECT=$LARP_HEAP_DIRECT VKD3D_CONFIG=$VKD3D_CONFIG FG_GUARDS=$LARP_FG_ARTIFACT_GUARDS"
exec "$RUNNER" "$RUNTIME_EXE" "$@"
