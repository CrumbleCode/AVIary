import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useQueryClient } from '@tanstack/react-query'
import { api, toUiError } from './api'
import { BirdLoading, BirdMark } from './components/Bird'
import { ErrorBox } from './components/ErrorBox'
import { Dialog } from './components/Dialog'
import { FlowProvider } from './flow/Flow'
import { useFlow } from './flow/context'
import { keys, useBoot, useInstalled } from './hooks/data'
import { resolveLanguage, setLanguage } from './i18n'
import { Discover } from './screens/Discover'
import { ModPage } from './screens/ModPage'
import { MyMods } from './screens/MyMods'
import { Settings } from './screens/Settings'
import { Wizard } from './screens/Wizard'

type View =
  | { name: 'discover' }
  | { name: 'mymods' }
  | { name: 'settings' }
  | { name: 'mod'; key: string; from: 'discover' | 'mymods' }
  | { name: 'addgame' }

export default function App() {
  const { t } = useTranslation()
  const boot = useBoot()

  useEffect(() => {
    if (!boot.data) return
    setLanguage(resolveLanguage(boot.data.language))
    document.documentElement.dataset.theme = boot.data.theme === 'light' ? 'light' : 'dark'
  }, [boot.data])

  if (boot.isPending) return <BirdLoading label={t('common.loading')} />
  if (boot.isError) return <ErrorBox error={toUiError(boot.error)} action={() => void boot.refetch()} />

  const b = boot.data
  if (!b.first_run_done || b.installs.length === 0) {
    return <Wizard boot={b} onDone={() => void boot.refetch()} />
  }
  return (
    <FlowProvider>
      <Shell />
    </FlowProvider>
  )
}

function Shell() {
  const { t } = useTranslation()
  const boot = useBoot().data!
  const installed = useInstalled()
  const qc = useQueryClient()
  const flow = useFlow()
  const [view, setView] = useState<View>({ name: 'discover' })
  const [notice, setNotice] = useState<string | null>(null)

  const nav = (name: 'discover' | 'mymods' | 'settings') => setView({ name } as View)
  const tab = view.name === 'mod' ? view.from : view.name

  const startGame = async () => {
    const started = await api.play()
    setNotice(started ? t('dialogs.playStarted') : t('dialogs.playUnknown'))
  }
  const play = (withoutMods: boolean) =>
    flow.run(t('common.loading'), async () => {
      if (withoutMods) await api.safeMode(true)
      await startGame()
    })

  const switchGame = (id: string) =>
    void api.setActive(id).then((b) => {
      qc.setQueryData(keys.boot, b)
      void qc.invalidateQueries({ queryKey: keys.installed })
      void qc.invalidateQueries({ queryKey: keys.catalog })
    })

  if (view.name === 'addgame') {
    return (
      <Wizard
        boot={boot}
        addOnly
        onDone={() => {
          void qc.invalidateQueries({ queryKey: keys.boot })
          setView({ name: 'settings' })
        }}
      />
    )
  }

  return (
    <div className="shell">
      <nav className="sidebar" aria-label="AVIary">
        <div className="brand">
          <BirdMark size={36} />
          <span>AVIary</span>
        </div>
        <label className="game-picker">
          <span className="muted small">{t('nav.game')}</span>
          <select className="select" value={boot.active ?? ''} onChange={(e) => switchGame(e.target.value)}>
            {boot.installs.map((i) => (
              <option key={i.id} value={i.id}>
                {i.label}
              </option>
            ))}
          </select>
        </label>
        <ul>
          {(['discover', 'mymods', 'settings'] as const).map((n) => (
            <li key={n}>
              <button
                type="button"
                className={tab === n ? 'nav-item on' : 'nav-item'}
                aria-current={tab === n ? 'page' : undefined}
                onClick={() => nav(n)}
              >
                {t(`nav.${n}`)}
              </button>
            </li>
          ))}
        </ul>
        <div className="play">
          <button type="button" className="btn-play" onClick={() => play(false)} disabled={installed.data?.repair.roots_missing}>
            ▶ {t('nav.play')}
          </button>
          <button type="button" className="btn-link small" onClick={() => play(true)}>
            {t('nav.playWithoutMods')}
          </button>
        </div>
      </nav>
      <main className="content">
        {view.name === 'discover' && <Discover onOpen={(key) => setView({ name: 'mod', key, from: 'discover' })} />}
        {view.name === 'mymods' && (
          <MyMods
            onOpen={(key) => setView({ name: 'mod', key, from: 'mymods' })}
            onChooseAgain={() => setView({ name: 'addgame' })}
            onDiscover={() => nav('discover')}
          />
        )}
        {view.name === 'mod' && <ModPage modKey={view.key} onBack={() => nav(view.from)} />}
        {view.name === 'settings' && <Settings boot={boot} onAddGame={() => setView({ name: 'addgame' })} />}
      </main>
      <Dialog
        open={!!notice}
        title={notice ?? ''}
        onClose={() => setNotice(null)}
        actions={
          <button type="button" className="btn-primary" onClick={() => setNotice(null)} autoFocus>
            {t('common.close')}
          </button>
        }
      />
    </div>
  )
}
