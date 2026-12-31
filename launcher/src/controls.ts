import type { Definition, Hardware, LaunchOptions, Paths, SettingsTab } from './types'

export interface PathFieldMeta {
  key: keyof Paths
  label: string
  shortLabel: string
  optional?: boolean
  advanced?: boolean
  ext?: string
  help: string
}

export const pathFields: PathFieldMeta[] = [
  {
    key: 'gameDir',
    label: 'Game Folder',
    shortLabel: 'Game',
    help: 'Folder containing game_scarlett_master.exe',
  },
  {
    key: 'larpExe',
    label: 'HYPERPORT Runtime (Hyperport.exe)',
    shortLabel: 'Hyperport.exe',
    ext: 'exe',
    help: 'Path to Hyperport.exe',
  },
  {
    key: 'dataDir',
    label: 'Data Directory',
    shortLabel: 'Data',
    help: 'Saves and settings.ini',
  },
  {
    key: 'cacheDir',
    label: 'Shader Cache Directory',
    shortLabel: 'Cache',
    help: 'Compiled shaders and pipeline cache',
  },
  {
    key: 'bindings',
    label: 'Mouse & Keyboard Bindings',
    shortLabel: 'Bindings',
    optional: true,
    ext: 'ini',
    help: 'Optional custom bindings.ini file',
  },
  {
    key: 'shaderReplace',
    label: 'Shader Replacements Folder',
    shortLabel: 'Shaders',
    optional: true,
    advanced: true,
    help: 'Leave blank to use bundled shader-replace/',
  },
]

export type LaunchControlType = 'segmented' | 'select' | 'toggle' | 'integer' | 'decimal' | 'dll'

export interface LaunchFieldMeta {
  key: keyof LaunchOptions
  label: string
  description: string
  control: LaunchControlType
  choices?: [string, string][]
  placeholder?: string
  unit?: string
  min?: number
  max?: number
}

const pairChoices = (...values: string[]): [string, string][] => values.map(v => [v, v])

