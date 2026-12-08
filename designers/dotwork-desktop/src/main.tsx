import React from 'react';
import { createRoot } from 'react-dom/client';
import '@dotwork/ui/styles.css';
import '@dotwork/ui/desktop.css';
import { App } from './App.tsx';

createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
