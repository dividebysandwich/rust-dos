import assert from 'node:assert/strict';
import test from 'node:test';

import { planZipCopy } from '../www/zipcopy.js';

const file = (path, size, time, date) => ({ path, size, time, date });

/// C: as a map of DOS path to [size, time, date].
const onC = (files) => (path) => files[path];

test('a first visit copies what C: is missing', () => {
  const files = [file('GAME\\GAME.EXE', 100, 1, 2), file('GAME\\SETUP.CFG', 8, 3, 4)];
  const plan = planZipCopy(files, {}, onC({}));
  assert.deepEqual(plan.copy, [0, 1]);
  assert.deepEqual(plan.kept, []);
  assert.deepEqual(plan.record, { 'GAME\\GAME.EXE': [100, 1, 2], 'GAME\\SETUP.CFG': [8, 3, 4] });
});

test('a file the game changed stays, and the others are up to date', () => {
  const files = [file('GAME\\GAME.EXE', 100, 1, 2), file('GAME\\SETUP.CFG', 8, 3, 4)];
  const record = { 'GAME\\GAME.EXE': [100, 1, 2], 'GAME\\SETUP.CFG': [8, 3, 4] };
  const c = { 'GAME\\GAME.EXE': [100, 1, 2], 'GAME\\SETUP.CFG': [12, 900, 5] };
  const plan = planZipCopy(files, record, onC(c));
  assert.deepEqual(plan.copy, []);
  assert.deepEqual(plan.same, [0]);
  assert.deepEqual(plan.kept, [1]);
  // A kept file leaves the record, so later visits keep it too.
  assert.deepEqual(plan.record, { 'GAME\\GAME.EXE': [100, 1, 2] });
  const again = planZipCopy(files, plan.record, onC(c));
  assert.deepEqual(again.kept, [1]);
});

test("a newer archive replaces the files as the last copy left them", () => {
  const files = [file('GAME\\GAME.EXE', 120, 7, 8), file('GAME\\SETUP.CFG', 9, 7, 8)];
  const record = { 'GAME\\GAME.EXE': [100, 1, 2], 'GAME\\SETUP.CFG': [8, 3, 4] };
  const c = { 'GAME\\GAME.EXE': [100, 1, 2], 'GAME\\SETUP.CFG': [8, 3, 9] };
  const plan = planZipCopy(files, record, onC(c));
  assert.deepEqual(plan.copy, [0]);
  assert.deepEqual(plan.kept, [1]);
  assert.deepEqual(plan.record, { 'GAME\\GAME.EXE': [120, 7, 8] });
});

test('without a record, a file that differs from the archive stays', () => {
  // C: from before records were kept: files the archive put there match
  // it, and a changed one doesn't.
  const files = [file('GAME\\GAME.EXE', 100, 1, 2), file('GAME\\SETUP.CFG', 8, 3, 4)];
  const c = { 'GAME\\GAME.EXE': [100, 1, 2], 'GAME\\SETUP.CFG': [8, 5, 4] };
  const plan = planZipCopy(files, {}, onC(c));
  assert.deepEqual(plan.copy, []);
  assert.deepEqual(plan.same, [0]);
  assert.deepEqual(plan.kept, [1]);
});

test('a file deleted on C: comes back', () => {
  const files = [file('GAME\\SETUP.CFG', 8, 3, 4)];
  const plan = planZipCopy(files, { 'GAME\\SETUP.CFG': [8, 3, 4] }, onC({}));
  assert.deepEqual(plan.copy, [0]);
});

test('stamps read from the emulator as typed arrays compare by value', () => {
  const files = [file('A.TXT', 1, 2, 3)];
  const plan = planZipCopy(files, { 'A.TXT': [1, 2, 0] }, () => Uint32Array.of(1, 2, 0));
  assert.deepEqual(plan.copy, [0]);
});
