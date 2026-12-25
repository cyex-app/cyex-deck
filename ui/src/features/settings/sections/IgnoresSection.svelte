<!-- Ignores (F2): words that hide a message or get swapped, people your account blocked
     on Twitch (V118-32 the list itself too), people hidden only for you (C28), and people whose
     highlights you ignore (V118-30). -->
<script lang="ts">
  import SectionHead from '../SectionHead.svelte';
  import EmptyState from '../../../components/EmptyState.svelte';
  import Row from '../../../components/Row.svelte';
  import Segmented from '../../../components/Segmented.svelte';
  import Toggle from '../../../components/Toggle.svelte';
  import type { BlockedShow } from '../../../ipc/bindings/BlockedShow';
  import type { HiddenUser } from '../../../ipc/bindings/HiddenUser';
  import type { Highlights } from '../../../ipc/bindings/Highlights';
  import type { IgnoreRule } from '../../../ipc/bindings/IgnoreRule';
  import { settings } from '../../../lib/settings.svelte';
  import { whoName } from '../../../lib/who.svelte';
  import { withUndo } from '../../chat/undo';
  import BlockedPeople from '../people/BlockedPeople.svelte';
  import IgnoredPeople from '../people/IgnoredPeople.svelte';
  import type { Person } from '../people/people';
  import PeopleList from '../people/PeopleList.svelte';
  import type { Field } from '../rules/fields';
  import { OPT } from '../rules/options';
  import RuleList from '../rules/RuleList.svelte';
  import { CAPS } from '../rules/caps';

  const h = $derived(settings.v.highlights);
  const save = (patch: Partial<Highlights>) => void settings.patch('highlights', patch);

  const hiddenKey = (u: HiddenUser) => `${u.id}/${u.channel}`;
  const hidden = $derived<Person[]>(
    h.hiddenUsers.map((u) => ({
      key: hiddenKey(u),
      id: u.id,
      login: u.login,
      name: u.login,
      hint: u.channel ? `Only in ${u.channel}’s chat` : 'In every chat',
    })),
  );
  /** V118-105 Undo puts that one back: whoever was hidden meanwhile stays hidden. */
  const showAgain = (p: Person) => {
    const entry = $state.snapshot(h.hiddenUsers).find((u) => hiddenKey(u) === p.key);
    const others = () => $state.snapshot(h.hiddenUsers).filter((u) => hiddenKey(u) !== p.key);
    return withUndo(
      `${whoName(p.login, p.name)} shows again.`,
      () => save({ hiddenUsers: others() }),
      () => save({ hiddenUsers: entry ? [...others(), entry] : others() }),
    );
  };

  const fields: Field<IgnoreRule>[] = [
    { key: 'enabled', label: 'On', kind: 'check' },
    { key: 'pattern', label: 'Words', kind: 'text', placeholder: 'Words or a regex', main: true },
    { key: 'caseSensitive', kind: 'check', ...OPT.caseSensitive },
    { key: 'regex', kind: 'check', ...OPT.regex },
    { key: 'block', kind: 'check', alert: true, ...OPT.block },
    { key: 'replace', kind: 'text', placeholder: 'Swap for', width: '110px', alert: true, ...OPT.swap },
    {
      key: 'route',
      kind: 'text',
      placeholder: 'Custom feed',
      width: '100px',
      alert: true,
      label: 'Still show in a custom feed',
      hint: 'A hidden message still goes into the custom feed with this name.',
    },
  ];

  const SHOW: { value: BlockedShow; label: string }[] = [
    { value: 'never', label: 'Never' },
    { value: 'moderator', label: 'Where I mod' },
    { value: 'broadcaster', label: 'In my chat' },
  ];
</script>

<SectionHead title="Ignores" level={2} page="ignores" />

<SectionHead title="Words">Hide messages that contain these.</SectionHead>
<RuleList
  setting="highlights.ignores"
  conditions
  items={h.ignores}
  max={CAPS.rules}
  {fields}
  layout="split"
  slots={2}
  emptyIcon="eyeOff"
  make={() => ({
    enabled: true,
    pattern: '',
    regex: false,
    caseSensitive: false,
    block: true,
    replace: '',
    route: '',
  })}
  onchange={(ignores) => save({ ignores })}
  reorder={{ key: 'highlights.ignores', label: (r, i) => r.pattern || `Row ${i + 1}` }}
  empty="Hide messages with these words, or swap the words for something else."
/>
<!-- C32, V106-33 Highlight words have their own look-alikes switch; this one is for ignores. -->
<Row setting="highlights.lookalikes" label="Look-alike letters" hint="Ignores also match look-alike letters, like Cyrillic а or 𝐟𝐚𝐧𝐜𝐲 text.">
  <Toggle label="Look-alike letters" checked={h.lookalikes} onchange={(v) => save({ lookalikes: v })} />
</Row>

<SectionHead title="Blocked on Twitch">People you blocked on Twitch.</SectionHead>
<Row setting="highlights.blocked.enabled" label="Hide people you blocked" hint="Read from each signed-in account.">
  <Toggle
    label="Hide people you blocked"
    checked={h.blocked.enabled}
    onchange={(v) => save({ blocked: { ...h.blocked, enabled: v } })}
  />
</Row>
<Row setting="highlights.blocked.show" label="Still show them" hint="Where you might need to act on what they say.">
  <Segmented
    label="Still show blocked people"
    options={SHOW}
    value={h.blocked.show}
    onchange={(v) => save({ blocked: { ...h.blocked, show: v } })}
  />
</Row>

<BlockedPeople />

<SectionHead title="Hidden for you" setting="highlights.hiddenUsers">People hidden only in cyex, not on Twitch.</SectionHead>
{#if hidden.length}
  <PeopleList people={hidden} label="hidden people" action="Show again" onaction={(p) => void showAgain(p)} />
{:else}
  <EmptyState align="start" icon="eyeOff" text="Nobody. Hide someone from their name’s menu or with /hideuser." />
{/if}

<SectionHead title="Ignored highlights" setting="highlights.never">You see their messages, but they never light up, ping or land in your mentions.</SectionHead>
<IgnoredPeople />
