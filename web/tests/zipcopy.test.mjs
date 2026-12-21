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

// Machine.dos_paths numbers long names in each archive's sorted order:
// "Readme first.txt" is README~1.TXT alone, README~2.TXT beside "Readme
// again.txt".
const readmeV1 = ['G/Readme first.txt'];
const readmeV2 = ['G/Readme again.txt', 'G/Readme first.txt'];
const readmeRecord = { 'G\\README~1.TXT': [10, 1, 1, 61, 'G/Readme first.txt'] };

test("a long name keeps its DOS name when a newer archive adds one that sorts before it", () => {
  const paths = stableDosPaths(readmeV2, ['G\\README~1.TXT', 'G\\README~2.TXT'], readmeRecord);
  assert.deepEqual(paths, ['G\\README~2.TXT', 'G\\README~1.TXT']);
  // The player edited "Readme first.txt": it stays, and the new file
  // goes in beside it.
  const v2 = [
    file(paths[0], 7, 2, 2, 71, readmeV2[0]),
    file(paths[1], 10, 1, 1, 61, readmeV2[1]),
  ];
  const plan = planZipCopy(v2, readmeRecord, onC({ 'G\\README~1.TXT': [15, 9, 9] }));
  assert.deepEqual(plan.copy, [0]);
  assert.deepEqual(plan.kept, [1]);
  assert.deepEqual(plan.entries, [['G\\README~2.TXT', [7, 2, 2, 71, 'G/Readme again.txt']]]);
});

test('the first copy of an archive takes the names Machine.dos_paths gives', () => {
  const named = ['G\\README~1.TXT'];
  assert.deepEqual(stableDosPaths(readmeV1, named, {}), named);
});

test('a directory keeps its DOS name too', () => {
  const record = { 'GAME\\LEVELS~1\\L.DAT': [4, 1, 1, 81, 'Game/Levels 1/L.DAT'] };
  const paths = stableDosPaths(
    ['Game/Levels 0/M.DAT', 'Game/Levels 1/L.DAT'],
    ['GAME\\LEVELS~1\\M.DAT', 'GAME\\LEVELS~2\\L.DAT'],
    record,
  );
  assert.deepEqual(paths, ['GAME\\LEVELS~2\\M.DAT', 'GAME\\LEVELS~1\\L.DAT']);
});

test("a second archive whose directory has the first one's DOS name shares it", () => {
  // ?zip=Police Quest 3.zip&zip=Police Quest 3 Patch.zip: each archive
  // alone makes its directory POLICE~1, as ?run= and its rust-dos.conf
  // expect. Its 8.3 names replace the first one's files there, as a
  // patch does, and its long names don't take the first one's DOS names.
  const record = {
    'POLICE~1\\PQ3.EXE': [9, 1, 1, 90, 'Police Quest 3/PQ3.EXE'],
    'POLICE~1\\README~1.TXT': [9, 1, 1, 91, 'Police Quest 3/Readme first.txt'],
  };
  const paths = stableDosPaths(
    ['Police Quest 3 Patch/PQ3.EXE', 'Police Quest 3 Patch/Readme patch.txt'],
    ['POLICE~1\\PQ3.EXE', 'POLICE~1\\README~1.TXT'],
    record,
  );
  assert.deepEqual(paths, ['POLICE~1\\PQ3.EXE', 'POLICE~1\\README~2.TXT']);
});

test('names are matched in any case', () => {
  const record = { 'G\\README~1.TXT': [10, 1, 1, 61, 'g/readme FIRST.txt'] };
  const paths = stableDosPaths(readmeV2, ['G\\README~1.TXT', 'G\\README~2.TXT'], record);
  assert.deepEqual(paths, ['G\\README~2.TXT', 'G\\README~1.TXT']);
});

test('a number past 9 shortens the start of the name', () => {
  const record = {};
  for (let n = 1; n <= 9; n++) {
    record[`G\\README~${n}.TXT`] = [1, 1, 1, n, `G/Readme ${n}.txt`];
  }
  const paths = stableDosPaths(['G/Readme 0.txt'], ['G\\README~1.TXT'], record);
  assert.deepEqual(paths, ['G\\READM~10.TXT']);
});

test('entries saved without archive paths are still read', () => {
  // A record that #4868's page saved: [size, time, date, crc].
  const old = { 'G\\README~1.TXT': [10, 1, 1, 61], 'G\\SETUP.CFG': [8, 3, 4, 12] };
  const longs = ['G/Readme first.txt', 'G/SETUP.CFG'];
  const paths = stableDosPaths(longs, ['G\\README~1.TXT', 'G\\SETUP.CFG'], old);
  assert.deepEqual(paths, ['G\\README~1.TXT', 'G\\SETUP.CFG']);
  const files = [file(paths[0], 10, 1, 1, 61, longs[0]), file(paths[1], 8, 3, 4, 12, longs[1])];
  // The game changed SETUP.CFG; README~1.TXT is as the copy left it.
  const plan = planZipCopy(files, old, onC({ 'G\\README~1.TXT': [10, 1, 1], 'G\\SETUP.CFG': [9, 5, 5] }));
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
  assert.deepEqual(planZipCopy(files, record, onC({ 'G\\README~1.TXT': [10, 1, 1], 'G\\SETUP.CFG': [9, 5, 5] })).kept, [1]);
});
