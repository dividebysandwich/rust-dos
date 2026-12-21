import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';

import { archiveSettings } from '../www/zip.js';

const source = readFileSync(new URL('../www/main.js', import.meta.url), 'utf8');

// A top-level function of the page, run with `globals`. Its closing brace
// starts at column zero.
function load(name, globals) {
  const start = source.indexOf(`function ${name}(`);
  assert.notEqual(start, -1);
  const end = source.indexOf('\n}\n', start) + 3;
  return vm.runInNewContext(`${source.slice(start, end)}\n${name}`, globals);
}

const file = (path, text = '') => ({ path, data: new TextEncoder().encode(text), time: 0, date: 0 });

test("an archive's settings are the rust-dos.conf at its top, any case", () => {
  const conf = '[emulator]\ncycles=3000\n';
  assert.equal(archiveSettings([file('PQ3/PQ3.EXE'), file('PQ3/Rust-DOS.CONF', conf)]), conf);
});

test('a rust-dos.conf deeper in the archive is a file like any other', () => {
  assert.equal(archiveSettings([file('PQ3/PQ3.EXE'), file('PQ3/EXTRA/rust-dos.conf', '[emulator]')]), null);
  assert.equal(archiveSettings([file('PQ3/PQ3.EXE')]), null);
});

test('settings files keep the order of the page address, archives without one left out', () => {
  const settingsFiles = load('settingsFiles', { archiveSettings });
  const zip = (name, files) => ({ zip: { name, files } });
  const files = settingsFiles([
    zip('PQ3.zip', [file('PQ3/rust-dos.conf', 'a')]),
    { zip: null },
    zip('KEEN.zip', [file('KEEN/KEEN1.EXE')]),
    { conf: { from: 'fast.conf', text: 'b' } },
    { conf: null },
    zip('DOOM.zip', [file('DOOM/RUST-DOS.CONF', 'c')]),
  ]);
  assert.deepEqual(JSON.parse(JSON.stringify(files)), [
    { from: "PQ3.zip's rust-dos.conf", text: 'a' },
    { from: 'fast.conf', text: 'b' },
    { from: "DOOM.zip's rust-dos.conf", text: 'c' },
  ]);
});
