// @vitest-environment jsdom
import { afterEach, beforeEach, expect, test } from 'vitest';

import { enterLayer, layerCount } from './modal-layer.js';

let app;

beforeEach(() => {
  document.body.innerHTML = '<div id="app"></div>';
  app = document.getElementById('app');
});

afterEach(() => {
  document.body.innerHTML = '';
});

test('第一个浮层让背景进入 inert', () => {
  const leave = enterLayer();

  expect(app.hasAttribute('inert')).toBe(true);
  expect(layerCount()).toBe(1);

  leave();
});

test('内层浮层关闭不解除外层的 inert', () => {
  const leaveOuter = enterLayer();
  const leaveInner = enterLayer();

  leaveInner();
  expect(app.hasAttribute('inert')).toBe(true);
  expect(layerCount()).toBe(1);

  leaveOuter();
  expect(app.hasAttribute('inert')).toBe(false);
});

test('重复离开同一层不会把计数减成负', () => {
  const leave = enterLayer();

  leave();
  leave();

  expect(layerCount()).toBe(0);
  expect(app.hasAttribute('inert')).toBe(false);
});
