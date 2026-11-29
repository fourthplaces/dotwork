import { defineConfig } from 'vite';

// The Reader. Its questions to /graphql are passed on to the server.
const api = process.env.API_URL || 'http://localhost:4000';

export default defineConfig({
  server: { host: true, port: 5173, strictPort: true, proxy: { '/graphql': api, '/files': api, '/auth': api } },
});
