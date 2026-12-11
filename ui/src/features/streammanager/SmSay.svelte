<!-- V114-19 Announce and shout out, in the stream manager's header: one small box each.
     An announcement takes its text and a colour; a shoutout takes a name. Both go out on
     your own channel the way /announce and /shoutout do. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import Popover from '../../components/Popover.svelte';
  import Segmented from '../../components/Segmented.svelte';
  import { smIpc } from '../../ipc/streammanager';
  import { enterKey } from '../../lib/keys';
  import { errorText } from '../../lib/errors';
  import { toast } from '../../lib/toast.svelte';

  const COLORS = [
    { value: 'primary', label: 'Default' },
    { value: 'blue', label: 'Blue' },
    { value: 'green', label: 'Green' },
    { value: 'orange', label: 'Orange' },
    { value: 'purple', label: 'Purple' },
  ];
  const MAX = 500;

  let saying = $state(false);
  let text = $state('');
  let color = $state('primary');
  let calling = $state(false);
  let name = $state('');
  let busy = $state(false);

  function announce() {
    if (busy || !text.trim()) return;
    busy = true;
    smIpc
      .announce(color, text.trim())
      .then(() => {
        text = '';
        saying = false;
        toast.success('Announced.');
      })
      .catch((e) => toast.error(errorText(e)))
      .finally(() => (busy = false));
  }

  function shout() {
    const who = name.trim().replace(/^@/, '');
    if (busy || !who) return;
    busy = true;
    smIpc
      .shoutout(who)
      .then(() => {
        toast.success(`Shouted out ${who}.`);
        name = '';
        calling = false;
      })
      .catch((e) => toast.error(errorText(e)))
      .finally(() => (busy = false));
  }
</script>

<span class="wrap">
  <IconButton icon="bell" label="Announce" hint="Post a highlighted announcement in your chat." size={15} active={saying} toggle onclick={() => ((saying = !saying), (calling = false))} />
  <Popover bind:open={saying} label="Announce">
    <div class="box">
      <textarea
        class="field"
        rows="3"
        maxlength={MAX}
        placeholder="What to announce"
        aria-label="Announcement"
        bind:value={text}
        onkeydown={(e) => e.key === 'Enter' && (e.ctrlKey || e.metaKey) && (e.preventDefault(), announce())}
      ></textarea>
      <Segmented label="Colour" options={COLORS} value={color} onchange={(v) => (color = v)} wrap />
      <div class="line">
        <Button small variant="primary" disabled={busy || !text.trim()} onclick={announce}>Announce</Button>
        <span class="count">{text.length}/{MAX}</span>
      </div>
    </div>
  </Popover>
</span>

<span class="wrap">
  <IconButton icon="star" label="Shout out" hint="Give a channel a shoutout." size={15} active={calling} toggle onclick={() => ((calling = !calling), (saying = false))} />
  <Popover bind:open={calling} label="Shout out">
    <div class="box">
      <input
        class="field"
        placeholder="Channel name"
        aria-label="Channel to shout out"
        maxlength="25"
        bind:value={name}
        onkeydown={(e) => enterKey(e) && shout()}
      />
      <div class="line">
        <Button small variant="primary" disabled={busy || !name.trim()} onclick={shout}>Shout out</Button>
      </div>
    </div>
  </Popover>
</span>

<style>
  .wrap {
    position: relative;
    display: inline-flex;
  }
  .box {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 280px;
    max-width: 100%;
  }
  textarea {
    resize: none;
    font: inherit;
  }
  .count {
    margin-left: auto;
    color: var(--dim);
    font-size: 0.72rem;
    font-variant-numeric: tabular-nums;
  }
</style>
