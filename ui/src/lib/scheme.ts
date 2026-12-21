// L3 Where the page finds a custom scheme (`cyexhls`, `cyexpic`): WebView2 on Windows serves
// them as `http://<scheme>.localhost/`, WebKitGTK on Linux as `<scheme>://localhost/`. The
// Rust twin is `app/src/scheme.rs`. Every scheme address in the page goes through here.

import { platform } from './platform.ts';

/** `path` has no leading slash. */
export function schemeUrl(name: string, path = '', os: string = platform.os): string {
  return os === 'windows' ? `http://${name}.localhost/${path}` : `${name}://localhost/${path}`;
}