export const launchFields: LaunchFieldMeta[] = [
  {
    key: 'console',
    label: 'Console Profile',
    description: 'Series S uses less video memory. Series X shows more detail.',
    control: 'segmented',
    choices: [
      ['series-s', 'Series S'],
      ['series-x', 'Series X'],
    ],
  },
  {
    key: 'useMfgUnlocker',
    label: 'Frame generation unlocker',
    description: 'Enables DLSS frame generation on RTX 20, 30 and 40 series cards.',
    control: 'toggle',
  },
  {
    key: 'perfOverlay',
    label: 'Performance Overlay',
    description: 'Show FPS, frame time, virtual memory, and GPU telemetry in the in-game overlay.',
    control: 'toggle',
  },
  {
    key: 'hidePipelineBanner',
    label: 'Hide compilation progress',
    description: 'Hides the progress bar. Compilation continues in the background.',
    control: 'toggle',
  },
  {
    key: 'psInput',
    label: 'PlayStation Input',
    description: 'Auto, Native (HID), or SDL (SDL3). If Auto stops responding, install SDL3 under Runtimes, select SDL here, and restart.',
    control: 'segmented',
    choices: [
      ['auto', 'Auto'],
      ['native', 'Native'],
      ['sdl', 'SDL'],
    ],
  },
  {
    key: 'dsTriggers',
    label: 'DualSense Adaptive Triggers',
    description: 'Feel resistance in the L2 and R2 triggers.',
    control: 'toggle',
  },
  {
    key: 'dsTriggerStrength',
    label: 'Trigger Strength',
    description: 'Adjusts trigger resistance.',
    control: 'select',
    choices: [
      ['strong', 'Strong (PS5)'],
      ['medium', 'Medium'],
      ['weak', 'Weak'],
      ['off', 'Off'],
    ],
  },
  {
    key: 'dsLightbar',
    label: 'Light Bar',
    description: 'Dynamic changes color with the game.',
    control: 'select',
    choices: [
      ['dynamic', 'Dynamic (game)'],
      ['off', 'Off'],
      ['blue', 'Blue'],
      ['red', 'Red'],
      ['amber', 'Amber'],
      ['magenta', 'Magenta'],
      ['white', 'White'],
    ],
  },
  {
    key: 'dsHaptics',
    label: 'DualSense Haptics (USB)',
    description: 'Connect by USB for detailed vibration effects.',
    control: 'toggle',
  },
  {
    key: 'ultrawide',
    label: 'Ultrawide',
    description: 'Fits the game and menus to a wide screen.',
    control: 'toggle',
  },
  {
    key: 'allowTearing',
    label: 'Allow Tearing (Borderless VRR)',
    description: 'Enables borderless Flip-Model G-SYNC / FreeSync VRR and lowest input delay. Turn off only if tearing appears on fixed-refresh displays.',
    control: 'toggle',
  },
  {
    key: 'vsync',
    label: 'VSync',
    description: 'Prevents screen tearing but can add input delay.',
    control: 'toggle',
  },
  {
    key: 'gameLanguage',
    label: 'Game Language',
    description: 'Changes game text and subtitles.',
    control: 'select',
    choices: [
      ['auto', 'System Default'],
      ['en-US', 'English'],
      ['fr-FR', 'Français'],
      ['de-DE', 'Deutsch'],
      ['it-IT', 'Italiano'],
      ['es-ES', 'Español (España)'],
      ['es-MX', 'Español (Latinoamérica)'],
      ['pt-BR', 'Português (Brasil)'],
      ['pt-PT', 'Português (Portugal)'],
      ['ru-RU', 'Русский'],
      ['pl-PL', 'Polski'],
      ['ko-KR', '한국어'],
      ['zh-CN', '简体中文'],
      ['zh-TW', '繁體中文'],
    ],
  },
  {
    key: 'autoMinimize',
    label: 'Minimize Launcher While Playing',
    description: 'Restores the launcher when you quit the game.',
    control: 'toggle',
  },
  {
    key: 'skipIntro',
    label: 'Skip Intro Movies',
    description: 'Skips the startup logos.',
    control: 'toggle',
  },
  {
    key: 'steadierSound',
    label: 'Steadier Sound',
    description: 'Decodes audio up to 150 ms ahead and enables Windows Pro Audio MMCSS scheduling to prevent crackling. Custom env overrides take priority.',
    control: 'toggle',
  },
  {
    key: 'weatherFix',
    label: 'Dynamic Weather Fix (Experimental)',
    description: 'Requires HYPERPORT_FORCE_WEATHER_FIX=1. Left disabled by default to prevent 0x887A0006 GPU hangs.',
    control: 'toggle',
  },
  {
    key: 'rainFix',
    label: 'Rain Fix (Experimental)',
    description: 'Restores missing rain in free roam on build 1.0.2.1. Missions and cutscenes keep their own weather.',
    control: 'toggle',
  },
  {
    key: 'asyncCompute',
    label: 'Async Compute Queue',
    description: 'Can improve smoothness. Turn off if your graphics driver crashes.',
    control: 'toggle',
  },
  {
    key: 'lazyPipelines',
    label: 'Lazy Pipeline Compilation',
    description: 'Loads faster but new areas may stutter the first time.',
    control: 'toggle',
  },
  {
    key: 'subrenderWorkers',
    label: 'Rendering threads',
    description: 'Choose Auto to match your CPU or select 5 to 8 rendering threads.',
    control: 'select',
    choices: [['0', 'Auto'], ...pairChoices('5', '6', '7', '8')],
  },
  {
    key: 'dlssPreset',
    label: 'DLSS model preset',
    description: 'Changes how DLSS rebuilds the image. Leave on Auto if unsure.',
    control: 'select',
    choices: [['default', 'Default (K)'], ...pairChoices('M', 'L', 'K', 'J', 'E', 'D', 'C', 'B', 'A')],
  },
  {
    key: 'dlssInt8',
    label: 'DLSS INT8 Acceleration (RTX 20/30)',
    description: 'Speeds up DLSS on RTX 20 and 30 series cards. Replaces the frame generation unlocker when active.',
    control: 'select',
    choices: [
      ['off', 'Off (Stock FP16)'],
      ['auto-precision', 'Auto · Precision (INT8)'],
      ['auto-performance', 'Auto · Performance (INT8 2:4)'],
      ['m-int8', 'Preset M · Precision (INT8)'],
      ['m-perf', 'Preset M · Performance (INT8 2:4)'],
      ['l-int8', 'Preset L · Precision (INT8)'],
      ['l-perf', 'Preset L · Performance (INT8 2:4)'],
    ],
  },
  {
    key: 'mipBias',
    label: 'Texture Mip Bias',
    description: 'Lower values sharpen textures but may cause shimmer.',
    control: 'decimal',
    placeholder: 'Auto',
  },
  {
    key: 'streamBudget',
    label: 'Stream Budget',
    description: 'Memory for loading textures and objects.',
    control: 'integer',
    min: 1,
    placeholder: 'Default',
    unit: 'MB',
  },
  {
    key: 'cardBudget',
    label: 'Video memory limit',
    description: 'Limits how much video memory the game can use.',
    control: 'integer',
    min: 1,
    placeholder: 'Default',
    unit: 'MB',
  },
  {
    key: 'keptMipsMb',
    label: 'Texture cache',
    description: 'Keeps textures in video memory to reduce reloading. Leave blank for Auto.',
    control: 'integer',
    min: 1,
    placeholder: 'Auto',
    unit: 'MiB',
  },
  {
    key: 'dstorageCacheGb',
    label: 'DirectStorage Cache Cap',
    description: 'Disk space for recently loaded game data.',
    control: 'integer',
    min: 0,
    placeholder: '256',
    unit: 'GB',
  },
  {
    key: 'virtualMemory',
    label: 'Virtual Memory Allocation',
    description: 'Secondary overflow memory behind primary RAM & VRAM to reduce 1% low hitches on 16 GB PCs.',
    control: 'segmented',
    choices: [
      ['auto', 'Auto'],
      ['balanced', 'Balanced'],
      ['high', 'High (Allotted)'],
    ],
  },
  {
    key: 'resizableBar',
    label: 'Resizable BAR (GPU Upload Heap)',
    description: 'Writes host heap and object transfers directly to VRAM over PCIe BAR when GPUUploadHeapSupported is true.',
    control: 'segmented',
    choices: [
      ['off', 'Off'],
      ['on', 'On'],
    ],
  },
  {
    key: 'dstorageNvme',
    label: 'DirectStorage NVMe Queue',
    description: 'Enables multi-worker NVMe SSD decompression for faster world streaming.',
    control: 'toggle',
  },
  {
    key: 'submitAhead',
    label: 'Queue Submit-Ahead',
    description: 'Offloads D3D12 queue preparation onto a dedicated worker thread to reduce heavy render-thread hitches.',
    control: 'toggle',
  },
  {
    key: 'discordRpc',
    label: 'Discord Rich Presence',
    description: 'Shows your Hyperport Reborn session on Discord with the official logo and GitHub link.',
    control: 'toggle',
  },
  {
    key: 'mfgUnlocker',
    label: 'Custom MFG-Unlocker DLL',
    description: 'Leave blank to use the built-in file.',
    control: 'dll',
  },
  {
    key: 'ultimateEdition',
    label: 'Ultimate Edition',
    description: 'Enable if you own this edition.',
    control: 'toggle',
  },
  {
    key: 'viceCityPack',
    label: 'Vice City Pack',
    description: 'Enable if you own this pack.',
    control: 'toggle',
  },
]

export const settingsTabs: { id: SettingsTab; label: string }[] = [
  { id: 'graphics', label: 'Graphics' },
  { id: 'upscaling', label: 'Upscaling & Frame Gen' },
  { id: 'keybinds', label: 'Controls' },
  { id: 'game', label: 'Game & Paths' },
  { id: 'advanced', label: 'Advanced' },
]

export interface KeybindActionMeta {
  key: string
  label: string
  pad: string
  description: string
}

export interface KeybindGroupMeta {
  title: string
  collapsible?: boolean
  actions: KeybindActionMeta[]
}

