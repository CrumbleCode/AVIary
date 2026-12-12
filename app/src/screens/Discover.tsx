import { useDeferredValue, useMemo, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { latestVersion, toUiError, tr, type CatalogMod, type Installed } from '../api'
import { BirdEmpty, BirdLoading, BirdMark } from '../components/Bird'
import { ErrorBox } from '../components/ErrorBox'
import { buildName, buildStatus, modStatus, useCatalog, useInstalled } from '../hooks/data'
import { useFlow } from '../flow/context'
import { api } from '../api'
import { useQueryClient } from '@tanstack/react-query'
import { keys } from '../hooks/data'

const CATEGORIES = ['all', 'gameplay', 'vehicles', 'music', 'camera', 'coop', 'menus', 'tools'] as const
type Sort = 'popular' | 'new' | 'updated'

export function Discover({ onOpen }: { onOpen: (key: string) => void }) {
  const { t, i18n } = useTranslation()
  const catalog = useCatalog()
  const installed = useInstalled()
  const qc = useQueryClient()
  const [query, setQuery] = useState('')
  const [cat, setCat] = useState<(typeof CATEGORIES)[number]>('all')
  const [sort, setSort] = useState<Sort>('popular')
  const q = useDeferredValue(query.trim().toLowerCase())
  const lang = i18n.language
  const buildId = installed.data?.build_id

  const mods = useMemo(() => {
    const list = (catalog.data?.mods ?? []).filter((m) => {
      if (buildStatus(m, buildId) === 'broken') return false
      if (cat !== 'all' && !m.entry.category.includes(cat)) return false
      if (!q) return true
      return [m.entry.name, m.entry.author, tr(m.entry.summary, lang), ...m.entry.category].join(' ').toLowerCase().includes(q)
    })
    const released = (m: CatalogMod) => latestVersion(m.entry)?.released ?? ''
    const created = (m: CatalogMod) => m.entry.repo_created ?? m.entry.versions.map((v) => v.released).sort()[0] ?? ''
    return list.sort((a, b) => {
      if (sort === 'new') return created(b).localeCompare(created(a))
      if (sort === 'updated') return released(b).localeCompare(released(a))
      // Popular: checked first, then downloads.
      const trust = (m: CatalogMod) => (m.trust === 'checked' ? 0 : m.trust === 'signed' ? 1 : 2)
      return trust(a) - trust(b) || (b.entry.downloads ?? 0) - (a.entry.downloads ?? 0) || a.entry.name.localeCompare(b.entry.name)
    })
  }, [catalog.data, q, cat, sort, lang, buildId])

  if (catalog.isPending) return <BirdLoading label={t('common.loading')} />
  if (catalog.isError) return <ErrorBox error={toUiError(catalog.error)} action={() => void catalog.refetch()} />

  const retry = () => {
    void api.catalog(true).then((c) => qc.setQueryData(keys.catalog, c))
  }

  return (
    <div className="page">
      <header className="page-head">
        <h1>{t('discover.title')}</h1>
        <input
          type="search"
          className="search"
          placeholder={t('discover.search')}
          aria-label={t('discover.search')}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      </header>
      {catalog.data.offline && (
        <div className="banner warn" role="status">
          <span>{t('discover.offline')}</span>
          <button type="button" className="btn-link" onClick={retry}>
            {t('common.tryAgain')}
          </button>
        </div>
      )}
      {catalog.data.problems.some((p) => p.source_id !== 'official' || !catalog.data.offline) && (
        <details className="banner warn">
          <summary>{t('errors.sources')}</summary>
          <ul>
            {catalog.data.problems.map((p) => (
              <li key={p.source_id}>
                <strong>{p.source_name}</strong>: {t(`errors.${p.kind}`, { defaultValue: t('errors.other') })}
              </li>
            ))}
          </ul>
        </details>
      )}
      <div className="filters" role="toolbar">
        <div className="chips" role="radiogroup" aria-label="categories">
          {CATEGORIES.map((c) => (
            <button key={c} type="button" role="radio" aria-checked={cat === c} className={cat === c ? 'chip on' : 'chip'} onClick={() => setCat(c)}>
              {t(`categories.${c}`)}
            </button>
          ))}
        </div>
        <select value={sort} onChange={(e) => setSort(e.target.value as Sort)} aria-label="sort" className="select">
          <option value="popular">{t('discover.sortPopular')}</option>
          <option value="new">{t('discover.sortNew')}</option>
          <option value="updated">{t('discover.sortUpdated')}</option>
        </select>
      </div>
      {mods.length === 0 ? (
        <div className="empty">
          <BirdEmpty />
          <p>{t('discover.empty')}</p>
        </div>
      ) : (
        <ul className="grid">
          {mods.map((m) => (
            <li key={m.key}>
              <ModCard mod={m} installed={installed.data} build={buildName(catalog.data, buildId)} onOpen={() => onOpen(m.key)} />
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

export function TrustBadges({ mod, buildId, build }: { mod: CatalogMod; buildId?: string; build: string }) {
  const { t } = useTranslation()
  const status = buildStatus(mod, buildId)
  return (
    <div className="badges">
      {mod.entry.kind === 'framework' && <span className="badge">{t('discover.helper')}</span>}
      {status === 'works' && <span className="badge works">{t('discover.works')}</span>}
      {status === 'untested' && <span className="badge untested">{t('discover.untested', { build })}</span>}
      {mod.trust === 'unverified' && <span className="badge unverified">{t('discover.unverified')}</span>}
    </div>
  )
}

function ModCard({ mod, installed, build, onOpen }: { mod: CatalogMod; installed: Installed | null | undefined; build: string; onOpen: () => void }) {
  const { t, i18n } = useTranslation()
  const flow = useFlow()
  const status = modStatus(mod, installed)
  const image = mod.entry.images[0]
  return (
    <article className="card">
      <button type="button" className="card-open" onClick={onOpen} aria-label={mod.entry.name}>
        {image ? (
          <img src={image} alt="" loading="lazy" className="card-img" />
        ) : (
          <div className="card-img placeholder">
            <BirdMark size={72} />
            <span>{mod.entry.name.slice(0, 1).toUpperCase()}</span>
          </div>
        )}
      </button>
      <div className="card-body">
        <h3>
          <button type="button" className="link-title" onClick={onOpen}>
            {mod.entry.name}
          </button>
        </h3>
        <p className="muted small">{t('discover.by', { author: mod.entry.author })}</p>
        <p className="summary">{tr(mod.entry.summary, i18n.language)}</p>
        <TrustBadges mod={mod} buildId={installed?.build_id} build={build} />
      </div>
      <div className="card-foot">
        {status === 'none' && (
          <button type="button" className="btn-primary" onClick={() => flow.install(mod)}>
            {t('discover.install')}
          </button>
        )}
        {status === 'installed' && <span className="installed-mark">✓ {t('discover.installed')}</span>}
        {status === 'update' && (
          <button type="button" className="btn-primary" onClick={() => flow.update(mod.key, mod.entry.name)}>
            {t('discover.update')}
          </button>
        )}
      </div>
    </article>
  )
}
