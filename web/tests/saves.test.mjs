import assert from 'node:assert/strict';
import test from 'node:test';

import {
  FORMAT,
  MANIFEST,
  addedPrograms,
  crc32,
  dirKey,
  dirPrograms,
  dirTargets,
  dosUpper,
  exportEntries,
  fromDosStamp,
  mergeDirEntries,
  planDirRestore,
  gamesMismatch,
  gamesOf,
  planExport,
  planRestore,
  readExport,
  replacedBy,
  runsInDos,
  stateNames,
  writeZip,
} from '../www/saves.js';
import { unzip } from '../www/zip.js';

const bytes = (text) => new TextEncoder().encode(text);
const textOf = (data) => new TextDecoder().decode(data);

/// C: as Machine.c_files gives it.
const cFiles = [
  { path: 'KEEN', dir: true, size: 0, time: 0, date: 0 },
  { path: 'KEEN\\KEEN4E.EXE', dir: false, size: 100, time: 1, date: 2 },
  { path: 'KEEN\\CONFIG.CK4', dir: false, size: 9, time: 50, date: 60 },
  { path: 'KEEN\\SAVEGAM0.CK4', long: 'Keen/Saved game 0.ck4', dir: false, size: 7, time: 70, date: 80 },
  { path: 'KEEN\\SAVES', dir: true, size: 0, time: 0, date: 0 },
  { path: 'KEEN\\SAVES\\SLOT1.SAV', dir: false, size: 3, time: 90, date: 91 },
  { path: 'NOTES.TXT', dir: false, size: 4, time: 5, date: 6 },
];

/// The copy record of keen.zip, whose CONFIG.CK4 the game changed since.
const record = {
  'KEEN\\KEEN4E.EXE': [100, 1, 2, 0xaaaa, 'KEEN/KEEN4E.EXE'],
  'KEEN\\CONFIG.CK4': [8, 3, 4, 0xbbbb, 'KEEN/CONFIG.CK4'],
};

test("an export holds every file but those as a ?zip= copy left them", () => {
  assert.deepEqual(planExport(cFiles, record), [
    { path: 'KEEN\\CONFIG.CK4', long: 'KEEN/CONFIG.CK4', size: 9, time: 50, date: 60, entry: record['KEEN\\CONFIG.CK4'] },
    { path: 'KEEN\\SAVEGAM0.CK4', long: 'Keen/Saved game 0.ck4', size: 7, time: 70, date: 80 },
    { path: 'KEEN\\SAVES\\SLOT1.SAV', long: 'KEEN/SAVES/SLOT1.SAV', size: 3, time: 90, date: 91 },
    { path: 'NOTES.TXT', long: 'NOTES.TXT', size: 4, time: 5, date: 6 },
  ]);
  assert.equal(planExport(cFiles, {}).length, 5, 'with no record, every file');
});

test('names that DOS runs, as DOS cuts them', () => {
  for (const name of ['PLAY.EXE', 'a/b.com', 'A.COMPLETE', 'B.BAT. ', 'play.e xe', 'config.system', 'X\\S.SCR', 'S.PIF', 'a.b.exe']) {
    assert.ok(runsInDos(name), name);
  }
  for (const name of ['SAVE.DAT', 'CONFIG.CK4', 'NOTES.BATS/X.TXT', 'EXE', 'SETUP.INI', 'CONFIGS.SYS']) {
    assert.ok(!runsInDos(name), name);
  }
});

