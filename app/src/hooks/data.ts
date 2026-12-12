import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useCallback } from 'react'
import { api, latestVersion, compareVersions, type Catalog, type CatalogMod, type Installed } from '../api'

export const keys = {
  boot: ['boot'] as const,
  catalog: ['catalog'] as const,
  installed: ['installed'] as const,
  sources: ['sources'] as const,
  storage: ['storage'] as const,
}

export function useBoot() {
  return useQuery({ queryKey: keys.boot, queryFn: api.bootstrap, staleTime: Infinity })
}

export function useCatalog(enabled = true) {
  return useQuery({ queryKey: keys.catalog, queryFn: () => api.catalog(false), enabled, staleTime: 5 * 60_000 })
}

export function useInstalled(enabled = true) {
  return useQuery({ queryKey: keys.installed, queryFn: api.installed, enabled, staleTime: 0 })
}

/** Refreshes what changes after an action on mods. */
export function useRefresh() {
  const qc = useQueryClient()
  return useCallback(
    (what: { catalog?: boolean; boot?: boolean } = {}) => {
      void qc.invalidateQueries({ queryKey: keys.installed })
      if (what.catalog) void qc.invalidateQueries({ queryKey: keys.catalog })
      if (what.boot) void qc.invalidateQueries({ queryKey: keys.boot })
    },
    [qc],
  )
}

export type ModStatus = 'none' | 'installed' | 'update'

export function modStatus(mod: CatalogMod, installed: Installed | null | undefined): ModStatus {
  const im = installed?.state.mods[mod.key]
  if (!im) return 'none'
  const latest = latestVersion(mod.entry)
  if (latest && compareVersions(latest.version, im.version) > 0) return 'update'
  return 'installed'
}

/** Whether a mod works with the build, is untested, or is broken there. */
export function buildStatus(mod: CatalogMod, buildId: string | undefined): 'works' | 'untested' | 'broken' {
  const v = latestVersion(mod.entry)
  if (!v || !buildId) return 'untested'
  return v.builds[buildId] ?? 'untested'
}

export function buildName(catalog: Catalog | undefined, id: string | undefined): string {
  return catalog?.builds.find((b) => b.id === id)?.name ?? id ?? ''
}
