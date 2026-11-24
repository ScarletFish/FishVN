import { mount } from 'svelte';
import './css/styles.css';
import App from './App.svelte';
import CaptureBar from './components/CaptureBar.svelte';
import { useScrollbars } from './lib/scrollbars.js';
import { useNarrowTier } from './lib/narrow.js';
import { report } from './lib/frontend-log.js';
import { listen } from '@tauri-apps/api/event';
import { syncFromStorage } from './lib/theme.js';

const isTauri = '__TAURI_INTERNALS__' in window;
const isCaptureBar = new URLSearchParams(window.location.search).get('window') === 'capture-bar';

window.addEventListener('error', (e) => {
  report('error', `未捕获异常：${e.message}（${e.filename}:${e.lineno}）`);
});
window.addEventListener('unhandledrejection', (e) => {
  report('error', `未处理的 Promise 拒绝：${e.reason}`);
});

const splash = window.__splash;

if (isCaptureBar) {
  document.getElementById('splash')?.remove();
  syncFromStorage();
  if (isTauri) {
    listen('theme-changed', () => syncFromStorage());
  }
} else if (isTauri) {
  const readyTimeout = setTimeout(() => {
    report('warn', '8 秒兜底：app:ready 未按时到达');
    splash?.ready();
  }, 8000);
  window.addEventListener(
    'app:ready',
    () => {
      clearTimeout(readyTimeout);
      splash?.ready();
    },
    { once: true }
  );
} else {
  document.getElementById('splash')?.remove();
}

const app = mount(isCaptureBar ? CaptureBar : App, {
  target: document.getElementById('app'),
});

if (!isCaptureBar) {
  useScrollbars(document.querySelector('.shell__main'));
  useNarrowTier(document.querySelector('.shell__main'));
}

export default app;
