<!-- V118-30 "Ignored highlights": people whose messages show but never light up, ping or reach your
     mentions. Was Highlights → Never highlight, by name only; the same setting. -->
<script lang="ts">
  import Button from '../../../components/Button.svelte';
  import EmptyState from '../../../components/EmptyState.svelte';
  import Row from '../../../components/Row.svelte';
  import { chatIpc } from '../../../ipc/chat';
  import { settings } from '../../../lib/settings.svelte';
  import { toast } from '../../../lib/toast.svelte';
  import { allowHighlights } from '../../chat/ignoreActions';
  import { isIgnored, type List, withIgnored } from '../../chat/ignoredHighlights';
  import { loginProblem } from '../mentions/login';
  import { CAPS } from '../rules/caps';
  import type { Person } from './people';
  import PeopleList from './PeopleList.svelte';

  const h = $derived(settings.v.highlights);
  // The newest first, like the block list. A blank row an older version left isn't a person.
  const people = $derived<Person[]>(
    h.never
      .filter(Boolean)
      .map((login) => ({ key: login, id: h.neverIds[login] ?? null, login, name: login }))
      .reverse(),
  );

  let text = $state('');
  let problem = $state('');
  let busy = $state(false);

  /** One name or several ("a, b"). The lookup gives the id, so a rename keeps them; without an
   *  answer from Twitch the name alone does. */
  async function add(e: SubmitEvent) {
    e.preventDefault();
    const names = [...new Set(text.toLowerCase().split(/[\s,]+/).map((n) => n.replace(/^@/, '')).filter(Boolean))];
    if (!names.length || busy) return;
    problem = loginProblem(names.join(' ')) ?? '';
    if (problem) return;
    busy = true;
    const found = await Promise.all(
      names.map((login) => (names.length > 20 ? undefined : chatIpc.profile(login).catch(() => undefined))),
    );
    busy = false;
    let next: List = { never: h.never, neverIds: h.neverIds };
    const unknown: string[] = [];
    let added = 0;
    names.forEach((login, i) => {
      const p = found[i];
      if (p === null) return void unknown.push(login);
      const who = { id: p?.id ?? null, login };
      const more = withIgnored(next, who, CAPS.names);
      if (more) (next = more), added++;
      else if (!isIgnored(next, who)) problem = `${CAPS.names} at most. Allow someone again first.`;
    });
    if (added) void settings.patch('highlights', $state.snapshot(next));
    if (unknown.length) problem = `No user called ${unknown.join(', ')}.`;
    else if (!added && !problem) toast.info(names.length > 1 ? 'They are on the list already.' : `${names[0]} is on the list already.`);
    text = unknown.join(', ');
  }
</script>

<Row label="Add by name" hint="Good for bots, like nightbot.">
  <form class="add" onsubmit={add}>
    <input
      class="field"
      aria-label="Ignore highlights of"
      aria-invalid={!!problem}
      placeholder="Username"
      spellcheck="false"
      autocomplete="off"
      bind:value={text}
      oninput={() => (problem = '')}
    />
    <Button type="submit" disabled={busy || !text.trim()}>Add</Button>
  </form>
  {#snippet below()}
    {#if problem}<span class="problem" role="alert">{problem}</span>{/if}
  {/snippet}
</Row>
{#if people.length}
  <PeopleList {people} label="people whose highlights you ignore" action="Allow again" onaction={(p) => void allowHighlights(p)} />
{:else}
  <EmptyState align="start" icon="bellOff" text="Nobody. Tick “Ignore highlights” on a usercard, or add a name." />
{/if}

<style>
  .add {
    display: flex;
    gap: 8px;
    min-width: 0;
  }
  .field {
    flex: 1 1 200px;
    width: 200px;
    min-width: 0;
  }
  .problem {
    color: var(--red);
    font-size: var(--text-hint);
    text-align: right;
    overflow-wrap: anywhere;
  }
</style>
