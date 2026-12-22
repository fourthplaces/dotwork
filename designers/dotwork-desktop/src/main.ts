/// <reference types="vite/client" />
import '@dotwork/ui/styles.css';
import { mountParaglide } from '@fourthplaces/paraglide';
import { mountDesktopApp } from './App.ts';

const rootEl = document.getElementById('root');
if (rootEl) {
  mountDesktopApp(rootEl);
}

const paraglideUrl = import.meta.env.VITE_PARAGLIDE_URL as string | undefined;
if (import.meta.env.DEV || paraglideUrl) {
  mountParaglide({
    projectId: 'dotwork-studio',
    repo: 'fourthplaces/dotwork',
    endpoint: paraglideUrl || '/__paraglide',
    mode: paraglideUrl ? (import.meta.env.MODE === 'production' ? 'prod' : 'staging') : 'dev',
    theme: 'dark',
    authToken: import.meta.env.VITE_PARAGLIDE_TOKEN as string | undefined,
  });
}
