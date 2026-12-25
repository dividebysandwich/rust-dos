import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';

import { archiveKind, kindNotice, zipNames } from '../www/zip.js';

const bytes = (...values) => new Uint8Array(values);
const padded = (head, length) => {
  const out = new Uint8Array(length);
  out.set(head);
  return out;
};

test('an archive is told by its first bytes, not its name', () => {
  // A file's local header starts a zip.
  assert.equal(archiveKind(padded([0x50, 0x4b, 0x03, 0x04], 64)), 'zip');
  // An empty zip is its directory's end record alone, 22 bytes.
  assert.equal(archiveKind(padded([0x50, 0x4b, 0x05, 0x06], 22)), 'zip');
  assert.equal(archiveKind(padded([0x50, 0x4b, 0x05, 0x06], 21)), null);
  assert.equal(archiveKind(padded([0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c], 32)), '7z');
  // Neither: a cut 7z signature, a DOS program, an empty file.
  assert.equal(archiveKind(bytes(0x37, 0x7a, 0xbc, 0xaf, 0x27)), null);
  assert.equal(archiveKind(padded([0x4d, 0x5a], 64)), null);
  assert.equal(archiveKind(bytes()), null);
  // A view into a larger buffer is read from its own start.
  const shifted = padded([0, 0, 0x50, 0x4b, 0x03, 0x04], 64).subarray(2);
  assert.equal(archiveKind(shifted), 'zip');
});

test('a name that says another kind, or none, gets a notice', () => {
  assert.equal(kindNotice('PQ3.zip', 'zip'), null);
  assert.equal(kindNotice('PQ3.ZIP', 'zip'), null);
  assert.equal(kindNotice('game.dosz', 'zip'), null);
  assert.equal(kindNotice('CARMA2.7z', '7z'), null);
  assert.equal(kindNotice('game.zip', '7z'), 'game.zip is a 7z archive; read as 7z');
  assert.equal(kindNotice('game.7z', 'zip'), 'game.7z is a zip archive; read as zip');
  assert.equal(kindNotice('download', '7z'), 'download is a 7z archive; read as 7z');
  assert.equal(kindNotice('game.dosz', '7z'), 'game.dosz is a 7z archive; read as 7z');
});

// archiveFiles, the page's choice of reader, run with stand-ins for the
// readers and the notices.
const source = readFileSync(new URL('../www/main.js', import.meta.url), 'utf8');
function archiveFilesWith(globals) {
  const start = source.indexOf('async function archiveFiles(');
  const end = source.indexOf('\n}\n', start) + 3;
  return vm.runInNewContext(`${source.slice(start, end)}\narchiveFiles`, {
    archiveKind,
    kindNotice,
    zipNames,
    console: { info() {} },
    performance,
    setTimeout,
    requestAnimationFrame: () => {},
    WebAssembly,
    Error,
    Number,
    ...globals,
  });
}

test('a zip with other bytes in front is still read, as a zip', async () => {
  const read = [];
  const archiveFiles = archiveFilesWith({
    unzip: async (bytes) => (read.push(bytes), ['file']),
    toast: (text) => assert.fail(text),
  });
  const sfx = padded([0x4d, 0x5a], 64);
  assert.deepEqual(await archiveFiles('game.exe', sfx), ['file']);
  assert.equal(read.length, 1);
});

test('what neither reader takes is not a zip or 7z archive', async () => {
  const archiveFiles = archiveFilesWith({
    unzip: async () => {
      throw new Error('not a zip archive');
    },
    toast: () => {},
  });
  await assert.rejects(archiveFiles('game.zip', padded([0x4d, 0x5a], 64)), /not a zip or 7z archive/);
});

test('why a zip with other bytes in front is refused is told', async () => {
  const archiveFiles = archiveFilesWith({
    zipNames: () => ['BIG.DAT'],
    unzip: async () => {
      throw new Error('its files take too much');
    },
    toast: () => {},
  });
  await assert.rejects(archiveFiles('game.exe', padded([0x4d, 0x5a], 64)), /its files take too much/);
});

test('a 7z is unpacked even in a tab that draws no frames', { timeout: 2000 }, async () => {
  const notices = [];
  const archiveFiles = archiveFilesWith({
    emulatorLoading: Promise.resolve(),
    toast: (text, kind) => notices.push([text, kind]),
    dosTime: () => ({ time: 1, date: 2 }),
    NO_TIME: { time: 0, date: 33 },
    un7z: () => ({
      count: () => 1,
      path: () => 'GAME/A.TXT',
      modified: () => NaN,
      take: () => new Uint8Array([7]),
      crc: () => -1,
      folders: () => ['GAME/', 'GAME/SAVES/'],
      free() {},
    }),
  });
  const folders = [];
  const files = await archiveFiles('game.zip', padded([0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c], 32), folders);
  assert.deepEqual(folders, ['GAME/', 'GAME/SAVES/']);
  // The page's objects come from another realm: compare their fields.
  assert.equal(files.length, 1);
  const [{ path, data, time, date, crc }] = files;
  assert.deepEqual({ path, data: [...data], time, date, crc }, { path: 'GAME/A.TXT', data: [7], time: 0, date: 33, crc: 0xffffffff });
  assert.deepEqual(notices, [
    ['game.zip is a 7z archive; read as 7z', 'warn'],
    ['Unpacking game.zip', undefined],
  ]);
});

test('running out of memory in the 7z reader says so', async () => {
  const archiveFiles = archiveFilesWith({
    emulatorLoading: Promise.resolve(),
    toast: () => {},
    un7z: () => {
      throw new WebAssembly.RuntimeError('unreachable');
    },
  });
  const sevenZ = padded([0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c], 32);
  await assert.rejects(archiveFiles('game.7z', sevenZ), /no memory left to unpack it/);
});
