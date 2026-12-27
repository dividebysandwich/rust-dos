import assert from 'node:assert/strict';
import test from 'node:test';

import { planZipCopy, stableDosPaths } from '../www/zipcopy.js';

/// An archive's file: `long`, its path in the archive, is the DOS path
/// `path` with forward slashes unless given.
const file = (path, size, time, date, crc, long = path.replaceAll('\\', '/')) => ({
  path,
  long,
  size,
  time,
  date,
  crc,
});

/// C: as a map of DOS path to [size, time, date].
const onC = (files) => (path) => files[path];

/// The record a plan leaves, put over `record`.
const after = (record, plan) => ({ ...record, ...Object.fromEntries(plan.entries) });

const v1 = [file('GAME\\GAME.EXE', 100, 1, 2, 11), file('GAME\\SETUP.CFG', 8, 3, 4, 12)];
const copied = {
  'GAME\\GAME.EXE': [100, 1, 2, 11, 'GAME/GAME.EXE'],
  'GAME\\SETUP.CFG': [8, 3, 4, 12, 'GAME/SETUP.CFG'],
};

test('a first copy writes every file and records them', () => {
  const plan = planZipCopy(v1, {}, onC({}));
  assert.deepEqual(plan.copy, [0, 1]);
  assert.deepEqual(after({}, plan), copied);
});

test('without a record, files already on C: are replaced, as before records', () => {
  // A C: filled before records were kept: copy once as main did.
  const c = { 'GAME\\GAME.EXE': [90, 0, 1], 'GAME\\SETUP.CFG': [8, 5, 4] };
  const plan = planZipCopy(v1, {}, onC(c));
  assert.deepEqual(plan.copy, [0, 1]);
  assert.deepEqual(plan.kept, []);
});

test('a file the game changed stays, on this visit and the next', () => {
  const c = { 'GAME\\GAME.EXE': [100, 1, 2], 'GAME\\SETUP.CFG': [12, 900, 5] };
  const plan = planZipCopy(v1, copied, onC(c));
  assert.deepEqual(plan.copy, []);
  assert.deepEqual(plan.same, [0]);
  assert.deepEqual(plan.kept, [1]);
  const again = planZipCopy(v1, after(copied, plan), onC(c));
  assert.deepEqual(again.kept, [1]);
});

test('a newer archive replaces the files as the last copy left them', () => {
  const v2 = [file('GAME\\GAME.EXE', 120, 7, 8, 21), file('GAME\\SETUP.CFG', 9, 7, 8, 22)];
  const c = { 'GAME\\GAME.EXE': [100, 1, 2], 'GAME\\SETUP.CFG': [8, 3, 9] };
  const plan = planZipCopy(v2, copied, onC(c));
  assert.deepEqual(plan.copy, [0]);
  assert.deepEqual(plan.kept, [1]);
  assert.deepEqual(plan.entries, [['GAME\\GAME.EXE', [120, 7, 8, 21, 'GAME/GAME.EXE']]]);
});

test('a newer version with the same size, time and date is told by its CRC', () => {
  const v2 = [file('GAME\\GAME.EXE', 100, 1, 2, 99)];
  const plan = planZipCopy(v2, copied, onC({ 'GAME\\GAME.EXE': [100, 1, 2] }));
  assert.deepEqual(plan.copy, [0]);
});

test('a second archive replaces the files of the first that nobody changed', () => {
  // ?zip=game.zip&zip=patch.zip: one record for all archives.
  const patch = [file('GAME\\GAME.EXE', 104, 9, 9, 31)];
  const plan = planZipCopy(patch, copied, onC({ 'GAME\\GAME.EXE': [100, 1, 2] }));
  assert.deepEqual(plan.copy, [0]);
});

test("a file on C: that no copy put there stays", () => {
  const extra = [file('GAME\\SAVE.DAT', 5, 1, 1, 41)];
  const plan = planZipCopy(extra, copied, onC({ 'GAME\\SAVE.DAT': [6, 2, 2] }));
  assert.deepEqual(plan.kept, [0]);
  assert.deepEqual(plan.entries, []);
});

test('a file deleted on C: comes back', () => {
  const plan = planZipCopy(v1, copied, onC({ 'GAME\\GAME.EXE': [100, 1, 2] }));
  assert.deepEqual(plan.copy, [1]);
});

test('stamps read from the emulator as typed arrays compare by value', () => {
  const plan = planZipCopy(v1, copied, () => Uint32Array.of(100, 1, 2));
  assert.deepEqual(plan.same, [0]);
});

