import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { listen } from '@tauri-apps/api/event'
import { api, toUiError, tr, type CatalogMod, type InstallPlan, type Report, type UiError } from '../api'
import { Dialog } from '../components/Dialog'
import { ErrorBox } from '../components/ErrorBox'
import { ConflictIcon, Loading, SuccessIcon } from '../components/Visuals'
import { useBoot, useInstalled, useRefresh } from '../hooks/data'
import { useQueryClient } from '@tanstack/react-query'
import { keys } from '../hooks/data'

type Step =
  | { kind: 'idle' }
  | { kind: 'safety'; then: () => void }
  | { kind: 'confirm'; title: string; text: string[]; yes: string; then: () => void; illustration?: 'conflict' }
  | { kind: 'choose'; a: { key: string; name: string }; b: { key: string; name: string }; pick: (key: string) => void }
  | { kind: 'busy'; label: string }
  | { kind: 'success'; title: string; notes: string[]; howTo: { name: string; text: string }[] }
  | { kind: 'error'; error: UiError; retry?: () => void }

import { FlowCtx } from './context'

export function FlowProvider({ children }: { children: ReactNode }) {
  const { t, i18n } = useTranslation()
  const [step, setStep] = useState<Step>({ kind: 'idle' })
  const [progress, setProgress] = useState<number | null>(null)
  const boot = useBoot()
  const installed = useInstalled(!!boot.data?.active)
  const refresh = useRefresh()
  const qc = useQueryClient()
  const lang = i18n.language
  const safetySeen = useRef(false)
  useEffect(() => {
    if (boot.data?.safety_notice_seen) safetySeen.current = true
  }, [boot.data?.safety_notice_seen])

  useEffect(() => {
    const un = listen<[number, number | null]>('download-progress', (e) => {
      const [done, total] = e.payload
      setProgress(total ? Math.round((done / total) * 100) : null)
    })
    return () => {
      void un.then((f) => f())
    }
  }, [])

  const close = useCallback(() => setStep({ kind: 'idle' }), [])

  const fail = useCallback((e: unknown, retry?: () => void) => {
    setStep({ kind: 'error', error: toUiError(e), retry })
  }, [])

  const succeed = useCallback(
    (title: string, report: Report | null, extraNotes: string[] = [], names: Record<string, string> = {}) => {
      const notes = [...extraNotes]
      if (report?.changed_files.length) notes.push(t('dialogs.changedFiles'))
      const howTo = report
        ? Object.entries(report.how_to_use)
            .map(([key, h]) => ({ name: names[key] ?? key, text: tr(h, lang) }))
            .filter((h) => h.text)
        : []
      setStep({ kind: 'success', title, notes, howTo })
    },
    [t, lang],
  )

  /** Runs one backend action with a waiting dialog; errors get a "Try again". */
  const exec = useCallback(
    async <T,>(label: string, action: () => Promise<T>, retry: () => void): Promise<T | undefined> => {
      setProgress(null)
      setStep({ kind: 'busy', label })
      try {
        const r = await action()
        refresh({ catalog: false })
        return r
      } catch (e) {
        refresh()
        fail(e, retry)
        return undefined
      }
    },
    [fail, refresh],
  )

  const withSafety = useCallback(
    (then: () => void) => {
      if (safetySeen.current) return then()
      setStep({
        kind: 'safety',
        then: () => {
          safetySeen.current = true
          void api.setPrefs({ safety_notice_seen: true }).then((b) => qc.setQueryData(keys.boot, b))
          then()
        },
      })
    },
    [qc],
  )

  const install = useCallback(
    (mod: CatalogMod, version?: string) => {
      const name = mod.entry.name
      const go = () => withSafety(() => void plan())
      const plan = async () => {
        setStep({ kind: 'busy', label: t('common.loading') })
        let p: InstallPlan
        try {
          p = await api.planInstall(mod.key, version)
        } catch (e) {
          return fail(e, go)
        }
        if (p.blocked) {
          return fail({ kind: 'invalid', detail: p.blocked })
        }
        const notes: string[] = []
        for (const w of p.warnings) {
          if (w.kind === 'untested') notes.push(t('dialogs.untestedText', { mod: w.name }))
          if (w.kind === 'likely') notes.push(t('dialogs.likelyText', { mod: w.name, via: w.via }))
          if (w.kind === 'made_for') notes.push(t('dialogs.madeForText', { mod: w.name, builds: w.builds.join(', ') }))
          if (w.kind === 'foreign_file') notes.push(t('dialogs.foreignText'))
        }
        const toDo = p.steps.filter((s) => s.action !== 'nothing')
        const apply = async (disableFirst: string[]) => {
          const r = await exec(t('dialogs.installing', { mod: name }), () => api.apply(p.steps, disableFirst), go)
          // Mods that only their own installer can put in place: start it and wait until it closes.
          for (const k of r?.run_installers ?? []) {
            const n = p.steps.find((s) => s.key === k)?.name ?? k
            const ok = await exec(t('dialogs.runInstaller', { mod: n }), () => api.runInstaller(k, false), go)
            if (ok === undefined) return
          }
          if (r) succeed(t('dialogs.successTitle'), r, notes, Object.fromEntries(p.steps.map((s) => [s.key, s.name])))
        }
        // Each question is asked in turn: conflict, then not-checked, then helper programs.
        const askDeps = (disableFirst: string[]) => {
          const deps = toDo.filter((s) => s.dependency)
          if (deps.length === 0) return void apply(disableFirst)
          setStep({
            kind: 'confirm',
            title: t('dialogs.depTitle'),
            text: [t('dialogs.depText', { mod: name, helpers: deps.map((d) => d.name).join(', ') })],
            yes: t('dialogs.depYes'),
            then: () => void apply(disableFirst),
          })
        }
        const askUnverified = (disableFirst: string[]) => {
          const unv = p.warnings.filter((w) => w.kind === 'unverified')
          if (unv.length === 0) return askDeps(disableFirst)
          setStep({
            kind: 'confirm',
            title: t('dialogs.unverifiedTitle'),
            text: unv.map((w) => t('dialogs.unverifiedText', { mod: w.name, source: w.kind === 'unverified' ? w.source : '' })),
            yes: t('dialogs.unverifiedYes'),
            then: () => askDeps(disableFirst),
          })
        }
        const c = p.conflicts[0]
        if (c) {
          setStep({
            kind: 'choose',
            a: { key: c.new_key, name: c.new_name },
            b: { key: c.other_key, name: c.other_name },
            pick: (key) => {
              if (key === c.other_key) return close()
              askUnverified(p.conflicts.map((x) => x.other_key))
            },
          })
          return
        }
        if (toDo.length === 0) return close()
        askUnverified([])
      }
      go()
    },
    [t, withSafety, fail, exec, succeed, close],
  )

  const dependents = useCallback(
    (key: string, enabledOnly: boolean) =>
      Object.values(installed.data?.state.mods ?? {}).filter(
        (m) => m.key !== key && m.requires.includes(key) && (!enabledOnly || m.enabled),
      ),
    [installed.data],
  )

  const setEnabled = useCallback(
    (key: string, name: string, enabled: boolean) => {
      const go = (cascade: boolean) => {
        void (async () => {
          const r = await exec(t('common.loading'), () => api.setEnabled(key, enabled, cascade), () => go(cascade))
          if (r) close()
        })()
      }
      const deps = enabled ? [] : dependents(key, true)
      if (deps.length) {
        setStep({
          kind: 'confirm',
          title: t('dialogs.dependentsTitle'),
          text: [t('dialogs.dependentsOff', { names: deps.map((d) => d.name).join(', ') })],
          yes: t('dialogs.switchAllOff'),
          then: () => go(true),
        })
      } else if (enabled) {
        withSafety(() => go(false))
      } else {
        go(false)
      }
      void name
    },
    [exec, t, close, dependents, withSafety],
  )

  const update = useCallback(
    (key: string, name: string, version?: string, restored = false) => {
      const go = () => {
        void (async () => {
          const r = await exec(t('dialogs.installing', { mod: name }), () => api.updateMod(key, version), go)
          if (r) succeed(restored ? t('dialogs.restored', { mod: name, version }) : t('dialogs.updated', { mod: name }), r, [], { [key]: name })
        })()
      }
      go()
    },
    [exec, t, succeed],
  )

  const restorePrevious = useCallback(
    (key: string, name: string) => {
      void (async () => {
        try {
          const v = await api.previousVersion(key)
          if (v) update(key, name, v, true)
          else fail({ kind: 'not_found', detail: 'no earlier version' })
        } catch (e) {
          fail(e)
        }
      })()
    },
    [update, fail],
  )

  const remove = useCallback(
    (key: string, name: string) => {
      const own = installed.data?.state.mods[key]?.installer
      const go = (cascade: boolean) => {
        void (async () => {
          if (own) {
            // Its own installer takes it out; aVIary forgets it once that window closes.
            const ok = await exec(t('dialogs.runUninstaller', { mod: name }), () => api.runInstaller(key, true), () => go(cascade))
            if (ok === undefined) return
          }
          const r = await exec(t('common.loading'), () => api.uninstall(key, cascade), () => go(cascade))
          if (r) {
            if (r.changed_files.length) succeed(t('common.done'), r)
            else close()
          }
        })()
      }
      const deps = dependents(key, false)
      setStep({
        kind: 'confirm',
        title: t('dialogs.removeTitle', { mod: name }),
        text: [
          ...(own
            ? [t('dialogs.removeOwnInstaller', { mod: name }), ...(tr(own.uninstall_help, i18n.language) ? [tr(own.uninstall_help, i18n.language)] : [])]
            : [t('dialogs.removeText')]),
          ...(deps.length ? [t('dialogs.dependentsRemove', { names: deps.map((d) => d.name).join(', ') })] : []),
        ],
        yes: deps.length ? t('dialogs.removeAll') : t('common.remove'),
        then: () => go(deps.length > 0),
      })
    },
    [exec, t, succeed, close, dependents, installed.data, i18n.language],
  )

  const run = useCallback(
    (label: string, action: () => Promise<unknown>, done?: string) => {
      const go = () => {
        void (async () => {
          setStep({ kind: 'busy', label })
          try {
            await action()
            refresh({ boot: true })
            if (done) setStep({ kind: 'success', title: done, notes: [], howTo: [] })
            else close()
          } catch (e) {
            refresh()
            fail(e, go)
          }
        })()
      }
      go()
    },
    [refresh, close, fail],
  )

  const value = useMemo(
    () => ({ install, setEnabled, update, restorePrevious, remove, run }),
    [install, setEnabled, update, restorePrevious, remove, run],
  )

  return (
    <FlowCtx.Provider value={value}>
      {children}
      <FlowDialogs step={step} progress={progress} close={close} />
    </FlowCtx.Provider>
  )
}

