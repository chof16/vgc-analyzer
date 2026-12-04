// Restore the reviewed player snapshot without trusting a mutable CDN response.
import * as fs from 'node:fs';
import * as path from 'node:path';
import { createHash } from 'node:crypto';
import { inflateRawSync } from 'node:zlib';
import { spawnSync } from 'node:child_process';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const digest = data => createHash('sha256').update(data).digest('hex');
const notices = new Set(['notices/NOTICE.txt', 'notices/licenses/GPL-2.0.txt', 'notices/licenses/GPL-3.0.txt']);
const crcTable = Uint32Array.from({ length: 256 }, (_, index) => {
  for (let bit = 0; bit < 8; bit++) index = (index >>> 1) ^ ((index & 1) ? 0xedb88320 : 0);
  return index >>> 0;
});
export function crc32(data) {
  let crc = 0xffffffff;
  for (const byte of data) crc = crcTable[(crc ^ byte) & 255] ^ (crc >>> 8);
  return (crc ^ 0xffffffff) >>> 0;
}

function directory(filename) {
  fs.mkdirSync(filename, { recursive: true });
  const info = fs.lstatSync(filename);
  if (!info.isDirectory() || info.isSymbolicLink()) throw Error('Snapshot output must be an ordinary directory');
}

function regular(filename, maximum) {
  const info = fs.lstatSync(filename);
  if (!info.isFile() || info.isSymbolicLink() || info.size > maximum) throw Error('Unexpected snapshot input type/size');
  return fs.readFileSync(filename);
}

export function unpackSnapshot(bytes, snapshot, resources, destination) {
  if (bytes.length < 22 || bytes.length > 64 * 1024 ** 2 || bytes.length !== snapshot.bytes || digest(bytes) !== snapshot.sha256 || bytes.readUInt32LE(0) !== 0x04034b50) throw Error('Invalid snapshot signature, size or checksum');
  const expected = new Map(resources.map(entry => [`assets/${entry.path}`, entry]));
  const end = bytes.length - 22;
  if (bytes.readUInt32LE(end) !== 0x06054b50 || bytes.readUInt16LE(end + 4) || bytes.readUInt16LE(end + 6) || bytes.readUInt16LE(end + 20)) throw Error('Unsupported ZIP trailer');
  const count = bytes.readUInt16LE(end + 10), centralSize = bytes.readUInt32LE(end + 12), central = bytes.readUInt32LE(end + 16);
  if (count !== snapshot.files || count !== expected.size + notices.size || count > 8192 || bytes.readUInt16LE(end + 8) !== count || central + centralSize !== end) throw Error('Invalid ZIP directory bounds/count');
  const entries = [], seen = new Set(); let offset = central, total = 0;
  // Preflight the complete container before invoking any decompressor.
  for (let index = 0; index < count; index++) {
    if (offset + 46 > end || bytes.readUInt32LE(offset) !== 0x02014b50) throw Error('Invalid ZIP directory entry');
    const flags = bytes.readUInt16LE(offset + 8), method = bytes.readUInt16LE(offset + 10), crc = bytes.readUInt32LE(offset + 16);
    const compressed = bytes.readUInt32LE(offset + 20), size = bytes.readUInt32LE(offset + 24), nameSize = bytes.readUInt16LE(offset + 28);
    const extra = bytes.readUInt16LE(offset + 30), comment = bytes.readUInt16LE(offset + 32), attrs = bytes.readUInt32LE(offset + 38), local = bytes.readUInt32LE(offset + 42);
    const next = offset + 46 + nameSize + extra + comment, mode = attrs >>> 16;
    if (!nameSize || nameSize > 256 || next > end || extra || comment || bytes.readUInt16LE(offset + 34) || flags & ~0x800 || ![0, 8].includes(method) || !size || size > 5 * 1024 ** 2 || compressed > 5 * 1024 ** 2 || (mode & 0o170000) && (mode & 0o170000) !== 0o100000 || attrs & 0x10) throw Error('Unsafe ZIP entry metadata');
    const nameBytes = bytes.subarray(offset + 46, offset + 46 + nameSize), name = nameBytes.toString('utf8');
    if (!nameBytes.equals(Buffer.from(name)) || !/^[A-Za-z0-9_./-]+$/.test(name) || name.split('/').some(part => !part || part === '.' || part === '..') || seen.has(name) || !expected.has(name) && !notices.has(name)) throw Error('Unapproved snapshot path');
    if (local + 30 > central || bytes.readUInt32LE(local) !== 0x04034b50 || bytes.readUInt16LE(local + 6) !== flags || bytes.readUInt16LE(local + 8) !== method || bytes.readUInt32LE(local + 14) !== crc || bytes.readUInt32LE(local + 18) !== compressed || bytes.readUInt32LE(local + 22) !== size || bytes.readUInt16LE(local + 26) !== nameSize || bytes.readUInt16LE(local + 28)) throw Error('Invalid ZIP local header');
    const start = local + 30 + nameSize, finish = start + compressed;
    if (finish > central || !bytes.subarray(local + 30, start).equals(nameBytes)) throw Error('Invalid ZIP member bounds');
    total += size;
    if (total > 64 * 1024 ** 2) throw Error('Snapshot expansion exceeds limit');
    entries.push({ name, local, start, finish, size, crc, method }); seen.add(name); offset = next;
  }
  if (offset !== end) throw Error('Trailing ZIP directory bytes');
  let boundary = 0;
  for (const entry of entries.toSorted((a, b) => a.local - b.local)) {
    if (entry.local !== boundary) throw Error('Overlapping or unaccounted ZIP members');
    boundary = entry.finish;
  }
  if (boundary !== central) throw Error('Trailing ZIP member data');
  const decoded = [];
  for (const entry of entries) {
    const packed = bytes.subarray(entry.start, entry.finish), data = entry.method === 8 ? inflateRawSync(packed, { maxOutputLength: entry.size }) : packed;
    if (data.length !== entry.size || crc32(data) !== entry.crc) throw Error('Snapshot member checksum/size mismatch');
    const resource = expected.get(entry.name);
    if (resource) {
      if (data.length !== resource.bytes || digest(data) !== resource.sha256) throw Error('Snapshot differs from reviewed player lock');
      decoded.push({ name: resource.path, data });
    }
  }
  // No output is written until every member has passed all structural/hash checks.
  directory(destination);
  for (const entry of decoded) {
    const parts = entry.name.split('/');
    let parent = destination;
    for (const component of parts.slice(0, -1)) { parent = path.join(parent, component); directory(parent); }
    const filename = path.join(parent, parts.at(-1));
    try {
      const info = fs.lstatSync(filename);
      if (!info.isFile() || info.isSymbolicLink()) throw Error('Unsafe snapshot output file');
    } catch (error) { if (error.code !== 'ENOENT') throw error; }
    fs.writeFileSync(filename, entry.data, { flag: fs.constants.O_WRONLY | fs.constants.O_CREAT | fs.constants.O_TRUNC | (fs.constants.O_NOFOLLOW || 0) });
  }
  return decoded.length;
}

