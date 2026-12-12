import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { check, type Update } from '@tauri-apps/plugin-updater'
import { relaunch } from '@tauri-apps/plugin-process'
import { AppUpdateContext, type AppUpdate, type UpdatePhase } from './context'

/** First automatic check shortly after start, then every few hours while the app stays open. */
const FIRST_CHECK_MS = 8_000
const EVERY_MS = 6 * 60 * 60 * 1000
const DISMISS_KEY = 'aviary.update.dismissed'

/**
 * Looks for a newer AVIary on GitHub Releases (the signed `latest.json` the updater plugin reads)
 * and installs it on request. Automatic checks stay silent on failure: no internet or no release
 * yet is not something to bother the player with. A check the user starts shows its error.
 */
export function AppUpdateProvider({ children }: { children: ReactNode }) {
  const [update, setUpdate] = useState<Update | null>(null)
  const [phase, setPhase] = useState<UpdatePhase>('idle')
  const [progress, setProgress] = useState<number | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [dismissedVersion, setDismissedVersion] = useState(() => localStorage.getItem(DISMISS_KEY))
  const busy = useRef(false)

  const run = useCallback(async (manual: boolean) => {
    if (busy.current) return
    busy.current = true
    if (manual) {
      setPhase('checking')
      setError(null)
    }
    try {
      const found = await check({ timeout: 30_000 })
      setUpdate(found)
      setPhase(found ? 'idle' : manual ? 'none' : 'idle')
    } catch (e) {
      if (manual) {
        setError(String(e))
        setPhase('error')
      }
    } finally {
      busy.current = false
    }
  }, [])

  useEffect(() => {
    const first = window.setTimeout(() => void run(false), FIRST_CHECK_MS)
    const every = window.setInterval(() => void run(false), EVERY_MS)
    return () => {
      window.clearTimeout(first)
      window.clearInterval(every)
    }
  }, [run])

  const install = useCallback(async () => {
    if (!update || busy.current) return
    busy.current = true
    setError(null)
    setPhase('downloading')
    setProgress(null)
    let total = 0
    let got = 0
    try {
      await update.downloadAndInstall((ev) => {
        if (ev.event === 'Started') {
          total = ev.data.contentLength ?? 0
          setProgress(total ? 0 : null)
        } else if (ev.event === 'Progress') {
          got += ev.data.chunkLength
          if (total) setProgress(Math.min(1, got / total))
        } else {
          setPhase('installing')
        }
      })
      // On Windows the installer closes the app itself; elsewhere we restart into the new version.
      await relaunch()
    } catch (e) {
      setError(String(e))
      setPhase('error')
    } finally {
      busy.current = false
    }
  }, [update])

  const dismiss = useCallback(() => {
    if (!update) return
    localStorage.setItem(DISMISS_KEY, update.version)
    setDismissedVersion(update.version)
    setError(null)
    setPhase('idle')
  }, [update])

  const reopen = useCallback(() => {
    localStorage.removeItem(DISMISS_KEY)
    setDismissedVersion(null)
  }, [])

  const value = useMemo<AppUpdate>(
    () => ({
      update,
      phase,
      progress,
      error,
      dismissed: !!update && dismissedVersion === update.version,
      checkNow: () => run(true),
      install,
      dismiss,
      reopen,
    }),
    [update, phase, progress, error, dismissedVersion, run, install, dismiss, reopen],
  )

  return <AppUpdateContext.Provider value={value}>{children}</AppUpdateContext.Provider>
}
