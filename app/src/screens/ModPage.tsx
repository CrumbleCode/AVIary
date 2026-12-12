import { useTranslation } from 'react-i18next'
import { api, latestVersion, tr } from '../api'
import { buildName, buildStatus, modStatus, useCatalog, useInstalled } from '../hooks/data'
import { useFlow } from '../flow/context'
import { TrustBadges } from './Discover'
import { Toggle } from '../components/Toggle'

function date(iso: string | undefined, lang: string): string {
  if (!iso) return ''
  const d = new Date(iso)
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleDateString(lang, { year: 'numeric', month: 'long', day: 'numeric' })
}

export function ModPage({ modKey, onBack }: { modKey: string; onBack: () => void }) {
  const { t, i18n } = useTranslation()
  const lang = i18n.language
  const catalog = useCatalog()
  const installed = useInstalled()
  const flow = useFlow()
  const mod = catalog.data?.mods.find((m) => m.key === modKey)
  if (!mod) {
    return (
      <div className="page">
        <button type="button" className="btn-link" onClick={onBack}>
          ← {t('common.back')}
        </button>
      </div>
    )
  }
  const e = mod.entry
  const v = latestVersion(e)
  const status = modStatus(mod, installed.data)
  const im = installed.data?.state.mods[mod.key]
  const build = buildName(catalog.data, installed.data?.build_id)
  const broken = buildStatus(mod, installed.data?.build_id) === 'broken'
  const needs = e.requires.map((r) => catalog.data?.mods.find((m) => m.entry.id === r.id)?.entry.name ?? r.id)

  return (
    <div className="page mod-page">
      <button type="button" className="btn-link back" onClick={onBack}>
        ← {t('common.back')}
      </button>
      <header className="mod-head">
        {e.images[0] && <img src={e.images[0]} alt="" className="mod-hero" />}
        <div>
          <h1>{e.name}</h1>
          <p className="muted">{t('discover.by', { author: e.author })}</p>
          <p className="lead">{tr(e.summary, lang)}</p>
          <TrustBadges mod={mod} buildId={installed.data?.build_id} build={build} />
          <div className="row">
            {broken ? (
              <p className="note">{t('mod.notForBuild', { build })}</p>
            ) : status === 'none' ? (
              <button type="button" className="btn-primary big" onClick={() => flow.install(mod)}>
                {t('discover.install')}
              </button>
            ) : status === 'update' ? (
              <button type="button" className="btn-primary big" onClick={() => flow.update(mod.key, e.name)}>
                {t('discover.update')}
              </button>
            ) : null}
            {im && (
              <>
                <Toggle checked={im.enabled} label={e.name} onChange={(on) => flow.setEnabled(im.key, im.name, on)} />
                <span>{im.enabled ? t('common.on') : t('common.off')}</span>
                <button type="button" className="btn-secondary" onClick={() => flow.remove(im.key, im.name)}>
                  {t('mod.remove')}
                </button>
              </>
            )}
          </div>
        </div>
      </header>

      <div className="mod-columns">
        <div>
          {tr(e.description, lang) && <p className="description">{tr(e.description, lang)}</p>}
          {tr(e.how_to_use, lang) && (
            <section>
              <h2>{t('mod.howToUse')}</h2>
              <p>{tr(e.how_to_use, lang)}</p>
            </section>
          )}
          <section>
            <h2>{t('mod.needs')}</h2>
            <p>{needs.length ? needs.join(', ') : t('mod.needsNothing')}</p>
          </section>
          {e.images.length > 1 && (
            <div className="gallery">
              {e.images.slice(1).map((src) => (
                <img key={src} src={src} alt="" loading="lazy" />
              ))}
            </div>
          )}
          {v?.changelog && tr(v.changelog, lang) && (
            <section>
              <h2>{t('mod.changelog')}</h2>
              <p className="pre">{tr(v.changelog, lang)}</p>
            </section>
          )}
        </div>
        <aside className="trust-panel" aria-label={t('mod.trust')}>
          <h2>{t('mod.trust')}</h2>
          {mod.trust === 'checked' && v?.reviewed ? (
            <p>✓ {t('mod.checkedBy', { date: date(v.reviewed.on, lang), by: v.reviewed.by })}</p>
          ) : mod.trust === 'signed' ? (
            <p>{t('mod.signedList', { source: mod.source_name })}</p>
          ) : (
            <p className="warn-text">{t('mod.notChecked', { source: mod.source_name })}</p>
          )}
          <ul className="facts">
            {v && <li>{t('mod.version', { version: v.version })}</li>}
            {e.repo_created && <li>{t('mod.repoAge', { date: date(e.repo_created, lang) })}</li>}
            {v?.released && <li>{t('mod.lastUpdate', { date: date(v.released, lang) })}</li>}
            {e.license && <li>{t('mod.license', { license: e.license })}</li>}
            {e.downloads != null && <li>{t('mod.downloads', { count: e.downloads })}</li>}
          </ul>
          <button type="button" className="btn-link" onClick={() => void api.openLink(e.homepage)}>
            {t('mod.viewOnGithub')} ↗
          </button>
        </aside>
      </div>
    </div>
  )
}
