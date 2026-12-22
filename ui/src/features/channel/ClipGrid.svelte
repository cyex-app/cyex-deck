<!-- V114-24 A grid of clips (1.21): picture, title, who clipped it, a save button and the
     right-click menu. A channel's clips and a category's share it. -->
<script lang="ts">
  import Icon from '../../components/Icon.svelte';
  import { openMenu } from '../../components/menu.svelte';
  import { CLIP_DEF } from '../../components/menus/defs/clip';
  import { menuEntries } from '../../components/menus/use';
  import { tooltip } from '../../components/tooltip.svelte';
  import type { Clip } from '../../ipc/bindings/Clip';
  import { formatCount, formatDate } from '../../lib/format';
  import { uniqueKeys } from '../../lib/keys';
  import { copy } from '../../lib/clipboard';
  import { clipSaves } from '../player/clipSave.svelte';
  import { clock } from '../player/time';
  import Card from './Card.svelte';
  import { clipSub } from './clipSub';

  interface Props {
    clips: Clip[];
    onplay: (slug: string) => void;
    /** Lists of many channels name the channel on each card. */
    showChannel?: boolean;
  }

  let { clips, onplay, showChannel = false }: Props = $props();

  const clipKeys = $derived(uniqueKeys(clips, (c) => c.slug));

  /** V108-N02 Save the clip as MP4 (the best file), or stop that. */
  const toggleSave = (slug: string) => (clipSaves.has(slug) ? clipSaves.cancel(slug) : void clipSaves.save(slug));

  function menu(e: MouseEvent, c: Clip) {
    e.preventDefault();
    const saving = clipSaves.has(c.slug);
    openMenu(
      e,
      menuEntries(
        CLIP_DEF,
        {
          saving: saving ? clipSaves.text(c.slug) : null,
          rename: false,
          editOnTwitch: false,
          remove: false,
          act: {
            play: () => onplay(c.slug),
            save: () => void clipSaves.save(c.slug),
            stop: () => clipSaves.cancel(c.slug),
            copyLink: () => void copy(`https://clips.twitch.tv/${c.slug}`, 'Link'),
            rename: () => {},
            edit: () => {},
            remove: () => {},
          },
        },
        { values: { nick: c.clippedBy ?? '', chan: c.channelLogin } },
      ),
    );
  }
</script>

<div class="grid">
  {#each clips as c, i (clipKeys[i])}
    <!-- The right-click menu is the same as the button's; the card itself stays one button. -->
    <div class="cell" role="presentation" oncontextmenu={(e) => menu(e, c)}>
      <Card
        image={c.thumbnail}
        title={c.title}
        sub={clipSub(c, formatDate(new Date(c.createdAt)), showChannel)}
        corner={clock(c.duration)}
        views={formatCount(c.views, 'view')}
        onclick={() => onplay(c.slug)}
      />
      <button
        class="save"
        class:busy={clipSaves.has(c.slug)}
        aria-label={clipSaves.has(c.slug) ? 'Stop saving' : 'Save as MP4'}
        use:tooltip={clipSaves.has(c.slug) ? { label: 'Stop saving', hint: clipSaves.text(c.slug) } : { label: 'Save as MP4' }}
        onclick={() => toggleSave(c.slug)}
      >
        <Icon name={clipSaves.has(c.slug) ? 'x' : 'download'} size={14} />
      </button>
    </div>
  {/each}
</div>

<style>
  .cell {
    position: relative;
    min-width: 0;
  }
  /* V108-N02 Top right of the picture; shown on hover and focus, and while it saves. */
  .save {
    position: absolute;
    top: 6px;
    right: 6px;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    background: var(--scrim-strong);
    border: 0;
    border-radius: var(--r-control);
    color: var(--on-video);
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  .cell:hover .save,
  .cell:focus-within .save,
  .save.busy {
    opacity: 1;
  }
  .save:active {
    opacity: 0.6;
    transition: none;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(220px, 100%), 1fr));
    gap: 14px 12px;
  }
</style>
