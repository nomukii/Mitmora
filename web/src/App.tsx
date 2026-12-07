import { useTranslation } from 'react-i18next';

/** Root component. Placeholder until the flow list UI (milestone M5). */
export function App() {
  const { t } = useTranslation();
  return (
    <main>
      <h1>{t('app.name')}</h1>
      <p>{t('app.tagline')}</p>
      <p>{t('app.status')}</p>
    </main>
  );
}