test("a file on C: that already has the archive's size, time and date is taken as the archive's", () => {
  // b.zip's files on a C: whose record so far names only a.zip's.
  const b = [file('B\\B.EXE', 50, 6, 6, 51)];
  const plan = planZipCopy(b, copied, onC({ 'B\\B.EXE': [50, 6, 6] }));
  assert.deepEqual(plan.same, [0]);
  assert.deepEqual(plan.entries, [['B\\B.EXE', [50, 6, 6, 51, 'B/B.EXE']]]);
});

test('every archive of the load that found no record copies every file', () => {
  // ?zip=a.zip&zip=b.zip on a C: filled before records: b.zip sees a.zip's
  // fresh entries, but is still a first copy.
  const b = [file('B\\B.EXE', 50, 6, 6, 51)];
  const plan = planZipCopy(b, copied, onC({ 'B\\B.EXE': [40, 1, 1] }), true);
  assert.deepEqual(plan.copy, [0]);
});


/// stableDosPaths' input: [path in the archive, Machine.dos_paths' DOS
/// path, size, time, date] each.
const named = (...rows) => rows.map(([long, dos, size = 1, time = 1, date = 1]) => ({ long, named: dos, size, time, date }));

// Machine.dos_paths numbers long names in each archive's sorted order:
// "Readme first.txt" is README~1.TXT alone, README~2.TXT beside "Readme
// again.txt".
const readmeV2 = named(['G/Readme again.txt', 'G\\README~1.TXT', 7, 2, 2], ['G/Readme first.txt', 'G\\README~2.TXT', 10, 1, 1]);
const readmeRecord = { 'G\\README~1.TXT': [10, 1, 1, 61, 'G/Readme first.txt'] };

test('a changed file keeps its DOS name when a newer archive adds a name that sorts before it', () => {
  // The player edited "Readme first.txt": it stays, and the new file
  // goes in beside it.
  const c = onC({ 'G\\README~1.TXT': [15, 9, 9] });
  const paths = stableDosPaths(readmeV2, readmeRecord, c);
  assert.deepEqual(paths, ['G\\README~2.TXT', 'G\\README~1.TXT']);
  const v2 = [file(paths[0], 7, 2, 2, 71, 'G/Readme again.txt'), file(paths[1], 10, 1, 1, 61, 'G/Readme first.txt')];
  const plan = planZipCopy(v2, readmeRecord, c);
  assert.deepEqual(plan.copy, [0]);
  assert.deepEqual(plan.kept, [1]);
  assert.deepEqual(plan.entries, [['G\\README~2.TXT', [7, 2, 2, 71, 'G/Readme again.txt']]]);
});

test('files nobody changed take the names a first copy gives', () => {
  // So a page's ?run= that names README~2.TXT finds the same file on
  // every visitor's C:.
  const c = onC({ 'G\\README~1.TXT': [10, 1, 1] });
  assert.deepEqual(stableDosPaths(readmeV2, readmeRecord, c), ['G\\README~1.TXT', 'G\\README~2.TXT']);
  assert.deepEqual(stableDosPaths(readmeV2, readmeRecord, onC({})), ['G\\README~1.TXT', 'G\\README~2.TXT']);
  assert.deepEqual(stableDosPaths(readmeV2, {}, c), ['G\\README~1.TXT', 'G\\README~2.TXT']);
});

test('a file that is the archive version of the file named for its path keeps no name', () => {
  // v2 dropped on the page wrote "Readme again.txt" to README~1.TXT.
  const c = onC({ 'G\\README~1.TXT': [7, 2, 2], 'G\\README~2.TXT': [10, 1, 1] });
  assert.deepEqual(stableDosPaths(readmeV2, readmeRecord, c), ['G\\README~1.TXT', 'G\\README~2.TXT']);
});

test("a changed file's directory keeps its DOS name too", () => {
  const record = { 'GAME\\LEVELS~1\\L.DAT': [4, 1, 1, 81, 'Game/Levels 1/L.DAT'] };
  const paths = stableDosPaths(
    named(['Game/Levels 0/M.DAT', 'GAME\\LEVELS~1\\M.DAT'], ['Game/Levels 1/L.DAT', 'GAME\\LEVELS~2\\L.DAT']),
    record,
    onC({ 'GAME\\LEVELS~1\\L.DAT': [5, 2, 2] }),
  );
  assert.deepEqual(paths, ['GAME\\LEVELS~2\\M.DAT', 'GAME\\LEVELS~1\\L.DAT']);
});

