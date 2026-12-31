import { useEffect, useRef, useState } from "react";
import { FlagIcon, LANGUAGES, useI18n } from "../i18n";

export function LanguagePicker() {
  const { lang, setLang, t, meta } = useI18n();
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    function onDocClick(e: MouseEvent) {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    }
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape") setOpen(false);
    }
    window.addEventListener("mousedown", onDocClick);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onDocClick);
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);

  return (
    <div className="lang-picker" ref={rootRef}>
      <button
        type="button"
        className={`lang-trigger ${open ? "open" : ""}`}
        aria-haspopup="listbox"
        aria-expanded={open}
        title={t("chooseLanguage")}
        onClick={() => setOpen((v) => !v)}
      >
        <FlagIcon code={lang} />
        <span className="lang-code">{meta.shortLabel}</span>
        <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4">
          <polyline points="6 9 12 15 18 9" />
        </svg>
      </button>

      {open && (
        <div className="lang-menu" role="listbox" aria-label={t("chooseLanguage")}>
          <div className="lang-menu-head">
            <span>{t("chooseLanguage")}</span>
            <span className="mono">{LANGUAGES.length}</span>
          </div>
          <div className="lang-grid">
            {LANGUAGES.map((item) => {
              const active = item.code === lang;
              return (
                <button
                  key={item.code}
                  type="button"
                  role="option"
                  aria-selected={active}
                  className={`lang-option ${active ? "active" : ""}`}
                  onClick={() => {
                    setLang(item.code);
                    setOpen(false);
                  }}
                >
                  <FlagIcon code={item.code} />
                  <div className="lang-labels">
                    <span className="lang-native">{item.nativeName}</span>
                    <span className="lang-en">{item.englishName}</span>
                  </div>
                  {active && (
                    <span className="lang-check" aria-hidden="true">✓</span>
                  )}
                </button>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}
