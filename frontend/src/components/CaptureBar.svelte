<script>
  import { onMount } from 'svelte';
  import { api } from '../lib/api.js';
  import { subscribe } from '../lib/events.js';
  import Icon from './Icon.svelte';

  let gameName = $state('');

  onMount(() => {
    let offName;
    let offStart;
    let disposed = false;
    subscribe('capture-bar-game', (name) => {
      gameName = name;
    }).then((off) => {
      if (disposed) off();
      else offName = off;
    });
    subscribe('session-started', (e) => {
      gameName = e.game_name ?? '';
    }).then((off) => {
      if (disposed) off();
      else offStart = off;
    });
    return () => {
      disposed = true;
      offName?.();
      offStart?.();
    };
  });

  function capture() {
    if (gameName) api.captureScreenshot(gameName).catch(() => {});
  }

  function openDir() {
    if (gameName) api.openScreenshotDir(gameName).catch(() => {});
  }
</script>

<div class="capture-bar">
  <button
    type="button"
    class="capture-bar__btn"
    aria-label="截图"
    onclick={capture}
  >
    <Icon name="camera" size="md" weight="bold" />
  </button>
  <button
    type="button"
    class="capture-bar__btn"
    aria-label="打开截图目录"
    onclick={openDir}
  >
    <Icon name="folder" size="md" weight="bold" />
  </button>
</div>

<style>
  .capture-bar {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    width: 24px;
    height: 64px;
    padding: 3px 0;
    box-sizing: border-box;
    background: var(--bg-surface);
    border: 1px solid var(--border-default);
    border-radius: 6px;
  }

  .capture-bar__btn {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 24px;
    padding: 0;
    margin: 0;
    border: 0;
    border-radius: 3px;
    background: transparent;
    color: var(--fg-secondary);
    cursor: pointer;
  }

  .capture-bar__btn:hover {
    background: var(--bg-hover);
    color: var(--accent);
  }
</style>
