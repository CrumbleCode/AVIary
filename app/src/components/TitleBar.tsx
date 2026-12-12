import { useEffect, useState, type ReactNode } from 'react'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { Copy, Minus, Square, X } from 'lucide-react'
import { BrandMark } from './Visuals'
import { UpdatePill } from '../update/UpdateNotice'

/** Our own window frame: brand, a drag area, optional centre content (search) and window buttons. */
export function TitleBar({ children }: { children?: ReactNode }) {
  const win = getCurrentWindow()
  const [maximized, setMaximized] = useState(false)

  useEffect(() => {
    let un: (() => void) | undefined
    const sync = () => void win.isMaximized().then(setMaximized).catch(() => undefined)
    sync()
    void win.onResized(sync).then((f) => (un = f))
    return () => un?.()
  }, [win])

  return (
    <header className="titlebar" data-tauri-drag-region onDoubleClick={(e) => e.target === e.currentTarget && void win.toggleMaximize()}>
      <div className="titlebar-brand">
        <BrandMark size={22} />
        <span className="titlebar-name">aVIary</span>
      </div>
      <div className="titlebar-drag" data-tauri-drag-region />
      {children && <div className="titlebar-search">{children}</div>}
      <div className="titlebar-drag" data-tauri-drag-region />
      <UpdatePill />
      <div className="window-controls">
        <button type="button" aria-label="Minimize" onClick={() => void win.minimize()}>
          <Minus size={16} />
        </button>
        <button type="button" aria-label={maximized ? 'Restore' : 'Maximize'} onClick={() => void win.toggleMaximize()}>
          {maximized ? <Copy size={13} /> : <Square size={13} />}
        </button>
        <button type="button" className="close" aria-label="Close" onClick={() => void win.close()}>
          <X size={17} />
        </button>
      </div>
    </header>
  )
}
