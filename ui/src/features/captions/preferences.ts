import { settings } from '../../lib/settings.svelte';
import { tabs } from '../tabs/tabs.svelte';
import { defaults, type Look } from './look';

export function globalLook(): Look {
  return settings.v.general.captions ?? defaults;
}

export function saveDefaults(captions: Partial<Look>) {
  void settings.patch('general', { captions });
}

export function saveTile(tile: string, enabled: boolean, look: Partial<Look> | null) {
  return tabs.apply({ op: 'captions', tile, enabled, look });
}
