import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App.tsx';
import { Gate } from './Gate.tsx';
import { Kit } from './Kit.tsx';
import './ui.css';
import './styles.css';

// #/kit shows the kit by itself; everything else is the Studio, behind its door
createRoot(document.getElementById('root')!).render(<StrictMode>{location.hash === '#/kit' ? <Kit /> : <Gate><App /></Gate>}</StrictMode>);
