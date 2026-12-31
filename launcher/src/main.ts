import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { open } from '@tauri-apps/plugin-dialog'
import { evaluateConfigFit, fitSignature, trimEdits, type ConfigFit } from './budget'
import {
  advancedEngineFields,
  allowsNative,
  outputSize,
  renderDimensions,
  advancedGroup,
  advancedGroups,
  advancedOverrideFields,
  autoCenterOptions,
  fovSetting,
  fovSlider,
  friendlyDescriptions,
  gameTabLaunchFields,
  dualsenseFields,
  gameTabPathKeys,
  graphicsTabFields,
  hdrSliderFields,
  icons,
  isBinarySwitchDef,
  keybindGroups,
  launchFields,
  pathFields,
  postfxFields,
  worldFields,
  promptStyleOptions,
  runtimeHighlights,
  segmentedTitleControls,
  settingsTabs,
  sprintModeOptions,
  upscalingTabFields,
  type LaunchFieldMeta,
  type SegmentedOption,
} from './controls'
import { getLanguage, LAUNCHER_LANGUAGES, setLanguage, t } from './i18n'
import {
  applyThemeToDocument,
  buildThemeForPreset,
  contrastInkForHex,
  CORE_TOKEN_KEYS,
  detectActivePreset,
  formatCssTokensSnippet,
  getPreset,
  hasCustomTokenOverrides,
  isValidHex,
  normalizeHex,
  PALETTE_PRESETS,
  resolveEffectiveTokens,
  THEME_TOKENS,
} from './palette'
import type {
  AutoCenterMode,
  Bindings,
  BindingsPayload,
  Bootstrap,
  Config,
  Definition,
  DiscordStatus,
  GithubCommunityStats,
  Hardware,
  LaunchOptions,
  LiveTelemetry,
  LogFilter,
  LogLine,
  Package,
  PathCheckState,
  Paths,
  PresetId,
  PreviousRelease,
  ProcessKind,
  ProcessStatus,
  PromptStyle,
  ReleaseTrack,
  RepairOption,
  ReportReceipt,
  RuntimeProgress,
  RuntimeUpdateStatus,
  SaveSource,
  ServerEnv,
  ServerOverview,
  SetupCheck,
  SettingsTab,
  ShaderStats,
  SprintMode,
  StoredLogLine,
  Tab,
  UpdateChannel,
  UpdateInfo,
  UpdateProgress,
  Values,
  VramObserved,
} from './types'
import { backendText } from './backend-text'
import { launcherAudio, type MusicPreset } from './audio'
import hyperportLogo from './assets/logo-nobg.png'
import upiQrImage from './assets/upi_qr.jpeg'
import './theme.css'
import './style.css'
import './shell.css'
import './hyperport-ui.css'
import './vram-fit.css'

const TABS: { id: Tab; label: string; icon: string }[] = [
  { id: 'Play', label: 'Play', icon: icons.play },
  { id: 'Setup', label: 'PC Setup', icon: icons.setup },
  { id: 'Settings', label: 'Settings', icon: icons.settings },
  { id: 'Runtimes', label: 'Runtimes', icon: icons.runtimes },
  { id: 'Mods', label: 'Mods', icon: icons.mods },
  { id: 'Console', label: 'Console', icon: icons.console },
  { id: 'WhatsNew', label: "What's New", icon: icons.whatsNew },
  { id: 'Credits', label: 'Credits', icon: icons.credits },
]

const TITLE_CASE: Values = {
  default: 'Auto',
  borderless: 'Borderless',
  fullscreen: 'Fullscreen',
  windowed: 'Windowed',
  dlss: 'DLSS',
  fsr: 'FSR',
  xess: 'XeSS',
  rcas: 'RCAS',
  cas: 'CAS',
  off: 'Off',
  on: 'On',
  boost: 'Boost',
  hardware: 'Hardware',
  native: 'Native / DLAA',
  quality: 'Quality',
  balanced: 'Balanced',
  performance: 'Performance',
  'ultra quality': 'Ultra Quality',
  'ultra performance': 'Ultra Performance',
  '2x': '2×',
  '3x': '3×',
  '4x': '4×',
  '5x': '5×',
  '6x': '6×',
  dx12: 'DirectX 12 (Primary)',
  vulkan: 'Vulkan (Experimental)',
  low: 'Low',
  medium: 'Medium',
  high: 'High',
  ultra: 'Ultra',
  full: 'Full',
}

// Retain every log line in memory (no first-line deletion at 1,500 or 50,000 lines),
// while rendering a 500-row slice into the DOM for smooth scrolling.
const CONSOLE_DOM_WINDOW = 500
const app = document.querySelector<HTMLDivElement>('#app')!

/* Application State */
let boot: Bootstrap
let config: Config
let tab: Tab = 'Play'
let hardware: Hardware | undefined
let values: Values = {}
let definitions = new Map<string, Definition>()
let process: ProcessStatus | undefined
let starting = false
let stopping = false
let runtimeBusy = false
let runtimeLoading = false
let runtimeProgress: RuntimeProgress | undefined
let updateInfo: UpdateInfo | undefined
let updateChecking = false
let updateInstalling = false
let updateProgress: UpdateProgress | undefined
let updateDismissed = false
let updatePanelOpen = false
let pendingPlayAfterShaders: string | null = null
let lastAutoTelemetryAt = 0
let packages: Package[] = []
let runtimesChecked = false
let runtimeUpdates: RuntimeUpdateStatus[] = []
let runtimeUpdateChecking = false
let discordRpcStatus: DiscordStatus | undefined
let runtimeRequest = 0
let settingsRequest = 0
let configQueue: Promise<void> = Promise.resolve()
let settingsQueue: Promise<void> = Promise.resolve()
let pendingSettingWrites: Values = {}
let settingFlushTimer: number | undefined
let savingCount = 0
let saveFlashText = ''
let saveFlashTimer: number | undefined
let ready = false
let pathStates: Record<keyof Paths, PathCheckState> = {
  gameDir: { state: 'missing', detail: 'Checking…' },
  larpExe: { state: 'missing', detail: 'Checking…' },
  dataDir: { state: 'missing', detail: 'Checking…' },
  cacheDir: { state: 'missing', detail: 'Checking…' },
  bindings: { state: 'optional', detail: 'Optional' },
  shaderReplace: { state: 'optional', detail: 'Auto' },
}
type NoticeAction = { label: string; action: string; primary?: boolean }
let notice: { text: string; error: boolean; actions?: NoticeAction[] } | undefined
let logLines: StoredLogLine[] = []
let logFilter: LogFilter = 'all'
let logSearch = ''
let autoScroll = true
let consoleWindowEnd: number | null = null
let fpsSessionSamples: number[] = []
let search = ''
let settingsTab: SettingsTab = 'graphics'
let untestedOpen = false
let paletteOpen = false
let tokensOpen = false
let colorSaveTimer: number | undefined
let copyFeedbackTimer: number | undefined
let bindingsState: Bindings | undefined
let bindingsPath = ''
let bindingsExists = false
let bindingsLoading = false
let bindingsError: string | undefined
let bindingsSaveTimer: number | undefined
let capturingBind: { action: string; index: number | null } | null = null
let lookKeysOpen = false

let telemetry: LiveTelemetry = { startedAt: null, fps: null, frameMs: null, hasIntervalTotal: false }
let vramObserved: VramObserved | undefined
let vramDetailsOpen = false
let shaderStats: ShaderStats = { translated: null, total: null, cached: null, pipelines: null }
let shaderPipelineSum = 0
interface ShaderPrepResult {
  mode: string
  status: string
  translated: number
  total: number
  cached: number
  pipelines: number
  elapsed: string
}
let lastShaderPrepResult: ShaderPrepResult | null = null

interface ExtractedErrorsResult {
  scannedFiles: number
  errorCount: number
  lines: string[]
  savedPath: string
}

interface ModEntry {
  name: string
  path: string
  kind: string
  enabled: boolean
  source: string
  readOnly?: boolean
  orderIndex?: number
  conflict?: string | null
}

interface ModRepoStatus {
  id: string
  title: string
  detail: string
  repoUrl: string
  primaryFile: string
  installed: boolean
  enabled: boolean
  installedVersion: string
  latestVersion: string | null
  hasUpdate: boolean
  releaseUrl: string
  downloadUrl: string | null
  assetName: string | null
  error: string | null
}

let extractedErrors: ExtractedErrorsResult | null = null
let modList: ModEntry[] | null = null
let modsLoading = false
let modCatalog: ModRepoStatus[] | null = null
let modCatalogChecking = false
let modBusyId: string | null = null
let modProgress: { id: string; message: string; bytes: number; total: number | null } | null = null

type ReleaseCategory = 'new' | 'improved' | 'changed' | 'fixed'
type ReleaseFilter = 'all' | ReleaseCategory

let selectedReleaseId = 'v0.7.5'
let releaseFilter: ReleaseFilter = 'all'
let creditsSubTab: 'credits' | 'licenses' = 'credits'
let githubStats: GithubCommunityStats | null = null
let githubStatsLoading = false
let settingsLoaded = false
let hardwarePending = true
let serverOverview: ServerOverview | null = null
let serverSyncBusy = false
let reportModalOpen = false
let upiModalOpen = false
let reportSubmitting = false
let reportReceipt: ReportReceipt | null = null
let reportDraftTitle = ''
let reportDraftDesc = ''

const VRAM_DISMISS_KEY = 'hyperport.dismissedVramFit'
let dismissedVramFit: string | null = null
try {
  dismissedVramFit = localStorage.getItem(VRAM_DISMISS_KEY)
} catch {
  // Ignore unavailable session storage
}
let lastVramTrim: { signature: string; dataDir: string; undo: ReturnType<typeof trimEdits>['undo'] } | undefined

function rememberVramDismissal(sig: string | null): void {
  dismissedVramFit = sig
  try {
    if (sig) localStorage.setItem(VRAM_DISMISS_KEY, sig)
    else localStorage.removeItem(VRAM_DISMISS_KEY)
  } catch {
    // Session only
  }
}

function fitValues(): Values {
  return { ...values, ...pendingSettingWrites }
}

function currentFit(): ConfigFit {
  const readyHw = settingsLoaded && !hardwarePending ? hardware : undefined
  if (readyHw) {
    const key = fitSignature(readyHw, config, fitValues())
    if (dismissedVramFit && dismissedVramFit !== key) rememberVramDismissal(null)
    if (lastVramTrim && (lastVramTrim.signature !== key || lastVramTrim.dataDir !== config.paths.dataDir)) {
      lastVramTrim = undefined
    }
  }
  return evaluateConfigFit(readyHw, config, fitValues(), vramObserved)
}

function formatFitNum(v: number): string {
  return v.toLocaleString(getLanguage(), { minimumFractionDigits: 1, maximumFractionDigits: 1 })
}

function fitReasonText({ key, params }: ConfigFit['reasons'][number]): string {
  return tx(key, ...params.map(p => (Number.isFinite(Number(p)) ? formatFitNum(Number(p)) : p)))
}

function renderFitBar(fit: ConfigFit): string {
  if (!fit.budget_gb) return ''
  const scale = Math.max(fit.estimated_gb, fit.total_vram_gb, fit.budget_gb)
  const percent = (gb: number) => (100 * gb) / scale
  const shade = (index: number) => '--shade:' + [78, 48, 100, 59, 90, 52, 100][index % 7] + '%'
  const last = fit.observed
  const uncertainty = last ? 0.15 : 0.3
  const low = formatFitNum(Math.max(0, fit.estimated_gb - uncertainty))
  const high = formatFitNum(fit.estimated_gb + uncertainty)
  const rangeText = tx('About {0}-{1} GB of ~{2} GB', low, high, formatFitNum(fit.budget_gb))
  const sorted = [...fit.segments].sort((a, b) => b.gb - a.gb)
  const parts = sorted.map((part, index) => `<i data-segment="${esc(part.id)}" style="width:${percent(part.gb)}%;${shade(index)}"></i>`).join('')
  const spread = Math.min(uncertainty, Math.max(0, scale - fit.estimated_gb))
  const history = last
    ? tx(
        last.maxPressureLevel <= 1 && last.overTargetSamples * 100 <= last.totalSamples
          ? 'Last run: {0} GB peak of {1} GB (no memory slowdowns)'
          : 'Last run: {0} GB peak of {1} GB (memory pressure seen)',
        formatFitNum(last.peakUsedMb / 1024),
        formatFitNum(fit.budget_gb),
      )
    : ''
  const detail = fitValues().texture_detail
  const deltaGb = fit.budget_gb - fit.estimated_gb
  const deltaText =
    deltaGb >= 0
      ? tx('~{0} GB free', formatFitNum(deltaGb))
      : tx('~{0} GB over', formatFitNum(Math.abs(deltaGb)))
  const reasons = fit.verdict === 'fits'
    ? [['1 level down', '2 levels down'].includes(detail) ? tx('Fits.') : tx('Fits. Full texture detail.')]
    : fit.reasons.map(fitReasonText)
  return `<section class="fit-meter ${fit.verdict}${vramDetailsOpen ? ' open' : ''}" aria-label="${tx('Approx. VRAM fit')}">
    <button type="button" id="vram-toggle" data-action="toggle-vram" aria-expanded="${vramDetailsOpen}" aria-controls="vram-uses"
      title="${tx('Show what uses VRAM')}" aria-label="${tx('VRAM')} · ${rangeText}">
      <strong>${tx('VRAM')}</strong>
      <span class="fit-range">${tx('{0} of {1} GB', '\u0000', formatFitNum(fit.budget_gb)).replace('\u0000', `<b>${low}–${high}</b>`)}</span>
      <span class="fit-delta">${deltaText}</span>
      ${icons.chevron}
    </button>
    <div class="fit-track" aria-hidden="true" style="--limit:${percent(fit.budget_gb)}%">${parts}${spread > 0 ? `<i class="fit-spread" style="width:${percent(spread)}%"></i>` : ''}</div>
    <div class="fit-uses" id="vram-uses"${vramDetailsOpen ? '' : ' hidden'}>
      ${reasons.map(reason => `<p class="fit-reason">${reason}</p>`).join('')}
      ${sorted.map(part => `<button type="button" id="uses-${esc(part.id)}" data-use="${esc(part.id)}" data-jump-settings="${part.id === 'upscaler_mode' || part.id === 'ray_reconstruction' || part.id === 'neural_rendering' || part.id === 'frame_generation' || part.id === 'frame_warp' ? 'upscaling' : 'graphics'}">
        <span>${tx(part.labelKey)}</span><bdi>${tx('{0} GB', formatFitNum(part.gb))}</bdi>
      </button>`).join('')}
      ${history ? `<p class="fit-history">${history}</p>` : ''}
    </div>
  </section>`
}

function renderFitHint(): string {
  const fit = currentFit()
  if (!fit.budget_gb || dismissedVramFit || (!lastVramTrim && fit.verdict !== 'over')) return ''
  const over = fit.verdict === 'over'
  return `<div class="fit-hint${over ? ' over' : ''}">
    <span>${over ? fitReasonText(fit.reasons[0]) : tx('Graphics settings trimmed.')}</span>
    ${
      lastVramTrim
        ? `<button type="button" class="link-btn" data-action="undo-fit">${tx('Undo')}</button>`
        : fit.trim_actions.length
          ? `<button type="button" class="link-btn" data-action="trim-fit">${tx('Trim to fit')}</button>`
          : ''
    }
    <button type="button" class="btn sm ghost icon-only" data-action="dismiss-fit" aria-label="${tx('Dismiss')}">${icons.close}</button>
  </div>`
}

function applyPresetEdits(edits: { launch: Partial<LaunchOptions>; settings: Values }, label?: string): void {
  let launchChanged = false
  for (const [k, v] of Object.entries(edits.launch)) {
    if (v !== undefined) {
      Object.assign(config.launch, { [k]: v })
      launchChanged = true
    }
  }
  if (launchChanged) {
    void saveConfig(label).catch(() => undefined)
  }
  for (const [k, v] of Object.entries(edits.settings)) {
    if (v === 'default') delete values[k]
    else values[k] = v
    pendingSettingWrites[k] = v
  }
  if (Object.keys(edits.settings).length > 0) {
    void flushSettingWrites(label)
  }
}

function handleFitAction(action: 'trim-fit' | 'undo-fit' | 'dismiss-fit'): void {
  if (!settingsLoaded || hardwarePending || !hardware) return
  const fit = currentFit()
  if (action === 'dismiss-fit') {
    if (fit.verdict === 'over') rememberVramDismissal(fitSignature(hardware, config, fitValues()))
    lastVramTrim = undefined
  } else if (action === 'undo-fit' && lastVramTrim) {
    applyPresetEdits(lastVramTrim.undo, t('VRAM preset restored'))
    lastVramTrim = undefined
  } else if (action === 'trim-fit' && fit.verdict === 'over' && fit.trim_actions.length && !lastVramTrim) {
    const { apply, undo } = trimEdits(config, fitValues(), fit.trim_actions)
    const sig = fitSignature(hardware, config, fitValues())
    applyPresetEdits(apply, t('Graphics settings trimmed'))
    lastVramTrim = { signature: sig, dataDir: config.paths.dataDir, undo }
  }
  if (tab === 'Play') updateQuickGraphics()
  else if (tab === 'Settings') refreshSettingsViewPreservingFocus()
}

function updateServerTopbarPill(): void {
  const btn = el('topbar-server-btn')
  if (!btn || !config) return
  btn.classList.remove('is-testing')
  btn.classList.add('is-online')
  const dot = btn.querySelector('.dot')
  if (dot) {
    dot.className = `dot ${serverOverview?.online ? 'ok' : 'hollow'}`
  }
  const badge = el('topbar-server-badge')
  if (badge) badge.textContent = 'MAIN'
  const players = el('topbar-server-players')
  if (players) {
    players.textContent = serverOverview?.online
      ? t('{0} online', serverOverview.playersOnline)
      : serverSyncBusy
        ? t('Syncing…')
        : t('Offline')
  }
}

async function refreshServerOverview(): Promise<void> {
  if (serverSyncBusy || !config) return
  serverSyncBusy = true
  updateServerTopbarPill()
  try {
    serverOverview = await invoke<ServerOverview>('server_overview', { config: { ...config, serverEnv: 'main' } })
  } catch {
    serverOverview = {
      online: false,
      channel: 'main',
      serverUrl: config.serverUrl || 'https://hyperport-server.zetrax472.workers.dev',
      playersOnline: 0,
      mainPlayers: 0,
      testingPlayers: 0,
      latestVersion: null,
      mirrorHealthy: false,
      message: 'Offline',
    }
  } finally {
    serverSyncBusy = false
    updateServerTopbarPill()
    if (tab === 'Settings' && settingsTab === 'game') drawSettingsTabContent()
  }
}

function updateUpiModal(): void {
  const host = el('upi-modal-host')
  if (!host) return
  if (!upiModalOpen) {
    host.innerHTML = ''
    return
  }
  const upiId = 'mushi@junio'
  host.innerHTML = `
    <div class="hp-modal-backdrop" role="dialog" aria-modal="true" aria-label="${tx('Support Zetra via UPI')}">
      <div class="hp-modal" style="width:min(420px, 100%)">
        <div class="hp-modal-head">
          <h2 class="hp-modal-title">${tx('Support Zetra via UPI')}</h2>
          <button type="button" class="btn sm icon-only ghost" data-action="close-upi-modal" aria-label="${tx('Close')}">${icons.close}</button>
        </div>
        <p class="hp-modal-sub">${tx('Scan with any UPI app or transfer directly to {0}.', `<code>${upiId}</code>`)}</p>
        <div class="hp-upi-card">
          <img class="hp-upi-qr" src="${upiQrImage}" alt="UPI QR - mushi@junio" />
          <span class="hp-upi-id">${upiId}</span>
        </div>
        <div class="hp-modal-foot">
          <button type="button" class="btn sm" data-action="copy-upi-id">
            ${icons.copy}<span>${tx('Copy UPI ID')}</span>
          </button>
          <div class="hp-modal-actions">
            <button type="button" class="btn sm ghost" data-action="close-upi-modal">${tx('Close')}</button>
            <button type="button" class="btn sm primary" data-action="open-link" data-link="support-zetra">
              ${icons.upi}<span>${tx('Open UPI App')}</span>
            </button>
          </div>
        </div>
      </div>
    </div>`
}

function updateReportModal(): void {
  const host = el('report-modal-host')
  if (!host) return
  if (!reportModalOpen) {
    host.innerHTML = ''
    return
  }
  const channelLabel = t('Main Server')
  const gpuText = compactGpuName(hardware?.gpu)
  const receiptHtml = reportReceipt
    ? `<div class="callout-bar info-callout">
        <span class="callout-icon">${icons.shieldCheck}</span>
        <span>${tx('Submitted to {0} server · Ticket {1}. {2}', reportReceipt.channel.toUpperCase(), reportReceipt.ticketId, reportReceipt.message)}</span>
      </div>`
    : ''
  host.innerHTML = `
    <div class="hp-modal-backdrop" role="dialog" aria-modal="true" aria-label="${tx('Submit Diagnostic & Bug Report')}">
      <div class="hp-modal">
        <div class="hp-modal-head">
          <h2 class="hp-modal-title">${tx('Submit Diagnostic & Bug Report')}</h2>
          <button type="button" class="btn sm icon-only ghost" data-action="close-report-modal" aria-label="${tx('Close')}">${icons.close}</button>
        </div>
        <p class="hp-modal-sub">${tx('Packages sanitized logs, hardware specs, and active settings into a ZIP and sends it to the active {0} database & Discord tracker.', channelLabel)}</p>
        ${receiptHtml}
        <div class="hp-modal-fields">
          <div>
            <label class="hp-field-label" for="report-title-input">${tx('Summary')}</label>
            <input type="text" id="report-title-input" class="input" data-report-field="title"
              value="${esc(reportDraftTitle)}" placeholder="${tx('Short description (e.g. FPS drop or crash details)')}"${reportSubmitting ? ' disabled' : ''}>
          </div>
          <div>
            <label class="hp-field-label" for="report-desc-input">${tx('Steps to reproduce / Notes')}</label>
            <textarea id="report-desc-input" class="hp-textarea" data-report-field="desc"
              placeholder="${tx('Optional notes · Hardware: {0}', gpuText)}"${reportSubmitting ? ' disabled' : ''}>${esc(reportDraftDesc)}</textarea>
          </div>
        </div>
        <div class="hp-modal-foot">
          <div style="display:flex;gap:8px;flex-wrap:wrap">
            <button type="button" class="btn sm" data-action="copy-github-report"${reportSubmitting ? ' disabled' : ''}>
              ${icons.github}<span>${tx('Open GitHub Issues')}</span>
            </button>
          </div>
          <div class="hp-modal-actions">
            <button type="button" class="btn sm ghost" data-action="close-report-modal"${reportSubmitting ? ' disabled' : ''}>${tx('Cancel')}</button>
            <button type="button" class="btn sm primary" data-action="submit-server-report"${reportSubmitting ? ' disabled' : ''}>
              ${icons.upload}<span>${reportSubmitting ? tx('Uploading…') : tx('Send to {0}', channelLabel)}</span>
            </button>
          </div>
        </div>
      </div>
    </div>`
}

async function refreshGithubStats(force = false): Promise<void> {
  if (githubStatsLoading || (!force && githubStats?.online)) return
  githubStatsLoading = true
  if (tab === 'Credits') renderPane()
  try {
    githubStats = await invoke<GithubCommunityStats>('get_github_community_stats')
  } catch {
    if (!githubStats) {
      githubStats = {
        stargazersCount: 0,
        forksCount: 0,
        totalDownloads: 0,
        releaseCount: 0,
        latestTag: null,
        fetchedAtEpoch: 0,
        online: false,
      }
    }
  } finally {
    githubStatsLoading = false
    if (tab === 'Credits') renderPane()
  }
}

/* ============================================================================
 * Utilities
 * ============================================================================ */

function el<T extends HTMLElement = HTMLElement>(id: string): T | null {
  return document.getElementById(id) as T | null
}

function esc(value: unknown): string {
  return String(value ?? '').replace(/[&<>"']/g, ch => ({
    '&': '&amp;',
    '<': '&lt;',
    '>': '&gt;',
    '"': '&quot;',
    "'": '&#39;',
  })[ch]!)
}

function tx(source: string, ...args: (string | number)[]): string {
  return esc(t(source, ...args))
}

function baseName(path: string): string {
  const clean = path.replace(/[\\/]+$/, '')
  return clean.split(/[\\/]/).pop() || clean
}

function formatBytes(bytes: number): string {
  if (bytes >= 1024 ** 3) return t('{0} GiB', (bytes / 1024 ** 3).toFixed(1).replace(/\.0$/, ''))
  if (bytes >= 1024 ** 2) return t('{0} MiB', (bytes / 1024 ** 2).toFixed(1).replace(/\.0$/, ''))
  if (bytes >= 1024) return t('{0} KiB', Math.round(bytes / 1024))
  return t('{0} B', bytes)
}

function formatDuration(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000))
  const hours = Math.floor(totalSec / 3600)
  const mins = Math.floor((totalSec % 3600) / 60)
  const secs = totalSec % 60
  const pad = (n: number) => String(n).padStart(2, '0')
  return hours > 0 ? `${pad(hours)}:${pad(mins)}:${pad(secs)}` : `${pad(mins)}:${pad(secs)}`
}

function formatTimestamp(): string {
  const d = new Date()
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`
}

function compactGpuName(gpu: string | null | undefined): string {
  if (!gpu) return hardware ? t('No GPU reported') : t('Detecting…')
  return gpu
    .replace(/\bNVIDIA\s+GeForce\s+/i, '')
    .replace(/\bAMD\s+Radeon\s+/i, 'Radeon ')
    .replace(/\bIntel\(R\)\s+/i, 'Intel ')
    .replace(/\(TM\)|\(R\)/g, '')
    .replace(/\s+/g, ' ')
    .trim()
}

function isNvidiaGpu(): boolean {
  return !hardware?.gpu || /nvidia|geforce|rtx|gtx/i.test(hardware.gpu)
}

function neuralRenderingGpu(gpu: string): boolean {
  const name = gpu.replace(/\0+$/, '').replace(/[ \t\n\r\f]+/g, ' ').replace(/^ | $/g, '')
  if (!name) return true
  if (!/^(?:NVIDIA )?RTX /i.test(name)) {
    const match = /(?:^| )GeForce (.*)$/i.exec(name)
    return match !== null && /^RTX [2-5]0[1-9]\d(?:Ti|D)?(?: |$)/i.test(match[1])
  }
  const workstation = name.replace(/^(?:NVIDIA )?RTX /i, '')
  if (/^PRO (?:6000 Blackwell (?:Max-Q )?Workstation|4000 Blackwell SFF) Edition$/i.test(workstation)) return true
  const model = workstation.replace(/ (?:Laptop|Mobile)(?: GPU)?$/i, '')
  return /^(?:A400|A500|A1000(?: 6GB)?|A2000(?: (?:8|12)GB)?|A3000(?: 12GB)?|A4000|A4500|A5000|A5500|A6000)$/i.test(model)
    || /^(?:2000|3000|3500|4000(?: SFF)?|5000|6000) Ada(?: Generation)?$/i.test(model)
    || /^PRO (?:500|1000|2000|3000|4000|4500|5000|6000) Blackwell(?: Generation)?$/i.test(model)
}

function isIntelGpu(): boolean {
  return Boolean(hardware?.gpu && /\bintel\b|\barc\b/i.test(hardware.gpu))
}

function frameGenerationOptions(): SegmentedOption[] {
  const gen = settingValue('frame_generator')
  const xessNonIntel = gen === 'xess' && !isIntelGpu()
  const fsrOnly2x = gen === 'fsr'
  if (fsrOnly2x) {
    const reason = 'FSR Frame Generation supports 2× only.'
    return segmentedTitleControls.frame_generation.map(opt =>
      opt.value === '3x' || opt.value === '4x' || opt.value === '5x' || opt.value === '6x'
        ? { ...opt, disabled: true, title: reason }
        : opt,
    )
  }
  if (xessNonIntel) {
    const reason = 'Intel XeSS Frame Generation runs at 2× on NVIDIA/AMD GPUs (3×/4× require Intel Arc).'
    return segmentedTitleControls.frame_generation.map(opt =>
      opt.value === '3x' || opt.value === '4x' || opt.value === '5x' || opt.value === '6x'
        ? { ...opt, disabled: true, title: reason }
        : opt,
    )
  }
  if (gen === 'xess') {
    const reason = 'Intel XeSS Frame Generation supports up to 4× (5×/6× require DLSS / MFG-Unlocker).'
    return segmentedTitleControls.frame_generation.map(opt =>
      opt.value === '5x' || opt.value === '6x' ? { ...opt, disabled: true, title: reason } : opt,
    )
  }
  return segmentedTitleControls.frame_generation
}

function larpRootDir(): string {
  return config.paths.larpExe.replace(/[\\/][^\\/]+$/, '')
}

function isBusyProcess(): boolean {
  return starting || !!process?.active
}

function settingValue(key: string): string {
  return pendingSettingWrites[key] ?? values[key] ?? 'default'
}

function isTitleModified(key: string): boolean {
  return settingValue(key) !== 'default'
}

function isLaunchModified(key: keyof LaunchOptions): boolean {
  return config.launch[key] !== boot.defaultLaunch[key]
}

function isFieldModified(key: string): boolean {
  if (key === 'resolution') return config.launch.resolution !== boot.defaultLaunch.resolution
  const def = definitions.get(key)
  if (def && !def.launchOnly) return isTitleModified(key)
  return isLaunchModified(key as keyof LaunchOptions)
}

function dlssFgStackState(): {
  checked: boolean
  dlssReady: boolean
  streamlineReady: boolean
  mfgReady: boolean
  missingIds: string[]
} {
  if (!runtimesChecked || packages.length === 0) {
    return { checked: false, dlssReady: false, streamlineReady: false, mfgReady: false, missingIds: [] }
  }
  const ok = (id: string) => {
    const p = packages.find(pkg => pkg.id === id)
    return !!p && p.status !== 'Missing'
  }
  const dlssReady = ok('dlss')
  const streamlineReady = ok('streamline')
  const mfgReady = ok('mfg')
  const missingIds: string[] = []
  if (!dlssReady) missingIds.push('dlss')
  if (!streamlineReady) missingIds.push('streamline')
  if (!mfgReady) missingIds.push('mfg')
  return { checked: true, dlssReady, streamlineReady, mfgReady, missingIds }
}

/** Contextual dimming rules inspired by Downhill Revived (`when` + `offHint`). */
function getFieldDimState(key: string): { disabled: boolean; offHint?: string } {
  const up = settingValue('upscaler')
  const fg = settingValue('frame_generation')
  const fgOff = fg === 'default' || fg === 'off'
  const gen = settingValue('frame_generator')

  if (key === 'upscaler_mode' || key === 'upscaler_sharpening') {
    if (up === 'off') return { disabled: true, offHint: t('Choose DLSS, FSR or XeSS to adjust this.') }
  }
  if (key === 'dlssPreset' || key === 'ray_reconstruction' || key === 'dlssInt8') {
    if (up === 'off' || up === 'fsr' || up === 'xess') {
      return { disabled: true, offHint: t('Only when Upscaler is set to DLSS or Auto.') }
    }
  }
  if (key === 'neural_rendering' || key === 'neural_rendering_scale') {
    if (key === 'neural_rendering' && settingValue('neural_rendering') === 'on') {
      return { disabled: false }
    }
    if (!isNvidiaGpu() || (hardware?.gpu && !neuralRenderingGpu(hardware.gpu))) {
      return { disabled: true, offHint: t('Available on NVIDIA RTX 20–50 and RTX workstation GPUs with DLSS, FSR, or XeSS.') }
    }
    if (up === 'off') {
      return { disabled: true, offHint: t('Choose DLSS, FSR or XeSS to adjust this.') }
    }
    if (key === 'neural_rendering_scale' && settingValue('neural_rendering') !== 'on') {
      return { disabled: true }
    }
  }
  if (key === 'frame_warp' || key === 'frame_warp_reach') {
    // A saved conflict can be switched off, but its reach cannot be adjusted.
    const enabled = settingValue('frame_warp') === 'on'
    if (key === 'frame_warp' && enabled) return { disabled: false }
    if (!isNvidiaGpu()) return { disabled: true, offHint: t(friendlyDescriptions.frame_warp) }
    if (up === 'off') return { disabled: true, offHint: t('Choose DLSS, FSR or XeSS to adjust this.') }
    const dlssGen = gen === 'dlss' || gen === 'default' // Auto selects DLSS on NVIDIA.
    if (!fgOff && !dlssGen) {
      return { disabled: true, offHint: t('Frame Warp with Frame Generation requires DLSS Frame Generation.') }
    }
    if (key === 'frame_warp_reach' && !enabled) return { disabled: true }
  }
  if (key === 'upscaler_sharpener') {
    if (up === 'off' || up === 'fsr') {
      return { disabled: true, offHint: t('Only when Upscaler is set to DLSS, XeSS, or Auto (FSR handles sharpening natively).') }
    }
    const sharp = settingValue('upscaler_sharpening')
    if (sharp === 'off') {
      return { disabled: true, offHint: t('Only when Upscaler Sharpening is on.') }
    }
  }
  if (key === 'frame_generator') {
    if (fgOff) return { disabled: true, offHint: t('Turn on Frame Generation above to choose DLSS, FSR, or XeSS.') }
  }
  if (key === 'useMfgUnlocker') {
    if (fgOff) return { disabled: true, offHint: t('Turn on Frame Generation above to use MFG-Unlocker.') }
    if (gen === 'fsr' || gen === 'xess') return { disabled: true, offHint: t('Only used with DLSS Frame Generation.') }
  }
  if (hdrSliderFields.includes(key) && settingValue('hdr') !== 'on') {
    return { disabled: true, offHint: t('Turn on HDR10 above to adjust this.') }
  }
  return { disabled: false }
}

/* ============================================================================
 * Notices & Instant Auto-Save Persistence
 * ============================================================================ */

function setNotice(text?: unknown, error = false, actions?: NoticeAction[]): void {
  notice = text === undefined || text === '' ? undefined : { text: String(text), error, actions }
  renderNotice()
}

function syncLauncherAudio(): void {
  const preset = config?.musicPreset
  launcherAudio.configure({
    sfxEnabled: config?.sfxEnabled !== false,
    musicEnabled: Boolean(config?.musicEnabled),
    volume: config?.audioVolume ?? 0.55,
    sfxVolume: config?.sfxVolume ?? 0.9,
    musicVolume: config?.musicVolume ?? 0.65,
    musicPreset: preset === 'obsidian' || preset === 'pulse' ? preset : 'emerald',
  })
  launcherAudio.setMusicDuck(Boolean(process?.active && process?.kind === 'play'))
  launcherAudio.bindUnlockOnce()
}

function refineFailureNotice(raw: string): { text: string; actions: NoticeAction[] } {
  // Refine the backend's diagnosis, never a code embedded in a panic or quoted game output.
  // In particular, 0xC0000409 alone says nothing about VRAM (#216).
  const isPagefileOom = /^Windows ran out of virtual memory \/ pagefile/i.test(raw)
  const isAppControlBlock = /os error 4551|application control policy has blocked/i.test(raw)
  const isNoEnhancedBarriers = /0x887a0004|enhanced barriers/i.test(raw)
  const gpuCode = /^GPU (?:failure|Driver Reset \/ Device Removed) \(0x(887a000[567])\)/i.exec(raw)?.[1]
  const isVramOom = /^Out of VRAM\b/i.test(raw)
  if (/internal (?:VODKA|HYPERPORT) error|0xc0000409/i.test(raw) && !isVramOom) {
    return { text: raw, actions: [{ label: 'Open Logs Folder', action: 'open-logs' }] }
  }
  if (isAppControlBlock) {
    return {
      text: t('Windows App Control / Smart App Control blocked Hyperport.exe (os error 4551). Add the Hyperport folder to Windows Security exclusions (or turn off Smart App Control) and launch again.'),
      actions: [
        { label: 'Copy Exclusion Command', action: 'copy-4551-exclusion', primary: true },
        { label: 'Open PC Setup', action: 'notice-open-setup' },
        { label: 'Open Logs Folder', action: 'open-logs' },
      ],
    }
  }
  if (isNoEnhancedBarriers) {
    return {
      text: t('Your GPU or driver does not support DirectX 12 Enhanced Barriers (0x887A0004). This is common on older Polaris GPUs (e.g. RX 570) and older Intel integrated graphics. Update your GPU driver to the latest release or use a D3D12 Enhanced Barriers-capable GPU.'),
      actions: [
        { label: 'Open PC Setup', action: 'notice-open-setup', primary: true },
        { label: 'Open Logs Folder', action: 'open-logs' },
      ],
    }
  }
  const missingFixes = setupChecks.filter(isBulkSetupFix)
  const warnings = setupChecks.filter(c => (c.status === 'bad' || c.status === 'warn') && !c.fix)

  const actions: NoticeAction[] = []
  if (missingFixes.length > 0) {
    actions.push({ label: t('Apply missing fixes ({0})', missingFixes.length), action: 'setup-apply-all', primary: true })
    actions.push({ label: t('Open PC Setup'), action: 'notice-open-setup' })
  }

  if (isPagefileOom) {
    const pf = setupChecks.find(c => c.id === 'pagefile')
    if (pf?.fix) {
      return {
        text: t('Windows ran out of virtual memory (os error 1455). {0} Click below to set your pagefile to System Managed, then restart Windows.', backendText(pf.detail)),
        actions: [
          { label: 'Set Pagefile to System Managed', action: 'setup-pagefile', primary: true },
          { label: 'Open PC Setup', action: 'notice-open-setup' },
          { label: 'Open Logs Folder', action: 'open-logs' },
        ],
      }
    }
    const detail = pf?.status === 'warn'
      ? backendText(pf.detail)
      : t('Free up 20+ GB on your Windows drive (or add a pagefile on another SSD) and close browsers/heavy apps.')
    return {
      text: t('Windows ran out of virtual memory (os error 1455). Commit limit was exhausted. {0}', detail),
      actions: [
        { label: 'Open PC Setup', action: 'notice-open-setup' },
        { label: 'Open Logs Folder', action: 'open-logs' },
      ],
    }
  }

  if (gpuCode || isVramOom) {
    const prefix = gpuCode ? t('GPU failure (0x{0})', gpuCode.toUpperCase()) : t('Out of video memory')

    if (missingFixes.length > 0) {
      const names = missingFixes.map(c => t(c.title)).join(', ')
      return {
        text: t('{0}. Review these items in PC Setup and try again: {1}.', prefix, names),
        actions: [...actions, { label: t('Open Logs Folder'), action: 'open-logs' }],
      }
    }

    // All PC Setup fixes are already applied — only suggest settings not yet lowered.
    const tips: string[] = []
    const tex = String(settingValue('texture_detail') ?? 'default').toLowerCase()
    if (tex === 'default' || tex === 'full' || tex === '0') tips.push(t('lower Texture Detail (-1 or -2)'))
    const fg = String(settingValue('frame_generation') ?? 'off').toLowerCase()
    if (fg !== 'off' && fg !== 'default' && fg !== '0') tips.push(t('try Frame Generation Off'))
    const mode = String(settingValue('upscaler_mode') ?? '').toLowerCase()
    if (mode === 'native' || mode === 'ultra quality' || mode === 'quality') {
      tips.push(t('lower Upscaler Mode to Balanced or Performance'))
    }
    if (config.launch.console === 'series-x') {
      tips.push(t('try Series S profile to cut VRAM usage'))
    }
    if (warnings.length > 0) {
      tips.push(t('check {0} in PC Setup', warnings.map(w => t(w.title)).join(', ')))
    }
    tips.push(t('close browsers and overlays (Discord, GeForce Experience, RivaTuner)'))

    const nextStep = tips.length > 0 ? t('To reduce GPU memory pressure: {0}.', tips.join('; ')) : ''
    return {
      text: t('{0}. {1} If this continues, share your logs.', prefix, nextStep),
      actions: [
        { label: t('Open Graphics Settings'), action: 'notice-open-graphics', primary: true },
        { label: t('Open Logs Folder'), action: 'open-logs' },
      ],
    }
  }

  actions.push({ label: t('Open Logs Folder'), action: 'open-logs' })
  return { text: raw, actions }
}

function renderNotice(): void {
  const host = el('notice')
  if (!host) return
  if (!notice) {
    host.hidden = true
    return
  }
  host.hidden = false
  host.classList.toggle('error', notice.error)
  const actionsHtml = notice.actions?.length
    ? `<div class="notice-actions">${notice.actions
        .map(a => `<button type="button" class="btn sm${a.primary ? ' primary' : ''}" data-action="${esc(a.action)}"><span>${tx(a.label)}</span></button>`)
        .join('')}</div>`
    : ''
  host.innerHTML = `<div class="notice-body"><span>${esc(backendText(notice.text))}</span>${actionsHtml}</div>
    <button type="button" class="notice-close" data-action="dismiss-notice" aria-label="${tx('Dismiss notice')}">${icons.close}</button>`
}

function flashSaved(label: string): void {
  saveFlashText = label
  window.clearTimeout(saveFlashTimer)
  updateSyncPill()
  saveFlashTimer = window.setTimeout(() => {
    saveFlashText = ''
    updateSyncPill()
  }, 2400)
}

function updateSyncPill(): void {
  for (const id of ['settings-sync-pill', 'quick-sync-pill']) {
    const pill = el(id)
    if (!pill) continue
    if (savingCount > 0) {
      pill.classList.add('is-busy')
      pill.innerHTML = `<span class="dot live"></span><span>${tx('Saving…')}</span>`
    } else if (saveFlashText) {
      pill.classList.remove('is-busy')
      pill.innerHTML = `<span class="dot ok"></span><span>${esc(saveFlashText)}</span>`
    } else {
      pill.classList.remove('is-busy')
      pill.innerHTML = `<span class="dot ok"></span><span>${tx('Auto-saved')}</span>`
    }
    pill.classList.toggle('is-flash', savingCount === 0 && !!saveFlashText)
    pill.title = t('Changes save automatically')
  }
}

let lastSavedConfigJson = ''

function saveConfig(flashLabel?: string): Promise<void> {
  const snapshot = structuredClone(config)
  const serialized = JSON.stringify(snapshot)
  if (!flashLabel && serialized === lastSavedConfigJson) {
    return configQueue
  }
  lastSavedConfigJson = serialized
  savingCount++
  updateSyncPill()
  const write = configQueue.then(() => invoke<void>('save_config', { config: snapshot }))
  configQueue = write
    .then(() => {
      if (flashLabel) flashSaved(t('Saved · {0}', t(flashLabel)))
    })
    .catch(error => {
      lastSavedConfigJson = ''
      setNotice(error, true)
    })
    .finally(() => {
      savingCount = Math.max(0, savingCount - 1)
      updateSyncPill()
    })
  return write
}

function flushSettingWrites(flashLabel?: string): Promise<void> {
  window.clearTimeout(settingFlushTimer)
  settingFlushTimer = undefined
  const batch = { ...pendingSettingWrites }
  const keys = Object.keys(batch)
  if (!keys.length) return settingsQueue
  pendingSettingWrites = {}

  if (!config.paths.dataDir) {
    setNotice(t('Configure Data Directory in Settings → Game & Paths to save settings.ini.'), true)
    return Promise.resolve()
  }

  savingCount++
  settingsRequest++
  updateSyncPill()
  const dataDir = config.paths.dataDir
  const write = settingsQueue.then(() => invoke<Values>('save_settings', { dataDir, changes: batch }))
  let failed = false
  settingsQueue = write
    .then(result => {
      values = result
      if (flashLabel) flashSaved(t('Saved · {0}', t(flashLabel)))
    })
    .catch(error => {
      failed = true
      setNotice(error, true)
    })
    .finally(() => {
      savingCount = Math.max(0, savingCount - 1)
      updateSyncPill()
      if (failed) void refreshSettings()
    })
  return settingsQueue
}

function saveTitleSetting(key: string, nextValue: string, label?: string, debounceMs = 0): void {
  if (nextValue === 'default') delete values[key]
  else values[key] = nextValue
  pendingSettingWrites[key] = nextValue

  // Clamp 3x–6x down when switching to a generator that caps at 2x (FSR / non-Intel XeSS) or 4x (Intel XeSS).
  if (key === 'frame_generator') {
    const fg = settingValue('frame_generation')
    if (
      (nextValue === 'fsr' || (nextValue === 'xess' && !isIntelGpu()))
      && (fg === '3x' || fg === '4x' || fg === '5x' || fg === '6x')
    ) {
      values.frame_generation = '2x'
      pendingSettingWrites.frame_generation = '2x'
    } else if (nextValue === 'xess' && isIntelGpu() && (fg === '5x' || fg === '6x')) {
      values.frame_generation = '4x'
      pendingSettingWrites.frame_generation = '4x'
    }
  }

  const readable = label ?? definitions.get(key)?.label ?? key
  const valLabel = key === 'upscaler' && nextValue === 'off' ? t('Game Default (TAAU)')
    : nextValue === 'default' ? t('Auto') : formatChoiceLabel(nextValue)
  const flashMsg = `${t(readable)}: ${t(valLabel)}`

  if (debounceMs > 0) {
    window.clearTimeout(settingFlushTimer)
    settingFlushTimer = window.setTimeout(() => {
      void flushSettingWrites(flashMsg)
    }, debounceMs)
  } else {
    void flushSettingWrites(flashMsg)
  }
}

function scheduleColorSave(): void {
  window.clearTimeout(colorSaveTimer)
  colorSaveTimer = window.setTimeout(() => {
    void saveConfig().catch(() => undefined)
  }, 220)
}

/* ============================================================================
 * Live Process Log Parsing (FPS & Shader Prep Counters)
 * ============================================================================ */

function resetLiveMetrics(kind: ProcessKind): void {
  telemetry = { startedAt: Date.now(), fps: null, frameMs: null, hasIntervalTotal: false }
  if (kind === 'play') {
    fpsSessionSamples = []
  }
  if (kind === 'shaders') {
    shaderStats = { translated: null, total: null, cached: null, pipelines: null }
    shaderPipelineSum = 0
  }
}

function recordFpsSample(fps: number): void {
  if (!Number.isFinite(fps) || fps <= 0 || fps > 1000) return
  fpsSessionSamples.push(fps)
  if (fpsSessionSamples.length > 512) {
    fpsSessionSamples.shift()
  }
}

function roundMetric1(value: number | null): number | null {
  return value !== null && Number.isFinite(value) ? Math.round(value * 10) / 10 : null
}

function computeSessionAvgFps(): number | null {
  if (!fpsSessionSamples.length) return roundMetric1(telemetry.fps)
  const sum = fpsSessionSamples.reduce((acc, v) => acc + v, 0)
  return roundMetric1(sum / fpsSessionSamples.length)
}

function computeOnePercentLow(): number | null {
  if (fpsSessionSamples.length < 4) return roundMetric1(telemetry.fps)
  const sorted = [...fpsSessionSamples].sort((a, b) => a - b)
  const count = Math.max(1, Math.floor(sorted.length * 0.05))
  const slice = sorted.slice(0, count)
  return roundMetric1(slice.reduce((sum, v) => sum + v, 0) / slice.length)
}

function ingestLogMetrics(line: LogLine): void {
  const text = line.text
  if (process?.active && process.kind === 'play') {
    const report = text.match(/\btimes between presents over (\d+) frames:.*\btotal interval (\d+) us\b/)
    if (report) {
      const frames = Number(report[1])
      const us = Number(report[2])
      if (Number.isSafeInteger(frames) && Number.isSafeInteger(us) && frames > 0 && us > 0) {
        telemetry.fps = (frames * 1e6) / us
        telemetry.frameMs = us / (frames * 1000)
        telemetry.hasIntervalTotal = true
        recordFpsSample(telemetry.fps)
        updateHeroLiveReadout()
        updateTopbarLiveChip()
      }
    } else if (!telemetry.hasIntervalTotal) {
      const fpsMatch = text.match(/\b(\d+(?:\.\d+)?)\s*fps(?:,\s*(\d+(?:\.\d+)?)\s*ms\/frame)?/i)
      if (fpsMatch) {
        const fps = Number.parseFloat(fpsMatch[1])
        if (Number.isFinite(fps)) {
          telemetry.fps = fps
          recordFpsSample(fps)
        }
        if (fpsMatch[2]) {
          const ms = Number.parseFloat(fpsMatch[2])
          if (Number.isFinite(ms)) telemetry.frameMs = ms
        }
        updateHeroLiveReadout()
        updateTopbarLiveChip()
      }
    }
  }

  if (process?.active && process.kind === 'shaders') {
    let changed = false
    const prog = text.match(/PROGRESS\s+(\d+)\/(\d+)/i)
    if (prog) {
      shaderStats.translated = Number.parseInt(prog[1], 10)
      shaderStats.total = Number.parseInt(prog[2], 10)
      changed = true
    }
    const progs = text.match(/programs\s+(\d+)\s+translated\s+of\s+(\d+)/i)
    if (progs) {
      shaderStats.translated = Number.parseInt(progs[1], 10)
      shaderStats.total = Number.parseInt(progs[2], 10)
      changed = true
    }
    const cachedKv = text.match(/(?:cached|cache\s*hits?)[=:\s]+(\d+)/i)
    if (cachedKv) {
      shaderStats.cached = Number.parseInt(cachedKv[1], 10)
      changed = true
    } else {
      const dups = text.match(/containers\s+\d+\s+\((\d+)\s+duplicates?\s+skipped\)/i)
      if (dups) {
        shaderStats.cached = Number.parseInt(dups[1], 10)
        changed = true
      }
    }
    const pipeKv = text.match(/pipelines[=:\s]+(\d+)/i)
    if (pipeKv) {
      shaderStats.pipelines = Number.parseInt(pipeKv[1], 10)
      changed = true
    } else {
      const dxilPipe = text.match(/(\d+)\s+pipelines\b/i)
      if (dxilPipe) {
        shaderPipelineSum += Number.parseInt(dxilPipe[1], 10)
        shaderStats.pipelines = shaderPipelineSum
        changed = true
      }
    }
    if (changed) updateShaderDrawer()
  }
}

/* ============================================================================
 * Chrome, Navigation & Live Indicator Updates
 * ============================================================================ */

function getPageTitleHtml(): string {
  if (tab === 'Setup') return esc(t('PC Setup'))
  if (tab === 'WhatsNew') return tx("What's New")
  if (tab !== 'Play') return esc(t(tab))
  if (process?.active && process.kind === 'play') return tx('Playing')
  if (process?.active && process.kind === 'shaders') return esc(t('Prepare Shaders'))
  if (!ready) return tx('Set up HYPERPORT')
  return esc(t('Ready to play'))
}

function getTopbarSubtitle(): string {
  switch (tab) {
    case 'Play':
      return ready
        ? t('Changes save automatically')
        : t('Select the game folder and Hyperport.exe.')
    case 'Setup':
      return t('Check your PC for common problems.')
    case 'Settings':
      return t('Saves automatically. Restart the game to apply changes.')
    case 'Runtimes': {
      const verified = packages.filter(p => p.status === 'Verified').length
      return runtimesChecked
        ? t('{0} / {1} verified · SHA-256', verified, packages.length)
        : t('Signed runtimes & MFG-Unlocker')
    }
    case 'Console':
      return t('{0} lines captured', logLines.length.toLocaleString(getLanguage()))
    case 'Mods':
      return t('Universal mods, scripts, audio & presets loader (isolated outside title folder)')
    case 'WhatsNew':
      return t('Dual-channel GitHub updater & developer changelogs (Stable + Test RC)')
    case 'Credits':
      return t('Built & tested by Zetra · Open-source credits & repositories')
  }
}

function updateTopbarLiveChip(): void {
  const chip = el('topbar-live-chip')
  if (!chip) return
  if (process?.active) {
    chip.hidden = false
    const label = el('topbar-live-label')
    if (label) {
      if (process.kind === 'play') {
        const elapsed = telemetry.startedAt ? formatDuration(Date.now() - telemetry.startedAt) : '00:00'
        const fpsPart = telemetry.fps != null ? ` · ${telemetry.fps.toFixed(0)} FPS` : ''
        label.textContent = t('Running {0}{1}', elapsed, fpsPart)
      } else if (process.kind === 'shaders') {
        const pct =
          process.done != null && process.total != null && process.total > 0
            ? ` ${Math.round((Math.min(process.done, process.total) / process.total) * 100)}%`
            : ''
        label.textContent = t('Shaders{0}', pct)
      } else {
        label.textContent = t('NV Profile…')
      }
    }
  } else if (runtimeBusy) {
    chip.hidden = false
    const label = el('topbar-live-label')
    if (label) label.textContent = runtimeProgress?.message ? t('Installing · {0}', backendText(runtimeProgress.message)) : t('Installing runtimes…')
  } else {
    chip.hidden = true
  }
}

function updatePaletteTrigger(): void {
  const active = detectActivePreset(config.theme)
  const custom = hasCustomTokenOverrides(config.theme)
  const preset = getPreset(active)
  const resolved = resolveEffectiveTokens(config.theme)
  const nameEl = el('palette-trigger-name')
  const swatchesEl = el('palette-trigger-swatches')
  if (nameEl) nameEl.textContent = custom ? t('{0} (Custom)', t(preset.name)) : t(preset.name)
  if (swatchesEl) {
    swatchesEl.innerHTML = [resolved.bg, resolved.surface, resolved.accent]
      .map(c => `<span class="swatch-dot" style="background:${c}"></span>`)
      .join('')
  }
  for (const btn of document.querySelectorAll<HTMLButtonElement>('.theme-chip[data-preset]')) {
    btn.setAttribute('aria-pressed', String(btn.dataset.preset === active && !custom))
  }
}

function updateChrome(): void {
  for (const btn of document.querySelectorAll<HTMLButtonElement>('[data-tab]')) {
    const selected = btn.dataset.tab === tab
    btn.setAttribute('aria-selected', String(selected))
    btn.tabIndex = selected ? 0 : -1
  }

  const runtimesBadge = el('nav-badge-runtimes')
  if (runtimesBadge) {
    const missing = packages.filter(p => p.status !== 'Verified').length
    if (!runtimesChecked || packages.length === 0 || missing === 0) {
      runtimesBadge.hidden = true
    } else {
      runtimesBadge.hidden = false
      runtimesBadge.textContent = String(missing)
    }
  }

  const consoleDot = el('nav-dot-console')
  if (consoleDot) consoleDot.hidden = !process?.active

  const statusDot = el('rail-status-dot')
  const statusText = el('rail-status-text')
  if (statusDot && statusText) {
    statusDot.className = 'dot'
    if (stopping) {
      statusDot.classList.add('warn')
      statusText.textContent = t('Stopping…')
    } else if (process?.active) {
      statusDot.classList.add('live')
      if (process.kind === 'play') {
        const elapsed = telemetry.startedAt ? formatDuration(Date.now() - telemetry.startedAt) : '00:00'
        statusText.textContent = t('Running · {0}', elapsed)
      } else if (process.kind === 'shaders') {
        const pct =
          process.done != null && process.total != null && process.total > 0
            ? ` · ${Math.round((Math.min(process.done, process.total) / process.total) * 100)}%`
            : ''
        statusText.textContent = t('Shaders{0}', pct)
      } else {
        statusText.textContent = t('NV Profile…')
      }
    } else if (starting) {
      statusDot.classList.add('live')
      statusText.textContent = t('Starting…')
    } else if (updateInstalling) {
      statusDot.classList.add('live')
      statusText.textContent = t('Updating…')
    } else if (runtimeBusy) {
      statusDot.classList.add('live')
      statusText.textContent = t('Installing…')
    } else if (process?.failed) {
      statusDot.classList.add('danger')
      statusText.textContent = t('Last run failed')
    } else if (ready) {
      statusDot.classList.add('ok')
      statusText.textContent = t('Ready to play')
    } else {
      statusDot.classList.add('warn')
      statusText.textContent = t('Setup required')
    }
  }

  const titleEl = el('topbar-title')
  const metaEl = el('topbar-meta')
  if (titleEl) titleEl.innerHTML = getPageTitleHtml()
  if (metaEl) metaEl.textContent = getTopbarSubtitle()
  updateTopbarLiveChip()
  updatePaletteTrigger()

  const quickLaunch = el<HTMLButtonElement>('topbar-launch')
  if (quickLaunch) {
    const isRunning = !!process?.active
    const label = isRunning
      ? stopping
        ? process?.kind === 'play' ? t('Stopping…') : t('Canceling…')
        : process?.kind === 'play' ? t('Stop') : t('Cancel')
      : starting
        ? t('Starting…')
        : t('Play')
    quickLaunch.innerHTML = `${isRunning ? icons.stop : icons.play}<span>${esc(label)}</span>`
    quickLaunch.classList.toggle('is-running', isRunning)
    quickLaunch.disabled = stopping || starting || runtimeBusy || updateInstalling || (!isRunning && !ready)
    quickLaunch.title = !isRunning && !ready ? t('Finish setup on the Play page first') : ''
  }

  updateHeroButtons()
  updateShaderDrawer()
  updateSyncPill()
  drawUpdateUi()

  for (const btn of document.querySelectorAll<HTMLButtonElement>('[data-process]')) {
    btn.disabled = isBusyProcess() || runtimeBusy || updateInstalling || !config.paths.larpExe
  }
  for (const btn of document.querySelectorAll<HTMLButtonElement>('[data-runtime]')) {
    btn.disabled = isBusyProcess() || runtimeBusy || updateInstalling || btn.dataset.unavailable === 'true'
  }
  for (const btn of document.querySelectorAll<HTMLButtonElement>('[data-action="install-dlss-fg"]')) {
    btn.disabled = isBusyProcess() || runtimeBusy || updateInstalling || !config.paths.larpExe
  }
}

/* ============================================================================
 * Shared Control Renderers (Clean Flat Hairline Rows)
 * ============================================================================ */

function formatChoiceLabel(value: string): string {
  if (TITLE_CASE[value]) return t(TITLE_CASE[value])
  if (/^\d+x\d+$/.test(value)) return value.replace('x', '×')
  return t(value.charAt(0).toUpperCase() + value.slice(1))
}

function renderSegmentedHtml(
  kind: 'setting' | 'option',
  key: string,
  current: string,
  options: SegmentedOption[],
  disabled = false,
): string {
  const label = kind === 'setting' ? definitions.get(key)?.label : launchFields.find(f => f.key === key)?.label
  return `<div class="segmented" role="radiogroup" aria-label="${tx(label ?? key)}">${options
    .map(opt => {
      const pressed = opt.matches ? opt.matches.includes(current) : current === opt.value
      const isDisabled = disabled || Boolean(opt.disabled)
      const titleAttr = opt.title ? ` title="${tx(opt.title)}"` : ''
      return `<button type="button" class="seg-btn" data-seg-kind="${kind}" data-seg-key="${esc(key)}" data-seg-value="${esc(opt.value)}" aria-pressed="${pressed}"${titleAttr}${isDisabled ? ' disabled' : ''}>${esc(t(opt.label))}</button>`
    })
    .join('')}</div>`
}

function formatSliderReadout(
  key: string,
  val: string,
): { text: string; isDefault: boolean; index: number; min: number; max: number; pct: number } {
  if (hdrSliderFields.includes(key)) {
    const def = definitions.get(key)
    const nits = key === 'hdr_peak_brightness' || key === 'hdr_paper_white'
    const fmt = (choice: string) => (nits ? t('{0} nits', choice) : choice)
    const defaultLabel = def?.defaultDetail ? t('Auto ({0})', fmt(def.defaultDetail)) : t('Default')
    return fovSlider(def?.choices ?? [], val, defaultLabel, fmt)
  }
  if (key === 'upscaler_sharpening') {
    const steps = ['off', '0.1', '0.2', '0.3', '0.4', '0.5', '0.6', '0.7', '0.8', '0.9', '1']
    if (val === 'default') return { text: t('Auto (0.2)'), isDefault: true, index: 2, min: 0, max: 10, pct: 20 }
    if (val === 'off') return { text: t('Off'), isDefault: false, index: 0, min: 0, max: 10, pct: 0 }
    const idx = Math.max(0, steps.indexOf(val))
    const numeric = Number.parseFloat(val)
    return {
      text: Number.isFinite(numeric) ? numeric.toFixed(1) : val,
      isDefault: false,
      index: idx,
      min: 0,
      max: 10,
      pct: (idx / 10) * 100,
    }
  }
  if (val === 'default') {
    return { text: t('Auto (2.40)'), isDefault: true, index: 15, min: 0, max: 30, pct: 50 }
  }
  const num = Number.parseInt(val, 10)
  const clamped = Number.isFinite(num) ? Math.min(30, Math.max(0, num)) : 15
  const gammaVal = (clamped * 0.0533 + 1.6).toFixed(2)
  return {
    text: `${clamped} · ${gammaVal}γ`,
    isDefault: false,
    index: clamped,
    min: 0,
    max: 30,
    pct: (clamped / 30) * 100,
  }
}

function defaultResolutionLabel(): string {
  const size = outputSize(config.launch.console, 'default', hardware, config.launch.ultrawide).replace('x', '×')
  const profileLabel = isSeriesS() ? 'Series S' : 'Series X'
  return t('Default ({0} · {1})', size, profileLabel)
}

function renderResolutionSelectHtml(id: string): string {
  const resDef = definitions.get('resolution')
  const choices = resDef?.choices ?? ['1280x720', '1600x900', '1920x1080', '2560x1440', '3840x2160']
  const current = config.launch.resolution
  const opts: [string, string][] = [
    ['default', defaultResolutionLabel()],
    ...choices.map(c => [c, formatChoiceLabel(c)] as [string, string]),
  ]
  return `
    <div class="select-wrap">
      <select id="${id}" class="select-native" data-option="resolution">
        ${opts.map(([v, l]) => `<option value="${esc(v)}"${current === v ? ' selected' : ''}>${tx(l)}</option>`).join('')}
      </select>
      <span class="select-chevron">${icons.chevron}</span>
    </div>`
}

function isSeriesS(): boolean {
  return config.launch.console === 'series-s'
}

function nativeAvailable(): boolean {
  return allowsNative(config.launch.console, config.launch.resolution, settingValue('upscaler'), isNvidiaGpu(), hardware, config.launch.ultrawide)
}

// Keep a saved Native preference when changing profile or resolution. Display
// the effective fallback without silently overwriting the player's INI.
function displayChoice(key: string): string {
  const value = settingValue(key)
  return key === 'upscaler_mode' && value === 'native' && !nativeAvailable() ? 'quality' : value
}

function choicesFor(key: string, choices: string[]): string[] {
  return key === 'upscaler_mode' && !nativeAvailable() ? choices.filter(c => c !== 'native') : choices
}

function renderUpscalerModeSelectHtml(id: string, disabled = false): string {
  const def = definitions.get('upscaler_mode')
  const choices = choicesFor('upscaler_mode', def?.choices ?? ['native', 'ultra quality', 'quality', 'balanced', 'performance', 'ultra performance'])
  const current = displayChoice('upscaler_mode')
  const { console: profile, resolution } = config.launch
  const backend = settingValue('upscaler')
  const opts = ['default', ...choices].map(mode => {
    const label = mode === 'default' ? t('Auto') : formatChoiceLabel(mode)
    const size = renderDimensions(profile, resolution, mode, backend, isNvidiaGpu(), hardware, config.launch.ultrawide)
    return [mode, size ? `${label} · \u2066${size}\u2069` : label]
  })
  return `
    <div class="select-wrap">
      <select id="${id}" class="select-native" data-setting="upscaler_mode"${disabled ? ' disabled' : ''}>
        ${opts.map(([v, l]) => `<option value="${esc(v)}"${current === v ? ' selected' : ''}>${esc(l)}</option>`).join('')}
      </select>
      <span class="select-chevron">${icons.chevron}</span>
    </div>`
}

/* ============================================================================
 * PLAY VIEW (First-Run 2-Step Setup OR Ready Quick-Launch + Quick Graphics)
 * ============================================================================ */

// The Play/Stop button lives in the footer (updateChrome); the Play page only shows live stats.
function updateHeroButtons(): void {
  updateHeroLiveReadout()
}

function updateHeroLiveReadout(): void {
  const box = el('hero-telemetry')
  if (!box) return
  const show = !!process?.active && process.kind === 'play'
  box.hidden = !show
  if (!show) return

  const elapsedEl = el('telemetry-elapsed')
  const fpsEl = el('telemetry-fps')
  const msEl = el('telemetry-ms')
  if (elapsedEl) {
    elapsedEl.textContent = telemetry.startedAt ? formatDuration(Date.now() - telemetry.startedAt) : '00:00'
  }
  if (fpsEl) {
    fpsEl.innerHTML = telemetry.fps != null ? `${telemetry.fps.toFixed(1)}<small>FPS</small>` : '—'
  }
  if (msEl) {
    msEl.innerHTML = telemetry.frameMs != null ? `${telemetry.frameMs.toFixed(1)}<small>${tx('ms')}</small>` : '—'
  }
}

function updateShaderDrawer(): void {
  const drawer = el('shader-drawer')
  if (!drawer) return
  const show = !!process?.active && process.kind === 'shaders'
  drawer.hidden = !show
  if (!show || !process) return

  const msgEl = el('shader-msg')
  const pctEl = el('shader-pct')
  const track = el('shader-track')
  const fill = el('shader-fill')
  const cTrans = el('shader-c-translated')
  const cCached = el('shader-c-cached')
  const cPipes = el('shader-c-pipelines')
  const cElapsed = el('shader-c-elapsed')
  const cancelBtn = el<HTMLButtonElement>('shader-cancel')

  const done = process.done ?? shaderStats.translated
  const total = process.total ?? shaderStats.total
  const hasDeterminate = done != null && total != null && total > 0
  const pct = hasDeterminate ? Math.min(100, Math.round((Math.min(done, total) / total) * 100)) : null

  if (msgEl) {
    if (hasDeterminate) {
      msgEl.textContent = t('Translating shaders · {0} / {1}', done.toLocaleString(getLanguage()), total.toLocaleString(getLanguage()))
    } else if (!process.message || /^preparing shaders$/i.test(process.message.trim()) || /^starting/i.test(process.message.trim())) {
      msgEl.textContent = t('Scanning game shader archives (~1–2 min on first pass)…')
    } else {
      msgEl.textContent = backendText(process.message)
    }
  }
  if (cancelBtn) cancelBtn.disabled = stopping

  const prepSummary = el('shader-prep-summary')
  if (prepSummary) prepSummary.hidden = true

  if (pctEl) pctEl.textContent = pct != null ? `${pct}%` : '…'
  if (track && fill) {
    track.classList.toggle('indeterminate', !hasDeterminate)
    fill.style.width = pct != null ? `${pct}%` : '34%'
  }

  if (cTrans) {
    cTrans.textContent =
      done != null && total != null ? `${done.toLocaleString(getLanguage())} / ${total.toLocaleString(getLanguage())}` : done != null ? done.toLocaleString(getLanguage()) : '—'
  }
  if (cCached) cCached.textContent = shaderStats.cached != null ? shaderStats.cached.toLocaleString(getLanguage()) : '—'
  if (cPipes) cPipes.textContent = shaderStats.pipelines != null ? shaderStats.pipelines.toLocaleString(getLanguage()) : '—'
  if (cElapsed) {
    cElapsed.textContent = telemetry.startedAt ? formatDuration(Date.now() - telemetry.startedAt) : '00:00'
  }
}

function renderFirstRunSetup(): string {
  const step1Done = pathStates.gameDir.state === 'ok'
  const step2Done = pathStates.larpExe.state === 'ok'
  const extraIssue =
    pathStates.dataDir.state !== 'ok'
      ? t('Data directory: {0}', backendText(pathStates.dataDir.detail))
      : pathStates.cacheDir.state !== 'ok'
        ? t('Cache directory: {0}', backendText(pathStates.cacheDir.detail))
        : ''

  return `
    <section class="onboarding-card" aria-label="${tx('First-time setup')}">
      <ol class="setup-steps">
        <li class="setup-step ${step1Done ? 'done' : 'now'}">
          <span class="step-num">${step1Done ? icons.check : '1'}</span>
          <div class="step-copy">
            <strong>${tx('Choose your game folder')}</strong>
            <small class="${pathStates.gameDir.state === 'error' ? 'bad' : ''}">${esc(
              step1Done ? config.paths.gameDir : pathStates.gameDir.state === 'error' ? backendText(pathStates.gameDir.detail) : t('Folder containing game_scarlett_master.exe'),
            )}</small>
          </div>
          <div class="setup-step-actions">
            <button type="button" class="btn sm" data-action="open-link" data-link="get-game">
              ${icons.download}<span>${tx('Download Game')}</span>
            </button>
            <button type="button" class="btn ${step1Done ? 'sm' : 'primary sm'}" data-pick="gameDir">
              ${icons.folder}<span>${step1Done ? t('Change') : t('Choose Folder')}</span>
            </button>
          </div>
        </li>
        <li class="setup-step ${step2Done ? 'done' : step1Done ? 'now' : ''}">
          <span class="step-num">${step2Done ? icons.check : '2'}</span>
          <div class="step-copy">
            <strong>${tx('Locate Hyperport.exe')}</strong>
            <small class="${pathStates.larpExe.state === 'error' ? 'bad' : ''}">${esc(
              step2Done ? config.paths.larpExe : pathStates.larpExe.state === 'error' ? backendText(pathStates.larpExe.detail) : t('Found automatically when placed beside the launcher'),
            )}</small>
          </div>
          <button type="button" class="btn ${step2Done ? 'sm' : step1Done ? 'primary sm' : 'sm'}" data-pick="larpExe">
            ${icons.folder}<span>${step2Done ? t('Change') : t('Browse')}</span>
          </button>
        </li>
      </ol>
      ${
        extraIssue
          ? `<div class="setup-extra-issue">
              <span class="dot warn"></span>
              <span>${esc(extraIssue)}</span>
              <button type="button" class="link-btn" data-jump-settings="game">${tx('Fix in Game & Paths')}</button>
            </div>`
          : ''
      }
    </section>`
}

function renderMfgBannerOnPlay(): string {
  if (!isNvidiaGpu()) return ''
  const stack = dlssFgStackState()
  const fgVal = settingValue('frame_generation')
  const fgActive = fgVal !== 'default' && fgVal !== 'off'
  const genVal = settingValue('frame_generator')
  const usingDlssFg = fgActive && genVal !== 'fsr' && genVal !== 'xess'

  if (!stack.checked) return ''

  if (stack.streamlineReady && stack.mfgReady) {
    const enabled = config.launch.useMfgUnlocker
    return `
      <div class="mfg-inline-bar">
        <div class="mfg-inline-info">
          <span class="dot ${enabled ? 'ok' : 'hollow'}"></span>
          <span>
            <strong>MFG-Unlocker v1.8.2</strong>
            <span class="mfg-inline-sub">${
              enabled
                ? usingDlssFg
                  ? t('Active · DLSS Frame Gen unlocked for RTX 20/30/40')
                  : t('Ready · unlocks DLSS Frame Gen (2×–4×) on RTX 20/30/40')
                : t('Installed but turned off')
            }</span>
          </span>
        </div>
        <div class="mfg-inline-actions">
          ${
            !usingDlssFg
              ? `<button type="button" class="btn sm" data-action="apply-best-preset">${tx('Enable DLSS FG 2×')}</button>`
              : ''
          }
          <label class="switch" title="${tx('Toggle built-in MFG-Unlocker')}">
            <input type="checkbox" data-option="useMfgUnlocker"${enabled ? ' checked' : ''}>
            <span class="switch-track"></span>
          </label>
        </div>
      </div>`
  }

  return `
    <div class="mfg-inline-bar is-missing">
      <div class="mfg-inline-info">
        <span class="dot warn"></span>
        <span>
          <strong>${tx('Unlock Native DLSS Frame Generation')}</strong>
          <span class="mfg-inline-sub">${tx('Install Streamline + built-in MFG-Unlocker (RTX 20/30/40) — much cleaner than FSR FG.')}</span>
        </span>
      </div>
      <div class="mfg-inline-actions">
        <button type="button" class="btn sm primary" data-action="install-dlss-fg">
          ${icons.download}<span>${tx('Install & Unlock')}</span>
        </button>
      </div>
    </div>`
}

function renderXessBannerOnPlay(): string {
  if (!runtimesChecked) return ''
  const up = settingValue('upscaler')
  const fg = settingValue('frame_generation')
  const fgActive = fg !== 'default' && fg !== 'off'
  const gen = settingValue('frame_generator')
  const wantsXess = up === 'xess' || (fgActive && gen === 'xess')
  if (!wantsXess) return ''
  const missing = packages.some(pkg => pkg.id === 'xess' && pkg.status === 'Missing')
  if (!missing) return ''
  const unavailable = !config.paths.larpExe
  const disabled = unavailable || runtimeBusy || isBusyProcess() || updateInstalling
  return `
    <div class="mfg-inline-bar is-missing">
      <div class="mfg-inline-info">
        <span class="dot warn"></span>
        <span>
          <strong>${tx('Intel XeSS 3.0.2 Runtime Required')}</strong>
          <span class="mfg-inline-sub">${tx('Download verified Intel XeSS SR + Frame Gen + XeLL DLLs in one click.')}</span>
        </span>
      </div>
      <div class="mfg-inline-actions">
        <button type="button" class="btn sm primary" data-runtime="xess" data-unavailable="${unavailable}"${disabled ? ' disabled' : ''}>
          ${icons.download}<span>${tx('Install XeSS')}</span>
        </button>
      </div>
    </div>`
}

function renderQuickGraphicsInner(): string {
  const up = settingValue('upscaler')
  const fg = settingValue('frame_generation')
  const fgOff = fg === 'default' || fg === 'off'
  const gen = settingValue('frame_generator')

  const row = (label: string, hint: string, control: string): string => `
      <div class="quick-item">
        <div class="quick-copy">
          <span class="quick-label">${label}</span>
          <small class="quick-hint">${hint}</small>
        </div>
        <div class="quick-pair">${control}</div>
      </div>`

  return `
    ${renderFitBar(currentFit())}
    <div class="quick-grid">
      ${row(
        t('Console profile'),
        t('Series S uses less video memory. Series X shows more detail.'),
        renderSegmentedHtml('option', 'console', config.launch.console, [
          { value: 'series-s', label: 'Series S' },
          { value: 'series-x', label: 'Series X' },
        ]),
      )}
      ${row(t('Resolution'), t('Size of the game window.'), renderResolutionSelectHtml('quick-resolution'))}
      ${row(
        t('Upscaler'),
        displayChoice('upscaler_mode') !== settingValue('upscaler_mode') && up !== 'off'
          ? t('DLAA is unavailable with these settings. Using Quality.')
          : t('Boosts FPS by rendering fewer pixels.'),
        renderSegmentedHtml('setting', 'upscaler', up, segmentedTitleControls.upscaler) +
          renderUpscalerModeSelectHtml('quick-upscaler-mode', up === 'off'),
      )}
      ${row(
        t('Frame generation'),
        !fgOff && gen === 'xess' && !isIntelGpu()
          ? t('Intel XeSS runs at 2× on NVIDIA/AMD (3×/4× require Intel Arc).')
          : !fgOff && gen === 'fsr'
            ? t('AMD FSR inserts 1 generated frame (2×) on any GPU.')
            : t('Adds extra frames for smoother motion.'),
        renderSegmentedHtml('setting', 'frame_generation', fg, frameGenerationOptions()) +
          renderSegmentedHtml('setting', 'frame_generator', gen, segmentedTitleControls.frame_generator, fgOff),
      )}
      ${row(
        t('FPS cap'),
        t('Highest frame rate the game runs at.'),
        renderSegmentedHtml('setting', 'frame_rate', settingValue('frame_rate'), segmentedTitleControls.frame_rate),
      )}
    </div>
    ${renderFitHint()}
    ${renderXessBannerOnPlay()}
    ${renderMfgBannerOnPlay()}`
}

function updateQuickGraphics(): void {
  const host = el('quick-graphics-body')
  if (host) host.innerHTML = renderQuickGraphicsInner()
  updateChrome()
}

function renderFactsBarInner(): string {
  const gpuShort = compactGpuName(hardware?.gpu)
  const vram = hardware?.vramBytes != null ? formatBytes(hardware.vramBytes) : ''
  const gpuLine = vram ? `${gpuShort} · ${vram}` : gpuShort
  const gameName = config.paths.gameDir ? baseName(config.paths.gameDir) : t('Not set')
  const corePackages = packages.filter(p => p.id !== 'dlss-nr' && p.id !== 'dlss-nr-compat' && p.id !== 'dlss-latewarp')
  const verifiedCount = corePackages.filter(p => p.status === 'Verified').length
  const totalCount = corePackages.length || 9
  const rtOk = runtimesChecked && verifiedCount === totalCount
  const rtLabel = !runtimesChecked
    ? t('Checking runtimes…')
    : rtOk
      ? t('{0}/{1} runtimes verified', verifiedCount, totalCount)
      : t('Missing runtimes: {0}', totalCount - verifiedCount)
  const rebarChip = config.launch.resizableBar === 'on' ? 'ReBAR On' : 'ReBAR Off'

  return `
    <span class="fact-item" title="${esc(hardware?.gpu ?? '')}">
      <span class="dot ok"></span>
      <span>${esc(gpuLine)}</span>
    </span>
    <button type="button" class="fact-item clickable" data-jump-settings="graphics">
      <span class="dot ok"></span>
      <span>${esc(`DX12 · ${rebarChip}`)}</span>
    </button>
    <button type="button" class="fact-item clickable" data-jump-settings="game" title="${esc(config.paths.gameDir)}">
      ${icons.folder}
      <span>${esc(gameName)}</span>
    </button>
    <button type="button" class="fact-item clickable" data-tab="Runtimes">
      <span class="dot ${!runtimesChecked ? 'hollow' : rtOk ? 'ok' : 'warn'}"></span>
      <span>${esc(rtLabel)}</span>
    </button>`
}

function updateFactsBar(): void {
  const bar = el('play-facts')
  if (bar) bar.innerHTML = renderFactsBarInner()
}

function renderShaderPrepSummary(): string {
  if (!lastShaderPrepResult || (process?.active && process.kind === 'shaders')) return ''
  const r = lastShaderPrepResult
  const modeLabel = r.mode === 'full' ? t('Full') : r.mode === 'fast' ? t('Fast') : t('Balanced')
  return `
    <div class="shader-drawer" id="shader-prep-summary" aria-label="${tx('Last shader preparation result')}">
      <div class="shader-drawer-top">
        <div class="shader-drawer-title">
          <span class="dot ok"></span>
          <span>${tx('Shader Preparation Results ({0})', modeLabel)}</span>
          <span class="shader-drawer-msg">${esc(backendText(r.status))}</span>
        </div>
        <div class="shader-drawer-right">
          <button type="button" class="btn sm ghost" data-action="dismiss-shader-summary">${tx('Dismiss')}</button>
        </div>
      </div>
      <dl class="shader-counters">
        <div class="shader-counter"><dt>${tx('Translated')}</dt><dd>${r.translated.toLocaleString(getLanguage())} / ${r.total.toLocaleString(getLanguage())}</dd></div>
        <div class="shader-counter"><dt>${tx('Cached')}</dt><dd>${r.cached.toLocaleString(getLanguage())}</dd></div>
        <div class="shader-counter"><dt>${tx('Pipelines')}</dt><dd>${r.pipelines.toLocaleString(getLanguage())}</dd></div>
        <div class="shader-counter"><dt>${tx('Elapsed')}</dt><dd>${esc(r.elapsed)}</dd></div>
      </dl>
    </div>`
}

function renderPlayHardwareStrip(): string {
  const gpuShort = compactGpuName(hardware?.gpu)
  const vram = hardware?.vramBytes != null ? formatBytes(hardware.vramBytes) : ''
  const gpuText = vram ? `${gpuShort} (${vram})` : gpuShort
  const platLabel = hardware?.platformLabel || 'Windows x64'
  const cpuText = hardware?.logicalCores ? `${hardware.logicalCores} Threads · ${platLabel}` : platLabel
  const pipeText = `DX12 · ReBAR ${config.launch.resizableBar === 'on' ? 'On' : 'Off'} · Submit-Ahead ${config.launch.submitAhead ? 'On' : 'Off'}`
  const corePackages = packages.filter(p => p.id !== 'dlss-nr' && p.id !== 'dlss-nr-compat' && p.id !== 'dlss-latewarp')
  const verifiedCount = corePackages.filter(p => p.status === 'Verified').length
  const totalCount = corePackages.length || 9
  const rtText = !runtimesChecked
    ? t('Checking runtimes…')
    : verifiedCount === totalCount
      ? t('{0}/{1} runtimes verified', verifiedCount, totalCount)
      : t('Missing runtimes: {0}', totalCount - verifiedCount)
  const heroVer = boot?.appVersion || BUILTIN_WHATS_NEW.version
  return `
    <section class="hp-play-banner" aria-label="${tx('Hyperport Reborn Runtime')}">
      <div class="hp-play-banner-left">
        <img class="hp-logo-badge" src="${hyperportLogo}" alt="Hyperport Reborn">
        <div class="hp-play-banner-copy">
          <span class="hp-play-banner-title">Hyperport Reborn · v${esc(heroVer)}</span>
          <span class="hp-play-banner-sub">${tx('Universal Intel + AMD CPU · NVIDIA / AMD / Intel GPU · Windows 10 & 11')}</span>
        </div>
      </div>
    </section>
    <section class="hp-hw-strip" aria-label="${tx('System telemetry summary')}">
      <div class="hp-hw-tile">
        <span class="hp-hw-label">${tx('Graphics GPU')}</span>
        <span class="hp-hw-val" title="${esc(hardware?.gpu ?? '')}">${esc(gpuText)}</span>
      </div>
      <div class="hp-hw-tile">
        <span class="hp-hw-label">${tx('Processor Threads')}</span>
        <span class="hp-hw-val">${esc(cpuText)}</span>
      </div>
      <div class="hp-hw-tile">
        <span class="hp-hw-label">${tx('DirectX 12 Pipeline')}</span>
        <span class="hp-hw-val">${esc(pipeText)}</span>
      </div>
      <div class="hp-hw-tile">
        <span class="hp-hw-label">${tx('Runtime Stack')}</span>
        <span class="hp-hw-val">${esc(rtText)}</span>
      </div>
    </section>`
}

function renderPlay(): string {
  if (!ready) {
    return `
      <div class="play-stack">
        ${renderFirstRunSetup()}
        <footer class="facts-bar" id="play-facts">${renderFactsBarInner()}</footer>
      </div>`
  }

  return `
    <div class="play-stack">
      ${renderPlayHardwareStrip()}
      <section class="live-panel" id="hero-telemetry" aria-label="${tx('Live game stats')}" hidden>
        <div class="live-stat">
          <span class="live-stat-label">${tx('Frame rate')}</span>
          <span class="live-stat-val" id="telemetry-fps">—</span>
        </div>
        <div class="live-stat">
          <span class="live-stat-label">${tx('Frame time')}</span>
          <span class="live-stat-val" id="telemetry-ms">—</span>
        </div>
        <div class="live-stat">
          <span class="live-stat-label">${tx('Session')}</span>
          <span class="live-stat-val" id="telemetry-elapsed">00:00</span>
        </div>
      </section>
        <div class="shader-drawer" id="shader-drawer" aria-label="${tx('Shader preparation')}" hidden>
          <div class="shader-drawer-top">
            <div class="shader-drawer-title">
              <span class="dot live"></span>
              <span>${tx('Preparing Shaders')}</span>
              <span class="shader-drawer-msg" id="shader-msg">${tx('Starting…')}</span>
            </div>
            <div class="shader-drawer-right">
              <span class="shader-pct" id="shader-pct">…</span>
              <button type="button" class="btn sm" id="shader-cancel" data-action="stop-process">${tx('Cancel')}</button>
            </div>
          </div>
          <div class="progress-track indeterminate" id="shader-track" role="progressbar" aria-label="${tx('Shader preparation progress')}">
            <div class="progress-fill" id="shader-fill"></div>
          </div>
          <dl class="shader-counters">
            <div class="shader-counter"><dt>${tx('Translated')}</dt><dd id="shader-c-translated">—</dd></div>
            <div class="shader-counter"><dt>${tx('Cached')}</dt><dd id="shader-c-cached">—</dd></div>
            <div class="shader-counter"><dt>${tx('Pipelines')}</dt><dd id="shader-c-pipelines">—</dd></div>
            <div class="shader-counter"><dt>${tx('Elapsed')}</dt><dd id="shader-c-elapsed">00:00</dd></div>
          </dl>
        </div>
        ${renderShaderPrepSummary()}

      <section class="quick-card" aria-label="${tx('Quick graphics settings')}">
        <div class="section-head">
          <h2 class="section-title">${tx('Quick settings')}</h2>
          <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
            <span class="sync-pill" id="quick-sync-pill"><span class="dot ok"></span><span>${tx('Auto-saved')}</span></span>
            <span class="setting-desc" style="margin:0">${tx('Shader Prep Mode')}:</span>
            <div class="segmented" role="radiogroup" aria-label="${tx('Shader Preparation Mode')}">
              <button type="button" class="seg-btn" data-shader-prep="full" aria-pressed="${config.launch.shaderPrepMode === 'full'}" title="${tx('Translate shaders and compile compute + all graphics/mesh pipelines up front.')}">${tx('Full')}</button>
              <button type="button" class="seg-btn" data-shader-prep="balanced" aria-pressed="${!config.launch.shaderPrepMode || config.launch.shaderPrepMode === 'balanced'}" title="${tx('Translate shaders and compile compute shaders + previously used graphics shaders.')}">${tx('Balanced')}</button>
              <button type="button" class="seg-btn" data-shader-prep="fast" aria-pressed="${config.launch.shaderPrepMode === 'fast'}" title="${tx('Translate shaders only while reusing compatible driver pipelines.')}">${tx('Fast')}</button>
            </div>
            <button type="button" class="link-btn" data-jump-settings="graphics">
              <span>${tx('All settings')}</span>${icons.arrowRight}
            </button>
          </div>
        </div>
        <div id="quick-graphics-body">${renderQuickGraphicsInner()}</div>
      </section>

      <footer class="facts-bar" id="play-facts">${renderFactsBarInner()}</footer>
    </div>`
}

/* ============================================================================
 * SETTINGS VIEW (Downhill Revived Style: Clean Tabs, Flat Rows, Auto-Save)
 * ============================================================================ */

function renderTitleSettingRow(def: Definition): string {
  const isRes = def.launchOnly && def.key === 'resolution'
  const current = isRes ? config.launch.resolution : displayChoice(def.key)
  const modified = isRes ? isLaunchModified('resolution') : isTitleModified(def.key)
  const dim = getFieldDimState(def.key)
  const id = 'setting-' + def.key
  const desc = dim.disabled && dim.offHint ? dim.offHint
    : def.key === 'upscaler_mode' && isSeriesS() && !nativeAvailable()
      ? 'Series S DLAA requires DLSS and a resolution up to 2560×1440.'
      : friendlyDescriptions[def.key] ?? def.description

  let controlHtml = ''
  let cellClass = 'setting-control-cell'

  if (!isRes && (def.key === 'upscaler_sharpening' || def.key === 'gamma' || hdrSliderFields.includes(def.key))) {
    const sl = formatSliderReadout(def.key, current)
    controlHtml = `
      <div class="slider-control">
        <input type="range" id="${id}" class="slider-input ${sl.isDefault ? 'is-default' : ''}"
          data-slider="${esc(def.key)}" min="${sl.min}" max="${sl.max}" step="1" value="${sl.index}"
          style="--fill:${sl.pct}%" aria-label="${tx(def.label)}" aria-valuetext="${esc(sl.text)}"${dim.disabled ? ' disabled' : ''}>
        <span class="slider-readout ${sl.isDefault ? 'is-default' : ''}" id="slider-readout-${esc(def.key)}">${esc(sl.text)}</span>
      </div>`
  } else if (def.key === 'upscaler_mode') {
    cellClass += ' wide'
    controlHtml = renderUpscalerModeSelectHtml(id, dim.disabled)
  } else if (!isRes && segmentedTitleControls[def.key]) {
    const segOptions = def.key === 'frame_generation' ? frameGenerationOptions() : segmentedTitleControls[def.key]
    controlHtml = renderSegmentedHtml('setting', def.key, current, segOptions, dim.disabled)
  } else if (!isRes && isBinarySwitchDef(def)) {
    controlHtml = renderSegmentedHtml(
      'setting',
      def.key,
      current,
      [
        { value: 'default', label: t('Auto') },
        { value: 'off', label: t('Off') },
        { value: 'on', label: t('On') },
      ],
      dim.disabled,
    )
  } else {
    cellClass += ' wide'
    const defaultLabel = isRes
      ? defaultResolutionLabel()
      : def.defaultDetail
        ? t('Auto ({0})', def.key === 'frame_warp_reach' ? `${def.defaultDetail}°` : formatChoiceLabel(def.defaultDetail))
        : t('Auto')
    const opts: [string, string][] = [
      ['default', defaultLabel],
      ...def.choices.map(
        choice => [choice, def.key === 'first_person_fov' || def.key === 'frame_warp_reach' ? `${choice}°` : formatChoiceLabel(choice)] as [string, string],
      ),
    ]
    const attr = isRes ? 'data-option="resolution"' : `data-setting="${esc(def.key)}"`
    controlHtml = `
      <div class="select-wrap">
        <select id="${id}" class="select-native" ${attr}${dim.disabled ? ' disabled' : ''}>
          ${opts.map(([v, l]) => `<option value="${esc(v)}"${current === v ? ' selected' : ''}>${tx(l)}</option>`).join('')}
        </select>
        <span class="select-chevron">${icons.chevron}</span>
      </div>`
  }

  return `
    <div class="setting-row ${modified ? 'is-modified' : ''} ${dim.disabled ? 'is-dimmed' : ''}" data-row-key="${esc(def.key)}">
      <div class="setting-info">
        <div class="setting-label-row">
          <label class="setting-label" for="${id}">${esc(t(def.label))}</label>
          <span class="mod-dot" title="${esc(t('Modified from default'))}"></span>
        </div>
        ${def.advanced ? '' : '<p class="setting-desc">' + tx(desc) + '</p>'}
      </div>
      <div class="${cellClass}">
        <button type="button" class="btn sm icon-only ghost revert-btn"
          data-revert-kind="${isRes ? 'option' : 'setting'}" data-revert-key="${esc(def.key)}"
          title="${tx('Reset {0}', t(def.label))}" aria-label="${tx('Reset {0}', t(def.label))}"${dim.disabled ? ' disabled' : ''}>${icons.revert}</button>
        ${controlHtml}
      </div>
    </div>`
}

function renderLaunchFieldRow(field: LaunchFieldMeta): string {
  const id = field.control === 'dll' ? 'path-mfgUnlocker' : 'option-' + field.key
  const val = config.launch[field.key]
  const modified = isLaunchModified(field.key)
  const dim = getFieldDimState(field.key)

  let desc = dim.disabled && dim.offHint ? dim.offHint : field.description
  let extraAction = ''

  if (field.key === 'useMfgUnlocker' && !dim.disabled) {
    const stack = dlssFgStackState()
    if (stack.checked) {
      if (!stack.streamlineReady || !stack.mfgReady) {
        desc = t('Requires Streamline and the frame generation unlocker.')
        extraAction = `<button type="button" class="btn sm primary" data-action="install-dlss-fg">${icons.download}<span>${tx('Install')}</span></button>`
      }
    }
  }

  if (field.control === 'dll') {
    const strVal = String(val ?? '')
    return `
      <div class="setting-row is-path-row ${modified ? 'is-modified' : ''}" data-row-key="${esc(field.key)}">
        <div class="setting-path-head">
          <div class="setting-info">
            <div class="setting-label-row">
              <label class="setting-label" for="${id}">${tx(field.label)}</label>
              <span class="mod-dot" title="${tx('Modified from default')}"></span>
            </div>
            <p class="setting-desc">${tx(desc)}</p>
          </div>
          <button type="button" class="btn sm icon-only ghost revert-btn"
            data-revert-kind="option" data-revert-key="${esc(field.key)}"
            title="${tx('Clear {0}', t(field.label))}" aria-label="${tx('Clear {0}', t(field.label))}">${icons.revert}</button>
        </div>
        <div class="path-input-group">
          <input class="input" id="${id}" data-path="mfgUnlocker" spellcheck="false"
            value="${esc(strVal)}" placeholder="${tx('Auto · uses built-in mfg/MFGUnlocker.dll')}" title="${esc(strVal)}">
          ${strVal ? `<button type="button" class="btn sm icon-only ghost" data-clear-path="mfgUnlocker" title="${tx('Clear override')}" aria-label="${tx('Clear override')}">${icons.close}</button>` : ''}
          <button type="button" class="btn sm" data-pick="mfgUnlocker">${icons.folder}<span>${tx('Browse')}</span></button>
        </div>
      </div>`
  }

  let controlHtml = ''
  let cellClass = 'setting-control-cell'

  if (field.control === 'segmented' && field.choices) {
    controlHtml = renderSegmentedHtml(
      'option',
      field.key,
      String(val),
      field.choices.map(([v, l]) => ({ value: v, label: l })),
      dim.disabled,
    )
  } else if (field.control === 'select' && field.choices) {
    cellClass += ' wide'
    controlHtml = `
      <div class="select-wrap">
        <select id="${id}" class="select-native" data-option="${esc(field.key)}"${dim.disabled ? ' disabled' : ''}>
          ${field.choices.map(([v, l]) => `<option value="${esc(v)}"${String(val) === v ? ' selected' : ''}>${esc(t(l))}</option>`).join('')}
        </select>
        <span class="select-chevron">${icons.chevron}</span>
      </div>`
  } else if (field.control === 'toggle') {
    controlHtml = `
      ${extraAction}
      <label class="switch">
        <input id="${id}" type="checkbox" data-option="${esc(field.key)}"${val ? ' checked' : ''}${dim.disabled ? ' disabled' : ''}>
        <span class="switch-track"></span>
      </label>`
  } else {
    cellClass += ' num-cell'
    controlHtml = `
      <div class="num-wrap ${field.unit ? 'has-unit' : ''}">
        <input id="${id}" class="input" type="number" data-option="${esc(field.key)}"
          value="${val == null ? '' : esc(val)}"
          ${field.min != null ? `min="${field.min}"` : ''}
          ${field.max != null ? `max="${field.max}"` : ''}
          step="${field.control === 'integer' ? '1' : 'any'}"
          placeholder="${esc(t(field.placeholder ?? ''))}"${dim.disabled ? ' disabled' : ''}>
        ${field.unit ? `<span class="num-unit">${esc(field.unit)}</span>` : ''}
      </div>`
  }

  return `
    <div class="setting-row ${modified ? 'is-modified' : ''} ${dim.disabled ? 'is-dimmed' : ''}" data-row-key="${esc(field.key)}">
      <div class="setting-info">
        <div class="setting-label-row">
          <label class="setting-label" for="${id}">${esc(t(field.label))}</label>
          <span class="mod-dot" title="${esc(t('Modified from default'))}"></span>
        </div>
        <p class="setting-desc">${esc(t(desc))}</p>
      </div>
      <div class="${cellClass}">
        <button type="button" class="btn sm icon-only ghost revert-btn"
          data-revert-kind="option" data-revert-key="${esc(field.key)}"
          title="${tx('Reset {0}', t(field.label))}" aria-label="${tx('Reset {0}', t(field.label))}"${dim.disabled ? ' disabled' : ''}>${icons.revert}</button>
        ${controlHtml}
      </div>
    </div>`
}

function renderPathSettingRow(key: keyof Paths): string {
  const field = pathFields.find(f => f.key === key)!
  const val = config.paths[key]
  const st = pathStates[key]
  const dotCls = st.state === 'ok' ? 'ok' : st.state === 'optional' ? 'hollow' : 'warn'
  const stateCls = st.state === 'ok' ? 'ok' : st.state === 'optional' ? '' : 'warn'
  const clearBtn =
    field.optional && val
      ? `<button type="button" class="btn sm icon-only ghost" data-clear-path="${field.key}" title="${tx('Clear {0}', t(field.label))}" aria-label="${tx('Clear {0}', t(field.label))}">${icons.close}</button>`
      : ''

  return `
    <div class="setting-row is-path-row" data-path-row="${field.key}">
      <div class="setting-path-head">
        <div class="setting-info">
          <div class="setting-label-row">
            <span class="dot ${dotCls}" id="path-dot-${field.key}"></span>
            <label class="setting-label" for="path-${field.key}">${tx(field.label)}</label>
            <span class="path-state-inline ${stateCls}" id="path-state-${field.key}">${esc(backendText(st.detail))}</span>
          </div>
          <p class="setting-desc">${tx(field.help)}</p>
        </div>
      </div>
      <div class="path-input-group">
        <input class="input" id="path-${field.key}" data-path="${field.key}" spellcheck="false"
          value="${esc(val)}" placeholder="${tx(field.help)}" title="${esc(val)}">
        ${clearBtn}
        <button type="button" class="btn sm" data-pick="${field.key}">${icons.folder}<span>${tx('Browse')}</span></button>
      </div>
    </div>`
}

function renderFieldByKey(key: string): string {
  const def = definitions.get(key)
  if (def) return renderTitleSettingRow(def)
  const lf = launchFields.find(f => f.key === key)
  if (lf) return renderLaunchFieldRow(lf)
  return ''
}

function renderUpscalingCallout(): string {
  const nvidia = isNvidiaGpu()
  const stack = dlssFgStackState()

  if (!nvidia) {
    return `
      <div class="callout" role="note">
        <div class="callout-body">
          <span class="callout-icon">${icons.info}</span>
          <p class="callout-text">
            ${t('Smooth 60 FPS target with FSR or XeSS Quality upscaling and 2× frame generation.')}
          </p>
        </div>
        <div class="callout-actions">
          <button type="button" class="btn sm primary" data-action="apply-best-preset">${tx('Apply 60 FPS + FSR 2× Setup')}</button>
        </div>
      </div>`
  }

  const needsInstall = stack.checked && (!stack.streamlineReady || !stack.mfgReady)
  return `
    <div class="callout" role="note">
      <div class="callout-body">
        <span class="callout-icon">${icons.spark}</span>
        <p class="callout-text">
          ${t('Smooth 60 FPS target with DLSS, FSR, or XeSS upscaling and 2×–6× Frame Generation / MFG.')}
        </p>
      </div>
      <div class="callout-actions">
        ${
          needsInstall
            ? `<button type="button" class="btn sm primary" data-action="install-dlss-fg">${icons.download}<span>${tx('Install DLSS FG + MFG')}</span></button>`
            : ''
        }
        <button type="button" class="btn sm ${needsInstall ? '' : 'primary'}" data-action="apply-best-preset">${tx('Apply 60 FPS + RTX FG Setup')}</button>
      </div>
    </div>`
}

function renderDlssRuntimeCallouts(): string {
  if (!runtimesChecked) return ''
  const dlssAvailable = !getFieldDimState('dlssInt8').disabled
  const fg = settingValue('frame_generation')
  const fgActive = fg !== 'default' && fg !== 'off'
  const wantsXess = settingValue('upscaler') === 'xess' || (fgActive && settingValue('frame_generator') === 'xess')
  const isRtx50 = Boolean(hardware?.gpu && /\bRTX\s*50\d{2}\b/i.test(hardware.gpu))
  const features = [
    { enabled: wantsXess, id: 'xess', label: 'Intel XeSS 3.0.2' },
    { enabled: dlssAvailable && settingValue('ray_reconstruction') === 'on', id: 'dlss-rr', label: t('DLSS Ray Reconstruction') },
    { enabled: isNvidiaGpu() && settingValue('upscaler') !== 'off' && settingValue('frame_warp') === 'on', id: 'dlss-latewarp', label: t('RTX Reflex 2 Frame Warp') },
    {
      enabled: isNvidiaGpu() && (!hardware?.gpu || neuralRenderingGpu(hardware.gpu)) && settingValue('upscaler') !== 'off' && settingValue('neural_rendering') === 'on',
      id: isRtx50 ? 'dlss-nr' : 'dlss-nr-compat',
      label: t(isRtx50 ? 'DLSS 5 Neural Rendering (RTX 50)' : 'DLSS 5 Neural Rendering (RTX 20/30/40)'),
    },
    { enabled: dlssAvailable && config.launch.dlssInt8 !== 'off', id: 'dlss-int8', label: t('DLSS INT8 Accelerator') },
  ]
  const unavailable = !config.paths.larpExe
  const disabled = unavailable || runtimeBusy || isBusyProcess() || updateInstalling
  return features
    .filter(({ enabled, id }) => enabled && packages.some(pkg => pkg.id === id && pkg.status === 'Missing'))
    .map(({ id, label }) => `
      <div class="callout" role="note">
        <div class="callout-body">
          <span class="callout-icon">${icons.info}</span>
          <p class="callout-text">${tx('Install {0} to use this option.', label)}</p>
        </div>
        <div class="callout-actions">
          <button type="button" class="btn sm primary" data-runtime="${esc(id)}" data-unavailable="${unavailable}"${disabled ? ' disabled' : ''}>
            ${icons.download}<span>${tx('Install {0}', label)}</span>
          </button>
        </div>
      </div>`)
    .join('')
}

function formatKeyLabel(token: string): string {
  const map: Record<string, string> = {
    Mouse1: t('LMB'),
    Mouse2: t('RMB'),
    Mouse3: t('MMB'),
    Mouse4: t('MB4'),
    Mouse5: t('MB5'),
    WheelUp: t('Wheel ↑'),
    WheelDown: t('Wheel ↓'),
    CapsLock: 'Caps',
    Backspace: 'Bksp',
    Left: '←',
    Up: '↑',
    Right: '→',
    Down: '↓',
  }
  if (map[token]) return map[token]
  if (/^0x[0-9a-f]{2}$/i.test(token)) {
    const code = Number.parseInt(token.slice(2), 16)
    if (code >= 0x70 && code <= 0x7b) return `F${code - 0x6f}`
    if (code >= 0x60 && code <= 0x69) return `Num${code - 0x60}`
    const vkNames: Record<number, string> = {
      0x14: 'Caps',
      0x21: 'PgUp',
      0x22: 'PgDn',
      0x23: 'End',
      0x24: 'Home',
      0x2d: 'Ins',
      0x2e: 'Del',
      0xa0: 'LShift',
      0xa1: 'RShift',
      0xa2: 'LCtrl',
      0xa3: 'RCtrl',
      0xa4: 'LAlt',
      0xa5: 'RAlt',
      0xba: ';',
      0xbb: '=',
      0xbc: ',',
      0xbd: '-',
      0xbe: '.',
      0xbf: '/',
      0xc0: '`',
      0xdb: '[',
      0xdc: '\\',
      0xdd: ']',
      0xde: "'",
    }
    if (vkNames[code]) return vkNames[code]
  }
  return token
}

function domKeyToToken(event: KeyboardEvent): string | null {
  const { code, key } = event
  if (/^Key([A-Z])$/.test(code)) return code.slice(3)
  if (/^Digit([0-9])$/.test(code)) return code.slice(5)
  if (key.length === 1 && /^[a-z0-9]$/i.test(key)) return key.toUpperCase()
  const named: Record<string, string> = {
    Backspace: 'Backspace',
    Tab: 'Tab',
    Enter: 'Enter',
    NumpadEnter: 'Enter',
    ShiftLeft: 'Shift',
    ShiftRight: 'Shift',
    ControlLeft: 'Ctrl',
    ControlRight: 'Ctrl',
    AltLeft: 'Alt',
    AltRight: 'Alt',
    CapsLock: 'CapsLock',
    Space: 'Space',
    ArrowLeft: 'Left',
    ArrowUp: 'Up',
    ArrowRight: 'Right',
    ArrowDown: 'Down',
    PrintScreen: 'PrintScreen',
  }
  if (named[code]) return named[code]
  if (/^F([1-9]|1[0-2])$/.test(code)) {
    return code
  }
  if (/^Numpad([0-9])$/.test(code)) {
    return 'Num' + code.slice(6)
  }
  const extraVk: Record<string, number> = {
    CapsLock: 0x14,
    PageUp: 0x21,
    PageDown: 0x22,
    End: 0x23,
    Home: 0x24,
    Insert: 0x2d,
    Delete: 0x2e,
    Semicolon: 0xba,
    Equal: 0xbb,
    Comma: 0xbc,
    Minus: 0xbd,
    Period: 0xbe,
    Slash: 0xbf,
    Backquote: 0xc0,
    BracketLeft: 0xdb,
    Backslash: 0xdc,
    BracketRight: 0xdd,
    Quote: 0xde,
  }
  if (extraVk[code] != null) {
    return '0x' + extraVk[code].toString(16).toUpperCase().padStart(2, '0')
  }
  return null
}

function mouseButtonToToken(button: number): string | null {
  switch (button) {
    case 0:
      return 'Mouse1'
    case 2:
      return 'Mouse2'
    case 1:
      return 'Mouse3'
    case 3:
      return 'Mouse4'
    case 4:
      return 'Mouse5'
    default:
      return null
  }
}

async function refreshBindings(notify = false): Promise<void> {
  bindingsLoading = true
  bindingsError = undefined
  try {
    const payload = await invoke<BindingsPayload>('load_bindings', {
      bindingsPath: config.paths.bindings,
      gameDir: config.paths.gameDir,
    })
    bindingsState = payload.bindings
    bindingsPath = payload.path
    bindingsExists = payload.exists
    if (notify) setNotice(t('Reloaded bindings.ini from disk.'))
  } catch (error) {
    bindingsError = error instanceof Error ? error.message : String(error)
    if (notify) setNotice(error, true)
  } finally {
    bindingsLoading = false
    if (tab === 'Settings' && settingsTab === 'keybinds') drawSettingsTabContent()
  }
}

async function persistBindings(label = t('Saved')): Promise<void> {
  if (!bindingsState) return
  savingCount++
  updateSyncPill()
  try {
    const payload = await invoke<BindingsPayload>('save_bindings', {
      bindingsPath: config.paths.bindings,
      gameDir: config.paths.gameDir,
      bindings: bindingsState,
    })
    bindingsState = payload.bindings
    bindingsPath = payload.path
    bindingsExists = payload.exists
    bindingsError = undefined
    if (!config.paths.bindings && payload.path) {
      config.paths.bindings = payload.path
      await invoke<void>('save_config', { config })
    }
    flashSaved(label)
  } catch (error) {
    setNotice(error, true)
  } finally {
    savingCount = Math.max(0, savingCount - 1)
    updateSyncPill()
  }
}

function scheduleBindingsSave(label = t('Saved'), delay = 180): void {
  window.clearTimeout(bindingsSaveTimer)
  bindingsSaveTimer = window.setTimeout(() => {
    void persistBindings(label)
  }, delay)
}

function commitCapturedKey(token: string): void {
  if (!capturingBind || !bindingsState) return
  const { action, index } = capturingBind
  capturingBind = null
  const current = [...(bindingsState.keys[action] ?? [])]
  const existingIdx = current.findIndex(k => k.toLowerCase() === token.toLowerCase())
  if (index === null) {
    if (existingIdx === -1) current.push(token)
  } else {
    if (existingIdx !== -1 && existingIdx !== index) {
      current.splice(existingIdx, 1)
    }
    const targetIdx = Math.min(index, current.length)
    if (targetIdx < current.length) current[targetIdx] = token
    else current.push(token)
  }
  bindingsState.keys[action] = current
  drawSettingsTabContent()
  void persistBindings(t('Keybind saved'))
}

function renderAppearanceSection(): string {
  const active = detectActivePreset(config.theme)
  const custom = hasCustomTokenOverrides(config.theme)
  const preset = getPreset(active)
  const resolved = resolveEffectiveTokens(config.theme)
  const chips = PALETTE_PRESETS.map(p => {
    const pressed = p.id === active && !custom
    return `<button type="button" class="theme-chip" data-preset="${p.id}" aria-pressed="${pressed}" title="${tx(p.tagline)}">
      <span class="theme-chip-dots" aria-hidden="true">
        <span style="background:${p.tokens.bg}"></span>
        <span style="background:${p.tokens.surface}"></span>
        <span style="background:${p.tokens.accent}"></span>
      </span>
      <span>${tx(p.name)}</span>
    </button>`
  }).join('')

  const currentLang = config.language
  const langSelectHtml = `
    <div class="select-wrap">
      <select id="launcher-language" class="select-native" data-launcher-language="1">
        ${LAUNCHER_LANGUAGES.map(([code, label]) => `<option value="${esc(code)}"${currentLang === code ? ' selected' : ''}>${esc(code === 'auto' ? t(label) : label)}</option>`).join('')}
      </select>
      <span class="select-chevron">${icons.chevron}</span>
    </div>`

  return `
    <div class="adv-section">
      <h3 class="adv-section-title">${esc(t('Appearance & Language'))}</h3>
      <div class="flat-rows">
        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row">
              <label class="setting-label" for="launcher-language">${esc(t('Launcher Language'))}</label>
            </div>
            <p class="setting-desc">${esc(t('System Default follows Windows.'))}</p>
          </div>
          <div class="setting-control-cell wide">${langSelectHtml}</div>
        </div>
        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row">
              <span class="setting-label">${esc(t('Interface size'))}</span>
            </div>
            <p class="setting-desc">${esc(t('Auto scales text and controls to fit the window.'))}</p>
          </div>
          <div class="setting-control-cell">${renderUiScaleControl()}</div>
        </div>
        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row">
              <span class="setting-label">${esc(t('Color Theme'))}</span>
            </div>
            <p class="setting-desc">${esc(t('Changes colors in the launcher and game overlays.'))}</p>
          </div>
          <div class="setting-control-cell">
            <div class="theme-presets-inline">${chips}</div>
          </div>
        </div>
        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row">
              <span class="setting-label">${esc(t('Palette Studio'))}</span>
            </div>
            <p class="setting-desc">${esc(t('Customize individual colors.'))}</p>
          </div>
          <div class="setting-control-cell">
            <button type="button" class="palette-trigger" id="palette-trigger"
              data-action="open-palette" aria-haspopup="dialog" aria-expanded="${paletteOpen}" aria-controls="palette-drawer">
              <span class="swatch-trio" id="palette-trigger-swatches" aria-hidden="true">
                ${[resolved.bg, resolved.surface, resolved.accent].map(c => `<span class="swatch-dot" style="background:${c}"></span>`).join('')}
              </span>
              <span id="palette-trigger-name">${esc(custom ? t('{0} (Custom)', t(preset.name)) : t(preset.name))}</span>
            </button>
          </div>
        </div>
      </div>
    </div>`
}

function renderKeybindsTab(): string {
  if (bindingsLoading && !bindingsState) {
    return `<div class="empty-state">${tx('Loading bindings.ini…')}</div>`
  }
  if (!bindingsState) {
    return `<div class="empty-state">${esc(bindingsError ? backendText(bindingsError) : t('Could not load bindings.ini.'))}
      <div style="margin-top:10px"><button type="button" class="btn sm" data-action="reload-bindings">${icons.refresh}<span>${tx('Retry')}</span></button></div>
    </div>`
  }
  const b = bindingsState
  const aimSliderPct = Math.max(0, Math.min(100, ((b.aimSensitivity - 0.0001) / (0.01 - 0.0001)) * 100))
  const stickSliderPct = Math.max(0, Math.min(100, ((b.sensitivity - 0.01) / (0.5 - 0.01)) * 100))

  const groupsHtml = keybindGroups
    .map(group => {
      const rowsHtml = group.actions
        .map(action => {
          const bound = b.keys[action.key] ?? []
          const isCapturingHere = capturingBind?.action === action.key
          const pillsHtml = bound
            .map((token, idx) => {
              if (isCapturingHere && capturingBind?.index === idx) {
                return `<span class="kb-capture-box">
                  <span class="kb-capture-prompt">${tx('Press key / mouse…')}</span>
                  <button type="button" class="btn sm ghost" data-kb-bind-esc="1" title="${tx('Bind Escape key')}">Esc</button>
                  <button type="button" class="btn sm ghost" data-kb-cancel="1">${tx('Cancel')}</button>
                </span>`
              }
              return `<span class="kb-pill">
                <button type="button" class="kb-pill-key" data-kb-capture="${esc(action.key)}" data-kb-index="${idx}" title="${tx('Click to rebind ({0})', token)}">${esc(formatKeyLabel(token))}</button>
                <button type="button" class="kb-pill-remove" data-kb-remove="${esc(action.key)}" data-kb-index="${idx}" aria-label="${tx('Remove {0} from {1}', token, t(action.label))}">${icons.close}</button>
              </span>`
            })
            .join('')

          const addCaptureHtml =
            isCapturingHere && capturingBind?.index === null
              ? `<span class="kb-capture-box">
                  <span class="kb-capture-prompt">${tx('Press key / mouse…')}</span>
                  <button type="button" class="btn sm ghost" data-kb-bind-esc="1" title="${tx('Bind Escape key')}">Esc</button>
                  <button type="button" class="btn sm ghost" data-kb-cancel="1">${tx('Cancel')}</button>
                </span>`
              : `<button type="button" class="kb-add-btn" data-kb-capture="${esc(action.key)}">${bound.length ? t('+ Add') : t('+ Bind')}</button>`

          return `
            <div class="setting-row">
              <div class="setting-info">
                <div class="setting-label-row">
                  <span class="setting-label">${tx(action.label)}</span>
                  <span class="kb-pad-tag">${tx(action.pad)}</span>
                </div>
                <p class="setting-desc">${tx(action.description)}</p>
              </div>
              <div class="setting-control-cell">
                <div class="kb-pills">${pillsHtml}${addCaptureHtml}</div>
              </div>
            </div>`
        })
        .join('')

      if (group.collapsible) {
        return `
          <details class="card adv-disclosure" id="kb-look-disclosure"${lookKeysOpen ? ' open' : ''}>
            <summary>
              <span class="card-head-left">
                <span class="card-title">${tx(group.title)}</span>
                <span class="card-subtitle">${tx('Hold Alt + mouse or use I/J/K/L for 360° minigames (hotwiring, lockpicking, fishing)')}</span>
              </span>
              <span class="chevron">${icons.chevron}</span>
            </summary>
            <div class="flat-rows inset">${rowsHtml}</div>
          </details>`
      }

      return `
        <div class="adv-section">
          <h3 class="adv-section-title">${tx(group.title)}</h3>
          <div class="flat-rows">${rowsHtml}</div>
        </div>`
    })
    .join('')

  return `
    <div class="kb-toolbar">
      <div class="kb-toolbar-meta">
        <span class="kb-toolbar-path" title="${esc(bindingsPath)}">${esc(bindingsPath || 'bindings.ini')}${bindingsExists ? '' : tx(' (will be created on edit)')}</span>
        <span class="kb-toolbar-hint">${tx('Click any binding to rebind with keyboard, mouse buttons (LMB–MB5), or scroll wheel. Esc cancels capture.')}</span>
      </div>
      <button type="button" class="btn sm ghost" data-action="open-screenshots" title="${tx('Open screenshots folder')}">
        ${icons.folder}<span>${tx('Screenshots Folder')}</span>
      </button>
      <button type="button" class="btn sm ghost" data-action="reload-bindings" title="${tx('Reload bindings.ini from disk')}">
        ${icons.refresh}<span>${tx('Reload')}</span>
      </button>
    </div>

    <div class="callout">
      <div class="callout-body">
        <span class="callout-icon">${icons.info}</span>
        <span class="callout-text">${t('Choose Classic in the game’s controller settings to match these keys.')}</span>
      </div>
    </div>

    <div class="adv-section">
      <h3 class="adv-section-title">${tx('DualSense Controller')}</h3>
      <div class="callout-bar info-callout" style="margin-bottom:10px">
        <span class="callout-icon">${icons.info}</span>
        <span class="callout-text">${tx('PlayStation input supports Auto, Native, and SDL. If Auto stops responding, install SDL3 under Runtimes, select SDL in Controls → DualSense Controller and restart.')}</span>
      </div>
      <div class="flat-rows">${dualsenseFields.map(renderFieldByKey).join('')}</div>
    </div>

    <div class="adv-section">
      <h3 class="adv-section-title">${tx('Mouse, Aim & Sprint')}</h3>
      <div class="flat-rows">
        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">${tx('Native 1:1 Mouse Aim')}</span></div>
            <p class="setting-desc">${tx('Hooks the game camera for raw 1:1 mouse input without stick acceleration.')}</p>
          </div>
          <div class="setting-control-cell">
            <label class="switch">
              <input type="checkbox" data-kb-bool="nativeAim"${b.nativeAim ? ' checked' : ''}>
              <span class="switch-track"></span>
            </label>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">${tx('1:1 Aim Sensitivity')}</span></div>
            <p class="setting-desc">${tx('Radians per mouse count when Native 1:1 Aim is enabled (default 0.0015).')}</p>
          </div>
          <div class="setting-control-cell">
            <div class="kb-sens-control">
              <input type="range" class="range slider-input" data-kb-range="aimSensitivity" min="0.0001" max="0.01" step="0.0001"
                value="${Math.min(0.01, Math.max(0.0001, b.aimSensitivity))}" style="--fill:${aimSliderPct}%">
              <input type="number" class="input num" data-kb-num="aimSensitivity" min="0.00005" max="0.05" step="0.0001"
                value="${b.aimSensitivity}">
            </div>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">${tx('Stick Look Sensitivity')}</span></div>
            <p class="setting-desc">${tx('Fallback right-stick deflection per pixel when Native Aim is off or in weapon wheel (default 0.135).')}</p>
          </div>
          <div class="setting-control-cell">
            <div class="kb-sens-control">
              <input type="range" class="range slider-input" data-kb-range="sensitivity" min="0.01" max="0.5" step="0.005"
                value="${Math.min(0.5, Math.max(0.01, b.sensitivity))}" style="--fill:${stickSliderPct}%">
              <input type="number" class="input num" data-kb-num="sensitivity" min="0.005" max="5" step="0.005"
                value="${b.sensitivity}">
            </div>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">${tx('Invert Y-Axis')}</span></div>
            <p class="setting-desc">${tx('Swaps vertical up and down look direction for 1:1 mouse aim.')}</p>
          </div>
          <div class="setting-control-cell">
            <label class="switch">
              <input type="checkbox" data-kb-bool="invertY"${b.invertY ? ' checked' : ''}>
              <span class="switch-track"></span>
            </label>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">${tx('Menu & Map Mouse Cursor')}</span></div>
            <p class="setting-desc">${tx('Enables hover selection, left/right click, wheel scroll, and map dragging with the mouse.')}</p>
          </div>
          <div class="setting-control-cell">
            <label class="switch">
              <input type="checkbox" data-kb-bool="menuMouse"${b.menuMouse ? ' checked' : ''}>
              <span class="switch-track"></span>
            </label>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">${tx('On-Screen Button Prompts')}</span></div>
            <p class="setting-desc">${tx('Shows PC keyboard key caps matching your bindings.ini, PlayStation symbols, or Xbox icons (applies on next launch).')}</p>
          </div>
          <div class="setting-control-cell">
            <div class="segmented" role="radiogroup" aria-label="${tx('Button Prompts')}">${promptStyleOptions
              .map(
                opt =>
                  `<button type="button" class="seg-btn" data-kb-prompts="${esc(opt.value)}" aria-pressed="${b.prompts === opt.value}">${tx(opt.label)}</button>`,
              )
              .join('')}</div>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">${tx('Native PC Actions')}</span></div>
            <p class="setting-desc">${tx('Use the game’s keyboard controls for driving and other actions.')}</p>
          </div>
          <div class="setting-control-cell">
            <label class="switch">
              <input type="checkbox" data-kb-bool="nativeActions"${b.nativeActions ? ' checked' : ''}>
              <span class="switch-track"></span>
            </label>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">${tx('Scroll-Wheel Weapon Switch')}</span></div>
            <p class="setting-desc">${tx('Scroll wheel cycles weapons on foot and items inside the Weapon Wheel (Map zoom and Menus unaffected).')}</p>
          </div>
          <div class="setting-control-cell">
            <label class="switch">
              <input type="checkbox" data-kb-bool="wheelWeaponSwitch"${b.wheelWeaponSwitch ? ' checked' : ''}>
              <span class="switch-track"></span>
            </label>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">${tx('Per-Seat Keyboard Driving & Aircraft')}</span></div>
            <p class="setting-desc">${tx('W/S gas/brake & aircraft throttle, Shift/Ctrl lean/pitch, Space handbrake (cars & motorcycles), N horn, G landing gear, Q/E aircraft yaw. F5 toggles off live.')}</p>
          </div>
          <div class="setting-control-cell">
            <label class="switch">
              <input type="checkbox" data-kb-bool="keyboardDriving"${b.keyboardDriving ? ' checked' : ''}>
              <span class="switch-track"></span>
            </label>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">${tx('Vehicle Camera Auto-Center')}</span></div>
            <p class="setting-desc">${tx('Auto holds the camera free for 1.5s after mouse motion (GTA V PC feel). F8 cycles live in-game.')}</p>
          </div>
          <div class="setting-control-cell">
            <div class="segmented" role="radiogroup" aria-label="${tx('Vehicle Camera Auto-Center')}">${autoCenterOptions
              .map(
                opt =>
                  `<button type="button" class="seg-btn" data-kb-autocenter="${esc(opt.value)}" aria-pressed="${b.vehicleAutoCenter === opt.value}">${tx(opt.label)}</button>`,
              )
              .join('')}</div>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <div class="setting-label-row"><span class="setting-label">${tx('Sprint Mode')}</span></div>
            <p class="setting-desc">${tx('Only used if you bind an extra Auto-Sprint key (Shift already sprints on Classic via A).')}</p>
          </div>
          <div class="setting-control-cell">
            <div class="segmented" role="radiogroup" aria-label="${tx('Sprint Mode')}">${sprintModeOptions
              .map(
                opt =>
                  `<button type="button" class="seg-btn" data-kb-sprint="${esc(opt.value)}" aria-pressed="${b.sprintMode === opt.value}">${tx(opt.label)}</button>`,
              )
              .join('')}</div>
          </div>
        </div>
      </div>
    </div>

    ${groupsHtml}`
}

function drawSettingsTabContent(): void {
  const host = el('settings-content')
  if (!host) return

  // Update underline tabs active state
  for (const btn of document.querySelectorAll<HTMLButtonElement>('[data-settings-tab]')) {
    const active = btn.dataset.settingsTab === settingsTab
    btn.setAttribute('aria-selected', String(active))
  }

  // Update Reset Tab button label/visibility
  const resetBtn = el<HTMLButtonElement>('reset-tab-btn')
  if (resetBtn) {
    resetBtn.hidden = settingsTab === 'game'
  }

  if (settingsTab === 'graphics') {
    host.innerHTML = `
      ${renderFitBar(currentFit())}
      ${renderFitHint()}
      <div class="flat-rows">${graphicsTabFields.map(renderFieldByKey).join('')}</div>
      <div class="adv-section">
        <h3 class="adv-section-title">${esc(t('Post-Processing & Screen Effects'))}</h3>
        <div class="flat-rows">${postfxFields.map(renderFieldByKey).join('')}</div>
      </div>
      <div class="adv-section">
        <h3 class="adv-section-title">${esc(t('World & Performance'))}</h3>
        <div class="flat-rows">${worldFields.map(renderFieldByKey).join('')}</div>
      </div>`
    return
  }

  if (settingsTab === 'upscaling') {
    host.innerHTML = `
      ${renderUpscalingCallout()}
      ${renderDlssRuntimeCallouts()}
      <div class="flat-rows">${upscalingTabFields.map(renderFieldByKey).join('')}</div>
      <div class="adv-section">
        <h3 class="adv-section-title">${esc(t('Technology References'))}</h3>
        <div class="flat-rows">
          <div class="setting-row">
            <div class="setting-info">
              <div class="setting-label-row"><span class="setting-label">${tx('Upscaling & Frame Generation Guides')}</span></div>
              <p class="setting-desc">${tx('Official overview pages for NVIDIA DLSS, AMD FidelityFX Super Resolution, and Intel XeSS.')}</p>
            </div>
            <div class="setting-control-cell">
              <button type="button" class="btn sm" data-action="open-link" data-link="tech-dlss">${icons.arrowRight}<span>DLSS</span></button>
              <button type="button" class="btn sm" data-action="open-link" data-link="tech-fsr">${icons.arrowRight}<span>FSR</span></button>
              <button type="button" class="btn sm" data-action="open-link" data-link="tech-xess">${icons.arrowRight}<span>XeSS</span></button>
            </div>
          </div>
        </div>
      </div>`
    return
  }

  if (settingsTab === 'keybinds') {
    if (!bindingsState && !bindingsLoading && !bindingsError) {
      void refreshBindings()
    }
    host.innerHTML = renderKeybindsTab()
    return
  }

  if (settingsTab === 'game') {
    const verSummary = boot.clientVersion
      ? t('Launcher v{0} · Client v{1}', boot.appVersion, boot.clientVersion)
      : t('Launcher v{0} · Client runtime not set', boot.appVersion)
    const stableVerLabel = updateInfo?.latestStableVersion ? `v${updateInfo.latestStableVersion}` : t('Not published')
    const rcVerLabel = updateInfo?.latestRcVersion ? `v${updateInfo.latestRcVersion}` : t('None')
    const heapMode =
      config.launch.streamBudget === 1024
        ? '1024'
        : config.launch.streamBudget === 2048
          ? '2048'
          : 'auto'
    const rcBuildItem =
      updateInfo?.rcRelease?.assetUrl && updateInfo.latestRcVersion
        ? [
            {
              version: updateInfo.latestRcVersion,
              tag: `v${updateInfo.latestRcVersion.replace(/^v/i, '')}`,
              name: updateInfo.rcRelease.releaseName || `Hyperport v${updateInfo.latestRcVersion}`,
              releaseUrl: updateInfo.rcRelease.releaseUrl,
              assetUrl: updateInfo.rcRelease.assetUrl,
              assetSize: updateInfo.rcRelease.assetSize ?? 0,
              checksumsUrl: '',
            },
          ]
        : []
    const allInstallableBuilds = [
      ...rcBuildItem,
      ...(updateInfo?.previousReleases ?? []),
    ].filter((rel, idx, arr) => arr.findIndex(other => other.version === rel.version) === idx)
    host.innerHTML = `
      ${renderAppearanceSection()}
      <div class="flat-rows">
        ${gameTabLaunchFields.map(renderFieldByKey).join('')}
      </div>
      <div class="adv-section">
        <h3 class="adv-section-title">${esc(t('Main Server & Telemetry'))}</h3>
        <div class="flat-rows">
          <div class="setting-row">
            <div class="setting-info">
              <div class="setting-label-row">
                <span class="setting-label">${tx('Unified Main Server')}</span>
                <span class="runtime-tag">${esc(serverOverview?.online ? t('{0} online', serverOverview.playersOnline) : t('Offline'))}</span>
              </div>
              <p class="setting-desc">${tx('Single Main Server pipeline combining Latest Stable, Test Builds, and Historical Releases with unified DB, Discord alerts, and GitHub + GTAHub mirror sync.')}</p>
            </div>
            <div class="setting-control-cell">
              <span class="hp-server-pill is-online"><span class="dot ${serverOverview?.online ? 'ok' : 'hollow'}"></span><span class="hp-server-badge">MAIN</span></span>
              <button type="button" class="btn sm" data-action="sync-server"${serverSyncBusy ? ' disabled' : ''}>${icons.refresh}<span>${tx('Sync Server')}</span></button>
            </div>
          </div>
          <div class="setting-row">
            <div class="setting-info">
              <div class="setting-label-row"><span class="setting-label">${tx('Hyperport Server URL')}</span></div>
              <p class="setting-desc">${tx('Unified 3-in-1 server endpoint hosting API, unified database, and web portal. Mirrors GitHub and GTAHub automatically.')}</p>
            </div>
            <div class="setting-control-cell wide">
              <input type="text" class="input path-input sm" data-server-url value="${esc(config.serverUrl ?? '')}" placeholder="https://hyperport-server.zetrax472.workers.dev">
            </div>
          </div>
          <div class="setting-row">
            <div class="setting-info">
              <div class="setting-label-row"><span class="setting-label">${tx('Anonymous Telemetry & Heartbeat')}</span></div>
              <p class="setting-desc">${tx('Shares hardware summary and active session presence with the unified Main Server.')}</p>
            </div>
            <div class="setting-control-cell">
              <label class="switch">
                <input type="checkbox" data-telemetry-opt-in${config.telemetryOptIn !== false ? ' checked' : ''}>
                <span class="switch-track"></span>
              </label>
            </div>
          </div>
        </div>
      </div>
      <div class="adv-section">
        <h3 class="adv-section-title">${esc(t('3-Memory & Heap Allocation (VRAM · RAM · Virtual Memory)'))}</h3>
        <div class="flat-rows">
          <div class="setting-row">
            <div class="setting-info">
              <div class="setting-label-row">
                <span class="setting-label">${tx('Texture & Stream Heap Target')}</span>
              </div>
              <p class="setting-desc">${tx('Balances GPU stream categories & mip cache while keeping the native ~3.8 GiB required pool intact so loading never stalls. Pair with Virtual Memory Allocation above.')}</p>
            </div>
            <div class="setting-control-cell">
              <div class="segmented" role="radiogroup" aria-label="${tx('Texture & Stream Heap Target')}">
                <button type="button" class="seg-btn" data-heap-preset="auto" aria-pressed="${heapMode === 'auto'}">${tx('Auto')}</button>
                <button type="button" class="seg-btn" data-heap-preset="2048" aria-pressed="${heapMode === '2048'}">${tx('2048 MB Balanced')}</button>
                <button type="button" class="seg-btn" data-heap-preset="1024" aria-pressed="${heapMode === '1024'}">${tx('1024 MB Compact')}</button>
              </div>
            </div>
          </div>
          <div class="setting-row">
            <div class="setting-info">
              <div class="setting-label-row">
                <span class="setting-label">${tx('Smooth 60 FPS + Upscaler & FG Preset')}</span>
              </div>
              <p class="setting-desc">${tx('Targets a smooth 60 FPS cadence with Quality upscaling (DLSS / FSR / XeSS) and 2×–6× Frame Generation / MFG enabled.')}</p>
            </div>
            <div class="setting-control-cell">
              <button type="button" class="btn sm primary" data-action="apply-best-preset">${icons.spark}<span>${tx('Apply 60 FPS + FG Preset')}</span></button>
            </div>
          </div>
        </div>
      </div>
      <div class="adv-section">
        <h3 class="adv-section-title">${esc(t('Unified Updates & All Builds'))}</h3>
        <div class="flat-rows">
          <div class="setting-row">
            <div class="setting-info">
              <div class="setting-label-row">
                <span class="setting-label">${tx('Main Server Release Feed')}</span>
              </div>
              <p class="setting-desc">${esc(verSummary)} · ${tx('Latest Stable: {0} · Latest Test Build: {1}', stableVerLabel, rcVerLabel)}</p>
            </div>
            <div class="setting-control-cell">
              <button type="button" class="btn sm" data-action="check-update">${icons.refresh}<span>${tx('Check updates')}</span></button>
            </div>
          </div>
          ${
            allInstallableBuilds.length > 0
              ? allInstallableBuilds
                  .map(
                    rel => `
            <div class="setting-row">
              <div class="setting-info">
                <div class="setting-label-row">
                  <span class="setting-label">${esc(rel.name)} (v${esc(rel.version)})</span>
                </div>
                <p class="setting-desc">${tx('Unified feed release ({0}) — preserves saves, configs, and caches.', rel.assetSize ? formatBytes(rel.assetSize) : 'Hyperport-win64.zip')}</p>
              </div>
              <div class="setting-control-cell">
                <button type="button" class="btn sm" data-install-prev="${esc(rel.tag)}"${isBusyProcess() || runtimeBusy || updateInstalling ? ' disabled' : ''}>${icons.download}<span>${tx('Install v{0}', rel.version)}</span></button>
              </div>
            </div>`,
                  )
                  .join('')
              : `<div class="setting-row">
                  <div class="setting-info">
                    <div class="setting-label-row"><span class="setting-label">${tx('All Available Releases')}</span></div>
                    <p class="setting-desc">${tx('Check updates to list all published Hyperport stable, test, and previous releases.')}</p>
                  </div>
                  <div class="setting-control-cell">
                    <button type="button" class="btn sm" data-action="check-update">${icons.refresh}<span>${tx('Refresh list')}</span></button>
                  </div>
                </div>`
          }
        </div>
      </div>
      <div class="adv-section">
        <h3 class="adv-section-title">${esc(t('Discord Rich Presence'))}</h3>
        <div class="flat-rows">
          <div class="setting-row">
            <div class="setting-info">
              <div class="setting-label-row">
                <span class="setting-label">${tx('Live Presence Status')}</span>
                <span class="runtime-tag">${esc(discordRpcStatus?.connected ? t('Connected') : config.launch.discordRpc ? t('Standby') : t('Off'))}</span>
              </div>
              <p class="setting-desc">${tx('Displays live Hyperport Reborn status on Discord with the official logo and Hyperport GitHub button.')}</p>
            </div>
            <div class="setting-control-cell">
              <button type="button" class="btn sm" data-action="sync-discord-rpc">${icons.refresh}<span>${tx('Reconnect Discord')}</span></button>
            </div>
          </div>
          <div class="setting-row">
            <div class="setting-info">
              <div class="setting-label-row">
                <span class="setting-label">${tx('Discord Application ID')}</span>
              </div>
              <p class="setting-desc">${tx('Optional custom Discord App ID containing your hyperportlogo asset (blank uses built-in Hyperport ID).')}</p>
            </div>
            <div class="setting-control-cell wide">
              <input type="text" class="input path-input sm" data-discord-app-id value="${esc(config.launch.discordAppId ?? '')}" placeholder="${tx('Built-in ID (optional override)')}">
            </div>
          </div>
        </div>
      </div>
      <div class="adv-section">
        <h3 class="adv-section-title">${esc(t('Paths & Driver Profile'))}</h3>
        <div class="flat-rows">
          ${gameTabPathKeys.map(renderPathSettingRow).join('')}
          <div class="setting-row">
            <div class="setting-info">
              <div class="setting-label-row">
                <span class="setting-label">${tx('NVIDIA Driver Shader Profile')}</span>
              </div>
              <p class="setting-desc">${tx('Changes NVIDIA driver settings. May ask for administrator approval.')}</p>
            </div>
            <div class="setting-control-cell">
              <button type="button" class="btn sm" data-process="profile">${icons.spark}<span>${tx('Apply NV Profile')}</span></button>
            </div>
          </div>
          <div class="setting-row">
            <div class="setting-info">
              <div class="setting-label-row">
                <span class="setting-label">${tx('Launcher & Shader Cache Cleanup')}</span>
              </div>
              <p class="setting-desc">${tx('Clears corrupted shader or pipeline caches inside Hyperport cache folders. Saves, mods, and game files stay untouched.')}</p>
            </div>
            <div class="setting-control-cell">
              <button type="button" class="btn sm" data-action="clear-shader-cache"${isBusyProcess() ? ' disabled' : ''}><span>${tx('Clear Shader Cache')}</span></button>
              <button type="button" class="btn sm" data-action="clear-all-cache"${isBusyProcess() ? ' disabled' : ''}><span>${tx('Clear All Caches')}</span></button>
            </div>
          </div>
        </div>
      </div>`
    updateChrome()
    return
  }

  // Advanced tab: search bar + Engine Tuning + Overrides + Untested 65 engine fields
  const words = search.toLowerCase().trim().split(/\s+/).filter(Boolean)
  const matches = (...parts: string[]): boolean => {
    if (!words.length) return true
    const hay = parts.map(part => `${part} ${t(part)}`).join(' ').toLowerCase()
    return words.every(w => hay.includes(w))
  }

  const filterKeys = (keys: string[], groupLabel: string, searchAliases: string): string =>
    keys
      .map(key => {
        const def = definitions.get(key)
        if (def && matches(groupLabel, searchAliases, key, def.label, def.description, friendlyDescriptions[key] ?? '', ...(segmentedTitleControls[key] ?? []).map(item => item.label), ...def.choices, ...def.choices.map(formatChoiceLabel))) {
          return renderTitleSettingRow(def)
        }
        const lf = launchFields.find(f => f.key === key)
        const choices = lf?.choices?.map(c => c[1]) ?? []
        if (lf && matches(groupLabel, searchAliases, key, lf.label, lf.description, ...choices)) {
          return renderLaunchFieldRow(lf)
        }
        return ''
      })
      .join('')

  const engineHtml = filterKeys(advancedEngineFields, 'Engine & Performance Tuning', 'engine performance tuning')
  const overridesHtml =
    filterKeys(advancedOverrideFields, 'Overrides & Entitlements', 'overrides entitlements mfg unlocker') +
    (matches('shader replacements folder override', 'shaderReplace', t('Shader Replacements Folder')) ? renderPathSettingRow('shaderReplace') : '')

  const advancedDefs = [...definitions.values()].filter(def => def.advanced)
  let untestedCount = 0
  const untestedGroupsHtml = advancedGroups
    .map(group => {
      const defs = advancedDefs.filter(
        def =>
          advancedGroup(def) === group &&
          matches('Untested Title Graphics', 'untested engine graphics', group, def.key, def.label, def.description, ...def.choices, ...def.choices.map(formatChoiceLabel)),
      )
      if (!defs.length) return ''
      untestedCount += defs.length
      return `<div class="adv-group-title">${tx(group)} · ${defs.length}</div>
        <div class="flat-rows inset">${defs.map(renderTitleSettingRow).join('')}</div>`
    })
    .join('')

  let sections = ''
  if (engineHtml) {
    sections += `
      <div class="adv-section">
        <h3 class="adv-section-title">${tx('DLSS and performance')}</h3>
        <div class="flat-rows">${engineHtml}</div>
      </div>`
  }
  if (overridesHtml) {
    sections += `
      <div class="adv-section">
        <h3 class="adv-section-title">${tx('Overrides & Entitlements')}</h3>
        <div class="flat-rows">${overridesHtml}</div>
      </div>`
  }
  if (untestedGroupsHtml) {
    const isOpen = words.length > 0 || untestedOpen
    sections += `
      <details class="card adv-disclosure" id="advanced-disclosure"${isOpen ? ' open' : ''}>
        <summary>
          <span class="card-head-left">
            <span class="card-title">${tx('Experimental graphics')}</span>
            <span class="card-subtitle">${tx('{0} raw engine settings · host effect untested', untestedCount)}</span>
          </span>
          <span class="chevron">${icons.chevron}</span>
        </summary>
        ${untestedGroupsHtml}
      </details>`
  }

  host.innerHTML = `
    <div class="adv-search-row">
      <div class="search-wrap">
        <span class="search-icon">${icons.search}</span>
        <input type="text" class="input" id="setting-search" value="${esc(search)}"
          placeholder="${tx('Filter advanced & engine settings…')}" autocomplete="off" spellcheck="false" aria-label="${tx('Filter advanced settings')}">
        <button type="button" class="search-clear" id="search-clear" data-action="clear-search" aria-label="${tx('Clear search')}"${search ? '' : ' hidden'}>${icons.close}</button>
      </div>
      <button type="button" class="btn sm ghost" data-action="reload-settings" title="${tx('Reload settings.ini from disk')}">
        ${icons.refresh}<span>${tx('Reload INI')}</span>
      </button>
    </div>
    ${sections || `<div class="empty-state">${tx('No advanced settings match “{0}”.', search.trim())}</div>`}`
}

function renderSettings(): string {
  return `
    <div class="settings-shell">
      <div class="tabs-row">
        <div class="underline-tabs" role="tablist" aria-label="${tx('Settings categories')}">
          ${settingsTabs
            .map(
              item => `<button type="button" class="underline-tab" role="tab" data-settings-tab="${item.id}" aria-selected="${settingsTab === item.id}">${esc(t(item.label))}</button>`,
            )
            .join('')}
        </div>
        <div class="settings-header-right">
          <span class="sync-pill" id="settings-sync-pill"><span class="dot ok"></span><span>${esc(t('Auto-saved'))}</span></span>
          <button type="button" class="link-btn quiet" id="reset-tab-btn" data-action="reset-tab">
            ${icons.revert}<span>${esc(t('Reset tab'))}</span>
          </button>
        </div>
      </div>
      <div class="settings-content" id="settings-content"></div>
    </div>`
}

function syncSliderInPlace(key: string): void {
  const current = settingValue(key)
  const slider = document.querySelector<HTMLInputElement>(`input[data-slider="${CSS.escape(key)}"]`)
  if (!slider) return
  const sl = formatSliderReadout(key, current)
  slider.value = String(sl.index)
  slider.style.setProperty('--fill', `${sl.pct}%`)
  slider.classList.toggle('is-default', sl.isDefault)
  const readout = el('slider-readout-' + key)
  if (readout) {
    readout.textContent = sl.text
    readout.classList.toggle('is-default', sl.isDefault)
  }
  const row = slider.closest<HTMLElement>('.setting-row')
  if (row) row.classList.toggle('is-modified', isTitleModified(key))
}

function refreshSettingsViewPreservingFocus(): void {
  if (tab === 'Play') {
    updateQuickGraphics()
    return
  }
  if (tab !== 'Settings') return
  const activeEl = document.activeElement
  const activeKey =
    activeEl instanceof HTMLElement
      ? activeEl.id || activeEl.dataset.segKey || activeEl.dataset.option || activeEl.dataset.setting
      : undefined
  const activeSegVal = activeEl instanceof HTMLElement ? activeEl.dataset.segValue : undefined
  drawSettingsTabContent()
  if (activeKey) {
    const nextFocus = activeSegVal
      ? document.querySelector<HTMLElement>(
          `button[data-seg-key="${CSS.escape(activeKey)}"][data-seg-value="${CSS.escape(activeSegVal)}"]`,
        )
      : el(activeKey)
    nextFocus?.focus({ preventScroll: true })
  }
}

/* ============================================================================
 * RUNTIMES VIEW
 * ============================================================================ */

function runtimeFolderFor(pkg: Package): string {
  const root = larpRootDir()
  if (!root) return ''
  return pkg.folder ? `${root}\\${pkg.folder}` : root
}

function renderRuntimeBadgeHtml(status: string): string {
  if (status === 'Verified') return `${icons.shieldCheck}<span>${tx('SHA-256 Verified')}</span>`
  if (status === 'Downloading') return `<span class="dot live"></span><span>${tx('Downloading')}</span>`
  if (status === 'Installed') return `<span class="dot warn"></span><span>${tx('Hash Mismatch')}</span>`
  return `<span class="dot hollow"></span><span>${tx('Missing')}</span>`
}

function renderRuntimes(): string {
  const root = larpRootDir()
  const missingCount = packages.filter(p => p.status === 'Missing').length
  const verifiedCount = packages.filter(p => p.status === 'Verified').length
  const canInstallAll = missingCount > 0 && !!config.paths.larpExe

  const listHtml = packages.length
    ? packages
        .map(pkg => {
          const isDownloading = runtimeBusy && runtimeProgress?.id === pkg.id
          const status = isDownloading ? 'Downloading' : pkg.status
          const installLabel = pkg.status === 'Installed' ? t('Repair') : t('Install')
          const highlight = runtimeHighlights[pkg.id]
          const folderDisp = pkg.folder ? `${pkg.folder}\\` : '.\\'
          const dotCls =
            status === 'Verified'
              ? 'ok'
              : status === 'Downloading'
                ? 'live'
                : status === 'Installed'
                  ? 'warn'
                  : 'hollow'
          const missingNote = pkg.missing.length ? t('Missing: {0}', pkg.missing.join(', ')) : ''
          const mismatchNote = pkg.mismatched.length ? t('SHA-256 differs: {0}', pkg.mismatched.join(', ')) : ''
          const upd = runtimeUpdates.find(u => u.id === pkg.id)
          const updNote = upd
            ? upd.error
              ? upd.error
              : upd.hasUpdate
                ? t('Update available: v{0} → v{1}', upd.installedVersion, upd.latestVersion)
                : t('Latest upstream: v{0}', upd.latestVersion)
            : ''

          return `
            <article class="runtime-row">
              <div class="runtime-info">
                <div class="runtime-title-line">
                  <span class="dot ${dotCls}" id="rt-dot-${esc(pkg.id)}"></span>
                  <h2 class="runtime-title">${tx(pkg.title)}</h2>
                  ${highlight ? `<span class="runtime-tag">${tx(highlight)}</span>` : ''}
                  ${upd?.hasUpdate ? `<span class="runtime-tag">${tx('New: v{0}', upd.latestVersion)}</span>` : ''}
                  <span class="runtime-folder-tag">${esc(folderDisp)}</span>
                </div>
                <p class="runtime-detail">${tx(pkg.detail)}</p>
                ${missingNote ? `<p class="runtime-files-note">${esc(missingNote)}</p>` : ''}
                ${mismatchNote ? `<p class="runtime-files-note">${esc(mismatchNote)}</p>` : ''}
                ${updNote ? `<p class="runtime-files-note">${esc(updNote)}</p>` : ''}
              </div>
              <div class="runtime-actions">
                <span class="verify-badge" id="badge-${esc(pkg.id)}" data-status="${esc(status)}">${renderRuntimeBadgeHtml(status)}</span>
                ${
                  upd?.hasUpdate && upd.downloadUrl
                    ? `<button type="button" class="btn sm primary" data-update-runtime-id="${esc(pkg.id)}" data-update-runtime-ver="${esc(upd.latestVersion)}" data-update-runtime-url="${esc(upd.downloadUrl)}" data-unavailable="${!config.paths.larpExe}">${icons.download}<span>${tx('Update v{0}', upd.latestVersion)}</span></button>`
                    : ''
                }
                ${
                  pkg.status !== 'Verified'
                    ? `<button type="button" class="btn sm primary" data-runtime="${esc(pkg.id)}" data-unavailable="${!config.paths.larpExe}">${icons.download}<span>${installLabel}</span></button>`
                    : ''
                }
                <button type="button" class="btn sm" data-runtime="import" data-package="${esc(pkg.id)}" data-unavailable="${!config.paths.larpExe}" title="${tx('Import local verified files')}">
                  ${icons.upload}<span>${tx('Import')}</span>
                </button>
                <button type="button" class="btn sm ghost" data-open-runtime-folder="${esc(pkg.id)}" ${!root ? 'disabled' : ''} title="${tx('Open {0}', runtimeFolderFor(pkg) || t('runtime folder'))}">
                  ${icons.folder}<span>${tx('Folder')}</span>
                </button>
              </div>
              <div class="runtime-progress-slot" id="progress-${esc(pkg.id)}" hidden>
                <div class="runtime-progress-meta">
                  <span id="progress-label-${esc(pkg.id)}"></span>
                  <span id="progress-pct-${esc(pkg.id)}"></span>
                </div>
                <div class="progress-track indeterminate" id="progress-track-${esc(pkg.id)}">
                  <div class="progress-fill" id="progress-fill-${esc(pkg.id)}"></div>
                </div>
              </div>
            </article>`
        })
        .join('')
    : `<div class="empty-state">${runtimeLoading ? t('Verifying local runtime SHA-256 digests…') : t('Configure Hyperport.exe first to inspect runtimes.')}</div>`

  return `
    <div class="runtimes-stack">
      <section class="runtimes-header-bar">
        <div class="runtimes-summary">
          <div class="runtimes-summary-top">
            <span class="card-title">${tx('Verified Runtimes & MFG-Unlocker')}</span>
            <span class="readiness-pill">
              <span class="dot ${verifiedCount === packages.length && packages.length > 0 ? 'ok' : 'warn'}"></span>
              <span>${tx('{0}/{1} Verified', verifiedCount, packages.length || 8)}</span>
            </span>
          </div>
          <div class="runtimes-dir">
            <span class="runtimes-dir-text" title="${esc(root || t('Not configured'))}">${esc(root || t('Configure Hyperport.exe to set runtime directory'))}</span>
            ${root ? `<button type="button" class="btn sm icon-only ghost" data-action="copy-runtime-dir" title="${tx('Copy runtime folder path')}" aria-label="${tx('Copy runtime folder path')}">${icons.copy}</button>` : ''}
          </div>
        </div>
        <div class="runtimes-top-actions">
          <button type="button" class="btn sm" data-action="check-runtime-updates"${runtimeUpdateChecking || runtimeBusy ? ' disabled' : ''}>
            ${icons.refresh}<span>${runtimeUpdateChecking ? tx('Checking repos…') : tx('Check Runtime Updates')}</span>
          </button>
          <button type="button" class="btn sm" data-action="refresh-runtimes"${runtimeLoading ? ' disabled' : ''}>
            ${icons.refresh}<span>${tx('Recheck')}</span>
          </button>
          <button type="button" class="btn sm" data-open-runtime-folder="" ${!root ? 'disabled' : ''}>
            ${icons.folder}<span>${tx('Open Folder')}</span>
          </button>
          <button type="button" class="btn primary" data-runtime="all" data-unavailable="${!canInstallAll}">
            ${icons.download}<span>${missingCount > 0 ? t('Install All Missing ({0})', missingCount) : t('All Runtimes Verified')}</span>
          </button>
        </div>
      </section>

      <section class="card" id="runtime-list" aria-label="${tx('Runtime packages')}">
        ${listHtml}
      </section>
    </div>`
}

function drawRuntimeProgress(): void {
  for (const pkg of packages) {
    const slot = el('progress-' + pkg.id)
    const badge = el('badge-' + pkg.id)
    const dot = el('rt-dot-' + pkg.id)
    if (!slot || !badge) continue

    const update = runtimeProgress
    if (runtimeBusy && update?.id === pkg.id) {
      slot.hidden = false
      badge.dataset.status = 'Downloading'
      badge.innerHTML = renderRuntimeBadgeHtml('Downloading')
      if (dot) dot.className = 'dot live'

      const labelEl = el('progress-label-' + pkg.id)
      const pctEl = el('progress-pct-' + pkg.id)
      const track = el('progress-track-' + pkg.id)
      const fill = el('progress-fill-' + pkg.id)

      const sizeText = update.total
        ? `${formatBytes(update.bytes)} / ${formatBytes(update.total)}`
        : update.bytes > 0
          ? formatBytes(update.bytes)
          : ''
      const message = backendText(update.message)
      if (labelEl) labelEl.textContent = sizeText ? `${message} · ${sizeText}` : message

      const hasTotal = update.total != null && update.total > 0
      const pct = hasTotal ? Math.min(100, Math.round((Math.min(update.bytes, update.total!) / update.total!) * 100)) : null
      if (pctEl) pctEl.textContent = pct != null ? `${pct}%` : '…'
      if (track && fill) {
        track.classList.toggle('indeterminate', !hasTotal)
        fill.style.width = pct != null ? `${pct}%` : '34%'
      }
    } else {
      slot.hidden = true
      badge.dataset.status = pkg.status
      badge.innerHTML = renderRuntimeBadgeHtml(pkg.status)
      if (dot) {
        dot.className = 'dot ' + (pkg.status === 'Verified' ? 'ok' : pkg.status === 'Installed' ? 'warn' : 'hollow')
      }
    }
  }
}

/* ============================================================================
 * CONSOLE VIEW
 * ============================================================================ */

function lineMatchesFilter(line: StoredLogLine): boolean {
  if (logFilter !== 'all' && line.category !== logFilter) return false
  const needle = logSearch.trim().toLowerCase()
  if (!needle) return true
  return (
    line.text.toLowerCase().includes(needle) ||
    line.source.toLowerCase().includes(needle) ||
    line.timestamp.toLowerCase().includes(needle)
  )
}

function filteredLogs(): StoredLogLine[] {
  return logLines.filter(lineMatchesFilter)
}

function logFilterCounts(): { all: number; game: number; shaders: number } {
  let game = 0
  let shaders = 0
  for (const line of logLines) {
    if (line.category === 'shaders') shaders++
    else game++
  }
  return { all: logLines.length, game, shaders }
}

function formatPlainLog(line: StoredLogLine): string {
  return `[${line.timestamp}] [${line.source}] ${line.text}\n`
}

function createLogRowElement(line: StoredLogLine): HTMLDivElement {
  const row = document.createElement('div')
  row.className = 'log-row'
  const lower = line.text.toLowerCase()
  const isRealErr =
    line.source === 'stderr' &&
    (/\b(?:error|fatal)\b|panicked|0x887a|0x887e|0xc000|dxgi_error|failed to/i.test(lower) ||
      (!/\b(?:info|debug|trace|warn)\b/i.test(lower) && /error|fail|crash|exception/.test(lower)))
  const isWarn = line.source === 'stderr' && !isRealErr && /\bwarn(?:ing)?\b/i.test(lower)
  row.dataset.source = line.source === 'stderr' ? (isRealErr ? 'stderr' : 'stdout') : line.source
  row.dataset.level = isRealErr ? 'err' : isWarn ? 'warn' : 'info'

  const time = document.createElement('span')
  time.className = 'log-time'
  time.textContent = line.timestamp

  const src = document.createElement('span')
  src.className = 'log-src'
  src.textContent =
    line.source === 'stdout'
      ? 'OUT'
      : line.source === 'stderr'
        ? isRealErr
          ? 'ERR'
          : isWarn
            ? 'WRN'
            : 'INF'
        : 'SYS'

  const msg = document.createElement('span')
  msg.className = 'log-msg'
  msg.textContent = line.text

  row.append(time, src, msg)
  return row
}

let consoleCountsTimer: number | undefined

function scheduleConsoleFilterCounts(): void {
  if (consoleCountsTimer !== undefined) return
  consoleCountsTimer = window.setTimeout(() => {
    consoleCountsTimer = undefined
    updateConsoleFilterCounts()
  }, 120)
}

function updateConsoleFilterCounts(): void {
  if (tab !== 'Console') return
  const counts = logFilterCounts()
  const cAll = el('log-count-all')
  const cGame = el('log-count-game')
  const cShaders = el('log-count-shaders')
  if (cAll) cAll.textContent = String(counts.all)
  if (cGame) cGame.textContent = String(counts.game)
  if (cShaders) cShaders.textContent = String(counts.shaders)
  const meta = el('topbar-meta')
  if (meta) meta.textContent = getTopbarSubtitle()
}

function renderExtractedErrorsPanel(): string {
  if (!extractedErrors) return ''
  const rows = extractedErrors.lines.length
    ? extractedErrors.lines.map(line => `<div class="error-extract-line">${esc(line)}</div>`).join('')
    : `<div class="error-extract-line">${tx('No errors detected across {0} log file(s) or active console output.', extractedErrors.scannedFiles)}</div>`
  return `
    <div class="error-extract-panel" role="region" aria-label="${tx('Extracted errors')}">
      <div class="error-extract-head">
        <span class="error-extract-title">
          <span class="dot ${extractedErrors.errorCount > 0 ? 'bad' : 'ok'}"></span>
          <span>${tx('Extracted Errors: {0} ({1} log files checked)', extractedErrors.errorCount, extractedErrors.scannedFiles)}</span>
        </span>
        <div class="error-extract-actions">
          <button type="button" class="btn sm" data-action="copy-extracted-errors">${icons.copy}<span>${tx('Copy Errors')}</span></button>
          <button type="button" class="btn sm ghost" data-action="dismiss-extracted-errors" aria-label="${tx('Close extracted errors')}">${icons.close}</button>
        </div>
      </div>
      <div class="error-extract-list">${rows}</div>
      <p class="runtime-files-note" style="margin-top:6px;">${tx('Saved report: {0}', extractedErrors.savedPath)}</p>
    </div>`
}

function renderConsole(): string {
  const counts = logFilterCounts()
  return `
    <div class="console-shell">
      <div class="console-toolbar">
        <div class="pill-bar" role="group" aria-label="${tx('Console output filter')}">
          <button type="button" class="filter-pill" data-log-filter="all" aria-pressed="${logFilter === 'all'}">
            <span>${tx('All')}</span><span class="filter-pill-count" id="log-count-all">${counts.all}</span>
          </button>
          <button type="button" class="filter-pill" data-log-filter="game" aria-pressed="${logFilter === 'game'}">
            <span>${tx('Game')}</span><span class="filter-pill-count" id="log-count-game">${counts.game}</span>
          </button>
          <button type="button" class="filter-pill" data-log-filter="shaders" aria-pressed="${logFilter === 'shaders'}">
            <span>${tx('Shaders')}</span><span class="filter-pill-count" id="log-count-shaders">${counts.shaders}</span>
          </button>
        </div>
        <input type="search" id="console-search" class="console-search" value="${esc(logSearch)}" placeholder="${tx('Search console logs...')}" aria-label="${tx('Search console logs')}" />
        <div class="console-actions">
          <button type="button" class="filter-pill" id="toggle-autoscroll" data-action="toggle-autoscroll" aria-pressed="${autoScroll}">
            <span>${tx('Auto-scroll')}</span>
          </button>
          <button type="button" class="btn sm" id="copy-logs-btn" data-action="copy-logs">${icons.copy}<span>${tx('Copy')}</span></button>
          <button type="button" class="btn sm" data-action="clear-logs">${tx('Clear')}</button>
          <button type="button" class="btn sm" data-action="extract-errors">${icons.info}<span>${tx('Extract Errors')}</span></button>
          <button type="button" class="btn sm" data-action="download-logs">${icons.download}<span>${tx('Download Logs')}</span></button>
          <button type="button" class="btn sm" data-action="export-diagnostics">${icons.download}<span>${tx('Export ZIP')}</span></button>
          <button type="button" class="btn sm primary" data-action="send-report">${icons.github}<span>${tx('Send Report')}</span></button>
          <button type="button" class="btn sm" data-action="open-logs">${icons.folder}<span>${tx('Open Logs Folder')}</span></button>
        </div>
      </div>
      ${renderExtractedErrorsPanel()}
      <div class="console-window-bar">
        <span id="console-window-info">${tx('Retaining all captured lines with 0 deletions')}</span>
        <div class="console-window-nav">
          <button type="button" class="btn sm ghost" data-action="console-top">${tx('Top (#1)')}</button>
          <button type="button" class="btn sm ghost" data-action="console-prev">${tx('Earlier')}</button>
          <button type="button" class="btn sm ghost" data-action="console-next">${tx('Newer')}</button>
          <button type="button" class="btn sm ghost" data-action="console-bottom">${tx('Latest')}</button>
        </div>
      </div>
      <div class="console-surface">
        <div class="console-output" id="log-console" role="log" aria-label="${tx('Process output')}" tabindex="0"></div>
        <button type="button" class="btn sm primary jump-latest" id="jump-latest" data-action="jump-latest" hidden>${tx('Jump to latest')}</button>
      </div>
    </div>`
}

function updateConsoleWindowInfo(total: number, start: number, end: number): void {
  const info = el('console-window-info')
  if (!info) return
  if (total === 0) {
    info.textContent = t('0 lines captured (full history retained cleanly)')
    return
  }
  info.textContent = t(
    'Showing lines {0}–{1} of {2} captured (0 deleted)',
    start + 1,
    end,
    total,
  )
}

function appendConsoleLines(lines: StoredLogLine[], reset = false): void {
  const output = el('log-console')
  if (!output) return

  const allMatching = reset ? lines.filter(lineMatchesFilter) : logLines.filter(lineMatchesFilter)
  const total = allMatching.length

  if (!reset && consoleWindowEnd !== null) {
    // Viewing an older historical slice: keep position steady without mutating scrolled lines
    updateConsoleWindowInfo(total, Math.max(0, consoleWindowEnd - CONSOLE_DOM_WINDOW), Math.min(consoleWindowEnd, total))
    return
  }

  if (reset) {
    const end = consoleWindowEnd === null ? total : Math.min(Math.max(CONSOLE_DOM_WINDOW, consoleWindowEnd), total)
    const start = Math.max(0, end - CONSOLE_DOM_WINDOW)
    const visible = allMatching.slice(start, end)
    updateConsoleWindowInfo(total, start, end)

    output.replaceChildren()
    if (!visible.length) {
      output.innerHTML = `<div class="console-empty">${tx('No logs yet. Start the game or prepare shaders.')}</div>`
      return
    }
    const fragment = document.createDocumentFragment()
    for (const line of visible) fragment.append(createLogRowElement(line))
    output.append(fragment)

    if (autoScroll && consoleWindowEnd === null) {
      output.scrollTop = output.scrollHeight
      const jump = el('jump-latest')
      if (jump) jump.hidden = true
    }
    return
  }

  const incoming = lines.filter(lineMatchesFilter)
  if (!incoming.length) {
    updateConsoleWindowInfo(total, Math.max(0, total - CONSOLE_DOM_WINDOW), total)
    return
  }
  const empty = output.querySelector('.console-empty')
  if (empty) empty.remove()

  const fragment = document.createDocumentFragment()
  for (const line of incoming) fragment.append(createLogRowElement(line))
  output.append(fragment)

  const overflow = output.childElementCount - CONSOLE_DOM_WINDOW
  if (overflow > 0) {
    const range = document.createRange()
    range.setStart(output, 0)
    range.setEnd(output, Math.min(overflow, output.childElementCount))
    range.deleteContents()
  }
  updateConsoleWindowInfo(total, Math.max(0, total - output.childElementCount), total)

  if (autoScroll) {
    output.scrollTop = output.scrollHeight
    const jump = el('jump-latest')
    if (jump) jump.hidden = true
  }
}

/* ============================================================================
 * PALETTE STUDIO (Slide-over Drawer)
 * ============================================================================ */

function setPaletteOpen(next: boolean): void {
  paletteOpen = next
  const drawer = el('palette-drawer')
  const backdrop = el('drawer-backdrop')
  const trigger = el('palette-trigger')
  if (drawer) {
    drawer.classList.toggle('open', next)
    drawer.setAttribute('aria-hidden', String(!next))
  }
  if (backdrop) backdrop.classList.toggle('open', next)
  if (trigger) trigger.setAttribute('aria-expanded', String(next))

  if (next) {
    drawPaletteDrawer()
    window.setTimeout(() => {
      drawer?.querySelector<HTMLElement>('button, input')?.focus()
    }, 50)
  } else {
    trigger?.focus()
  }
}

function drawPaletteDrawer(): void {
  const body = el('palette-drawer-body')
  const resetBtn = el<HTMLButtonElement>('palette-reset-btn')
  if (!body) return

  const activePreset = detectActivePreset(config.theme)
  const custom = hasCustomTokenOverrides(config.theme)
  const resolved = resolveEffectiveTokens(config.theme)

  const presetsHtml = PALETTE_PRESETS.map(preset => {
    const isPressed = preset.id === activePreset && !custom
    return `
      <button type="button" class="preset-card" data-preset="${preset.id}" aria-pressed="${isPressed}">
        <span class="preset-card-left">
          <span class="preset-chip" aria-hidden="true">
            <span style="background:${preset.tokens.bg}"></span>
            <span style="background:${preset.tokens.surface}"></span>
            <span style="background:${preset.tokens.accent}"></span>
          </span>
          <span>
            <span class="preset-name">${tx(preset.name)}</span><br>
            <span class="preset-tagline">${tx(preset.tagline)}</span>
          </span>
        </span>
        <span class="preset-check">${icons.check}</span>
      </button>`
  }).join('')

  const coreHtml = CORE_TOKEN_KEYS.map(key => {
    const meta = THEME_TOKENS.find(t => t.key === key)!
    const val = resolved[key]
    return `
      <div class="swatch-field">
        <span class="swatch-field-label">${tx(meta.label)}</span>
        <div class="swatch-input-row">
          <input type="color" class="swatch-picker" data-swatch-picker="${key}" value="${val}" aria-label="${tx('{0} color picker', t(meta.label))}">
          <input type="text" class="swatch-hex" data-swatch-hex="${key}" value="${val}" maxlength="7" spellcheck="false" aria-label="${tx('{0} hex', t(meta.label))}">
        </div>
      </div>`
  }).join('')

  const allTokensHtml = THEME_TOKENS.map(meta => {
    const val = resolved[meta.key]
    return `
      <div class="token-row">
        <span class="token-row-label" title="--${meta.key}">${tx(meta.label)}</span>
        <input type="color" class="swatch-picker" data-swatch-picker="${meta.key}" value="${val}" aria-label="${tx('{0} picker', t(meta.label))}">
        <input type="text" class="swatch-hex" data-swatch-hex="${meta.key}" value="${val}" maxlength="7" spellcheck="false" aria-label="${tx('{0} hex', t(meta.label))}">
      </div>`
  }).join('')

  body.innerHTML = `
    <div>
      <div class="drawer-section-label">${tx('Color Presets')}</div>
      <div class="preset-list">${presetsHtml}</div>
    </div>
    <div>
      <div class="drawer-section-label">${tx('Quick Swatches')}</div>
      <div class="swatch-grid">${coreHtml}</div>
    </div>
    <details class="tokens-disclosure" id="palette-tokens-disclosure"${tokensOpen ? ' open' : ''}>
      <summary>
        <span>${tx('All 14 CSS Tokens')}</span>
        <span class="chevron">${icons.chevron}</span>
      </summary>
      <div class="token-list">${allTokensHtml}</div>
    </details>`

  if (resetBtn) {
    resetBtn.textContent = custom ? t('Reset Overrides') : t('Reset Default')
    resetBtn.disabled = !custom && activePreset === 'zetra-green'
  }
}

function applyTokenColorChange(tokenKey: string, hexValue: string, fromCoreAccent = false): void {
  const normalized = normalizeHex(hexValue)
  if (!isValidHex(normalized)) return

  if (detectActivePreset(config.theme) === 'ink') {
    const inkTokens = getPreset('ink').tokens
    config.theme.colors = { ...inkTokens, ...config.theme.colors }
  }

  config.theme.colors[tokenKey] = normalized

  if (fromCoreAccent && tokenKey === 'accent') {
    const autoInk = contrastInkForHex(normalized)
    config.theme.colors['accent-fg'] = autoInk
    for (const input of document.querySelectorAll<HTMLInputElement>(
      `[data-swatch-picker="accent-fg"], [data-swatch-hex="accent-fg"]`,
    )) {
      input.value = autoInk
      input.removeAttribute('aria-invalid')
    }
  }

  for (const input of document.querySelectorAll<HTMLInputElement>(
    `[data-swatch-picker="${CSS.escape(tokenKey)}"], [data-swatch-hex="${CSS.escape(tokenKey)}"]`,
  )) {
    if (document.activeElement !== input) input.value = normalized
    input.removeAttribute('aria-invalid')
  }

  config.serverEnv = 'main'
  config.updateChannel = 'stable'
  syncLauncherAudio()
  applyThemeToDocument(config.theme)
  updatePaletteTrigger()

  const activePreset = detectActivePreset(config.theme)
  const custom = hasCustomTokenOverrides(config.theme)
  for (const btn of document.querySelectorAll<HTMLButtonElement>('.preset-card[data-preset]')) {
    btn.setAttribute('aria-pressed', String(btn.dataset.preset === activePreset && !custom))
  }
  const resetBtn = el<HTMLButtonElement>('palette-reset-btn')
  if (resetBtn) {
    resetBtn.textContent = custom ? t('Reset Overrides') : t('Reset Default')
    resetBtn.disabled = !custom && activePreset === 'zetra-green'
  }

  scheduleColorSave()
}

/* ============================================================================
 * Main View Renderer
 * ============================================================================ */

function renderModCatalogRow(m: ModRepoStatus): string {
  const isDownloading = modBusyId === m.id
  const dotCls = isDownloading
    ? 'live'
    : m.hasUpdate
      ? 'warn'
      : m.installed
        ? m.enabled
          ? 'ok'
          : 'hollow'
        : 'hollow'
  const statusLabel = isDownloading
    ? modProgress?.message || t('Downloading…')
    : m.hasUpdate
      ? t('Update available')
      : m.installed
        ? m.enabled
          ? m.installedVersion === 'installed'
            ? t('Installed')
            : t('Installed v{0}', m.installedVersion)
          : t('Disabled')
        : t('Missing')
  const verLine = m.error
    ? m.error
    : m.latestVersion
      ? m.hasUpdate
        ? t('Update available: v{0} → v{1}', m.installedVersion || 'none', m.latestVersion)
        : t('Latest release: v{0}', m.latestVersion)
      : m.installed
        ? t('Not checked yet — click Check & Install or Check Mod Updates')
        : t('Not checked yet — click Check & Install or Check Mod Updates')

  const primaryActionBtn = m.downloadUrl && m.latestVersion
    ? m.hasUpdate
      ? `<button type="button" class="btn sm primary" data-action="mod-repo-install" data-mod-id="${esc(m.id)}" data-mod-ver="${esc(m.latestVersion)}" data-mod-url="${esc(m.downloadUrl)}"${modBusyId ? ' disabled' : ''}>${icons.download}<span>${tx('Update v{0}', m.latestVersion)}</span></button>`
      : m.installed
        ? `<button type="button" class="btn sm" data-action="mod-repo-install" data-mod-id="${esc(m.id)}" data-mod-ver="${esc(m.latestVersion)}" data-mod-url="${esc(m.downloadUrl)}"${modBusyId ? ' disabled' : ''}>${icons.refresh}<span>${tx('Reinstall')}</span></button>`
        : `<button type="button" class="btn sm primary" data-action="mod-repo-install" data-mod-id="${esc(m.id)}" data-mod-ver="${esc(m.latestVersion)}" data-mod-url="${esc(m.downloadUrl)}"${modBusyId ? ' disabled' : ''}>${icons.download}<span>${tx('Install v{0}', m.latestVersion)}</span></button>`
    : `<button type="button" class="btn sm ${m.installed ? '' : 'primary'}" data-action="mod-repo-check-install" data-mod-id="${esc(m.id)}"${modBusyId || modCatalogChecking ? ' disabled' : ''}>${icons.download}<span>${tx('Check & Install')}</span></button>`

  const progBytes = isDownloading && modProgress ? modProgress.bytes : 0
  const progTotal = isDownloading && modProgress ? modProgress.total : null
  const progPct = progTotal && progTotal > 0 ? Math.min(100, Math.round((progBytes * 100) / progTotal)) : null

  return `
    <article class="runtime-row">
      <div class="runtime-info">
        <div class="runtime-title-line">
          <span class="dot ${dotCls}"></span>
          <h2 class="runtime-title">${esc(m.title)}</h2>
          ${m.hasUpdate && m.latestVersion ? `<span class="runtime-tag">${tx('New: v{0}', m.latestVersion)}</span>` : ''}
          <span class="runtime-folder-tag">${esc(m.primaryFile)}</span>
        </div>
        <p class="runtime-detail">${esc(m.detail)}</p>
        <p class="runtime-files-note">${esc(verLine)}</p>
      </div>
      <div class="runtime-actions">
        <span class="verify-badge">${esc(statusLabel)}</span>
        ${primaryActionBtn}
        <button type="button" class="btn sm ghost" data-action="open-link" data-link="mod-${esc(m.id)}" title="${esc(m.repoUrl)}">
          ${icons.github}<span>${tx('Repo')}</span>
        </button>
      </div>
      ${
        isDownloading
          ? `<div class="runtime-progress-slot" id="mod-progress-${esc(m.id)}">
              <div class="runtime-progress-meta">
                <span id="mod-progress-label-${esc(m.id)}">${esc(modProgress?.message || t('Downloading…'))}</span>
                <span id="mod-progress-pct-${esc(m.id)}">${progPct !== null ? `${progPct}%` : ''}</span>
              </div>
              <div class="progress-track${progPct === null ? ' indeterminate' : ''}" id="mod-progress-track-${esc(m.id)}">
                <div class="progress-fill" id="mod-progress-fill-${esc(m.id)}" style="width:${progPct ?? 35}%"></div>
              </div>
            </div>`
          : ''
      }
    </article>`
}

function renderMods(): string {
  const list = modList ?? []
  const enabledCount = list.filter(m => m.enabled).length
  const catalogRows = (modCatalog ?? []).length
    ? (modCatalog ?? []).map(renderModCatalogRow).join('')
    : `<div class="empty-state">${tx('Loading mod repositories…')}</div>`

  const rows = list.length
    ? list
        .map(
          (m, idx) => `
          <article class="runtime-row">
            <div class="runtime-info">
              <div class="runtime-title-line">
                <span class="dot ${m.enabled ? 'ok' : 'hollow'}"></span>
                <span class="mod-order-pill">#${(m.orderIndex ?? idx) + 1}</span>
                <h2 class="runtime-title">${esc(m.name)}</h2>
                <span class="runtime-tag">${esc(m.kind)}</span>
                <span class="runtime-tag">${esc(m.source)}</span>
              </div>
              <p class="runtime-detail mono">${esc(m.path)}</p>
              ${m.conflict ? `<div class="mod-conflict-banner"><span>⚠ ${esc(m.conflict)}</span></div>` : ''}
            </div>
            <div class="runtime-actions">
              ${
                m.readOnly
                  ? `<span class="runtime-tag">${tx('Detected (Read-Only)')}</span>`
                  : `<div class="mod-order-group">
                      <button type="button" class="btn sm ghost" data-action="mod-order" data-mod-name="${esc(m.name)}" data-mod-delta="-1" title="${tx('Move earlier in load order')}">↑</button>
                      <button type="button" class="btn sm ghost" data-action="mod-order" data-mod-name="${esc(m.name)}" data-mod-delta="1" title="${tx('Move later in load order')}">↓</button>
                    </div>
                    <button type="button" class="btn sm ${m.enabled ? '' : 'primary'}" data-action="mod-toggle" data-mod-path="${esc(m.path)}" data-mod-enable="${String(!m.enabled)}">
                      <span>${m.enabled ? tx('Disable') : tx('Enable')}</span>
                    </button>
                    <button type="button" class="btn sm ghost" data-action="mod-uninstall" data-mod-path="${esc(m.path)}" title="${tx('Remove')}">
                      <span>${tx('Remove')}</span>
                    </button>`
              }
            </div>
          </article>`,
        )
        .join('')
    : `<div class="empty-state">${modsLoading ? t('Scanning native mods, VISE plugins & scripts…') : t('No mods installed yet. Add native DLLs, .asi plugins, VISE plugins, scripts, presets, audio packs, or .zip packages outside your title folder.')}</div>`

  const modUpdatesCount = (modCatalog ?? []).filter(m => m.hasUpdate).length
  const conflictCount = list.filter(m => !!m.conflict).length
  return `
    <div class="mods-stack">
      <section class="runtimes-header-bar">
        <div class="runtimes-summary">
          <div class="runtimes-summary-top">
            <span class="card-title">${tx('Universal Mods, Plugins, Audio & Presets Manager')}</span>
            <span class="readiness-pill">
              <span class="dot ${enabledCount > 0 ? 'ok' : 'hollow'}"></span>
              <span>${tx('{0} active / {1} total', enabledCount, list.length)}</span>
            </span>
            ${conflictCount > 0 ? `<span class="runtime-tag" style="color:var(--warn,#fbbf24)">${tx('{0} conflict(s)', conflictCount)}</span>` : ''}
          </div>
          <p class="runtime-detail">${tx('Manage native DLL mods, .asi / .vise plugins, scripts (.lua, .cs, .py, .js), presets (.ini, .json), custom audio packs, and .zip mod archives safely inside %APPDATA%\\Zetra\\Launcher\\mods with load-order & conflict checks.')}</p>
        </div>
        <div class="runtimes-top-actions">
          <button type="button" class="btn sm primary" data-action="check-mod-updates"${modCatalogChecking || !!modBusyId ? ' disabled' : ''}>
            ${icons.refresh}<span>${modCatalogChecking ? tx('Checking…') : tx('Check Mod Updates')}</span>
          </button>
          <button type="button" class="btn sm" data-action="mod-install">${icons.upload}<span>${tx('Add Mod / ZIP / Pack')}</span></button>
          <button type="button" class="btn sm ghost" data-action="open-mods-folder">${icons.folder}<span>${tx('Open Mods Folder')}</span></button>
          <button type="button" class="btn sm" data-action="mods-refresh"${modsLoading ? ' disabled' : ''}>${icons.refresh}<span>${tx('Refresh')}</span></button>
        </div>
      </section>
      <div class="mods-dropzone" id="mods-dropzone">
        <span>${tx('Drag & drop .zip archives, .asi / .dll / .vise plugins, scripts, presets, or custom audio files anywhere in the Mods view — proxy dxgi.dll files are auto-renamed cleanly.')}</span>
      </div>
      <section class="card" aria-label="${tx('Mod Repositories (Downloads & Updates)')}">
        <div class="card-head-line">
          <h3 class="card-title">${tx('Mod Repositories (Downloads & Updates)')}</h3>
          ${modUpdatesCount > 0 ? `<span class="runtime-tag">${tx('{0} update(s)', modUpdatesCount)}</span>` : ''}
        </div>
        ${catalogRows}
      </section>
      <section class="card" aria-label="${tx('Installed Mods & Plugins')}">
        <div class="card-head-line">
          <h3 class="card-title">${tx('Installed Mods & Plugins')}</h3>
        </div>
        ${rows}
      </section>
    </div>`
}

function renderCredits(): string {
  const isLicenses = creditsSubTab === 'licenses'
  const starText = githubStats?.online ? githubStats.stargazersCount.toLocaleString(getLanguage()) : githubStatsLoading ? '…' : '—'
  const dlText = githubStats?.online ? githubStats.totalDownloads.toLocaleString(getLanguage()) : githubStatsLoading ? '…' : '—'
  const relText = githubStats?.online ? githubStats.releaseCount.toLocaleString(getLanguage()) : githubStatsLoading ? '…' : '—'
  const tagText = githubStats?.online && githubStats.latestTag ? githubStats.latestTag : githubStatsLoading ? '…' : `v${boot?.appVersion || BUILTIN_WHATS_NEW.version}`

  return `
    <div class="credits-stack">
      <div class="credits-subtabs">
        <div class="segmented" role="tablist" aria-label="${tx('Credits and Open-Source Licenses')}">
          <button type="button" class="seg-btn" data-credits-view="credits" aria-pressed="${!isLicenses}">${tx('Credits')}</button>
          <button type="button" class="seg-btn" data-credits-view="licenses" aria-pressed="${isLicenses}">${tx('Open-Source Licenses')}</button>
        </div>
        ${
          !isLicenses
            ? `<button type="button" class="btn sm" data-action="refresh-gh-stats"${githubStatsLoading ? ' disabled' : ''}>
                ${icons.refresh}<span>${githubStatsLoading ? tx('Refreshing…') : tx('Refresh Stats')}</span>
              </button>`
            : ''
        }
      </div>

      ${
        !isLicenses
          ? `<section class="credits-hero">
              <div class="credits-hero-left">
                <img class="credits-hero-logo" src="${hyperportLogo}" alt="Hyperport Reborn">
                <div>
                  <h2 class="credits-hero-title">Hyperport Reborn</h2>
                  <p class="credits-hero-sub">${tx('Created, Integrated, Built & Tested by Zetra (mr-zetra)')}</p>
                </div>
              </div>
              <div class="wn-track-actions">
                <button type="button" class="btn sm primary" data-action="open-upi-modal">
                  ${icons.upi}<span>${tx('Support Zetra')}</span>
                </button>
                <button type="button" class="btn sm" data-action="open-link" data-link="hyperport-website"><span>${tx('Website')}</span></button>
                <button type="button" class="btn sm" data-action="open-link" data-link="github">${icons.github}<span>GitHub</span></button>
                <button type="button" class="btn sm" data-action="open-link" data-link="gtahub-repo"><span>GTAHub Mirror</span></button>
                <button type="button" class="btn sm" data-action="open-link" data-link="youtube">${icons.youtube}<span>YouTube</span></button>
                <button type="button" class="btn sm" data-action="open-link" data-link="discord">${icons.discord}<span>Discord</span></button>
                <button type="button" class="btn sm" data-action="open-link" data-link="fluxer">${icons.fluxer}<span>Fluxer</span></button>
              </div>
            </section>

            <section class="gh-stats-grid" aria-label="${tx('GitHub Repository Stats')}">
              <div class="gh-stat-card">
                <span class="gh-stat-label">${tx('GitHub Stars')}</span>
                <span class="gh-stat-val">${esc(starText)}</span>
              </div>
              <div class="gh-stat-card">
                <span class="gh-stat-label">${tx('Release Downloads')}</span>
                <span class="gh-stat-val">${esc(dlText)}</span>
              </div>
              <div class="gh-stat-card">
                <span class="gh-stat-label">${tx('Published Releases')}</span>
                <span class="gh-stat-val">${esc(relText)}</span>
              </div>
              <div class="gh-stat-card">
                <span class="gh-stat-label">${tx('Latest Repository Tag')}</span>
                <span class="gh-stat-val">${esc(tagText)}</span>
              </div>
            </section>

            <section class="card" aria-label="${tx('Independent HYPERPORT Engine')}">
              <div class="runtime-info">
                <h3 class="card-title">${tx('Universal Engine Architecture by Zetra')}</h3>
                <p class="runtime-detail">${tx('Hyperport.exe compiles DXIL shaders, generates pipeline caches, runs universal Intel/AMD CPU and NVIDIA/AMD/Intel DX12 scheduling with Win11 IoRing / Win10 OVERLAPPED DirectStorage, and keeps all caches and saves isolated outside your game files.')}</p>
              </div>
            </section>`
          : `<section class="card" aria-label="${tx('Open-Source Licenses & Upstream Notices')}">
              <div class="runtime-info">
                <h3 class="card-title">${tx('GNU General Public License v3.0 or later (GPL-3.0-or-later)')}</h3>
                <p class="runtime-detail">${tx('Hyperport integrates and builds upon open-source Xbox/Windows translation research, shader compilers, memory allocators, and SDK runtimes. Full license texts are preserved in the licenses folder beside the launcher.')}</p>
              </div>
            </section>

            <div class="credits-grid">
              <article class="credit-card">
                <div>
                  <h3>HYPERPORT Core & Runtime Architecture (mr-zetra)</h3>
                  <p>${tx('Primary DirectX 12 translation runtime, shader replacements, NVIDIA/AMD/Intel pipelines, anti-lag cadence, and Streamline/DLSS/FSR/XeSS integration (GPL-3.0-or-later).')}</p>
                </div>
                <div class="credit-card-foot">
                  <span class="credit-repo-url">github.com/mr-zetra/hyperport</span>
                  <button type="button" class="btn sm" data-action="open-link" data-link="github"><span>GitHub</span></button>
                </div>
              </article>

              <article class="credit-card">
                <div>
                  <h3>Larp & Larp-AMD (larpcity)</h3>
                  <p>${tx('Foundational Xbox Scarlett compatibility runtime, PE & XVD loader, HLE OS subsystems, RDNA detection, fog/water shader fixes, and Win11 IoRing DirectStorage pipeline (GPL-3.0-or-later).')}</p>
                </div>
                <div class="credit-card-foot">
                  <span class="credit-repo-url">github.com/larpcity/larp</span>
                  <button type="button" class="btn sm" data-action="open-link" data-link="larp-repo"><span>GitHub</span></button>
                </div>
              </article>

              <article class="credit-card">
                <div>
                  <h3>MiniXS & MiniXS Launcher (Androtim)</h3>
                  <p>${tx('Hardware adapter heuristics, TDR diagnostics, background shader cache pruner, JIT parachute guards, and sanitized diagnostic ZIP bundler (GPL-3.0-or-later).')}</p>
                </div>
                <div class="credit-card-foot">
                  <span class="credit-repo-url">github.com/Androtim/MiniXS</span>
                  <button type="button" class="btn sm" data-action="open-link" data-link="minixs-repo"><span>GitHub</span></button>
                </div>
              </article>

              <article class="credit-card">
                <div>
                  <h3>VI-Ultrawide · DirectX 12 Agility SDK · D3D12MA · Tauri</h3>
                  <p>${tx('Ultrawide HUD/FOV scaling v0.1.11, MFG-Unlocker, D3D12 Memory Allocator (MIT), DirectX 12 Agility SDK, DXC, mimalloc (MIT), and Tauri v2.')}</p>
                </div>
                <div class="credit-card-foot">
                  <span class="credit-repo-url">hyperport-server.zetrax472.workers.dev</span>
                  <button type="button" class="btn sm" data-action="open-link" data-link="hyperport-website"><span>${tx('Open Site')}</span></button>
                </div>
              </article>
            </div>`
      }
    </div>`
}

async function refreshMods(): Promise<void> {
  modsLoading = true
  if (tab === 'Mods') renderPane()
  try {
    const [listed, catalog] = await Promise.all([
      invoke<ModEntry[]>('list_mods', {
        larpExe: config.paths.larpExe,
        gameDir: config.paths.gameDir || null,
      }),
      invoke<ModRepoStatus[]>('list_mod_catalog'),
    ])
    modList = listed
    if (!modCatalog) {
      modCatalog = catalog
    } else {
      // Merge fresh local installed/enabled state into cached upstream checks.
      modCatalog = catalog.map(fresh => {
        const prev = modCatalog?.find(c => c.id === fresh.id)
        if (!prev) return fresh
        return {
          ...fresh,
          latestVersion: prev.latestVersion,
          hasUpdate: prev.hasUpdate && fresh.installed ? prev.hasUpdate : false,
          releaseUrl: prev.releaseUrl || fresh.releaseUrl,
          downloadUrl: prev.downloadUrl,
          assetName: prev.assetName,
          error: prev.error,
        }
      })
    }
  } catch (error) {
    modList = []
    setNotice(String(error), true)
  } finally {
    modsLoading = false
    if (tab === 'Mods') renderPane()
  }
}

async function checkModRepoUpdates(): Promise<ModRepoStatus[] | null> {
  if (modCatalogChecking || modBusyId) return null
  modCatalogChecking = true
  if (tab === 'Mods') renderPane()
  try {
    modCatalog = await invoke<ModRepoStatus[]>('check_mod_repo_updates')
    const updates = modCatalog.filter(m => m.hasUpdate).length
    setNotice(
      updates > 0
        ? t('Checked {0} mod repositories: {1} update(s) available.', modCatalog.length, updates)
        : t('All {0} mod repositories match latest upstream releases.', modCatalog.length),
    )
    return modCatalog
  } catch (error) {
    setNotice(String(error), true)
    return null
  } finally {
    modCatalogChecking = false
    if (tab === 'Mods') renderPane()
  }
}

function drawModProgress(): void {
  if (!modProgress) return
  const slot = el(`mod-progress-${modProgress.id}`)
  if (!slot) {
    if (tab === 'Mods') renderPane()
    return
  }
  const label = el(`mod-progress-label-${modProgress.id}`)
  const pct = el(`mod-progress-pct-${modProgress.id}`)
  const track = el(`mod-progress-track-${modProgress.id}`)
  const fill = el(`mod-progress-fill-${modProgress.id}`)
  const percent =
    modProgress.total && modProgress.total > 0
      ? Math.min(100, Math.round((modProgress.bytes * 100) / modProgress.total))
      : null
  if (label) label.textContent = modProgress.message
  if (pct) pct.textContent = percent !== null ? `${percent}%` : ''
  if (track) track.classList.toggle('indeterminate', percent === null)
  if (fill) fill.style.width = `${percent ?? 35}%`
}

async function installModRepo(id: string, version: string, downloadUrl: string): Promise<void> {
  if (modBusyId) return
  modBusyId = id
  modProgress = { id, message: t('Downloading…'), bytes: 0, total: null }
  if (tab === 'Mods') renderPane()
  try {
    modCatalog = await invoke<ModRepoStatus[]>('install_mod_repo', { id, version, downloadUrl })
    await refreshMods()
    setNotice(t('Updated {0} to v{1}.', id, version))
  } catch (error) {
    setNotice(String(error), true)
  } finally {
    modBusyId = null
    modProgress = null
    if (tab === 'Mods') renderPane()
  }
}

function renderPane(): void {
  const canvas = el('canvas')
  const pane = el('pane')
  if (!canvas || !pane) return

  canvas.classList.toggle('is-console', tab === 'Console')
  pane.setAttribute('aria-labelledby', 'tab-' + tab)

  switch (tab) {
    case 'Play':
      pane.innerHTML = renderPlay()
      break
    case 'Setup':
      pane.innerHTML = renderSetup()
      break
    case 'Settings':
      pane.innerHTML = renderSettings()
      drawSettingsTabContent()
      break
    case 'Runtimes':
      pane.innerHTML = renderRuntimes()
      drawRuntimeProgress()
      break
    case 'Mods':
      if (modList === null && !modsLoading) void refreshMods()
      pane.innerHTML = renderMods()
      break
    case 'Console':
      pane.innerHTML = renderConsole()
      appendConsoleLines(logLines, true)
      wireConsoleScroll()
      break
    case 'WhatsNew':
      pane.innerHTML = renderWhatsNew()
      break
    case 'Credits':
      if (githubStats === null && !githubStatsLoading) void refreshGithubStats(false)
      pane.innerHTML = renderCredits()
      break
  }

  updateChrome()
}

function wireConsoleScroll(): void {
  const output = el('log-console')
  if (!output) return
  output.addEventListener('scroll', () => {
    const atBottom = output.scrollHeight - output.scrollTop - output.clientHeight < 36
    const jump = el('jump-latest')
    if (!atBottom && autoScroll) {
      autoScroll = false
      const btn = el('toggle-autoscroll')
      if (btn) btn.setAttribute('aria-pressed', 'false')
      if (jump) jump.hidden = false
    } else if (atBottom && !autoScroll) {
      if (jump) jump.hidden = true
    }
  })
}

/* ============================================================================
 * Backend Data Sync & IPC Actions
 * ============================================================================ */

async function refreshReady(): Promise<void> {
  const allKeys: (keyof Paths)[] = ['gameDir', 'larpExe', 'dataDir', 'cacheDir', 'bindings', 'shaderReplace']
  const requiredKeys: (keyof Paths)[] = ['gameDir', 'larpExe', 'dataDir', 'cacheDir']
  const snapshot = allKeys.map(k => config.paths[k])

  const results = await Promise.allSettled(
    allKeys.map((key, i) => invoke<void>('check_path', { key, path: snapshot[i] })),
  )

  if (allKeys.some((k, i) => config.paths[k] !== snapshot[i])) return

  const wasReady = ready
  allKeys.forEach((key, i) => {
    const field = pathFields.find(f => f.key === key)!
    const raw = snapshot[i]
    const res = results[i]
    if (res.status === 'fulfilled') {
      if (field.optional && !raw) {
        pathStates[key] = { state: 'optional', detail: key === 'shaderReplace' ? 'Auto' : 'Optional' }
      } else {
        pathStates[key] = { state: 'ok', detail: field.optional ? 'Active' : 'Ready' }
      }
    } else {
      const reason = String(res.reason ?? 'Invalid path')
      pathStates[key] = {
        state: raw ? 'error' : 'missing',
        detail: raw ? reason : 'Not set',
      }
    }
  })

  ready = requiredKeys.every(k => pathStates[k].state === 'ok')
  if (tab === 'Play' && (wasReady !== ready || !ready)) {
    renderPane()
  } else if (tab === 'Play') {
    updateFactsBar()
    updateChrome()
  } else if (tab === 'Settings' && (settingsTab === 'game' || settingsTab === 'advanced')) {
    drawSettingsTabContent()
    updateChrome()
  } else {
    updateChrome()
  }
}

async function refreshVramObserved(): Promise<void> {
  if (!config?.paths.dataDir) {
    vramObserved = undefined
    return
  }
  try {
    const obs = await invoke<VramObserved | null>('load_vram_observed', { dataDir: config.paths.dataDir })
    vramObserved = obs ?? undefined
    if (tab === 'Play') updateQuickGraphics()
  } catch {
    vramObserved = undefined
  }
}

async function refreshSettings(report = false): Promise<void> {
  if (savingCount > 0 || Object.keys(pendingSettingWrites).length > 0 || !config.paths.dataDir) return
  const request = ++settingsRequest
  try {
    const snapshot = await invoke<Values>('load_settings', { dataDir: config.paths.dataDir })
    if (request !== settingsRequest) return
    const changed = JSON.stringify(snapshot) !== JSON.stringify(values)
    values = snapshot
    settingsLoaded = true
    if (changed) {
      if (tab === 'Play') updateQuickGraphics()
      else if (tab === 'Settings') refreshSettingsViewPreservingFocus()
    }
    if (report) setNotice(t('Reloaded settings.ini from disk.'))
  } catch (error) {
    if (report && request === settingsRequest) setNotice(error, true)
  }
}

async function changePath(key: keyof Paths | 'mfgUnlocker', value: string): Promise<void> {
  const previous = key === 'mfgUnlocker' ? config.launch.mfgUnlocker : config.paths[key]
  if (value === previous) return
  const input = el<HTMLInputElement>('path-' + key)
  try {
    await invoke<void>('check_path', { key, path: value })
    if (key === 'dataDir') await flushSettingWrites()
    if (key === 'mfgUnlocker') config.launch.mfgUnlocker = value
    else config.paths[key] = value
    if (input) input.value = input.title = value
    setNotice()
    await saveConfig(key === 'mfgUnlocker' ? t('Custom MFG DLL') : pathFields.find(f => f.key === key)?.label)

    if (key === 'dataDir') {
      settingsRequest++
      values = {}
      await refreshSettings()
      void refreshVramObserved()
      if (previous) {
        setNotice(t('Data folder changed. Existing saves in "{0}" were not moved — use PC Setup → Import Saves if you want to copy them here.', previous))
      }
    }
    if (key === 'bindings' || key === 'gameDir') {
      bindingsState = undefined
      await refreshBindings()
    }
    if (key === 'larpExe') {
      packages = []
      runtimesChecked = false
      runtimeRequest++
      void refreshRuntimes(tab === 'Runtimes')
    }
    if (tab === 'Settings') drawSettingsTabContent()
    await refreshReady()
  } catch (error) {
    if (input && (key === 'mfgUnlocker' ? config.launch.mfgUnlocker : config.paths[key]) === previous) {
      input.value = previous
    }
    setNotice(error, true)
  }
}

async function pickPath(key: keyof Paths | 'mfgUnlocker'): Promise<void> {
  const field = pathFields.find(f => f.key === key)
  const ext = key === 'mfgUnlocker' ? 'dll' : field?.ext
  const current = key === 'mfgUnlocker' ? config.launch.mfgUnlocker : config.paths[key]
  const chosen = await open({
    title: t('Select {0}', t(field?.label ?? 'MFG-Unlocker DLL')),
    directory: !ext,
    multiple: false,
    defaultPath: current || undefined,
    filters: ext ? [{ name: t('{0} files', ext.toUpperCase()), extensions: [ext] }] : undefined,
  })
  if (typeof chosen === 'string') await changePath(key, chosen)
}

async function launchProcess(kind: ProcessKind, skipShaderAutoGate = false): Promise<void> {
  if (isBusyProcess() || runtimeBusy) return
  if (kind === 'play' && !ready) return
  starting = true
  logLines = []
  extractedErrors = null
  updateConsoleFilterCounts()
  if (tab === 'Console') appendConsoleLines([], true)
  resetLiveMetrics(kind)
  updateChrome()
  setNotice()

  try {
    await flushSettingWrites()
    await Promise.all([configQueue, settingsQueue])

    if (kind === 'play' && config.paths.larpExe) {
      if (!runtimesChecked) {
        await refreshRuntimes(false)
      }
      if (packages.some(pkg => pkg.id !== 'dlss-nr' && pkg.id !== 'dlss-nr-compat' && pkg.id !== 'dlss-latewarp' && pkg.status === 'Missing')) {
        runtimeBusy = true
        updateChrome()
        setNotice(t('Installing required runtimes before launch…'))
        try {
          packages = await invoke<Package[]>('install_runtimes', { larpExe: config.paths.larpExe, id: null }).catch(() => packages)
          runtimesChecked = true
        } finally {
          runtimeBusy = false
        }
      }
      if (!config.autoSetupDone) {
        await autoApplyInitialSetup()
      } else if (!config.migratedV050Fps60 || !config.migratedV051Fps60) {
        if (config.paths.dataDir && Object.keys(values).length === 0) {
          await refreshSettings().catch(() => undefined)
        }
        const cap = Number(values.frame_rate)
        if (!values.frame_rate || values.frame_rate === 'default' || (Number.isFinite(cap) && cap > 0 && cap <= 30)) {
          pendingSettingWrites.frame_rate = '60'
          values.frame_rate = '60'
          await flushSettingWrites().catch(() => undefined)
        }
        config.migratedV050Fps60 = true
        config.migratedV051Fps60 = true
        await saveConfig().catch(() => undefined)
      }
    }

    let effectiveKind = kind
    if (kind === 'play' && !skipShaderAutoGate) {
      const stamp = await invoke<string>('runtime_stamp', { larpExe: config.paths.larpExe }).catch(() => '')
      if (stamp && config.preparedRuntimeStamp !== stamp) {
        pendingPlayAfterShaders = stamp
        effectiveKind = 'shaders'
        resetLiveMetrics('shaders')
        setNotice(t('First launch on this build or after PC restart/power-on: preparing shaders & pipeline cache first, then launching automatically…'))
      }
    }

    await invoke<void>('start_process', { config, kind: effectiveKind, changes: {} })
  } catch (error) {
    if (kind === 'play') pendingPlayAfterShaders = null
    telemetry.startedAt = null
    const msg = String(error)
    if (/agility|d3d12core/i.test(msg)) {
      setNotice(error, true, [
        { label: t('Open Runtimes'), action: 'open-runtimes', primary: true },
        { label: t('Open PC Setup'), action: 'notice-open-setup' },
      ])
    } else {
      setNotice(error, true)
    }
  } finally {
    starting = false
    updateChrome()
  }
}

async function stopProcess(): Promise<void> {
  if (stopping || !process?.active) return
  stopping = true
  updateChrome()
  try {
    await invoke<void>('stop_process')
  } catch (error) {
    stopping = false
    setNotice(error, true)
    updateChrome()
  }
}

async function refreshRuntimes(rerender = true): Promise<void> {
  const request = ++runtimeRequest
  runtimeLoading = true
  if (rerender && tab === 'Runtimes') renderPane()
  try {
    const next = await invoke<Package[]>('runtime_status', { larpExe: config.paths.larpExe })
    if (request === runtimeRequest) {
      packages = next
      runtimesChecked = true
    }
  } catch (error) {
    if (request === runtimeRequest && rerender) setNotice(error, true)
  } finally {
    if (request === runtimeRequest) {
      runtimeLoading = false
      if (tab === 'Runtimes') renderPane()
      else if (tab === 'Play') {
        updateQuickGraphics()
        updateFactsBar()
      } else if (tab === 'Settings' && settingsTab === 'upscaling') {
        drawSettingsTabContent()
        updateChrome()
      } else {
        updateChrome()
      }
    }
  }
}

async function installRuntimeIds(ids: string[]): Promise<void> {
  if (runtimeBusy || isBusyProcess() || !config.paths.larpExe || !ids.length) return
  runtimeBusy = true
  runtimeRequest++
  runtimeLoading = false
  setNotice()
  updateChrome()

  try {
    const larpExe = config.paths.larpExe
    for (const id of ids) {
      runtimeProgress = { id, message: t('Installing {0}…', id), bytes: 0, total: null }
      updateChrome()
      drawRuntimeProgress()
      packages = await invoke<Package[]>('install_runtimes', { larpExe, id })
    }
    runtimesChecked = true
    setNotice(t('Installed and verified DLSS Frame Gen + MFG-Unlocker runtimes.'))
  } catch (error) {
    setNotice(error, true)
    await refreshRuntimes(false)
  } finally {
    runtimeBusy = false
    runtimeProgress = undefined
    if (tab === 'Runtimes') renderPane()
    else if (tab === 'Play') {
      updateQuickGraphics()
      updateFactsBar()
    } else if (tab === 'Settings') {
      drawSettingsTabContent()
      updateChrome()
    } else {
      updateChrome()
    }
  }
}

async function runRuntimeAction(act: string, id?: string): Promise<void> {
  if (runtimeBusy || isBusyProcess() || !config.paths.larpExe) return
  let files: string[] = []
  if (act === 'import') {
    const selection = await open({
      title: t('Import runtime files'),
      multiple: true,
      filters: [{ name: t('Runtime files'), extensions: ['dll', 'zip', 'nupkg', 'txt'] }],
    })
    files = Array.isArray(selection) ? selection : selection ? [selection] : []
    if (!files.length || runtimeBusy || isBusyProcess()) return
  }

  runtimeBusy = true
  runtimeRequest++
  runtimeLoading = false
  runtimeProgress = {
    id: id ?? (act === 'all' ? '' : act),
    message: 'Preparing…',
    bytes: 0,
    total: null,
  }
  updateChrome()
  drawRuntimeProgress()
  setNotice()

  try {
    const larpExe = config.paths.larpExe
    packages =
      act === 'import'
        ? await invoke<Package[]>('import_runtime', { larpExe, id, files })
        : await invoke<Package[]>('install_runtimes', { larpExe, id: act === 'all' ? null : act })
    runtimesChecked = true
    setNotice(act === 'import' ? t('Verified and imported runtime files.') : t('Runtime installation complete.'))
  } catch (error) {
    setNotice(error, true)
    await refreshRuntimes(false)
  } finally {
    runtimeBusy = false
    runtimeProgress = undefined
    if (tab === 'Runtimes') renderPane()
    else if (tab === 'Play') {
      updateQuickGraphics()
      updateFactsBar()
    } else if (tab === 'Settings') {
      drawSettingsTabContent()
      updateChrome()
    } else {
      updateChrome()
    }
  }
}

async function openRuntimeFolderDialog(pkgId: string): Promise<void> {
  const root = larpRootDir()
  if (!root) return
  const pkg = packages.find(p => p.id === pkgId)
  const targetDir = pkg && pkg.status !== 'Missing' && pkg.folder ? `${root}\\${pkg.folder}` : root
  try {
    await open({
      title: pkg ? `${t(pkg.title)} — ${targetDir}` : t('Runtime Directory — {0}', root),
      directory: true,
      multiple: false,
      defaultPath: targetDir,
    })
  } catch {
    await open({
      title: t('Runtime Directory — {0}', root),
      directory: true,
      multiple: false,
      defaultPath: root,
    })
  }
}

/* ============================================================================
 * Settings Mutation & Presets
 * ============================================================================ */

function setLaunchOptionValue(key: keyof LaunchOptions, value: string | boolean | number | null): void {
  Object.assign(config.launch, { [key]: value })
  const field = launchFields.find(f => f.key === key)
  const label = key === 'resolution' ? t('Resolution') : t(field?.label ?? key)
  const valStr = typeof value === 'boolean' ? (value ? t('On') : t('Off')) : value == null ? t('Default') : t(formatChoiceLabel(String(value)))
  void saveConfig(`${label}: ${valStr}`).catch(() => undefined)
  if (key === 'discordRpc') {
    void invoke<DiscordStatus>('sync_discord_presence', {
      enabled: !!config.launch.discordRpc,
      appId: config.launch.discordAppId ?? '',
      playing: !!process?.active && process.kind === 'play',
    })
      .then(s => {
        discordRpcStatus = s
        if (tab === 'Settings' && settingsTab === 'game') drawSettingsTabContent()
      })
      .catch(() => undefined)
  }
  if (key === 'resizableBar') {
    updateFactsBar()
  }
  refreshSettingsViewPreservingFocus()
}

async function checkRuntimeUpdates(): Promise<void> {
  if (runtimeUpdateChecking || runtimeBusy) return
  runtimeUpdateChecking = true
  if (tab === 'Runtimes') renderPane()
  try {
    runtimeUpdates = await invoke<RuntimeUpdateStatus[]>('check_runtime_updates', {
      larpExe: config.paths.larpExe || '',
    })
    const updates = runtimeUpdates.filter(u => u.hasUpdate).length
    setNotice(
      updates > 0
        ? t('Checked {0} runtimes: {1} upstream update(s) available.', runtimeUpdates.length, updates)
        : t('All checked runtimes match latest upstream releases.'),
    )
  } catch (error) {
    setNotice(error, true)
  } finally {
    runtimeUpdateChecking = false
    if (tab === 'Runtimes') renderPane()
  }
}

async function installLatestRuntime(id: string, version: string, downloadUrl: string): Promise<void> {
  if (runtimeBusy || !config.paths.larpExe) return
  runtimeBusy = true
  runtimeProgress = { id, message: t('Updating to v{0}…', version), bytes: 0, total: null }
  updateChrome()
  drawRuntimeProgress()
  let shouldRefreshUpdates = false
  try {
    packages = await invoke<Package[]>('update_runtime_latest', {
      larpExe: config.paths.larpExe,
      id,
      version,
      downloadUrl,
    })
    runtimesChecked = true
    shouldRefreshUpdates = true
    setNotice(t('Updated runtime package to v{0}.', version))
  } catch (error) {
    setNotice(error, true)
  } finally {
    runtimeBusy = false
    runtimeProgress = undefined
    if (tab === 'Runtimes') renderPane()
    updateChrome()
  }
  if (shouldRefreshUpdates) {
    void checkRuntimeUpdates()
  }
}

function handleLaunchInput(target: HTMLInputElement | HTMLSelectElement, key: keyof LaunchOptions): void {
  if (!target.reportValidity()) return
  const field = launchFields.find(f => f.key === key)
  let value: string | boolean | number | null = target.value
  if (target instanceof HTMLInputElement) {
    if (target.type === 'checkbox') value = target.checked
    else if (target.type === 'number') value = target.value === '' ? null : target.valueAsNumber
  } else if (key === 'subrenderWorkers') {
    value = Number(target.value)
  }
  if (
    typeof value === 'number' &&
    (!Number.isFinite(value) || (field?.control === 'integer' && !Number.isSafeInteger(value)))
  ) {
    setNotice(t('Enter a valid number for {0}.', field?.label ?? key), true)
    return
  }
  setLaunchOptionValue(key, value)
}

function applyHeapPreset(mode: 'auto' | '1024' | '2048'): void {
  if (mode === '1024') {
    config.launch.streamBudget = 1024
    config.launch.keptMipsMb = 128
    config.launch.virtualMemory = 'high'
    pendingSettingWrites.texture_detail = '1 level down'
    values.texture_detail = '1 level down'
    void flushSettingWrites(t('Texture detail: -1 Level'))
    void saveConfig(t('Heap: 1024 MB Compact + High Virtual Memory')).catch(() => undefined)
  } else if (mode === '2048') {
    config.launch.streamBudget = 2048
    config.launch.keptMipsMb = 256
    config.launch.virtualMemory = 'balanced'
    pendingSettingWrites.texture_detail = 'default'
    values.texture_detail = 'default'
    void flushSettingWrites(t('Texture detail: Full'))
    void saveConfig(t('Heap: 2048 MB Balanced + Balanced Virtual Memory')).catch(() => undefined)
  } else {
    config.launch.streamBudget = null
    config.launch.keptMipsMb = null
    config.launch.virtualMemory = 'auto'
    void saveConfig(t('Heap: Auto')).catch(() => undefined)
  }
  refreshSettingsViewPreservingFocus()
}

function applyBestPreset(): void {
  const nvidia = isNvidiaGpu()
  const rebarSupported = setupChecks?.some(c => c.id === 'rebar' && c.status === 'ok') ?? false
  config.launch.submitAhead = true
  if (rebarSupported) {
    config.launch.resizableBar = 'on'
  }
  pendingSettingWrites.frame_rate = '60'
  values.frame_rate = '60'
  if (nvidia) {
    config.launch.useMfgUnlocker = true
    void saveConfig(t('MFG-Unlocker: On')).catch(() => undefined)
    pendingSettingWrites.upscaler = 'dlss'
    pendingSettingWrites.upscaler_mode = 'quality'
    pendingSettingWrites.frame_generation = '2x'
    pendingSettingWrites.frame_generator = 'dlss'
    pendingSettingWrites.reflex = 'on'
    values.upscaler = 'dlss'
    values.upscaler_mode = 'quality'
    values.frame_generation = '2x'
    values.frame_generator = 'dlss'
    values.reflex = 'on'
    void flushSettingWrites(t('Smooth 60 FPS + DLSS Quality + FG 2× (3×–6× selectable)'))
  } else {
    void saveConfig(t('Performance preset updated')).catch(() => undefined)
    pendingSettingWrites.upscaler = 'fsr'
    pendingSettingWrites.upscaler_mode = 'quality'
    pendingSettingWrites.frame_generation = '2x'
    pendingSettingWrites.frame_generator = 'fsr'
    values.upscaler = 'fsr'
    values.upscaler_mode = 'quality'
    values.frame_generation = '2x'
    values.frame_generator = 'fsr'
    void flushSettingWrites(t('Smooth 60 FPS + FSR Quality + FG 2×'))
  }
  updateFactsBar()
  refreshSettingsViewPreservingFocus()
}

async function resetActiveSettingsTab(): Promise<void> {
  if (settingsTab === 'keybinds') {
    capturingBind = null
    savingCount++
    updateSyncPill()
    try {
      const payload = await invoke<BindingsPayload>('reset_bindings', {
        bindingsPath: config.paths.bindings,
        gameDir: config.paths.gameDir,
      })
      bindingsState = payload.bindings
      bindingsPath = payload.path
      bindingsExists = payload.exists
      bindingsError = undefined
      if (!config.paths.bindings && payload.path) {
        config.paths.bindings = payload.path
        await invoke<void>('save_config', { config })
      }
      drawSettingsTabContent()
      flashSaved(t('Keybinds reset'))
    } catch (error) {
      setNotice(error, true)
    } finally {
      savingCount = Math.max(0, savingCount - 1)
      updateSyncPill()
    }
    return
  }

  const resetKeys = (keys: string[]) => {
    let launchChanged = false
    for (const key of keys) {
      if (key === 'resolution') {
        config.launch.resolution = boot.defaultLaunch.resolution
        launchChanged = true
        continue
      }
      const def = definitions.get(key)
      if (def && !def.launchOnly) {
        delete values[key]
        pendingSettingWrites[key] = 'default'
      } else if (key in boot.defaultLaunch) {
        Object.assign(config.launch, { [key]: boot.defaultLaunch[key as keyof LaunchOptions] })
        launchChanged = true
      }
    }
    return launchChanged
  }

  let launchChanged = false
  let tabLabel = ''
  if (settingsTab === 'graphics') {
    tabLabel = 'Graphics'
    launchChanged = resetKeys([...graphicsTabFields, ...postfxFields, ...worldFields])
  } else if (settingsTab === 'upscaling') {
    tabLabel = 'Upscaling & Frame Gen'
    launchChanged = resetKeys(upscalingTabFields)
  } else if (settingsTab === 'advanced') {
    tabLabel = 'Advanced'
    const allAdv = [
      ...advancedEngineFields,
      ...advancedOverrideFields,
      ...[...definitions.values()].filter(d => d.advanced).map(d => d.key),
    ]
    launchChanged = resetKeys(allAdv)
  }

  drawSettingsTabContent()
  if (launchChanged) await saveConfig(t('{0} reset', t(tabLabel)))
  await flushSettingWrites(t('{0} reset', t(tabLabel)))
}

/* ============================================================================
 * PC Setup
 * ============================================================================ */

let setupChecks: SetupCheck[] = []
let setupLoading = false
let setupBusy: string | null = null
let setupResults: Record<string, string> = {}
let saveSources: SaveSource[] | null = null
let savesExtra: string | null = null

/** Mirrors `pcsetup::recommended_preset` (Rust): console and texture detail by VRAM. */
function recommendedPreset(): { console: string; texture: string } | null {
  const gb = (hardware?.vramBytes ?? 0) / 2 ** 30
  if (gb <= 0) return null
  if (gb < 7) return { console: 'series-s', texture: '2 levels down' }
  if (gb < 11) return { console: 'series-s', texture: 'default' }
  return null
}

async function refreshSetup(): Promise<void> {
  if (setupLoading) return
  setupLoading = true
  if (tab === 'Setup') renderPane()
  try {
    const [checks, saves] = await Promise.all([
      invoke<SetupCheck[]>('pc_checks', {
        config,
        console: config.launch.console,
        texture: settingValue('texture_detail'),
      }),
      config.paths.dataDir
        ? invoke<SaveSource[]>('find_saves', { dataDir: config.paths.dataDir, extra: savesExtra })
        : Promise.resolve([] as SaveSource[]),
    ])
    setupChecks = checks
    saveSources = saves
  } catch (error) {
    setNotice(error, true)
  } finally {
    setupLoading = false
    if (tab === 'Setup') renderPane()
    updateSetupBadge()
  }
}

function updateSetupBadge(): void {
  const badge = el('nav-badge-setup')
  if (!badge) return
  const problems = setupChecks.filter(c => c.status === 'bad' || c.status === 'warn').length
  badge.hidden = problems === 0
  badge.textContent = String(problems)
}

async function applySetupFix(id: string): Promise<boolean> {
  setupBusy = id
  if (tab === 'Setup') renderPane()
  try {
    if (id === 'preset') {
      const preset = recommendedPreset()
      if (preset) {
        if (config.launch.console !== preset.console) {
          config.launch.console = preset.console
          await saveConfig(t('Console: Series S'))
        }
        if (preset.texture !== 'default' && settingValue('texture_detail') !== preset.texture) {
          saveTitleSetting('texture_detail', preset.texture, t('Texture Detail'))
          await flushSettingWrites(t('Recommended settings'))
        }
      }
      setupResults[id] = t('Recommended settings applied.')
    } else if (id === 'gpu') {
      await invoke<void>('open_link', { name: 'github-releases' })
    } else if (id === 'driver') {
      await invoke<void>('open_link', { name: 'nvidia-driver' })
    } else if (id === 'vcredist') {
      await invoke<void>('open_link', { name: 'vcredist-x64' })
    } else if (id === 'agility') {
      packages = await invoke<Package[]>('install_runtimes', { larpExe: config.paths.larpExe, id: 'agility' })
      runtimesChecked = true
      setupResults[id] = t('Direct3D 12 Agility SDK 1.620.2 installed.')
    } else {
      setupResults[id] = await invoke<string>('pc_fix', { config, id })
    }
    return true
  } catch (error) {
    setupResults[id] = String(error)
    return false
  } finally {
    setupBusy = null
  }
}

// Opening links, removing files, preset changes, and runtime downloads require an explicit click on their own row.
function isBulkSetupFix(check: SetupCheck): boolean {
  return Boolean(check.fix) && !['preset', 'gpu', 'driver', 'shaders', 'vcredist', 'agility'].includes(check.id)
}

async function autoApplyInitialSetup(): Promise<void> {
  if (!config.paths.larpExe) return
  if (!setupChecks.length) {
    await refreshSetup()
  }
  if (setupChecks.some(c => c.id === 'rebar' && c.status === 'ok')) {
    config.launch.resizableBar = 'on'
  }
  const currentCap = Number(values.frame_rate)
  if (!values.frame_rate || values.frame_rate === 'default' || (Number.isFinite(currentCap) && currentCap > 0 && currentCap <= 30)) {
    pendingSettingWrites.frame_rate = '60'
    values.frame_rate = '60'
    await flushSettingWrites().catch(() => undefined)
  }
  config.migratedV050Fps60 = true
  // Never silently override the user's chosen console profile / texture preset during auto-setup.
  const fixable = setupChecks.filter(c => c.status !== 'ok' && isBulkSetupFix(c) && c.id !== 'preset')
  for (const check of fixable) {
    await applySetupFix(check.id).catch(() => false)
  }
  config.autoSetupDone = true
  await saveConfig().catch(() => undefined)
}

async function applyAllSetupFixes(): Promise<void> {
  const fixable = setupChecks.filter(isBulkSetupFix)
  const errors: string[] = []
  for (const check of fixable) {
    if (!await applySetupFix(check.id)) errors.push(backendText(setupResults[check.id]))
  }
  await refreshSetup()
  if (errors.length) {
    setNotice(errors.join('\n'), true)
    return
  }
  const reboot = fixable.some(c => c.reboot)
  setNotice(reboot ? t('Recommended fixes applied. Restart Windows so the pagefile / GPU scheduling changes take effect.') : t('Recommended fixes applied.'))
}

function renderSetupRow(check: SetupCheck): string {
  const dot = check.status === 'ok' ? 'ok' : check.status === 'info' ? 'hollow' : 'warn'
  const label = check.status === 'ok' ? t('OK') : check.status === 'bad' ? t('Fix needed') : check.status === 'warn' ? t('Recommended') : t('Info')
  const busy = setupBusy === check.id
  const result = setupResults[check.id]
  const flags = [check.admin ? t('asks for admin') : '', check.reboot ? t('needs a restart') : ''].filter(Boolean).join(' · ')
  return `
    <article class="runtime-row setup-row" data-status="${esc(check.status)}">
      <div class="runtime-info">
        <div class="runtime-title-line">
          <span class="dot ${dot}"></span>
          <h2 class="runtime-title">${tx(check.title)}</h2>
          <span class="runtime-tag setup-tag-${esc(check.status)}">${esc(label)}</span>
        </div>
        <p class="runtime-detail">${esc(backendText(check.detail))}</p>
        ${result ? `<p class="runtime-files-note">${esc(backendText(result))}</p>` : ''}
      </div>
      <div class="runtime-actions">
        ${
          check.fix
            ? `<button type="button" class="btn sm ${check.status === 'bad' ? 'primary' : ''}" data-action="setup-fix" data-fix="${esc(check.id)}"${busy || setupBusy ? ' disabled' : ''} title="${esc(flags)}">
                ${busy ? icons.refresh : icons.check}<span>${esc(busy ? t('Applying…') : t(check.fix))}</span>
              </button>`
            : ''
        }
        ${flags && check.fix ? `<span class="setup-flags">${esc(flags)}</span>` : ''}
      </div>
    </article>`
}

function renderSaves(): string {
  if (!config.paths.dataDir) return ''
  const list = saveSources ?? []
  const rows = list.length
    ? list
        .map(src => {
          const when = src.newest ? new Date(src.newest * 1000).toLocaleString(getLanguage()) : t('unknown date')
          return `
            <article class="runtime-row">
              <div class="runtime-info">
                <div class="runtime-title-line">
                  <span class="dot ok"></span>
                  <h2 class="runtime-title">${tx(src.label)}</h2>
                  <span class="runtime-tag">${tx('Saves: {0}', src.slots)}</span>
                </div>
                <p class="runtime-detail">${tx('{0} · newest {1}', src.dataDir, when)}</p>
                ${setupResults['saves:' + src.dataDir] ? `<p class="runtime-files-note">${esc(setupResults['saves:' + src.dataDir])}</p>` : ''}
              </div>
              <div class="runtime-actions">
                <button type="button" class="btn sm primary" data-action="saves-import" data-source="${esc(src.dataDir)}"${setupBusy ? ' disabled' : ''}>
                  ${icons.download}<span>${tx('Import saves')}</span>
                </button>
              </div>
            </article>`
        })
        .join('')
    : `<div class="empty-state">${saveSources === null ? t('Looking for LarpCity saves…') : t('No LarpCity saves found automatically. Pick the LarpCity folder (the one with larp.exe or its data folder).')}</div>`
  return `
    <section class="runtimes-header-bar">
      <div class="runtimes-summary">
        <div class="runtimes-summary-top">
          <span class="card-title">${tx('Coming from LarpCity?')}</span>
        </div>
        <p class="runtime-detail">${tx('Bring your story saves over. Your current HYPERPORT saves are backed up first, never deleted.')}</p>
      </div>
      <div class="runtimes-top-actions">
        <button type="button" class="btn sm" data-action="saves-browse">${icons.folder}<span>${tx('Pick folder')}</span></button>
      </div>
    </section>
    <section class="card" aria-label="${tx('LarpCity saves')}">${rows}</section>`
}

function renderSetup(): string {
  const problems = setupChecks.filter(c => c.status === 'bad' || c.status === 'warn')
  const fixable = setupChecks.filter(isBulkSetupFix)
  const needsAdmin = fixable.some(c => c.admin)
  const list = setupChecks.length
    ? setupChecks.map(renderSetupRow).join('')
    : `<div class="empty-state">${setupLoading ? t('Checking your PC…') : t('Press Recheck to check your PC.')}</div>`
  return `
    <div class="runtimes-stack">
      <section class="runtimes-header-bar">
        <div class="runtimes-summary">
          <div class="runtimes-summary-top">
            <span class="card-title">${tx('PC Setup')}</span>
            <span class="readiness-pill">
              <span class="dot ${problems.length ? 'warn' : setupChecks.length ? 'ok' : 'hollow'}"></span>
              <span>${setupLoading ? t('Checking…') : problems.length ? t('{0} to look at', problems.length) : setupChecks.length ? t('Checks complete') : t('Not checked')}</span>
            </span>
          </div>
          <p class="runtime-detail">${needsAdmin ? tx('Some fixes ask for administrator approval once. ') : ''}${tx('Nothing changes until you press a button.')}</p>
        </div>
        <div class="runtimes-top-actions">
          <button type="button" class="btn sm" data-action="setup-recheck"${setupLoading ? ' disabled' : ''}>${icons.refresh}<span>${tx('Recheck')}</span></button>
          <button type="button" class="btn primary" data-action="setup-apply-all"${!fixable.length || setupBusy || setupLoading ? ' disabled' : ''}>
            ${icons.check}<span>${fixable.length ? t('Apply all recommended ({0})', fixable.length) : t('No automatic fixes')}</span>
          </button>
        </div>
      </section>
      <section class="card" aria-label="${tx('PC checks')}">${list}</section>
      ${renderSaves()}
    </div>`
}

function selectTab(next: Tab, focus = false): void {
  if (tab !== next) {
    tab = next
    if (notice && !notice.error) setNotice()
    renderPane()
    const canvas = el('canvas')
    if (canvas) canvas.scrollTop = 0
    if (tab === 'Settings' || tab === 'Play') void refreshSettings()
    if (tab === 'Runtimes' && !runtimeBusy) void refreshRuntimes()
    if (tab === 'Setup') void refreshSetup()
  }
  if (focus) el('tab-' + next)?.focus()
}

/* ============================================================================
 * Named Actions
 * ============================================================================ */

async function runAction(name: string, triggerBtn?: HTMLButtonElement): Promise<void> {
  switch (name) {
    case 'dismiss-notice':
      setNotice()
      break
    case 'dismiss-shader-summary':
      lastShaderPrepResult = null
      if (tab === 'Play') renderPane()
      break
    case 'prepare-shaders':
      await launchProcess('shaders', true)
      break
    case 'apply-nv-profile':
      await launchProcess('profile', true)
      break
    case 'open-runtimes':
      selectTab('Runtimes')
      break
    case 'open-game-settings':
      settingsTab = 'game'
      selectTab('Settings')
      break
    case 'play-safe':
      await launchProcess('play', true)
      break
    case 'copy-4551-exclusion': {
      const exePath = config?.paths?.larpExe || ''
      const folder = exePath.replace(/[\\/][^\\/]+$/, '') || 'C:\\Hyperport'
      const cmd = `Add-MpPreference -ExclusionPath "${folder.replace(/"/g, '""')}"`
      try {
        await navigator.clipboard.writeText(cmd)
        launcherAudio.play('copy')
        setNotice(t('Copied PowerShell exclusion command. Run it in Administrator PowerShell to unblock Hyperport.exe.'))
      } catch {
        setNotice(cmd)
      }
      break
    }
    case 'notice-open-setup':
      selectTab('Setup')
      break
    case 'notice-open-graphics':
      settingsTab = 'graphics'
      selectTab('Settings')
      break
    case 'hero-play':
    case 'topbar-launch':
      if (process?.active) await stopProcess()
      else await launchProcess('play')
      break
    case 'stop-process':
      await stopProcess()
      break
    case 'rail-status':
      if (process?.active || process?.failed) selectTab('Console')
      else selectTab('Play')
      break
    case 'open-palette':
      setPaletteOpen(!paletteOpen)
      break
    case 'close-palette':
      setPaletteOpen(false)
      break
    case 'win-min':
      await getCurrentWindow().minimize()
      break
    case 'win-fullscreen':
      await getCurrentWindow().setFullscreen(!(await getCurrentWindow().isFullscreen()))
      await syncWindowMaxState()
      break
    case 'win-max':
      await getCurrentWindow().toggleMaximize()
      await syncWindowMaxState()
      break
    case 'win-close':
      await getCurrentWindow().close()
      break
    case 'palette-reset': {
      const activePreset = detectActivePreset(config.theme)
      const custom = hasCustomTokenOverrides(config.theme)
      config.theme = custom ? buildThemeForPreset(activePreset) : buildThemeForPreset('zetra-green')
      config.serverEnv = 'main'
      config.updateChannel = 'stable'
      syncLauncherAudio()
      applyThemeToDocument(config.theme)
      drawPaletteDrawer()
      updatePaletteTrigger()
      launcherAudio.play('save')
      await saveConfig()
      break
    }
    case 'palette-copy': {
      const css = formatCssTokensSnippet(config.theme)
      await navigator.clipboard.writeText(css)
      launcherAudio.play('copy')
      if (triggerBtn) {
        const prev = triggerBtn.innerHTML
        triggerBtn.innerHTML = `${icons.check}<span>${tx('Copied')}</span>`
        window.clearTimeout(copyFeedbackTimer)
        copyFeedbackTimer = window.setTimeout(() => {
          triggerBtn.innerHTML = prev
        }, 1600)
      }
      break
    }
    case 'clear-search': {
      search = ''
      const inp = el<HTMLInputElement>('setting-search')
      if (inp) {
        inp.value = ''
        inp.focus()
      }
      drawSettingsTabContent()
      break
    }
    case 'apply-best-preset':
      applyBestPreset()
      break
    case 'install-dlss-fg': {
      const stack = dlssFgStackState()
      const toInstall = stack.missingIds.length ? stack.missingIds : ['streamline', 'mfg']
      await installRuntimeIds(toInstall)
      if (isNvidiaGpu()) {
        applyBestPreset()
      }
      break
    }
    case 'reload-settings':
      await refreshSettings(true)
      break
    case 'reload-bindings':
      capturingBind = null
      await refreshBindings(true)
      break
    case 'reset-tab':
      await resetActiveSettingsTab()
      break
    case 'refresh-runtimes':
      await refreshRuntimes()
      break
    case 'check-runtime-updates':
      await checkRuntimeUpdates()
      break
    case 'sync-discord-rpc':
      discordRpcStatus = await invoke<DiscordStatus>('sync_discord_presence', {
        enabled: !!config.launch.discordRpc,
        appId: config.launch.discordAppId ?? '',
        playing: !!process?.active && process.kind === 'play',
      })
      if (tab === 'Settings' && settingsTab === 'game') drawSettingsTabContent()
      setNotice(discordRpcStatus.detail)
      break
    case 'copy-runtime-dir': {
      const dir = larpRootDir()
      if (!dir) break
      await navigator.clipboard.writeText(dir)
      setNotice(t('Copied runtime directory path.'))
      break
    }
    case 'toggle-autoscroll': {
      autoScroll = !autoScroll
      if (triggerBtn) triggerBtn.setAttribute('aria-pressed', String(autoScroll))
      if (autoScroll) {
        const output = el('log-console')
        if (output) output.scrollTop = output.scrollHeight
        const jump = el('jump-latest')
        if (jump) jump.hidden = true
      }
      break
    }
    case 'jump-latest': {
      consoleWindowEnd = null
      autoScroll = true
      const toggleBtn = el('toggle-autoscroll')
      if (toggleBtn) toggleBtn.setAttribute('aria-pressed', 'true')
      appendConsoleLines(logLines, true)
      const jump = el('jump-latest')
      if (jump) jump.hidden = true
      break
    }
    case 'console-top': {
      const total = filteredLogs().length
      autoScroll = false
      const toggleBtn = el('toggle-autoscroll')
      if (toggleBtn) toggleBtn.setAttribute('aria-pressed', 'false')
      consoleWindowEnd = Math.min(total, CONSOLE_DOM_WINDOW)
      appendConsoleLines(logLines, true)
      const output = el('log-console')
      if (output) output.scrollTop = 0
      break
    }
    case 'console-prev': {
      const total = filteredLogs().length
      autoScroll = false
      const toggleBtn = el('toggle-autoscroll')
      if (toggleBtn) toggleBtn.setAttribute('aria-pressed', 'false')
      const curEnd = consoleWindowEnd === null ? total : consoleWindowEnd
      consoleWindowEnd = Math.max(Math.min(total, CONSOLE_DOM_WINDOW), curEnd - CONSOLE_DOM_WINDOW)
      appendConsoleLines(logLines, true)
      break
    }
    case 'console-next': {
      const total = filteredLogs().length
      const curEnd = consoleWindowEnd === null ? total : consoleWindowEnd
      const nextEnd = curEnd + CONSOLE_DOM_WINDOW
      if (nextEnd >= total) {
        consoleWindowEnd = null
        autoScroll = true
      } else {
        consoleWindowEnd = nextEnd
      }
      appendConsoleLines(logLines, true)
      break
    }
    case 'console-bottom': {
      consoleWindowEnd = null
      autoScroll = true
      const toggleBtn = el('toggle-autoscroll')
      if (toggleBtn) toggleBtn.setAttribute('aria-pressed', 'true')
      appendConsoleLines(logLines, true)
      break
    }
    case 'toggle-sfx': {
      config.sfxEnabled = config.sfxEnabled === false
      launcherAudio.configure({ sfxEnabled: config.sfxEnabled })
      if (config.sfxEnabled) launcherAudio.play('toggleOn')
      const sfxBtn = el('audio-sfx-btn')
      if (sfxBtn) sfxBtn.setAttribute('aria-pressed', String(config.sfxEnabled))
      void saveConfig(t(config.sfxEnabled ? 'UI SFX on' : 'UI SFX off')).catch(() => undefined)
      break
    }
    case 'toggle-music': {
      config.musicEnabled = !config.musicEnabled
      launcherAudio.configure({ musicEnabled: config.musicEnabled })
      launcherAudio.play(config.musicEnabled ? 'toggleOn' : 'toggleOff')
      const musicBtn = el('audio-music-btn')
      if (musicBtn) musicBtn.setAttribute('aria-pressed', String(config.musicEnabled))
      void saveConfig(t(config.musicEnabled ? 'Ambient music on' : 'Ambient music off')).catch(() => undefined)
      break
    }
    case 'copy-logs': {
      const visible = filteredLogs()
      if (!visible.length) break
      await navigator.clipboard.writeText(visible.map(formatPlainLog).join(''))
      launcherAudio.play('copy')
      if (triggerBtn) {
        const prev = triggerBtn.innerHTML
        triggerBtn.innerHTML = `${icons.check}<span>${tx('Copied')}</span>`
        window.setTimeout(() => {
          triggerBtn.innerHTML = prev
        }, 1400)
      }
      break
    }
    case 'clear-logs':
      logLines = []
      updateConsoleFilterCounts()
      appendConsoleLines([], true)
      setNotice()
      break
    case 'open-logs':
      await invoke<void>('open_logs')
      break
    case 'open-screenshots':
      await invoke<void>('open_screenshots')
      break
    case 'extract-errors': {
      try {
        extractedErrors = await invoke<ExtractedErrorsResult>('extract_error_logs', {
          extraLines: logLines.map(l => `[${l.source}] ${l.text}`),
        })
        if (tab === 'Console') renderPane()
      } catch (error) {
        setNotice(String(error), true)
      }
      break
    }
    case 'copy-extracted-errors': {
      if (extractedErrors?.lines.length) {
        await navigator.clipboard.writeText(extractedErrors.lines.join('\r\n'))
        launcherAudio.play('copy')
        setNotice(t('Copied {0} extracted error line(s).', extractedErrors.lines.length))
      }
      break
    }
    case 'dismiss-extracted-errors':
      extractedErrors = null
      if (tab === 'Console') renderPane()
      break
    case 'download-logs': {
      try {
        const savedPath = await invoke<string>('download_logs_bundle', {
          consoleText: logLines.map(formatPlainLog).join(''),
        })
        setNotice(t('Logs downloaded cleanly to: {0}', savedPath))
      } catch (error) {
        setNotice(String(error), true)
      }
      break
    }
    case 'mods-refresh':
      await refreshMods()
      break
    case 'mod-install': {
      const chosen = await open({
        title: t('Select a mod, plugin, script, preset, audio file, or .zip archive'),
        directory: false,
        multiple: false,
        filters: [
          {
            name: 'Mods, Plugins, Audio, Presets & Archives',
            extensions: ['zip', 'dll', 'asi', 'vise', 'lua', 'cs', 'py', 'js', 'ini', 'json', 'toml', 'mp3', 'ogg', 'wav', 'flac', 'm3u'],
          },
        ],
      })
      if (typeof chosen === 'string') {
        try {
          if (chosen.toLowerCase().endsWith('.zip')) {
            const summary = await invoke<string>('install_mod_archive', { sourceArchive: chosen })
            await refreshMods()
            setNotice(summary)
          } else {
            const dest = await invoke<string>('install_mod_file', { sourceFile: chosen })
            await refreshMods()
            setNotice(t('Mod installed cleanly to {0}', dest))
          }
          launcherAudio.play('ready')
        } catch (error) {
          launcherAudio.play('error')
          setNotice(String(error), true)
        }
      }
      break
    }
    case 'mod-order': {
      const modName = triggerBtn?.dataset.modName
      const delta = Number.parseInt(triggerBtn?.dataset.modDelta ?? '0', 10)
      if (modName && Number.isFinite(delta) && delta !== 0) {
        try {
          await invoke<string[]>('reorder_mod', { modName, delta })
          await refreshMods()
          launcherAudio.play('toggle')
        } catch (error) {
          setNotice(String(error), true)
        }
      }
      break
    }
    case 'mod-toggle': {
      const modPath = triggerBtn?.dataset.modPath
      const enable = triggerBtn?.dataset.modEnable === 'true'
      if (modPath) {
        try {
          await invoke<void>('toggle_mod', { larpExe: config.paths.larpExe, path: modPath, enable })
          await refreshMods()
        } catch (error) {
          setNotice(String(error), true)
        }
      }
      break
    }
    case 'mod-uninstall': {
      const modPath = triggerBtn?.dataset.modPath
      if (modPath) {
        try {
          await invoke<void>('uninstall_mod', { larpExe: config.paths.larpExe, path: modPath })
          await refreshMods()
          setNotice(t('Removed mod file cleanly.'))
        } catch (error) {
          setNotice(String(error), true)
        }
      }
      break
    }
    case 'open-mods-folder': {
      try {
        await invoke<void>('open_mods_folder')
      } catch (error) {
        setNotice(String(error), true)
      }
      break
    }
    case 'check-mod-updates': {
      await checkModRepoUpdates()
      break
    }
    case 'mod-repo-install': {
      const id = triggerBtn?.dataset.modId
      const ver = triggerBtn?.dataset.modVer
      const url = triggerBtn?.dataset.modUrl
      if (id && ver && url) {
        await installModRepo(id, ver, url)
      }
      break
    }
    case 'mod-repo-check-install': {
      const id = triggerBtn?.dataset.modId
      if (id) {
        const rows = await checkModRepoUpdates()
        const target = rows?.find(r => r.id === id)
        if (target?.downloadUrl && target.latestVersion) {
          await installModRepo(target.id, target.latestVersion, target.downloadUrl)
        } else if (target?.error) {
          setNotice(target.error, true)
        }
      }
      break
    }
    case 'export-diagnostics': {
      if (!config.paths.larpExe) {
        setNotice(t('Configure Hyperport.exe first to export diagnostics.'), true)
        break
      }
      try {
        const zipPath = await invoke<string>('export_diagnostics', { larpExe: config.paths.larpExe })
        setNotice(t('Sanitized diagnostic ZIP exported: {0}', zipPath))
      } catch (error) {
        setNotice(String(error), true)
      }
      break
    }
    case 'toggle-vram':
      vramDetailsOpen = !vramDetailsOpen
      if (tab === 'Play') updateQuickGraphics()
      break
    case 'trim-fit':
      handleFitAction('trim-fit')
      break
    case 'undo-fit':
      handleFitAction('undo-fit')
      break
    case 'dismiss-fit':
      handleFitAction('dismiss-fit')
      break
    case 'toggle-server-env': {
      config.serverEnv = 'main'
      config.updateChannel = 'stable'
      await saveConfig(t('Main Server'))
      updateServerTopbarPill()
      drawSettingsTabContent()
      void refreshServerOverview()
      void checkForUpdates(false)
      break
    }
    case 'sync-server':
      await refreshServerOverview()
      break
    case 'close-report-modal':
      reportModalOpen = false
      updateReportModal()
      break
    case 'copy-github-report': {
      try {
        let zipPath = ''
        if (config.paths.larpExe) {
          zipPath = await invoke<string>('export_diagnostics', { larpExe: config.paths.larpExe })
        }
        const extracted = await invoke<ExtractedErrorsResult>('extract_error_logs', {
          extraLines: logLines.map(l => `[${l.source}] ${l.text}`),
        })
        extractedErrors = extracted
        const hw = hardware
        const vramLabel = hw?.vramBytes ? `${Math.round(hw.vramBytes / (1024 * 1024))} MB` : 'unknown'
        const reportBody = [
          '## Hyperport Bug / Performance Report',
          reportDraftTitle ? `### ${reportDraftTitle}` : '',
          reportDraftDesc || '',
          `- Server Channel: ${config.serverEnv || 'main'}`,
          `- Launcher: v${boot?.appVersion || BUILTIN_WHATS_NEW.version} | Client: v${boot?.clientVersion || 'unknown'}`,
          `- OS / Threads: ${hw?.os || 'Windows'} (${hw?.logicalCores || '?'} logical threads)`,
          `- GPU: ${hw?.gpu || 'unknown'} (${vramLabel} VRAM${hw?.driver ? `, Driver ${hw.driver}` : ''})`,
          `- Profile / Display: ${settingValue('console') || 'auto'} | ${settingValue('display_mode') || 'borderless'} | ${settingValue('resolution') || config.launch.resolution || 'default'}`,
          `- Upscaler / FG: ${settingValue('upscaler') || 'auto'} (${settingValue('upscaler_mode') || 'auto'}) | NR: ${settingValue('neural_rendering') || 'off'} (${settingValue('neural_rendering_scale') || '100%'}) | FG ${settingValue('frame_generation') || 'off'} (${settingValue('frame_generator') || 'dlss'}) | ReBAR: ${config.launch.resizableBar}`,
          zipPath ? `- Diagnostic ZIP saved locally (attach this file to your issue): ${zipPath}` : '',
          '',
          '### Extracted Errors / Warnings',
          '```text',
          ...(extracted.lines.length ? extracted.lines.slice(-40) : ['(No ERROR/crash lines captured in current session)']),
          '```',
        ]
          .filter(Boolean)
          .join('\n')
        await navigator.clipboard.writeText(reportBody)
        await invoke<void>('open_link', { name: 'github-issues' })
        setNotice(
          zipPath
            ? t('Report summary copied & GitHub Issues opened. Attach ZIP: {0}', zipPath)
            : t('Report summary copied & GitHub Issues opened.'),
        )
      } catch (error) {
        setNotice(String(error), true)
      }
      break
    }
    case 'submit-server-report': {
      if (reportSubmitting) break
      reportSubmitting = true
      reportReceipt = null
      updateReportModal()
      try {
        const extracted = await invoke<ExtractedErrorsResult>('extract_error_logs', {
          extraLines: logLines.map(l => `[${l.source}] ${l.text}`),
        })
        extractedErrors = extracted
        const title = reportDraftTitle.trim() || `Hyperport ${config.serverEnv || 'main'} Diagnostic Report`
        const desc = reportDraftDesc.trim() || 'Submitted directly from Hyperport Launcher Console.'
        const crashSummary = extracted.lines.slice(-40).join('\n')
        const consoleText = logLines
          .slice(-600)
          .map(l => `[${l.timestamp}] [${l.source}] ${l.text}`)
          .join('\n')
        const snapAvg = computeSessionAvgFps()
        const snap1Low = computeOnePercentLow()
        reportReceipt = await invoke<ReportReceipt>('submit_bug_report', {
          config,
          title,
          description: desc,
          consoleText,
          crashSummary: crashSummary || null,
          automatic: false,
          fpsAvg: snapAvg,
          onePercentLow: snap1Low,
          shaderCount: shaderStats.total ?? shaderStats.translated ?? null,
          errorCount: extracted.errorCount,
        })
        setNotice(
          `${t('Report uploaded to {0} server · Ticket {1}', reportReceipt.channel.toUpperCase(), reportReceipt.ticketId)} — ${reportReceipt.message}`,
        )
      } catch (error) {
        setNotice(String(error), true)
      } finally {
        reportSubmitting = false
        updateReportModal()
      }
      break
    }
    case 'send-report': {
      reportModalOpen = true
      reportReceipt = null
      updateReportModal()
      break
    }
    case 'open-upi-modal': {
      upiModalOpen = true
      updateUpiModal()
      break
    }
    case 'close-upi-modal': {
      upiModalOpen = false
      updateUpiModal()
      break
    }
    case 'copy-upi-id': {
      await navigator.clipboard.writeText('mushi@junio')
      setNotice(t('UPI ID copied: {0}', 'mushi@junio'))
      break
    }
    case 'vodka-import': {
      if (!config.paths.larpExe) {
        setNotice(t('Configure Hyperport.exe first to import legacy runtime data.'), true)
        break
      }
      const chosen = await open({ title: t('Select your previous runtime folder'), directory: true, multiple: false })
      if (typeof chosen === 'string') {
        setupBusy = 'vodka'
        renderPane()
        try {
          const summary = await invoke<string>('import_vodka_data', {
            larpExe: config.paths.larpExe,
            sourceDir: chosen,
            overwrite: false,
          })
          setNotice(summary)
        } catch (error) {
          setNotice(String(error), true)
        } finally {
          setupBusy = null
          renderPane()
        }
      }
      break
    }
    case 'open-link':
      await invoke<void>('open_link', { name: triggerBtn?.dataset.link ?? '' })
      break
    case 'refresh-gh-stats':
      await refreshGithubStats(true)
      break
    case 'clear-shader-cache': {
      try {
        const msg = await invoke<string>('clear_shader_cache', { config })
        config.preparedRuntimeStamp = ''
        await saveConfig()
        setNotice(msg)
      } catch (error) {
        setNotice(error, true)
      }
      break
    }
    case 'clear-all-cache': {
      try {
        const msg = await invoke<string>('clear_all_cache', { config })
        config.preparedRuntimeStamp = ''
        await saveConfig()
        setNotice(msg)
      } catch (error) {
        setNotice(error, true)
      }
      break
    }
    case 'setup-recheck':
      setupResults = {}
      await refreshSetup()
      break
    case 'setup-pagefile':
      if (setupChecks.some(c => c.id === 'pagefile' && c.fix)) {
        const ok = await applySetupFix('pagefile')
        await refreshSetup()
        setNotice(setupResults.pagefile, !ok)
      }
      break
    case 'setup-fix': {
      const id = triggerBtn?.dataset.fix ?? ''
      if (id) {
        await applySetupFix(id)
        await refreshSetup()
      }
      break
    }
    case 'setup-apply-all':
      await applyAllSetupFixes()
      break
    case 'saves-browse': {
      const chosen = await open({ title: t('Select your legacy save folder'), directory: true, multiple: false })
      if (typeof chosen === 'string') {
        savesExtra = chosen
        await refreshSetup()
        if (!(saveSources ?? []).length) setNotice(t('No saves found in that folder (looked for data\\7952987A\\saves).'), true)
      }
      break
    }
    case 'saves-import': {
      const source = triggerBtn?.dataset.source ?? ''
      if (source && config.paths.dataDir) {
        setupBusy = 'saves'
        renderPane()
        try {
          setupResults['saves:' + source] = await invoke<string>('import_saves', { source, dataDir: config.paths.dataDir })
        } catch (error) {
          setupResults['saves:' + source] = String(error)
        } finally {
          setupBusy = null
          renderPane()
        }
      }
      break
    }
    case 'check-update':
      await checkForUpdates(true)
      break
    case 'whats-new':
      selectTab('WhatsNew')
      break
    case 'install-update':
      await installUpdate()
      break
    case 'dismiss-update':
      updateDismissed = true
      updatePanelOpen = false
      drawUpdateUi()
      break
  }
}

/* ============================================================================
 * Auto-Updater & Dual-Channel What's New Workstation (Stable + Test RC)
 * ============================================================================ */

const BUILTIN_WHATS_NEW = {
  version: '0.7.5',
  launcherNotes: [
    'Hyperport Reborn v0.7.5 (New Year Special 2027 — Consolidated v0.1.0 -> v0.7.5 Edition): Fixes the remaining tight replacement-switch spikes, 10 GB DXCache rescan stalls, FSR 3.1.6 HUDLess wiring, leftover raw shared_used() gates, and physical-RAM commit_pressure debouncing found in the live v0.7.4 RTX 5060 playtest — while preserving ALL 44 unique historical release entries from v0.1.0 through v0.7.5 inside the What\'s New timeline.',
    'Tight Replacement Switch Isolation & Complete shared_spill() Migration (poolheap.rs, trim.rs, nr.rs): Gated isolate_tiled_conflicts() inside try_layout() during tight replacing switches (>= 82% VRAM budget or >= 256 MiB shared spill) to stop isolated=144 (1,822 MB) extra-heap spikes pushing Streamline to 7,485 / 6,901 MB (5.1-5.4 FPS dip), and eliminated all 6 remaining raw shared_used() pressure gates.',
    '10 GB DXCache Zero-New-View Rescan Fix (drivercache.rs): Escalated slow empty passes on >= 8 GiB mapped caches straight to 10-15 min cooldowns (up from 2 min), tracked empty-view streaks, and stamped look passes >= 4 GiB so look 5 no longer triggers a 2,024 ms rescan 31 seconds later (restoring 1% Low FPS headroom).',
    'FSR 3.1.6 HUDLess Color Integration (fsrfg.rs, dlssfg.rs): Wired the clean pre-overlay pictures.kept buffer (already in STATE_COMPUTE_READ) into ffxConfigureDescFrameGeneration.hudless whenever planes_over > 0 (opt-out: LARP_FSR_FG_HUDLESS=0) and added hudless=true/false to the first-frame INFO log.',
    'Honest commit_pressure Trigger & Debounce + Warning Cleanup (commit_pressure.rs, settings.rs): Fixed misleading "Windows commit headroom low" logs when physical RAM dips with 44 GB commit free (logging exact reason + ram_free_mib / ram_total_mib), added 2-sample debounce entering Critical from physical RAM (< 512 MiB stays immediate), and removed duplicate unreachable match arms at settings.rs.',
  ],
  clientNotes: [
    'Universal DirectX 12 Engine & Memory Architecture (v0.1.0 -> v0.7.5): Complete baseline-relative shared_spill() coverage across every memory gate, tight-switch partial-overlap HDR isolation gating, 10-15 min large-DXCache zero-new-view backoff, NR VRAM auto-scaling (100% -> 75% -> 50%), demand-paged SEC_RESERVE commit, debounced physical-RAM commit pressure reporting, verified EnqueueMakeResident recovery, 4-8 MiB copy-slab slot reuse, and acute 16 MiB / 8 ms ramtrim.',
    'CPU, Pacing & Pipeline Engine: Hybrid Intel/AMD P/E core scheduling, allocation-free FenceCall batching, 128-slot render-phase rings, subrender skip-yield/wave-boost/targeted-wake, per-thread 256-entry L1 PSO cache, AVX2 vptest sparse scan, vehfree/vehlock free-list guards, off-thread COM retirement, redundant OMSetRenderTargets elision, negative compute PSO cache (4,096 entries), and Intel Arc Atomic64 / RDNA 4 FSR 4 / NVAPI CVV tuning.',
    'Upscalers, Frame Generation & Capture Stack: NVIDIA DLSS 310.9.16, Neural Rendering (RTX 20-50, unblocked + auto-scaled on 8 GB), Ray Reconstruction, Reflex 2.0 & Frame Warp, AMD FSR 3.1/4.0 (with clean HUDLess color when planes_over > 0), Intel XeSS (pipeline pre-warm + live xefg rebuild), Native TAAU, 2x-6x MFG-Unlocker v1.8.2, PresentQueue + Smooth Frame Pacing, G-SYNC/FreeSync/VRR, strict/balanced FG anti-ghosting across DLSS-G, FSR-FG & XeSS-FG, present-thread slDLSSGGetState guard, per-frame slDLSSGSetOptions dedup, DXR Tier 1.1 gating, and post-overlay F3 PNG screenshots.',
    'Experimental Platform Matrix, Hardening & Telemetry: Tier-1 hardened Windows x64 (/GUARD:CF, /DEBUG:NONE, +crt-static, 0 exposed REA findings — ahead of rival binaries with guard_cf disabled and debug records enabled), EXPERIMENTAL Linux Proton/Wine/VKD3D-Proton launcher script & Windows ARM64 Prism support, pre-DX12-Ultimate Enhanced Barriers check, DirectStorage IoRing/Overlapped + AVX2 fast_bcpack, 64-bit XMA SIMD audio, per-session launcher.log + crashes.log rotation, and ultra-lean Cloudflare Workers + D1 telemetry.',
  ],
  fixes: [
    'Fixed isolated=144 (1,822 MB) partial-overlap HDR heap over-allocation during tight replacement switches (dlss -> fsr / xess -> TAAU) in poolheap.rs.',
    'Fixed all 6 remaining raw shared_used() pressure gates across poolheap.rs (L656, L815, L1504, L1510), cardmem/trim.rs (L177), and dlss/nr.rs (L2005) by migrating them to cardmem::shared_spill().',
    'Fixed 485-2,024 ms zero-new-view rescans on 10 GB mapped DXCache files via 10-15 min large-cache backoff, empty-view streak tracking, and look-pass timestamping.',
    'Fixed FSR 3.1.6 passing hudless: Resource::NONE when planes_over > 0 by supplying the clean pre-overlay pictures.kept buffer (opt-out: LARP_FSR_FG_HUDLESS=0).',
    'Fixed misleading commit_pressure "Windows commit headroom low" logs and single-sample physical RAM Critical spikes with exact Trigger classification + 2-sample debounce (emergency < 512 MiB immediate).',
    'Removed duplicate unreachable RtSafeOpaque / FgArtifactGuards match arms at crates/larp-hle/src/settings.rs:576-577 (plus all consolidated v0.1.0 -> v0.7.4 fixes).',
  ],
  contributors: ['Zetra (mr-zetra) — Creator, Architecture, Integration, Build & Verification'],
}
interface ReleaseNoteEntry {
  area: string
  category: ReleaseCategory
  text: string
}

interface ReleaseTimelineItem {
  id: string
  version: string
  group: string
  latest?: boolean
  remoteTrack?: 'stable' | 'rc'
  assetUrl?: string | null
  assetSize?: number | null
  entries: ReleaseNoteEntry[]
}

const RELEASE_TIMELINE: ReleaseTimelineItem[] = [
  {
    id: 'v0.7.5',
    version: '0.7.5',
    group: '0.7',
    latest: true,
    entries: [
      { area: 'Tight Replacement Switch Isolation Fix (Fixes isolated=144 Dip)', category: 'fixed', text: 'Gated **`isolate_tiled_conflicts()`** inside **`poolheap::try_layout()`** when replacing live pools at **`>= 82%` VRAM budget or `>= 256 MiB` `shared_spill()`**, stopping **`isolated=144` (`1,822 MB`)** extra-heap spikes that pushed Streamline to `7,485 / 6,901 MB` (`5.1-5.4 FPS` dip on `dlss -> fsr` / `xess -> TAAU`).' },
      { area: 'Complete shared_spill() Migration (6 Remaining Callers)', category: 'fixed', text: 'Migrated the last 6 raw **`shared_used()`** pressure gates across **`poolheap.rs`** (`L656`, `L815`, `L1504`, `L1510`), **`cardmem/trim.rs`** (`L177`), and **`dlss/nr.rs`** (`L2005`) to baseline-relative **`cardmem::shared_spill()`**.' },
      { area: '10 GB DXCache Zero-New-View Rescan Fix (1% Low Relief)', category: 'fixed', text: 'Escalated slow empty passes on **`>= 8 GiB` mapped DXCache** straight to **`10-15 min` (`600-900 s`)** cooldowns, tracked empty-view streaks, and stamped `look` passes `>= 4 GiB` so `look 5` no longer triggers a **`2,024 ms`** rescan 31 s later.' },
      { area: 'FSR 3.1.6 HUDLess Color Integration', category: 'improved', text: 'Wired clean pre-overlay **`pictures.kept`** (already in `STATE_COMPUTE_READ`) into **`ffxConfigureDescFrameGeneration.hudless`** when **`planes_over > 0`** (opt-out: `LARP_FSR_FG_HUDLESS=0`) and logged `hudless=true/false` at first frame.' },
      { area: 'Honest commit_pressure Trigger & Debounce + Warning Cleanup', category: 'fixed', text: 'Classified exact **`physical RAM low`** vs **`commit headroom low`** triggers with `ram_free_mib`/`ram_total_mib`, required **2 consecutive low samples** before `Normal -> Critical` on physical RAM (`< 512 MiB` stays immediate), and removed duplicate unreachable arms at **`settings.rs:576-577`**.' },
    ],
  },
  {
    id: 'v0.7.4',
    version: '0.7.4',
    group: '0.7',
    entries: [
      { area: 'Baseline-Relative Shared Memory Spill (All 12 Callers)', category: 'fixed', text: 'Fixed Windows 11 WDDM 3.2 **`NonLocal` baseline (`1.1-1.3 GiB`)** poisoning every VRAM spill guard. Added **`cardmem::shared_spill()`** (`SHARED_USED - SHARED_BASELINE`) and migrated **`cardmem.rs`**, **`placeline.rs`**, **`trim.rs`**, **`mips.rs`**, **`poolheap.rs`**, **`host.rs`**, and **`dlssfg.rs`** off false-positive raw `shared_used()` thresholds.' },
      { area: 'Neural Rendering Unblocked + Auto-Scale', category: 'fixed', text: 'Removed the permanent **`shared_used >= 512 MiB`** block in **`dlss/nr.rs`**, added dedicated-VRAM headroom auto-scaling (**`100% -> 75% -> 50%`** on `<= 10 GiB` GPUs), and exposed exact pause/auto-scale reasons right inside F10 **`nr::status()`**.' },
      { area: 'Proactive Compact Switch Layout (Fixes 3.5-7.0 FPS Lock)', category: 'fixed', text: 'Moved **`skip_whole_isolation_on_tight_switch()`** ahead of **`try_layout()`** in **`poolheap::lay_out_with()`** when replacing live pools on tight GPUs, stopping **`1,822 MB` isolated + `757 MB` tiled** double-allocations before old pool retirement.' },
      { area: 'FSR 2x Driving Ghosting & Streamline Thread-Safety', category: 'fixed', text: 'Tightened **`fg_artifact_guards`** (`65 ms` balanced / `48 ms` strict hitch resets + **`65%`/`50%`** proportional MV spike clamping vs `4096 px`), added **`INFO`** first-frame FG input diagnostics, enforced present-thread affinity on **`slDLSSGGetState`**, deduplicated **`slDLSSGSetOptions`** per Reflex frame, and calmed **`14x`** DLSS-G re-arm churn (**`180`** presents / **`30 s`** cooldown).' },
      { area: 'Observable Experimental UI, Polaris Check & Leaner D1', category: 'improved', text: 'Wired live F10 status + **`INFO`** toggle logs for **`rt_safe_opaque`** and **`fg_artifact_guards`**, added Launcher pre-DX12-Ultimate **Enhanced Barriers** pre-flight warning (Polaris RX 570 `0x887A0004`), and upgraded **Cloudflare Worker `v0.7.4`** (`4-min` coalescing, `60-min` meta touch, `90 s` stats cache, quota cooldown, exact **`relay-removal`/`device-hung`/`enhanced-barriers`/`oom`** crash bucketing).' },
    ],
  },
  {
    id: 'v0.7.3',
    version: '0.7.3',
    group: '0.7',
    entries: [
      { area: 'DXCache Adaptive Retrim Backoff', category: 'fixed', text: 'Eliminated the **`493-1,212 ms` every-8-second** pressure-retrim storm caught in the `17:16` `v0.7.2` RTX 5060 playtest (`mapped_mb=10240`, `new_views=0`). **`drivercache.rs`** now uses exponential backoff (`8s -> 20s -> 45s -> 90s -> 120s`, immediately `>= 60s` after any slow empty scan) and resets on new views or RAM recovery.' },
      { area: '8 GB Neural Rendering Admission Guard', category: 'fixed', text: 'Added **`fits_live_feature_budget()`** in **`dlss/nr.rs`** reserving NGX **`feature_bytes(work)`** (`~420 MB` at `1080p`) alongside `base_bytes` and blocking activation when `shared_used >= 512 MiB` on `<= 10 GiB` GPUs — preventing instant **`2.9-5.8 FPS`** VRAM thrash while leaving `> 10 GiB` cards unaffected.' },
      { area: 'Compact Switch Layout & Verified Spill Recovery', category: 'fixed', text: 'Lowered **`poolheap::skip_whole_isolation_on_tight_switch`** from `92%` / `512 MiB` shared to **`82%` / `256 MiB` shared** to stop the **`7,221 / 6,906 MB` (`104%`)** `dlss -> fsr` double-buffer spike, and verified **`fence.GetCompletedValue() >= 1`** after `EnqueueMakeResident` in **`residency_priority.rs`**.' },
      { area: '3-Engine GPU Anti-Ghosting Parity (DLSS-G + FSR-FG + XeSS-FG)', category: 'improved', text: 'Exposed **`sanitize_letterbox_vectors_for_fg()`** from **`dlssfg.rs`** and invoked it directly inside **`xefg.rs::tag`** before `RES_MOTION_VECTOR` tagging so Intel **XeSS-FG** shares identical GPU `NaN`/`Inf`/spike/letterbox protection with **DLSS-G** and **FSR-FG**.' },
      { area: 'Overlay VRAM Readout Clarity & Architecture Badge', category: 'improved', text: 'Aligned F9/F10 **`VRAM`** bars to display against the true **DXGI budget** with explicit **`(target X.X)`** labeling (ending contradictory `6.6 of 6.1 GB` vs `6.6 GB` readouts), and surfaced **`Windows x64` / `ARM64 (Experimental)` / `Linux / Proton (Experimental)`** inside the Launcher Play hardware strip.' },
      { area: 'Full Consolidated History (v0.1.0 -> v0.7.3)', category: 'new', text: 'Expanded the Launcher **What\'s New** timeline all the way back to **`v0.1.0`** alongside every `v0.1.1 -> v0.7.2` release milestone (curated from official release notes, zero duplicates), scrubbed legacy server `.env.example` placeholders, and synced **Cloudflare Worker `v0.7.3`**.' },
    ],
  },
  {
    id: 'v0.7.2',
    version: '0.7.2',
    group: '0.7',
    entries: [
      { area: 'Universal Anti-Ghosting & FSR-FG Driving Stability', category: 'fixed', text: 'Upgraded the existing GPU compute sanitizer in **`dlssfg.rs`** (zero extra passes or barriers) with full-frame **`NaN` / `Inf` / extreme-velocity (`> 4096`)** motion-vector sanitization across **DLSS-G & FSR-FG**, sanitized DLSS-G `jitter`/`mvec_scale`, added **`fg_artifact_guards`** (`balanced` default / `off` / `strict` across **Launcher <-> Runtime <-> F10 Menu** + 12 locales) tightening FSR-FG/DLSS-G hitch resets (`80 ms` balanced, `55 ms` strict), driving `camera_cut` bounds, and automatic letterbox MV zeroing under `strict`.' },
      { area: 'Intel XeSS-FG Finite, Epoch & Hitch Parity', category: 'fixed', text: 'Sanitized **`jitter`**, **`vectors_scale`**, and **`frame_render_time`** (`1.0-150.0 ms`) in **`xefg.rs`**, tracked **`upscaler_epoch()`**, and forced **`reset_history`** across non-finite inputs, live upscaler swaps, and frame hitches matching DLSS-G/FSR-FG.' },
      { area: 'Grand Experimental Platform Matrix (x64 / ARM64 / Linux / x86)', category: 'new', text: 'Added honest **`docs/PLATFORM_SUPPORT.md`**, clean-room **`scripts/launch-linux-experimental.sh`** (Proton/Wine/VKD3D-Proton safe defaults: `LARP_HEAP_DIRECT=0`, `LARP_JOIN_EDGES=0`, `VKD3D_CONFIG=dxr11,force_raw_va_cbv`), and **`vendor::host_arch_label()`** diagnostics clearly labeling **Linux** & **Windows ARM64 (WoA/Prism)** as **`EXPERIMENTAL`** and explaining the 32-bit `x86` `4 GiB` VA limit.' },
      { area: 'Full Historical What\'s New Timeline Preserved', category: 'improved', text: 'Restored **every historical release entry (`v0.4.8` -> `v0.7.1`)** directly beneath **`v0.7.2`** inside the Launcher **What\'s New** workstation alongside the consolidated `v0.7.2` overview.' },
      { area: 'All-GPU <= 9 GiB VRAM Relief, 1.5 GiB RAM Hysteresis & 15x Leaner D1', category: 'improved', text: 'Includes every `v0.7.1` breakthrough: early `Tier::Warm` cold-mip trimming across **all `<= 9 GiB` GPUs**, `RAM_TIGHT_FROM = 1.5 GiB` hysteresis stopping `100x` `Tight <-> Critical` thrash, Anti-Lag 2 `GetModuleHandleExW` ownership guard, `fp8_wmma_allowed` spoof guard, opt-in **`rt_safe_opaque`** (`LARP_RT_FORCE_OPAQUE=1`), per-session `launcher.log` rotation, stale `vram-observed.json` cleanup, accurate `Avg FPS` Frame Time, diff-gated `saveConfig()`, and Cloudflare D1 migration `0003` + `120 s` upsert coalescing + `90 s` heartbeat cadence + per-instance crash dedup.' },
    ],
  },
  {
    id: 'v0.7.1',
    version: '0.7.1',
    group: '0.7',
    entries: [
      { area: 'All-GPU `<= 9 GiB` Early VRAM Trim & `1.5 GiB` RAM Hysteresis', category: 'fixed', text: 'Extended `Tier::Warm` (`>= 80%`) cold-mip trimming via `early_tight_vram_trim()` to **all `<= 9 GiB` GPUs** (RTX 5060, RTX 4060, RTX 3070/3060 Ti, GTX 1070/1080, RX 7600, Arc A750) while keeping `submit_queue_cap()` AMD-only; added `RAM_TIGHT_FROM = 1.5 GiB` hysteresis leaving `Critical` physical RAM (eliminating 100× `Tight <-> Critical` oscillation); and invoked `drivercache::on_low_ram()` proactively from `commit_pressure::note()`.' },
      { area: 'Cloudflare D1 `15×` Write-Amp Elimination', category: 'fixed', text: 'Fixed the `96,380 / 100,000` daily D1 row-write burn (and `580` HTTP `500` uncaught exceptions from earlier version `63130ec5`) by dropping 4 redundant secondary indexes on `main_sessions`, adding `120 s` conditional `ON CONFLICT ... DO UPDATE ... WHERE` write coalescing, raising visible launcher heartbeat cadence to `90 s`, extending pruning to `6 h`, switching Discord embed footers to dynamic `APP_VERSION`, and deduplicating `Top Crash Signatures (24h)` per `instance_id`.' },
      { area: 'Clean-Room Safety & Opt-In `rt_safe_opaque`', category: 'new', text: 'Added `GetModuleHandleExW(FROM_ADDRESS | UNCHANGED_REFCOUNT)` module-ownership verification inside AMD Anti-Lag 2 before invoking driver exports, added `vendor::fp8_wmma_allowed()` PCI-ID spoof guard, and wired the opt-in Experimental **`rt_safe_opaque`** setting (`off` default, `LARP_RT_FORCE_OPAQUE=1`) across **Launcher ↔ Runtime ↔ F10 Menu** to isolate RDNA3 / RX 7600 any-hit RT hangs.' },
      { area: 'Single-Session Telemetry, Diff-Gated Config & DMCA/Asset Hygiene', category: 'fixed', text: 'Rotated `launcher.log` → `launcher.prev.log` on every launch and sliced error/telemetry reads from the latest `=== Hyperport ` marker; cleared stale `vram-observed.json` at launch; fixed `Frame Time` readout (`1000 / Avg FPS`); diff-gated `saveConfig()`; removed unused duplicate `assets/branding/logo*.png` files; and scrubbed local path/icon leftovers from `CHANGELOG.md` and `docs/releases/v0.1.3*.md`.' },
    ],
  },
  {
    id: 'v0.7.0',
    version: '0.7.0',
    group: '0.7',
    entries: [
      { area: 'All-Switch 5-FPS Lock & WDDM Spill-Collapse Fix', category: 'fixed', text: 'Upgraded `trim_now_for_switch()` and `poolheap::place()` to reclaim `kept_mips`, idle heaps, copy slabs, and aux lists synchronously across **every** `Upscaler <-> Native`, Frame Generation, and MFG multiplier transition; blocked tight swaps (`>= 92%` VRAM or `>= 512 MiB` shared) from falling back to bloated whole-format heaps (`753 -> 908 MB`); lowered sustained spill-recovery triggers (`12 -> 8` frames); reset backoff on placement retirements; and added batch-level residency recovery telemetry (`elapsed_ms`, `deny_ok`, `fallback_ok`, `evict_failed`).' },
      { area: 'RX 7600 / `<= 9 GiB` AMD Tiered Queue Cap', category: 'improved', text: 'Capped queued `submitahead` batches at **`4`** at `Tier::Warm/Critical` and **`2`** at `Tier::Over`, paired with early `Tier::Warm` (`>= 80%`) cold-mip evacuation against `0x887A0005/06` TDR pileups.' },
      { area: 'FSR FG Finite Camera Guards & Optical-Flow Reset', category: 'improved', text: 'Normalized `cameraNear < cameraFar` planes under `DEPTH_INVERTED`, clamped `frame_ms` (`1.0..=150.0` ms), sanitized non-finite `jitter`/`vectors_scale`/`fov`/`position`/camera axes (auto-resetting optical flow on corrupt frames), and reset history on hitches + `upscaler_epoch()` switches (`LARP_FSR_FG_SWAP_PLANES=1`).' },
      { area: 'Hardened Cloudflare Worker', category: 'fixed', text: 'Added lazy `workerStartedMs` uptime initialization alongside shared PoP Edge Cache (`5 min` releases / `60 s` stats), release-fingerprint D1 write suppression (fixing the `580` HTTP `500` D1 quota spike), `4 s` upstream timeouts, and top-level `try/catch` error shields preserving Discord ZIP delivery.' },
      { area: 'Consolidated `v0.7.0` Feature & Fix Catalog', category: 'fixed', text: '30s DLSS-G `0xbad00001` circuit breaker, clean `shader-prepare` bundles, Arc B580 `copy_list` retry + `GetDeviceRemovedReason`, bounded 4,096-entry negative compute PSO cache (`0x80070057`), DXR Tier 1.1 gating, `/GUARD:CF` + release-only `/DEBUG:NONE` + `+crt-static` (`0` REA exposures), demand-paged `SEC_RESERVE` commit, lazy commit pressure tiers, `4-8 MiB` `ownedslab` slot reuse, `16 MiB / 8 ms` `ramtrim`, `8 s` DXCache retrims & RAM-scaled margins (`1/2/3 GiB`, `20%` RAM `2-6 GiB`), `MFG-Unlocker v1.8.2`, `2×–6×` MFG, Reflex 2.0/Frame Warp, Neural Rendering, Ray Reconstruction, XeSS `ID3D12PipelineLibrary` pre-warm + live `xefg` rebuild, `FSR 4`, lockup-free Native TAAU, VRR, Hybrid P/E scheduling, `FenceCall` batching, `phase_room`, AVX2 `vptest` & `fast_bcpack`, `vehlock`+`vehfree`, 64-bit XMA SIMD mixer, `IoRing`/`Overlapped` DirectStorage, Royal Emerald & Obsidian Launcher/Portal (`logo-nobg.png` & `logo-bg.png`), 17 WebAudio SFX + auto-ducked ambient presets, `50,000`-line zero-drop Console, `F3` overlay screenshots, Alt-Tab/occlusion stability, `.zip`/load-ordered Mods Manager, `os error 4551` 1-click PowerShell copy, per-launch `crashes.log` rotation, quieted GFX10 descriptor skips, `Top Crash Signatures (24h)`, and GitHub `HEAD` rate-limit fallback.' },
    ],
  },
  {
    id: 'v0.6.8',
    version: '0.6.8',
    group: '0.6',
    entries: [
      { area: 'Widened DLSS-G `0xbad00001` Circuit Breaker', category: 'fixed', text: 'Expanded the 5-failure trip window from **`15 s` → `30 s`** to catch real `16.5 s`-spaced RTX 3060 / driver `621.47` evaluate failure bursts seen in report `1279bfa3` (`167` errors on `4x` DLSS-G MFG).' },
      { area: 'Clean `shader-prepare` Telemetry', category: 'fixed', text: 'Stopped attaching stale prior-play `vram-observed.json` files to `shader-prepare` diagnostic ZIPs (eliminating `91,800`-sample carry-over seen in `b019d373`).' },
      { area: 'Cloudflare Worker D1 Quota & `500` Error-Shield', category: 'fixed', text: 'Fixed the `580` HTTP `500` uncaught-exception spike (`02:00–05:30 AM IST` → `0%` at `00:00 UTC` D1 quota reset) with shared Edge Cache (`caches.default`: 5 min releases / 60 s stats), release-fingerprint change detection skipping redundant `main_releases` D1 writes, `4 s` upstream fetch timeouts, `3 min` admin-embed throttling, `60 min` pruning, and graceful D1/top-level `try/catch` fallback (Discord ZIP delivery preserved during D1 errors).' },
      { area: 'All Consolidated `v0.6.8` Highlights', category: 'improved', text: 'FSR FG normalized `cameraNear < cameraFar` clip planes + `frame_ms` clamp (`1.0..=150.0` ms) + hitch/`upscaler_epoch` resets + non-finite guards (`LARP_FSR_FG_SWAP_PLANES=1`); pre-replace `AliasPool` `trim_now_for_switch()` (`>= 85%` VRAM or `>= 256 MiB` shared) & RAM-scaled DXCache low-RAM re-trim (`20%` RAM, `2..=6 GiB`); Arc B580 `copy_list()` retry + `GetDeviceRemovedReason` reporting; release-only `/DEBUG:NONE` + `/GUARD:CF` hardening (`0` REA exposures); RDNA3 `<= 9 GiB` AMD early `Tier::Warm` trim & `submitahead` queue cap (`4`); bounded 4,096-entry negative compute PSO cache (`0x80070057`); `os error 4551` 1-click PowerShell exclusion copy; per-launch `crashes.log` rotation & preserved `sessionPeakUsedMb`/`sessionMaxPressureLevel`; lazy commit pressure tiers, `repromote_live_all()` exponential backoff, `16 MiB / 8 ms` `ramtrim`, `MFG-Unlocker v1.8.2`, `2×–6×` MFG & VRR, DXR Tier 1.1 gating, Hybrid P/E scheduling, `vehlock`+`vehfree`, quieted GFX10 descriptor-as-data skips, Royal Emerald & Obsidian Launcher/Portal UI, 17 procedural WebAudio SFX voices + auto-ducked ambient music, zero-drop 500-row streaming Console, `F3` overlay screenshots, `.zip`/load-ordered Mods Manager, and Cloudflare Workers + D1 SQLite relay with crash-signature clustering and GitHub `HEAD` rate-limit fallback.' },
    ],
  },
  {
    id: 'v0.6.7',
    version: '0.6.7',
    group: '0.6',
    entries: [
      { area: 'FSR Frame Generation Driving & Ghosting Fix', category: 'fixed', text: 'Normalized `cameraNear < cameraFar` clip planes passed to `ffxDispatchDescFrameGenerationPrepareV2` (fixing the swapped `[far, near]` bug under `DEPTH_INVERTED`), clamped `frame_ms` (`1.0..=150.0` ms), guarded non-finite `vectors_scale` / `jitter` / `fov`, reset optical-flow history after `> 100–120 ms` hitches and across every live `DLSS ↔ FSR ↔ XeSS ↔ TAAU` upscaler switch via `upscaler_epoch()`, and added `LARP_FSR_FG_SWAP_PLANES=1`.' },
      { area: '8 GB / 16 GB 5-FPS Spill-Collapse Protection', category: 'improved', text: 'Triggered `trim_now_for_switch()` before `replacing = true` `AliasPool` rebuilds whenever VRAM exceeds `85%` of budget or shared memory exceeds `256 MiB`, and scaled DXCache low-RAM re-trim thresholds to `20%` of physical RAM (`2..=6 GiB`) so 16 GB PCs reclaim mapped shader views before free memory collapses.' },
      { area: 'Intel Arc B580 Copy-Queue Hardening', category: 'new', text: 'Added one retry of `copy_list()` before fatal abort and logged `GetDeviceRemovedReason` status.' },
      { area: 'Release-Only `/DEBUG:NONE` Hardening', category: 'improved', text: 'Passes `/DEBUG:NONE` alongside `/Brepro`, `/GUARD:CF`, and `+crt-static` exclusively for release builds to clear bare CodeView PDB paths in REA audits while preserving `debug = 2` in `[profile.diagnostics]`.' },
      { area: 'Consolidated `v0.6.7` Highlights', category: 'fixed', text: 'RDNA3 `<= 9 GiB` AMD early `Tier::Warm` VRAM trim & `submitahead` queue cap (`4`), bounded 4,096-entry negative compute PSO cache (`0x80070057`), DLSS-G `0xbad00001` 5-failure / 15s circuit breaker, per-launch `crashes.log` rotation, preserved `sessionPeakUsedMb`/`sessionMaxPressureLevel`, RAM-scaled DXCache margins (`1/2/3 GiB`), `os error 4551` 1-click PowerShell exclusion copy, lazy commit pressure tiers, `repromote_live_all()` exponential backoff, `16 MiB / 8 ms` `ramtrim`, `MFG-Unlocker v1.8.2`, `2×–6×` MFG & VRR, DXR Tier 1.1 gating, Hybrid P/E scheduling, `vehlock`+`vehfree`, quieted GFX10 descriptor-as-data skips, Royal Emerald & Obsidian Launcher/Portal UI, 17 procedural WebAudio SFX voices + auto-ducked ambient music, zero-drop 500-row streaming Console, `F3` overlay screenshots, `.zip`/load-ordered Mods Manager, and Cloudflare Workers + D1 SQLite relay with crash-signature clustering and GitHub `HEAD` rate-limit fallback.' },
    ],
  },
  {
    id: 'v0.6.6',
    version: '0.6.6',
    group: '0.6',
    entries: [
      { area: 'RDNA3 / `<= 9 GiB` AMD Submit-Queue Depth Cap', category: 'new', text: 'Added `vendor::submit_queue_cap()` capping queued `submitahead` batches at `4` whenever tight `<= 9 GiB` AMD GPUs reach `Tier::Warm` (`>= 80%` VRAM), preventing deep mesh/compute flight pileups into 8–9 s TDR hangs (`57c7a83f`).' },
      { area: 'REA-Verified Release Hardening', category: 'improved', text: 'Enabled **`/GUARD:CF`** linker flag and **`debug = false` / `strip = "symbols"`** on release profiles (keeping `[profile.diagnostics]` at `debug = 2`), clearing `native.pdb_path` exposure on both `Hyperport.exe` and `HyperportLauncher.exe`. Verified `d3dcompiler_47.dll` is intentionally used by `arc.rs`, `host.rs`, `indirect.rs`, `mesh_rest.rs`, and `rt.rs`.' },
      { area: 'Smart App Control (`os error 4551`) 1-Click Recovery', category: 'new', text: 'Added **Copy Exclusion Command** button copying the exact Administrator PowerShell `Add-MpPreference -ExclusionPath` command for the user\'s Hyperport folder.' },
    ],
  },
  {
    id: 'v0.6.5',
    version: '0.6.5',
    group: '0.6',
    entries: [
      { area: 'RX 7600 / `<= 9 GiB` AMD Early VRAM Relief', category: 'improved', text: 'Triggered cold-mip evacuation already at `Tier::Warm` (`>= 80%`) on tight `<= 9 GiB` AMD GPUs before WDDM shared spill escalates toward `103%` saturation (`0x887A0005/06` mitigation).' },
      { area: 'Negative Compute PSO Cache', category: 'fixed', text: 'Added a bounded 4,096-entry cache for permanently refused `0x80070057` (`E_INVALIDARG`) compute PSOs so future draws skip driver retries in `< 1 µs` (eliminating GTX 1660 Ti `12.8 FPS` 1% low retry stalls).' },
      { area: 'DLSS-G `0xbad00001` Circuit Breaker', category: 'fixed', text: 'Automatically trips after **5 evaluate failures within 15s**, cleanly disabling DLSS-G and freeing Streamline VRAM instead of stalling in evaluate loops (resets cleanly when switching generators).' },
      { area: 'Clean Session Telemetry', category: 'fixed', text: 'Rotated `crashes.log` → `crashes-prev.log` before each `Kind::Play` launch (eliminating stale historical crash carry-over into clean reports) and preserved `sessionPeakUsedMb`, `sessionMaxPressureLevel`, and `sessionOverTargetSamples` across live upscaler switches.' },
      { area: 'RAM-Scaled DXCache Headroom', category: 'new', text: 'Added `ram_scaled_margin()` (`1 GiB` on `>= 32 GiB`, `2 GiB` on `12–32 GiB`, `3 GiB` on `< 12 GiB` RAM) to reduce `Tight ↔ Critical` commit pressure oscillations on 16 GB RAM hosts.' },
      { area: 'Launcher Audio Ducking & Worker Crash Clustering', category: 'new', text: 'Smoothly ducks Launcher ambient music while `Hyperport.exe` runs (`setMusicDuck`), and adds `Top Crash Signatures (24h)` auto-grouping `(gpu_arch + error_code)` to the Cloudflare Worker private monitor embed.' },
    ],
  },
  {
    id: 'v0.6.4',
    version: '0.6.4',
    group: '0.6',
    entries: [
      { area: 'Memory, VRAM & WDDM Spill Recovery', category: 'new', text: 'Added lazy commit pressure tiers (`Normal → Tight → Critical`), drained-queue `repromote_live_all()` with **`15s → 30s → 60s → 120s`** exponential backoff, `3 GiB+` spill protection across 4–16+ GB GPUs, `16 MiB / 8 ms` acute low-RAM `ramtrim` slices, **`8s`** low-RAM `drivercache` retrims, and `XeSS` pre-switch cache trimming.' },
      { area: 'Frame Generation, Upscalers & Smooth Switching', category: 'fixed', text: 'Eliminated the native `TAAU` switch lockup when leaving `DLSS`/`FSR`/`XeSS`, freed idle FG buffers on transitions, unified **`MFG-Unlocker v1.8.2`** (SHA-256 verified), skipped redundant `slDLSSGSetOptions(Off)` calls in `dlssg_rearm()`/`resizing()` when already off, deduplicated Streamline `0xbad00001`/`manageVRAM` spam, validated 4K `HUDLessColor` dimensions, and refined `PresentQueue` + VRR (`vrr_mode`).' },
      { area: 'Full Fidelity & Multi-Vendor GPU/CPU Support', category: 'fixed', text: 'Defaulted to full Series X fidelity with native mip LOD clarity, DXR Tier 1.1 shader-replacement gating (GTX 10/16 & RX 5000 fix), staggered sparse unmaps, fair VRAM-based GPU ranking, NVIDIA/AMD/Intel (`FSR 4`, Arc atomic64) parity, Hybrid P/E scheduling, `vehlock` + `vehfree`, WDDM batching, and submit-ahead.' },
      { area: 'CI Fix & Log/Telemetry Hygiene', category: 'fixed', text: 'Normalized `pipeline.rs` inside `inline_v2::legacy_pass()` so `legacy_v1_fingerprint` passes cleanly, demoted known optional GFX10 `a descriptor read only as data` skips from `WARN` to `DEBUG`, coalesced `title memory by address` uncopied-page fault warnings (1st `WARN`, repeats every 64th at `DEBUG`), isolated `shader-prepare` telemetry from stale play-session metrics, and fixed `fps1Low` (`onePercentLow`) + true session-mean `fpsAvg`.' },
      { area: 'Reborn UI, Studio WebAudio, Console & Mods', category: 'new', text: 'Unified **`logo-nobg.png`** & **`logo-bg.png`** branding in Royal Emerald & Obsidian clay/glass style, added 17 procedural WebAudio SFX voices with **Emerald / Obsidian / Pulse** ambient presets, zero-drop streaming Console (500-row window + `Top (#1)` / `Earlier` / `Newer` / `Latest`), `F3` overlay screenshots (5 s timeout), Alt-Tab/occlusion handling, `.zip` mod extraction, `MenyooDX12.dll` auto-rename, `.hyperport-mod-order.json` ordering, and `os error 4551` / `0x887A0004` diagnostics.' },
      { area: 'Cloudflare Workers + D1 Serverless Backend', category: 'fixed', text: 'Batched `DB.batch()` queries, 10s edge stats caching, **5-minute D1-backed release caching with GitHub HTML `HEAD` rate-limit fallback** (eliminating false `GitHub: DOWN` monitor status), HTTP `429 Retry-After` webhook retries, and automatic multipart Discord ZIP diagnostics.' },
    ],
  },
  {
    id: 'v0.6.31',
    version: '0.6.31',
    group: '0.6',
    entries: [
      { area: 'Eliminated False `runtime-error` Shader Noise', category: 'fixed', text: 'Demoted known untranslatable optional GFX10 compute shaders (`a descriptor read only as data is not supported` after `with_measured_descriptors` retry) from `WARN` to `DEBUG`, stopping bogus error alerts on healthy RTX 3060 (`40 Avg / 94.1 End FPS`), RTX 5090, RX 7600, and Arc B580 runs.' },
      { area: 'DMCA Hygiene Scrub', category: 'fixed', text: 'Removed the last commercial title string in shader comments; audited all 1,317 tracked files for zero leaked webhooks/tokens or `portwatch` strings.' },
      { area: 'Separate `hyperport-server` Source Commit', category: 'improved', text: 'Initialized clean git repository inside `hyperport-server` (excluding `target/`, `.wrangler/`, `node_modules/`, `.env`).' },
    ],
  },
  {
    id: 'v0.6.3',
    version: '0.6.3',
    group: '0.6',
    entries: [
      { area: 'Residency Recovery Backoff', category: 'improved', text: 'Measured `shared_used()` before/after `repromote_live_all()` with **`15s → 30s → 60s → 120s`** exponential backoff when shared memory fails to shrink, preventing repeated queue-draining `Evict` + `MakeResident` stalls on full 8 GB cards.' },
      { area: 'XeSS Pre-Switch Trim', category: 'improved', text: 'Invoked `cardmem::trim::trim_now_for_switch()` ahead of `xessCreateContext` / `xessBuildPipelines` to free spare caches before XeSS allocates scratch resources.' },
      { area: 'Faster Low-RAM DXCache Retrim & Honest Spill Telemetry', category: 'improved', text: 'Cut `PRESSURE_RETRIM_COOLDOWN_MS` from `12s` to `8s` and updated `vram-observed.json` sampling to record active WDDM spill pressure (`>= 512 MiB` shared + `>= 85%` budget).' },
      { area: 'Shader-Prepare Telemetry Isolation', category: 'fixed', text: 'Cleared `fpsAvg`/`onePercentLow`/`frameMs` and scoped error extraction strictly to the current run\'s log buffer on `shader-prepare` reports, eliminating stale prior-session carry-over (`HP-MAIN-58850DED`).' },
    ],
  },
  {
    id: 'v0.6.2',
    version: '0.6.2',
    group: '0.6',
    entries: [
      { area: 'Unified Official Branding & Redesigned Portal', category: 'new', text: 'Replaced mixed legacy logos across Launcher, executable icons (`icon.ico` from `logo-bg.png`), website (`hyperport-server/static`), and `README.md` with crisp true-alpha **`logo-nobg.png`** and **`logo-banner.png`/`.jpg`**, plus refined Royal Emerald & Obsidian clay/glass styling.' },
      { area: 'Studio Procedural WebAudio', category: 'new', text: 'Added 17 distinct filtered WebAudio SFX voices, consolidated `syncLauncherAudio()`, wired independent SFX/Music volume fields (`serde(default)`), and added selectable **Emerald / Obsidian / Pulse** ambient presets.' },
      { area: 'MFG-Unlocker v1.8.2, Streamline Rate-Limiting & Crash Diagnostics', category: 'new', text: 'Unified `get-runtimes.ps1`, `runtimes.rs`, `main.ts`, and 12 locale packs on **`dashdogy/MFG-Unlocker v1.8.2`**; added atomic cooldown deduplication for `0xbad00001` / `manageVRAM` bursts in `streamline.rs`; added friendly `os error 4551` & `0x887A0004` recovery notices; and scrubbed residual comment/test identifiers.' },
      { area: 'Cloudflare Workers + D1 Load Balancing', category: 'new', text: 'Added `worker_state` D1 migration (`0002_kv_state.sql`), batched `DB.batch()` queries, 10s edge stats caching, 10-min throttled session pruning, HTTP `429 Retry-After` retries, `*/5 * * * *` cron trigger, and private secret-only live real-member Discord embed updates (`POST ?wait=true` → `PATCH /messages/{id}`).' },
    ],
  },
  {
    id: 'v0.6.1',
    version: '0.6.1',
    group: '0.6',
    entries: [
      { area: 'Native TAAU Switch 5 FPS Lockup Fix', category: 'fixed', text: 'Fixed DLSS FG remaining active (`Generator::Dlss` with `no_inputs` VRAM retained) across `XeSS/DLSS/FSR → Game Default (TAAU)` transitions by checking `!dlss::on()` in `dlssfg::wanted()`, tightening `retain_when_off()` bounds (`384 MiB` / `over_target()`), and invoking `dlssfg::on_upscaler_switching()` + `cardmem::trim::trim_now_for_switch()` before native target reallocation.' },
      { area: 'WDDM Shared-VRAM Recovery & 4–6 GB Spill Guard', category: 'improved', text: 'Wired drained-queue `repromote_live_all()` (`Host::settle` → `Evict` + `EnqueueMakeResident`/`MakeResident`) to migrate WDDM-spilled heaps back into Dedicated VRAM (`15s` cooldown, `512 MiB` / `85%` triggers) and lowered `SPILL_GUARD_MIN_DEDICATED` to `3 GiB` to protect 4–6 GB GPUs as well as 8–16+ GB cards.' },
      { area: 'Faster Low-RAM DXCache Trimming', category: 'new', text: 'Reduced low-RAM retrim cooldown (`25s → 12s`) and added `16 MiB` (`PRESSURE_SLICE_BYTES`) / `8 ms` (`PRESSURE_BUDGET`) trimming under `< 2 GiB` free RAM (`acute_pressure`).' },
      { area: 'Telemetry Accuracy & F10 Hint Fix', category: 'fixed', text: 'Renamed Tauri `submit_bug_report` param `fps_1low` → `one_percent_low` (`onePercentLow`) to eliminate `fps1Low: null`, replaced tail-only `fpsAvg` with true session mean (`computeSessionAvgFps`) rounded to 1 decimal, added 1-decimal rounding in `worker.js`, and updated the stale F10 `"System page"` tooltip to `"Runtimes page"`.' },
    ],
  },
  {
    id: 'v0.6.0',
    version: '0.6.0',
    group: '0.6',
    entries: [
      { area: 'Cloudflare Workers + D1 SQLite Backend', category: 'new', text: 'Replaced retired hosting with a zero-cost serverless HTTPS backend & Discord `FormData` multipart `.zip` relay, unified Main channel endpoints, GitHub/GTAHub release caching, and structured auto-telemetry (`shader-prepare`, `session`, `low-perf`, `low-spec`, `runtime-error`, `crash`).' },
      { area: 'DMCA Hygiene & 100% Fidelity Defaults', category: 'fixed', text: 'Removed `.portwatch`, duplicate decode tables, and commercial title strings across core/launcher/12 locales; moved NVIDIA driver profile management to `apps/hyperport-runtime/src/nvprofile.rs`; gated `cardmem::adaptive_drop` behind opt-in env flags; defaulted new configs to `series-x` with `DiscreteHighPerformance` VRAM-fair GPU selection across NVIDIA, AMD, and Intel.' },
      { area: 'Engine, Capture & Multi-GPU Stability', category: 'fixed', text: 'Gated RT replacements on DXR Tier 1.1 (eliminating GTX 10/16 & RX 5000 `0x80070057` errors), staggered sparse unmapping (`idle_unmap_cap`), validated Streamline `HUDLessColor` dimensions, wired `WM_KEYDOWN` `F3` overlay capture with `5s` timeout, and released topmost focus across Alt-Tab / Snipping Tool / `DXGI_STATUS_OCCLUDED`.' },
      { area: 'Unlimited Console & Mods Load Order', category: 'new', text: 'Built zero-drop windowed Console streaming with `Top (#1)` / `Earlier` / `Newer` / `Latest`, `.zip` mod archive extraction, automatic proxy `dxgi.dll` rename to `MenyooDX12.dll`, persistent `.hyperport-mod-order.json` sorting, and duplicate/ASI-host conflict detection.' },
    ],
  },
  {
    id: 'v0.5.1',
    version: '0.5.1',
    group: '0.5',
    entries: [
      { area: 'CPU Hot Paths & Off-Thread COM Reaping', category: 'new', text: 'Added per-thread 256-entry L1 PSO cache with teardown tracking, CPUID-gated AVX2 `vptest` sparse scanning, vehicle free-list corruption/loop guards (`vehfree` + `vehlock`), and default-on off-thread COM retirement (`LARP_OPT_RELEASE_HELD`).' },
      { area: 'Restartless XeSS-FG, Background Pre-Warming & F3 Overlay Capture', category: 'new', text: 'Added `ID3D12PipelineLibrary` XeSS pre-warming, async Neural Rendering shader compilation, live `xefg` swap-chain rebuilds in `Host::present`, `300 ms` Alt-Tab/screen-share DLSS-G focus debounce, and `F3` overlay screenshots captured after F9/F10 rendering.' },
      { area: 'Multi-Vendor GPU Widening & Console Upgrades', category: 'fixed', text: 'Tightened `< 14 GiB` `4 MiB` card slabs, extended `ramtrim` to `PAGE_READWRITE` driver-cache views with `<= 16 GiB` startup deferral, widened Polaris/Vega/APU & Intel UHD/Iris Xe detection, skipped pre-Turing GTX Streamline probes without an unlocker, and eliminated `1,500`-line truncation (`50,000` stored lines).' },
    ],
  },
  {
    id: 'v0.5.0',
    version: '0.5.0',
    group: '0.5',
    entries: [
      { area: 'CPU, Subrender & Switch Latency', category: 'improved', text: 'Enabled `LARP_SUBRENDER_SKIP_YIELD`, `LARP_SUBRENDER_WAVE_BOOST`, and `LARP_SUBRENDER_TARGETED_WAKE` by default; isolated DirectStorage workers (`BELOW_NORMAL`); disabled multi-group `sendprep` splits on `<= 12T` CPUs; subtracted `settle` waits in `Host::submit`; replaced synchronous `trim_now_for_switch` storms with async `trim::wake()`; and prebuilt XeSS PSOs during context init.' },
      { area: '4–16 GB VRAM & Physical-RAM Scalability', category: 'fixed', text: 'Fixed `CommitPressure` missing low physical RAM behind pagefile growth; enabled `AliasPool` sharing up to `17 GiB` on `12–16 GB` GPUs; moved `ownedslab::SHARED` onto slot-reusing `4–8 MiB` swept heaps; enabled `copyheaps` packing for `tight_budget()` GPUs; shrank `PC` heaps to `32 MiB`; lowered `LARP_BURY_LAG` (`12`) and `kept_limit` (`48–128 MiB` on `4–6 GB`); and added intermediate `whole: [R11G11B10]` alias isolation fallback.' },
      { area: 'GTX/Intel Recognition & Launcher/UPI Sync', category: 'fixed', text: 'Added GTX/TITAN & Intel `translation_supported` recognition, fixed Maxwell GM200 PCI detection, displayed `Pool::FedHeap` in F9 VRAM breakdown, migrated defaults to `60 FPS`, auto-rebound `shader-replace`, integrated `UPI (mushi@junio)` QR assets, fixed Console `WRN`/`ERR` counts & duplicate exports, and stamped `HYPERPORT_BUILD_ID` (`0.5.0`).' },
    ],
  },
  {
    id: 'v0.4.9',
    version: '0.4.9',
    group: '0.4',
    entries: [
      { area: 'Hitch Elimination & Non-Blocking Recovery', category: 'fixed', text: 'Replaced blocking queue-draining `Evict` + `EnqueueMakeResident` stalls inside `repromote_live_heaps` with non-blocking `SetResidencyPriority(HIGH)` + spill cache trimming, and separated settled wait time from `pre_prep_ms` telemetry.' },
      { area: 'Copy-Slab Budget & Low-RAM WarmPool Caps', category: 'fixed', text: 'Fixed `LARP_COPY_SLAB_BUDGET` latching `false` before DXGI adapter figures initialized, enforced `commit.min(physical)` `WarmPool` caps + `low_ram` growth clamping on `<= 16 GiB` PCs, raised `lowram` floor to `3 GiB`, and doubled `ramtrim` slices below `2 GiB` free RAM.' },
      { area: 'Overlay Advisor, 60 FPS Preset & Vendor Policy CI', category: 'fixed', text: 'Fixed false `"Turn off Neural Rendering"` warnings when NR is inactive (`nr::epoch() != 0 && nr::reserve_active()`), updated Optimal Preset to `60 FPS` + ReBAR, and aligned `fsr4model`, `igdext`, and `nvapi_cvv` vendor policies with zero `larp-gpu` warnings.' },
    ],
  },
  {
    id: 'v0.4.8',
    version: '0.4.8',
    group: '0.4',
    entries: [
      { area: 'System RAM, Commit & VRAM Spill Recovery', category: 'new', text: 'Switched `XMemAllocatePhysicalPages` to lazy `SEC_RESERVE` commit on `<= 20 GiB` RAM PCs (`LARP_XMEM_LAZY_COMMIT`) with `ERROR_COMMITMENT_LIMIT` backoff retries (`LARP_COMMIT_RETRY`) and tightened `mimalloc` purge delay (`10 ms` on `<= 16 GiB` RAM); swept finished auxiliary command-list pools (`SMALL_LISTS`, `SMALL_COMPUTE_LISTS`, `COPY_LISTS`) so shadow buffers cannot leak; auto-enabled `LARP_COPY_SLAB_BUDGET` on `<= 12 GiB` GPUs; added synchronous empty heap/slab/kept-mip reclaim before `repromote_live_all`; extended reclaim tracking to `Pool::Bind`, `FrameGen`, and `Sharpen`; lowered 8 GB Series X category cap (`1664 MiB`); added PDH local-VRAM contention sampling (`cardheld`); and added `oomretry` cache-reclaim retries around heap/texture allocation failures.' },
      { area: 'CPU Pacing, OM Bind Dedup & Multi-Vendor GPU Support', category: 'new', text: 'Added `LARP_WDDM_BATCH` coalescing, `MOST_QUEUED = 128`, spin-before-park, allocation-free `FenceCall`, and power-throttling opt-out in `submitahead`; throttled in-world driver compiler threads (`nvgpucomp64.dll` / `amdxc64.dll`) via `bg_throttle`; added redundant `OMSetRenderTargets` elision (`LARP_V2_BIND_DEDUP`); added 128-slot render-phase ring room waits (`LARP_PHASE_QUEUE_WAIT`); added NVIDIA PCI device-ID detection so all Turing/Ampere cards reliably hold Preset K; added NVAPI CPU-Visible VRAM heaps (`LARP_CVV`), Intel Arc A-series typed 64-bit atomic emulation (`LARP_ARC_ATOMIC64`), and AMD FSR 4 provider selection (`LARP_FSR4_MODEL`).' },
      { area: 'Launcher Rules 1–9 & Portal Sync', category: 'new', text: 'Added automatic required runtime installation before Play, boot-session + build-aware shader prep stamps, automatic initial safe PC setup + bundled `shader-replace` resolution, non-blocking automatic session/crash telemetry, blended Main Server online player counter, always-active auto-update checks, and cleaned legacy UI/runtime copy.' },
    ],
  },
  {
    id: 'v0.4.7',
    version: '0.4.7',
    group: '0.4',
    entries: [
      { area: '2. Host RAM Working-Set Relief', category: 'improved', text: '**Earlier NVIDIA DXCache Trim (`drivercache`)**: Raised the low-RAM re-trim trigger from `2 GiB` to `3 GiB` free physical RAM with a `25 s` cooldown so 8–16 GB RAM PCs shed cold driver shader views earlier before physical free memory bottoms out.' },
      { area: '3. FSR Barrier Flush, Enhanced Readback Sync & F', category: 'improved', text: '**FSR Dispatch Barrier Flush (`fsr`)**: Flushes queued `HostList` resource state transitions before `ffxDispatch` records onto the native D3D12 command list.' },
      { area: '3. FSR Barrier Flush, Enhanced Readback Sync & F', category: 'improved', text: '**Enhanced Copy Readback Barriers (`barriers`, `copyback::readbacks`)**: Replaced legacy global UAV barriers in `readbacks::record` with resource-scoped `ACCESS_COPY_SOURCE` enhanced barriers (`around_buffer_reads`).' },
    ],
  },
  {
    id: 'v0.4.6',
    version: '0.4.6',
    group: '0.4',
    entries: [
      { area: 'Launcher, Auto-Telemetry, UPI Support & 3-in-1 S', category: 'new', text: '**UPI Support (`mushi@junio`)**: Replaced Ko-fi with **Support Zetra via UPI** (`mushi@junio`, `upi_qr.jpeg`, one-click copy + `upi://pay`) across Launcher, Portal Website, and `README.md`.' },
    ],
  },
  {
    id: 'v0.4.5',
    version: '0.4.5',
    group: '0.4',
    entries: [
      { area: 'CPU Frame Pacing, 1%/0.1% Lows & Legacy GPU Guar', category: 'improved', text: '**HDR NaN Tile Recovery (`dlss::sanitize`)**: Replaced `0.0` black-square sanitization with a `3x3` finite neighbor mean on HDR inputs so invalid texels recover smoothly instead of leaving black blocks.' },
      { area: 'CPU Frame Pacing, 1%/0.1% Lows & Legacy GPU Guar', category: 'new', text: '**Pascal / Maxwell Detection & Streamline Guard (`hardware.rs`, `process.rs`)**: Added `gtx10` (`pascal`) and `gtx9` (`maxwell`) family detection and gated `LARP_SL_PRELOAD=1` strictly to RTX architectures (`turing`, `ampere`, `ada`, `blackwell`).' },
    ],
  },
  {
    id: 'v0.4.2',
    version: '0.4.2',
    group: '0.4',
    entries: [
      { area: 'Upscaler & Native Switch `R11G11B10` Preservatio', category: 'improved', text: 'Pre-trims disabled sharpener scratch, empty card heaps, spill caches, and cold kept mips immediately before replacement `AliasPool` layout (`replacing=true`) and ahead of first-time `xessD3D12Init`.' },
      { area: 'Low-RAM Copy-Slab Sweeping', category: 'improved', text: 'Enabled `ownedslab::sweep` idle copy-slab reclamation on `<= 16 GiB` RAM systems (`lowram::on()`) so unused copy arenas return physical commit before `pc_ram_free_mb` drops under pressure.' },
    ],
  },
  {
    id: 'v0.4.1',
    version: '0.4.1',
    group: '0.4',
    entries: [
      { area: 'Cold Kept-Mip Trimming Fix', category: 'fixed', text: 'Fixed `s.kept_at` storing a raw frame counter instead of `host::moment()`, which caused `host::long_ago` to saturate to `0` and kept `cold_mips_dropped` stuck at `0` while VRAM overflowed into shared memory (`kept_mb` / `cold_mips_dropped`). Added regression unit tests covering `moment`-packed `kept_at` aging and `take_cold` idle eviction.' },
      { area: 'DXGI Budget Notification & Spill-Guard Thread Throttling', category: 'fixed', text: 'Added `100 ms` event coalescing in `cardmem::trim::watch_adapter` to eliminate `90,000+` unpark wakeup storms per minute, and rate-limited `WddmSpillGuard` (`12 s` trim cooldown, `30 s` no-op backoff, suppress zero-byte logs) to stop per-second `larp-spill-trim` thread churn.' },
      { area: 'WDDM Heap Re-Promotion & NR+FG Switch Stability', category: 'new', text: 'Raised `poolheap::note_gpu_wait` thresholds (`>= 50 ms` frame wait with `>= 768 MiB` shared spill, `30 s` cooldown, `>= 256 MiB` free local headroom), updated `LAST_REPROMOTE_MS` after eviction-triggered heap re-promotion (`repromote_live_heaps`), and added `trim_now_for_switch()` before Neural Rendering context allocation.' },
      { area: 'Unified Launcher & Server v0.4.1', category: 'new', text: 'Removed residual `Tester` / `Tester Build` UI badges from the Launcher sidebar and Settings feed, bumped runtime, launcher, and `hyperport-server` packages to `v0.4.1`.' },
    ],
  },
  {
    id: 'v0.4.0',
    version: '0.4.0',
    group: '0.4',
    entries: [
      { area: 'Priority Zero — VRAM Management Rework', category: 'improved', text: '' },
      { area: 'Hyperport v0.4.0', category: 'new', text: 'Enabled cold kept-mip scanning and trimming (`mips::take_cold` + `cardmem::trim::cold_mips_due`) across all `4–16+ GB` cards (`32/64/96 MiB` urgency floors, expanded candidate scan), added pre-driver `admission` tracking, added `placedrt` standalone RT heaps for low-VRAM NVIDIA GPUs, added `texslab` (`4 MiB` bitmask slabs + `8 MiB` heaps for `<= 1 MiB` textures), added `coldtargets` idle AliasPool copy eviction, added `512 MiB` AliasPool sub-heap splitting (`LARP_ALIAS_HEAP_MAX_MB`), synchronous empty card heap draining in `heaps::trim_idle_card_spare`, `LARP_PAGING_SHED` urgent reclaim on `residency` paging stalls, and DXGI `RegisterVideoMemoryBudgetChangeNotificationEvent` wakeups.' },
      { area: 'System RAM, Virtual Memory & Title Allocator Telemetry', category: 'improved', text: '' },
      { area: 'Hyperport v0.4.0', category: 'fixed', text: 'Fixed `XMemGetWorkingSetStatistics` to track title-only working set and `gpu_optimal` allocations instead of full host process commit; released `XMemMapPhysicalPages` lock around GPU remapping waits; vectorized `build_zero_loop_thunk` (`movdqa` SSE zeroing); added `commit_pressure` (`Normal / Tight / Critical`) wired to `HYPERPORT_VIRTUAL_MEMORY` + growable Windows pagefile estimation (`overlay::pagefile::growth`); scaled `ramtrim` intervals cleanly across `8/16 GB` and `20+ GB` RAM systems.' },
      { area: 'CPU/GPU Frame Pacing, Descriptor & Pipeline Efficiency', category: 'improved', text: '' },
      { area: 'Hyperport v0.4.0', category: 'new', text: 'Added `wide_small` cost-aware inline execution vs proportional worker wakeups, `depthmem` background NVIDIA depth pre-warming, `cardawake` (`LARP_CARD_AWAKE`) GPU clock maintenance across dark/menu frames via `reflex::lift`, `directslab` concurrency guard (`GROWING` mutex), `descriptor::lent` dynamic bundle slot lending from staged slack + `descriptor::room` retry-on-exhaustion, `pipeline::repeats` state/container hashing cache, and `hooks::node_lock` (`LARP_NODE_LOCK_PAIR`) motion lock pairing.' },
      { area: 'Graphics Visual Fixes & Opt-Out Polish', category: 'fixed', text: '' },
      { area: 'Hyperport v0.4.0', category: 'fixed', text: 'Added `hair` (`LARP_HAIR_TILE_SHADOWS`) sun tile shadow bit-28 patch, extended `tree_quality` / `imposter_quality` LOD ranges (`tree_keys` + `trees_asked` / `trees_fixed` in `larp-hle` & `run.rs`) to eliminate vanishing distant trees above retail presets, enabled `LARP_RT_PREBUILD_MEMO` by default, and added `LARP_D16_BIAS` opt-out control for 16-bit depth bias scaling.' },
      { area: 'Overlay Telemetry, Unified Launcher Sync & Server v0.4.0', category: 'new', text: '' },
      { area: 'Hyperport v0.4.0', category: 'fixed', text: 'Renamed overlay commit meter to **`Commit`** with growable pagefile headroom, lowered shared GPU spill display threshold to `64 MiB`, scaled VRAM pool legend thresholds for `4–6 GB` GPUs, exposed overlay/position/scale/opacity & stick sensitivity/curve controls in `controls.ts`, defaulted `submit_ahead` to `true`, removed dead `LARP_DSTORAGE_NVME`, updated `MFG-Unlocker v1.8.1` badge, unified Launcher release & server UI to the Main channel, eliminated `Box::leak` in `hyperport-server`, added `/reports` per-client rate limiting, fixed per-tag `html_url`, and tuned DB pollers.' },
    ],
  },
  {
    id: 'v0.3.5',
    version: '0.3.5',
    group: '0.3',
    entries: [
      { area: 'Faster WDDM Re-Promotion & 8 GB Streaming Balanc', category: 'improved', text: '**Sub-Second GPU-Wait Detection (`crates/larp-gpu/src/poolheap.rs`)**: Tightened `note_gpu_wait` (`6` frames >= `35 ms` at `>= 640 MiB` shared), lowered `repromote_due` cooldown to `8 s`, and cleared stale wait streaks cleanly on live re-promotion.' },
      { area: 'Faster WDDM Re-Promotion & 8 GB Streaming Balanc', category: 'improved', text: '**Tighter 8 GB Streaming Headroom (`crates/larp-gpu/src/pager.rs`)**: Adjusted `8 GB` auto category targets to **`36%` (`2496 MiB` cap) for Series S** and **`30%` (`2048 MiB` cap) for Series X**.' },
      { area: 'Non-Blocking 3-in-1 Server (`v0.3.5`)', category: 'new', text: '**Zero-Wait Heartbeat Endpoint**: `post_heartbeat` now executes MySQL session upserts asynchronously via a bounded worker (`30 s` debounce), keeping `/api/v1/{channel}/heartbeat` and launcher health checks instant even during remote DB spikes.' },
    ],
  },
  {
    id: 'v0.3.4',
    version: '0.3.4',
    group: '0.3',
    entries: [
      { area: '4–12 GB VRAM & Shared-Memory Protection', category: 'improved', text: '**Cold Kept-Mip Trimming Across All VRAM Tiers**: Unlocked `mips::trim_cold` (`64 MiB` over-budget floor) on `4–12 GB` cards during over-budget spikes or `>= 768 MiB` shared-memory pressure at `Critical` tier.' },
      { area: 'Cumulative Platform Highlights (`v0.2.8 → v0.3.4', category: 'new', text: '**Live `MFGUnlocker 1.8.1` (`2×–6×` MFG), `FSR 3.1.6` FG, and `XeSS-FG`** with pre-armed Streamline, async `XeSS` initialization, and zero-error `F10` toggling.' },
      { area: 'Cumulative Platform Highlights (`v0.2.8 → v0.3.4', category: 'improved', text: '**Steadier Sound, Saved Draw Distance, Persistent `F9` (`Off/Simple/Full`) Overlay, & Custom Hotkeys**.' },
    ],
  },
  {
    id: 'v0.3.3',
    version: '0.3.3',
    group: '0.3',
    entries: [
      { area: 'Fixed', category: 'improved', text: '**MFG (`2×–6×`), DLSS Frame Generation & Live Upscaler/FG Switching**:' },
      { area: 'Fixed', category: 'new', text: 'Upgraded the SHA-256 verified **`MFGUnlocker`** runtime from `1.7.3` to `1.8.1` in `launcher/src-tauri/src/runtimes.rs`.' },
      { area: 'Fixed', category: 'improved', text: 'Enabled `xess_fg` multiplier strings up to `6×` alongside updated Intel XeSS FG runtime scheduling.' },
    ],
  },
  {
    id: 'v0.3.2',
    version: '0.3.2',
    group: '0.3',
    entries: [
      { area: 'Fixed', category: 'fixed', text: '**DLSS Input NaN/Inf Sanitizer (`dlss::sanitize`)**: Sanitizes invalid color, depth, and motion values before DLSS Super Resolution & Ray Reconstruction dispatches and resets state cleanly on `destroy_context`, preventing NaN/black-box propagation.' },
      { area: 'Fixed', category: 'new', text: '**Manual Mip Bias & Ultrawide FOV**: Preserved user `LARP_MIP_BIAS` adjustments through `ask_manual_mip_bias` / `mip_bias::by_hand()` and added the `FOV_ASPECT_CALL` ultrawide camera aspect patch in `larp-ultrawide`.' },
    ],
  },
  {
    id: 'v0.3.1',
    version: '0.3.1',
    group: '0.3',
    entries: [
      { area: 'Fixed', category: 'improved', text: '**Native TAAU Cold-Start Focus Mode (`CapsLock`) Green/Yellow Block Corruption**:' },
      { area: 'Fixed', category: 'fixed', text: 'Fixed `PoolHeap` ESRAM protection accounting (`protected_bytes`) and queued `queue_taa_for_switch` across both `F10` menu switches and live `settings.ini` disk sync when toggling Native TAAU <-> Upscalers.' },
      { area: 'Fixed', category: 'fixed', text: '**AliasPool `761 → 1518 MiB` Leak Across Upscaler Switches & VRAM Eviction**:' },
    ],
  },
  {
    id: 'v0.3.0',
    version: '0.3.0',
    group: '0.3',
    entries: [
      { area: 'Fixed', category: 'improved', text: '**Native TAAU Focus Mode (`CapsLock`) Tile Corruption**:' },
      { area: 'Fixed', category: 'improved', text: '**Water Ordering & Table Constant Lowering**:' },
      { area: 'Fixed', category: 'fixed', text: 'Restored `water_order` synchronization hooks in `larp-hle` and fixed `larp-shader` `table_constants` lookup in `crates/larp-shader/src/emit/lower.rs`.' },
    ],
  },
  {
    id: 'v0.2.8',
    version: '0.2.8',
    group: '0.2',
    entries: [
      { area: 'Fixed', category: 'improved', text: '**Verified `16×16` Sun/Shadow/Lighting Box Resolution (All Modes)**:' },
      { area: 'Fixed', category: 'fixed', text: '**Clean-Checkout CI Staging Fix (`build.rs`)**:' },
      { area: 'Fixed', category: 'improved', text: '**Blackwell Structured Shadow & Headless CI Validation**:' },
    ],
  },
  {
    id: 'v0.2.7',
    version: '0.2.7',
    group: '0.2',
    entries: [
      { area: 'Fixed', category: 'fixed', text: '**Root-Cause Fix for `16×16` Sun/Shadow/Lighting Box Artifacts (All Modes)**:' },
      { area: 'Fixed', category: 'improved', text: 'Mixing 8-bit tile `.dxil` shaders (`shl 8` / `0xff << 4` / `lshr 4`) with the 9-bit wide-tile translator (`& 0x1ff` / `>> 9`) caused `16×16` pixel blocks of sunlight/shadow misclassification across Native TAAU, DLSS, FSR, and XeSS.' },
      { area: 'Fixed', category: 'improved', text: 'Replaced `mtime`-only checks in `build.rs` with deterministic FNV-1a 64-bit content + include + DXC compiler stamps (plus exact-byte sidecar comparisons and `nvidia-od` pruning) and rebuilt every `.dxil` cleanly from the 9-bit wide-tile HLSL sources.' },
    ],
  },
  {
    id: 'v0.2.6',
    version: '0.2.6',
    group: '0.2',
    entries: [
      { area: 'Rendering, Lighting, Shaders & Anti-Artifact Fix', category: 'improved', text: '**Striped Global Descriptor Table Gate**: Upgraded `GlobalTableGate` in `hooks.rs` to per-stripe `RwLock` + serialized outer writer lock with `complete` verification so concurrent command recording never observes transient null views.' },
      { area: 'VRR, Presentation, Upscalers & Frame Generation', category: 'fixed', text: '**Ray Reconstruction Driver Guard**: Enforced NVIDIA `>= 580.00` driver verification via `NvAPI_SYS_GetDriverAndBranchVersion`.' },
      { area: 'Stability, Hardware, Rain, Input & Storage', category: 'new', text: '**RT & Indirect Clamp**: Scoped RT position copy ordering to RDNA2 (`RDNA3/4` runs lock-free) and added `#4984` indirect-clamp warm shader probing (`WarmAction::Clamp`).' },
    ],
  },
  {
    id: 'v0.2.5',
    version: '0.2.5',
    group: '0.2',
    entries: [
      { area: 'Performance & Rendering Targets (`v0.2.0 → v0.', category: 'fixed', text: '**Neural Rendering Ultra & Ray Tracing Ultra Fixes**:' },
      { area: 'Performance & Rendering Targets (`v0.2.0 → v0.', category: 'improved', text: 'Verified **DLSS 5 Neural Rendering** across both `SignedNgx` (RTX 50) and `openNR` (RTX 20–40 & workstation cards) with depth/motion-vector guards and clean runtime toggle teardown.' },
      { area: 'UI, Branding & Live Sync Overhaul', category: 'new', text: '**Launcher Workstation (`Claymorphism + Solidmorphism + Glassmorphism`)**:' },
    ],
  },
  {
    id: 'v0.2.0',
    version: '0.2.0',
    group: '0.2',
    entries: [
      { area: '🎮 Hardware & Compatibility', category: 'new', text: 'Best stable support for **NVIDIA GPUs** (GTX & RTX 20–50 series).' },
      { area: '🎮 Hardware & Compatibility', category: 'new', text: 'Best stable support for **AMD Radeon GPUs** (`LARP_JOIN_EDGES` empty-edge bypass `#164`, native tinted-glass exclusion `#1928`, `hash_amd_settings` shader cache isolation).' },
      { area: '🎮 Hardware & Compatibility', category: 'fixed', text: '**Intel Arc / Xe GPU** support (`mesh_rest` DXGI hang protection, `Ubfe` shader lowering, stabilized XeSS Frame Generation teardown).' },
    ],
  },
  {
    id: 'v0.1.6',
    version: '0.1.6',
    group: '0.1',
    entries: [
      { area: 'Launcher & Usability', category: 'improved', text: '**Clean Self-Updater & Build Packaging**: Both `tools/build.ps1` and `updater.rs` now purge retired nested `shader-replace/` files (including `nvidia-od/`) while preserving custom user files and `data/settings.ini`.' },
      { area: 'Graphics, Shaders, Upscaling & Frame Generation', category: 'new', text: '**16-Bit Compute Shader Support**: Updated build-time `dxc` compilation flags (`-enable-16bit-types`) for half-precision compute shaders (`float16_t`).' },
      { area: 'Runtime, CPU, Memory & Storage', category: 'improved', text: '**Ultrawide & Controls**: Keeps **VI-Ultrawide (`v0.1.11`)** HUD scaling alongside PlayStation (`Auto`/`Native`/`SDL3`) routing and customizable minigame/aircraft/screenshot bindings.' },
    ],
  },
  {
    id: 'v0.1.5',
    version: '0.1.5',
    group: '0.1',
    entries: [
      { area: 'Highlights', category: 'new', text: '**Universal Hardware Compatibility**: Full support for **Intel & AMD CPUs** and **NVIDIA, AMD Radeon (RDNA 1–4), and Intel Arc/Xe** graphics cards on DirectX 12 + Resizable BAR.' },
      { area: 'Highlights', category: 'fixed', text: '**Fixed Live Upscaling & Frame Generation (`2x`–`6x` MFG)**: Seamless two-way synchronization between the **Launcher**, the **in-game `F10` menu**, and `settings.ini` for **DLSS, FSR, XeSS, TAAU**, and **2×–6× Frame Generation**.' },
      { area: 'Highlights', category: 'fixed', text: '**Smooth Multitasking, Alt-Tab, Screen-Sharing & Livestreaming**: Eliminated window-focus freezes, `EcoQoS` power-throttling drops, and screen-capture stutters during gameplay.' },
    ],
  },
  {
    id: 'v0.1.4',
    version: '0.1.4',
    group: '0.1',
    entries: [
      { area: 'Launcher (`v0.1.4` + `rc.1`–`rc.5`)', category: 'improved', text: '**Trusted GitLab Mod Integration (`v0.1.4` Final, `mods_repo.rs`)**: Switched **WorldSmith Trainer VI** to `gitlab.com/WorldSmithVI/WorldSmithTrainerVI` with GitLab Releases API v4 parsing and strict ` download verification.' },
      { area: 'Launcher (`v0.1.4` + `rc.1`–`rc.5`)', category: 'new', text: '**Mod Repositories (Downloads & Updates) (`rc.5`, `mods_repo.rs`)**: Added 1-click install, update, toggle, **Remove** (`uninstall_mod`), **Open Mods Folder**, and live per-mod progress bars inside `%APPDATA%\\Zetra\\Launcher\\mods\\` for:' },
      { area: 'Launcher (`v0.1.4` + `rc.1`–`rc.5`)', category: 'improved', text: '**WorldSmith Trainer VI** (`worldsmith.dll` via GitLab Releases)' },
    ],
  },
  {
    id: 'v0.1.3',
    version: '0.1.3',
    group: '0.1',
    entries: [
      { area: 'Launcher (`HyperportLauncher.exe` v0.1.3)', category: 'improved', text: '**Focused DirectX 12 + Resizable BAR Experience:**' },
      { area: 'Launcher (`HyperportLauncher.exe` v0.1.3)', category: 'new', text: 'Standardized on native **DirectX 12 + Resizable BAR (`GPUUploadHeapSupported`)**, removing experimental Vulkan/`vkd3d-proton` complexity and promotion checks.' },
      { area: 'Launcher (`HyperportLauncher.exe` v0.1.3)', category: 'new', text: 'Promoted **Resizable BAR (GPU Upload Heap)** to **Settings → Graphics** and added the live **`DX12 · ReBAR On/Off`** status chip on **Play**.' },
    ],
  },
  {
    id: 'v0.1.2',
    version: '0.1.2',
    group: '0.1',
    entries: [
      { area: 'Launcher (`HyperportLauncher.exe` v0.1.2)', category: 'fixed', text: 'User-triggered **Stop** cleanly clears the crash-recovery marker (`safe-mode.marker`) so subsequent Play runs stay at full VRAM budget and use the precompiled pipeline cache.' },
      { area: 'Launcher (`HyperportLauncher.exe` v0.1.2)', category: 'new', text: 'Updated built-in What\'s New dialog and release channel metadata for `v0.1.2`.' },
      { area: 'Client Runtime (`Hyperport.exe` v0.1.2)', category: 'fixed', text: 'Fixed `LARP_MFG_UNLOCKER=0` / `off` / `false` handling in Streamline so disabled overrides never attempt to `LoadLibraryW` a literal `0` DLL path (`os error 126`).' },
    ],
  },
  {
    id: 'v0.1.1',
    version: '0.1.1',
    group: '0.1',
    entries: [
      { area: 'Launcher', category: 'new', text: 'Unified top-deck windowed UI (`HyperportLauncher.exe`) with independent release versioning (`v0.1.1`) and client runtime versioning (`Hyperport.exe version --json`)' },
      { area: 'Launcher', category: 'improved', text: 'Simultaneous **Latest Stable** and **Latest Test (RC 1–5)** release tracking from `mr-zetra/hyperport`, plus automatic **Tester Build** badge when local builds are ahead' },
      { area: 'Launcher', category: 'new', text: 'Built-in **What\'s New** panel (available both offline and via GitHub Release metadata)' },
    ],
  },
  {
    id: 'v0.1.0',
    version: '0.1.0',
    group: '0.1',
    entries: [
      { area: 'Initial Hyperport Baseline', category: 'new', text: 'Initial clean Windows x64 DirectX 12 translation runtime and launcher foundation powering subsequent Hyperport v0.1.1 -> v0.7.3 milestones.' },
    ],
  },
]
function formatReleaseBulletHtml(raw: string): string {
  return esc(raw)
    .replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>')
    .replace(/`([^`]+)`/g, '<code>$1</code>')
}

function buildRemoteTimelineItem(track: ReleaseTrack, kind: 'stable' | 'rc'): ReleaseTimelineItem {
  const entries: ReleaseNoteEntry[] = []
  for (const s of track.launcherNotes) entries.push({ area: 'Launcher', category: 'improved', text: s })
  for (const s of track.clientNotes) entries.push({ area: 'Client Runtime', category: 'new', text: s })
  for (const s of track.fixes) entries.push({ area: 'Fixes', category: 'fixed', text: s })
  if (!entries.length && track.notes.trim()) {
    entries.push({ area: 'General', category: 'changed', text: track.notes.trim().slice(0, 600) })
  }
  const cleanVer = track.version.replace(/^v/i, '')
  return {
    id: `remote-${kind}-${cleanVer}`,
    version: cleanVer,
    group: cleanVer.split('.').slice(0, 2).join('.') || '0.1',
    latest: true,
    remoteTrack: kind,
    assetUrl: track.assetUrl,
    assetSize: track.assetSize,
    entries,
  }
}

function renderWhatsNew(): string {
  const version = boot?.appVersion || BUILTIN_WHATS_NEW.version
  const clientVer = updateInfo?.clientVersion ?? boot?.clientVersion ?? null
  const chLabel = t('Unified Main Feed')
  const busy = isBusyProcess() || runtimeBusy || updateInstalling

  const activeTrack = updateInfo?.stableRelease || updateInfo?.rcRelease
  const showRemoteUpdate = Boolean(activeTrack?.updateAvailable && activeTrack.assetUrl)

  const timeline: ReleaseTimelineItem[] = []
  if (showRemoteUpdate && activeTrack) {
    timeline.push(buildRemoteTimelineItem(activeTrack, updateInfo?.stableRelease?.updateAvailable ? 'stable' : 'rc'))
  }
  for (const item of RELEASE_TIMELINE) {
    timeline.push(
      timeline.length === 0 ? item : { ...item, latest: timeline.some(tItem => tItem.remoteTrack) ? false : item.latest },
    )
  }

  let selectedIndex = timeline.findIndex(item => item.id === selectedReleaseId)
  if (selectedIndex < 0) {
    selectedIndex = 0
    selectedReleaseId = timeline[0].id
  }
  const selected = timeline[selectedIndex]
  const isInstalled = selected.version === version && !selected.remoteTrack

  const counts: Record<ReleaseFilter, number> = {
    all: selected.entries.length,
    new: selected.entries.filter(e => e.category === 'new').length,
    improved: selected.entries.filter(e => e.category === 'improved').length,
    changed: selected.entries.filter(e => e.category === 'changed').length,
    fixed: selected.entries.filter(e => e.category === 'fixed').length,
  }

  const visibleEntries =
    releaseFilter === 'all' ? selected.entries : selected.entries.filter(e => e.category === releaseFilter)

  const areaOrder: string[] = []
  const byArea = new Map<string, ReleaseNoteEntry[]>()
  for (const entry of visibleEntries) {
    if (!byArea.has(entry.area)) {
      areaOrder.push(entry.area)
      byArea.set(entry.area, [])
    }
    byArea.get(entry.area)!.push(entry)
  }

  const groups: string[] = []
  const byGroup = new Map<string, ReleaseTimelineItem[]>()
  for (const item of timeline) {
    if (!byGroup.has(item.group)) {
      groups.push(item.group)
      byGroup.set(item.group, [])
    }
    byGroup.get(item.group)!.push(item)
  }

  const catLabels: Record<ReleaseCategory, string> = {
    new: t('New'),
    improved: t('Improved'),
    changed: t('Changed'),
    fixed: t('Fixed'),
  }

  const newerItem = selectedIndex > 0 ? timeline[selectedIndex - 1] : null
  const olderItem = selectedIndex + 1 < timeline.length ? timeline[selectedIndex + 1] : null

  return `
    <div class="whatsnew-stack">
      <section class="credits-hero">
        <div>
          <div class="hp-update-ver-row">
            <h2 class="credits-hero-title">Hyperport v${esc(version)}</h2>
          </div>
          <p class="credits-hero-sub">
            ${tx('Client')}: ${esc(clientVer ? `v${clientVer}` : t('Not detected'))} · ${tx('Active channel')}: <strong>${esc(chLabel)}</strong> · ${tx('Saves & shader caches stay preserved across updates')}
          </p>
        </div>
        <div class="wn-track-actions">
          <span class="hp-server-pill is-online"><span class="dot ok"></span><span class="hp-server-badge">MAIN · ALL BUILDS</span></span>
          <button type="button" class="btn sm primary" data-action="check-update"${updateChecking ? ' disabled' : ''}>
            ${icons.refresh}<span>${tx(updateChecking ? 'Checking…' : 'Check Updates')}</span>
          </button>
          <button type="button" class="btn sm" data-action="open-link" data-link="github-releases">${tx('Releases')}</button>
          ${
            showRemoteUpdate && activeTrack?.assetUrl
              ? `<button type="button" class="btn sm primary" data-install-channel="stable"${busy ? ' disabled' : ''}>
                  ${icons.download}<span>${tx('Update & Restart')}</span>
                </button>`
              : ''
          }
        </div>
      </section>

      <div class="rn-shell">
        <aside class="rn-sidebar" aria-label="${tx('Release versions')}">
          ${groups
            .map(group => {
              const items = byGroup.get(group)!
              return `
                <div class="rn-group-head">${esc(group)} · ${tx('{0} releases', items.length)}</div>
                <div class="rn-timeline-list">
                  ${items
                    .map(
                      item => `
                        <button type="button" class="rn-version-btn${item.id === selected.id ? ' is-selected' : ''}" data-rn-version="${esc(item.id)}">
                          <span class="rn-version-dot"></span>
                          <span class="rn-version-main">
                            <span>v${esc(item.version)}</span>
                            ${item.latest ? `<span class="rn-pill-mini">${tx('Latest')}</span>` : ''}
                          </span>
                          <span class="rn-version-count">${item.entries.length}</span>
                        </button>`,
                    )
                    .join('')}
                </div>`
            })
            .join('')}
        </aside>

        <section class="rn-detail" aria-label="${tx('Release notes details')}">
          <div class="rn-detail-head">
            <div class="rn-detail-title-row">
              <h3 class="rn-detail-version">v${esc(selected.version)}</h3>
              ${selected.latest ? `<span class="wn-kind-pill is-rc">${tx('Latest')}</span>` : ''}
              ${isInstalled ? `<span class="wn-kind-pill is-stable">${tx('Installed')}</span>` : ''}
              ${selected.remoteTrack ? `<span class="hp-tester-pill">${tx('Update Available')}</span>` : ''}
            </div>
            <div class="rn-detail-meta">${tx('{0} changes · {1} areas', selected.entries.length, new Set(selected.entries.map(e => e.area)).size)}</div>
          </div>

          <div class="rn-filter-bar" role="group" aria-label="${tx('Filter changes by category')}">
            <button type="button" class="rn-filter-pill" data-rn-filter="all" aria-pressed="${releaseFilter === 'all'}">
              <span>${tx('All')} ${counts.all}</span>
            </button>
            ${(['new', 'improved', 'changed', 'fixed'] as ReleaseCategory[])
              .filter(cat => counts[cat] > 0)
              .map(
                cat => `
                  <button type="button" class="rn-filter-pill" data-rn-filter="${cat}" aria-pressed="${releaseFilter === cat}">
                    <span class="rn-dot ${cat}"></span>
                    <span>${esc(catLabels[cat])} ${counts[cat]}</span>
                  </button>`,
              )
              .join('')}
          </div>

          <div class="rn-area-groups">
            ${
              areaOrder.length
                ? areaOrder
                    .map(area => {
                      const areaItems = byArea.get(area)!
                      return `
                        <div class="rn-area-row">
                          <div class="rn-area-label">${esc(area)}</div>
                          <div class="rn-area-items">
                            ${areaItems
                              .map(
                                entry => `
                                  <div class="rn-change-item">
                                    <span class="rn-change-badge ${entry.category}">
                                      <span class="rn-dot ${entry.category}"></span>
                                      <span>${esc(catLabels[entry.category])}</span>
                                    </span>
                                    <div class="rn-change-desc">${formatReleaseBulletHtml(entry.text)}</div>
                                  </div>`,
                              )
                              .join('')}
                          </div>
                        </div>`
                    })
                    .join('')
                : `<div class="empty-state">${tx('No entries match this filter.')}</div>`
            }
          </div>

          ${
            newerItem || olderItem
              ? `<div class="rn-pager">
                  ${
                    newerItem
                      ? `<button type="button" class="rn-pager-btn" data-rn-version="${esc(newerItem.id)}">
                          <small>${tx('Newer')}</small>
                          <strong>← v${esc(newerItem.version)}</strong>
                        </button>`
                      : '<span></span>'
                  }
                  ${
                    olderItem
                      ? `<button type="button" class="rn-pager-btn next" data-rn-version="${esc(olderItem.id)}">
                          <small>${tx('Older')}</small>
                          <strong>v${esc(olderItem.version)} →</strong>
                        </button>`
                      : ''
                  }
                </div>`
              : ''
          }
        </section>
      </div>
    </div>`
}

function drawUpdateUi(): void {
  const version = boot?.appVersion || BUILTIN_WHATS_NEW.version
  const clientVer = updateInfo?.clientVersion ?? boot?.clientVersion ?? null
  const chipVer = clientVer && clientVer !== version ? `L${version} · C${clientVer}` : `v${version}`
  const anyUpdate = Boolean(
    updateInfo?.updateAvailable || updateInfo?.stableRelease?.updateAvailable || updateInfo?.rcRelease?.updateAvailable,
  )
  const railBtn = el<HTMLButtonElement>('rail-update-btn')
  if (railBtn) {
    railBtn.disabled = updateChecking || updateInstalling
    railBtn.classList.toggle('has-update', anyUpdate)
    if (updateInstalling) {
      railBtn.innerHTML = `<span class="dot live"></span><span class="rail-update-label">${tx('Updating…')}</span>`
    } else if (updateChecking) {
      railBtn.innerHTML = `<span class="rail-update-ver">${esc(chipVer)}</span><span class="rail-update-label">${tx('Checking…')}</span>`
    } else if (updateInfo?.updateAvailable) {
      railBtn.innerHTML = `<span class="dot live"></span><span class="rail-update-label">${tx('Update v{0}', updateInfo.latestVersion)}</span>`
      railBtn.title = t('HYPERPORT v{0} is available — click to inspect & install', updateInfo.latestVersion)
    } else if (anyUpdate) {
      const availVer = updateInfo?.rcRelease?.updateAvailable
        ? updateInfo.rcRelease.version
        : updateInfo?.stableRelease?.version ?? ''
      railBtn.innerHTML = `<span class="dot live"></span><span class="rail-update-label">${tx('Update v{0}', availVer)}</span>`
      railBtn.title = t('HYPERPORT v{0} is available — click to inspect & install', availVer)
    } else {
      railBtn.innerHTML = `<span class="rail-update-ver">${esc(chipVer)}</span><span class="rail-update-label">${tx('Check updates')}</span>`
      railBtn.title = t('HYPERPORT ({0}) — check for updates on GitHub (mr-zetra/hyperport)', chipVer)
    }
  }

  const wnDot = el('nav-dot-whatsnew')
  if (wnDot) wnDot.hidden = !anyUpdate

  // Keep banner strictly for active download/install progress — What's New lives in its own panel and never pops up.
  const banner = el('update-banner')
  if (!banner) return
  banner.hidden = !updateInstalling
  if (!updateInstalling) return

  const p = updateProgress
  const msg = p?.message ? backendText(p.message) : t('Preparing update…')
  const hasTotal = p?.total != null && p.total > 0
  const pct = hasTotal ? Math.min(100, Math.round((p!.bytes / p!.total!) * 100)) : null
  const detail =
    p?.stage === 'downloading' && hasTotal
      ? `${formatBytes(p.bytes)} / ${formatBytes(p.total!)} (${pct}%)`
      : p?.stage === 'downloading' && p.bytes > 0
        ? formatBytes(p.bytes)
        : ''
  banner.innerHTML = `
    <div class="update-banner-head">
      <div class="update-banner-copy">
        <strong>${esc(msg)}</strong>
        ${detail ? `<small>${esc(detail)}</small>` : ''}
      </div>
    </div>
    <div class="update-banner-track${pct == null ? ' indeterminate' : ''}">
      <div class="update-banner-fill" style="width:${pct ?? 35}%"></div>
    </div>`
}

async function checkForUpdates(manual: boolean): Promise<void> {
  if (updateChecking || updateInstalling) return
  updateChecking = true
  drawUpdateUi()
  try {
    const info = await invoke<UpdateInfo>('check_update', {
      channel: config.updateChannel || 'stable',
      larpExe: config.paths.larpExe || null,
      serverEnv: config.serverEnv || 'main',
      serverUrl: config.serverUrl || null,
    })
    updateInfo = info
    if (manual) {
      selectTab('WhatsNew')
      if (!info.updateAvailable && !info.stableRelease?.updateAvailable && !info.rcRelease?.updateAvailable) {
        setNotice(t('HYPERPORT v{0} is up to date.', info.currentVersion))
      }
    } else if (info.updateAvailable && info.assetUrl && !updateDismissed && !isBusyProcess() && !runtimeBusy && !updateInstalling) {
      void installUpdate()
    }
  } catch (error) {
    if (manual) setNotice(error, true)
  } finally {
    updateChecking = false
    drawUpdateUi()
    if (tab === 'WhatsNew') renderPane()
    if (tab === 'Settings' && settingsTab === 'game') drawSettingsTabContent()
  }
}

async function installUpdate(channelOverride?: UpdateChannel): Promise<void> {
  if (updateInstalling) return
  if (isBusyProcess()) {
    setNotice(t('Stop HYPERPORT before installing an update.'), true)
    return
  }
  if (runtimeBusy) {
    setNotice(t('Wait for runtime installation to finish before updating.'), true)
    return
  }
  updateInstalling = true
  updateDismissed = false
  updateProgress = { stage: 'checking', message: 'Starting update…', bytes: 0, total: null }
  updateChrome()
  try {
    await invoke<UpdateInfo>('install_update', {
      larpExe: config.paths.larpExe,
      channel: channelOverride ?? config.updateChannel ?? 'stable',
      serverEnv: config.serverEnv || 'main',
      serverUrl: config.serverUrl || null,
    })
  } catch (error) {
    updateInstalling = false
    updateProgress = undefined
    setNotice(error, true)
    updateChrome()
  }
}

/* ============================================================================
 * Event Delegation & Keyboard Navigation
 * ============================================================================ */

function wireEvents(): void {
  app.addEventListener('click', async event => {
    const target = event.target as HTMLElement

    if (target.id === 'drawer-backdrop') {
      setPaletteOpen(false)
      return
    }

    const button = target.closest<HTMLButtonElement>('button')
    if (!button) return

    try {
      if (button.dataset.uiScale) {
        writeUiScale(button.dataset.uiScale)
        for (const b of document.querySelectorAll<HTMLButtonElement>('[data-ui-scale]')) {
          b.setAttribute('aria-pressed', String(b.dataset.uiScale === button.dataset.uiScale))
        }
        await applyUiScale()
        return
      } else if (button.dataset.kbCancel) {
        capturingBind = null
        drawSettingsTabContent()
        return
      } else if (button.dataset.kbBindEsc) {
        commitCapturedKey('Esc')
        return
      } else if (button.dataset.kbCapture) {
        const action = button.dataset.kbCapture
        const index = button.dataset.kbIndex !== undefined ? Number.parseInt(button.dataset.kbIndex, 10) : null
        capturingBind = { action, index: Number.isNaN(index as number) ? null : index }
        drawSettingsTabContent()
        return
      } else if (button.dataset.kbRemove && button.dataset.kbIndex !== undefined && bindingsState) {
        const action = button.dataset.kbRemove
        const idx = Number.parseInt(button.dataset.kbIndex, 10)
        const list = [...(bindingsState.keys[action] ?? [])]
        if (idx >= 0 && idx < list.length) {
          list.splice(idx, 1)
          bindingsState.keys[action] = list
          drawSettingsTabContent()
          void persistBindings(t('Keybind removed'))
        }
        return
      } else if (button.dataset.kbSprint && bindingsState) {
        bindingsState.sprintMode = button.dataset.kbSprint as SprintMode
        drawSettingsTabContent()
        void persistBindings(t('Sprint mode saved'))
        return
      } else if (button.dataset.kbPrompts && bindingsState) {
        bindingsState.prompts = button.dataset.kbPrompts as PromptStyle
        drawSettingsTabContent()
        void persistBindings(t('Button prompts saved'))
        return
      } else if (button.dataset.kbAutocenter && bindingsState) {
        bindingsState.vehicleAutoCenter = button.dataset.kbAutocenter as AutoCenterMode
        drawSettingsTabContent()
        void persistBindings(t('Vehicle auto-center saved'))
        return
      } else if (button.dataset.shaderPrep) {
        const mode = button.dataset.shaderPrep
        if (mode === 'full' || mode === 'balanced' || mode === 'fast') {
          config.launch.shaderPrepMode = mode
          for (const b of document.querySelectorAll<HTMLButtonElement>('[data-shader-prep]')) {
            b.setAttribute('aria-pressed', String(b.dataset.shaderPrep === mode))
          }
          await saveConfig(t('Shader prep mode: {0}', mode))
        }
        return
      } else if (button.dataset.installPrev) {
        const tag = button.dataset.installPrev
        if (!isBusyProcess() && !runtimeBusy && !updateInstalling) {
          updateInstalling = true
          updateDismissed = false
          updateProgress = { stage: 'checking', message: `Installing ${tag}…`, bytes: 0, total: null }
          updateChrome()
          try {
            await invoke<UpdateInfo>('install_previous_release', { larpExe: config.paths.larpExe, tag })
          } catch (error) {
            updateInstalling = false
            updateProgress = undefined
            setNotice(error, true)
            updateChrome()
          }
        }
        return
      } else if (button.dataset.heapPreset) {
        const mode = button.dataset.heapPreset
        if (mode === '1024' || mode === '2048' || mode === 'auto') {
          applyHeapPreset(mode)
        }
      } else if (button.dataset.installChannel) {
        const ch = button.dataset.installChannel === 'rc' ? 'rc' : 'stable'
        await installUpdate(ch)
        return
      } else if (button.dataset.updateChannel) {
        config.updateChannel = 'stable'
        await saveConfig(t('Unified Main Feed'))
        if (tab === 'WhatsNew') renderPane()
        if (tab === 'Settings' && settingsTab === 'game') drawSettingsTabContent()
        void checkForUpdates(false)
      } else if (button.dataset.rnVersion) {
        selectedReleaseId = button.dataset.rnVersion
        releaseFilter = 'all'
        if (tab === 'WhatsNew') renderPane()
      } else if (button.dataset.rnFilter) {
        const nextFilter = button.dataset.rnFilter as ReleaseFilter
        if (nextFilter === 'all' || nextFilter === 'new' || nextFilter === 'improved' || nextFilter === 'changed' || nextFilter === 'fixed') {
          releaseFilter = nextFilter
          if (tab === 'WhatsNew') renderPane()
        }
      } else if (button.dataset.creditsView) {
        creditsSubTab = button.dataset.creditsView === 'licenses' ? 'licenses' : 'credits'
        if (tab === 'Credits') {
          if (creditsSubTab === 'credits' && githubStats === null && !githubStatsLoading) {
            void refreshGithubStats(false)
          }
          renderPane()
        }
      } else if (button.dataset.jumpSettings) {
        capturingBind = null
        settingsTab = button.dataset.jumpSettings as SettingsTab
        selectTab('Settings')
      } else if (button.dataset.tab) {
        capturingBind = null
        launcherAudio.play('tab')
        selectTab(button.dataset.tab as Tab)
      } else if (button.dataset.settingsTab) {
        capturingBind = null
        launcherAudio.play('tab')
        settingsTab = button.dataset.settingsTab as SettingsTab
        drawSettingsTabContent()
        const canvas = el('canvas')
        if (canvas) canvas.scrollTop = 0
      } else if (button.dataset.action) {
        await runAction(button.dataset.action, button)
      } else if (button.dataset.pick) {
        await pickPath(button.dataset.pick as keyof Paths | 'mfgUnlocker')
      } else if (button.dataset.clearPath) {
        await changePath(button.dataset.clearPath as keyof Paths | 'mfgUnlocker', '')
      } else if (button.dataset.process) {
        await launchProcess(button.dataset.process as ProcessKind)
      } else if (button.dataset.updateRuntimeId && button.dataset.updateRuntimeUrl) {
        await installLatestRuntime(
          button.dataset.updateRuntimeId,
          button.dataset.updateRuntimeVer ?? '',
          button.dataset.updateRuntimeUrl,
        )
      } else if (button.dataset.runtime) {
        await runRuntimeAction(button.dataset.runtime, button.dataset.package)
      } else if (button.dataset.openRuntimeFolder !== undefined) {
        await openRuntimeFolderDialog(button.dataset.openRuntimeFolder)
      } else if (button.dataset.segKind && button.dataset.segKey && button.dataset.segValue !== undefined) {
        const kind = button.dataset.segKind
        const key = button.dataset.segKey
        const val = button.dataset.segValue
        if (kind === 'setting') {
          saveTitleSetting(key, val)
          if (key === 'resizableBar') {
    updateFactsBar()
  }
  refreshSettingsViewPreservingFocus()
        } else {
          setLaunchOptionValue(key as keyof LaunchOptions, val)
        }
      } else if (button.dataset.revertKind && button.dataset.revertKey) {
        const kind = button.dataset.revertKind
        const key = button.dataset.revertKey
        if (kind === 'setting') {
          saveTitleSetting(key, 'default')
          if (key === 'resizableBar') {
    updateFactsBar()
  }
  refreshSettingsViewPreservingFocus()
        } else if (key === 'mfgUnlocker') {
          await changePath('mfgUnlocker', '')
        } else {
          const defVal = boot.defaultLaunch[key as keyof LaunchOptions]
          setLaunchOptionValue(key as keyof LaunchOptions, defVal)
        }
      } else if (button.dataset.logFilter) {
        logFilter = button.dataset.logFilter as LogFilter
        for (const b of document.querySelectorAll<HTMLButtonElement>('[data-log-filter]')) {
          b.setAttribute('aria-pressed', String(b.dataset.logFilter === logFilter))
        }
        appendConsoleLines(logLines, true)
      } else if (button.dataset.serverEnv) {
        config.serverEnv = 'main'
        config.updateChannel = 'stable'
        await saveConfig(t('Main Server'))
        updateServerTopbarPill()
        drawSettingsTabContent()
        void refreshServerOverview()
        void checkForUpdates(false)
      } else if (button.dataset.preset) {
        const nextPreset = button.dataset.preset as PresetId
        config.theme = buildThemeForPreset(nextPreset)
        config.serverEnv = 'main'
        config.updateChannel = 'stable'
        syncLauncherAudio()
        applyThemeToDocument(config.theme)
        drawPaletteDrawer()
        updatePaletteTrigger()
        launcherAudio.play('save')
        await saveConfig()
      }
    } catch (error) {
      setNotice(error, true)
    }
  })

  app.addEventListener('change', event => {
    const target = event.target as HTMLInputElement | HTMLSelectElement
    if (target.dataset.launcherLanguage) {
      void changeLanguage(target.value).catch(error => setNotice(error, true))
    } else if (target.dataset.path) {
      void changePath(target.dataset.path as keyof Paths | 'mfgUnlocker', target.value.trim())
    } else if (target.dataset.setting) {
      saveTitleSetting(target.dataset.setting, target.value)
      refreshSettingsViewPreservingFocus()
    } else if (target.dataset.option) {
      handleLaunchInput(target, target.dataset.option as keyof LaunchOptions)
    } else if (target.hasAttribute('data-discord-app-id')) {
      config.launch.discordAppId = target.value.trim()
      void saveConfig(t('Discord Application ID updated')).catch(() => undefined)
      void invoke<DiscordStatus>('sync_discord_presence', {
        enabled: !!config.launch.discordRpc,
        appId: config.launch.discordAppId,
        playing: !!process?.active && process.kind === 'play',
      })
        .then(s => {
          discordRpcStatus = s
          if (tab === 'Settings' && settingsTab === 'game') drawSettingsTabContent()
        })
        .catch(() => undefined)
    } else if (target.hasAttribute('data-telemetry-opt-in')) {
      config.telemetryOptIn = (target as HTMLInputElement).checked
      void saveConfig(t('Server telemetry updated')).catch(() => undefined)
      void refreshServerOverview()
    } else if (target.hasAttribute('data-server-url')) {
      config.serverUrl = target.value.trim() || 'https://hyperport-server.zetrax472.workers.dev'
      void saveConfig(t('Hyperport Server URL updated')).catch(() => undefined)
      void refreshServerOverview()
    } else if (target.dataset.kbBool && bindingsState) {
      const key = target.dataset.kbBool as
        | 'nativeAim'
        | 'invertY'
        | 'menuMouse'
        | 'keyboardDriving'
        | 'nativeActions'
        | 'wheelWeaponSwitch'
      bindingsState[key] = (target as HTMLInputElement).checked
      void persistBindings(t('Saved'))
    } else if (target.dataset.kbNum && bindingsState) {
      const key = target.dataset.kbNum as 'aimSensitivity' | 'sensitivity'
      const parsed = Number.parseFloat(target.value)
      if (Number.isFinite(parsed) && parsed > 0) {
        bindingsState[key] =
          key === 'aimSensitivity'
            ? Math.min(0.05, Math.max(0.00005, parsed))
            : Math.min(5, Math.max(0.005, parsed))
        drawSettingsTabContent()
        void persistBindings(t('Sensitivity saved'))
      } else {
        target.value = String(bindingsState[key])
      }
    } else if (target.id === 'audio-vol-slider') {
      const pct = Number.parseFloat(target.value)
      if (Number.isFinite(pct)) {
        const vol = Math.max(0, Math.min(1, pct / 100))
        config.audioVolume = vol
        launcherAudio.configure({ volume: vol })
        launcherAudio.play('save')
        void saveConfig(t('Launcher volume updated')).catch(() => undefined)
      }
    } else if (target.id === 'audio-preset-select') {
      const preset = (target.value === 'obsidian' || target.value === 'pulse' ? target.value : 'emerald') as MusicPreset
      config.musicPreset = preset
      config.musicEnabled = true
      const musicBtn = el('audio-music-btn')
      if (musicBtn) musicBtn.setAttribute('aria-pressed', 'true')
      launcherAudio.previewPreset(preset)
      void saveConfig(t('Ambient preset updated')).catch(() => undefined)
    } else if (target.dataset.swatchHex) {
      const token = target.dataset.swatchHex
      if (!isValidHex(target.value)) {
        const resolved = resolveEffectiveTokens(config.theme)
        target.value = resolved[token]
        target.removeAttribute('aria-invalid')
      }
    }
  })

  app.addEventListener('input', event => {
    const target = event.target as HTMLInputElement

    if (target.id === 'audio-vol-slider') {
      const pct = Number.parseFloat(target.value)
      if (Number.isFinite(pct)) {
        const vol = Math.max(0, Math.min(1, pct / 100))
        config.audioVolume = vol
        launcherAudio.configure({ volume: vol })
        launcherAudio.play('slider')
      }
    } else if (target.dataset.reportField === 'title') {
      reportDraftTitle = target.value
    } else if (target.dataset.reportField === 'desc') {
      reportDraftDesc = (target as unknown as HTMLTextAreaElement).value
    } else if (target.id === 'console-search') {
      logSearch = target.value
      appendConsoleLines(logLines, true)
    } else if (target.id === 'setting-search') {
      if (!search.trim()) untestedOpen = !!el<HTMLDetailsElement>('advanced-disclosure')?.open
      search = target.value
      const caret = target.selectionStart
      drawSettingsTabContent()
      const nextInp = el<HTMLInputElement>('setting-search')
      if (nextInp) {
        nextInp.focus()
        if (caret != null) nextInp.setSelectionRange(caret, caret)
      }
    } else if (target.dataset.slider) {
      const key = target.dataset.slider
      const idx = Number.parseInt(target.value, 10)
      if (key === 'upscaler_sharpening') {
        const steps = ['off', '0.1', '0.2', '0.3', '0.4', '0.5', '0.6', '0.7', '0.8', '0.9', '1']
        saveTitleSetting(key, steps[idx] ?? 'default', undefined, 180)
        syncSliderInPlace(key)
      } else if (hdrSliderFields.includes(key)) {
        saveTitleSetting(key, fovSetting(definitions.get(key)?.choices ?? [], idx), undefined, 180)
        syncSliderInPlace(key)
      } else if (key === 'gamma') {
        saveTitleSetting(key, String(idx), undefined, 180)
        syncSliderInPlace(key)
      }
    } else if (target.dataset.kbRange && bindingsState) {
      const key = target.dataset.kbRange as 'aimSensitivity' | 'sensitivity'
      const parsed = Number.parseFloat(target.value)
      if (Number.isFinite(parsed) && parsed > 0) {
        bindingsState[key] = parsed
        const min = Number.parseFloat(target.min)
        const max = Number.parseFloat(target.max)
        const pct = Math.max(0, Math.min(100, ((parsed - min) / (max - min)) * 100))
        target.style.setProperty('--fill', `${pct}%`)
        const numInput = document.querySelector<HTMLInputElement>(`input[data-kb-num="${key}"]`)
        if (numInput) numInput.value = String(parsed)
        scheduleBindingsSave(t('Sensitivity saved'))
      }
    } else if (target.dataset.swatchPicker) {
      const key = target.dataset.swatchPicker
      const isCore = CORE_TOKEN_KEYS.includes(key as (typeof CORE_TOKEN_KEYS)[number])
      applyTokenColorChange(key, target.value, isCore)
    } else if (target.hasAttribute('data-telemetry-opt-in')) {
      config.telemetryOptIn = (target as HTMLInputElement).checked
      void saveConfig(t('Server telemetry updated')).catch(() => undefined)
      void refreshServerOverview()
    } else if (target.hasAttribute('data-server-url')) {
      config.serverUrl = target.value.trim() || 'https://hyperport-server.zetrax472.workers.dev'
      void saveConfig(t('Hyperport Server URL updated')).catch(() => undefined)
      void refreshServerOverview()
    } else if (target.dataset.kbBool && bindingsState) {
      const key = target.dataset.kbBool as
        | 'nativeAim'
        | 'invertY'
        | 'menuMouse'
        | 'keyboardDriving'
        | 'nativeActions'
        | 'wheelWeaponSwitch'
      bindingsState[key] = (target as HTMLInputElement).checked
      void persistBindings(t('Saved'))
    } else if (target.dataset.kbNum && bindingsState) {
      const key = target.dataset.kbNum as 'aimSensitivity' | 'sensitivity'
      const parsed = Number.parseFloat(target.value)
      if (Number.isFinite(parsed) && parsed > 0) {
        bindingsState[key] =
          key === 'aimSensitivity'
            ? Math.min(0.05, Math.max(0.00005, parsed))
            : Math.min(5, Math.max(0.005, parsed))
        drawSettingsTabContent()
        void persistBindings(t('Sensitivity saved'))
      } else {
        target.value = String(bindingsState[key])
      }
    } else if (target.id === 'audio-vol-slider') {
      // Handled on 'change' to avoid spamming disk writes while dragging
    } else if (target.dataset.swatchHex) {
      const key = target.dataset.swatchHex
      if (isValidHex(target.value)) {
        const isCore = CORE_TOKEN_KEYS.includes(key as (typeof CORE_TOKEN_KEYS)[number])
        applyTokenColorChange(key, target.value, isCore)
      } else {
        target.setAttribute('aria-invalid', 'true')
      }
    }
  })

  app.addEventListener(
    'toggle',
    event => {
      const target = event.target as HTMLElement
      if (target.id === 'palette-tokens-disclosure') {
        tokensOpen = (target as HTMLDetailsElement).open
      } else if (target.id === 'advanced-disclosure') {
        untestedOpen = (target as HTMLDetailsElement).open
      } else if (target.id === 'kb-look-disclosure') {
        lookKeysOpen = (target as HTMLDetailsElement).open
      }
    },
    true,
  )

  document.addEventListener(
    'keydown',
    event => {
      if (capturingBind) {
        event.preventDefault()
        event.stopPropagation()
        if (event.key === 'Escape') {
          capturingBind = null
          drawSettingsTabContent()
          return
        }
        const token = domKeyToToken(event)
        if (token) commitCapturedKey(token)
        return
      }
      if (event.key === 'F11') {
        event.preventDefault()
        void (async () => {
          try {
            const win = getCurrentWindow()
            await win.setFullscreen(!(await win.isFullscreen()))
            await syncWindowMaxState()
          } catch {
            // Ignore outside Tauri window context
          }
        })()
        return
      }
      if (event.key === 'Escape' && paletteOpen) {
        event.preventDefault()
        setPaletteOpen(false)
        return
      }

    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault()
      settingsTab = 'advanced'
      if (tab !== 'Settings') selectTab('Settings')
      else drawSettingsTabContent()
      el<HTMLInputElement>('setting-search')?.focus()
      return
    }

    if (!(event.target instanceof HTMLElement) || !event.target.closest('.rail-nav[role="tablist"]')) return
    const tabIds = TABS.map(t => t.id)
    const index = tabIds.indexOf(tab)
    switch (event.key) {
      case 'ArrowUp':
      case 'ArrowLeft':
        selectTab(tabIds[(index + tabIds.length - 1) % tabIds.length], true)
        break
      case 'ArrowDown':
      case 'ArrowRight':
        selectTab(tabIds[(index + 1) % tabIds.length], true)
        break
      case 'Home':
        selectTab(tabIds[0], true)
        break
      case 'End':
        selectTab(tabIds[tabIds.length - 1], true)
        break
      default:
        return
    }
    event.preventDefault()
  }, true)

  document.addEventListener(
    'mousedown',
    event => {
      if (!capturingBind) return
      const target = event.target as HTMLElement | null
      if (target?.closest('[data-kb-cancel], [data-kb-bind-esc]')) return
      event.preventDefault()
      event.stopPropagation()
      const token = mouseButtonToToken(event.button)
      if (token) commitCapturedKey(token)
    },
    true,
  )

  document.addEventListener(
    'contextmenu',
    event => {
      if (capturingBind) {
        event.preventDefault()
      }
    },
    true,
  )

  document.addEventListener(
    'wheel',
    event => {
      if (!capturingBind || event.deltaY === 0) return
      event.preventDefault()
      event.stopPropagation()
      commitCapturedKey(event.deltaY < 0 ? 'WheelUp' : 'WheelDown')
    },
    { capture: true, passive: false },
  )

  window.addEventListener('focus', () => {
    void refreshSettings()
    if (tab === 'Settings' && settingsTab === 'keybinds' && !capturingBind && !bindingsSaveTimer) {
      void refreshBindings()
    }
  })

  document.addEventListener('visibilitychange', () => {
    if (!document.hidden && (tab === 'Settings' || tab === 'Play')) {
      void refreshSettings()
      if (tab === 'Settings' && settingsTab === 'keybinds' && !capturingBind && !bindingsSaveTimer) {
        void refreshBindings()
      }
    }
  })

  let lastBackgroundPoll = 0
  window.setInterval(() => {
    if (document.hidden || (tab !== 'Settings' && tab !== 'Play')) return
    const now = Date.now()
    const interval = process?.active ? 2000 : 1000
    if (now - lastBackgroundPoll < interval) return
    lastBackgroundPoll = now
    void refreshSettings()
  }, 1000)

  window.setInterval(() => {
    if (document.hidden || !process?.active || !telemetry.startedAt) return
    updateTopbarLiveChip()
    updateHeroLiveReadout()
    updateShaderDrawer()
    const statusText = el('rail-status-text')
    if (statusText && process.kind === 'play') {
      statusText.textContent = t('Running · {0}', formatDuration(Date.now() - telemetry.startedAt))
    }
  }, 1000)
}

/* ============================================================================
 * Shell Bootstrap
 * ============================================================================ */

/* ============================================================================
 * UI Scale: the whole page zooms with the window (like a console launcher), so a
 * maximized window on a big screen gets bigger type and controls instead of empty
 * space. Design size 1040x700 = 100 %. A fixed scale can be picked in Appearance.
 * ============================================================================ */

const UI_SCALE_KEY = 'hyperport.uiScale'
const UI_SCALE_CHOICES: [string, string][] = [
  ['auto', 'Auto'],
  ['0.9', '90%'],
  ['1', '100%'],
  ['1.15', '115%'],
  ['1.3', '130%'],
]
let appliedZoom = 0

function readUiScale(): string {
  try {
    const value = localStorage.getItem(UI_SCALE_KEY)
    return value && UI_SCALE_CHOICES.some(([v]) => v === value) ? value : 'auto'
  } catch {
    return 'auto'
  }
}

function writeUiScale(value: string): void {
  try {
    localStorage.setItem(UI_SCALE_KEY, value)
  } catch {
    // storage unavailable: the choice lasts for this session only
  }
}

async function autoUiZoom(): Promise<number> {
  try {
    const win = getCurrentWindow()
    const [size, factor] = await Promise.all([win.innerSize(), win.scaleFactor()])
    const fit = Math.min(size.width / factor / 1040, size.height / factor / 700)
    return Math.min(1.5, Math.max(0.85, Math.round(fit * 20) / 20))
  } catch {
    return 1
  }
}

async function applyUiScale(): Promise<void> {
  const pref = readUiScale()
  const zoom = pref === 'auto' ? await autoUiZoom() : Number(pref)
  if (!Number.isFinite(zoom) || Math.abs(zoom - appliedZoom) < 0.001) return
  appliedZoom = zoom
  try {
    await getCurrentWebview().setZoom(zoom)
  } catch {
    // outside Tauri (vite dev in a browser): CSS zoom is close enough
    document.documentElement.style.zoom = String(zoom)
  }
}

function renderUiScaleControl(): string {
  const current = readUiScale()
  return `<div class="segmented" role="radiogroup" aria-label="${tx('Interface size')}">${UI_SCALE_CHOICES.map(
    ([value, label]) =>
      `<button type="button" class="seg-btn" data-ui-scale="${value}" aria-pressed="${value === current}">${tx(label)}</button>`,
  ).join('')}</div>`
}

async function syncWindowMaxState(): Promise<void> {
  try {
    const win = getCurrentWindow()
    const [maximized, fullscreen] = await Promise.all([win.isMaximized(), win.isFullscreen()])
    const frame = el('app-frame')
    if (frame) {
      frame.classList.toggle('is-maximized', maximized)
      frame.classList.toggle('is-fullscreen', fullscreen)
    }
    const fsBtn = el<HTMLButtonElement>('win-fs-btn')
    if (fsBtn) {
      fsBtn.setAttribute('aria-pressed', String(fullscreen))
      fsBtn.setAttribute('aria-label', fullscreen ? t('Exit Fullscreen') : t('Toggle Fullscreen'))
      fsBtn.title = fullscreen ? t('Exit Fullscreen (F11)') : t('Fullscreen (F11)')
    }
    const btn = el<HTMLButtonElement>('win-max-btn')
    if (btn) {
      btn.innerHTML = maximized ? icons.winRestore : icons.winMax
      btn.setAttribute('aria-label', maximized ? t('Restore window') : t('Maximize window'))
      btn.title = maximized ? t('Restore') : t('Maximize')
    }
  } catch {
    // Ignore when running outside Tauri window context
  }
}

function mountShell(): void {
  const version = boot?.appVersion || BUILTIN_WHATS_NEW.version
  app.innerHTML = `
    <div class="hp-frame" id="app-frame">
      <header class="hp-header" data-tauri-drag-region>
        <div class="hp-brand" data-tauri-drag-region>
          <img class="hp-brand-logo" src="${hyperportLogo}" alt="Hyperport" data-tauri-drag-region>
          <div class="hp-brand-text" data-tauri-drag-region>
            <span class="hp-brand-title" data-tauri-drag-region>Hyperport</span>
            <span class="hp-brand-sub" data-tauri-drag-region>${tx('by Zetra')}</span>
          </div>
        </div>
        <div class="hp-header-actions">
          <div class="hp-audio-dock" aria-label="${tx('Launcher audio controls')}">
            <button type="button" class="hp-audio-btn" id="audio-sfx-btn" data-action="toggle-sfx" aria-pressed="${config?.sfxEnabled !== false}" title="${tx('Toggle UI sound effects')}">${tx('SFX')}</button>
            <button type="button" class="hp-audio-btn" id="audio-music-btn" data-action="toggle-music" aria-pressed="${Boolean(config?.musicEnabled)}" title="${tx('Toggle ambient background music')}">${tx('Music')}</button>
            <select class="hp-audio-preset" id="audio-preset-select" title="${tx('Ambient soundscape preset')}" aria-label="${tx('Ambient soundscape preset')}">
              <option value="emerald"${(config?.musicPreset ?? 'emerald') === 'emerald' ? ' selected' : ''}>Emerald</option>
              <option value="obsidian"${config?.musicPreset === 'obsidian' ? ' selected' : ''}>Obsidian</option>
              <option value="pulse"${config?.musicPreset === 'pulse' ? ' selected' : ''}>Pulse</option>
            </select>
            <input type="range" class="hp-audio-vol" id="audio-vol-slider" min="0" max="100" value="${Math.round((config?.audioVolume ?? 0.55) * 100)}" title="${tx('Launcher audio volume')}" aria-label="${tx('Launcher audio volume')}">
          </div>
          <button type="button" class="hp-server-pill is-online" id="topbar-server-btn" data-action="sync-server" title="${tx('Unified Main Server — Click to sync')}">
            <span class="dot ${serverOverview?.online ? 'ok' : 'hollow'}"></span>
            <span class="hp-server-badge" id="topbar-server-badge">MAIN</span>
            <span class="hp-server-players" id="topbar-server-players">${serverOverview?.online ? tx('{0} online', serverOverview.playersOnline) : tx('Offline')}</span>
          </button>
          <button type="button" class="hp-header-pill" data-action="whats-new" title="${tx("Open What's New & Updates panel")}">
            ${icons.whatsNew}<span>${tx("What's New")}</span>
          </button>
          <button type="button" class="hp-update-chip" id="rail-update-btn" data-action="check-update" title="${tx('Check for updates on Main Server, GitHub & GTAHub')}">
            <span class="rail-update-ver">v${esc(version)}</span>
            <span class="rail-update-label">${tx('Check updates')}</span>
          </button>
          <div class="hp-win-controls" aria-label="${tx('Window controls')}">
            <button type="button" class="win-btn" data-action="win-min" title="${tx('Minimize')}" aria-label="${tx('Minimize window')}">${icons.winMin}</button>
            <button type="button" class="win-btn" id="win-fs-btn" data-action="win-fullscreen" title="${tx('Fullscreen (F11)')}" aria-label="${tx('Toggle Fullscreen')}">${icons.winFullscreen}</button>
            <button type="button" class="win-btn" id="win-max-btn" data-action="win-max" title="${tx('Maximize')}" aria-label="${tx('Maximize window')}">${icons.winMax}</button>
            <button type="button" class="win-btn close" data-action="win-close" title="${tx('Close')}" aria-label="${tx('Close window')}">${icons.winClose}</button>
          </div>
        </div>
      </header>

      <div class="hp-body">
        <aside class="hp-sidebar">
          <nav class="hp-nav-group" role="tablist" aria-orientation="vertical" aria-label="${tx('Primary views')}">
            <span class="hp-nav-label">${tx('Command Center')}</span>
            ${TABS.map(
              item => `
              <button type="button" class="hp-nav-item" id="tab-${item.id}" role="tab"
                data-tab="${item.id}" aria-controls="pane" aria-selected="${item.id === tab}">
                ${item.icon}
                <span>${tx(item.label)}</span>
                ${item.id === 'Runtimes' ? '<span class="nav-pill" id="nav-badge-runtimes" hidden>0</span>' : ''}
                ${item.id === 'Setup' ? '<span class="nav-pill" id="nav-badge-setup" hidden>0</span>' : ''}
                ${item.id === 'Console' ? '<span class="dot live" id="nav-dot-console" hidden></span>' : ''}
                ${item.id === 'WhatsNew' ? '<span class="dot live" id="nav-dot-whatsnew" hidden></span>' : ''}
              </button>`,
            ).join('')}
          </nav>

          <div class="hp-community-dock" aria-label="${tx('Support & Community')}">
            <button type="button" class="hp-support-btn" data-action="open-upi-modal">
              ${icons.upi}<span>${tx('Support Zetra')}</span>
            </button>
            <div class="hp-social-grid">
              <button type="button" class="hp-social-btn" data-action="open-link" data-link="github">${icons.github}<span>GitHub</span></button>
              <button type="button" class="hp-social-btn" data-action="open-link" data-link="youtube">${icons.youtube}<span>YouTube</span></button>
              <button type="button" class="hp-social-btn" data-action="open-link" data-link="discord">${icons.discord}<span>Discord</span></button>
              <button type="button" class="hp-social-btn" data-action="open-link" data-link="fluxer">${icons.fluxer}<span>Fluxer</span></button>
            </div>
          </div>
        </aside>

        <div class="hp-workspace">
          <main class="canvas" id="canvas">
            <div class="canvas-inner">
              <header class="hp-page-head">
                <div>
                  <h1 class="page-title" id="topbar-title">${tx('Play')}</h1>
                  <p class="page-meta" id="topbar-meta"></p>
                </div>
              </header>
              <div class="update-banner" id="update-banner" role="region" aria-label="${tx('HYPERPORT update')}" hidden></div>
              <div class="notice" id="notice" role="status" hidden></div>
              <div id="pane" role="tabpanel"></div>
            </div>
          </main>
        </div>
      </div>

      <footer class="actionbar">
        <button type="button" class="foot-status" data-action="rail-status" title="${tx('Show details')}">
          <span class="dot" id="rail-status-dot"></span>
          <span class="rail-status-text" id="rail-status-text" aria-live="polite">${tx('Initializing…')}</span>
          <span class="live-chip" id="topbar-live-chip" hidden>
            <span class="dot live"></span>
            <span class="live-chip-label" id="topbar-live-label"></span>
          </span>
        </button>
        <button type="button" class="btn text" data-process="shaders" title="${tx('Translate and cache shaders independently with Hyperport.exe')}">
          ${icons.shaders}<span>${tx('Prepare Shaders')}</span>
        </button>
        <button type="button" class="btn primary btn-launch" id="topbar-launch" data-action="topbar-launch">
          ${icons.play}<span>${tx('Play')}</span>
        </button>
      </footer>
    </div>

    <div class="drawer-backdrop" id="drawer-backdrop"></div>
    <div id="report-modal-host"></div>
    <div id="upi-modal-host"></div>
    <aside class="palette-drawer" id="palette-drawer" role="dialog" aria-label="${tx('Palette Studio')}" aria-hidden="true">
      <div class="drawer-head">
        <span class="drawer-head-title">${icons.palette}<span>${tx('Palette Studio')}</span></span>
        <button type="button" class="btn sm icon-only ghost" data-action="close-palette" aria-label="${tx('Close Palette Studio')}">${icons.close}</button>
      </div>
      <div class="drawer-body" id="palette-drawer-body"></div>
      <div class="drawer-foot">
        <button type="button" class="btn sm" id="palette-reset-btn" data-action="palette-reset">${tx('Reset')}</button>
        <button type="button" class="btn sm primary" data-action="palette-copy">${icons.copy}<span>${tx('Copy CSS Tokens')}</span></button>
      </div>
    </aside>`
}

async function changeLanguage(value: string): Promise<void> {
  const scroll = el('canvas')?.scrollTop ?? 0
  const preference = await setLanguage(value, boot.systemLanguage)
  if (!preference) return
  config.language = preference
  saveFlashText = ''
  if (notice && !notice.error) notice = undefined
  paletteOpen = false
  mountShell()
  renderPane()
  renderNotice()
  updateSetupBadge()
  void syncWindowMaxState()
  const canvas = el('canvas')
  if (canvas) canvas.scrollTop = scroll
  el('launcher-language')?.focus({ preventScroll: true })
  void saveConfig().catch(() => { /* saveConfig already reports errors. */ })
}

async function main(): Promise<void> {
  boot = await invoke<Bootstrap>('bootstrap')
  config = boot.config
  await setLanguage(config.language, boot.systemLanguage).catch(() => setLanguage('en', null))
  mountShell()
  definitions = new Map(boot.definitions.map(def => [def.key, def]))

  await Promise.all([
    listen<ProcessStatus>('process-status', ({ payload }) => {
      const wasActive = !!process?.active
      process = payload
      launcherAudio.setMusicDuck(Boolean(process.active && process.kind === 'play'))
      if (process.active && !wasActive) resetLiveMetrics(process.kind)
      if (!process.active) {
        const finishedElapsed = telemetry.startedAt ? formatDuration(Date.now() - telemetry.startedAt) : '00:00'
        const isShaderRun = process.kind === 'shaders'
        const snapLast = isShaderRun ? null : roundMetric1(telemetry.fps)
        const snapFps = isShaderRun ? null : computeSessionAvgFps()
        const snap1Low = isShaderRun ? null : computeOnePercentLow()
        const snapFrameMs = isShaderRun
          ? null
          : snapFps !== null && snapFps > 0
            ? 1000 / snapFps
            : telemetry.frameMs
        stopping = false
        telemetry.startedAt = null
        if (process.failed && process.message) {
          launcherAudio.play('error')
          if (process.kind === 'shaders') pendingPlayAfterShaders = null
          const refined = refineFailureNotice(process.message)
          const backendRepairs: NoticeAction[] = (process.repairOptions ?? []).map((r: RepairOption) => ({
            label: r.label,
            action: r.action,
            primary: r.primary,
          }))
          const seenActions = new Set(refined.actions.map(a => a.action))
          const mergedActions = [...refined.actions, ...backendRepairs.filter(a => !seenActions.has(a.action))]
          setNotice(refined.text, true, mergedActions)
        } else {
          if (!/cancel/i.test(process.message || '')) launcherAudio.play('ready')
          setNotice(process.message, process.failed)
        }
        const wasCanceled = /cancel/i.test(process.message || '')
        if (process.kind === 'play') {
          void refreshSettings()
          void refreshBindings()
          void refreshVramObserved()
        }
        const shouldAutoTelemetry =
          (process.kind === 'play' && (process.failed || logLines.length > 0)) ||
          (process.kind === 'shaders' && !wasCanceled)
        if (shouldAutoTelemetry) {
          const nowMs = Date.now()
          const failedRun = process.failed
          const bypassCooldown = failedRun || process.kind === 'shaders'
          if (config.telemetryOptIn !== false && (bypassCooldown || nowMs - lastAutoTelemetryAt > 90_000)) {
            lastAutoTelemetryAt = nowMs
            const consoleSnapshot = logLines
              .slice(-800)
              .map(l => `[${l.timestamp}] [${l.source}] ${l.text}`)
              .join('\n')
            const shaderTotalCount = shaderStats.total ?? shaderStats.translated ?? null
            void (async () => {
              try {
                const extracted = isShaderRun
                  ? (() => {
                      const runErrs = logLines
                        .filter(l => /\b(ERROR|PANIC|FATAL)\b|os error \d+/i.test(l.text))
                        .slice(-40)
                        .map(l => `[${l.source}] ${l.text}`)
                      return { lines: runErrs, errorCount: runErrs.length }
                    })()
                  : await invoke<ExtractedErrorsResult>('extract_error_logs', {
                      extraLines: logLines.map(l => `[${l.source}] ${l.text}`),
                    })
                const crashSummary = extracted.lines.slice(-40).join('\n')
                const vramGb = (hardware?.vramBytes ?? 0) / 1_073_741_824
                const isLowSpec = (vramGb > 0 && vramGb < 6.5) || (hardware?.logicalCores ?? 8) < 8
                const isLowPerf =
                  process.kind === 'play' &&
                  !failedRun &&
                  ((snapFps !== null && snapFps < 30) || (snapLast !== null && snapLast < 20))
                const eventType =
                  process.kind === 'shaders'
                    ? 'shader-prepare'
                    : failedRun
                      ? 'crash'
                      : isLowPerf
                        ? 'low-perf'
                        : isLowSpec
                          ? 'low-spec'
                          : extracted.errorCount > 0
                            ? 'runtime-error'
                            : 'session'
                const perfLine = `Duration ${finishedElapsed}${snapFps !== null ? ` · Avg FPS ${snapFps.toFixed(1)}` : ''}${snap1Low !== null ? ` · 1% Low ${snap1Low.toFixed(1)}` : ''}${snapLast !== null && snapFps !== null && Math.abs(snapLast - snapFps) >= 0.5 ? ` · End FPS ${snapLast.toFixed(1)}` : ''}${snapFrameMs !== null ? ` · Frame Time ${snapFrameMs.toFixed(2)} ms` : ''}`
                const title =
                  process.kind === 'shaders'
                    ? `Shader Prep ${failedRun ? 'Failure' : 'Complete'} (${config.launch.console})`
                    : failedRun
                      ? `Auto Crash/Error Report (${config.launch.console})`
                      : `${eventType === 'low-perf' ? 'Low-FPS' : eventType === 'low-spec' ? 'Low-Spec' : eventType === 'runtime-error' ? 'Runtime-Error' : 'Session'} Telemetry (${config.launch.console})`
                const desc = `Automatic ${process.kind} [${eventType}] telemetry\n${perfLine}\nErrors extracted: ${extracted.errorCount}\nStatus: ${failedRun ? 'Failed/Crashed' : 'Completed'}`
                await invoke<ReportReceipt>('submit_bug_report', {
                  config,
                  title,
                  description: desc,
                  consoleText: consoleSnapshot,
                  crashSummary: crashSummary || perfLine,
                  automatic: true,
                  eventType,
                  fpsAvg: snapFps,
                  onePercentLow: snap1Low,
                  shaderCount: shaderTotalCount,
                  errorCount: extracted.errorCount,
                })
              } catch (err) {
                console.warn('[Hyperport] Automatic telemetry upload failed:', err)
              }
            })()
          }
        }
        const shaderCompleted = !process.failed && !wasCanceled
        if (process.kind === 'shaders' && shaderCompleted) {
          lastShaderPrepResult = {
            mode: config.launch.shaderPrepMode || 'balanced',
            status: process.message || 'Shader preparation finished',
            translated: process.done ?? shaderStats.translated ?? 0,
            total: process.total ?? shaderStats.total ?? 0,
            cached: shaderStats.cached ?? 0,
            pipelines: shaderStats.pipelines ?? shaderPipelineSum,
            elapsed: finishedElapsed,
          }
          if (tab === 'Play') renderPane()
          const chainedStamp = pendingPlayAfterShaders
          pendingPlayAfterShaders = null
          void (async () => {
            const stamp =
              chainedStamp ||
              (await invoke<string>('runtime_stamp', { larpExe: config.paths.larpExe }).catch(() => ''))
            if (stamp && config.preparedRuntimeStamp !== stamp) {
              config.preparedRuntimeStamp = stamp
              await saveConfig(t('Shader stamp updated')).catch(() => undefined)
            }
            if (chainedStamp) {
              await launchProcess('play', true)
            }
          })()
        } else if (process.kind === 'shaders' && (process.failed || wasCanceled)) {
          pendingPlayAfterShaders = null
        }
      }
      updateChrome()
    }),
    listen<LogLine[]>('process-log', ({ payload }) => {
      const ts = formatTimestamp()
      const currentKind = process?.kind
      const stamped: StoredLogLine[] = payload.map(line => {
        ingestLogMetrics(line)
        const looksShader =
          currentKind === 'shaders' ||
          /^(?:PROGRESS |programs\s+\d+|containers\s+\d+|DXIL\s+|replaced\s+\d+)/i.test(line.text.trim())
        return {
          ...line,
          category: looksShader ? 'shaders' : 'game',
          timestamp: ts,
        }
      })
      logLines.push(...stamped)
      if (tab === 'Console') {
        scheduleConsoleFilterCounts()
        appendConsoleLines(stamped)
      }
    }),
    listen<RuntimeProgress>('runtime-progress', ({ payload }) => {
      runtimeProgress = payload
      updateTopbarLiveChip()
      if (tab === 'Runtimes') drawRuntimeProgress()
    }),
    listen<{ id: string; message: string; bytes: number; total: number | null }>('mod-progress', ({ payload }) => {
      modProgress = payload
      if (tab === 'Mods') drawModProgress()
    }),
    listen<UpdateProgress>('update-progress', ({ payload }) => {
      updateProgress = payload
      drawUpdateUi()
    }),
  ])

  config.serverEnv = 'main'
  config.updateChannel = 'stable'
  syncLauncherAudio()
  applyThemeToDocument(config.theme)
  wireEvents()
  renderPane()
  try {
    void getCurrentWebview().onDragDropEvent(event => {
      const dropzone = el('mods-dropzone')
      if (event.payload.type === 'enter' || event.payload.type === 'over') {
        if (dropzone && tab === 'Mods') dropzone.classList.add('is-dragover')
      } else if (event.payload.type === 'leave') {
        if (dropzone) dropzone.classList.remove('is-dragover')
      } else if (event.payload.type === 'drop') {
        if (dropzone) dropzone.classList.remove('is-dragover')
        if (tab !== 'Mods') return
        const paths = event.payload.paths ?? []
        if (!paths.length) return
        void (async () => {
          let count = 0
          for (const filePath of paths) {
            try {
              if (filePath.toLowerCase().endsWith('.zip')) {
                await invoke<string>('install_mod_archive', { sourceArchive: filePath })
              } else {
                await invoke<string>('install_mod_file', { sourceFile: filePath })
              }
              count += 1
            } catch (err) {
              launcherAudio.play('error')
              setNotice(String(err), true)
            }
          }
          if (count > 0) {
            launcherAudio.play('ready')
            await refreshMods()
            setNotice(t('Installed {0} dropped mod item(s).', count))
          }
        })()
      }
    })
  } catch {
    // Ignore outside Tauri runtime
  }
  void syncWindowMaxState()
  void applyUiScale()
  window.addEventListener('resize', () => {
    void syncWindowMaxState()
    void applyUiScale()
  })
  let lastFocusSyncAt = 0
  window.addEventListener('focus', () => {
    const now = Date.now()
    if (now - lastFocusSyncAt < 3000) return
    lastFocusSyncAt = now
    void refreshReady()
    if (!process?.active) {
      void refreshSettings()
      void refreshBindings()
    }
    void refreshVramObserved()
  })

  if (boot.notice) {
    setNotice(boot.notice + '\n' + boot.configPath, true)
  }

  if (!config.paths.dataDir) settingsLoaded = true
  void refreshReady()
  void refreshSettings()
  void refreshBindings()
  void refreshVramObserved()
  void refreshServerOverview()
  window.setInterval(() => {
    if (!document.hidden) void refreshServerOverview()
  }, 90_000)
  if (config.paths.larpExe) {
    void refreshRuntimes(false)
  }
  drawUpdateUi()
  window.setTimeout(() => {
    void checkForUpdates(false)
  }, 1200)
  window.setInterval(() => {
    if (!document.hidden) void checkForUpdates(false)
  }, 1_800_000)

  // First start: apply safe PC checks automatically and open PC Setup once.
  let setupSeen = true
  try {
    setupSeen = localStorage.getItem('hyperport.setupSeen') === '1'
    localStorage.setItem('hyperport.setupSeen', '1')
  } catch {
    // No storage: skip the first-run jump.
  }
  if (!setupSeen) selectTab('Setup')
  void refreshSetup().then(() => {
    if (!config.autoSetupDone) void autoApplyInitialSetup()
  })

  void invoke<DiscordStatus>('discord_status')
    .then(s => {
      discordRpcStatus = s
    })
    .catch(() => undefined)

  void invoke<Hardware>('hardware_info')
    .then(result => {
      hardware = result
      hardwarePending = false
      if (tab === 'Play') {
        updateFactsBar()
        updateQuickGraphics()
      } else if (tab === 'Settings' && (settingsTab === 'upscaling' || settingsTab === 'graphics')) {
        drawSettingsTabContent()
      }
      const meta = el('topbar-meta')
      if (meta && tab === 'Play') meta.textContent = getTopbarSubtitle()
    })
    .catch(error => {
      hardwarePending = false
      setNotice(error, true)
    })
}

void main().catch(error => {
  if (!el('notice')) mountShell()
  setNotice(error, true)
})
