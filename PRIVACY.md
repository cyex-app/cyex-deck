# Privacy

cyex deck has no accounts of its own, no ads, no analytics and no crash reporting. Settings, logs and crash reports stay on your PC. Sign-in tokens stay in the Windows Credential Manager or the Linux keyring.

To work, the app talks to the services below. Each one sees your IP address and the app's name and version. The list says what else goes there and where to turn it off.

## Needed to watch and chat

- Twitch (twitch.tv, its API, chat, video and picture servers): the channels you open, your chat messages and, once you sign in, your Twitch account. This is the app's job, so it can't be turned off.

## On unless you turn it off

- 7TV, BetterTTV, FrankerFaceZ: the IDs of the channels you open, to load their emotes and badges. Settings > Emotes and badges, one switch per service.
- 7TV and BetterTTV presence: when you're signed in, your Twitch account and the chat you're in, so other people see your 7TV paint and badges. Settings > Emotes and badges > Send presence to 7TV and BTTV.
- cyex.tv (api.cyex.tv): the IDs of the channels you open and of the people chatting there, to load cyex.tv emotes, paints and badges. Settings > Emotes and badges > cyex.tv emotes, and cyex.tv paints and badges.
- cyex badges (api.cyex.app): downloads the public badge list. Nothing about you is sent. Settings > Emotes and badges > cyex badges.
- Chat history (recent-messages.zneix.eu, then logs.cyex.app): the name of the channel you open, to show the last messages. Settings > Chat > Recent history, and Fill gaps from logs.cyex.app.
- Link previews (embed.cyex.app, or braize.pajlada.com for Chatterino's previews): the address of a link in chat, when it scrolls into view or you hover it. Settings > Chat > Link previews.
- Usercards (api.ivr.fi, roles.tv, logs.cyex.app): the name of the person whose card you open, for sub status, last stream, roles and earlier names. Settings > Usercard, one switch per field.
- Update check (GitHub): asks for the newest release every 8 hours. Nothing about you is sent. Settings > About > Check for updates.
- Points while watching (Twitch): when you've signed in for the miner, the app tells Twitch every minute which live stream you watch, so you earn channel points as you would on twitch.tv. Settings > Miner > Watching here earns points.

## Only when you use it

- The miner: collects points and drops for the channels in its list, and for badge campaigns, once you sign in for it. The Mining switch in the Miner view.
- cyex cosmetics (api.cyex.app): opening it sends your Twitch sign-in token once, to confirm who you are with Twitch. The server doesn't store or log the token. After that, your badge choices and codes.
- cyex.tv sign-in (api.cyex.tv): only if you sign in there.
- Translate (Google, with Microsoft as a fallback): the text of the message you translate, or of every message in a chat you set to translate.
- GIF picker (GIPHY): what you search for.
- Emote cards (api.potat.app, api.ivr.fi): the emote's ID, for its price and status.
- Shared themes (api.cyex.app): the theme you share. Themes added from a link are checked for updates every 6 hours.
- Off by default: global mentions (logs.cyex.app, download only), Discord status (through the Discord app on your PC), Discord go-live posts (your own webhook), short links (is.gd or v.gd), image uploads (your own host), extra badge lists (DankChat, FFZ:AP, Chatsen, Chatterino Homies, Satorino; nothing about you is sent), plugins and your own commands (only the sites they say they reach).

## Questions

Ask at https://github.com/cyex-app/cyex-deck/issues. The privacy policy of the cyex.app website and api.cyex.app is at https://cyex.app/deck/privacy/.
