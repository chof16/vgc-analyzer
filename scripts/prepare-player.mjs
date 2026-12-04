// Acquire Showdown's existing compiled player at build time. No battle logic lives here.
import { createHash } from 'node:crypto';
import { readFile, writeFile, mkdir, unlink, mkdtemp } from 'node:fs/promises';
import { dirname, resolve, join } from 'node:path';
import { tmpdir } from 'node:os';
import { Script } from 'node:vm';
import { inflateSync } from 'node:zlib';
import { pathToFileURL } from 'node:url';
import { ensurePlayerCache } from './player-cache.mjs';

const origin = 'https://play.pokemonshowdown.com/';
const destination = resolve('public/showdown');
const lockPath = resolve('scripts/showdown-assets.lock.json');
const refresh = process.argv.includes('--refresh');
// Optional read-only cache from an existing verified build. Every byte still
// passes the same lock, structure and image validation before local generation.
const cacheIndex = process.argv.indexOf('--cache-dir');
const cacheDirectory = cacheIndex < 0 ? null : resolve(process.argv[cacheIndex + 1] || '');
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const crc = bytes => {
  let value = 0xffffffff;
  for (const byte of bytes) {
    value ^= byte;
    for (let bit = 0; bit < 8; bit++) value = (value >>> 1) ^ ((value & 1) ? 0xedb88320 : 0);
  }
  return (value ^ 0xffffffff) >>> 0;
};

// Signature, chunk structure/CRC, dimensions, frame count and bounded DEFLATE
// are checked before any browser image decoder receives the generated assets.
export function validatePng(bytes, profile = 'image') {
  if (bytes.length > 5 * 1024 * 1024 || bytes.length < 45 || bytes.subarray(0, 8).toString('hex') !== '89504e470d0a1a0a') throw Error('Invalid PNG signature/size');
  if (bytes.toString('ascii', 12, 16) !== 'IHDR' || bytes.readUInt32BE(8) !== 13) throw Error('Invalid PNG header');
  const width = bytes.readUInt32BE(16), height = bytes.readUInt32BE(20);
  // The single checksum-pinned upstream icon atlas is tall but only ~2 megapixels.
  // This exact-size build-time exception does not relax the normal image policy.
  const dimensionsAllowed = profile === 'pokemon-icons' ? width === 480 && height === 4110 : width <= 2048 && height <= 2048;
  if (!width || !height || !dimensionsAllowed || width * height > 4_000_000 || bytes[26] || bytes[27] || bytes[28] > 1) throw Error('Unsupported PNG dimensions/encoding');
  if (![1, 2, 4, 8, 16].includes(bytes[24]) || ![0, 2, 3, 4, 6].includes(bytes[25])) throw Error('Invalid PNG pixel format');
  let offset = 8, chunks = 0, ended = false;
  const image = [];
  while (offset + 12 <= bytes.length && chunks++ < 4096) {
    const size = bytes.readUInt32BE(offset), end = offset + size + 12;
    if (end > bytes.length) throw Error('Truncated PNG chunk');
    const kind = bytes.toString('ascii', offset + 4, offset + 8);
    if (crc(bytes.subarray(offset + 4, end - 4)) !== bytes.readUInt32BE(end - 4)) throw Error('Invalid PNG checksum');
    if (['acTL', 'fcTL', 'fdAT'].includes(kind)) throw Error('Animated images are not allowed');
    if (kind === 'IDAT') image.push(bytes.subarray(offset + 8, end - 4));
    offset = end;
    if (kind === 'IEND') { ended = size === 0; break; }
  }
  if (!ended || offset !== bytes.length || !image.length) throw Error('Incomplete PNG');
  if (!inflateSync(Buffer.concat(image), { maxOutputLength: 16 * 1024 * 1024 }).length) throw Error('Invalid PNG pixels');
  return { width, height };
}

async function download(url, maximum = 8 * 1024 * 1024) {
  if (new URL(url).origin !== origin.slice(0, -1) && url !== 'https://code.jquery.com/jquery-3.7.1.min.js') throw Error('Unapproved provider');
  const response = await fetch(url, { redirect: 'error', signal: AbortSignal.timeout(30_000) });
  if (!response.ok) throw Error(`Asset request failed: ${response.status}`);
  const chunks = []; let size = 0;
  for await (const chunk of response.body) {
    size += chunk.length;
    if (size > maximum) throw Error('Asset exceeds size limit');
    chunks.push(chunk);
  }
  return Buffer.concat(chunks);
}

