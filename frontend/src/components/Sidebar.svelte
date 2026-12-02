<script>
  import Icon from './Icon.svelte';
  import { ripple } from '../lib/ripple.js';

  let { items = [], bottom = [], current = $bindable(), onnavigate, collapsed = false } = $props();
</script>

<aside class="sidebar" class:collapsed inert={collapsed} aria-hidden={collapsed}>
  <nav class="sidebar-nav">
    {#each items as item, i (item.id)}
      <button
        class="nav-btn"
        class:active={current === item.id}
        data-tip={item.tip ?? item.label}
        data-tip-key={i + 1}
        aria-label={item.label}
        aria-current={current === item.id ? 'page' : undefined}
        use:ripple
        onmousedown={(event) => event.preventDefault()}
        onclick={() => {
          onnavigate?.();
          current = item.id;
        }}
      >
        <Icon name={item.icon} size="xl" />
        {#if item.dot}
          <span class="nav-btn__dot" class:is-done={item.dot === 'done'} aria-hidden="true"></span>
        {/if}
      </button>
    {/each}
  </nav>

  <div class="sidebar-bottom">
    {#each bottom as item (item.id)}
      <button
        class="nav-btn"
        class:active={current === item.id}
        data-tip={item.label}
        aria-label={item.label}
        aria-current={current === item.id ? 'page' : undefined}
        use:ripple
        onmousedown={(event) => event.preventDefault()}
        onclick={item.onclick}
      >
        <Icon name={item.icon} size="xl" />
      </button>
    {/each}
  </div>
</aside>