export const sprintModeOptions: SegmentedOption[] = [
  { value: 'tap', label: 'Tap A' },
  { value: 'holda', label: 'Hold A' },
  { value: 'click', label: 'Click LS' },
  { value: 'hold', label: 'Hold LS' },
]

export const promptStyleOptions: SegmentedOption[] = [
  { value: 'auto', label: 'Auto (PC)' },
  { value: 'keys', label: 'PC Keys' },
  { value: 'xbox', label: 'Xbox' },
  { value: 'playstation', label: 'PlayStation' },
]

export const autoCenterOptions: SegmentedOption[] = [
  { value: 'auto', label: 'Auto (1.5s)' },
  { value: 'off', label: 'Off' },
  { value: 'on', label: 'Stock' },
]

export const keybindGroups: KeybindGroupMeta[] = [
  {
    title: 'Native PC Actions',
    actions: [
      { key: 'Headlights', label: 'Headlights', pad: 'Native action', description: 'Toggles vehicle headlights without ducking (H by default).' },
      { key: 'QuickThrow', label: 'Quick Throw / Detonate', pad: 'Native action', description: 'Throws equipped throwable while aiming and detonates explosives (G by default).' },
      { key: 'SwitchShoulder', label: 'Swap Camera Shoulder', pad: 'Native action', description: 'Swaps left/right aiming shoulder without jumping (X by default).' },
      { key: 'Dive', label: 'Dive Underwater', pad: 'Native action', description: 'Dives underwater while swimming (Ctrl by default).' },
      { key: 'VehicleAim', label: 'Drive-By Aim', pad: 'Native action', description: 'Aims from cars and boats without braking or opening the Weapon Wheel (RMB by default).' },
      { key: 'Focus', label: 'Focus / Special Ability', pad: 'LS+RS', description: 'Single-button Focus / Special trigger (CapsLock or Mouse4 by default).' },
    ],
  },
  {
    title: 'Vehicles & Aircraft',
    actions: [
      { key: 'Handbrake', label: 'Handbrake', pad: 'Car A', description: 'Land-vehicle handbrake; motorcycles keep X = controller X and Space = handbrake. Boats keep Space = X.' },
      { key: 'Horn', label: 'Vehicle Horn', pad: 'LS', description: 'Vehicle & motorcycle horn without interfering with Ctrl lean (N by default).' },
      { key: 'AircraftGear', label: 'Aircraft Landing Gear', pad: 'Air LS', description: 'Landing gear in aircraft; throttle uses W/S and pitch uses Shift/Ctrl (G by default).' },
      { key: 'AircraftYawLeft', label: 'Aircraft Yaw Left', pad: 'Air X', description: 'Rudder yaw left while flying planes, helicopters, or blimps (Q by default).' },
      { key: 'AircraftYawRight', label: 'Aircraft Yaw Right', pad: 'Air B', description: 'Rudder yaw right while flying planes, helicopters, or blimps (E by default).' },
    ],
  },
  {
    title: 'Movement & Sprint',
    actions: [
      { key: 'MoveUp', label: 'Move Forward / Accelerate', pad: 'LS Up', description: 'Walk, run, or accelerate vehicles forward.' },
      { key: 'MoveDown', label: 'Move Backward / Brake', pad: 'LS Down', description: 'Walk backward or brake/reverse vehicles.' },
      { key: 'MoveLeft', label: 'Move Left / Steer Left', pad: 'LS Left', description: 'Strafe or steer left.' },
      { key: 'MoveRight', label: 'Move Right / Steer Right', pad: 'LS Right', description: 'Strafe or steer right.' },
      { key: 'Sprint', label: 'Auto-Sprint Key (Optional)', pad: 'Sprint', description: 'Optional extra auto-sprint key (Shift already sprints via A on Classic scheme).' },
    ],
  },
  {
    title: 'Combat & Actions',
    actions: [
      { key: 'RT', label: 'Fire / Attack', pad: 'RT', description: 'Primary trigger (shoot on foot, fire in vehicles).' },
      { key: 'LT', label: 'Aim / Brake', pad: 'LT', description: 'Left trigger (aim on foot, cinematic speed down).' },
      { key: 'A', label: 'Run / Sprint / Confirm', pad: 'A', description: 'Hold Shift to run/sprint on Classic scheme; Enter confirms menus.' },
      { key: 'B', label: 'Reload / Cancel / Melee', pad: 'B', description: 'Reload weapon, melee, or go back in menus.' },
      { key: 'X', label: 'Jump / Climb / Boat Jump', pad: 'X', description: 'Jump, climb, boat jump, or Cinematic Auto Drive.' },
      { key: 'Y', label: 'Enter / Exit Vehicle', pad: 'Y', description: 'Enter, hijack, or exit vehicles.' },
      { key: 'LB', label: 'Weapon Wheel', pad: 'LB', description: 'Hold Tab for Weapon Wheel (mouse selects; scroll cycles items).' },
      { key: 'RB', label: 'Cover / Car Fire', pad: 'RB', description: 'Take cover on foot or fire from vehicles.' },
      { key: 'LS', label: 'Crouch (On Foot)', pad: 'LS', description: 'Crouch on foot (vehicles default Horn = N; aircraft default AircraftGear = G).' },
      { key: 'RS', label: 'Look Behind', pad: 'RS', description: 'Look behind on foot and in vehicles (C or Middle Click).' },
    ],
  },
  {
    title: 'Capture & Shortcuts',
    actions: [
      { key: 'Screenshot', label: 'Take Screenshot', pad: 'Screenshot', description: 'Saves a lossless full-resolution PNG screenshot (F3 by default).' },
    ],
  },
  {
    title: 'Menus & D-Pad',
    actions: [
      { key: 'Menu', label: 'Pause Menu', pad: 'Menu', description: 'Opens the game pause menu and map.' },
      { key: 'View', label: 'Map / View', pad: 'View', description: 'Sends the View button to open the map. For Quick Navigation, hold D-Pad Down and press Space to cycle cameras. Press F7 for first-person view.' },
      { key: 'DpadUp', label: 'D-Pad Up / Phone', pad: 'D-Up', description: 'Opens phone / navigates up.' },
      { key: 'DpadDown', label: 'D-Pad Down', pad: 'D-Down', description: 'Hold for Quick Navigation. Press Space while holding to cycle cameras.' },
      { key: 'DpadLeft', label: 'D-Pad Left', pad: 'D-Left', description: 'Left contextual action / radio.' },
      { key: 'DpadRight', label: 'Interact / D-Pad Right', pad: 'D-Right', description: 'Context interact, partner menu, and headlights fallback (E or Right).' },
    ],
  },
  {
    title: 'Minigame Right-Stick & Trigger Controls',
    collapsible: true,
    actions: [
      { key: 'RightStickMouse', label: 'Hold for Mouse Right-Stick', pad: '360° RS', description: 'Hold Alt to steer the 360° Right Stick with mouse (auto-activates in detected minigames). Minigame analog triggers: hold U (LT) or O (RT) starting at 50%, adjust LT with 7/8 and RT with 9/0, add Alt outside detected trigger pairs (including vehicle RPM); existing bindings take priority.' },
      { key: 'LookUp', label: 'Right Stick Up', pad: 'RS Up', description: 'Keyboard Right Stick up fallback (I by default).' },
      { key: 'LookDown', label: 'Right Stick Down', pad: 'RS Down', description: 'Keyboard Right Stick down fallback (K by default).' },
      { key: 'LookLeft', label: 'Right Stick Left', pad: 'RS Left', description: 'Keyboard Right Stick left fallback (J by default).' },
      { key: 'LookRight', label: 'Right Stick Right', pad: 'RS Right', description: 'Keyboard Right Stick right fallback (L by default).' },
    ],
  },
]

