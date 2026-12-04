import { test } from 'node:test';
import assert from 'node:assert/strict';
import { deflateSync } from 'node:zlib';
import { validatePng } from './prepare-player.mjs';

// Real, deterministic RGBA PNGs; tests must also work before player preparation.
function png(width, height) {
  const chunk = (type, data) => {
    const result = Buffer.alloc(data.length + 12);
    result.writeUInt32BE(data.length); result.write(type, 4); data.copy(result, 8);
    let crc = 0xffffffff;
    for (const byte of result.subarray(4, -4)) {
      crc ^= byte;
      for (let bit = 0; bit < 8; bit++) crc = (crc >>> 1) ^ ((crc & 1) ? 0xedb88320 : 0);
    }
    result.writeUInt32BE((crc ^ 0xffffffff) >>> 0, result.length - 4);
    return result;
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width); header.writeUInt32BE(height, 4); header[8] = 8; header[9] = 6;
  return Buffer.concat([
    Buffer.from('89504e470d0a1a0a', 'hex'), chunk('IHDR', header),
    chunk('IDAT', deflateSync(Buffer.alloc((width * 4 + 1) * height))),
    // Fixed standard IEND CRC provides an independent checksum anchor.
    Buffer.from('0000000049454e44ae426082', 'hex'),
  ]);
}

test('raster preflight accepts real PNG and rejects disguised, truncated, oversized and corrupted inputs', () => {
  const sprite = png(2, 2);
  const dimensions = validatePng(sprite);
  assert.ok(dimensions.width > 0 && dimensions.height > 0);
  for (const bytes of [Buffer.from('<svg onload="x"/>'), Buffer.from('GIF89a'), sprite.subarray(0, -1), Buffer.alloc(5 * 1024 * 1024 + 1)]) assert.throws(() => validatePng(bytes));
  const corrupt = Buffer.from(sprite); corrupt[corrupt.length - 1] ^= 1;
  assert.throws(() => validatePng(corrupt));
  const giant = Buffer.from(sprite); giant.writeUInt32BE(4096, 16);
  assert.throws(() => validatePng(giant));
});

test('only the fixed icon atlas profile permits its tall dimensions and still validates every PNG chunk', () => {
  const atlas = png(480, 4110);
  assert.throws(() => validatePng(atlas));
  assert.deepEqual(validatePng(atlas, 'pokemon-icons'), { width: 480, height: 4110 });
  const corrupt = Buffer.from(atlas); corrupt[corrupt.length - 1] ^= 1;
  assert.throws(() => validatePng(corrupt, 'pokemon-icons'));
  const wrongSize = Buffer.from(atlas); wrongSize.writeUInt32BE(4111, 20);
  assert.throws(() => validatePng(wrongSize, 'pokemon-icons'));
});
