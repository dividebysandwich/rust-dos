import assert from 'node:assert/strict';
import test from 'node:test';

import { planZipCopy } from '../www/zipcopy.js';

const file = (path, size, time, date, crc) => ({ path, size, time, date, crc });

/// C: as a map of DOS path to [size, time, date].
const onC = (files) => (path) => files[path];

/// The record a plan leaves, put over `record`.
const after = (record, plan) => ({ ...record, ...Object.fromEntries(plan.entries) });

const v1 = [file('GAME\\GAME.EXE', 100, 1, 2, 11), file('GAME\\SETUP.CFG', 8, 3, 4, 12)];
const copied = { 'GAME\\GAME.EXE': [100, 1, 2, 11], 'GAME\\SETUP.CFG': [8, 3, 4, 12] };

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
  assert.deepEqual(plan.entries, [['GAME\\GAME.EXE', [120, 7, 8, 21]]]);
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
  assert.deepEqual(plan.entries, [['B\\B.EXE', [50, 6, 6, 51]]]);
});

test('every archive of the load that found no record copies every file', () => {
  // ?zip=a.zip&zip=b.zip on a C: filled before records: b.zip sees a.zip's
  // fresh entries, but is still a first copy.
  const b = [file('B\\B.EXE', 50, 6, 6, 51)];
  const plan = planZipCopy(b, copied, onC({ 'B\\B.EXE': [40, 1, 1] }), true);
  assert.deepEqual(plan.copy, [0]);
});
