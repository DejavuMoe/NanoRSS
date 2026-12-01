import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

export default {
  preprocess: vitePreprocess(),
  // discloseVersion: window.__svelte is for browser devtools; nothing here reads it.
  // runes: every component is written with runes; saying so keeps the legacy-mode helpers out of the bundle.
  compilerOptions: { discloseVersion: false, runes: true },
};