test('an import names the programs that C: does not have as they are', () => {
  const file = (path, text = 'new', long = path.replaceAll('\\', '/')) => ({ path, long, data: bytes(text), time: 1, date: 2 });
  const files = [
    file('KEEN\\SAVEGAM0.CK4'),
    file('KEEN\\PLAY.EXE'),
    file('KEEN\\SAME.EXE', 'old'),
    file('KEEN\\PADDED.EXE'),
    file('KEEN\\SAVE.DAT', 'new', 'KEEN/Setup.exe'),
    file('AUTOEXECUTE.BAT'),
  ];
  const onC = (path) => ['KEEN\\SAME.EXE', 'KEEN\\PADDED.EXE'].includes(path);
  const stampOf = (path) => (onC(path) ? [3, 1, 2] : undefined);
  const dataOf = () => bytes('old');
  assert.deepEqual(addedPrograms(files, stampOf, dataOf), ['AUTOEXEC.BAT', 'KEEN\\PLAY.EXE', 'KEEN\\PADDED.EXE', 'KEEN\\SAVE.DAT (KEEN/Setup.exe)']);
  assert.deepEqual(replacedBy(files, stampOf, dataOf), ['KEEN\\PADDED.EXE'], 'the same size and date, other contents');
});

test("an import names the programs it adds to a directory's changes or changes there", () => {
  const entry = (name, data = bytes('x')) => ({ name, data });
  const imported = [entry('KEEN.EXE'), entry('sub/Setup.exe'), entry('SAVE.DAT'), entry('TOOLS.COM', null)];
  assert.deepEqual(dirPrograms([entry('SUB/SETUP.EXE')], imported), ['KEEN.EXE']);
  assert.deepEqual(dirPrograms([entry('SUB/SETUP.EXE', bytes('y'))], imported), ['KEEN.EXE', 'sub/Setup.exe']);
});

test('CRC-32 is the one zip archives use', () => {
  assert.equal(crc32(bytes('123456789')), 0xcbf43926);
  assert.equal(crc32(new Uint8Array()), 0);
});

test('a written zip reads back, stored and deflated, with its dates', async () => {
  const long = bytes('saved game '.repeat(200));
  const zip = await writeZip([
    { name: 'C/KEEN/SAVEGAM0.CK4', data: long, time: 0x5a21, date: 0x5b34 },
    { name: 'C/A.TXT', data: bytes('ab'), time: 1, date: 0x21 },
    { name: 'C/EMPTY', data: new Uint8Array(), time: 2, date: 0x21 },
  ]);
  assert.ok(zip.length < long.length, 'the long file is deflated');
  const files = await unzip(zip);
  assert.deepEqual(
    files.map(({ path, time, date, crc }) => [path, time, date, crc]),
    [
      ['C/KEEN/SAVEGAM0.CK4', 0x5a21, 0x5b34, crc32(long)],
      ['C/A.TXT', 1, 0x21, crc32(bytes('ab'))],
      ['C/EMPTY', 2, 0x21, 0],
    ],
  );
  assert.deepEqual(files[0].data, long);
  assert.equal(textOf(files[1].data), 'ab');
  assert.equal(files[2].data.length, 0);
});

test("a zip's folders come apart from its files", async () => {
  const zip = await writeZip([
    { name: 'KEEN/SAVES/', data: new Uint8Array(), time: 1, date: 0x21 },
    { name: 'KEEN/KEEN4E.EXE', data: bytes('x'), time: 1, date: 0x21 },
  ]);
  const folders = [];
  const files = await unzip(zip, folders);
  assert.deepEqual(files.map((file) => file.path), ['KEEN/KEEN4E.EXE']);
  assert.deepEqual(folders, ['KEEN/SAVES/']);
});

/// An export of `files` and `states` made as the page makes one, read
/// back as an import reads it.
async function roundTrip(files, states, games = [], dirs = []) {
  const entries = exportEntries({ files, states, games, dirs, disk: 'keen', now: new Date(2026, 11, 22, 14, 3, 8) });
  return { zip: await unzip(await writeZip(entries)), entries };
}

