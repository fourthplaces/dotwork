// Active rendering-engine inspector adapter registration.
// Swap this binding (or pass another InspectorAdapter) to reuse the entire studio
// Design panel with any other rendering engine without touching UI or domain reducers.

import { particleInspectorAdapter } from '@dotwork/particle-host';
import type { BookDocument, InspectorAdapter } from '@dotwork/particle-host/protocol';

export const activeInspectorAdapter: InspectorAdapter<BookDocument> = particleInspectorAdapter;
