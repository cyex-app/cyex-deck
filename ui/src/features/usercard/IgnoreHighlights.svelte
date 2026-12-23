<!-- V118-30 "Ignore highlights": their messages stay, but never reach your mentions or ping you. Only
     a setting, so it works on a card whose chat isn't open. -->
<script lang="ts">
  import Checkbox from '../../components/Checkbox.svelte';
  import type { Profile } from '../../ipc/bindings/Profile';
  import { settings } from '../../lib/settings.svelte';
  import { allowHighlights, ignoreHighlights } from '../chat/ignoreActions';
  import { isIgnored } from '../chat/ignoredHighlights';

  let { profile }: { profile: Profile } = $props();

  const checked = $derived(isIgnored(settings.v.highlights, profile));
</script>

<div class="ignore">
  <Checkbox
    {checked}
    label="Ignore highlights"
    hint="You still see their messages, but they never land in your mentions."
    onchange={(on) => void (on ? ignoreHighlights(profile) : allowHighlights(profile))}
  />
</div>

<style>
  /* As tall as the small buttons beside it, and never broken in two. */
  .ignore {
    display: inline-flex;
    align-items: center;
    height: 27px;
    font-size: 0.8rem;
    white-space: nowrap;
  }
</style>
