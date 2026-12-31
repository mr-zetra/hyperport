export type Values = Record<string, string>
export type Language =
  | 'auto'
  | 'ar'
  | 'en'
  | 'zh-CN'
  | 'zh-TW'
  | 'es'
  | 'pt-BR'
  | 'fr'
  | 'de'
  | 'ru'
  | 'it'
  | 'pl'
  | 'tr'
  | 'ko'
export type Tab = 'Play' | 'Setup' | 'Settings' | 'Runtimes' | 'Mods' | 'Console' | 'WhatsNew' | 'Credits'
export type ProcessKind = 'play' | 'shaders' | 'profile'
export type SettingsTab = 'graphics' | 'upscaling' | 'keybinds' | 'game' | 'advanced'
export type SprintMode = 'click' | 'hold' | 'tap' | 'holda'
export type PromptStyle = 'auto' | 'keys' | 'xbox' | 'playstation'
export type AutoCenterMode = 'auto' | 'off' | 'on'
export type LogFilter = 'all' | 'game' | 'shaders'
export type PresetId = 'zetra-green' | 'ember' | 'obsidian' | 'paper' | 'zinc' | 'chalk' | 'ink'
export type BackendPresetId = 'zetra-green' | 'ember' | 'obsidian' | 'paper' | 'zinc' | 'chalk'

export interface Paths {
  gameDir: string
  larpExe: string
  dataDir: string
  cacheDir: string
  bindings: string
  shaderReplace: string
}

export interface LaunchOptions {
  console: string
  resolution: string
  skipIntro: boolean
  streamBudget: number | null
  cardBudget: number | null
  keptMipsMb: number | null
  ultimateEdition: boolean
  viceCityPack: boolean
  dlssPreset: string
  dlssInt8: string
  rt: string
  mipBias: number | null
  subrenderWorkers: number
  lazyPipelines: boolean
  perfOverlay: boolean
  hidePipelineBanner: boolean
  autoMinimize: boolean
  gameLanguage: string
  ultrawide: boolean
  allowTearing: boolean
  vsync: boolean
  asyncCompute: boolean
  steadierSound: boolean
  weatherFix: boolean
  rainFix: boolean
  psInput: 'auto' | 'native' | 'sdl'
  dsTriggers: boolean
  dsTriggerStrength: string
  dsLightbar: string
  dsHaptics: boolean
  dstorageCacheGb: number | null
  useMfgUnlocker: boolean
  mfgUnlocker: string
  virtualMemory: 'auto' | 'balanced' | 'high'
  shaderPrepMode: 'full' | 'balanced' | 'fast'
  resizableBar: 'off' | 'on'
  dstorageNvme: boolean
  submitAhead: boolean
  discordRpc: boolean
  discordAppId: string
}

export interface Theme {
  preset: string
  colors: Values
}

export type UpdateChannel = 'stable' | 'rc'
export type ServerEnv = 'main' | 'testing'

export interface Config {
  paths: Paths
  launch: LaunchOptions
  theme: Theme
  language: Language
  updateChannel: UpdateChannel
  preparedRuntimeStamp: string
  autoSetupDone?: boolean
  migratedV050Fps60?: boolean
  migratedV051Fps60?: boolean
  serverEnv: ServerEnv
  serverUrl: string
  telemetryOptIn: boolean
  sfxEnabled?: boolean
  musicEnabled?: boolean
  audioVolume?: number
  sfxVolume?: number
  musicVolume?: number
  musicPreset?: 'emerald' | 'obsidian' | 'pulse'
}

export interface Definition {
  key: string
  label: string
  description: string
  choices: string[]
  defaultDetail: string | null
  advanced: boolean
  launchOnly: boolean
}

export interface Bootstrap {
  appVersion: string
  clientVersion: string | null
  runtimeStamp: string
  systemLanguage: string | null
  config: Config
  configPath: string
  defaultLaunch: LaunchOptions
  definitions: Definition[]
  notice: string | null
}

export interface PreviousRelease {
  version: string
  tag: string
  name: string
  releaseUrl: string
  assetUrl: string
  assetSize: number
  checksumsUrl: string
}

export interface ReleaseTrack {
  version: string
  tag: string
  releaseName: string
  releaseUrl: string
  updateAvailable: boolean
  isTester: boolean
  notes: string
  launcherNotes: string[]
  clientNotes: string[]
  fixes: string[]
  contributors: string[]
  assetUrl: string | null
  assetSize: number | null
  checksumsUrl: string | null
}

