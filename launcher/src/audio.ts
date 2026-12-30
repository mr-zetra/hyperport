// Procedural Web Audio API SFX & Ambient Soundscape Engine for Hyperport Reborn v0.6.2
// Every UI interaction has its own distinct, filtered, studio-grade voice with zero external assets.

export type SfxKind =
  | 'click'
  | 'hover'
  | 'tab'
  | 'toggle'
  | 'toggleOn'
  | 'toggleOff'
  | 'slider'
  | 'save'
  | 'launch'
  | 'ready'
  | 'cancel'
  | 'error'
  | 'copy'
  | 'shot'
  | 'modalOpen'
  | 'modalClose'
  | 'update'

export type MusicPreset = 'emerald' | 'obsidian' | 'pulse'

class HyperportAudioEngine {
  private ctx: AudioContext | null = null
  private sfxEnabled = true
  private musicEnabled = false
  private musicDucked = false
  private volume = 0.55
  private sfxVolume = 0.9
  private musicVolume = 0.65
  private musicPreset: MusicPreset = 'emerald'
  private musicNodes: { stop: () => void; setGain: (g: number) => void } | null = null
  private lastPlayed = new Map<SfxKind, number>()
  private unlockBound = false

  configure(opts: {
    sfxEnabled?: boolean
    musicEnabled?: boolean
    volume?: number
    sfxVolume?: number
    musicVolume?: number
    musicPreset?: MusicPreset
  }): void {
    if (typeof opts.sfxEnabled === 'boolean') this.sfxEnabled = opts.sfxEnabled
    if (typeof opts.volume === 'number' && Number.isFinite(opts.volume)) {
      this.volume = Math.max(0, Math.min(1, opts.volume))
    }
    if (typeof opts.sfxVolume === 'number' && Number.isFinite(opts.sfxVolume)) {
      this.sfxVolume = Math.max(0, Math.min(1, opts.sfxVolume))
    }
    if (typeof opts.musicVolume === 'number' && Number.isFinite(opts.musicVolume)) {
      this.musicVolume = Math.max(0, Math.min(1, opts.musicVolume))
    }
    const presetChanged = opts.musicPreset && opts.musicPreset !== this.musicPreset
    if (opts.musicPreset) this.musicPreset = opts.musicPreset

    if (typeof opts.musicEnabled === 'boolean') {
      this.musicEnabled = opts.musicEnabled
      if (!this.musicEnabled) {
        this.stopMusic()
      } else if (presetChanged) {
        this.stopMusic()
        this.startMusic()
      } else {
        this.startMusic()
      }
    } else if (presetChanged && this.musicEnabled) {
      this.stopMusic()
      this.startMusic()
    }

    if (this.musicNodes) {
      const target = this.musicEnabled && !this.musicDucked ? this.targetMusicGain() : 0
      this.musicNodes.setGain(target)
    }
  }

  setMusicDuck(ducked: boolean): void {
    if (this.musicDucked === ducked) return
    this.musicDucked = ducked
    if (this.musicNodes) {
      const target = this.musicEnabled && !this.musicDucked ? this.targetMusicGain() : 0
      this.musicNodes.setGain(target)
    }
  }

  bindUnlockOnce(): void {
    if (this.unlockBound || typeof document === 'undefined') return
    this.unlockBound = true
    const handler = () => {
      this.unlock()
    }
    document.addEventListener('pointerdown', handler, { once: true, passive: true })
    document.addEventListener('keydown', handler, { once: true, passive: true })
  }

  private targetMusicGain(): number {
    return Math.max(0, Math.min(0.24, this.volume * this.musicVolume * 0.2))
  }

  private ensureContext(): AudioContext | null {
    if (typeof window === 'undefined') return null
    const Ctor =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext
    if (!Ctor) return null
    if (!this.ctx) {
      this.ctx = new Ctor()
    }
    if (this.ctx.state === 'suspended') {
      void this.ctx.resume().catch(() => undefined)
    }
    return this.ctx
  }

  unlock(): void {
    const ctx = this.ensureContext()
    if (ctx && this.musicEnabled && !this.musicNodes) {
      this.startMusic()
    }
  }

  previewPreset(preset: MusicPreset): void {
    this.configure({ musicPreset: preset, musicEnabled: true })
    this.play('update')
  }

