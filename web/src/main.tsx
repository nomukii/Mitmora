import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { I18nextProvider } from 'react-i18next';
import { App } from './App';
import { createI18n, detectLanguage } from './i18n';

const container = document.getElementById('root');
if (!container) throw new Error('missing #root element in index.html');

const i18n = createI18n(detectLanguage(navigator.languages));
document.documentElement.lang = i18n.language;

createRoot(container).render(
  <StrictMode>
    <I18nextProvider i18n={i18n}>
      <App />
    </I18nextProvider>
  </StrictMode>,
);
