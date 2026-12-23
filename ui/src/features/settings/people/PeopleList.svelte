<!-- V118-32 A list of people in Settings → Ignores: picture, name, a hint, one button. V118-33 A to Z,
     the first FIRST of them until "Show all"; expanded (or searched), a long one scrolls in a box of
     its own, so the lists under it stay near. Only the rows near the view are built. The search, from
     SEARCH_FROM people on, looks through everyone, expanded or not. -->
<script lang="ts">
  import { tick } from 'svelte';

  import Avatar from '../../../components/Avatar.svelte';
  import Button from '../../../components/Button.svelte';
  import SearchField from '../../../components/SearchField.svelte';
  import WindowedGrid from '../../../components/WindowedGrid.svelte';
  import { formatNumber } from '../../../lib/format';
  import { whoName, whoText } from '../../../lib/who.svelte';
  import { BOX_FROM, FIRST, type Person, rowsOf, SEARCH_FROM, sortPeople } from './people';
  import { pictures } from './pictures.svelte';

  interface Props {
    people: readonly Person[];
    /** What the list is, for screen readers. */
    label: string;
    /** The button on every row, e.g. "Unblock". */
    action: string;
    onaction: (p: Person) => void;
    /** The row whose button is working. */
    busy?: string | null;
  }

  let { people, label, action, onaction, busy = null }: Props = $props();

  let query = $state('');
  const searchable = $derived(people.length >= SEARCH_FROM);
  const looking = $derived(searchable && !!query.trim());
  const sorted = $derived(sortPeople(people, (p) => (p.login ? whoName(p.login, p.name || p.login) : p.name)));
  let open = $state(false);
  const shown = $derived(rowsOf(sorted, looking ? query : '', open));
  const boxed = $derived(shown.length > BOX_FROM);
  let more = $state<HTMLElement>();

  /** Folding keeps the button where it was pressed: the page scrolls up by what went away above it. */
  async function toggle() {
    const at = more?.getBoundingClientRect().top ?? 0;
    open = !open;
    if (open) return;
    await tick();
    let page = more?.parentElement;
    while (page && !/auto|scroll/.test(getComputedStyle(page).overflowY)) page = page.parentElement;
    if (page && more) page.scrollTop += more.getBoundingClientRect().top - at;
  }
  const nameOf = (p: Person) => (p.login ? whoText(p.login, p.name || p.login) : p.name || 'Unknown user');
</script>

{#if searchable}
  <div class="find">
    <SearchField bind:value={query} placeholder="Search {formatNumber(people.length)} people" label="Search {label}" small />
  </div>
{/if}
{#if shown.length}
  <div class="people" class:boxed role="group" aria-label={label}>
    <!-- The grid looks for what scrolls it once, when it mounts: the page, or this box. -->
    {#key boxed}
      <WindowedGrid items={shown} key={(p) => p.key} estimate={42}>
        {#snippet item(p)}
          <div class="person" role="group" aria-label={nameOf(p)}>
            <Avatar src={pictures.of(p.id, p.login)} name={p.login || p.name} size={26} />
            <span class="who"><bdi class="name">{nameOf(p)}</bdi>{#if p.hint}<span class="hint">{p.hint}</span>{/if}</span>
            <Button small variant="ghost" disabled={busy === p.key} onclick={() => onaction(p)}>{action}</Button>
          </div>
        {/snippet}
      </WindowedGrid>
    {/key}
  </div>
{:else if looking}
  <p class="none">Nobody here matches “{query.trim()}”.</p>
{/if}
{#if people.length > FIRST && !looking}
  <div class="more" bind:this={more}>
    <Button small variant="ghost" icon={open ? 'chevronUp' : 'chevronDown'} expanded={open} onclick={() => void toggle()}>
      {open ? 'Show fewer' : `Show all ${formatNumber(people.length)}`}
    </Button>
  </div>
{/if}

<style>
  .find {
    display: flex;
    padding: 8px 0;
  }
  .boxed {
    max-height: 346px;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
  }
  .person {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    min-height: 42px;
    padding: 6px 0;
    border-bottom: 1px solid var(--border);
  }
  .boxed .person {
    padding: 6px 8px 6px 10px;
  }
  .who {
    display: flex;
    flex: 1;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }
  .name {
    overflow: hidden;
    font-weight: 600;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .hint {
    flex: none;
    color: var(--dim);
    font-size: var(--text-hint);
  }
  .more {
    display: flex;
    margin-left: -10px;
    padding: 6px 0 0;
  }
  .none {
    margin: 0;
    padding: 10px 0;
    color: var(--dim);
    font-size: 0.85rem;
    overflow-wrap: anywhere;
  }
</style>