  play(kind: SfxKind): void {
    if (!this.sfxEnabled || this.volume <= 0.005 || this.sfxVolume <= 0.005) return
    const nowMs = performance.now()
    const minGap = kind === 'hover' ? 55 : kind === 'slider' ? 42 : kind === 'click' ? 28 : 16
    if (nowMs - (this.lastPlayed.get(kind) ?? 0) < minGap) return
    this.lastPlayed.set(kind, nowMs)

    const ctx = this.ensureContext()
    if (!ctx) return

    const now = ctx.currentTime
    const master = ctx.createGain()
    master.gain.setValueAtTime(this.volume * this.sfxVolume * 0.24, now)

    const outFilter = ctx.createBiquadFilter()
    outFilter.type = 'lowpass'
    outFilter.frequency.setValueAtTime(kind === 'hover' ? 2200 : kind === 'error' ? 1900 : 5200, now)
    outFilter.Q.setValueAtTime(0.7, now)

    master.connect(outFilter)
    outFilter.connect(ctx.destination)

    const tone = (
      freqStart: number,
      freqEnd: number,
      dur: number,
      type: OscillatorType,
      offset = 0,
      peak = 1.0,
      attack = 0.007,
    ) => {
      const osc = ctx.createOscillator()
      const gain = ctx.createGain()
      osc.type = type
      const t0 = now + offset
      osc.frequency.setValueAtTime(Math.max(40, freqStart), t0)
      if (freqEnd !== freqStart) {
        osc.frequency.exponentialRampToValueAtTime(Math.max(40, freqEnd), t0 + dur)
      }
      gain.gain.setValueAtTime(0.0001, t0)
      gain.gain.linearRampToValueAtTime(peak, t0 + attack)
      gain.gain.exponentialRampToValueAtTime(0.0001, t0 + dur)
      osc.connect(gain)
      gain.connect(master)
      osc.start(t0)
      osc.stop(t0 + dur + 0.025)
    }

    const noiseTick = (dur: number, filterHz: number, peak = 0.25, offset = 0) => {
      const len = Math.max(64, Math.floor(ctx.sampleRate * dur))
      const buf = ctx.createBuffer(1, len, ctx.sampleRate)
      const ch = buf.getChannelData(0)
      for (let i = 0; i < len; i += 1) {
        ch[i] = (Math.random() * 2 - 1) * (1 - i / len)
      }
      const src = ctx.createBufferSource()
      src.buffer = buf
      const bp = ctx.createBiquadFilter()
      bp.type = 'bandpass'
      bp.frequency.setValueAtTime(filterHz, now + offset)
      bp.Q.setValueAtTime(2.4, now + offset)
      const g = ctx.createGain()
      g.gain.setValueAtTime(peak, now + offset)
      g.gain.exponentialRampToValueAtTime(0.0001, now + offset + dur)
      src.connect(bp)
      bp.connect(g)
      g.connect(master)
      src.start(now + offset)
    }

    switch (kind) {
      case 'hover':
        tone(520, 610, 0.032, 'sine', 0, 0.14, 0.004)
        break
      case 'click':
        noiseTick(0.018, 2400, 0.22)
        tone(420, 195, 0.048, 'triangle', 0, 0.62, 0.003)
        break
      case 'tab':
        noiseTick(0.022, 1800, 0.14)
        tone(349.23, 523.25, 0.085, 'sine', 0, 0.45, 0.006)
        tone(523.25, 659.25, 0.095, 'triangle', 0.025, 0.28, 0.006)
        break
      case 'toggle':
      case 'toggleOn':
        tone(440, 659.25, 0.065, 'triangle', 0, 0.55, 0.005)
        tone(659.25, 880, 0.085, 'sine', 0.035, 0.4, 0.006)
        break
      case 'toggleOff':
        tone(620, 415, 0.065, 'triangle', 0, 0.48, 0.005)
        tone(392, 293.66, 0.075, 'sine', 0.03, 0.34, 0.006)
        break
      case 'slider':
        tone(680, 740, 0.024, 'sine', 0, 0.22, 0.003)
        break
      case 'save':
        tone(523.25, 523.25, 0.09, 'sine', 0, 0.42)
        tone(783.99, 783.99, 0.14, 'triangle', 0.055, 0.36)
        break
      case 'copy':
        noiseTick(0.015, 3100, 0.18)
        tone(740, 1110, 0.06, 'sine', 0, 0.34, 0.004)
        break
      case 'shot':
        noiseTick(0.045, 3600, 0.36)
        tone(1180, 480, 0.065, 'triangle', 0, 0.38, 0.003)
        tone(880, 1320, 0.09, 'sine', 0.048, 0.36, 0.005)
        break
      case 'modalOpen':
        tone(261.63, 392.0, 0.11, 'sine', 0, 0.35, 0.01)
        tone(392.0, 523.25, 0.13, 'triangle', 0.04, 0.28, 0.01)
        break
      case 'modalClose':
        tone(440, 277.18, 0.1, 'sine', 0, 0.3, 0.006)
        break
      case 'launch':
        noiseTick(0.14, 620, 0.28)
        tone(130.81, 261.63, 0.28, 'triangle', 0, 0.55, 0.018)
        tone(261.63, 523.25, 0.32, 'sine', 0.09, 0.45, 0.02)
        tone(392.0, 783.99, 0.36, 'sine', 0.17, 0.38, 0.025)
        break
      case 'ready':
        tone(392.0, 392.0, 0.18, 'sine', 0, 0.42, 0.012)
        tone(493.88, 493.88, 0.2, 'sine', 0.075, 0.4, 0.012)
        tone(587.33, 587.33, 0.24, 'triangle', 0.15, 0.36, 0.015)
        tone(783.99, 783.99, 0.38, 'sine', 0.225, 0.4, 0.02)
        break
      case 'cancel':
        tone(329.63, 246.94, 0.12, 'triangle', 0, 0.42, 0.008)
        tone(220.0, 164.81, 0.16, 'sine', 0.075, 0.34, 0.01)
        break
      case 'update':
        tone(587.33, 587.33, 0.12, 'sine', 0, 0.42, 0.008)
        tone(880.0, 880.0, 0.16, 'triangle', 0.08, 0.35, 0.01)
        tone(1174.66, 1174.66, 0.24, 'sine', 0.15, 0.28, 0.012)
        break
      case 'error':
        tone(233.08, 185.0, 0.13, 'triangle', 0, 0.55, 0.006)
        tone(196.0, 130.81, 0.22, 'sawtooth', 0.11, 0.28, 0.008)
        break
    }
  }