async function main() {
  let lock;
  if (!refresh) {
    lock = JSON.parse(await readFile(lockPath, 'utf8'));
    if (lock.version !== 1 || lock.files.length > 8000) throw Error('Invalid player asset lock');
    if (!cacheDirectory) ensurePlayerCache();
  } else {
    const paths = [
      'js/lib/jquery-3.7.1.min.js', 'js/battle-sound.js', 'js/battledata.js',
      'data/pokedex-mini.js', 'data/pokedex-mini-bw.js', 'data/graphics.js',
      'data/pokedex.js', 'data/moves.js', 'data/abilities.js', 'data/items.js',
      'js/battle-tooltips.js', 'js/battle.js', 'style/battle.css', 'style/battle-log.css',
    ];
    for (const folder of ['sprites/gen5', 'sprites/gen5-back', 'sprites/types', 'sprites/categories', 'fx']) {
      const index = (await download(origin + folder + '/', 2 * 1024 * 1024)).toString('utf8');
      const names = [...index.matchAll(/href="(?:\.\/)?([a-zA-Z0-9_-]+\.png)"/g)].map(match => match[1]).filter(name => name !== 'bone.png');
      if (!names.length || names.length > 2000) throw Error('Unexpected sprite index');
      paths.push(...names.map(name => `${folder}/${name}`));
    }
    paths.push('sprites/pokemonicons-pokeball-sheet.png', 'sprites/pokemonicons-sheet.png', 'sprites/itemicons-sheet.png', 'sprites/trainers/unknown.png');
    lock = { version: 1, provider: origin, inspectedSource: '02c67685cc09d0191a9be015de6db9dfaf5e4159', files: [...new Set(paths)].map(path => ({ path })) };
  }
  let next = 0, total = 0, complete = 0;
  async function worker() {
    while (next < lock.files.length) {
      const entry = lock.files[next++];
      if (!/^(?:js|data|style|sprites|fx)\/[a-zA-Z0-9_./-]+\.(?:js|css|png)$/.test(entry.path) || entry.path.includes('..')) throw Error('Invalid asset path');
      const file = resolve(destination, entry.path);
      let bytes = await readFile(file).catch(() => null);
      if ((!bytes || (!refresh && hash(bytes) !== entry.sha256)) && cacheDirectory) {
        bytes = await readFile(resolve(cacheDirectory, entry.path)).catch(() => null);
      }
      if (!bytes || (!refresh && (!entry.sha256 || hash(bytes) !== entry.sha256))) bytes = await download(entry.path === 'js/lib/jquery-3.7.1.min.js' ? 'https://code.jquery.com/jquery-3.7.1.min.js' : origin + entry.path);
      if (entry.path.endsWith('.png')) entry.dimensions = validatePng(bytes, entry.path === 'sprites/pokemonicons-sheet.png' ? 'pokemon-icons' : 'image');
      else {
        const text = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
        if (/^\s*</.test(text)) throw Error('HTML is not a player resource');
        if (entry.path.endsWith('.js')) new Script(text, { filename: entry.path });
      }
      total += bytes.length;
      if (total > 64 * 1024 * 1024) throw Error('Player resource budget exceeded');
      const checksum = hash(bytes);
      if (!refresh && checksum !== entry.sha256) throw Error(`Upstream resource changed: ${entry.path}. Review before refreshing the lock.`);
      entry.sha256 = checksum; entry.bytes = bytes.length;
      await mkdir(dirname(file), { recursive: true });
      await writeFile(file, bytes);
      if (++complete % 100 === 0 && refresh) console.log(`Prepared ${complete}/${lock.files.length} upstream player assets`);
    }
  }
  await Promise.all(Array.from({ length: 4 }, worker));
  if (refresh) await writeFile(lockPath, JSON.stringify({ ...lock, files: undefined }, null, 2).slice(0, -2) + ',\n  "files": [\n' + lock.files.map(entry => '    ' + JSON.stringify(entry)).join(',\n') + '\n  ]\n}\n');
  await unlink(resolve(destination, 'js/lib/jquery-2.2.4.min.js')).catch(() => {});
  await unlink(resolve(destination, 'fx/bone.png')).catch(() => {});
  console.log(`Showdown ready: ${complete} checksum-verified local files, ${(total / 1024 / 1024).toFixed(1)} MiB.`);
}
// Additive artwork review: generated PNGs are validated before any decoder sees
// them. Write a proposal under /tmp; the tracked lock is edited visibly only.
async function proposeArtwork() {
  const lock = JSON.parse(await readFile(lockPath, 'utf8'));
  if (lock.version !== 1 || lock.files.length > 8000) throw Error('Invalid player asset lock');
  const existing = new Set(lock.files.map(file => file.path));
  const engine = await readFile(resolve(destination, 'js/battledata.js'), 'utf8');
  const avatarStart = engine.indexOf('BattleAvatarNumbers={');
  const avatarEnd = engine.indexOf('};', avatarStart);
  if (avatarStart < 0 || avatarEnd - avatarStart > 256 * 1024) throw Error('Unrecognized pinned avatar table');
  const avatars = new Set([...engine.slice(avatarStart, avatarEnd).matchAll(/^\d+:'([a-z0-9-]+)',?$/gm)].map(match => match[1]));
  if (!avatars.size || avatars.size > 2000) throw Error('Invalid pinned avatar names');
  const paths = [];
  for (const folder of ['sprites/gen5-shiny', 'sprites/gen5-back-shiny', 'sprites/trainers']) {
    const bytes = await download(origin + folder + '/', 2 * 1024 * 1024);
    const index = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
    const names = [...new Set([...index.matchAll(/href="(?:\.\/)?([a-zA-Z0-9_-]+\.png)"/g)].map(match => match[1]))];
    if (!names.length || names.length > 2000) throw Error('Unexpected artwork index');
    paths.push(...names.sort().filter(name => folder === 'sprites/trainers'
      ? avatars.has(name.slice(0, -4)) || /^unknownf?(?:-flipped)?\.png$/.test(name)
      : existing.has(`${folder.replace('-shiny', '')}/${name}`))
      .map(name => `${folder}/${name}`).filter(path => !existing.has(path)));
  }
  console.log(`Artwork review: ${paths.length} additions, ${lock.files.length + paths.length} total files`);
  if (lock.files.length + paths.length > 8000) throw Error('Artwork file budget exceeded');
  let next = 0, complete = 0, total = lock.files.reduce((sum, file) => sum + file.bytes, 0);
  const added = Array(paths.length), rejected = [];
  async function worker() {
    while (next < paths.length) {
      const index = next++, path = paths[index];
      const bytes = await download(origin + path, 5 * 1024 * 1024);
      let dimensions;
      try { dimensions = validatePng(bytes); }
      catch (error) { rejected.push({ path, reason: error.message }); continue; }
      total += bytes.length;
      if (total > 64 * 1024 * 1024) throw Error('Player resource budget exceeded');
      const file = resolve(destination, path);
      await mkdir(dirname(file), { recursive: true });
      await writeFile(file, bytes);
      added[index] = { path, dimensions, sha256: hash(bytes), bytes: bytes.length };
      if (++complete % 200 === 0) console.log(`Validated artwork ${complete}/${paths.length}`);
    }
  }
  await Promise.all(Array.from({ length: 8 }, worker));
  const accepted = added.filter(Boolean);
  const proposal = await mkdtemp(join(tmpdir(), 'vgc-player-artwork-'));
  // Bounded review chunks keep the visible lock patch manageable.
  for (let index = 0; index < accepted.length; index += 100) {
    await writeFile(join(proposal, `${index / 100}.json`), JSON.stringify(accepted.slice(index, index + 100)));
  }
  await writeFile(join(proposal, 'summary.json'), JSON.stringify({ chunks: Math.ceil(accepted.length / 100), files: accepted.length, totalBytes: total, rejected }));
  console.log(`Artwork proposal: ${proposal}`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  if (process.argv.includes('--propose-artwork')) await proposeArtwork();
  else await main();
}
