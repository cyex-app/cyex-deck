<!-- V118-40 Captions: language, place, look and the downloaded models. -->
<script lang="ts">
  import { feed } from '../../captions/feed';
  import { globalLook, saveDefaults } from '../../captions/preferences';
  import CaptionsSettings from './CaptionsSettings.svelte';
</script>

<CaptionsSettings look={globalLook()} onchange={saveDefaults} caps={feed(() => 0).capabilities('')} />
