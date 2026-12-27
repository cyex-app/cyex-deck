<!-- V108-C30 One emoji as a picture, V119-24 in the style picked in Settings. The character stays as alt text, so copying still gives
     it; a picture that doesn't load falls back to the character. -->
<script lang="ts">
  import { imgDecoding } from '../../lib/platform';
  import { emojiStyle } from '../emotes/emoji/emojiStyle.svelte';
  import { emojiUrl } from '../emotes/emoji/emojiStyle';

  let { char }: { char: string } = $props();
  /** The picture that failed; another emoji in a reused instance gets its own try. */
  let failedSrc = $state<string | null>(null);
  const src = $derived(emojiUrl(char, emojiStyle()));
  const failed = $derived(failedSrc === src);
</script>

{#if src && !failed}<img class="emoji-img" {src} alt={char} loading="lazy" decoding={imgDecoding()} draggable="false" onerror={() => (failedSrc = src)} />{:else}{char}{/if}
