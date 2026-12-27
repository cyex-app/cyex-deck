# Privacy

cyex deck has no accounts of its own, no ads, no analytics, no telemetry and no crash reporting. Settings, logs, stats, crash reports and the IDs of people you blocked on Twitch stay on your PC. Sign-in tokens stay in the Windows Credential Manager or the Linux keyring and never go into files, backups or exports.

The app sends data only to the services listed here. Each one sees your IP address and the app's name and version. The list says what else goes there and how to turn it off. cyex.app and cyex.tv are run by the maker of cyex deck; the others are third parties with their own privacy policies (links at the end).

## Debug report

Settings > About > Debug report is off until you turn it on. While on, the app records its own activity (CPU and memory, stutters, player and sound events, failed requests) into a file in its logs folder on your PC, 50 MB at most. Save report writes one file to your Downloads folder with that recording, the logs and system details, with sign-ins, tokens, names, emails, IP addresses and chat left out. Nothing is sent: you choose whether to send the file to the developer.

## Turning services off

The Windows installer shows a page after this notice, "Online services", with a box for each group under "On unless you turn it off". Untick one and the app starts with it off. The page shows on a new install only; updates keep your settings. The same switches are in Settings > About > Online services, and each service also has its own switches on the pages named below. The Linux packages have no installer page: use Settings > About > Online services.

## Needed to watch and chat

- Twitch (twitch.tv, its API, chat, video and picture servers): the channels you open, your chat messages and, once you sign in, your Twitch account. You sign in on Twitch's own page, in your browser or in an app window that shows Twitch's site; your password goes only to Twitch. Twitch pages you open in the app (checkout, payment methods, subscriptions) are Twitch's website. This is the app's job, so it can't be turned off. The app also asks Twitch for the names and pictures of people it shows you, such as those on your ignore lists.
- Emote, badge and avatar pictures load straight from the service that hosts them.

## On unless you turn it off

Each group here is one switch on the installer page and in Settings > About > Online services.

- 7TV, BetterTTV, FrankerFaceZ: the IDs of the channels you open, to load their emotes, badges and paints. With global mentions on, also the IDs of channels where one was found and, for 7TV, of the people who wrote it. Settings > Emotes and badges, one switch per service and per kind. 7TV pictures can come from the mirror cdn.lilb.dev instead: Settings > Emotes and badges > 7TV pictures from.
- 7TV and BetterTTV presence: when you're signed in, your Twitch account and the chat you're in, so other people see your 7TV paint and badges. Settings > Emotes and badges > Send presence to 7TV and BTTV.
- cyex.tv (api.cyex.tv): the IDs of the channels you open (with global mentions on, also of channels where one was found) and of the people chatting there, to load cyex.tv emotes, paints, badges and name fonts. Pictures and fonts come from cdn.cyex.tv. No account needed. Settings > Emotes and badges > cyex.tv emotes, badges, name paints and name fonts.
- Offline screens (api.cyex.tv, media.cyex.tv): the ID of an offline channel when you open it, to show the clip or picture it uploaded to cyex.tv. No account needed. Settings > Player > Offline screens.
- cyex badges (api.cyex.tv, or api.cyex.app when that doesn't answer): downloads the public badge list. Nothing about you is sent. Settings > Emotes and badges > cyex deck badges.
- Chat history (recent-messages.zneix.eu, then logs.cyex.app): the name of the channel you open, to show its last messages. Settings > Chat > Recent history, and Fill gaps from logs.cyex.app.
- Link previews (embed.cyex.app, or braize.pajlada.com for Chatterino's previews): the address of a link in chat, when it scrolls into view or you hover it. Settings > Chat > Link previews.
- Usercards (api.ivr.fi, roles.tv, logs.cyex.app): the name or ID of the person whose card you open, for sub status, last stream, verified bot, roles in other channels and earlier names. Settings > Usercard, one switch per field.
- Update check (GitHub): asks for the newest release every 8 hours. Nothing about you is sent. Updates download only when you click Install. Settings > About > Check for updates.
- Points while watching (Twitch): with Extra Twitch features on for your account, the app tells Twitch once a minute which live stream you watch in it, so you earn channel points as you would on twitch.tv. Settings > Miner > Watching here earns points.

## Only when you use it

- The miner (Twitch): off until you turn on Extra Twitch features for an account (Settings > Accounts) and then the Mining switch in the Miner view. While on, it watches the channels in its list in the background with that account to collect points, drops and Twitch's watch-time badges. With Settings > Miner > Find channels for badges (off unless you turn it on) it also finds up to 10 live channels per badge itself. Earn badges on their own limits which badges it goes for.
- 7TV sign-in (api.7tv.app): only if you connect 7TV to an account. Your 7TV session and the paint and badges you pick. While you wait for 7tv.app to hand over the session, the app listens on 127.0.0.1 for up to 5 minutes. Settings > Accounts > 7TV sign-in, where you can also sign out.
- cyex cosmetics (api.cyex.app): to use cyex cosmetics the app sends api.cyex.app a signed proof of your Twitch user ID from Twitch (an ID token, made for this one request), never a Twitch token. It comes with Sign in with Twitch, or from Twitch the first time you open cyex cosmetics, in a window of the app or in your browser. In your browser the answer comes back to the app on 127.0.0.1, which listens for up to 5 minutes. After that, your badge choices, codes and uploads.
- cyex.tv sign-in (api.cyex.tv): only if you sign in there.
- Translate (Google, with Microsoft as a fallback): the text of the message you translate, or of every message in a chat you set to translate.
- GIF picker (GIPHY): what you search for.
- Captions (GitHub): off until you turn on CC on a stream and press Download. The app then gets the speech model for that language from GitHub, once. Nothing about you is sent. The captions are made on your PC: no sound and no text leaves it. Settings > Captions, where you can also remove the models.
- Emote cards (api.potat.app, api.ivr.fi): the emote's ID, for its price and status.
- Shared themes (api.cyex.app): the theme you share or report. Themes added from a link are checked for updates every 6 hours.
- Off until you turn them on: global mentions (logs.cyex.app, download only), Discord status (through the Discord app on your PC), Discord go-live posts (your own webhook), short links (is.gd or v.gd), image uploads (your own host), an ad-block proxy (your own), extra badge lists (DankChat, FFZ:AP, Chatsen, Chatterino Homies, Satorino, JilChat, Moltorino, moddex; nothing about you is sent), JilTV badges (jiltv.app: the channel and the names you see in chat, without your account), plugins and your own commands (only the sites they say they reach).

## Their privacy policies

- Twitch: https://legal.twitch.com/legal/privacy-notice/
- 7TV: https://7tv.app
- BetterTTV: https://betterttv.com
- FrankerFaceZ: https://www.frankerfacez.com/privacy
- GitHub: https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement
- Google: https://policies.google.com/privacy
- Microsoft: https://privacy.microsoft.com/privacystatement
- GIPHY: https://giphy.com/privacy
- Discord: https://discord.com/privacy
- cyex.app, api.cyex.app, logs.cyex.app, embed.cyex.app: https://cyex.app/deck/privacy/
- The community services (zneix, braize.pajlada.com, ivr.fi, roles.tv, potat.app, is.gd, the extra badge lists) publish their own terms on their sites.

## Questions

Ask at https://github.com/cyex-app/cyex-deck/issues.
