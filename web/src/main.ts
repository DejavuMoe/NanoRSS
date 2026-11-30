import { mount } from 'svelte';
import App from './App.svelte';
import { i18n } from './lib/i18n.svelte';
import { applyTheme } from './lib/theme.svelte';
import { installUi } from './lib/ui.svelte';
import './styles/tokens.css';
import './styles/app.css';

applyTheme();
installUi();

const target = document.getElementById('app');
if (!target) throw new Error('#app not found');

// The English catalog (if needed) arrives before the first paint, so the language never flips.
void i18n.set(i18n.pref).then(() => mount(App, { target }));
