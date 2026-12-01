import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

export default {
  preprocess: vitePreprocess(),
  // window.__svelte is for browser devtools; nothing here reads it.
  compilerOptions: { discloseVersion: false },
};
