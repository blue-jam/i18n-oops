"use client";

import { useId, useRef, useState, type KeyboardEvent, type MouseEvent, type ReactNode } from "react";

export function HeaderNavigation({ label, children }: { label: string; children: ReactNode }) {
  const navigationId = useId();
  const toggle = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);

  function closeMenu() {
    setOpen(false);
    toggle.current?.focus();
  }

  function handleKeyDown(event: KeyboardEvent) {
    if (!open || event.key !== "Escape" || !toggle.current?.getClientRects().length) return;
    event.preventDefault();
    closeMenu();
  }

  function handleLinkClick(event: MouseEvent<HTMLElement>) {
    if (!open || !toggle.current?.getClientRects().length) return;
    if (event.button !== 0 || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    if (event.target instanceof Element && event.target.closest("a[href]")) closeMenu();
  }

  return (
    <>
      <button
        ref={toggle}
        type="button"
        className="button navigation-toggle"
        aria-label={label}
        aria-expanded={open}
        aria-controls={navigationId}
        onClick={() => setOpen(!open)}
        onKeyDown={handleKeyDown}
      >
        <span className="navigation-toggle-icon" aria-hidden="true"><span /></span>
      </button>
      <nav id={navigationId} className="navigation" aria-label={label} onClick={handleLinkClick} onKeyDown={handleKeyDown}>
        {children}
      </nav>
    </>
  );
}
