import { useEffect, useRef } from "react";

export interface Tab<K extends string> {
  key: K;
  label: string;
}

/**
 * Page navigation. Arrow keys move between tabs, as screen readers and
 * keyboard users expect of a tab list (NFR-2.6), and Ctrl + number jumps
 * straight to a page from anywhere in the window.
 */
export default function Tabs<K extends string>({
  tabs,
  active,
  onChange,
}: {
  tabs: Tab<K>[];
  active: K;
  onChange: (k: K) => void;
}) {
  const refs = useRef<(HTMLButtonElement | null)[]>([]);

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey) return;
      const n = Number(e.key);
      if (Number.isInteger(n) && n >= 1 && n <= tabs.length) {
        e.preventDefault();
        onChange(tabs[n - 1].key);
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [tabs, onChange]);

  function onArrow(e: React.KeyboardEvent, i: number) {
    const step = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    const next = (i + step + tabs.length) % tabs.length;
    onChange(tabs[next].key);
    refs.current[next]?.focus();
  }

  return (
    <nav className="tabs" role="tablist" aria-label="Pages">
      {tabs.map((t, i) => (
        <button
          key={t.key}
          ref={(el) => {
            refs.current[i] = el;
          }}
          role="tab"
          id={`tab-${t.key}`}
          aria-selected={active === t.key}
          aria-controls={`page-${t.key}`}
          tabIndex={active === t.key ? 0 : -1}
          className={active === t.key ? "tab on" : "tab"}
          onClick={() => onChange(t.key)}
          onKeyDown={(e) => onArrow(e, i)}
          title={`Ctrl + ${i + 1}`}
        >
          {t.label}
        </button>
      ))}
    </nav>
  );
}
