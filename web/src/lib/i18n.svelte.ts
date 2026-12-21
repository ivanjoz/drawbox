/**
 * UI language. Every user-visible string is written in both languages next to
 * where it is used, either as a component or, where a plain string is needed
 * (attributes, toasts, confirm dialogs), through `tr`:
 *
 *   <T es="Nuevo diagrama" en="New diagram" />
 *   <button title={tr({ es: 'Deshacer', en: 'Undo' })}>
 *
 * Both read `i18n.lang`, so markup re-renders when the language changes.
 */

export type Lang = 'es' | 'en';
export type Text = { es: string; en: string };

const STORAGE_KEY = 'drawbox_lang';

/** The browser's preferred language: Spanish for any `es-*`, otherwise English. */
function browserLang(): Lang {
  if (typeof navigator === 'undefined') return 'es';
  const prefs = navigator.languages?.length ? navigator.languages : [navigator.language];
  for (const tag of prefs) {
    const base = tag?.toLowerCase().split('-')[0];
    if (base === 'es' || base === 'en') return base;
  }
  return 'en';
}

/** The language picked with the toggle, else the browser's. */
function initialLang(): Lang {
  try {
    const v = localStorage.getItem(STORAGE_KEY);
    if (v === 'es' || v === 'en') return v;
  } catch {
    // No storage (SSR, privacy mode): use the browser's language.
  }
  return browserLang();
}

export const i18n = $state({ lang: initialLang() });

export function setLang(lang: Lang) {
  i18n.lang = lang;
  try {
    localStorage.setItem(STORAGE_KEY, lang);
  } catch {
    // Not persisted; the choice still applies to this session.
  }
}

/** The active language's text; a plain string (not translated) is returned as-is. */
export function tr(text: Text | string): string {
  return typeof text === 'string' ? text : text[i18n.lang];
}

/** Locale tag for dates and numbers. */
export const locale = () => (i18n.lang === 'es' ? 'es-ES' : 'en-US');
