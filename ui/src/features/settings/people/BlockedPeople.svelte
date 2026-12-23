<!-- V118-32 Who an account blocked on Twitch, read when the page opens and with Refresh. A block or
     unblock anywhere in the app updates the open list. -->
<script lang="ts">
  import Button from '../../../components/Button.svelte';
  import EmptyState from '../../../components/EmptyState.svelte';
  import IconButton from '../../../components/IconButton.svelte';
  import Loading from '../../../components/Loading.svelte';
  import NeedsSignIn from '../../../components/NeedsSignIn.svelte';
  import Row from '../../../components/Row.svelte';
  import Select from '../../../components/Select.svelte';
  import type { BlockChange } from '../../../ipc/bindings/BlockChange';
  import type { BlockedUser } from '../../../ipc/bindings/BlockedUser';
  import type { TokenKind } from '../../../ipc/bindings/TokenKind';
  import { blocksIpc } from '../../../ipc/blocks';
  import { accounts } from '../../../lib/accounts.svelte';
  import { errorText, rawError } from '../../../lib/errors';
  import { needsKind } from '../../../lib/gate';
  import { gate } from '../../../lib/gate.svelte';
  import { latest } from '../../../lib/latest';
  import { whoName } from '../../../lib/who.svelte';
  import { withUndo } from '../../chat/undo';
  import { afterChange, type Person } from './people';
  import PeopleList from './PeopleList.svelte';

  let picked = $state('');
  const account = $derived(accounts.list.find((a) => a.userId === picked) ?? accounts.current ?? accounts.list[0]);
  const id = $derived(account?.userId ?? '');
  /** Reads again once a sign-in was added or fixed. */
  const signIns = $derived(`${account?.helix?.state} ${account?.gql?.state} ${account?.missingScopes.length}`);

  let list = $state.raw<BlockedUser[] | null>(null);
  let loading = $state(false);
  let problem = $state('');
  let needs = $state<TokenKind | null>(null);
  let busy = $state<string | null>(null);
  /** Changes that came in while the list was on its way: they go on top of what it says. */
  let meanwhile: BlockChange[] = [];

  const guard = latest();
  function load(of: string) {
    const ok = guard.begin();
    loading = true;
    meanwhile = [];
    blocksIpc
      .list(of)
      .then((l) => {
        if (!ok()) return;
        list = meanwhile.reduce((all, c) => afterChange(all, of, c), l);
        problem = '';
        needs = null;
      })
      .catch((e) => {
        if (!ok()) return;
        needs = needsKind(rawError(e));
        problem = errorText(e);
      })
      .finally(() => ok() && (loading = false));
  }

  let last = '';
  $effect(() => {
    void signIns;
    if (id !== last) {
      list = null;
      problem = '';
      needs = null;
      last = id;
    }
    if (id) load(id);
    return () => guard.cancel();
  });

  $effect(() => {
    const of = id;
    const off = blocksIpc.onChanged((c) => {
      meanwhile.push(c);
      if (list) list = afterChange(list, of, c);
    });
    return () => void off.then((f) => f());
  });

  const people = $derived<Person[]>((list ?? []).map((u) => ({ key: u.id, id: u.id, login: u.login, name: u.name })));

  async function unblock(p: Person) {
    const user = list?.find((u) => u.id === p.id);
    if (!user || busy) return;
    const of = id;
    busy = p.key;
    await withUndo(
      `${user.login ? whoName(user.login, user.name || user.login) : 'This person'} is unblocked.`,
      () => blocksIpc.set(of, user, false),
      () => blocksIpc.set(of, user, true),
    );
    busy = null;
  }
</script>

{#if !account}
  <EmptyState align="start" icon="user" text="Sign in to see who you blocked.">
    <Button small onclick={() => gate.ask('helix')}>Sign in</Button>
  </EmptyState>
{:else}
  <Row
    setting="highlights:blockedList"
    label="Your block list"
    hint={accounts.list.length > 1 ? 'Each account has its own on Twitch.' : 'As Twitch has it.'}
  >
    {#if accounts.list.length > 1}
      <Select
        label="Account"
        width="200px"
        value={id}
        options={accounts.list.map((a) => ({ value: a.userId, label: whoName(a.login, a.displayName), picture: a.avatar }))}
        onchange={(v) => (picked = v)}
      />
    {/if}
    <IconButton icon="refresh" label="Refresh" disabled={loading} onclick={() => load(id)} />
  </Row>
  {#if needs}
    <p class="note"><NeedsSignIn kind={needs} account={id} text="Your block list needs it." /></p>
  {:else if problem}
    <p class="note" role="status">{problem} <Button small variant="link" hit disabled={loading} onclick={() => load(id)}>Retry</Button></p>
  {:else if !list}
    <Loading label="Loading your block list" minHeight="60px" />
  {:else if !list.length}
    <EmptyState align="start" icon="user" text="Nobody. Block someone from their usercard, their name’s menu or with /block." />
  {/if}
  {#if list?.length && !needs}
    {#key id}
      <PeopleList {people} label="blocked people" action="Unblock" {busy} onaction={(p) => void unblock(p)} />
    {/key}
  {/if}
{/if}

<style>
  .note {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    padding: 10px 0;
    color: var(--muted);
    font-size: 0.85rem;
  }
</style>