export interface UpdateInfo {
  currentVersion: string
  clientVersion: string | null
  latestVersion: string
  latestStableVersion?: string | null
  latestStableUrl?: string | null
  latestRcVersion?: string | null
  latestRcUrl?: string | null
  channel: UpdateChannel
  updateAvailable: boolean
  isTester: boolean
  releaseName: string
  releaseUrl: string
  notes: string
  launcherNotes: string[]
  clientNotes: string[]
  fixes: string[]
  contributors: string[]
  stableRelease?: ReleaseTrack | null
  rcRelease?: ReleaseTrack | null
  assetUrl: string | null
  assetSize: number | null
  checksumsUrl: string | null
  previousReleases?: PreviousRelease[]
  source?: string
}

export interface UpdateProgress {
  stage: string
  message: string
  bytes: number
  total: number | null
}

export interface Hardware {
  gpu: string | null
  vramBytes: number | null
  displayWidth?: number | null
  displayHeight?: number | null
  logicalCores: number
  os: string
  arch?: string
  vendorId?: number | null
  platformLabel?: string | null
  driver?: string | null
}

export interface ServerOverview {
  online: boolean
  channel: ServerEnv
  serverUrl: string
  playersOnline: number
  mainPlayers: number
  testingPlayers: number
  latestVersion: string | null
  mirrorHealthy: boolean
  message: string | null
}

export interface ReportReceipt {
  ticketId: string
  channel: ServerEnv
  serverUrl: string
  message: string
}

export interface RepairOption {
  id: string
  label: string
  action: string
  primary: boolean
}

export interface ProcessStatus {
  kind: ProcessKind
  active: boolean
  message: string
  done: number | null
  total: number | null
  failed: boolean
  repairOptions?: RepairOption[]
}

export interface LogLine {
  source: string
  text: string
}

export interface StoredLogLine extends LogLine {
  category: 'game' | 'shaders'
  timestamp: string
}

export interface Package {
  id: string
  title: string
  detail: string
  folder: string
  status: 'Verified' | 'Installed' | 'Missing'
  missing: string[]
  mismatched: string[]
}

export interface RuntimeProgress {
  id: string
  message: string
  bytes: number
  total: number | null
}

export interface RuntimeUpdateStatus {
  id: string
  title: string
  installedVersion: string
  latestVersion: string
  hasUpdate: boolean
  releaseUrl: string
  downloadUrl?: string | null
  assetName?: string | null
  error?: string | null
}

export interface DiscordStatus {
  enabled: boolean
  connected: boolean
  playing: boolean
  appId: string
  pipeName?: string | null
  detail: string
}

export interface PathCheckState {
  state: 'ok' | 'missing' | 'optional' | 'error'
  detail: string
}

export interface ShaderStats {
  translated: number | null
  total: number | null
  cached: number | null
  pipelines: number | null
}

export interface LiveTelemetry {
  startedAt: number | null
  fps: number | null
  frameMs: number | null
  hasIntervalTotal?: boolean
}

export interface VramObserved {
  schema: number
  gpu: string
  driverVersion: string
  console: string
  resolution: string
  dlssPreset: string
  dlssInt8: string
  streamBudget: number
  cardBudget: number
  keptMipsMb: number
  upscaler: string
  upscalerMode: string
  scalingMode: string
  rayReconstruction: string
  frameGeneration: string
  frameGenerator: string
  textureDetail: string
  frameWarp: string
  neuralRendering: string
  neuralRenderingScale: string
  bvhQuality: string
  vehicleMaxTextureQuality: string
  proDetail: boolean
  windows: number
  peakUsedMb: number
  medianUsedMb: number
  medianBudgetMb: number
  maxPressureLevel: number
  overTargetSamples: number
  totalSamples: number
}

export interface Bindings {
  /** bindings.ini `Enabled`; false when the user turned built-in mouse & keyboard off (e.g. for custom input hooks). Not editable in the UI, only round-tripped. */
  enabled: boolean
  sensitivity: number
  nativeAim: boolean
  aimSensitivity: number
  invertY: boolean
  menuMouse: boolean
  prompts: PromptStyle
  keyboardDriving: boolean
  vehicleAutoCenter: AutoCenterMode
  nativeActions: boolean
  wheelWeaponSwitch: boolean
  sprintMode: SprintMode
  keys: Record<string, string[]>
}

export interface BindingsPayload {
  path: string
  exists: boolean
  bindings: Bindings
}

export interface SetupCheck {
  id: string
  title: string
  status: 'ok' | 'warn' | 'bad' | 'info'
  detail: string
  fix?: string | null
  admin: boolean
  reboot: boolean
}

export interface SaveSource {
  dataDir: string
  label: string
  slots: number
  newest: number
}

export interface GithubCommunityStats {
  stargazersCount: number
  forksCount: number
  totalDownloads: number
  releaseCount: number
  latestTag: string | null
  fetchedAtEpoch: number
  online: boolean
}
