<!-- General (2.1): chat text, where chat sits, and the app itself. The chat font comes from
     a fixed list of 8 (design/fonts.ts). -->
<script lang="ts">
  // captions-ui
  import CaptionsSettings from './CaptionsSettings.svelte';
  import { globalLook, saveDefaults } from '../../captions/preferences';
  import { feed } from '../../captions/feed';
  import SectionHead from '../SectionHead.svelte';

  import Icon from '../../../components/Icon.svelte';
  import Row from '../../../components/Row.svelte';
  import NumberField from '../../../components/NumberField.svelte';
  import Toggle from '../../../components/Toggle.svelte';
  import { formatTime } from '../../../lib/format';
  import { has } from '../../../lib/platform';
  import { settings } from '../../../lib/settings.svelte';
  import { MAX_HIDDEN_TAGS, withoutHidden, withTag } from '../../discover/hidden';
  import FontPicker from '../FontPicker.svelte';
  import ResetSection from '../ResetSection.svelte';
  import WatchedCategories from './WatchedCategories.svelte';
  import DiscordActivity from './DiscordActivity.svelte';

  const g = $derived(settings.v.general);
  const b = $derived(settings.v.browse);

  // V108-N05
  let newTag = $state('');
  function addTag() {
    const next = withTag(b.hiddenTags, newTag);
    newTag = '';
    if (next.length !== b.hiddenTags.length) void settings.patch('browse', { hiddenTags: next });
  }

  const pick = (family: string) => void settings.patch('general', { chatFontFamily: family });
</script>

<SectionHead title="General" level={2} page="general" />

<SectionHead title="Chat text">The font used in every chat.</SectionHead>
<Row setting="general.chatFontFamily" label="Font">
  <FontPicker value={g.chatFontFamily} onpick={pick} />
</Row>
<Row setting="general.chatFontSize" label="Size">
  <NumberField
    label="Chat font size"
    steppers
    value={g.chatFontSize}
    min={9}
    max={32}
    unit="px"
    onchange={(v) => settings.patch('general', { chatFontSize: v })}
  />
</Row>
<Row setting="general.pinnedSizeStep" label="Pinned messages" hint="How much larger than chat text.">
  <NumberField
    label="Pinned message size"
    steppers
    width="130px"
    value={g.pinnedSizeStep}
    min={0}
    max={8}
    unit="px larger"
    onchange={(v) => settings.patch('general', { pinnedSizeStep: v })}
  />
</Row>
<div class="preview">
  <span class="time">{formatTime(new Date())}</span>
  <b>seryxx</b>: this is how chat will look
</div>

<!-- captions-ui -->
{#if has('captions')}
  <CaptionsSettings look={globalLook()} onchange={saveDefaults} caps={feed(() => 0).capabilities('')} />
{/if}

<SectionHead title="App" />
<Row setting="general.tooltips" label="Tooltips" hint="Short explanations when you hover buttons.">
  <Toggle label="Tooltips" checked={g.tooltips} onchange={(v) => settings.patch('general', { tooltips: v })} />
</Row>
<!-- V103-11 The wheel glides Chatterino's way (lib/smoothScroll.ts); switches at once. -->
<Row setting="general.smoothScroll" label="Smooth scrolling" hint="The mouse wheel glides instead of jumping, everywhere in the app.">
  <Toggle label="Smooth scrolling" checked={g.smoothScroll} onchange={(v) => settings.patch('general', { smoothScroll: v })} />
</Row>
<Row setting="general.minimizeToTray" needs="tray" label="Minimize to tray" hint="Minimizing hides cyex deck in the tray instead of the taskbar.">
  <Toggle
    label="Minimize to tray"
    checked={g.minimizeToTray}
    onchange={(v) => settings.patch('general', { minimizeToTray: v })}
  />
</Row>
<!-- V110-U50 -->
<Row setting="general.closeToTray" needs="tray" label="Close to tray" hint="Closing the window keeps cyex deck running in the tray. Quit from the tray menu.">
  <Toggle label="Close to tray" checked={g.closeToTray} onchange={(v) => settings.patch('general', { closeToTray: v })} />
</Row>

<!-- V116-10 -->
<DiscordActivity />

<!-- V108-N05 Hidden in Home and Discover. Categories are hidden from their right-click menu. -->
<SectionHead title="Home and Discover" />
<Row
  setting="browse.hiddenCategories"
  label="Hidden categories"
  hint={b.hiddenCategories.length ? 'Left out of Discover. Channels you follow still show on Home.' : 'None. Right-click a category in Discover and pick Hide category.'}
>
  {#if b.hiddenCategories.length}
    <div class="hid">
      {#each b.hiddenCategories as c (c.id)}
        <button
          class="hide"
          aria-label="Show {c.name} again"
          onclick={() => void settings.patch('browse', { hiddenCategories: withoutHidden(b.hiddenCategories, c.id) })}
        >
          {c.name}<Icon name="x" size={12} />
        </button>
      {/each}
    </div>
  {/if}
</Row>
<Row
  setting="browse.hiddenTags"
  label="Hidden tags"
  hint="Live streams with one of these tags are left out of Home and Discover."
>
  <form
    onsubmit={(e) => {
      e.preventDefault();
      addTag();
    }}
  >
    <input
      class="field tag"
      maxlength="40"
      aria-label="Add a tag to hide"
      placeholder={b.hiddenTags.length >= MAX_HIDDEN_TAGS ? 'List is full' : 'Add a tag'}
      disabled={b.hiddenTags.length >= MAX_HIDDEN_TAGS}
      bind:value={newTag} />
  </form>
  {#snippet below()}
    {#each b.hiddenTags as t (t)}
      <button
        class="hide"
        aria-label="Show {t} again"
        onclick={() => void settings.patch('browse', { hiddenTags: b.hiddenTags.filter((x) => x !== t) })}
      >
        {t}<Icon name="x" size={12} />
      </button>
    {/each}
  {/snippet}
</Row>

<WatchedCategories />

<ResetSection partition="general" page="general" />

<style>
  .tag {
    width: 280px;
    max-width: 100%;
  }
  .hid {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 4px;
  }
  .hide {
    display: flex;
    align-items: center;
    gap: 5px;
    min-height: 24px;
    padding: 1px 8px;
    background: none;
    border: 1px solid var(--border);
    border-radius: var(--r-control);
    color: var(--muted);
    font-size: 0.78rem;
  }
  .hide:hover {
    border-color: var(--border-strong);
    color: var(--text);
  }
  .preview {
    margin: 4px 0 2px;
    padding: 10px 12px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
    font-family: var(--chat-font);
    font-size: var(--chat-size);
    line-height: calc(1.55 + var(--lh-add));
  }
  .preview b {
    color: var(--accent-text);
  }
  .time {
    margin-right: 6px;
    font: 0.85em var(--font-mono);
    color: var(--dim);
  }
</style>
