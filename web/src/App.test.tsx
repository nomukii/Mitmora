import { render, screen } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import { describe, expect, it } from 'vitest';
import { App } from './App';
import { createI18n, type Language } from './i18n';

function renderIn(language: Language) {
  render(
    <I18nextProvider i18n={createI18n(language)}>
      <App />
    </I18nextProvider>,
  );
}

describe('App', () => {
  it('renders Chinese text when the language is zh-CN', () => {
    renderIn('zh-CN');
    expect(screen.getByText('原生 Rust 抓包调试代理')).toBeInTheDocument();
  });

  it('renders English text when the language is en', () => {
    renderIn('en');
    expect(screen.getByText('A native Rust intercepting proxy for debugging')).toBeInTheDocument();
  });
});
