import { createContext, useContext } from 'react'
import type { CatalogMod } from '../api'

export interface FlowApi {
  install: (mod: CatalogMod, version?: string) => void
  setEnabled: (key: string, name: string, enabled: boolean) => void
  update: (key: string, name: string, version?: string) => void
  restorePrevious: (key: string, name: string) => void
  remove: (key: string, name: string) => void
  run: (label: string, action: () => Promise<unknown>, done?: string) => void
}

export const FlowCtx = createContext<FlowApi | null>(null)

export function useFlow(): FlowApi {
  const f = useContext(FlowCtx)
  if (!f) throw new Error('useFlow outside FlowProvider')
  return f
}
