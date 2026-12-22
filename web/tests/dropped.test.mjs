import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';

import { archivesFor, visitId } from '../www/dropped.js';
import { MANIFEST } from '../www/saves.js';
import { archiveSettings, pathsFromTop } from '../www/zip.js';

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

class Session {
  constructor() {
    this.items = new Map();
  }
  getItem(key) {
    return this.items.get(key) ?? null;
  }
  setItem(key, value) {
    this.items.set(key, String(value));
  }
}

test("a visit's id stays for the tab's session", () => {
  const session = new Session();
  const id = visitId(session);
  assert.ok(id);
  assert.equal(visitId(session), id);
  assert.notEqual(visitId(new Session()), id);
});

test('no session storage gives no visit', () => {
  const blocked = {
    getItem() {
      throw new Error('blocked');
    },
  };
  assert.equal(visitId(blocked), null);
});

test("the dropped archives are this visit's, at this address, only", () => {
  const archives = [{ name: 'GAME.ZIP', file: {} }];
  const images = [{ name: 'DISC2.ISO', file: {} }];
  const record = { visit: 'a', address: 'http://x/', archives, images };
  assert.deepEqual(archivesFor(record, 'a', 'http://x/'), { archives, images, stale: false });
  const none = { archives: [], images: [], stale: true };
  assert.deepEqual(archivesFor(record, 'b', 'http://x/'), none);
  assert.deepEqual(archivesFor(record, null, 'http://x/'), none);
  assert.deepEqual(archivesFor(record, 'a', 'http://x/?zip=OTHER.ZIP'), none);
  assert.deepEqual(archivesFor(undefined, 'a', 'http://x/'), { archives: [], images: [], stale: false });
});

const encode = (text) => new TextEncoder().encode(text);
const entry = (path, text = '') => ({ path, data: encode(text), time: 0, date: 0 });

// A dropped archive's File, with the files zipFiles would give.
const dropped = (name, files) => ({ name, files, arrayBuffer: async () => new ArrayBuffer(0) });

// addArchives with a page around it that records what it does. `store`
// false for C: in memory only, `restarts` false for a restart that fails,
// `session` null for a browser without session storage.
function page({ store = true, restarts = true, session = new Session() } = {}) {
  const did = [];
  const globals = {
    Uint8Array,
    archiveSettings,
    visitId,
    location: { href: 'http://x/' },
    zipFiles: async () => ({ files: did.files, folders: [] }),
    MANIFEST,
    // The names in the dropped archive's directory.
    zipNames: () => (did.files ?? []).map((file) => file.path),
    importFromPage: async (name) => did.push(['import', name]),
    store: store && {
      keepDropped: async (record) => did.push(['keep', record && [record.address, ...record.archives.map((a) => a.name), ...record.images.map((i) => i.name)]]),
    },
    mountArchiveInTurn: (zip, text) => {
      did.push(['mount', zip.name, text]);
      return [];
    },
    copyZipToC: async (url, files, taken, dropped) => did.push(['copy', url, dropped]),
    restart: async () => {
      did.push(['restart']);
      return restarts;
    },
    showDrives: () => {},
    toast: (message, kind) => did.push(['toast', kind ?? '', message]),
  };
  Object.defineProperty(globals, 'sessionStorage', {
    get() {
      if (!session) {
        throw new Error('SecurityError');
      }
      return session;
    },
  });
  globals.thisVisit = load('thisVisit', globals);
  const addArchives = load('addArchives', globals);
  return {
    did,
    async drop(file, images = []) {
      did.files = file.files;
      did.restarted = await addArchives([file], images);
      // Arrays made in the page's context, as plain ones.
      return JSON.parse(JSON.stringify(did.filter(([what]) => what !== 'toast')));
    },
    warned: (text) => did.some(([what, kind, message]) => what === 'toast' && kind === 'warn' && message.includes(text)),
  };
}

const GAME = () => dropped('GAME.ZIP', [entry('GAME/GAME.EXE'), entry('GAME/rust-dos.conf', '[autoexec]\ngame\n')]);

test('a dropped archive with a rust-dos.conf restarts the machine with it and the images dropped with it', async () => {
  const p = page();
  const steps = await p.drop(GAME(), [{ name: 'DISC2.ISO' }]);
  assert.deepEqual(steps, [['keep', ['http://x/', 'GAME.ZIP', 'DISC2.ISO']], ['restart']]);
  assert.equal(p.did.restarted, true);
});

test('a dropped archive without one has its images mounted and files copied now', async () => {
  const p = page();
  const steps = await p.drop(dropped('CD.ZIP', [entry('CD/GAME.CUE'), entry('CD/GAME.BIN')]));
  assert.deepEqual(steps, [['mount', 'CD.ZIP', ''], ['copy', 'CD.ZIP', true]]);
  assert.equal(p.did.restarted, false);
});

