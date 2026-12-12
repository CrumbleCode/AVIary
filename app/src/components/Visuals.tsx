import { AlertTriangle, Check, PackageOpen, Swords, Zap } from 'lucide-react'

export function Loading({ label }: { label: string }) {
  return (
    <div className="bird-loading" role="status" aria-live="polite">
      <div className="spinner" aria-hidden="true" />
      <span>{label}</span>
    </div>
  )
}

export function EmptyIcon() {
  return (
    <div className="state-icon muted" aria-hidden="true">
      <PackageOpen size={28} />
    </div>
  )
}

export function SuccessIcon() {
  return (
    <div className="state-icon ok" aria-hidden="true">
      <Check size={30} strokeWidth={2.5} />
    </div>
  )
}

export function ConflictIcon() {
  return (
    <div className="state-icon warn" aria-hidden="true">
      <Swords size={28} />
    </div>
  )
}

export function ErrorIcon() {
  return (
    <div className="state-icon bad" aria-hidden="true">
      <AlertTriangle size={28} />
    </div>
  )
}

export function BrandMark({ size = 20 }: { size?: number }) {
  return (
    <span className="brand-dot" style={{ width: size, height: size }} aria-hidden="true">
      <Zap size={size * 0.62} strokeWidth={2.75} />
    </span>
  )
}

/** Second glow colours for generated artwork; the first is always the accent. */
const GLOWS = ['#5cb8ff', '#ff5d8f', '#ffb547', '#3ddc97', '#9b7bff', '#2ee6d6']

function hash(s: string): number {
  let h = 0
  for (const c of s) h = (h * 31 + c.charCodeAt(0)) | 0
  return Math.abs(h)
}

/** Artwork for mods without screenshots: a soft two-tone glow over a fine grid with the initial. */
export function ModArt({ name, className = '' }: { name: string; className?: string }) {
  const h = hash(name)
  const second = GLOWS[h % GLOWS.length]
  const x = 20 + (h % 50)
  return (
    <div className={`art ${className}`} aria-hidden="true">
      <div className="art-glow" style={{ background: 'var(--accent)', left: `${x - 30}%`, top: '-20%' }} />
      <div className="art-glow" style={{ background: second, right: `${x - 40}%`, bottom: '-35%', opacity: 0.4 }} />
      <div className="art-grid" />
      <span className="art-glyph">{name.replace(/[^A-Za-z0-9]/g, '').slice(0, 1).toUpperCase() || '?'}</span>
    </div>
  )
}
