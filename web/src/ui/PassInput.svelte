<script lang="ts">
  // Password with a show/hide toggle inside the same box; the toggle keeps one name and reports aria-pressed.
  import type { HTMLInputAttributes } from 'svelte/elements';
  import { tr } from '../lib/i18n.svelte';
  import Icon from './Icon.svelte';

  let { id, value = $bindable(''), ...rest }: { id: string; value?: string } & HTMLInputAttributes = $props();
  let shown = $state(false);
</script>

<span class="pw"
  ><input class="input pw__input" {id} type={shown ? 'text' : 'password'} bind:value {...rest} /><button
    type="button"
    class="pw__toggle"
    aria-label={tr('显示密码')}
    data-tip={tr('显示密码')}
    aria-pressed={shown}
    onclick={() => (shown = !shown)}><Icon id={shown ? 'eye-off' : 'eye'} /></button
  ></span
>
