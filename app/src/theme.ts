// Accent colour of the house style. Stored locally while the final style is being chosen.
export const ACCENTS = ['lime', 'cyan', 'violet', 'coral'] as const
export type Accent = (typeof ACCENTS)[number]

const KEY = 'aviary.accent'

export function currentAccent(): Accent {
  const v = localStorage.getItem(KEY)
  return (ACCENTS as readonly string[]).includes(v ?? '') ? (v as Accent) : 'lime'
}

export function applyAccent(accent: Accent = currentAccent()) {
  localStorage.setItem(KEY, accent)
  if (accent === 'lime') delete document.documentElement.dataset.accent
  else document.documentElement.dataset.accent = accent
}

export const ACCENT_SWATCH: Record<Accent, string> = { lime: '#c6ff3d', cyan: '#2ee6d6', violet: '#a98bff', coral: '#ff6a4d' }
