import assert from 'node:assert/strict';
import test from 'node:test';

import { archiveKind, kindNotice } from '../www/zip.js';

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
