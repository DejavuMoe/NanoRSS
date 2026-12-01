<script lang="ts">
  // Password with a show/hide toggle inside the same box; the toggle keeps one name and reports aria-pressed.
  // A secret is never corrected, capitalised or spell-checked, whether it is shown or not.
  import type { HTMLInputAttributes } from 'svelte/elements';
  import { tr } from '../lib/i18n.svelte';
  import Icon from './Icon.svelte';

  let {
    id,
    value = $bindable(''),
    name,
    autocomplete,
    required = false,
    minlength,
    placeholder,
    enterkeyhint,
    'aria-describedby': describedby,
    'data-differs': differs,
  }: {
    id: string;
    value?: string;
    name?: string;
    autocomplete: HTMLInputAttributes['autocomplete'];
    required?: boolean;
    minlength?: number;
    placeholder?: string;
    enterkeyhint?: HTMLInputAttributes['enterkeyhint'];
    'aria-describedby'?: string;
    /** The id of a field this one must differ from (lib/validate.svelte.ts). */
    'data-differs'?: string;
  } = $props();
  let shown = $state(false);
</script>

<span class="pw"
  ><input
    class="input pw__input"
    {id}
    type={shown ? 'text' : 'password'}
    bind:value
    {name}
    {autocomplete}
    {required}
    {minlength}
    {placeholder}
    {enterkeyhint}
    aria-describedby={describedby}
    data-differs={differs}
    autocorrect="off"
    autocapitalize="none"
    spellcheck="false"
  /><button
    type="button"
    class="pw__toggle"
    aria-label={tr('显示密码')}
    data-tip={tr('显示密码')}
    aria-pressed={shown}
    onclick={() => (shown = !shown)}><Icon id={shown ? 'eye-off' : 'eye'} /></button
  ></span
>
