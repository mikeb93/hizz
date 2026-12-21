import { mount } from 'svelte';
import App from './App.svelte';
import './app.css';

document.title = __APP_NAME__;

const target = document.getElementById('app');
if (!target) throw new Error('Mount point #app is missing');

export default mount(App, { target });
