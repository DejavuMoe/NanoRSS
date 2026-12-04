<script lang="ts">
  // Something could not be loaded: the reason and Retry, in the place of what is missing. One block for a list,
  // an article and a settings page. Retry is busy while it runs; the block stays until there is an answer.
  // `detail` is the server's own words when the reason is ours (see lib/errors.ts): smaller, under it.
  import { tr } from '../lib/i18n.svelte';
  import { Task } from '../lib/task.svelte';
  import Icon from './Icon.svelte';
  import Notice from './Notice.svelte';

  let { title, body, detail = null, retry }: { title: string; body: string; detail?: string | null; retry: () => unknown } = $props();
  const trying = new Task();
</script>

<div class="failure">
  <Notice kind="danger" role="alert" {title} {body}>{#if detail}<span class="notice__detail">{detail}</span>{/if}</Notice>
  <button type="button" class="btn btn--sm" aria-busy={trying.busy || undefined} onclick={() => trying.run(async () => retry())}
    ><Icon id="refresh" /><span class="btn__label">{tr('重试')}</span></button
  >
</div>
