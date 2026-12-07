import i18next, { type i18n } from 'i18next';
import { initReactI18next } from 'react-i18next';
import en from './locales/en.json';
import zhCN from './locales/zh-CN.json';

/** Languages the UI is translated into. */
export const SUPPORTED_LANGUAGES = ['zh-CN', 'en'] as const;

/** A supported UI language. */
export type Language = (typeof SUPPORTED_LANGUAGES)[number];

/** Used when none of the user's preferred languages is supported. */
export const DEFAULT_LANGUAGE: Language = 'zh-CN';

/** All translation resources, keyed by language. */
export const resources = {
  'zh-CN': { translation: zhCN },
  en: { translation: en },
} as const;

/** Picks the first supported language from the browser preferences (`navigator.languages`). */
export function detectLanguage(preferred: readonly string[]): Language {
  for (const tag of preferred) {
    const lower = tag.toLowerCase();
    if (lower === 'zh' || lower.startsWith('zh-')) return 'zh-CN';
    if (lower === 'en' || lower.startsWith('en-')) return 'en';
  }
  return DEFAULT_LANGUAGE;
}

/** Creates an isolated, synchronously initialised i18next instance. */
export function createI18n(language: Language): i18n {
  const instance = i18next.createInstance();
  void instance.use(initReactI18next).init({
    resources,
    lng: language,
    fallbackLng: DEFAULT_LANGUAGE,
    initAsync: false,
    interpolation: { escapeValue: false },
  });
  return instance;
}
