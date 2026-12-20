<!-- A channel's avatar with a ring when it has stories (1.1): colored while some aren't
     seen. Stories need the tile's GQL sign-in; without it this is just the avatar. -->
<script lang="ts">
  import Avatar from '../../components/Avatar.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import type { StoryRing } from '../../ipc/bindings/StoryRing';
  import { channelIpc } from '../../ipc/player';
  import { profilePick } from '../emotes/avatarPick.svelte';

  interface Props {
    channelId: string;
    account: string | null;
    avatar: string | null | undefined;
    name: string;
    /** For the channel's 7TV picture (C23); cyex.tv's goes by `channelId` (V113-21). */
    login?: string;
    size?: number;
    /** Opens the stories; without stories the avatar does `onplain`. */
    onopen: () => void;
    onplain?: () => void;
  }

  let { channelId, account, avatar: twitch, name, login, size = 24, onopen, onplain }: Props = $props();

  const pick = profilePick(() => login, () => channelId);
  const avatar = $derived(pick.url ?? twitch);

  let ring = $state<StoryRing | null>(null);

  $effect(() => {
    // Another channel never shows this one's ring.
    ring = null;
    if (!account) return;
    let alive = true;
    channelIpc
      .storyRing(channelId, account)
      .then((r) => alive && (ring = r))
      .catch(() => {});
    return () => (alive = false);
  });
</script>

{#if ring}
  <button class="ring" aria-label="{name}, stories" class:unseen={ring.unseen} style:--size="{size}px" use:tooltip={{ label: 'Stories', hint: 'Short posts from the streamer.' }} onclick={onopen}>
    <Avatar src={avatar} {name} size={size - 6} />
  </button>
{:else if onplain}
  <button class="plain" aria-label="About {name}" style:--size="{size}px" use:tooltip={'About'} onclick={onplain}>
    <Avatar src={avatar} {name} {size} />
  </button>
{:else}
  <Avatar src={avatar} {name} {size} />
{/if}

<style>
  button {
    flex: none;
    display: grid;
    place-items: center;
    width: var(--size);
    height: var(--size);
    padding: 0;
    background: none;
    border: 0;
    border-radius: var(--r-control);
  }
  .ring {
    box-shadow: inset 0 0 0 2px var(--dim);
  }
  .ring.unseen {
    box-shadow: inset 0 0 0 2px var(--twitch);
  }
  .ring :global(.avatar),
  .plain :global(.avatar) {
    border-radius: var(--r-fixed-3);
  }
</style>
