<script>
  import { tick } from 'svelte';
  import { api } from '../../lib/api.js';
  import { displayHotkey, formatHotkey, isModifierKey } from '../../lib/hotkey.js';
  import { t } from '../../lib/i18n.js';

  let {
    value = null,
    onchange,
    label = 'settings.hotkey',
    validate = async (binding) => api.validateHotkey(binding),
  } = $props();

  let recording = $state(false);
  let error = $state('');
  let fieldEl = $state(null);

  const parts = $derived(displayHotkey(value));

  function start() {
    recording = true;
    error = '';
    tick().then(() => fieldEl?.focus());
  }

  function cancel() {
    recording = false;
    error = '';
  }

  async function commit(binding) {
    try {
      await validate(binding);
      recording = false;
      error = '';
      onchange?.(binding);
    } catch (err) {
      recording = false;
      error = err.message;
    }
  }

  function onKeydown(event) {
    event.preventDefault();
    if (event.key === 'Escape') {
      cancel();
      return;
    }
    if (isModifierKey(event.key)) return;
    const binding = formatHotkey(event);
    if (!binding) {
      error = t('settings.hotkeyNeedModifier');
      return;
    }
    commit(binding);
  }

  function clear() {
    cancel();
    onchange?.(null);
  }
</script>

<div class="hotkey-field-wrap">
  <div class="hotkey-field-line">
    <div class="hotkey-field" bind:this={fieldEl} tabindex="0" role="button" aria-label={t(label)}
      class:recording class:unset={!recording && !parts}
      data-keyboard-layer={recording ? '' : undefined}
      onclick={recording ? undefined : start} onkeydown={onKeydown}>
      {#if recording}
        <span class="hotkey-field__recording">{t('settings.hotkeyRecording')}</span>
        <span class="hotkey-field__hint">{t('settings.hotkeyCancel')}</span>
      {:else if parts}
        {#each parts.split(' + ') as part, i}
          {#if i > 0}<span class="hotkey-field__plus">+</span>{/if}
          <kbd class="hotkey-field__key">{part}</kbd>
        {/each}
      {:else}
        <span class="hotkey-field__empty">{t('settings.hotkeyUnset')}</span>
      {/if}
    </div>
    {#if !recording && parts}
      <button type="button" class="hotkey-field__clear" onclick={clear}>{t('settings.hotkeyClear')}</button>
    {/if}
  </div>
  {#if error}
    <p class="hotkey-field__error">{error}</p>
  {/if}
</div>

<style>
  .hotkey-field-wrap {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-1);
  }
  .hotkey-field-line {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }
  .hotkey-field {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    min-width: 120px;
    padding: var(--space-1) var(--space-2);
    border: 1px solid var(--border-default);
    border-radius: var(--radius-md);
    background: var(--bg-surface);
    cursor: pointer;
    transition: border-color var(--duration-fast) var(--ease-out);
  }
  .hotkey-field:hover,
  .hotkey-field:focus-visible {
    border-color: var(--border-strong);
    outline: none;
  }
  .hotkey-field.recording {
    border-color: var(--accent);
  }
  .hotkey-field.unset {
    justify-content: center;
    border-style: dashed;
  }
  .hotkey-field__key {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    color: var(--fg-default);
  }
  .hotkey-field__plus {
    font-size: var(--text-xs);
    color: var(--fg-muted);
  }
  .hotkey-field__empty,
  .hotkey-field__recording {
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .hotkey-field.recording .hotkey-field__recording {
    color: var(--accent);
  }
  .hotkey-field__hint {
    margin-left: auto;
    font-size: var(--text-xs);
    color: var(--fg-muted);
  }
  .hotkey-field__clear {
    flex-shrink: 0;
    padding: 0;
    border: 0;
    background: none;
    font-size: var(--text-xs);
    color: var(--fg-muted);
    cursor: pointer;
    transition: color var(--duration-fast) var(--ease-out);
  }
  .hotkey-field__clear:hover {
    color: var(--fg-default);
  }
  .hotkey-field__error {
    margin: var(--space-1) 0 0;
    font-size: var(--text-xs);
    color: var(--error);
  }
</style>