  private startMusic(): void {
    if (this.musicNodes) return
    const ctx = this.ensureContext()
    if (!ctx) return

    const filter = ctx.createBiquadFilter()
    filter.type = 'lowpass'

    const presets: Record<MusicPreset, { freqs: number[]; cutoff: number; lfoHz: number; lfoDepth: number; q: number }> = {
      // Soft emerald ambient chord (C3, G3, Eb4, Bb4, D5)
      emerald: { freqs: [130.81, 196.0, 311.13, 466.16, 587.33], cutoff: 430, lfoHz: 0.09, lfoDepth: 200, q: 1.3 },
      // Deep obsidian sub-drone (A2, E3, B3, C4)
      obsidian: { freqs: [110.0, 164.81, 246.94, 261.63], cutoff: 310, lfoHz: 0.06, lfoDepth: 130, q: 1.6 },
      // Warm midnight pulse pad (D3, A3, F4, C5)
      pulse: { freqs: [146.83, 220.0, 349.23, 523.25], cutoff: 520, lfoHz: 0.22, lfoDepth: 240, q: 1.8 },
    }
    const cfg = presets[this.musicPreset]
    filter.frequency.setValueAtTime(cfg.cutoff, ctx.currentTime)
    filter.Q.setValueAtTime(cfg.q, ctx.currentTime)

    const gain = ctx.createGain()
    gain.gain.setValueAtTime(0.0001, ctx.currentTime)
    gain.gain.linearRampToValueAtTime(Math.max(0.0001, this.targetMusicGain()), ctx.currentTime + 1.4)

    const lfo = ctx.createOscillator()
    const lfoGain = ctx.createGain()
    lfo.type = 'sine'
    lfo.frequency.setValueAtTime(cfg.lfoHz, ctx.currentTime)
    lfoGain.gain.setValueAtTime(cfg.lfoDepth, ctx.currentTime)
    lfo.connect(lfoGain)
    lfoGain.connect(filter.frequency)
    lfo.start()

    const oscs: OscillatorNode[] = []
    for (let i = 0; i < cfg.freqs.length; i += 1) {
      const osc = ctx.createOscillator()
      const subGain = ctx.createGain()
      osc.type = i === 0 ? 'triangle' : i % 2 === 0 ? 'sine' : 'triangle'
      osc.frequency.setValueAtTime(cfg.freqs[i], ctx.currentTime)
      osc.detune.setValueAtTime((i - (cfg.freqs.length - 1) / 2) * 3.8, ctx.currentTime)
      subGain.gain.setValueAtTime(0.24 / (i * 0.42 + 1), ctx.currentTime)
      osc.connect(subGain)
      subGain.connect(filter)
      osc.start()
      oscs.push(osc)
    }

    filter.connect(gain)
    gain.connect(ctx.destination)

    this.musicNodes = {
      setGain: (target: number) => {
        try {
          gain.gain.setTargetAtTime(Math.max(0.0001, target), ctx.currentTime, 0.2)
        } catch {
          // Ignore disposed context
        }
      },
      stop: () => {
        try {
          const end = ctx.currentTime + 0.35
          gain.gain.setTargetAtTime(0.0001, ctx.currentTime, 0.08)
          window.setTimeout(() => {
            try {
              lfo.stop()
              lfo.disconnect()
              for (const osc of oscs) {
                osc.stop()
                osc.disconnect()
              }
              filter.disconnect()
              gain.disconnect()
            } catch {
              // Ignore teardown races
            }
          }, Math.max(0, (end - ctx.currentTime) * 1000))
        } catch {
          // Ignore teardown races
        }
      },
    }
  }

  private stopMusic(): void {
    if (!this.musicNodes) return
    const handle = this.musicNodes
    this.musicNodes = null
    handle.stop()
  }
}

export const launcherAudio = new HyperportAudioEngine()
