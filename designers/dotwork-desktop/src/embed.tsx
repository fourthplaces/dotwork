import React from 'react';
import { createRoot } from 'react-dom/client';
import '@dotwork/ui/styles.css';
import '@dotwork/ui/desktop.css';
import { EmbedStudioView } from './components/EmbedStudioView';

createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <EmbedStudioView />
  </React.StrictMode>,
);
