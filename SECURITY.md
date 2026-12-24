# Security

## Reporting a problem

Please don't open a public issue for a security problem. Report it privately through
[GitHub's private vulnerability reporting](https://github.com/cyex-app/cyex-deck/security/advisories/new)
on this repository.

Say what you found, which version (Settings > About) and how to reproduce it. You'll get an answer
within a week. Once a fix is out, the report is published with credit to you unless you'd rather
stay anonymous.

## Supported versions

Only the latest release gets fixes. The app tells you when a new one is out (Settings > About).

## What counts

- Anything that lets a web page, chat message, emote, link preview or plugin run code or read
  data it shouldn't.
- Token or credential leaks (logs, debug reports, files, network).
- Problems in the updater, the installer or the signed files.

Twitch, 7TV, BTTV, FFZ and the other services the app talks to have their own security contacts.

## Releases

Every release is built from this repository. The in-app updater only installs a release from this
repository and checks its update signature first. That signature is separate from Windows code
signing: the Windows installer has no code signing certificate, so SmartScreen may warn about it.
