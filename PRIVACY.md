# Privacy policy

Effective 4 December 2026.

This policy covers the VGC Analyzer desktop app and the VGC Analyzer Local
Capture browser extension. Both are built to keep your data on your own
computer. Neither one sends your data to the developer or to anyone else.

## The browser extension

**What it reads.** The extension reads the battles you take part in on
`https://play.pokemonshowdown.com/`. A battle log includes the players' Showdown
names, the teams and moves shown during the battle, and can include messages sent
in the battle room. The extension does not read other websites, your browsing
history, your Showdown password or your account settings.

**Where it sends data.** Each finished battle is sent only to the VGC Analyzer
desktop app you paired it with, on the same computer, over the local loopback
address `127.0.0.1` (ports 47615 to 47619). Nothing is sent over the internet.
Every request and reply is signed with a key agreed when you pair, so web pages,
including Showdown itself, cannot read or imitate this connection.

**What it stores.** The extension stores, in your browser's extension storage:

- the pairing key it shares with the desktop app and the app's local port;
- your settings, such as whether desktop save notifications are on;
- completed battles waiting to be delivered while the app is closed or capture
  is paused.

**Notifications.** If you turn on desktop save notifications, the extension
shows a notification on your computer when a battle is saved. These are created
locally and are not sent anywhere.

## The desktop app

The app stores your library (teams, battles, sets, notes and settings) in a local
database in your application-data directory. On Linux this is usually
`~/.local/share/local.vgc.analyzer/`; on Windows, `%APPDATA%\local.vgc.analyzer\`.
It does not upload your library to a cloud service.

The app connects to the internet only when you ask it to:

- importing a replay or team from a link fetches that link;
- downloading Pokémon artwork requests known sprite files from PokeAPI's GitHub
  asset host, without player names, battle contents or library data;
- checking for updates asks GitHub for the newest VGC Analyzer release. This
  happens when you choose **Check now** in Settings or, only if you turn on
  automatic checks, at most once a day. The request carries the app's version
  in its user agent and nothing from your library. Installing an update
  downloads the release archive and its checksum file from GitHub.

GitHub, as the host of these requests, receives your IP address and the request
itself under [its own privacy statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement).
The app stores only your answer, the time of the last check and any version
you chose to skip.

The app never connects to Showdown itself; captured battles come only from your
paired extension.

## What the developer receives

Nothing. There is no account, no analytics, no telemetry, no advertising and no
tracking. Your data is not sold, shared with third parties, used for purposes
unrelated to reviewing your own battles, or used to determine creditworthiness
or for lending.

## Your control over your data

- **Pause capture** in the app's Connect screen stops saving battles from every
  paired extension.
- **Revoke** in Connect unpairs one extension immediately. The extension can
  also disconnect itself.
- Removing the extension from your browser deletes its stored data.
- Deleting the app's application-data directory deletes your library.

## Changes and contact

Changes to this policy are published in this file, with a new effective date.
Questions can be asked in the project's
[issue tracker](https://github.com/chof16/vgc-analyzer/issues).
