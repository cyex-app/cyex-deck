import { settings } from '../../lib/settings.svelte';
import { tabs } from '../tabs/tabs.svelte';
import { defaults, type Look } from './look';

// Keep the pre-export compatibility boundary here until the schema bindings are regenerated.
export function globalLook(): Look {
  return (settings.v.general as {captions?: Look}).captions ?? defaults;
}

export function saveDefaults(captions: Partial<Look>) {
  const patch = settings.patch.bind(settings) as (partition:'general', value:{captions:Partial<Look>}) => Promise<void>;
  void patch('general', { captions });
}

export function saveTile(tile: string, enabled: boolean, look: Partial<Look> | null) {
  const op = {op:'captions' as const,tile,enabled,look};
  return tabs.apply(op as unknown as Parameters<typeof tabs.apply>[0]);
}
