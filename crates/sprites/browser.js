'use strict';
// Local GIF lookup and presentation adapter; no acquisition or provider API.
// Retain upstream's species, transformation, facing and size decisions, then
// replace the selected static image with the corresponding local Showdown GIF.
// Keeping its static preference avoids requests for unbundled upstream GIF URLs.
window.localPokemonGif = (name, back = false, shiny = false, female = false) => {
  const key = String(name).toLowerCase().replace(/[^a-z0-9]/g, '');
  const number = Object.hasOwn(LocalSprites.names, key) ? LocalSprites.names[key] : null;
  if (!number) return null;
  const facing = back ? 'back/' : '';
  // Never substitute a front sprite for a missing back or a different form.
  const candidates = [
    `${facing}${shiny ? 'shiny/' : ''}${female ? 'female/' : ''}${number}.gif`,
    `${facing}${shiny ? 'shiny/' : ''}${number}.gif`,
    `${facing}${number}.gif`,
  ];
  for (const path of candidates) if (Object.hasOwn(LocalSprites.sprites, path)) {
    const [w, h] = LocalSprites.sprites[path];
    return { url: `/sprites/${path}`, w, h };
  }
  return null;
};
const originalSpriteData = Dex.getSpriteData.bind(Dex);
// The native protocol downloads only catalog-selected images. Keep the exact
// bundled static choice for offline/error fallback, including form and facing.
window.localPokemonFallbacks = new Map();

// The renderer's Mega/Primal badges are separate PNGs, not Pokémon GIFs.
// Replace only its fixed generated image tags with local text before DOM parsing;
// there is no missing-image request and no question-mark species fallback.
window.installLocalFormLabels = SpriteType => {
  const statbar = SpriteType.prototype.getStatbarHTML;
  const labels = { mega: 'Mega', alpha: 'Primal', omega: 'Primal' };
  SpriteType.prototype.getStatbarHTML = function (pokemon) {
    return statbar.call(this, pokemon).replace(
      /<img src="\/showdown\/sprites\/misc\/(mega|alpha|omega)\.png"[^>]*>/g,
      (_, symbol) => `<small class="battle-form-label">${labels[symbol]}</small>`,
    );
  };
};

Dex.getSpriteData = (pokemon, isFront, options = {}) => {
  const sprite = originalSpriteData(pokemon, isFront, options);
  const match = sprite.url.match(/\/gen5(-back)?(-shiny)?\/([a-z0-9-]+)\.png$/);
  if (!match) return sprite;
  const exact = match[3].replace(/[^a-z0-9]/g, '');
  const name = !Object.hasOwn(LocalSprites.names, exact) && match[3].endsWith('-f') ? match[3].slice(0, -2) : match[3];
  const gif = localPokemonGif(name, Boolean(match[1]), Boolean(match[2]), options.gender === 'F' || name !== match[3]);
  if (!gif) return sprite;
  // Static upstream frames are 96px, with Dynamax/Totem scaling already applied.
  // These GIFs use modern Showdown geometry. Gen 5 doubles the near-side
  // perspective scale, which makes back sprites overflow and miss their bars.
  const w = gif.w * sprite.w / 96, h = gif.h * sprite.h / 96;
  // Back GIF canvases vary in height and may leave room above animated wings.
  // Anchor their lower edge to the existing slot's 96px frame baseline instead
  // of centering every canvas, which drops tall sprites below the battlefield.
  const y = sprite.y + (match[1] ? (sprite.h - h) / 2 : 0);
  if (localPokemonFallbacks.size >= 6500) localPokemonFallbacks.clear();
  localPokemonFallbacks.set(gif.url, sprite.url);
  return { ...sprite, gen: 6, url: gif.url, w, h, y, pixelated: false };
};