export function ensurePlayerCache() {
  const lockBytes = regular(path.join(root, 'scripts/showdown-assets.lock.json'), 8 * 1024 ** 2);
  const resources = JSON.parse(lockBytes).files, snapshot = JSON.parse(regular(path.join(root, 'scripts/player-cache.lock.json'), 8192));
  if (snapshot.version !== 1 || digest(lockBytes) !== snapshot.resourceLockSha256) throw Error('Player lock changed: review and publish a matching build snapshot');
  const destination = path.join(root, 'public/showdown');
  const ready = resources.every(entry => {
    try { const bytes = regular(path.join(destination, entry.path), 5 * 1024 ** 2); return bytes.length === entry.bytes && digest(bytes) === entry.sha256; } catch { return false; }
  });
  if (ready) return;
  const cache = path.join(root, '.cache/player-build'); directory(cache);
  const archive = path.join(cache, snapshot.asset);
  let bytes;
  try { bytes = regular(archive, 64 * 1024 ** 2); } catch { /* Download the exact pinned release asset below. */ }
  if (!bytes || bytes.length !== snapshot.bytes || digest(bytes) !== snapshot.sha256) {
    const result = spawnSync('gh', ['release', 'download', snapshot.tag, '--repo', snapshot.repository, '--pattern', snapshot.asset, '--dir', cache, '--clobber'], { cwd: root, stdio: 'inherit' });
    if (result.error || result.status !== 0) throw Error('Unable to retrieve the reviewed player snapshot. Sign in to GitHub CLI or use --cache-dir.');
    bytes = regular(archive, 64 * 1024 ** 2);
  }
  const count = unpackSnapshot(bytes, snapshot, resources, destination);
  console.log(`Restored ${count} checksum-pinned player resources from the reviewed build snapshot.`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try { ensurePlayerCache(); } catch (error) { console.error(error.message); process.exitCode = 1; }
}
