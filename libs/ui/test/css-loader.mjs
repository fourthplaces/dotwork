// Minimal Node ESM hook so `tsx --test` can import compiled `.pc.dom.ts` modules that side-effect import `.pc.css`.
import { registerHooks } from 'node:module';

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.css')) {
      return { format: 'module', source: 'export {};\n', shortCircuit: true };
    }
    return nextLoad(url, context);
  },
});
