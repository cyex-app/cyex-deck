/** V116-42 What kind of host a player request went to (the address itself stays out). */
export function hostKind(url: string): string {
  let h = '';
  try {
    h = new URL(url).hostname.toLowerCase();
  } catch {
    return url ? 'other' : '';
  }
  if (h.startsWith('cyexhls') || h.startsWith('usher.') || h.endsWith('.ttvnw.net') || h.endsWith('.live-video.net')) return 'hls';
  if (h.endsWith('twitch.tv')) return 'twitch';
  if (h === 'localhost' || h.startsWith('127.') || h.endsWith('.localhost')) return 'local';
  return 'other';
}
