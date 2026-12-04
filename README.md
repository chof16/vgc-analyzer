# VGC Analyzer

A local-first desktop application for Pokémon VGC battle review, saved teams,
explicit sets and observed statistics. The interface is native Rust/GPUI; the
bundled Pokémon Showdown player presents saved animated replays.

## Download

Get the latest version from [GitHub Releases](https://github.com/chof16/vgc-analyzer/releases/latest).

Each release has one portable archive per platform, built on native runners.
Publication requires the source regression checks and both platforms' archive
inspection to pass:

| Platform | Download | Requirements |
| --- | --- | --- |
| Windows x64 | `vgc-analyzer-X.Y.Z-x86_64-pc-windows-msvc.zip` | Microsoft Edge WebView2 for replay playback |
| Linux x64 | `vgc-analyzer-X.Y.Z-x86_64-unknown-linux-gnu.tar.gz` | Ubuntu 24.04-compatible glibc and the system libraries below |

Compare the download's SHA-256 with `SHA256SUMS` from the same release before
opening it. On Linux, `sha256sum --check --ignore-missing SHA256SUMS` checks the
archive you downloaded.

Nothing is installed system-wide. Extract the archive into a folder you own, such
as `~/Apps/vgc-analyzer` or `%LOCALAPPDATA%\Programs\vgc-analyzer`, and run
`vgc-analyzer` (`vgc-analyzer.exe` on Windows) from there. Keep the program in a
folder you can write to so it can update itself.

> **Linux needs these system libraries**, which the archive does not include:
> GTK 3, WebKitGTK 4.1, libxkbcommon-x11, Vulkan and OpenSSL. On Ubuntu or Debian:
> `sudo apt install libgtk-3-0t64 libwebkit2gtk-4.1-0 libxkbcommon-x11-0 libvulkan1 libssl3t64`.
> On Arch: `sudo pacman -S gtk3 webkit2gtk-4.1 libxkbcommon-x11 vulkan-icd-loader openssl`.
> The app's Settings page lists them too.

Windows builds are not signed yet, so SmartScreen may show "Windows protected your
PC". After checking the checksum, choose **More info** and then **Run anyway**.

### Updating

**Settings** shows your version and has **Check now**. The first time the app
starts, it asks whether to check for new versions automatically, at most once a
day; you can change that answer in Settings. When a new version is available, a
banner offers **Update**, **Later** or **Skip this version**. Updating downloads
the archive for your platform, checks it against the release's `SHA256SUMS`
and checks the archive and program file types and sizes, replaces only the
program file, and asks you to restart. An update never deletes or replaces your
library; a newer version may upgrade its database format when it first opens it,
after which older versions refuse to open it.

Copies started with `--data-dir` (test libraries) and development builds never
replace themselves; they open the release page instead. You can also update by
hand: extract the new archive over the old folder.

The replay
engine and static fallback artwork are bundled for offline playback. Animated
sprites download only as needed from a fixed PokeAPI GitHub revision and remain
in the local `artwork-v1/` cache. The 256 MiB cache evicts its oldest files when
needed. Downloads and cached bytes must pass catalog SHA-256 and full bounded
GIF validation before decoding. An uncached sprite uses static artwork when
offline or unavailable; the app does not download the full sprite collection.
On Wayland, replay playback currently
needs XWayland. Browser capture uses a paired loopback connection on both
platforms (see [Automatic Showdown capture](#automatic-showdown-capture));
pairing a real browser on Windows still needs user verification.

## What you can do

- Import supported Showdown replay URLs, protocol logs and JSON exports.
- Review replays, recorded ratings, observed leads/backs and private notes.
- Import immutable teams from Poképaste, VRPastes, Showdown team links or pasted
  export text. Compare two versions of the same team and their explicit linked
  game records.
- Record ordered sets and reconcile saved games without counting them twice.
- Use Home and team Stats for recorded rating history, win rates and recent
  activity. Unknown evidence remains unknown; game and set rates stay separate.

There is no custom team builder or comparison between different logical teams.

## Automatic Showdown capture

Automatic capture needs the VGC Analyzer browser extension, distributed
separately from the app. The downloads do not include one. The extension reads the
battles you play in your browser, including battles that hide spectators, and
sends each finished battle to the app on this device.

1. Install the extension: in Chrome, Edge, Brave or Chromium, from the
   [Chrome Web Store](https://chromewebstore.google.com/detail/vgc-analyzer-local-captur/nnmfahaonnmidmdfoaoaffjbhkmnopgj).
   Firefox is also supported.
2. Open **Connect** in VGC Analyzer and choose **Pair an extension**. The app
   shows a single-use code that expires after two minutes. Enter it in the
   extension's pairing screen.
3. Refresh Showdown before starting a new battle. The extension observes only
   battles you take part in on `https://play.pokemonshowdown.com/`.
4. To create sets automatically, save your Showdown name and enable automatic
   sets in Connect. Grouping requires explicit recorded series information.

Connect lists every paired extension with its name, origin and last-seen time.
**Revoke** removes one immediately, and **Pause capture** stops saving for all of
them without unpairing. Up to 16 extensions can be paired. Nothing is registered
with your browsers: while it runs, the app listens on `127.0.0.1` ports 47615 to
47619 and writes no browser configuration. Only paired extension origins can
connect; every request and reply is signed with the key agreed at pairing, and
web pages, including Showdown itself, are refused.

Extensions may keep completed games pending while the app is closed or paused and
deliver them when it is available again. Missed openings and incomplete games
cannot be recovered automatically; ordinary replay import remains available. If
you import the official replay of a captured battle later, it is recognised as
the same battle and counted as a duplicate.

If Connect reports that no local port could be opened, another program or a
second copy of the app is using ports 47615 to 47619; capture stays off until
they are free. Your library is unaffected.

## Your data

Saved data stays in your local application-data directory, separate from the
program folder: `~/.local/share/local.vgc.analyzer/` on Linux and
`%APPDATA%\local.vgc.analyzer\` on Windows. Settings shows the exact path.
Updating or moving the program keeps it; deleting this directory deletes your
library. Do not put it in the source repository or release archive. The app does
not upload your library, notes or captured battles to a cloud service. Explicit
URL imports fetch the replay you selected. Browser capture stays on this device:
the extension talks only to the app's loopback listener, and the app makes no
Showdown connection of its own. Artwork acquisition sends only known sprite paths
to PokeAPI's GitHub asset host, without player names, replay contents or library
data. Update checks ask GitHub for the newest release only when you choose
**Check now** or turn on automatic checks. See the [privacy policy](PRIVACY.md)
for the app and the browser extension.

## Build from source

Use the pinned Rust toolchain in `rust-toolchain.toml`, Node.js 22.22.2 or later,
pnpm 12.8.1, and the native development dependencies for GPUI/WebKitGTK. Linux
builds need a C/C++ toolchain, CMake, pkg-config, GTK 3/WebKitGTK development files,
OpenSSL and X11/Wayland graphics development libraries. Use pnpm, not npm or yarn.

```sh
pnpm install --frozen-lockfile
pnpm player:prepare
cargo build --locked --release -p vgc-desktop --bin vgc-analyzer
./target/release/vgc-analyzer
```

Player preparation restores a checksum-pinned build snapshot from this
repository's `player-cache-v1` release, then validates every resource against
the existing player lock. Live CDN changes cannot replace the reviewed runtime.
Source builds download it with a signed-in GitHub CLI, or use an explicitly
supplied verified cache. No GitHub credentials are
needed to run a downloaded app. A release archive also contains `player-assets/` as
a verified cache for rebuilding the same snapshot:

```sh
pnpm player:prepare -- --cache-dir /absolute/path/to/extracted/player-assets
```

Only compact animated-sprite metadata is tracked; bulk GIFs stay out of Git and
the executable. Sprite acquisition happens in the native application service;
the isolated replay page has no external network access. Player engine/static
resources are still checksum-validated before embedding. Build outputs and
generated player resources stay out of Git.

## Checks and packaging

```sh
cargo test --locked --workspace
pnpm test
pnpm lint
pnpm release:audit
pnpm release:build
```

Packaging needs only the system `tar` (bsdtar on Windows, which ships with
Windows 10 and later). The release script builds with stripped symbols and
remapped source paths, stages the program with its notices, then packs one
`.tar.gz` (Linux) or `.zip` (Windows) archive with the program at its root,
extracts it again to inspect it, and writes checksums under `dist/upload/`. It
does not install over your running app.

To release a new version, update both version manifests and merge the change to
`main`. On every push or merge to `main`, the `Desktop releases` GitHub workflow
first checks whether the manifest version is already published; if it is, nothing
is built. Otherwise it builds Linux and Windows on native runners, keeps both
archives as workflow downloads for seven days and, when the Linux job's
regression checks and both archive inspections pass, tags the commit `vX.Y.Z`
and publishes it as the latest full release, which the app's updater offers.
Builds stop early unless the `VGC_COMPANION_STORE_URL` repository variable holds
the extension's store listing. A newer push to `main` cancels an unfinished one.
Pushing a matching `vX.Y.Z` Git tag by hand also publishes it.
A manual dispatch can retry an existing version
tag; choosing a single platform builds and inspects only that archive without
publishing, for debugging packaging. Both platforms must pass before publication.
Upload failures leave a draft. Repository visibility stays unchanged. The workflow
uses fixed action commits and shared Rust dependency caches.
Pull requests run only the `Regression checks` workflow, once on Linux, using the
same release profile/remapping as release builds. Merges to `main` do not rerun
it; a release reruns the same checks inside its Linux release job, before the
release build on the same runner and cache. Tag pushes
dispatch packaging from the default branch so caches remain reusable across
releases. Only this dispatch job can trigger workflows; repository-content write
permission is confined to the final release job.

After fetching the locked dependency sources, `node scripts/release.mjs notices`
checks notice collection for both targets without compiling the app. Missing
upstream notices have recorded provenance; original manifests and checksum-verified
crate sources accompany supplemental terms.

## License and credits

Original application code is [MIT licensed](LICENSE). Third-party components and
Pokémon artwork retain their own terms; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)
and `public/player/NOTICE.txt`. The download includes component notices and
original bundled player resource files. VGC Analyzer is not affiliated with
Nintendo, Creatures, GAME FREAK, The Pokémon Company or Pokémon Showdown.