/** Player-facing primary Graphics tab fields (in clean player priority order). */
export const graphicsTabFields: string[] = [
  'console',
  'resizableBar',
  'display_mode',
  'hdr',
  'hdr_peak_brightness',
  'hdr_black_level',
  'hdr_brightness',
  'hdr_paper_white',
  'resolution',
  'ultrawide',
  'allowTearing',
  'vsync',
  'frame_rate',
  'frame_pacing',
  'texture_detail',
  'texture_sharpness',
  'anisotropic_filtering',
  'full_reflections',
  'gamma',
  'first_person',
  'first_person_fov',
  'first_person_key',
  'perfOverlay',
  'perf_overlay',
  'panel_position',
  'panel_scale',
  'overlay_opacity',
  'menu_scale',
  'panel_key',
  'menu_key',
  'perf_alerts',
  'hidePipelineBanner',
]

export const hdrSliderFields: string[] = [
  'hdr_peak_brightness',
  'hdr_black_level',
  'hdr_brightness',
  'hdr_paper_white',
]

/** DualSense options shown on the Controls page. */
export const dualsenseFields: string[] = [
  'psInput',
  'dsTriggers',
  'dsTriggerStrength',
  'dsLightbar',
  'dsHaptics',
  'left_stick_sensitivity',
  'left_stick_curve',
  'right_stick_sensitivity',
  'right_stick_curve',
]

/** Post-processing & screen effect toggles shown under Graphics. */
export const postfxFields: string[] = [
  'motion_blur',
  'depth_of_field',
  'vignette',
  'aim_vignette',
  'dark_edges',
  'heat_haze',
]

/** World detail & population: lower to cut CPU load in the city (applied live). */
export const worldFields: string[] = ['draw_scale', 'crowd_density', 'traffic_density']

/** Dedicated Upscaling & Frame Gen tab fields. */
export const upscalingTabFields: string[] = [
  'upscaler',
  'upscaler_mode',
  'ray_reconstruction',
  'neural_rendering',
  'neural_rendering_scale',
  'rt_safe_opaque',
  'fg_artifact_guards',
  'upscaler_sharpening',
  'frame_generator',
  'frame_generation',
  'useMfgUnlocker',
  'reflex',
  'vrr_mode',
  'frame_warp',
  'frame_warp_reach',
]

/** Game & everyday paths tab (launch preference + core user directories). */
export const gameTabLaunchFields: string[] = ['gameLanguage', 'virtualMemory', 'discordRpc', 'autoMinimize', 'skipIntro', 'steadierSound', 'weatherFix', 'rainFix', 'rain_fix']
export const gameTabPathKeys: (keyof Paths)[] = ['gameDir', 'larpExe', 'dataDir', 'cacheDir', 'bindings']

/** Advanced tuning fields moved cleanly out of everyday tabs. */
export const advancedEngineFields: string[] = [
  'submitAhead',
  'dlssPreset',
  'dlssInt8',
  'upscaler_sharpener',
  'asyncCompute',
  'lazyPipelines',
  'subrenderWorkers',
  'mipBias',
  'streamBudget',
  'cardBudget',
  'keptMipsMb',
  'dstorageCacheGb',
  'virtualMemory',
  'scaling_mode',
  'taa',
  'motion_blur_limit',
  'motion_blur_scale',
  'sync_interval',
]

export const advancedOverrideFields: string[] = ['mfgUnlocker', 'ultimateEdition', 'viceCityPack']

