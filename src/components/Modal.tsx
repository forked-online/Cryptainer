import { useId, useLayoutEffect, useRef, type FormEvent, type ReactNode } from 'react';
import { Notice } from './Notice';

interface Props {
  title: string;
  onClose: () => void;
  children: ReactNode;
  /** Buttons, main one first. Each platform places them its own way. */
  actions: ReactNode;
  onSubmit?: () => void;
  /** Step shown above the content, out of three. */
  step?: number;
  /** Always in view, between the content and the buttons. */
  pinned?: ReactNode;
}

/** A native dialog: the browser traps focus, handles Escape and restores focus. */
export function Modal({ title, onClose, children, actions, onSubmit, step, pinned }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const id = useId();
  // Closed before it leaves the page, or the browser can't give the focus back.
  useLayoutEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    // Opening focuses the first thing that can be, which may be the scrolling area.
    dialog?.querySelector<HTMLElement>('[data-autofocus]')?.focus();
    return () => dialog?.close();
  }, []);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    onSubmit?.();
  };
  return (
    <dialog
      ref={ref}
      className="modal"
      aria-labelledby={id}
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
    >
      <form onSubmit={submit} noValidate>
        <h2 id={id}>{title}</h2>
        {step && (
          <div className="steps" role="img" aria-label={`Step ${step} of 3`}>
            {[1, 2, 3].map((i) => (
              <i key={i} className={i <= step ? 'on' : ''} />
            ))}
          </div>
        )}
        <div className="modal-body">{children}</div>
        {pinned && <div className="modal-pinned">{pinned}</div>}
        <div className="modal-actions">{actions}</div>
      </form>
      <Notice />
    </dialog>
  );
}