function FlowDialogs({ step, progress, close }: { step: Step; progress: number | null; close: () => void }) {
  const { t } = useTranslation()
  switch (step.kind) {
    case 'idle':
      return null
    case 'safety':
      return (
        <Dialog
          open
          title={t('dialogs.safetyTitle')}
          onClose={close}
          actions={
            <button type="button" className="btn-primary" onClick={step.then} autoFocus>
              {t('dialogs.safetyOk')}
            </button>
          }
        >
          <p>{t('dialogs.safetyText')}</p>
        </Dialog>
      )
    case 'confirm':
      return (
        <Dialog
          open
          title={step.title}
          onClose={close}
          illustration={step.illustration === 'conflict' ? <ConflictIcon /> : undefined}
          actions={
            <>
              <button type="button" className="btn-secondary" onClick={close}>
                {t('common.cancel')}
              </button>
              <button type="button" className="btn-primary" onClick={step.then} autoFocus>
                {step.yes}
              </button>
            </>
          }
        >
          {step.text.map((p) => (
            <p key={p}>{p}</p>
          ))}
        </Dialog>
      )
    case 'choose':
      return (
        <Dialog
          open
          title={t('dialogs.conflictTitle')}
          onClose={close}
          illustration={<ConflictIcon />}
          actions={
            <>
              <button type="button" className="btn-secondary" onClick={() => step.pick(step.b.key)}>
                {t('dialogs.use', { name: step.b.name })}
              </button>
              <button type="button" className="btn-primary" onClick={() => step.pick(step.a.key)} autoFocus>
                {t('dialogs.use', { name: step.a.name })}
              </button>
            </>
          }
        >
          <p>{t('dialogs.conflictText', { a: step.a.name, b: step.b.name })}</p>
        </Dialog>
      )
    case 'busy':
      return (
        <Dialog open required title={step.label} actions={null}>
          <Loading label={progress !== null ? t('dialogs.downloading', { percent: progress }) : t('common.loading')} />
          {progress !== null && (
            <div className="progress" role="progressbar" aria-valuenow={progress} aria-valuemin={0} aria-valuemax={100}>
              <div style={{ width: `${progress}%` }} />
            </div>
          )}
        </Dialog>
      )
    case 'success':
      return (
        <Dialog
          open
          title={step.title}
          onClose={close}
          illustration={<SuccessIcon />}
          actions={
            <button type="button" className="btn-primary" onClick={close} autoFocus>
              {t('common.done')}
            </button>
          }
        >
          {step.howTo.map((h) => (
            <div key={h.name} className="how-to">
              <strong>{step.howTo.length > 1 ? h.name : t('mod.howToUse')}</strong>
              <p>{h.text}</p>
            </div>
          ))}
          {step.notes.map((n) => (
            <p key={n} className="note">
              {n}
            </p>
          ))}
          {step.howTo.length > 0 && <p className="muted">{t('dialogs.successPlay')}</p>}
        </Dialog>
      )
    case 'error': {
      const retry = step.retry
      return (
        <Dialog
          open
          title={step.error.kind === 'conflict' ? t('dialogs.conflictTitle') : step.error.kind === 'game_running' ? t('dialogs.gameOpenTitle') : t('errors.other')}
          onClose={close}
          actions={
            <button type="button" className="btn-secondary" onClick={close}>
              {t('common.close')}
            </button>
          }
        >
          <ErrorBox error={step.error} action={retry} actionLabel={t('common.tryAgain')} />
        </Dialog>
      )
    }
  }
}
