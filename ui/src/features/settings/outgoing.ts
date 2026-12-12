// V114-38 V114-39 V114-40 Checks for the settings of what you send out: the Discord webhook, the
// link shortener's address and the name colour list. Rust checks them again and wins.

/** `https://discord.com/api/webhooks/<id>/<token>` (or discordapp.com), as `valid_webhook` in Rust. */
export function validWebhook(url: string): boolean {
  return /^https:\/\/(discord|discordapp)\.com\/api\/webhooks\/\d{1,25}\/[A-Za-z0-9_-]{1,120}$/.test(url.trim());
}

/** An `https://` address with `{url}` once, after the host, and no spaces (`valid_template` in Rust). */
export function validTemplate(t: string): boolean {
  const m = /^https:\/\/([^/?{}\s]+)[/?]\S*$/.exec(t.trim());
  return !!m && t.trim().split('{url}').length === 2;
}

/** `#rrggbb` colours from text split at spaces and commas, or null when one of them isn't a colour. */
export function parseColors(text: string): string[] | null {
  const out: string[] = [];
  for (const word of text.split(/[\s,;]+/).filter(Boolean)) {
    const m = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(word);
    if (!m) return null;
    const h = m[1].toLowerCase();
    const hex = `#${h.length === 3 ? [...h].map((c) => c + c).join('') : h}`;
    if (!out.includes(hex)) out.push(hex);
  }
  return out;
}
