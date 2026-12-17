import { mount } from 'svelte';
import '@fontsource-variable/inter';
import './theme.css';
import App from './App.svelte';

export default mount(App, { target: document.getElementById('app')! });
