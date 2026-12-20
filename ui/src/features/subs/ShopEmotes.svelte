<!-- V116-SG6 Every emote a sub unlocks, per tier. Animated ones play unless motion is reduced (then on hover). -->
<script lang="ts">
  import Icon from '../../components/Icon.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import type { ShopTier } from '../../ipc/bindings/ShopTier';
  import { tierLabel } from './labels';
  import { focus } from '../../lib/focus.svelte';
  import { reduced } from '../../lib/motion';
  import { emotePlays, emoteUrl } from './shop';

  let { tiers, picked, onback }: { tiers: ShopTier[]; picked: string; onback: () => void } = $props();

  // V116-32 Chat's rule: moving unless Reduce motion is on (or the window is out of focus and
  // chat is set to stand still then); then a hover plays it.
  const still = $derived(reduced() || focus.still);

  let hover = $state('');
</script>

<div class="view">
  <!-- V116-36 A clear way back: chevron + text, its chevron's ink lined up with the tier
       headings and the emote grid below (the button's padding sits in a negative margin). -->
  <button class="back" type="button" onclick={onback}><Icon name="chevronLeft" size={14} /><span>Back</span></button>
  {#each tiers as t (t.tier)}
    <section aria-label={tierLabel(t.tier)}>
      <h3>
        {tierLabel(t.tier)} · {t.emotes.length}
        {#if t.tier < picked}<span class="incl">Included</span>{/if}
      </h3>
      {#if t.emotes.length === 0}
        <p class="none">No emotes in this tier.</p>
      {:else}
        <div class="grid">
          {#each t.emotes as e (e.id)}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <span
              class="emote"
              use:tooltip={e.token}
              onpointerenter={() => (hover = e.id)}
              onpointerleave={() => hover === e.id && (hover = '')}
            >
              <img
                src={emoteUrl(e.id, emotePlays(e.animated, still, hover === e.id), true, '3.0')}
                alt={e.token}
                width="56"
                height="56"
                loading="lazy"
                onerror={(ev) => ((ev.currentTarget as HTMLImageElement).style.visibility = 'hidden')}
              />
            </span>
          {/each}
        </div>
      {/if}
      {#if t.modifiers.length}<p class="mods">Also: {t.modifiers.map((m) => m.toLowerCase()).join(', ')}</p>{/if}
    </section>
  {/each}
</div>

<style>
  .view {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 12px;
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    height: 27px;
    /* The chevron's ink starts 5 px into its 14 px box: 4 px padding + 5 px = the 9 px pulled
       back, so the ink sits on the content edge. */
    margin-left: -9px;
    padding: 0 9px 0 4px;
    border: 0;
    border-radius: var(--r-control);
    background: none;
    color: var(--text);
    font-size: 0.8rem;
    font-weight: 600;
    transition:
      background var(--fast),
      color var(--fast);
  }
  .back:hover {
    background: var(--surface-hover);
  }
  /* Pressed at once (ka-4). */
  .back:active {
    opacity: 0.6;
    transition: none;
  }
  section {
    width: 100%;
  }
  h3 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 0 6px;
    font-size: 0.8rem;
    font-weight: 700;
  }
  .incl {
    color: var(--dim);
    font-weight: 400;
    font-size: 0.78rem;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, 56px);
    gap: 6px;
  }
  .emote {
    display: grid;
    place-items: center;
    width: 56px;
    height: 56px;
    border-radius: var(--r-fixed-3);
    background: var(--surface);
    overflow: hidden;
  }
  .emote img {
    width: 48px;
    height: 48px;
    object-fit: contain;
    /* A picture that doesn't load shows nothing, not its name or a broken-image mark (onerror). */
    color: transparent;
  }
  .none,
  .mods {
    margin: 4px 0 0;
    color: var(--dim);
    font-size: 0.78rem;
  }
</style>
