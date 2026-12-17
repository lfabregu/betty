import en from '../i18n/en.json';
import fr from '../i18n/fr.json';

const dictionaries = { en, fr } as const;
export type Lang = keyof typeof dictionaries;
export const languages: Lang[] = ['en', 'fr'];

function initial(): Lang {
  const saved = localStorage.getItem('betty.lang');
  if (saved === 'en' || saved === 'fr') return saved;
  return navigator.language.startsWith('fr') ? 'fr' : 'en';
}

export const i18n = $state({ lang: initial() });

export function setLang(lang: Lang) {
  i18n.lang = lang;
  localStorage.setItem('betty.lang', lang);
}

/** Translate a key; `{name}` placeholders are filled from `vars`. */
export type Key = keyof typeof en;

export function t(key: Key, vars: Record<string, string | number> = {}): string {
  const dict = dictionaries[i18n.lang] as Record<string, string>;
  const one = vars.n === 1 ? `${key}.one` : null;
  const text: string = (one && dict[one]) || dict[key] || (en as Record<string, string>)[key] || key;
  return text.replace(/\{(\w+)\}/g, (_, k) => String(vars[k] ?? ''));
}
