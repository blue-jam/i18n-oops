// Keep the shapes in sync with app/icon.svg.
export function Logo() {
  return (
    <svg className="mark" viewBox="0 0 32 32" aria-hidden="true" focusable="false">
      <rect width="32" height="32" rx="8" fill="#f4d35e"/>
      <rect x="9" y="6" width="14" height="20" fill="none" stroke="#2a1a36" strokeWidth="2.5"/>
      <path d="M13 13.5a3 3 0 1 1 4.6 2.6c-1.1.7-1.6 1.2-1.6 2.4" fill="none" stroke="#2a1a36" strokeWidth="2.2"/>
      <circle cx="16" cy="22" r="1.5" fill="#2a1a36"/>
    </svg>
  );
}
