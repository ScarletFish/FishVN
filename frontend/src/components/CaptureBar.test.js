// @vitest-environment jsdom
import { afterEach, expect, test, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';

const captureScreenshot = vi.fn(() => Promise.resolve());
const openScreenshotDir = vi.fn(() => Promise.resolve());
const listeners = new Map();

vi.mock('../lib/api.js', () => ({
  api: {
    captureScreenshot: (name) => captureScreenshot(name),
    openScreenshotDir: (name) => openScreenshotDir(name),
  },
}));

vi.mock('../lib/events.js', () => ({
  subscribe: async (name, handler) => {
    listeners.set(name, handler);
    return () => listeners.delete(name);
  },
}));

vi.mock('../lib/toast.svelte.js', () => ({ toast: vi.fn() }));

import CaptureBar from './CaptureBar.svelte';

let app = null;

afterEach(() => {
  if (app) unmount(app);
  app = null;
  document.body.innerHTML = '';
  listeners.clear();
  captureScreenshot.mockClear();
  openScreenshotDir.mockClear();
});

async function render() {
  const target = document.createElement('div');
  document.body.append(target);
  app = mount(CaptureBar, { target });
  flushSync();
  await Promise.resolve();
  return [...document.querySelectorAll('.capture-bar__btn')];
}

test('截图条只有截图和打开目录两个按钮', async () => {
  const buttons = await render();
  expect(buttons).toHaveLength(2);
  expect(buttons[0].getAttribute('aria-label')).toBe('截图');
  expect(buttons[1].getAttribute('aria-label')).toBe('打开截图目录');
});

test('收到推送的作品名后截图按钮带上这个名字', async () => {
  const [shot] = await render();
  listeners.get('capture-bar-game')?.('ISLAND');
  flushSync();
  shot.click();
  expect(captureScreenshot).toHaveBeenCalledWith('ISLAND');
});

test('打开目录按钮用当前作品名', async () => {
  const [, dir] = await render();
  listeners.get('session-started')?.({ game_id: 'g1', game_name: '终有一日愿遂彼空' });
  flushSync();
  dir.click();
  expect(openScreenshotDir).toHaveBeenCalledWith('终有一日愿遂彼空');
});
