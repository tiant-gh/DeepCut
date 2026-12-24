// SPDX-License-Identifier: MIT OR Apache-2.0

import { isTauri } from '@tauri-apps/api/core';
import { mount } from 'svelte';
import App from './App.svelte';
import './app.css';
import { applyAppearance } from './lib/shelf.svelte';

applyAppearance();

if (isTauri() && navigator.platform.startsWith('Mac')) {
  document.documentElement.classList.add('mac');
}

const target = document.getElementById('app');
if (target === null) {
  throw new Error('Missing #app mount point');
}

export default mount(App, { target });
