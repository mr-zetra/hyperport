// Procedural Web Audio API SFX & optional Ambient Pad Music Engine for Hyperport Reborn

export type SfxKind = 'click' | 'tab' | 'toggle' | 'ready' | 'error' | 'shot'

class HyperportAudioEngine {
  private ctx: AudioContext | null = null
  private sfxEnabled = true
  private musicEnabled = false
  private volume = 0.55
  private musicNodes: { stop: () => void } | null = null
  private lastSfxAt = 0

  configure(opts: { sfxEnabled?: boolean; musicEnabled?: boolean; volume?: number }): void {
    if (typeof opts.sfxEnabled === 'boolean') this.sfxEnabled = opts.sfxEnabled
    if (typeof opts.volume === 'number' && Number.isFinite(opts.volume)) {
      this.volume = Math.max(0, Math.min(1, opts.volume))
    }
    if (typeof opts.musicEnabled === 'boolean') {
      this.musicEnabled = opts.musicEnabled
      if (!this.musicEnabled) {
        this.stopMusic()
      } else {
        this.startMusic()
      }
    }
    if (this.musicNodes && this.musicGain && this.ctx) {
      const target = this.musicEnabled ? Math.max(0.015, this.volume * 0.16) : 0
      this.musicGain.gain.setTargetAtTime(target, this.ctx.currentTime, 0.18)
    }
  }

  private musicGain: GainNode | null = null

  private ensureContext(): AudioContext | null {
    if (typeof window === 'undefined') return null
    const Ctor = window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext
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

  play(kind: SfxKind): void {
    if (!this.sfxEnabled || this.volume <= 0.005) return
    const nowMs = performance.now()
    if (nowMs - this.lastSfxAt < 28 && kind === 'click') return
    this.lastSfxAt = nowMs

    const ctx = this.ensureContext()
    if (!ctx) return

    const now = ctx.currentTime
    const master = ctx.createGain()
    master.gain.setValueAtTime(this.volume * 0.22, now)
    master.connect(ctx.destination)

    const tone = (
      freqStart: number,
      freqEnd: number,
      dur: number,
      type: OscillatorType,
      offset = 0,
      peak = 1.0,
    ) => {
      const osc = ctx.createOscillator()
      const gain = ctx.createGain()
      osc.type = type
      osc.frequency.setValueAtTime(freqStart, now + offset)
      if (freqEnd !== freqStart) {
        osc.frequency.exponentialRampToValueAtTime(Math.max(40, freqEnd), now + offset + dur)
      }
      gain.gain.setValueAtTime(0.0001, now + offset)
      gain.gain.linearRampToValueAtTime(peak, now + offset + 0.008)
      gain.gain.exponentialRampToValueAtTime(0.0001, now + offset + dur)
      osc.connect(gain)
      gain.connect(master)
      osc.start(now + offset)
      osc.stop(now + offset + dur + 0.015)
    }

    switch (kind) {
      case 'click':
        tone(680, 420, 0.045, 'triangle', 0, 0.65)
        break
      case 'tab':
        tone(460, 720, 0.075, 'sine', 0, 0.55)
        break
      case 'toggle':
        tone(540, 810, 0.06, 'triangle', 0, 0.6)
        break
      case 'shot':
        tone(1280, 620, 0.055, 'square', 0, 0.4)
        tone(920, 1420, 0.065, 'sine', 0.04, 0.55)
        break
      case 'ready':
        tone(523.25, 523.25, 0.16, 'sine', 0, 0.6)
        tone(659.25, 659.25, 0.18, 'sine', 0.07, 0.55)
        tone(783.99, 783.99, 0.24, 'triangle', 0.14, 0.5)
        tone(1046.5, 1046.5, 0.34, 'sine', 0.21, 0.45)
        break
      case 'error':
        tone(220, 165, 0.12, 'sawtooth', 0, 0.4)
        tone(165, 118, 0.18, 'sawtooth', 0.11, 0.35)
        break
    }
  }

  private startMusic(): void {
    if (this.musicNodes) return
    const ctx = this.ensureContext()
    if (!ctx) return

    const filter = ctx.createBiquadFilter()
    filter.type = 'lowpass'
    filter.frequency.setValueAtTime(420, ctx.currentTime)
    filter.Q.setValueAtTime(1.4, ctx.currentTime)

    const gain = ctx.createGain()
    gain.gain.setValueAtTime(0.0001, ctx.currentTime)
    gain.gain.linearRampToValueAtTime(Math.max(0.015, this.volume * 0.16), ctx.currentTime + 1.2)
    this.musicGain = gain

    const lfo = ctx.createOscillator()
    const lfoGain = ctx.createGain()
    lfo.frequency.setValueAtTime(0.11, ctx.currentTime)
    lfoGain.gain.setValueAtTime(180, ctx.currentTime)
    lfo.connect(lfoGain)
    lfoGain.connect(filter.frequency)
    lfo.start()

    // Soft emerald ambient chord (C3, G3, Eb4, Bb4)
    const freqs = [130.81, 196.0, 311.13, 466.16]
    const oscs: OscillatorNode[] = []
    for (let i = 0; i < freqs.length; i += 1) {
      const osc = ctx.createOscillator()
      const subGain = ctx.createGain()
      osc.type = i % 2 === 0 ? 'triangle' : 'sine'
      osc.frequency.setValueAtTime(freqs[i], ctx.currentTime)
      osc.detune.setValueAtTime((i - 1.5) * 4.5, ctx.currentTime)
      subGain.gain.setValueAtTime(0.22 / (i * 0.35 + 1), ctx.currentTime)
      osc.connect(subGain)
      subGain.connect(filter)
      osc.start()
      oscs.push(osc)
    }

    filter.connect(gain)
    gain.connect(ctx.destination)

    this.musicNodes = {
      stop: () => {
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
      },
    }
  }

  private stopMusic(): void {
    if (!this.musicNodes) return
    const handle = this.musicNodes
    this.musicNodes = null
    this.musicGain = null
    handle.stop()
  }
}

export const launcherAudio = new HyperportAudioEngine()
