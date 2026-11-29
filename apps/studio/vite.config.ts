import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

// The Studio. Its questions to /graphql, and its requests for files, are passed on to the server.
const api = process.env.API_URL || 'http://localhost:4000';

export default defineConfig({
  base: process.env.BASE || '/',
  plugins: [react()],
  server: { host: true, port: 5174, strictPort: true, proxy: { '/graphql': api, '/files': api, '/auth': api, '/data': api, '/still': api } },
});
