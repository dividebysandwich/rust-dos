import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';

import { archivePaths, archiveSettings, filesLeft, pathsFromTop } from '../www/zip.js';

const source = readFileSync(new URL('../www/main.js', import.meta.url), 'utf8');

// A top-level function of the page, async or not, run with `globals`. Its
// closing brace starts at column zero.
function load(name, globals) {
  let start = source.indexOf(`function ${name}(`);
  assert.notEqual(start, -1);
  if (source.slice(start - 6, start) === 'async ') {
    start -= 6;
  }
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
    { from: "PQ3.zip's rust-dos.conf", text: 'a', folder: 'C:\\PQ3', archive: true },
    { from: 'fast.conf', text: 'b', folder: 'C:\\' },
    { from: "DOOM.zip's rust-dos.conf", text: 'c', folder: 'C:\\DOOM', archive: true },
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

test('[drives] paths start at the top of the archive, inside the directory that holds it on C:', () => {
  assert.deepEqual(pathsFromTop([file('PQ3/CD/POOL.CUE'), file('PQ3/PQ3.EXE')]), ['CD/POOL.CUE', 'PQ3.EXE']);
  assert.deepEqual(filesLeft([file('PQ3/CD/POOL.CUE'), file('PQ3/PQ3.EXE')], ['CD/POOL.CUE']), [1]);
});

// A folder drive has the archive's empty folders too: a game that saves in
// one would get a path that isn't there.
test("an archive's folders come with its files, from the same top", async () => {
  const zipFiles = (paths, folders) =>
    load('zipFiles', {
      archiveFiles: async (name, bytes, listed) => {
        listed.push(...folders);
        return paths.map((path) => file(path));
      },
    })('PQ3.zip', new Uint8Array());
  const inOne = await zipFiles(['PQ3/PQ3.EXE'], ['PQ3/', 'PQ3/DATA/SAVES/', 'OTHER/']);
  assert.deepEqual([...inOne.folders], ['PQ3/', 'PQ3/DATA/SAVES/']);
  assert.deepEqual(archivePaths(inOne), ['PQ3.EXE', 'DATA/SAVES/']);
  const loose = await zipFiles(['PQ3.EXE'], ['DATA/', 'DATA/SAVES/']);
  assert.deepEqual([...loose.folders], ['PQ3/DATA/', 'PQ3/DATA/SAVES/']);
  assert.deepEqual(archivePaths(loose), ['PQ3.EXE', 'DATA/', 'DATA/SAVES/']);
});

test("the archive's [drives] get only the files they need, and say what they took", async () => {
  const files = [file('PQ3/PQ3.EXE'), file('PQ3/CD/POOL.CUE', 'sheet'), file('PQ3/CD/POOL.BIN', 'track')];
  const added = [];
  const machine = {
    plan_archive_drives(name, text, paths) {
      assert.equal(name, 'PQ3.zip');
      assert.equal(text, '[drives]\nD=CD/POOL.CUE\n');
      assert.deepEqual(paths, ['PQ3.EXE', 'CD/POOL.CUE', 'CD/POOL.BIN', 'SAVES/']);
      return [1];
    },
    // The sheet's track, asked for once the sheet is here.
    more: [[2], []],
    more_archive_files() {
      return this.more.shift();
    },
    archive_folders: () => [],
    add_archive_file: (path, data) => added.push([path, new TextDecoder().decode(data)]),
    mount_archive_drives: () =>
      JSON.stringify({ mounted: ['CD/POOL.CUE from PQ3.zip is in drive D:'], taken: ['CD/POOL.BIN', 'CD/POOL.CUE'], warnings: ['[drives] E: CD is a folder'] }),
  };
  const toasts = [];
  const mountArchiveDrives = load('mountArchiveDrives', {
    machine,
    archivePaths,
    pathsFromTop,
    toast: (text, kind) => toasts.push([text, kind]),
    JSON,
  });
  const taken = await mountArchiveDrives({ name: 'PQ3.zip', files, folders: ['PQ3/', 'PQ3/SAVES/'] }, '[drives]\nD=CD/POOL.CUE\n');
  assert.deepEqual(taken, ['CD/POOL.BIN', 'CD/POOL.CUE']);
  assert.deepEqual(added, [['CD/POOL.CUE', 'sheet'], ['CD/POOL.BIN', 'track']]);
  assert.deepEqual(toasts, [
    ["PQ3.zip's rust-dos.conf: [drives] E: CD is a folder", 'warn'],
    ['CD/POOL.CUE from PQ3.zip is in drive D:', undefined],
  ]);
});

// The machine's calls between plan_archive_drives and mount_archive_drives
// are about the last archive planned: another planned in between, such as
// one dropped while the page loads, would be mounted in its place.
test("an archive's drives are mounted once those of the archive before are, or failed", async () => {
  const steps = [];
  const mountArchiveInTurn = load('mountArchiveInTurn', {
    mountingArchives: Promise.resolve(),
    mountArchiveDrives: async (zip) => {
      steps.push(`plan ${zip}`);
      await new Promise((resolve) => setTimeout(resolve));
      steps.push(`mount ${zip}`);
      if (zip === 'a') {
        throw new Error('damaged');
      }
      return [zip];
    },
  });
  const first = mountArchiveInTurn('a', '');
  const second = mountArchiveInTurn('b', '');
  await assert.rejects(first, /damaged/);
  assert.deepEqual(await second, ['b']);
  assert.deepEqual(steps, ['plan a', 'mount a', 'plan b', 'mount b']);
});

test("the images the drives took stay off C:, and the other files keep their DOS names", async () => {
  // Long names are numbered in the order the archive has them, as
  // Machine.dos_paths numbers names that would be the same.
  const Machine = {
    dos_paths: (paths) => paths.map((path, i) => path.replace(/[^/]{9,}$/, (name) => `${name.slice(0, 6)}~${i}`)),
  };
  const copied = [];
  const copyZipToC = load('copyZipToC', {
    Machine,
    filesLeft,
    store: null,
    copyToC: (copies, paths) => copied.push(copies.map((copy) => copy.path), paths),
  });
  const files = [file('G/LONGNAME1.IMG'), file('G/LONGNAME2.DAT'), file('G/GAME.EXE')];
  await copyZipToC('http://x/g.zip', files, ['LONGNAME1.IMG']);
  assert.deepEqual(copied, [['G/LONGNAME2.DAT', 'G/GAME.EXE'], ['G/LONGNA~1', 'G/GAME.EXE']]);
});