/** Friendly player-facing description overrides for common settings.ini fields. */
export const friendlyDescriptions: Record<string, string> = {
  display_mode: 'Switch between Borderless, Exclusive Fullscreen, and Windowed (Alt+Enter while playing).',
  hdr: 'Turn on HDR in Windows first. Restart the game to apply.',
  hdr_peak_brightness: 'Set this to the peak brightness of your display.',
  hdr_black_level: 'Lower gives deeper blacks. Raise it if shadows lose detail.',
  hdr_brightness: 'Overall brightness of the picture in HDR.',
  hdr_paper_white: 'Brightness of the HUD, menus and overlays in HDR.',
  perf_alerts: 'Auto Perf Alerts warn on low VRAM headroom or driver limits when the overlay is open.',
  resolution: 'Higher resolutions look sharper and use more video memory.',
  frame_rate: 'Limits FPS for steadier motion.',
  frame_pacing: 'Keeps frames evenly spaced when the game runs below the frame rate limit. May add a little input delay.',
  upscaler: 'Boosts FPS by rendering fewer pixels.',
  upscaler_mode: 'Choose Quality for detail, Performance for speed or DLAA for native resolution.',
  ray_reconstruction: 'Uses DLSS to reduce noise in reflections and lighting.',
  neural_rendering_scale: 'At 25%, the model processes fewer pixels, but lighting and fine detail may look softer. Display resolution stays the same.',
  rt_safe_opaque: 'Experimental (off by default). Treats triangle BLAS geometry as opaque to isolate RDNA3 / RX 7600 any-hit RT hangs; alpha-tested shadows may simplify.',
  fg_artifact_guards: 'Experimental (balanced by default). Sanitizes NaN/Inf/spike motion vectors and tightens hitch/driving resets across DLSS-G, FSR-FG, and XeSS-FG. Strict also zeroes letterbox bars.',
  upscaler_sharpening: 'Adjusts edge sharpness after upscaling.',
  upscaler_sharpener: 'RCAS reduces halos. CAS brings out fine detail.',
  frame_generation: 'Adds extra frames for smoother motion.',
  frame_generator: 'DLSS needs an RTX card. FSR works on most GPUs.',
  reflex: 'Reduces the delay between input and what you see.',
  vrr_mode: 'Coordinates NVIDIA G-SYNC, AMD FreeSync, and Adaptive Sync VRR with Reflex / Anti-Lag 2 frame-ceiling pacing (`floor(Hz - Hz²/3600)`).',
  frame_warp: 'Experimental. Adjusts the camera just before display without moving the HUD. Requires an NVIDIA RTX GPU, nvngx_latewarp.dll (install via Get Runtimes under System) and an active upscaler. Works without Frame Generation or with DLSS Frame Generation. FSR and XeSS Frame Generation are unsupported. Off by default.',
  frame_warp_reach: 'Limits how far Frame Warp can rotate each frame. The default of 1.9° matches the NGX single-pass gather kernel. Higher values may cause artifacts at the edges of the screen.',
  rain_fix: 'Auto follows the launcher toggle. On or Off overrides it and saves with your settings.',
  texture_detail: 'Lower this if you run out of video memory.',
  texture_sharpness: 'Sharp preserves crisp upscaled surface detail; Soft tames shimmering grates and fabrics.',
  anisotropic_filtering: 'Enforces 16x anisotropic sampling across roads, floors, and angled surfaces (applies on launch).',
  full_reflections: 'Forces full-detail ray-traced Ultra reflections across quality tiers at higher GPU cost.',
  motion_blur: 'Blurs movement to make it look smoother.',
  depth_of_field: 'Blurs objects outside the focus area.',
  vignette: 'Darkens the corners of the screen.',
  aim_vignette: 'Darkens corners when aiming or driving fast.',
  dark_edges: 'Turn back on if you see blocky edges.',
  heat_haze: 'Adds a shimmer above hot surfaces.',
  draw_scale: 'Lower this to show fewer distant objects and improve FPS.',
  crowd_density: 'Fewer pedestrians can improve FPS in busy areas.',
  traffic_density: 'Fewer vehicles can improve FPS in busy areas.',
  gamma: 'Adjusts brightness in shadows and midtones.',
  scaling_mode: 'Sets the render resolution when upscaling is off.',
  taa: 'Smooths jagged edges over several frames.',
  motion_blur_limit: 'Limits how far moving objects blur.',
  motion_blur_scale: 'Adjusts the strength of motion blur.',
  sync_interval: 'How many screen refreshes each frame stays visible.',
}

export interface SegmentedOption {
  value: string
  label: string
  matches?: string[]
  disabled?: boolean
  title?: string
}

