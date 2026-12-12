import { createContext, useContext } from 'react'
import type { Update } from '@tauri-apps/plugin-updater'

export type UpdatePhase = 'idle' | 'checking' | 'none' | 'downloading' | 'installing' | 'error'

export interface AppUpdate {
  /** The newer release, when there is one. */
  update: Update | null
  phase: UpdatePhase
  /** 0..1 while downloading, null when the size is unknown. */
  progress: number | null
  error: string | null
  /** The user closed the notice for this version; the title bar button stays. */
  dismissed: boolean
  checkNow: () => Promise<void>
  install: () => Promise<void>
  dismiss: () => void
  /** Shows the notice again after "Later". */
  reopen: () => void
}

export const AppUpdateContext = createContext<AppUpdate | null>(null)

export function useAppUpdate(): AppUpdate {
  const ctx = useContext(AppUpdateContext)
  if (!ctx) throw new Error('useAppUpdate outside AppUpdateProvider')
  return ctx
}
