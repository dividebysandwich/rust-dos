import assert from 'node:assert/strict';
import test from 'node:test';
import { deflateRawSync } from 'node:zlib';

import { unzip } from '../www/zip.js';

/// A zip of the deflated `files` ([name, data, size]), `size` the length
/// its directory gives for the data.
function zipOf(files) {
  const parts = [];
  const directory = [];
  let at = 0;
  for (const [name, data, size = data.length] of files) {
    const raw = deflateRawSync(data);
    const head = Buffer.alloc(30);
    head.writeUInt32LE(0x04034b50, 0);
    head.writeUInt16LE(name.length, 26);
    const entry = Buffer.alloc(46);
    entry.writeUInt32LE(0x02014b50, 0);
    entry.writeUInt16LE(8, 10);
    entry.writeUInt32LE(raw.length, 20);
    entry.writeUInt32LE(size, 24);
    entry.writeUInt16LE(name.length, 28);
    entry.writeUInt32LE(at, 42);
    parts.push(head, Buffer.from(name), raw);
    directory.push(entry, Buffer.from(name));
    at += head.length + name.length + raw.length;
  }
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(files.length, 10);
  end.writeUInt32LE(at, 16);
  return new Uint8Array(Buffer.concat([...parts, ...directory, end]));
}

test('deflated files come out as they went in, an empty one too', async () => {
  const data = Buffer.from('KEEN'.repeat(100000));
  const files = await unzip(zipOf([['A.TXT', data], ['EMPTY', Buffer.alloc(0)]]));
  assert.deepEqual(files.map((file) => [file.path, file.data.length]), [['A.TXT', 400000], ['EMPTY', 0]]);
  assert.ok(Buffer.from(files[0].data).equals(data));
});

test('a file longer or shorter than its size is damaged', async () => {
  const data = Buffer.alloc(300000, 1);
  for (const size of [10, 299999, 300001, 0xfffffff0]) {
    await assert.rejects(unzip(zipOf([['A.BIN', data, size]]), [], 2 ** 40), /A\.BIN is damaged/, `${size}`);
  }
});

test('an archive whose files take too much together is refused before any is unpacked', async () => {
  const data = Buffer.alloc(1 << 20);
  const zip = zipOf([['A', data], ['B', data], ['C', data]]);
  assert.equal((await unzip(zip, [], 3 << 20)).length, 3);
  // The first file is damaged, which unpacking it would show.
  const damaged = zipOf([['A', data, 10], ['B', data], ['C', data], ['D', data]]);
  await assert.rejects(unzip(damaged, [], 3 << 20), /its files take more than 3 MB/);
  // The 4 GB that the emulator has.
  await assert.rejects(unzip(zipOf([['A', data, 0xc0000000], ['B', data, 0x40000001]])), /more than 4096 MB/);
});
