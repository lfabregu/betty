import { mount } from 'svelte';
import '@fontsource-variable/inter';
import './theme.css';
import App from './App.svelte';
import Quick from './Quick.svelte';

// One page, two windows: the full Betty, and the quick offload.
const root = location.hash === '#quick' ? Quick : App;
export default mount(root, { target: document.getElementById('app')! });
