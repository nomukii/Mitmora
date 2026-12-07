import { describe, expect, it } from 'vitest';
import { createI18n, detectLanguage, resources } from '.';

function keys(value: unknown, prefix = ''): string[] {
  if (typeof value !== 'object' || value === null) return [prefix];
  return Object.entries(value).flatMap(([k, v]) => keys(v, prefix ? `${prefix}.${k}` : k));
}

describe('detectLanguage', () => {
  it('maps any Chinese variant to zh-CN', () => {
    expect(detectLanguage(['zh-TW', 'en-US'])).toBe('zh-CN');
  });

  it('maps English variants to en', () => {
    expect(detectLanguage(['en-GB'])).toBe('en');
  });

  it('skips unsupported languages and falls back to zh-CN', () => {
    expect(detectLanguage(['fr-FR', 'en'])).toBe('en');
    expect(detectLanguage(['ja-JP'])).toBe('zh-CN');
    expect(detectLanguage([])).toBe('zh-CN');
  });
});

describe('translations', () => {
  it('every language defines exactly the same keys', () => {
    const reference = keys(resources['zh-CN'].translation).sort();
    expect(keys(resources.en.translation).sort()).toEqual(reference);
  });

  it('createI18n is ready synchronously in the requested language', () => {
    expect(createI18n('en').t('app.tagline')).toBe(resources.en.translation.app.tagline);
  });
});
