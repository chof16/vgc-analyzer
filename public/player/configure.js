'use strict';
// Point the existing renderer at validated local resources. Never hotlink artwork.
Dex.resourcePrefix = '/showdown/';
Dex.fxPrefix = '/showdown/fx/';
Dex.loadedSpriteData = { xy: 1, bw: 1 };
Dex.prefs = key => ['nogif', 'bwgfx', 'nopastgens'].includes(key);
const localAvatars = new Set(ReplayArtwork.avatars);
Dex.resolveAvatar = avatar => {
  const name = Object.hasOwn(BattleAvatarNumbers, avatar) ? BattleAvatarNumbers[avatar] : avatar;
  return `/showdown/sprites/trainers/${typeof name === 'string' && localAvatars.has(name) ? name : 'unknown'}.png`;
};
// The immutable local bundle needs no upstream cache-busting query. Keep icon
// selection, ordering, status and fainting logic in the upstream renderer.
for (const [method, atlas] of [['getPokemonIcon', 'pokemonicons-sheet'], ['getItemIcon', 'itemicons-sheet']]) {
  const original = Dex[method].bind(Dex);
  Dex[method] = (...args) => original(...args).replace(`${atlas}.png?v22`, `${atlas}.png`).replace(`${atlas}.png?v1`, `${atlas}.png`);
}
BattleLog.prefs = Dex.prefs;
// Rich replay HTML is always treated as text, including upstream's optional HTML paths.
BattleLog.sanitizeHTML = BattleLog.escapeHTML;
BattleLog.parseMessage = BattleLog.escapeHTML;
BattleSound.setMute(true);
// Keep upstream's species icons, roster ordering and fainted/status treatment.
// Its checksum-pinned icon atlas is served locally alongside battlefield sprites.
