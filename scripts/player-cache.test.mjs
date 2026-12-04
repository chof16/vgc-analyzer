import test from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { deflateRawSync } from 'node:zlib';
import { createHash } from 'node:crypto';
import { unpackSnapshot, crc32 } from './player-cache.mjs';

const hash = data => createHash('sha256').update(data).digest('hex');
const payload = Buffer.from('// synthetic player fixture\n');
const resources = [{ path: 'js/battle.js', bytes: payload.length, sha256: hash(payload) }];
const noticeNames = ['notices/NOTICE.txt', 'notices/licenses/GPL-2.0.txt', 'notices/licenses/GPL-3.0.txt'];

function archive(firstName = 'assets/js/battle.js', options = {}) {
  const locals = [], centrals = [], items = [[firstName, payload], ...noticeNames.map(name => [name, Buffer.from('fixture notice')])];
  let offset = 0;
  for (const [name, bytes] of items) {
    const filename = Buffer.from(name), packed = deflateRawSync(bytes), local = Buffer.alloc(30), central = Buffer.alloc(46);
    const crc = crc32(bytes), size = options.claimedSize || bytes.length;
    local.writeUInt32LE(0x04034b50); local.writeUInt16LE(20, 4); local.writeUInt16LE(8, 8);
    local.writeUInt32LE(crc, 14); local.writeUInt32LE(packed.length, 18); local.writeUInt32LE(size, 22); local.writeUInt16LE(filename.length, 26);
    central.writeUInt32LE(0x02014b50); central.writeUInt16LE(20, 4); central.writeUInt16LE(20, 6); central.writeUInt16LE(8, 10);
    central.writeUInt32LE(crc, 16); central.writeUInt32LE(packed.length, 20); central.writeUInt32LE(size, 24); central.writeUInt16LE(filename.length, 28);
    central.writeUInt32LE((options.mode || 0o100600) * 65536 >>> 0, 38); central.writeUInt32LE(offset, 42);
    locals.push(local, filename, packed); centrals.push(central, filename); offset += local.length + filename.length + packed.length;
  }
  const directory = Buffer.concat(centrals), end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50); end.writeUInt16LE(items.length, 8); end.writeUInt16LE(items.length, 10); end.writeUInt32LE(directory.length, 12); end.writeUInt32LE(offset, 16);
  const bytes = Buffer.concat([...locals, directory, end]);
  return { bytes, snapshot: { bytes: bytes.length, sha256: hash(bytes), files: items.length } };
}

function temporary(t) {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'vgc-player-cache-test-'));
  t.after(() => fs.rmSync(directory, { recursive: true, force: true })); return directory;
}

test('snapshot CRC matches the standard vector and valid resources restore without network', t => {
  assert.equal(crc32(Buffer.from('123456789')), 0xcbf43926);
  const { bytes, snapshot } = archive(), destination = path.join(temporary(t), 'assets');
  assert.equal(unpackSnapshot(bytes, snapshot, resources, destination), 1);
  assert.deepEqual(fs.readFileSync(path.join(destination, 'js/battle.js')), payload);
});

test('snapshot preflight rejects disguises, tampering, traversal, symlinks and expansion mismatches before writing', t => {
  const directory = temporary(t), good = archive();
  const cases = [archive('assets/../battle.js'), archive('assets/js/battle.js', { mode: 0o120777 }), archive('assets/js/battle.js', { claimedSize: 1 })];
  cases.push({ ...good, bytes: Buffer.from('<html>not a zip</html>') });
  const changed = Buffer.from(good.bytes); changed[changed.length - 1] ^= 1; cases.push({ ...good, bytes: changed });
  for (const [index, item] of cases.entries()) {
    const destination = path.join(directory, `rejected-${index}`);
    assert.throws(() => unpackSnapshot(item.bytes, item.snapshot, resources, destination));
    assert.equal(fs.existsSync(destination), false);
  }
});

test('snapshot members must match the reviewed resource lock', t => {
  const { bytes, snapshot } = archive(), destination = path.join(temporary(t), 'assets');
  assert.throws(() => unpackSnapshot(bytes, snapshot, [{ ...resources[0], sha256: '0'.repeat(64) }], destination));
  assert.equal(fs.existsSync(destination), false);
});

test('snapshot output cannot follow a substituted directory', t => {
  const base = temporary(t), outside = path.join(base, 'outside'), destination = path.join(base, 'assets'); fs.mkdirSync(outside);
  try { fs.symlinkSync(outside, destination, process.platform === 'win32' ? 'junction' : 'dir'); }
  catch (error) { if (process.platform === 'win32' && error.code === 'EPERM') { t.skip('This account cannot create links'); return; } throw error; }
  const { bytes, snapshot } = archive();
  assert.throws(() => unpackSnapshot(bytes, snapshot, resources, destination));
  assert.deepEqual(fs.readdirSync(outside), []);
});
