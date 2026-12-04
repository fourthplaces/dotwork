import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

export default defineConfig({
  plugins: [react()],
  server: {
    port: 5185,
    proxy: {
      '/api': 'http://127.0.0.1:8650',
      '/layered': 'http://127.0.0.1:8650',
      '/projects': 'http://127.0.0.1:8650',
      '/references': 'http://127.0.0.1:8650',
      '/render-embed': 'http://127.0.0.1:8650',
      '/render-reader': 'http://127.0.0.1:8650',
      '/shader-lib': 'http://127.0.0.1:8650',
      '/shapes': 'http://127.0.0.1:8650',
      '/sources': 'http://127.0.0.1:8650',
    },
  },
});
