<script>
  import { ripple } from '../../lib/ripple.js';

  let { sections = [], active = '', ongoto } = $props();
</script>

<nav class="settings-nav">
  {#each sections as section (section.id)}
    <button
      type="button"
      class="settings-nav__item"
      class:active={active === section.id}
      aria-current={active === section.id ? 'true' : undefined}
      use:ripple
      onclick={() => ongoto?.(section.id)}
    >
      {section.label}
    </button>
  {/each}
</nav>

<style>
  .settings-nav {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .settings-nav__item {
    position: relative;
    overflow: hidden;
    padding: var(--space-2) var(--space-3);
    font-family: var(--font-sans);
    font-size: var(--text-sm);
    font-weight: var(--fw-normal);
    color: var(--fg-muted);
    text-align: left;
    background: none;
    border: none;
    border-radius: var(--radius-sm);
    cursor: pointer;
    transition:
      color var(--duration-fast) var(--ease-out),
      background-color var(--duration-fast) var(--ease-out);
  }

  .settings-nav__item:hover,
  .settings-nav__item.active:hover {
    color: var(--fg-default);
    background: var(--bg-nav-hover);
  }

  .settings-nav__item.active {
    color: var(--fg-default);
    font-weight: var(--fw-medium);
    background: var(--bg-nav-active);
  }

  .settings-nav__item:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: -2px;
  }
</style>
