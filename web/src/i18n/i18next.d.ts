import 'i18next';
import type zhCN from './locales/zh-CN.json';

// Makes `t('...')` keys type-checked against the default (zh-CN) catalogue.
declare module 'i18next' {
  interface CustomTypeOptions {
    defaultNS: 'translation';
    resources: { translation: typeof zhCN };
  }
}
