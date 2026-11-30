import { mount } from 'svelte';
import App from './App.svelte';
import { applyTheme } from './lib/theme';
import './styles/base.css';

applyTheme();

const target = document.getElementById('app');
if (!target) throw new Error('#app not found');

export default mount(App, { target });