test('with C: in memory only, the images go in now and the settings are left out', async () => {
  const p = page({ store: false });
  const steps = await p.drop(dropped('GAME.ZIP', [entry('GAME/GAME.EXE'), entry('GAME/rust-dos.conf', '[sound]\n')]));
  assert.deepEqual(steps, [['mount', 'GAME.ZIP', '[sound]\n'], ['copy', 'GAME.ZIP', true]]);
  assert.ok(p.warned('in memory only'));
});

test('a browser that refuses session storage gets the files and images, not a restart', async () => {
  const p = page({ session: null });
  const steps = await p.drop(GAME());
  assert.deepEqual(steps, [['mount', 'GAME.ZIP', '[autoexec]\ngame\n'], ['copy', 'GAME.ZIP', true]]);
  assert.ok(p.warned('session storage'));
});

test("a restart that can't save C: forgets the archive and goes on without it", async () => {
  const p = page({ restarts: false });
  const steps = await p.drop(GAME());
  assert.deepEqual(steps, [
    ['keep', ['http://x/', 'GAME.ZIP']],
    ['restart'],
    ['keep', null],
    ['mount', 'GAME.ZIP', '[autoexec]\ngame\n'],
    ['copy', 'GAME.ZIP', true],
  ]);
  assert.ok(p.warned("couldn't be restarted"));
});

test('an archive dropped on its own goes to addArchives, files in a folder to C:', async () => {
  const did = [];
  const addItems = load('addItems', {
    Uint8Array,
    Date,
    DISK_IMAGE: /\.(img|iso)$/i,
    isArchive: async (file) => /\.zip$/i.test(file.name),
    addArchives: async (files, images) => {
      did.push(['archives', files.map((f) => f.name), images.map((f) => f.name)]);
      return did.restarts;
    },
    copyToC: (copies) => did.push(['copy', copies.map((c) => c.path)]),
    insertImage: async (file) => did.push(['insert', file.name]),
    dosTime: () => ({ time: 0, date: 0 }),
    toast: () => {},
  });
  const file = (name) => ({ name, lastModified: 0, arrayBuffer: async () => new ArrayBuffer(0) });
  const items = [
    { path: 'GAME.ZIP', file: file('GAME.ZIP') },
    { path: 'DIR/INNER.ZIP', file: file('INNER.ZIP') },
    { path: 'DISC2.ISO', file: file('DISC2.ISO') },
  ];
  await addItems(items);
  // The image waits for the archive, and goes in when it doesn't restart.
  assert.deepEqual(JSON.parse(JSON.stringify(did)), [
    ['copy', ['DIR/INNER.ZIP']],
    ['archives', ['GAME.ZIP'], ['DISC2.ISO']],
    ['insert', 'DISC2.ISO'],
  ]);
  did.length = 0;
  did.restarts = true;
  await addItems(items);
  assert.deepEqual(JSON.parse(JSON.stringify(did)), [
    ['copy', ['DIR/INNER.ZIP']],
    ['archives', ['GAME.ZIP'], ['DISC2.ISO']],
  ]);
});

test('a drop after the load copies every file only while the record is empty', async () => {
  const firsts = [];
  const globals = {
    Machine: { dos_paths: (paths) => paths.map((path) => path.replace(/\//g, '\\')) },
    filesLeft: (files) => files.map((_, i) => i),
    // The page loaded with C: that had no record, and a copy made one.
    firstZipCopy: true,
    unsavedZip: new Map(),
    store: { zipRecord: async () => ({ 'G\\A.TXT': [1, 0, 0, 0, 'G/A.TXT'] }) },
    machine: { file_stamp: () => null },
    stableDosPaths: (files) => files.map((f) => f.named),
    planZipCopy: (files, record, stampOf, first) => {
      firsts.push(first);
      return { copy: [], same: [], kept: [], entries: [] };
    },
    copyToC: () => [],
    whereOnC: () => 'C:\\G',
    toast: () => {},
    saveC: () => {},
    askToKeepC: () => {},
  };
  const copyZipToC = load('copyZipToC', globals);
  const files = [{ path: 'G/A.TXT', data: new Uint8Array(1), time: 0, date: 0 }];
  await copyZipToC('G.ZIP', files, [], true);
  await copyZipToC('G.ZIP', files, [], false);
  assert.deepEqual(firsts, [false, true]);
});

test('a dropped export of saves is imported, as Import saves does, and not copied as a game', async () => {
  const p = page();
  const saves = dropped('keen-saves.zip', [entry(MANIFEST, '{}'), entry('C/KEEN/SAVEGAM0.CK4', 'x')]);
  assert.deepEqual(await p.drop(saves), [['import', 'keen-saves.zip']]);
  assert.equal(p.did.restarted, false);
});
