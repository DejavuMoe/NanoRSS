<script lang="ts">
  import { tr } from '../lib/i18n.svelte';
  import { HELP } from '../lib/keyboard';
  import { shell } from '../lib/stores/shell.svelte';
  import IconButton from '../ui/IconButton.svelte';
  import Keys from '../ui/Keys.svelte';
  import Modal from '../ui/Modal.svelte';
</script>

<Modal open={shell.dialog === 'help'} cls="dialog dialog--wide" labelledby="help-title" onclose={() => shell.close()}>
  <div class="dialog__head">
    <h1 id="help-title">{tr('键盘快捷键')}</h1>
    <IconButton icon="x" label={tr('关闭')} key="Esc" onclick={() => shell.close()} />
  </div>
  <div class="dialog__body">
    <div class="shortcuts-grid">
      {#each HELP as [group, rows] (group)}
        <div>
          <h2 class="shortcuts__group">{tr(group)}</h2>
          <dl class="shortcuts">
            {#each rows as [keys, text] (text)}
              <div class="shortcuts__row">
                <dt>{tr(text)}</dt>
                <dd><Keys {keys} /></dd>
              </div>
            {/each}
          </dl>
        </div>
      {/each}
    </div>
  </div>
  <div class="dialog__foot">
    <span class="field__hint">{tr('可在「设置」的「通用」中关闭快捷键。')}</span>
    <button type="button" class="btn" onclick={() => shell.close()}>{tr('关闭')}</button>
  </div>
</Modal>
