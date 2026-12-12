import { useTranslation } from 'react-i18next'
import { ArrowDownToLine, Sparkles, X } from 'lucide-react'
import { useAppUpdate } from './context'

/** Short, readable release notes: markdown stripped, a few lines at most. */
function notes(body: string | undefined): string[] {
  if (!body) return []
  return body
    .split(/\r?\n/)
    .filter((l) => !/^\s*#/.test(l))
    .map((l) => l.replace(/^#+\s*|^[-*]\s+|\*\*|__|`/g, '').replace(/\[([^\]]+)\]\([^)]+\)/g, '$1').trim())
    .filter(Boolean)
    .slice(0, 4)
}

/** Corner card that announces a new AVIary version; installs it in one click. */
export function UpdateNotice() {
  const { t } = useTranslation()
  const u = useAppUpdate()
  const working = u.phase === 'downloading' || u.phase === 'installing'
  if (!u.update || (u.dismissed && !working)) return null

  const pct = u.progress == null ? null : Math.round(u.progress * 100)
  return (
    <aside className="update-notice" role="status" aria-live="polite">
      <div className="update-notice-head">
        <span className="update-notice-icon" aria-hidden="true">
          <Sparkles size={16} />
        </span>
        <div>
          <strong>{t('appUpdate.title', { version: u.update.version })}</strong>
          <span className="muted">{t('appUpdate.subtitle')}</span>
        </div>
        {!working && (
          <button type="button" className="icon-btn" aria-label={t('appUpdate.later')} onClick={u.dismiss}>
            <X size={16} />
          </button>
        )}
      </div>
      {!working && notes(u.update.body).length > 0 && (
        <ul className="update-notice-notes">
          {notes(u.update.body).map((l, i) => (
            <li key={i}>{l}</li>
          ))}
        </ul>
      )}
      {working ? (
        <div className="update-notice-progress">
          <div className="progress">
            <div className={pct == null ? 'indeterminate' : undefined} style={pct == null ? undefined : { width: `${pct}%` }} />
          </div>
          <span className="muted">
            {u.phase === 'installing' ? t('appUpdate.installing') : pct == null ? t('appUpdate.downloading') : t('appUpdate.downloadingPct', { pct })}
          </span>
        </div>
      ) : (
        <>
          {u.phase === 'error' && <p className="update-notice-error">{t('appUpdate.failed')}</p>}
          <div className="update-notice-actions">
            <button type="button" className="btn-secondary small" onClick={u.dismiss}>
              {t('appUpdate.later')}
            </button>
            <button type="button" className="btn-primary small" onClick={() => void u.install()}>
              <ArrowDownToLine size={15} />
              {u.phase === 'error' ? t('common.tryAgain') : t('appUpdate.install')}
            </button>
          </div>
        </>
      )}
    </aside>
  )
}

/** Small coral pill in the title bar while an update waits; opens the notice again. */
export function UpdatePill() {
  const { t } = useTranslation()
  const u = useAppUpdate()
  if (!u.update) return null
  return (
    <button type="button" className="update-pill" onClick={u.reopen} title={t('appUpdate.subtitle')}>
      <ArrowDownToLine size={13} />
      {t('appUpdate.pill', { version: u.update.version })}
    </button>
  )
}
