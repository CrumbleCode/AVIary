import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useQueryClient } from '@tanstack/react-query'
import { listen } from '@tauri-apps/api/event'
import { open } from '@tauri-apps/plugin-dialog'
import { api, toUiError, type AlImport, type Boot, type Detected, type UiError } from '../api'
import { BirdLoading, BirdSuccess } from '../components/Bird'
import { ErrorBox } from '../components/ErrorBox'
import { keys } from '../hooks/data'
import { useFolderDrop } from '../hooks/drop'
import logo from '../assets/brand/logo-1200.png'

type Stage = 'welcome' | 'americas' | 'choose' | 'pick' | 'done'

/**
 * First run: if Americas Launcher's settings exist, offer to use them; otherwise (or when the user says
 * no) the user picks the game folder, with a PC search as an extra.
 */
export function Wizard({ boot, onDone, addOnly = false }: { boot: Boot; onDone: () => void; addOnly?: boolean }) {
  const { t } = useTranslation()
  const qc = useQueryClient()
  const [stage, setStage] = useState<Stage>(addOnly ? 'choose' : 'welcome')
  const [al, setAl] = useState<AlImport | null>(null)
  const [found, setFound] = useState<Detected[] | null>(null)
  const [busy, setBusy] = useState<'scan' | 'folder' | 'import' | null>(null)
  const [scanPath, setScanPath] = useState('')
  const [error, setError] = useState<UiError | null>(null)

  const setBoot = (b: Boot) => qc.setQueryData(keys.boot, b)

  useEffect(() => {
    if (addOnly) return
    void api.americasPreview().then(setAl).catch(() => setAl(null))
  }, [addOnly])

  useEffect(() => {
    const un = listen<string>('scan-progress', (e) => setScanPath(e.payload))
    return () => void un.then((f) => f())
  }, [])

  const start = () => setStage(al && al.candidates.length > 0 && boot.americas_choice !== 'declined' ? 'americas' : 'choose')

  const importAl = async () => {
    setBusy('import')
    setError(null)
    try {
      setBoot(await api.americasImport())
      setStage('done')
    } catch (e) {
      setError(toUiError(e))
    } finally {
      setBusy(null)
    }
  }

  const declineAl = async () => {
    setBoot(await api.setPrefs({ americas_declined: true }))
    setStage('choose')
  }

  const choose = async (d: Detected) => {
    setBoot(await api.addInstall(d, true))
    setStage('done')
  }

  const fromFolder = async (path: string) => {
    setBusy('folder')
    setError(null)
    try {
      const r = await api.resolveFolder(path)
      if (r.length === 1) return await choose(r[0])
      setFound(r)
      setStage('pick')
    } catch (e) {
      setError(toUiError(e))
    } finally {
      setBusy(null)
    }
  }

  const pickFolder = async () => {
    const dir = await open({ directory: true, multiple: false, title: t('wizard.chooseTitle') })
    if (typeof dir === 'string') await fromFolder(dir)
  }

  useFolderDrop(stage === 'choose' || stage === 'pick', (p) => void fromFolder(p))

  const scan = async () => {
    setBusy('scan')
    setError(null)
    try {
      setFound(await api.scan())
      setStage('pick')
    } catch (e) {
      setError(toUiError(e))
    } finally {
      setBusy(null)
    }
  }

  const finish = async () => {
    if (!addOnly) setBoot(await api.setPrefs({ first_run_done: true }))
    void qc.invalidateQueries({ queryKey: keys.catalog })
    void qc.invalidateQueries({ queryKey: keys.installed })
    onDone()
  }

  return (
    <main className="wizard">
      {!addOnly && <img src={logo} alt="AVIary" className="wizard-logo" />}
      <section className="wizard-card" aria-live="polite">
        {stage === 'welcome' && (
          <>
            <h1>{t('wizard.welcomeTitle')}</h1>
            <p className="lead">{t('wizard.welcomeText')}</p>
            <button type="button" className="btn-primary big" onClick={start} autoFocus>
              {t('wizard.start')}
            </button>
          </>
        )}

        {stage === 'americas' && al && (
          <>
            <h1>{t('wizard.alTitle')}</h1>
            <p>{t('wizard.alText')}</p>
            <p className="muted">{t('wizard.alGames')}</p>
            <ul className="choice-list">
              {al.candidates.map((c) => (
                <li key={c.exe} className="choice static">
                  <strong>{c.label}</strong>
                  {c.preferred && <span className="badge works">{t('wizard.alPreferred')}</span>}
                  <span className="path">{c.exe}</span>
                </li>
              ))}
            </ul>
            {error && <ErrorBox error={error} compact />}
            <div className="row">
              <button type="button" className="btn-secondary" onClick={() => void declineAl()} disabled={!!busy}>
                {t('wizard.alNo')}
              </button>
              <button type="button" className="btn-primary" onClick={() => void importAl()} disabled={!!busy} autoFocus>
                {t('wizard.alUse')}
              </button>
            </div>
          </>
        )}

        {stage === 'choose' && (
          <>
            <h1>{t('wizard.chooseTitle')}</h1>
            <p>{t('wizard.chooseText')}</p>
            {busy === 'scan' ? (
              <>
                <BirdLoading label={t('wizard.searching')} />
                <p className="path scan-path">{scanPath}</p>
                <button type="button" className="btn-secondary" onClick={() => void api.scanStop()}>
                  {t('wizard.stop')}
                </button>
              </>
            ) : (
              <div className="drop-zone">
                <button type="button" className="btn-primary big" onClick={() => void pickFolder()} disabled={!!busy} autoFocus>
                  {t('wizard.chooseFolder')}
                </button>
                <button type="button" className="btn-link" onClick={() => void scan()} disabled={!!busy}>
                  {t('wizard.orSearch')}
                </button>
              </div>
            )}
            {error && <ErrorBox error={error} compact />}
            {addOnly && (
              <button type="button" className="btn-link" onClick={onDone}>
                {t('common.cancel')}
              </button>
            )}
          </>
        )}

        {stage === 'pick' && found && (
          <>
            <h1>{found.length ? t('wizard.found') : t('wizard.nothingFound')}</h1>
            {found.length === 0 && <p>{t('wizard.nothingFoundHelp')}</p>}
            <ul className="choice-list">
              {found.map((d) => (
                <li key={d.exe}>
                  <button type="button" className="choice" onClick={() => void choose(d)}>
                    <strong>{d.label}</strong>
                    <span className="path">{d.exe}</span>
                    <span className="choice-cta">{t('wizard.useThis')}</span>
                  </button>
                </li>
              ))}
            </ul>
            {error && <ErrorBox error={error} compact />}
            <div className="row">
              <button type="button" className="btn-secondary" onClick={() => setStage('choose')}>
                {t('common.back')}
              </button>
              <button type="button" className="btn-link" onClick={() => void pickFolder()}>
                {t('wizard.chooseFolder')}
              </button>
            </div>
          </>
        )}

        {stage === 'done' && (
          <>
            <BirdSuccess />
            <h1>{t('wizard.doneTitle')}</h1>
            <p className="lead">{t('wizard.doneText')}</p>
            <button type="button" className="btn-primary big" onClick={() => void finish()} autoFocus>
              {t('common.continue')}
            </button>
          </>
        )}
      </section>
      {!addOnly && <p className="disclaimer">{t('settings.disclaimer')}</p>}
    </main>
  )
}
