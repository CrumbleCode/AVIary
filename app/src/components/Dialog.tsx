import { useEffect, useId, useRef, type ReactNode } from 'react'

/**
 * Accessible modal built on the native <dialog> element: focus is trapped and restored by the browser,
 * Escape closes it (unless `required`).
 */
export function Dialog({
  open,
  title,
  children,
  actions,
  onClose,
  illustration,
  required = false,
}: {
  open: boolean
  title: string
  children?: ReactNode
  actions: ReactNode
  onClose?: () => void
  illustration?: ReactNode
  required?: boolean
}) {
  const ref = useRef<HTMLDialogElement>(null)
  const titleId = useId()

  useEffect(() => {
    const d = ref.current
    if (!d) return
    if (open && !d.open) d.showModal()
    if (!open && d.open) d.close()
  }, [open])

  return (
    <dialog
      ref={ref}
      className="dialog"
      aria-labelledby={titleId}
      onCancel={(e) => {
        e.preventDefault()
        if (!required) onClose?.()
      }}
    >
      {illustration && <div className="dialog-illustration">{illustration}</div>}
      <h2 id={titleId}>{title}</h2>
      <div className="dialog-body">{children}</div>
      <div className="dialog-actions">{actions}</div>
    </dialog>
  )
}
