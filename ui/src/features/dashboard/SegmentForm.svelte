<!-- V114-20 A planned stream's fields, for a new one or a change: title, category (searched
     as you type), start date and time in your own zone, length, and whether it repeats every
     week. The first thing wrong shows under the fields. Whether it repeats can't change later. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import Checkbox from '../../components/Checkbox.svelte';
  import type { CategoryHit } from '../../ipc/bindings/CategoryHit';
  import { dashIpc } from '../../ipc/dashboard';
  import { enterKey } from '../../lib/keys';
  import { focusIn, onEscape } from '../streammanager/onEscape';
  import { formProblem, type SegmentForm, TITLE_MAX } from './schedule';

  interface Props {
    start: SegmentForm;
    /** The category's name for `start.categoryId`, to show before anything is searched. */
    categoryName: string;
    /** A stream that exists: it can't change whether it repeats or lose its category. */
    editing: boolean;
    zone: string;
    account: string | null;
    busy: boolean;
    /** The form, and the category name picked. */
    onsave: (form: SegmentForm) => void;
    oncancel: () => void;
  }

  let { start, categoryName, editing, zone, account, busy, onsave, oncancel }: Props = $props();

  // A copy to edit; `start` stays as it was.
  // svelte-ignore state_referenced_locally
  let f = $state<SegmentForm>({ ...start });
  // svelte-ignore state_referenced_locally
  let catName = $state(categoryName);
  let query = $state('');
  let hits = $state<CategoryHit[]>([]);
  let seen = $state(false);

  const problem = $derived(formProblem(f));

  // Search after a short pause in typing; a late answer can't reopen the list.
  $effect(() => {
    const q = query.trim();
    if (!q) {
      hits = [];
      return;
    }
    let stale = false;
    const t = setTimeout(() => {
      dashIpc
        .categories(q, account)
        .then((h) => !stale && (hits = h))
        .catch(() => !stale && (hits = []));
    }, 250);
    return () => {
      stale = true;
      clearTimeout(t);
    };
  });

  function pick(h: CategoryHit) {
    f.categoryId = h.id;
    catName = h.name;
    query = '';
    hits = [];
  }

  function submit() {
    seen = true;
    if (!problem && !busy) onsave({ ...f, title: f.title.trim() });
  }

  const art = (url: string) => url.replace('{width}', '26').replace('{height}', '35');
</script>

<form
  class="form"
  use:onEscape={oncancel}
  onsubmit={(e) => {
    e.preventDefault();
    submit();
  }}
>
  <input class="field" placeholder="Title (optional)" aria-label="Title" maxlength={TITLE_MAX} bind:value={f.title} use:focusIn />
  <div class="cat">
    <span class="label">Category</span>
    <span class="game">{catName || 'None'}</span>
    {#if f.categoryId && !editing}<Button small variant="link" onclick={() => ((f.categoryId = ''), (catName = ''))}>Clear</Button>{/if}
  </div>
  <input
    class="field"
    placeholder="Search categories"
    aria-label="Search categories"
    bind:value={query}
    onkeydown={(e) => {
      if (enterKey(e) && hits.length) {
        e.preventDefault();
        pick(hits[0]);
      } else if (e.key === 'Escape' && query) {
        e.stopPropagation();
        query = '';
      }
    }}
  />
  {#if hits.length}
    <ul class="hits">
      {#each hits as h (h.id)}
        <li>
          <button type="button" onclick={() => pick(h)}>
            {#if h.boxArtUrl}<img src={art(h.boxArtUrl)} alt="" width="26" height="35" loading="lazy" />{/if}
            <span>{h.name}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  <div class="line">
    <input class="field day" placeholder="2026/12/14" aria-label="Start date, year/month/day" bind:value={f.day} onblur={() => (seen = true)} />
    <input class="field clock" placeholder="18:00" aria-label="Start time, 24 hours" bind:value={f.clock} onblur={() => (seen = true)} />
    <input class="field len" placeholder="2h" aria-label="Length, like 2h or 90m" bind:value={f.length} onblur={() => (seen = true)} />
  </div>
  <p class="note">Your time zone: {zone}</p>
  {#if !editing}
    <div class="line"><Checkbox label="Repeats every week" checked={f.recurring} onchange={(on) => (f.recurring = on)} /></div>
  {/if}
  {#if seen && problem}<p class="note bad">{problem}</p>{/if}
  <div class="line">
    <Button small variant="primary" type="submit" disabled={busy || (seen && problem !== null)}>{editing ? 'Save' : 'Add'}</Button>
    <Button small variant="ghost" onclick={oncancel}>Cancel</Button>
  </div>
</form>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
  }
  .form :global(.field) {
    background: var(--surface);
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .day {
    width: 120px;
  }
  .clock {
    width: 80px;
  }
  .len {
    width: 90px;
  }
  .cat {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
    font-size: 0.85rem;
  }
  .label {
    color: var(--muted);
  }
  .game {
    min-width: 0;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .note {
    margin: 0;
    color: var(--muted);
    font-size: 0.78rem;
    overflow-wrap: anywhere;
  }
  .bad {
    color: var(--red);
  }
  .hits {
    margin: 0;
    padding: 0;
    list-style: none;
    max-height: 180px;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
  }
  .hits button {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 4px 8px;
    background: none;
    border: 0;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .hits button:hover {
    background: var(--row-hover);
  }
  .hits img {
    border-radius: var(--r-inner);
    flex-shrink: 0;
  }
</style>
