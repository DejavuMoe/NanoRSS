import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

const backend = 'http://127.0.0.1:8080';

export default defineConfig({
  plugins: [svelte()],
  build: {
    outDir: 'dist',
    assetsDir: 'assets',
    emptyOutDir: true,
    target: 'es2022',
    sourcemap: false,
    // Keep every script/style as an external file so CSP `script-src 'self'` holds.
    assetsInlineLimit: 0,
  },
  server: {
    proxy: {
      '/api': backend,
      '/p/': backend,
      '/healthz': backend,
    },
  },
});
