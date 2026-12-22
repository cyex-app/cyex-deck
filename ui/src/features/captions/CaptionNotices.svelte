<!-- Captions pass 7: names, authors and licences of the caption models and their runtime. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import Dialog from '../../components/Dialog.svelte';
  import { systemIpc } from '../../ipc/system';
  import { errorText } from '../../lib/errors';
  import { toast } from '../../lib/toast.svelte';
  import { t } from './captionText';
  import { noticesFor } from './notices';

  let { offered, onclose }: { offered: string[]; onclose: () => void } = $props();
  const open = (url: string) => void systemIpc.openLink(url).catch((e) => toast.error(errorText(e)));
</script>

<Dialog title={t.licencesTitle} width={560} {onclose}>
  <p class="lead">{t.licencesLead}</p>
  <ul>
    {#each noticesFor(offered) as n (n.name)}
      <li>
        <span class="use">{n.use}</span>
        <strong>{n.name}</strong>
        <span class="by">{t.by} {n.author}</span>
        <span class="links">
          <Button small variant="link" hit onclick={() => open(n.licenceUrl)}>{n.licence}</Button>
          <Button small variant="link" hit onclick={() => open(n.source)}>{t.sourcePage}</Button>
        </span>
        {#if n.changed}<span class="sub">{t.changed} {n.changed}</span>{/if}
        {#if n.note}<span class="sub">{n.note}</span>{/if}
      </li>
    {/each}
  </ul>
</Dialog>

<style>
  .lead {
    margin: 0 0 4px;
    color: var(--muted);
    font-size: var(--text-sub);
    line-height: var(--lh);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: grid;
    gap: 2px;
    padding: 10px 0;
    border-bottom: 1px solid var(--border);
    overflow-wrap: anywhere;
  }
  li:last-child {
    border-bottom: 0;
  }
  .use,
  .sub {
    color: var(--muted);
    font-size: var(--text-sub);
    line-height: 1.4;
  }
  .links {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 14px;
  }
</style>