test('a moved name skips names the archive, the record and C: have', () => {
  const record = { ...readmeRecord, 'G\\README~3.TXT': [5, 1, 1, 50] };
  const paths = stableDosPaths(
    named(
      ['G/Readme again.txt', 'G\\README~1.TXT'],
      ['G/Readme first.txt', 'G\\README~2.TXT'],
      ['G/Readme last.txt', 'G\\README~4.TXT'],
      ['G/README~5.TXT', 'G\\README~5.TXT'],
    ),
    record,
    onC({ 'G\\README~1.TXT': [15, 9, 9], 'G\\README~6.TXT': [3, 3, 3] }),
  );
  // ~2 is free once "Readme first.txt" keeps ~1.
  assert.deepEqual(paths, ['G\\README~2.TXT', 'G\\README~1.TXT', 'G\\README~4.TXT', 'G\\README~5.TXT']);
  // Every name up to ~6 is taken: by the changed file, the archive's
  // 8.3 name, files on C:, the record and a later file of the archive.
  const crowded = stableDosPaths(
    named(
      ['G/Readme again.txt', 'G\\README~1.TXT'],
      ['G/Readme first.txt', 'G\\README~3.TXT'],
      ['G/README~2.TXT', 'G\\README~2.TXT'],
      ['G/Readme later.txt', 'G\\README~6.TXT'],
    ),
    { ...readmeRecord, 'G\\README~4.TXT': [5, 1, 1, 50] },
    onC({ 'G\\README~1.TXT': [15, 9, 9], 'G\\README~3.TXT': [3, 3, 3], 'G\\README~5.TXT': [3, 3, 3] }),
  );
  assert.deepEqual(crowded, ['G\\README~7.TXT', 'G\\README~1.TXT', 'G\\README~2.TXT', 'G\\README~6.TXT']);
});

test("an archive's own 8.3 name wins over a changed file's name", () => {
  const paths = stableDosPaths(
    named(['G/README~1.TXT', 'G\\README~1.TXT'], ['G/Readme first.txt', 'G\\README~2.TXT']),
    readmeRecord,
    onC({ 'G\\README~1.TXT': [15, 9, 9] }),
  );
  assert.deepEqual(paths, ['G\\README~1.TXT', 'G\\README~2.TXT']);
});

test('names that differ only in case keep their own DOS names', () => {
  const paths = stableDosPaths(
    named(['G/Readme.txt', 'G\\README.TXT'], ['G/README.TXT', 'G\\README~1.TXT'], ['G/Data/A.DAT', 'G\\DATA\\A.DAT'], ['G/DATA/A.DAT', 'G\\DATA~1\\A.DAT']),
    {},
    onC({}),
  );
  assert.deepEqual(paths, ['G\\README.TXT', 'G\\README~1.TXT', 'G\\DATA\\A.DAT', 'G\\DATA~1\\A.DAT']);
});

test("a second archive whose directory has the first one's DOS name shares it", () => {
  // ?zip=Police Quest 3.zip&zip=Police Quest 3 Patch.zip: each archive
  // alone makes its directory POLICE~1, as ?run= and its rust-dos.conf
  // expect, and the patch's files go over the first one's.
  const record = { 'POLICE~1\\PQ3.EXE': [9, 1, 1, 90, 'Police Quest 3/PQ3.EXE'] };
  const paths = stableDosPaths(named(['Police Quest 3 Patch/PQ3.EXE', 'POLICE~1\\PQ3.EXE']), record, onC({ 'POLICE~1\\PQ3.EXE': [8, 8, 8] }));
  assert.deepEqual(paths, ['POLICE~1\\PQ3.EXE']);
});

test('a number past 9 shortens the start of the name', () => {
  const record = { 'G\\README~1.TXT': [1, 1, 1, 1, 'G/Readme 1.txt'] };
  const c = { 'G\\README~1.TXT': [2, 2, 2] };
  for (let n = 2; n <= 9; n++) {
    c[`G\\README~${n}.TXT`] = [1, 1, 1];
  }
  const paths = stableDosPaths(named(['G/Readme 0.txt', 'G\\README~1.TXT']), record, onC(c));
  assert.deepEqual(paths, ['G\\READM~10.TXT']);
});

test('entries saved without archive paths are still read', () => {
  // A record that #4868's page saved: [size, time, date, crc].
  const old = { 'G\\README~1.TXT': [10, 1, 1, 61], 'G\\SETUP.CFG': [8, 3, 4, 12] };
  const c = onC({ 'G\\README~1.TXT': [10, 1, 1], 'G\\SETUP.CFG': [9, 5, 5] });
  const archive = named(['G/Readme first.txt', 'G\\README~1.TXT', 10, 1, 1], ['G/SETUP.CFG', 'G\\SETUP.CFG', 8, 3, 4]);
  const paths = stableDosPaths(archive, old, c);
  assert.deepEqual(paths, ['G\\README~1.TXT', 'G\\SETUP.CFG']);
  const files = [file(paths[0], 10, 1, 1, 61, 'G/Readme first.txt'), file(paths[1], 8, 3, 4, 12, 'G/SETUP.CFG')];
  // The game changed SETUP.CFG; README~1.TXT is as the copy left it.
  const plan = planZipCopy(files, old, c);
  assert.deepEqual(plan.copy, []);
  assert.deepEqual(plan.same, [0]);
  assert.deepEqual(plan.kept, [1]);
  // Both entries get their archive paths, the kept one with the stamp
  // of the copy, so the file stays kept.
  const record = after(old, plan);
  assert.deepEqual(record, {
    'G\\README~1.TXT': [10, 1, 1, 61, 'G/Readme first.txt'],
    'G\\SETUP.CFG': [8, 3, 4, 12, 'G/SETUP.CFG'],
  });
  assert.deepEqual(planZipCopy(files, record, c).kept, [1]);
});

