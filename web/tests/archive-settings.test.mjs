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

test('settings files keep the address order, start in the archive directory, skip archives without one', () => {
  // The DOS names of paths, as far as these tests need them.
  const Machine = { dos_paths: (paths) => paths.map((path) => path.toUpperCase().replaceAll('/', '\\')) };
  const settingsFiles = load('settingsFiles', { archiveSettings, Machine });
  const zip = (name, files) => ({ zip: { name, files } });
  const files = settingsFiles([
    zip('PQ3.zip', [file('Pq3/rust-dos.conf', 'a')]),
    { zip: null },
    zip('KEEN.zip', [file('KEEN/KEEN1.EXE')]),
    { conf: { from: 'fast.conf', text: 'b', folder: 'C:\\' } },
    { conf: null },
    zip('DOOM.zip', [file('DOOM/RUST-DOS.CONF', 'c')]),
  ]);
  assert.deepEqual(JSON.parse(JSON.stringify(files)), [
    { from: "PQ3.zip's rust-dos.conf", text: 'a', folder: 'C:\\PQ3' },
    { from: 'fast.conf', text: 'b', folder: 'C:\\' },
    { from: "DOOM.zip's rust-dos.conf", text: 'c', folder: 'C:\\DOOM' },
  ]);
});

test("a server directory's settings start at the top of its drive, and need a drive", () => {
  const letter = (drive) => `${String.fromCharCode(65 + drive)}:`;
  const settingsFiles = load('settingsFiles', { archiveSettings, Machine: {}, letter });
  const dir = (drive, conf) => ({ dir: { url: 'https://example.com/g/PQ3/', drive, conf } });
  const files = settingsFiles([dir(4, 'a'), dir(3, null), dir(undefined, 'b'), { dir: null }]);
  assert.deepEqual(JSON.parse(JSON.stringify(files)), [
    { from: 'https://example.com/g/PQ3/rust-dos.conf', text: 'a', folder: 'E:\\' },
  ]);
});
