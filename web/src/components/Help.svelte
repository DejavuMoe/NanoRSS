<script lang="ts">
  import { HELP } from '../lib/keyboard';

  let { onclose }: { onclose: () => void } = $props();
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<div class="overlay" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="card dialog" role="dialog" aria-modal="true" aria-labelledby="help-title">
    <h2 id="help-title">键盘快捷键</h2>
    <dl>
      {#each HELP as [keys, what] (keys)}
        <dt><kbd>{keys}</kbd></dt>
        <dd>{what}</dd>
      {/each}
    </dl>
    <p class="muted">可在 设置 → 通用 中关闭快捷键。</p>
    <button onclick={onclose}>关闭</button>
  </div>
</div>

<style>
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 0.35rem 1rem;
    margin: 1rem 0;
  }
  dt,
  dd {
    margin: 0;
  }
  kbd {
    font-family: var(--mono);
    font-size: 0.85rem;
    padding: 0.05rem 0.35rem;
    border: 1px solid var(--border);
    border-radius: 4px;
    background: var(--surface);
  }
</style>
