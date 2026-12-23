<!-- V106-12 A page or block heading with a quiet subtitle line and an optional Docs link. -->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import Tag from '../../components/Tag.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import { systemIpc } from '../../ipc/system';
  import { errorText } from '../../lib/errors';
  import { toast } from '../../lib/toast.svelte';
  import { type DocsAnchor, docsUrl } from './docsLinks';
  import { type PageId, pageOf } from './registry/pages';

  interface Props {
    title: string;
    /** A quiet word after a title (not beside buttons), such as "Beta", and what it means on hover. */
    tag?: { label: string; hint?: string };
    /** 2: the page heading (h2). 3: a block label (h3). */
    level?: 2 | 3;
    docs?: DocsAnchor;
    /** V103-13 Registry ids for settings search, on the heading. */
    setting?: string;
    /** V110-N9 A settings page's id: its hint (registry/pages.ts, also the sidebar tooltip) opens the subtitle. */
    page?: PageId;
    /** The subtitle (after the page's hint, if any). */
    children?: Snippet;
    /** U7 Buttons beside the page heading (level 2 only). */
    actions?: Snippet;
  }

  let { title, tag, level = 3, docs, setting, page, children, actions }: Props = $props();
  const lead = $derived(page ? (pageOf(page)?.hint ?? '') : '');

  function open(e: MouseEvent) {
    e.preventDefault();
    if (docs) systemIpc.openLink(docsUrl(docs)).catch((err) => toast.error(errorText(err)));
  }
</script>

{#if level === 2 && actions}
  <div class="head">
    <h2 data-setting={setting}>{title}</h2>
    <div class="acts">{@render actions()}</div>
  </div>
{:else if level === 2}<h2 data-setting={setting}>{title}{#if tag}<span class="tag"><Tag {...tag} /></span>{/if}</h2>{:else}<h3 class="label" data-setting={setting}>{title}{#if tag}<span class="tag"><Tag {...tag} /></span>{/if}</h3>{/if}
{#if lead || children || docs}
  <p class="sub">
    {lead}{#if lead && children}{' '}{/if}{@render children?.()}{#if docs}{lead || children ? ' ' : ''}<a
        class="docs" href={docsUrl(docs)} onclick={open} use:tooltip={{ label: 'Docs', hint: 'Opens cyex.app in your browser.' }}>Docs</a>{/if}
  </p>
{/if}

<style>
  h3 {
    margin: 22px 0 2px;
  }
  .tag {
    display: inline-flex;
    margin-left: 8px;
    vertical-align: middle;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px 16px;
    /* b-2 The h2's bottom margin sits on the row, so the title centers on the buttons. */
    margin-bottom: 14px;
    /* V109-F84 Room for the sheet's close button in the top right corner. */
    padding-right: 16px;
  }
  .head h2 {
    margin: 0;
  }
  /* rb-4 No height of its own: the row is the h2's line, so the subtitle sits where it
     does on pages without buttons. The buttons overflow it evenly. */
  .acts {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 0;
  }
  /* V109-F84 A narrow page: the buttons go under the title instead of past the edge. */
  @container (max-width: 780px) {
    .head {
      flex-wrap: wrap;
    }
    .acts {
      flex-wrap: wrap;
      height: auto;
    }
    .head + .sub {
      margin-top: 0;
    }
  }
  h2 + .sub,
  .head + .sub {
    margin: -8px 0 12px;
  }
  .sub {
    margin: 0 0 8px;
    max-width: 64ch;
    color: var(--muted);
    font-size: var(--text-sub);
    line-height: var(--lh);
  }
  .docs {
    color: var(--muted);
    text-decoration: underline;
    text-decoration-color: var(--border-strong);
    text-underline-offset: 2px;
    white-space: nowrap;
  }
  .docs:hover {
    color: var(--text);
    text-decoration-color: currentColor;
  }
</style>
