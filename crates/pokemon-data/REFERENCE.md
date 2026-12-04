# Offline team name reference

`src/species.tsv` contains 1,481 ID/name pairs extracted as inert text from the
already bundled Showdown `data/pokedex.js`, SHA-256
`56f82e131736cf0da14861517cf7392cdb807f4abec89a68b77c9386f7657fe6`.

`src/catalog.tsv` contains item, move and ability IDs/names from the bundled
`items.js`, `moves.js` and `abilities.js`. Their source checksums are respectively
`02dd05c6f78961de985a4af53cf8b662f6b12b4eb77eeca477f652f0db69d646`,
`937f8930915ebf938ac28553e0c7e00a74c6b4aaea7516a541d27ce38b497ac3`, and
`dc9636a7a4c98fd7b820da3390937e3aeefd772602448f766b6de6be1009f87b`.
The historical icon-index column is not used to acquire or decode images.
Rows with no icon index retain an empty final tab-delimited field; Git's generic
trailing-whitespace check flags these intentional TSV delimiters.
These small compiled tables resolve explicit packed names; they do not populate
an editor or fetch reference data during rendering.

The source lock is [showdown-assets.lock.json](../../scripts/showdown-assets.lock.json),
whose inspected client revision is `02c67685cc09d0191a9be015de6db9dfaf5e4159`.
That is an inspected revision, not a reproducible-build claim for the compiled
data snapshot. Reference version: `showdown-names-20261105-1`.

Source: [Pokémon Showdown data](https://play.pokemonshowdown.com/data/pokedex.js),
Pokémon Showdown / Smogon contributors (MIT). Attribution and applicable notices
remain in [public/player/NOTICE.txt](../../public/player/NOTICE.txt).
Pokémon names remain the property of their respective rights holders.

Names include alternate forms, historical and custom species; reference presence
does not establish competitive legality. The small explicit alias mapping in
`lib.rs` preserves submitted spelling and keeps forms distinct. Unknown names
remain unresolved with diagnostics. The user removed the custom team editor;
learnset and species-option catalogues are consequently absent.

Provider contracts were inspected on 2026-11-05:

- [Poképaste server](https://github.com/felixphew/pokepaste/blob/v3/server.go):
  `/<16-hex-id>/raw` returns team text.
- [Showdown team client](https://teams.pokemonshowdown.com/js/teams-view.js) and
  [query helper](https://teams.pokemonshowdown.com/js/utils.js): the read-only
  `/api/getteam` request returns packed `team` and optional `format`. Short links
  map to that same exact team, including an explicitly supplied secret suffix.
- [VRPastes](https://www.vrpastes.com/): its public client calls the read-only
  `vrpaste-backend.vercel.app/api/paste/<id>?lang=english` endpoint and returns
  normalized `teams`. Original omission provenance is unavailable and disclosed.
  Protected pastes fail closed.

Provider scripts were read as bounded text only. No runtime provider HTML,
JavaScript, image, cookie or browser profile is loaded by the importer.