/// Visit with `archive` (named rows with crcs) on C: `c` and `record`,
/// as copyZipToC does: what C: and the record are afterwards.
function visitWith(archive, crcs, record, c) {
  const paths = stableDosPaths(archive, record, onC(c));
  const files = archive.map((row, i) => file(paths[i], row.size, row.time, row.date, crcs[i], row.long));
  const plan = planZipCopy(files, record, onC(c));
  const onDisk = { ...c };
  for (const i of plan.copy) {
    onDisk[paths[i]] = [files[i].size, files[i].time, files[i].date];
  }
  return { paths, plan, c: onDisk, record: after(record, plan) };
}

test('a moved file goes to the same place on every visit', () => {
  const first = visitWith(readmeV2, [71, 61], readmeRecord, { 'G\\README~1.TXT': [15, 9, 9] });
  assert.deepEqual(first.paths, ['G\\README~2.TXT', 'G\\README~1.TXT']);
  const second = visitWith(readmeV2, [71, 61], first.record, first.c);
  assert.deepEqual(second.paths, first.paths);
  assert.deepEqual(second.plan.copy, []);
  assert.deepEqual(second.c, first.c);
});

test("a moved directory skips the record's directories", () => {
  const record = {
    'GAME\\LEVELS~1\\L.DAT': [4, 1, 1, 81, 'Game/Levels 1/L.DAT'],
    'GAME\\LEVELS~2\\K.DAT': [4, 1, 1, 82, 'Game/Levels 2/K.DAT'],
  };
  const paths = stableDosPaths(
    named(['Game/Levels 0/M.DAT', 'GAME\\LEVELS~1\\M.DAT'], ['Game/Levels 1/L.DAT', 'GAME\\LEVELS~2\\L.DAT'], ['Game/Levels 2/K.DAT', 'GAME\\LEVELS~3\\K.DAT']),
    record,
    onC({ 'GAME\\LEVELS~1\\L.DAT': [5, 2, 2], 'GAME\\LEVELS~2\\K.DAT': [4, 1, 1] }),
  );
  // LEVELS~2 is the record's "Levels 2", and LEVELS~3 is where a first
  // copy puts "Levels 2" now, so "Levels 0" goes in neither.
  assert.deepEqual(paths, ['GAME\\LEVELS~4\\M.DAT', 'GAME\\LEVELS~1\\L.DAT', 'GAME\\LEVELS~3\\K.DAT']);
});

test('a directory renamed only in case keeps its DOS name', () => {
  const record = {
    'GAME\\LEVELS~1\\L.DAT': [4, 1, 1, 81, 'Game/Levels 1/L.DAT'],
    'GAME\\LEVELS~1\\K.DAT': [4, 1, 1, 82, 'Game/Levels 1/K.DAT'],
  };
  const paths = stableDosPaths(
    named(['Game/LEVELS 1/K.DAT', 'GAME\\LEVELS~1\\K.DAT'], ['Game/LEVELS 1/L.DAT', 'GAME\\LEVELS~1\\L.DAT']),
    record,
    onC({ 'GAME\\LEVELS~1\\L.DAT': [5, 2, 2], 'GAME\\LEVELS~1\\K.DAT': [4, 1, 1] }),
  );
  assert.deepEqual(paths, ['GAME\\LEVELS~1\\K.DAT', 'GAME\\LEVELS~1\\L.DAT']);
});

test('an entry without an archive path gets none from a file the names moved to it', () => {
  // #4868's record of "Readme first.txt", changed by the player; v2's
  // "Readme again.txt" is named README~1.TXT now.
  const old = { 'G\\README~1.TXT': [10, 1, 1, 61] };
  const c = { 'G\\README~1.TXT': [15, 9, 9] };
  const first = visitWith(readmeV2, [71, 61], old, c);
  assert.deepEqual(first.plan.kept, [0]);
  assert.deepEqual(first.record['G\\README~1.TXT'], [10, 1, 1, 61]);
});