export const segmentedTitleControls: Record<string, SegmentedOption[]> = {
  display_mode: [
    { value: 'default', label: 'Borderless', matches: ['default', 'borderless'] },
    { value: 'fullscreen', label: 'Fullscreen', matches: ['fullscreen', 'exclusive'] },
    { value: 'windowed', label: 'Windowed' },
  ],
  hdr: [
    { value: 'default', label: 'Off', matches: ['default', 'off'] },
    { value: 'on', label: 'On' },
  ],
  perf_alerts: [
    { value: 'auto', label: 'Auto', matches: ['default', 'auto'] },
    { value: 'always', label: 'Always' },
    { value: 'off', label: 'Off' },
  ],
  perf_overlay: [
    { value: 'off', label: 'Off', matches: ['default', 'off'] },
    { value: 'simple', label: 'Simple' },
    { value: 'full', label: 'Full' },
  ],
  frame_rate: [
    { value: 'default', label: 'Auto' },
    { value: '20', label: '20' },
    { value: '30', label: '30' },
    { value: '40', label: '40' },
    { value: '60', label: '60' },
    { value: '120', label: '120' },
  ],
  upscaler: [
    { value: 'default', label: 'Auto' },
    { value: 'off', label: 'Game Default (TAAU)' },
    { value: 'dlss', label: 'DLSS' },
    { value: 'fsr', label: 'FSR' },
    { value: 'xess', label: 'XeSS' },
  ],
  ray_reconstruction: [
    { value: 'off', label: 'Off', matches: ['default', 'off'] },
    { value: 'on', label: 'On' },
  ],
  neural_rendering: [
    { value: 'off', label: 'Off', matches: ['default', 'off'] },
    { value: 'on', label: 'On' },
  ],
  frame_warp: [
    { value: 'off', label: 'Off', matches: ['default', 'off'] },
    { value: 'on', label: 'On' },
  ],
  neural_rendering_scale: [
    { value: 'default', label: '100%', matches: ['default', '100%'] },
    { value: '75%', label: '75%' },
    { value: '50%', label: '50%' },
    { value: '25%', label: '25%' },
  ],
  rt_safe_opaque: [
    { value: 'off', label: 'Off', matches: ['default', 'off'] },
    { value: 'on', label: 'On' },
  ],
  fg_artifact_guards: [
    { value: 'default', label: 'Balanced', matches: ['default', 'balanced'] },
    { value: 'off', label: 'Off' },
    { value: 'strict', label: 'Strict' },
  ],
  panel_scale: [
    { value: 'default', label: '100%', matches: ['default', '100%'] },
    { value: '75%', label: '75%' },
    { value: '125%', label: '125%' },
    { value: '150%', label: '150%' },
    { value: '200%', label: '200%' },
  ],
  upscaler_sharpener: [
    { value: 'default', label: 'RCAS', matches: ['default', 'rcas'] },
    { value: 'cas', label: 'CAS' },
  ],
  frame_generation: [
    { value: 'default', label: 'Off', matches: ['default', 'off'] },
    { value: '2x', label: '2×' },
    { value: '3x', label: '3×' },
    { value: '4x', label: '4×' },
    { value: '5x', label: '5×' },
    { value: '6x', label: '6×' },
  ],
  frame_generator: [
    { value: 'default', label: 'Auto' },
    { value: 'dlss', label: 'DLSS' },
    { value: 'fsr', label: 'FSR' },
    { value: 'xess', label: 'XeSS' },
  ],
  reflex: [
    { value: 'default', label: 'Auto' },
    { value: 'off', label: 'Off' },
    { value: 'on', label: 'On' },
    { value: 'boost', label: 'Boost' },
  ],
  vrr_mode: [
    { value: 'default', label: 'Auto (Hardware VRR)', matches: ['default', 'auto'] },
    { value: 'gsync', label: 'NVIDIA G-SYNC' },
    { value: 'freesync', label: 'AMD FreeSync' },
    { value: 'off', label: 'Off' },
  ],
  texture_detail: [
    { value: 'default', label: 'Full', matches: ['default', 'full'] },
    { value: '1 level down', label: '−1 Level' },
    { value: '2 levels down', label: '−2 Levels' },
  ],
  texture_sharpness: [
    { value: 'default', label: 'Sharp', matches: ['default', 'sharp'] },
    { value: 'soft', label: 'Soft' },
    { value: 'off', label: 'Off' },
  ],
  anisotropic_filtering: [
    { value: 'default', label: 'Off', matches: ['default', 'off'] },
    { value: 'on', label: '16× On' },
  ],
  full_reflections: [
    { value: 'default', label: 'Off', matches: ['default', 'off'] },
    { value: 'on', label: 'Full Ultra' },
  ],
  taa: [
    { value: 'default', label: 'Auto' },
    { value: '0', label: 'Off (0)' },
    { value: '1', label: '1' },
    { value: '2', label: '2' },
  ],
  motion_blur: [
    { value: 'default', label: 'Auto' },
    { value: 'off', label: 'Off' },
    { value: 'on', label: 'On' },
  ],
}

export function isBinarySwitchDef(def: Definition): boolean {
  return def.choices.length === 2 && def.choices[0] === 'off' && def.choices[1] === 'on'
}

export function advancedGroup({ key }: Definition): string {
  if (key.includes('shadow') || key.startsWith('rt_') || key === 'bvh_quality') return 'Shadows & Ray Tracing'
  if (
    /(lighting|illumination|transmission|subsurface|volumetrics|lens_flares|timecycle)/.test(key) &&
    !key.startsWith('water_')
  ) {
    return 'Lighting & Global Illumination'
  }
  if (/(water|mirror|reflection|ssro)/.test(key)) return 'Water & Reflections'
  if (key.startsWith('vehicle_') || key.startsWith('ped_')) return 'World, Vehicles & Peds'
  if (/(lod|texture|tex_|mip|cull|imposter)/.test(key) && !key.startsWith('weapon_')) return 'LOD & Streaming'
  return 'World, Vehicles & Peds'
}

export const advancedGroups = [
  'Shadows & Ray Tracing',
  'Lighting & Global Illumination',
  'Water & Reflections',
  'LOD & Streaming',
  'World, Vehicles & Peds',
]

export const runtimeHighlights: Record<string, string> = {
  agility: 'Core D3D12',
  sdl: 'Window & Input',
  dlss: 'RTX Upscaling',
  'dlss-rr': 'RTX Ray Reconstruction',
  'dlss-latewarp': 'RTX Reflex 2 Frame Warp',
  'dlss-nr': 'DLSS 5 Neural Rendering (RTX 50)',
  'dlss-nr-compat': 'DLSS 5 Neural Rendering (RTX 20/30/40)',
  'dlss-int8': 'RTX 20/30 INT8 Acceleration',
  fsr: 'Universal FSR',
  xess: 'Intel XeSS SR + FG',
  streamline: 'DLSS Frame Gen + Reflex',
  mfg: 'RTX 20/30/40 DLSS FG Unlocker',
}

