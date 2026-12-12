// The birds from the logo, as small SVG illustrations. Decorative: hidden from screen readers.

const WING = 'M2 22 C 14 10, 26 8, 34 20 C 36 16, 40 14, 44 15 C 52 9, 62 9, 70 12 C 60 13, 52 17, 46 22 C 42 26, 36 27, 30 25 C 24 18, 14 16, 2 22 Z'

function Gull({ x = 0, y = 0, scale = 1, color = 'var(--brand-pink)', flip = false, className }: {
  x?: number
  y?: number
  scale?: number
  color?: string
  flip?: boolean
  className?: string
}) {
  // Mirrored birds face left; x is then their right edge.
  const t = `translate(${x} ${y}) scale(${flip ? -scale : scale} ${scale})`
  return <path className={className} d={WING} transform={t} fill={color} />
}

export function BirdLoading({ label }: { label: string }) {
  return (
    <div className="bird-loading" role="status" aria-live="polite">
      <svg viewBox="0 0 120 60" width="120" height="60" aria-hidden="true">
        <g className="glide">
          <Gull x={24} y={14} />
        </g>
      </svg>
      <span>{label}</span>
    </div>
  )
}

export function BirdEmpty() {
  return (
    <svg viewBox="0 0 160 100" width="160" height="100" aria-hidden="true" className="illustration">
      <line x1="10" y1="88" x2="150" y2="88" stroke="var(--border)" strokeWidth="3" strokeLinecap="round" />
      <Gull x={44} y={34} scale={1} color="var(--text-muted)" />
    </svg>
  )
}

export function BirdSuccess() {
  return (
    <svg viewBox="0 0 160 100" width="160" height="100" aria-hidden="true" className="illustration">
      <Gull x={14} y={30} scale={1.1} />
      <circle cx="122" cy="44" r="22" fill="var(--works)" />
      <path d="M111 44 l8 8 l15 -16" stroke="var(--on-works)" strokeWidth="5" fill="none" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  )
}

export function BirdConflict() {
  return (
    <svg viewBox="0 0 180 90" width="180" height="90" aria-hidden="true" className="illustration">
      <Gull x={4} y={30} scale={0.9} />
      <Gull x={176} y={30} scale={0.9} flip color="var(--brand-orange)" />
      <path d="M86 20 l4 10 l6 -6 l2 12" stroke="var(--brand-sun)" strokeWidth="3" fill="none" strokeLinecap="round" />
    </svg>
  )
}

export function BirdError() {
  return (
    <svg viewBox="0 0 160 100" width="160" height="100" aria-hidden="true" className="illustration">
      <path d="M10 80 Q 80 60 150 80 L150 96 L10 96 Z" fill="var(--brand-orange)" opacity="0.8" />
      <g transform="rotate(35 80 60)">
        <Gull x={46} y={40} scale={0.9} color="var(--text-muted)" />
      </g>
    </svg>
  )
}

export function BirdMark({ size = 28 }: { size?: number }) {
  return (
    <svg viewBox="0 0 72 32" width={size} height={(size * 32) / 72} aria-hidden="true">
      <Gull />
    </svg>
  )
}
