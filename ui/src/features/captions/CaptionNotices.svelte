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
  /** The text shown instead of the list. */
  let reading = $state.raw<{ title: string; text: string }>();
  // From the app itself, so it works offline.
  async function read(title: string, file: string) {
    try {
      const r = await fetch(`/licences/${file}`);
      if (!r.ok || r.headers.get('content-type')?.includes('html')) throw new Error();
      reading = { title, text: await r.text() };
    } catch {
      toast.error(t.noText);
    }
  }
  const open = (url: string) => void systemIpc.openLink(url).catch((e) => toast.error(errorText(e)));
</script>

<Dialog title={reading?.title ?? t.licencesTitle} width={reading ? 720 : 560} {onclose}>
  {#if reading}
    <Button small icon="chevronLeft" onclick={() => (reading = undefined)}>{t.back}</Button>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (it scrolls by keyboard) -->
    <pre tabindex="0">{reading.text}</pre>
  {:else}
  <p class="lead">{t.licencesLead}</p>
  <ul>
    {#each noticesFor(offered) as n (n.name)}
      <li>
        <span class="use">{n.use}</span>
        <strong>{n.name}</strong>
        <span class="by">{t.by} {n.author}</span>
        <span class="links">
          <Button small variant="link" hit onclick={() => void read(n.licence, n.text)}>{n.licence}</Button>
          {#if n.more}{@const more = n.more}<Button small variant="link" hit onclick={() => void read(`${n.name}: ${more.label.toLowerCase()}`, more.text)}>{more.label}</Button>{/if}
          <Button small variant="link" hit onclick={() => open(n.source)}>{t.sourcePage}</Button>
          {#if n.also}{@const also = n.also}<Button small variant="link" hit onclick={() => open(also.url)}>{also.label}</Button>{/if}
        </span>
        {#if n.changed}<span class="sub">{t.changed} {n.changed}</span>{/if}
        {#if n.note}<span class="sub">{n.note}</span>{/if}
      </li>
    {/each}
  </ul>
  {/if}
</Dialog>

<style>
  pre {
    max-height: min(62vh, 640px);
    margin: 10px 0 0;
    padding: 10px 12px;
    overflow: auto;
    overscroll-behavior: contain;
    background: var(--surface);
    border-radius: var(--r-control);
    font: 12px/1.5 var(--font-mono);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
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