/* Crisp 1.5px stroke monochrome SVG icons (100% inline, CSP 'self' compliant) */
export const icons = {
  setup: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 1.8 13.2 4v3.6c0 3.1-2.2 5.6-5.2 6.6-3-1-5.2-3.5-5.2-6.6V4L8 1.8Z"/><path d="m5.6 8 1.7 1.7 3.2-3.4"/></svg>`,
  brand: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" aria-hidden="true"><rect x="3" y="3" width="18" height="18" rx="3"/><path d="M8 7v10M16 7v10M8 12h8" stroke-linecap="round" stroke-linejoin="round"/></svg>`,
  play: `<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M4.2 2.8a.6.6 0 0 1 .9-.52l8.1 4.8a.6.6 0 0 1 0 1.04l-8.1 4.8a.6.6 0 0 1-.9-.52V2.8Z"/></svg>`,
  stop: `<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><rect x="3.5" y="3.5" width="9" height="9" rx="1.2"/></svg>`,
  shaders: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.2 13.5 5.4v5.2L8 13.8 2.5 10.6V5.4L8 2.2Z"/><path d="M2.5 5.4 8 8.6l5.5-3.2M8 8.6v5.2"/></svg>`,
  settings: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><path d="M2.5 4.2h11M2.5 8h11M2.5 11.8h11"/><circle cx="5.5" cy="4.2" r="1.5" fill="var(--bg-elevated)"/><circle cx="10.5" cy="8" r="1.5" fill="var(--bg-elevated)"/><circle cx="6.8" cy="11.8" r="1.5" fill="var(--bg-elevated)"/></svg>`,
  runtimes: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2 13.5 5 8 8 2.5 5 8 2Z"/><path d="M2.5 8 8 11l5.5-3"/><path d="M2.5 11 8 14l5.5-3"/></svg>`,
  console: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2" y="2.5" width="12" height="11" rx="1.8"/><path d="M4.8 6.4 7 8.4l-2.2 2M8.4 10.4h2.8"/></svg>`,
  palette: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true"><circle cx="8" cy="8" r="5.8"/><path d="M8 2.2a5.8 5.8 0 0 1 0 11.6V2.2Z" fill="currentColor"/></svg>`,
  search: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><circle cx="7.2" cy="7.2" r="4.5"/><path d="m10.8 10.8 2.8 2.8"/></svg>`,
  revert: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 5.5H10a3.5 3.5 0 1 1 0 7H6.5"/><path d="M6.2 3.2 3.8 5.5l2.4 2.3"/></svg>`,
  folder: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2 4.2A1.2 1.2 0 0 1 3.2 3h3l1.3 1.5h5.3A1.2 1.2 0 0 1 14 5.7v6.1a1.2 1.2 0 0 1-1.2 1.2H3.2A1.2 1.2 0 0 1 2 11.8V4.2Z"/></svg>`,
  copy: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="5.5" y="5.5" width="8" height="8" rx="1.2"/><path d="M10.5 5.5V3.7A1.2 1.2 0 0 0 9.3 2.5H3.7a1.2 1.2 0 0 0-1.2 1.2v5.6a1.2 1.2 0 0 0 1.2 1.2h1.8"/></svg>`,
  check: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m3.5 8.4 3 3 6-6.4"/></svg>`,
  shieldCheck: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2 13 4v4c0 3.1-2.1 5.1-5 6-2.9-.9-5-2.9-5-6V4l5-2Z"/><path d="m5.8 8.1 1.5 1.5 3.1-3.3"/></svg>`,
  chevron: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m4.5 6.2 3.5 3.6 3.5-3.6"/></svg>`,
  close: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" aria-hidden="true"><path d="m4.2 4.2 7.6 7.6M11.8 4.2l-7.6 7.6"/></svg>`,
  spark: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.2v11.6M2.2 8h11.6M4.2 4.2l7.6 7.6M11.8 4.2l-7.6 7.6"/></svg>`,
  refresh: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M13 8a5 5 0 1 1-1.3-3.4L13 6"/><path d="M13 2.8V6H9.8"/></svg>`,
  download: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.5v7.8M5 7.5 8 10.6l3-3.1M3 13h10"/></svg>`,
  upload: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 10.5V2.7M5 5.6 8 2.5l3 3.1M3 13h10"/></svg>`,
  info: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><circle cx="8" cy="8" r="5.8"/><path d="M8 7.3v3.5"/><circle cx="8" cy="5.1" r=".6" fill="currentColor" stroke="none"/></svg>`,
  arrowRight: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3.5 8h9M8.8 4.2 12.5 8l-3.7 3.8"/></svg>`,
  chat: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M1.8 3.6A1.4 1.4 0 0 1 3.2 2.2h6.2a1.4 1.4 0 0 1 1.4 1.4v3.8a1.4 1.4 0 0 1-1.4 1.4H5.6L3.2 10.6V8.8A1.4 1.4 0 0 1 1.8 7.4V3.6Z"/><path d="M12.6 5.6h.2a1.4 1.4 0 0 1 1.4 1.4v3.6a1.4 1.4 0 0 1-1.4 1.4v1.8l-2.4-1.8H7.8a1.4 1.4 0 0 1-1.3-.9"/></svg>`,
  upi: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2.2" y="2.2" width="4.4" height="4.4" rx="1"/><rect x="9.4" y="2.2" width="4.4" height="4.4" rx="1"/><rect x="2.2" y="9.4" width="4.4" height="4.4" rx="1"/><path d="M9.6 9.6h1.6v1.6H9.6zM12.4 9.6h1.4M9.6 13.6h4.2M13.6 11.4v2.2"/></svg>`,
  winMin: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><path d="M3.5 8.5h9"/></svg>`,
  winFullscreen: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2.5 5.8V2.5h3.3M10.2 2.5h3.3v3.3M13.5 10.2v3.3h-3.3M5.8 13.5H2.5v-3.3"/></svg>`,
  winMax: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" aria-hidden="true"><rect x="3.5" y="3.5" width="9" height="9" rx="1"/></svg>`,
  winRestore: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" aria-hidden="true"><rect x="3.2" y="5" width="7.8" height="7.8" rx="1"/><path d="M5.5 5V3.8a1 1 0 0 1 1-1h5.8a1 1 0 0 1 1 1v5.8a1 1 0 0 1-1 1H11"/></svg>`,
  winClose: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" aria-hidden="true"><path d="m4 4 8 8M12 4l-8 8"/></svg>`,
  mods: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5.5 2.5h5v2.2a1.3 1.3 0 0 1 1.3 1.3h1.7v4.5H11v2a1.3 1.3 0 0 1-1.3 1.3H5.5v-2.2A1.3 1.3 0 0 1 4.2 10.3H2.5V5.8h2V3.8a1.3 1.3 0 0 1 1-1.3Z"/></svg>`,
  credits: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 13.5S2.5 10 2.5 5.8A3 3 0 0 1 8 4.1a3 3 0 0 1 5.5 1.7C13.5 10 8 13.5 8 13.5Z"/></svg>`,
  whatsNew: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 1.8 9.6 5.6 13.6 7 9.6 8.4 8 12.2 6.4 8.4 2.4 7 6.4 5.6 8 1.8Z"/><path d="M12.5 11.2v2.6M11.2 12.5h2.6"/></svg>`,
  github: `<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M8 1.4a6.6 6.6 0 0 0-2.09 12.86c.33.06.45-.14.45-.32v-1.24c-1.83.4-2.22-.77-2.22-.77-.3-.76-.73-.96-.73-.96-.6-.41.05-.4.05-.4.66.05 1.01.68 1.01.68.59 1.01 1.54.72 1.92.55.06-.43.23-.72.42-.88-1.46-.17-3-.73-3-3.25 0-.72.26-1.31.68-1.77-.07-.17-.3-.84.06-1.75 0 0 .56-.18 1.82.68a6.3 6.3 0 0 1 3.3 0c1.26-.86 1.82-.68 1.82-.68.36.91.13 1.58.06 1.75.42.46.68 1.05.68 1.77 0 2.53-1.54 3.08-3.01 3.24.24.21.45.62.45 1.25v1.85c0 .18.12.39.46.32A6.6 6.6 0 0 0 8 1.4Z"/></svg>`,
  youtube: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round" aria-hidden="true"><rect x="1.8" y="3.6" width="12.4" height="8.8" rx="2.4"/><path d="M6.7 6.1 10.4 8l-3.7 1.9V6.1Z" fill="currentColor" stroke="none"/></svg>`,
  discord: `<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M13.1 3.5a11 11 0 0 0-2.7-.85l-.2.4a10 10 0 0 1 1.9.72 8 8 0 0 0-4.1-.92 8 8 0 0 0-4.1.92 10 10 0 0 1 1.9-.72l-.2-.4a11 11 0 0 0-2.7.85C1.4 5.9 1 8.2 1.2 10.5c1.1.82 2.2 1.32 3.3 1.65l.48-.68c-.6-.2-1.15-.48-1.65-.82l.27-.2a7.5 7.5 0 0 0 4.4 1.1 7.5 7.5 0 0 0 4.4-1.1l.27.2c-.5.34-1.05.62-1.65.82l.48.68c1.1-.33 2.2-.83 3.3-1.65.25-2.6-.42-4.9-1.7-7ZM5.7 9.4c-.58 0-1.06-.52-1.06-1.16 0-.64.46-1.16 1.06-1.16s1.08.52 1.06 1.16c0 .64-.47 1.16-1.06 1.16Zm4.6 0c-.58 0-1.06-.52-1.06-1.16 0-.64.46-1.16 1.06-1.16s1.08.52 1.06 1.16c0 .64-.47 1.16-1.06 1.16Z"/></svg>`,
  fluxer: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8.8 1.8 3.6 8.8h4.1L6.9 14.2l5.5-7H8.2l.6-5.4Z"/></svg>`,
}

