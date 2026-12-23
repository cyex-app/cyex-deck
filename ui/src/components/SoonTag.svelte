<!-- V112-23 The tag beside something that isn't open yet (cyex.tv). -->
<script lang="ts">
  import { SOON } from '../lib/cyextv';
  import Tag from './Tag.svelte';

  let { hint }: { hint?: string } = $props();
</script>

<Tag label={SOON} {hint} />
