import '@dotwork/ui/styles.css';
import { mountEmbedStudioView } from './components/EmbedStudioView.ts';

const rootEl = document.getElementById('root');
if (rootEl) {
  mountEmbedStudioView(rootEl);
}