// Mirror the title presets. Runtime eligibility also requires working DLSS and
// verified memory budgets for the output that the game actually creates.
const seriesSNative = new Set(['1280x720', '1280x800', '1664x936', '1680x1050', '1920x1080', '1920x1200', '2560x1440'])
const listedResolutions: [number, number][] = [
  [1280, 720], [1280, 800], [1664, 936], [1680, 1050], [1920, 1080], [1920, 1200],
  [2560, 1440], [2560, 1600], [3440, 1440], [3840, 2160], [3840, 2400],
]

export function outputSize(profile: string, resolution: string, hw?: Hardware, ultrawide = false): string {
  if (resolution !== 'default') return resolution
  const w = hw?.displayWidth ?? 0
  const h = hw?.displayHeight ?? 0
  if (ultrawide && w >= 640 && w <= 7680 && h >= 360 && h <= 4320) {
    return `${w}x${h}`
  }
  const x = profile === 'series-x'
  if (w <= 0 || h <= 0) return x ? '3840x2160' : '1920x1080'
  const cap = x ? 3840 * 2400 : 2560 * 1440
  let best: [boolean, number, string] | undefined
  for (const [rw, rh] of listedResolutions) {
    if (rw > w || rh > h || rw * rh > cap) continue
    const sameAspect = rw * h === rh * w
    const area = rw * rh
    if (!best || (sameAspect && !best[0]) || (sameAspect === best[0] && area > best[1])) {
      best = [sameAspect, area, `${rw}x${rh}`]
    }
  }
  return best ? best[2] : '1280x720'
}

export function defaultUpscalerMode(profile: string): string {
  return profile === 'series-s' ? 'quality' : 'performance'
}

export function allowsNative(profile: string, resolution: string, upscaler: string, nvidia: boolean, hw?: Hardware, ultrawide = false): boolean {
  if (profile !== 'series-s') return true
  return nvidia && (upscaler === 'dlss' || upscaler === 'default')
    && seriesSNative.has(outputSize(profile, resolution, hw, ultrawide))
}

export function fovSlider(
  choices: string[],
  value: string,
  defaultLabel: string,
  format = (choice: string) => `${choice}°`,
) {
  const index = choices.indexOf(value) + 1
  const max = choices.length
  return {
    index,
    min: 0,
    max,
    isDefault: index === 0,
    text: index ? format(choices[index - 1]) : defaultLabel,
    pct: max ? (100 * index) / max : 0,
  }
}

export function fovSetting(choices: string[], position: number): string {
  return choices[position - 1] ?? 'default'
}

const renderScales = new Map([
  ['default', 0.5], ['native', 1], ['ultra quality', 0.77], ['quality', 2 / 3],
  ['balanced', 0.58], ['performance', 0.5], ['ultra performance', 1 / 3],
])

// Preview the requested size. F9 reports the actual dispatch after any backend fallback.
export function renderDimensions(profile: string, resolution: string, mode: string, upscaler: string, nvidia: boolean, hw?: Hardware, ultrawide = false): string {
  const output = outputSize(profile, resolution, hw, ultrawide)
  const backend = upscaler === 'default' ? (nvidia ? 'dlss' : 'fsr') : upscaler
  const effective = mode === 'native' && !allowsNative(profile, resolution, upscaler, nvidia, hw, ultrawide) ? 'quality' : mode
  const scale = renderScales.get(effective)
  if (!scale || !/^\d+x\d+$/.test(output) || !['dlss', 'fsr', 'xess'].includes(backend)) return ''
  const unit = backend === 'dlss' && scale === 1 ? 1 : 16
  return output.split('x').map(Number).map(side =>
    Math.max(1, Math.min(Math.floor(side / unit), Math.round(side * Math.fround(scale) / unit))) * unit
  ).join('×')
}
