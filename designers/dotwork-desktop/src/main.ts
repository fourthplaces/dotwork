import '@dotwork/ui/styles.css';
import { mountDesktopApp } from './App.ts';

const rootEl = document.getElementById('root');
if (rootEl) {
  mountDesktopApp(rootEl);
}