test('an export reads back as the files, their record entries and the save states', async () => {
  const files = [
    { path: 'KEEN\\CONFIG.CK4', long: 'KEEN/CONFIG.CK4', size: 9, time: 50, date: 60, entry: record['KEEN\\CONFIG.CK4'], data: bytes('changed!!') },
    { path: 'KEEN\\SAVEGAM0.CK4', long: 'Keen/Saved game 0.ck4', size: 7, time: 70, date: 80, data: bytes('level 3') },
  ];
  const states = [
    ['keen4/1', bytes('state one')],
    ['dos/2', bytes('state two')],
  ];
  const { zip } = await roundTrip(files, states, [{ name: 'keen.zip', dir: 'KEEN' }]);
  // People can read it: the manifest first, then C:'s files by path.
  assert.deepEqual(
    zip.map((file) => file.path),
    [MANIFEST, 'C/KEEN/CONFIG.CK4', 'C/KEEN/SAVEGAM0.CK4', 'states/keen4_1.state', 'states/dos_2.state'],
  );
  const manifest = JSON.parse(textOf(zip[0].data));
  assert.equal(manifest.format, FORMAT);
  assert.equal(manifest.version, 1);
  assert.equal(manifest.disk, 'keen');
  const read = readExport(zip);
  assert.deepEqual(
    read.files.map(({ path, long, time, date, entry, data }) => [path, long, time, date, entry, textOf(data)]),
    [
      ['KEEN\\CONFIG.CK4', 'KEEN/CONFIG.CK4', 50, 60, record['KEEN\\CONFIG.CK4'], 'changed!!'],
      ['KEEN\\SAVEGAM0.CK4', 'Keen/Saved game 0.ck4', 70, 80, null, 'level 3'],
    ],
  );
  assert.deepEqual(
    read.states.map(({ key, data }) => [key, textOf(data)]),
    [
      ['keen4/1', 'state one'],
      ['dos/2', 'state two'],
    ],
  );
  assert.deepEqual(read.manifest.games, [{ name: 'keen.zip', dir: 'KEEN' }]);
});

test('a file a person added to an export is imported with its archive date', async () => {
  const { entries } = await roundTrip([], []);
  entries.push({ name: 'C/KEEN/EXTRA.TXT', data: bytes('mine'), time: 7, date: 0x21 });
  const read = readExport(await unzip(await writeZip(entries)));
  assert.deepEqual(
    read.files.map(({ path, long, time, date, entry }) => [path, long, time, date, entry]),
    [['KEEN\\EXTRA.TXT', 'KEEN/EXTRA.TXT', 7, 0x21, null]],
  );
});

