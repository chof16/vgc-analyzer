# Third-party components and artwork

The root MIT license covers original VGC Analyzer code. It does not replace the
licenses or ownership of third-party code, reference data, fonts or artwork.

- **Pokémon Showdown replay/animation engine and data:** Pokémon Showdown/Smogon
  contributors. The replay engine's MIT headers are distinct from the full
  client's AGPL license. The compiled player is a checksum-pinned upstream
  snapshot, not a claimed reproducible build of the inspected client commit.
- **jQuery 3.7.1:** OpenJS Foundation and contributors, MIT.
- **Upstream battle styles:** original GPLv2 notices and source CSS are retained.
- **Effects:** CC0 and the separately credited GPL/CC-BY-SA effects described in
  `public/player/NOTICE.txt`. Unestablished bone artwork is excluded.
- **Pokémon names, sprites and artwork:** their respective rights holders,
  including Nintendo, Creatures, GAME FREAK and The Pokémon Company. The Smogon
  community contributed Showdown presentation sprites. The app's MIT license
  does not license this artwork or establish unrestricted redistribution rights.
  Animated sprites are acquired on demand from the PokeAPI sprite repository,
  with a fixed source revision and per-file SHA-256, rather than redistributed
  as a bulk GIF collection inside the source repository or executable.
- **Rust dependencies:** retain their individual licenses. The binary download
  includes collected package license/notice files and a package/license index.
  When a published crate omits its license file, supplemental upstream notices,
  declared package authors and its checksum-verified original source are retained.
  Supplemental provenance distinguishes notices at the crate's recorded source
  commit from later upstream notices and standard license terms.

The detailed player credits, links and component terms are retained in
[public/player/NOTICE.txt](public/player/NOTICE.txt), its `licenses/` directory
and [crates/sprites/README.md](crates/sprites/README.md). Generated downloads put
these notices alongside the executable and include the exact locked player
resource files under `player-assets/`.

Source references:

- https://github.com/smogon/pokemon-showdown-client
- https://github.com/smogon/pokemon-showdown
- https://github.com/smogon/sprites
- https://github.com/PokeAPI/sprites
- https://jquery.com/license/

This project claims no affiliation with those projects or rights holders.
