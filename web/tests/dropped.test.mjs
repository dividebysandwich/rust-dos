import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';

import { archivesFor, visitId } from '../www/dropped.js';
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

test("the dropped archives are this visit's only", () => {
  const archives = [{ name: 'GAME.ZIP', file: {} }];
  assert.deepEqual(archivesFor({ visit: 'a', archives }, 'a'), { archives, stale: false });
  assert.deepEqual(archivesFor({ visit: 'a', archives }, 'b'), { archives: [], stale: true });
  assert.deepEqual(archivesFor({ visit: 'a', archives }, null), { archives: [], stale: true });
  assert.deepEqual(archivesFor(undefined, 'a'), { archives: [], stale: false });
});

const encode = (text) => new TextEncoder().encode(text);
const entry = (path, text = '') => ({ path, data: encode(text), time: 0, date: 0 });

// A dropped archive's File, with the files zipFiles would give.
const dropped = (name, files) => ({ name, files, arrayBuffer: async () => new ArrayBuffer(0) });

// addArchives with a page around it that records what it does. `images`
// is how many images the automatic pick wants, `store` false for C: in
// memory only.
function page({ images = 0, store = true } = {}) {
  const did = [];
  const globals = {
    Uint8Array,
    archiveSettings,
    pathsFromTop,
    sessionStorage: new Session(),
    visitId,
    zipFiles: async () => did.files,
    machine: {
      plan_archive_drives: (name, text) => {
        did.push(['plan', name, text]);
        return Array.from({ length: images }, (_, i) => i);
      },
    },
    store: store && {
      keepDropped: async (record) => did.push(['keep', record.archives.map((a) => a.name)]),
    },
    finishArchiveDrives: (zip, wanted) => did.push(['finish', zip.name, wanted]),
    mountArchiveDrives: (zip, text) => {
      did.push(['mount', zip.name, text]);
      return [];
    },
    copyZipToC: async (url) => did.push(['copy', url]),
    restart: async () => did.push(['restart']),
    showDrives: () => {},
    toast: (message, kind) => did.push(['toast', kind ?? '', message]),
  };
  const addArchives = load('addArchives', globals);
  return {
    did,
    async drop(file) {
      did.files = file.files;
      await addArchives([file]);
      // Arrays made in the page's context, as plain ones.
      return JSON.parse(JSON.stringify(did.filter(([what]) => what !== 'toast')));
    },
  };
}

test('a dropped archive with a rust-dos.conf restarts the machine with it', async () => {
  const p = page();
  const steps = await p.drop(dropped('GAME.ZIP', [entry('GAME/GAME.EXE'), entry('GAME/rust-dos.conf', '[autoexec]\ngame\n')]));
  assert.deepEqual(steps, [['keep', ['GAME.ZIP']], ['restart']]);
});

test('a dropped archive with an image to mount restarts the machine with it', async () => {
  const p = page({ images: 2 });
  const steps = await p.drop(dropped('CD.ZIP', [entry('CD/GAME.CUE'), entry('CD/GAME.BIN')]));
  assert.deepEqual(steps, [['plan', 'CD.ZIP', ''], ['keep', ['CD.ZIP']], ['restart']]);
});

test('a dropped archive with neither is copied with the record, without a restart', async () => {
  const p = page();
  const steps = await p.drop(dropped('FILES.ZIP', [entry('FILES/A.TXT')]));
  assert.deepEqual(steps, [['plan', 'FILES.ZIP', ''], ['finish', 'FILES.ZIP', []], ['copy', 'FILES.ZIP']]);
});

test('with C: in memory only, the images go in now and the settings are left out', async () => {
  const p = page({ store: false });
  const steps = await p.drop(dropped('GAME.ZIP', [entry('GAME/GAME.EXE'), entry('GAME/rust-dos.conf', '[sound]\n')]));
  assert.deepEqual(steps, [['mount', 'GAME.ZIP', '[sound]\n'], ['copy', 'GAME.ZIP']]);
  assert.ok(p.did.some(([what, kind, message]) => what === 'toast' && kind === 'warn' && message.includes("isn't applied")));
});

test('an archive dropped on its own goes to addArchives, files in a folder to C:', async () => {
  const did = [];
  const addItems = load('addItems', {
    Uint8Array,
    Date,
    DISK_IMAGE: /\.(img|iso)$/i,
    isArchive: async (file) => /\.zip$/i.test(file.name),
    addArchives: async (files) => did.push(['archives', files.map((f) => f.name)]),
    copyToC: (copies) => did.push(['copy', copies.map((c) => c.path)]),
    insertImage: async () => {},
    dosTime: () => ({ time: 0, date: 0 }),
    toast: () => {},
  });
  const file = (name) => ({ name, lastModified: 0, arrayBuffer: async () => new ArrayBuffer(0) });
  await addItems([
    { path: 'GAME.ZIP', file: file('GAME.ZIP') },
    { path: 'DIR/INNER.ZIP', file: file('INNER.ZIP') },
  ]);
  assert.deepEqual(JSON.parse(JSON.stringify(did)), [
    ['copy', ['DIR/INNER.ZIP']],
    ['archives', ['GAME.ZIP']],
  ]);
});