test("an archive that isn't an export, or is a newer one, is refused with why", async () => {
  const plain = await unzip(await writeZip([{ name: 'KEEN/KEEN4E.EXE', data: bytes('x'), time: 0, date: 0x21 }]));
  assert.throws(() => readExport(plain), /isn't an export of saves.*drop it on the page/);
  const manifest = (value) => ({ path: MANIFEST, data: bytes(JSON.stringify(value)), time: 0, date: 0 });
  assert.throws(() => readExport([manifest({ format: FORMAT, version: 3 })]), /newer version of the page \(format 3; this page reads 2\)/);
  assert.throws(() => readExport([manifest({ format: 'other', version: 1 })]), /isn't the manifest/);
  assert.throws(() => readExport([{ path: MANIFEST, data: bytes('{'), time: 0, date: 0 }]), /damaged/);
  const ok = { format: FORMAT, version: 1 };
  assert.throws(
    () => readExport([manifest(ok), { path: 'C/../AUTOEXEC.BAT', data: bytes('x'), time: 0, date: 0 }]),
    /isn't a path on C:/,
  );
  assert.throws(
    () =>
      readExport([
        manifest({ ...ok, files: [{ path: 'A.TXT', size: 5, time: 0, date: 0 }] }),
        { path: 'C/A.TXT', data: bytes('ab'), time: 0, date: 0 },
      ]),
    /C\/A.TXT is damaged: it has 2 bytes, and the manifest says 5/,
  );
  assert.throws(() => readExport([manifest({ ...ok, states: [{ key: 'dos/1', file: 'states/dos_1.state' }] })]), /save state dos\/1 is missing/);
  // A record entry that isn't one is left out, so the file is imported
  // as one no archive put there.
  const read = readExport([
    manifest({ ...ok, files: [{ path: 'A.TXT', size: 2, time: 0, date: 0, entry: ['x'] }] }),
    { path: 'C/A.TXT', data: bytes('ab'), time: 0, date: 0 },
  ]);
  assert.equal(read.files[0].entry, null);
});

test("save states' names in an export are file names, and two never share one", () => {
  assert.deepEqual(stateNames(['dos/1', 'my game: part 2/3', 'a/b', 'a_b', '../x']), [
    'states/dos_1.state',
    'states/my_game_part_2_3.state',
    'states/a_b.state',
    'states/a_b-2.state',
    'states/__x.state',
  ]);
});

test("another game's saves are told apart by the directory on C:", () => {
  const keen = [{ name: 'keen.zip', dir: 'KEEN' }];
  assert.equal(gamesMismatch(keen, [{ name: 'keen-1.5.zip', dir: 'keen' }]), null, 'a newer archive of the same game');
  assert.equal(gamesMismatch(keen, []), null, 'a page with no ?zip= takes any');
  assert.equal(gamesMismatch([], keen), null, 'an export of a C: with no ?zip=');
  assert.equal(gamesMismatch(undefined, keen), null);
  assert.equal(
    gamesMismatch(keen, [{ name: 'doom.zip', dir: 'DOOM' }]),
    'these saves are for C:\\KEEN (keen.zip), and this page has C:\\DOOM (doom.zip)',
  );
});

test("the games of a visit are the deepest directories that hold each archive's files", () => {
  assert.deepEqual(
    gamesOf([
      { name: 'keen.zip', files: [{ path: 'KEEN\\A' }, { path: 'KEEN\\B\\C' }] },
      { name: 'patch.zip', files: [{ path: 'KEEN\\B\\C' }] },
      { name: 'loose.zip', files: [{ path: 'KEEN\\A' }, { path: 'TOP.TXT' }] },
      { name: 'nested.zip', files: [{ path: 'GAMES\\DOOM\\DOOM.EXE' }, { path: 'GAMES\\DOOM\\WADS\\E1.WAD' }] },
    ]),
    [
      { name: 'keen.zip', dir: 'KEEN' },
      { name: 'patch.zip', dir: 'KEEN\\B' },
      { name: 'nested.zip', dir: 'GAMES\\DOOM' },
    ],
  );
});

test("restore deletes only in the archive's own directory, not its parent's other games", () => {
  const archives = [{ files: [{ path: 'GAMES\\KEEN\\KEEN.EXE', size: 1, time: 1, date: 1 }] }];
  const onC = [
    { path: 'GAMES', dir: true },
    { path: 'GAMES\\KEEN', dir: true },
    { path: 'GAMES\\KEEN\\KEEN.EXE', dir: false, size: 1, time: 1, date: 1 },
    { path: 'GAMES\\KEEN\\SAVE.SAV', dir: false, size: 1, time: 2, date: 2 },
    { path: 'GAMES\\DOOM', dir: true },
    { path: 'GAMES\\DOOM\\DOOM.EXE', dir: false, size: 9, time: 9, date: 9 },
  ];
  assert.deepEqual(planRestore(archives, onC, true), { changed: [], made: ['GAMES\\KEEN\\SAVE.SAV'], dirs: [] });
});

test("DOS names keep their characters from 80h up: only ASCII letters are made upper case", () => {
  assert.equal(dosUpper('caf\u00e9\\\u00ff\u00b5.txt'), 'CAF\u00e9\\\u00ff\u00b5.TXT');
});

test('a stored entry read from an export is a copy, not a view of the whole archive', async () => {
  const entries = exportEntries({ files: [], states: [['dos/1', new Uint8Array([1, 2, 3])]], games: [], disk: null, now: new Date() });
  const read = readExport(await unzip(await writeZip(entries)));
  assert.equal(read.states[0].data.buffer.byteLength, 3);
});

test('writeZip refuses as many entries as zip.js takes for ZIP64', async () => {
  const entries = Array.from({ length: 0xffff }, (_, i) => ({ name: `f${i}`, data: new Uint8Array(), time: 0, date: 0x21 }));
  await assert.rejects(writeZip(entries), /65,534 files and save states at most/);
});

test('an import names the files on C: it replaces with other contents', () => {
  const onC = { 'KEEN\\SAVEGAM0.CK4': [7, 70, 80], 'KEEN\\CONFIG.CK4': [9, 1, 1] };
  const files = [
    { path: 'KEEN\\SAVEGAM0.CK4', data: bytes('level 3'), time: 70, date: 80 },
    { path: 'KEEN\\CONFIG.CK4', data: bytes('changed!!'), time: 50, date: 60 },
    { path: 'KEEN\\NEW.SAV', data: bytes('x'), time: 0, date: 0 },
  ];
  assert.deepEqual(
    replacedBy(files, (path) => onC[path], () => bytes('level 3')),
    ['KEEN\\CONFIG.CK4'],
  );
});

test("restoring puts back the archive's changed files, and with made deletes what the game made", () => {
  const archives = [
    {
      dir: 'KEEN',
      files: [
        { path: 'KEEN\\KEEN4E.EXE', size: 100, time: 1, date: 2 },
        { path: 'KEEN\\CONFIG.CK4', size: 8, time: 3, date: 4 },
        { path: 'KEEN\\DATA\\LEVEL.DAT', size: 5, time: 5, date: 5 },
      ],
    },
  ];
  const onC = [
    ...cFiles,
    { path: 'KEEN\\DATA', dir: true, size: 0, time: 0, date: 0 },
    { path: 'KEEN\\SAVES\\DEEP', dir: true, size: 0, time: 0, date: 0 },
  ];
  assert.deepEqual(planRestore(archives, onC, false), { changed: ['KEEN\\CONFIG.CK4'], made: [], dirs: [] });
  assert.deepEqual(planRestore(archives, onC, true), {
    changed: ['KEEN\\CONFIG.CK4'],
    made: ['KEEN\\SAVEGAM0.CK4', 'KEEN\\SAVES\\SLOT1.SAV'],
    // Deepest first; KEEN\DATA holds an archive file, and NOTES.TXT and
    // the root are no game's.
    dirs: ['KEEN\\SAVES\\DEEP', 'KEEN\\SAVES'],
  });
});

/// A ?dir= drive's changes as Machine.dir_entries gives them: a saved
/// game made, a server file changed, a folder made, and the list of the
/// server's files deleted or renamed.
const dirChanges = () => [
  { name: '.rust-dos-deleted', data: bytes('PQ3/Read me first.txt\n'), time: Date.UTC(2026, 11, 1, 10, 0, 0) },
  { name: 'PQ3/Saved Games/SAVE1.SAV', data: bytes('level 3'), time: Date.UTC(2026, 11, 2, 11, 30, 4) },
  { name: 'PQ3/RESOURCE.CFG', data: bytes('sound=sb'), time: Date.UTC(2026, 11, 3, 9, 0, 0) },
  { name: 'NEW', data: null, time: null },
];

test("a ?dir= drive's changes go in an export by the directory's address, and read back", async () => {
  const { zip } = await roundTrip([], [], [], [{ url: 'http://x/games/pq3/', entries: dirChanges() }, { url: 'http://x/empty/', entries: [] }]);
  assert.deepEqual(
    zip.map((file) => file.path),
    [MANIFEST, 'dirs/0/.rust-dos-deleted', 'dirs/0/PQ3/Saved Games/SAVE1.SAV', 'dirs/0/PQ3/RESOURCE.CFG'],
  );
  const manifest = JSON.parse(textOf(zip[0].data));
  // Pages before version 2 can't read the directories' changes, so they
  // refuse such an export.
  assert.equal(manifest.version, 2);
  assert.deepEqual(manifest.dirs.map(({ url, folder, folders }) => [url, folder, folders]), [['http://x/games/pq3/', 'dirs/0/', ['NEW']]]);
  const read = readExport(zip);
  assert.deepEqual(read.dirs.length, 1);
  assert.equal(read.dirs[0].url, 'http://x/games/pq3/');
  assert.deepEqual(
    read.dirs[0].entries.map(({ name, data, time }) => [name, data && textOf(data), time]),
    dirChanges().map(({ name, data, time }) => [name, data && textOf(data), time]),
  );
});

test("an export without a directory's changes is version 1, which #4925's pages read", async () => {
  const { zip } = await roundTrip([], [['dos/1', bytes('s')]]);
  const manifest = JSON.parse(textOf(zip[0].data));
  assert.equal(manifest.version, 1);
  assert.equal(manifest.dirs, undefined);
  assert.deepEqual(readExport(zip).dirs, []);
});

test("a file a person added to a directory's folder is imported with its archive date, and a path out of it is refused", async () => {
  const manifest = { format: FORMAT, version: 2, dirs: [{ url: 'http://x/a/', folder: 'dirs/0/', files: [], folders: [] }] };
  const entry = (path, data) => ({ path, data: bytes(data), time: (12 << 11) | (34 << 5) | 3, date: (46 << 9) | (12 << 5) | 22 });
  const read = readExport([{ path: MANIFEST, data: bytes(JSON.stringify(manifest)), time: 0, date: 0 }, entry('dirs/0/SAVES/MINE.SAV', 'x')]);
  assert.deepEqual(
    read.dirs[0].entries.map(({ name, time }) => [name, time]),
    [['SAVES/MINE.SAV', new Date(2026, 11, 22, 12, 34, 6).getTime()]],
  );
  assert.throws(
    () => readExport([{ path: MANIFEST, data: bytes(JSON.stringify(manifest)), time: 0, date: 0 }, entry('dirs/0/../C/AUTOEXEC.BAT', 'x')]),
    /isn't a path in http:\/\/x\/a\//,
  );
  assert.equal(fromDosStamp((12 << 11) | (34 << 5) | 3, (46 << 9) | (12 << 5) | 22), new Date(2026, 11, 22, 12, 34, 6).getTime());
});

test("an import's changes go over the drive's: same paths replaced, others kept, deleted lists joined", () => {
  const current = [
    { name: '.rust-dos-deleted', data: bytes('GO.BAT\n'), time: 5 },
    { name: 'pq3/saved games/save1.sav', data: bytes('level 1'), time: 1 },
    { name: 'PQ3/SAVED GAMES/SAVE2.SAV', data: bytes('level 2'), time: 2 },
    { name: 'PQ3/RESOURCE.CFG', data: bytes('sound=sb'), time: 3 },
  ];
  const { entries, replaced } = mergeDirEntries(current, dirChanges());
  const byKey = new Map(entries.map((entry) => [dirKey(entry.name), entry]));
  assert.deepEqual([...byKey.keys()].sort(), ['.rust-dos-deleted', 'new', 'pq3/resource.cfg', 'pq3/saved games/save1.sav', 'pq3/saved games/save2.sav']);
  assert.equal(textOf(byKey.get('pq3/saved games/save1.sav').data), 'level 3');
  assert.equal(byKey.get('pq3/saved games/save1.sav').name, 'PQ3/Saved Games/SAVE1.SAV');
  assert.equal(textOf(byKey.get('pq3/saved games/save2.sav').data), 'level 2');
  assert.equal(textOf(byKey.get('.rust-dos-deleted').data), 'GO.BAT\nPQ3/Read me first.txt\n');
  // RESOURCE.CFG has the same contents, so nothing of it is lost.
  assert.deepEqual(replaced, ['pq3/saved games/save1.sav']);
  // A file over a folder replaces what is in it.
  const folder = mergeDirEntries([{ name: 'SAVES/A.SAV', data: bytes('a'), time: 1 }], [{ name: 'saves', data: bytes('f'), time: 2 }]);
  assert.deepEqual(folder.entries.map((entry) => entry.name), ['saves']);
  assert.deepEqual(folder.replaced, ['SAVES/A.SAV']);
});

test("an import's directories go to the drive of the same address, else to another one after a question", () => {
  const dirs = [{ url: 'http://x/pq3/' }, { url: 'http://old/kq5/' }, { url: 'http://old/sq4/' }];
  const same = dirTargets(dirs, [{ drive: 3, url: 'http://x/pq3/' }]);
  assert.deepEqual(same.targets.map(({ drive, to }) => [drive, to]), [[3, 'http://x/pq3/'], [undefined, undefined], [undefined, undefined]]);
  assert.equal(same.mismatch, null);
  const moved = dirTargets(dirs, [{ drive: 3, url: 'http://x/pq3/' }, { drive: 4, url: 'http://new/kq5/' }]);
  assert.deepEqual(moved.targets.map(({ drive }) => drive), [3, 4, undefined]);
  assert.equal(moved.mismatch, 'the changes to http://old/kq5/ would go to http://new/kq5/');
});

test("restoring a directory's drive drops the server's changed files and the deleted list, and with made the rest", () => {
  const server = new Set(['pq3/resource.cfg', 'pq3/read me first.txt']);
  const keep = planDirRestore(dirChanges(), server, false);
  assert.deepEqual(keep.back, ['.rust-dos-deleted', 'PQ3/RESOURCE.CFG']);
  assert.deepEqual(keep.made, []);
  assert.deepEqual(keep.keep.map((entry) => entry.name), ['PQ3/Saved Games/SAVE1.SAV', 'NEW']);
  const all = planDirRestore(dirChanges(), server, true);
  assert.deepEqual(all.keep, []);
  assert.deepEqual(all.made, ['PQ3/Saved Games/SAVE1.SAV', 'NEW']);
});

test("an import needing a folder where the drive has a file replaces the file, which would hide it", () => {
  const { entries, replaced } = mergeDirEntries([{ name: 'SAVES', data: bytes('f'), time: 1 }], [{ name: 'saves/A.SAV', data: bytes('a'), time: 2 }]);
  assert.deepEqual(entries.map((entry) => entry.name), ['saves/A.SAV']);
  assert.deepEqual(replaced, ['SAVES']);
});

test("a date outside DOS's years in a directory's manifest gives way to the archive's", () => {
  const stamp = { time: (12 << 11) | (34 << 5) | 3, date: (46 << 9) | (12 << 5) | 22 };
  for (const time of [-1, 1e16, 0]) {
    const manifest = { format: FORMAT, version: 2, dirs: [{ url: 'http://x/a/', folder: 'dirs/0/', files: [{ name: 'A.SAV', size: 1, time }], folders: [] }] };
    const read = readExport([{ path: MANIFEST, data: bytes(JSON.stringify(manifest)), time: 0, date: 0 }, { path: 'dirs/0/A.SAV', data: bytes('x'), ...stamp }]);
    assert.equal(read.dirs[0].entries[0].time, new Date(2026, 11, 22, 12, 34, 6).getTime(), `time ${time}`);
  }
});

test("restore doesn't count a folder of the server's, which a changed file in it brings among the changes, as one the game made", () => {
  const entries = [
    { name: 'PQ3', data: null, time: null },
    { name: 'PQ3/RESOURCE.CFG', data: bytes('x'), time: 1 },
    { name: 'MINE', data: null, time: null },
  ];
  const server = new Set(['pq3/resource.cfg']);
  const all = planDirRestore(entries, server, true);
  assert.deepEqual(all.back, ['PQ3/RESOURCE.CFG']);
  assert.deepEqual(all.made, ['MINE']);
  assert.deepEqual(all.keep, []);
  const some = planDirRestore(entries, server, false);
  assert.deepEqual(some.keep.map((entry) => entry.name), ['PQ3', 'MINE']);
  // Names the server has with letters beyond ASCII match as its index
  // folds them.
  assert.deepEqual(planDirRestore([{ name: 'Ä.CFG', data: bytes('x'), time: 1 }], new Set(['ä.cfg']), true).back, ['Ä.CFG']);
});
