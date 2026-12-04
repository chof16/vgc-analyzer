# Local Pokémon sprites

This independent Rust module contains a compact artwork catalog, the species/form
lookup in `names.json`, bounded GIF validation and the replay presentation adapter.
It has no network client or filesystem API. The application service owns acquisition
and the persistent local cache. Bulk GIFs in the developer's `assets/` directory
are ignored by Git and are not embedded in the executable.

Use `vgc_sprites::species` for a Pokémon name, `vgc_sprites::get` for an exact local
asset key, and the exported path constants for replay webview serving.
JavaScript test tooling resolves local files through `#sprites/*`.
Native team previews and sheets keep their original static PNG sprites.

Before any cached/downloaded GIF reaches an image decoder, the application checks
its catalog SHA-256 and this module validates its signature, container, palette,
LZW stream, dimensions and animation budget. Limits are 5 MiB per file,
1024 × 1024 pixels, 512 frames, and 64 MiB of full-frame decoded RGBA per GIF.
The catalog is limited to 6500 entries. Builds need no GIF downloads. Previously
cached animations work offline; uncached failures keep bundled static artwork.

The catalog describes 6261 validated GIFs. Thirty-five original candidates were excluded
because their compressed pixel data failed validation or their animation exceeded
the decoded-memory limit. Species/forms or variants missing from this collection
retain the application's existing local fallback artwork.

Image contents are copyright The Pokémon Company. Showdown battle animation
sprites were created by the Smogon community. This module contains presentation
assets only; it does not implement battle mechanics.
