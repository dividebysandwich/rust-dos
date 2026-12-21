import assert from 'node:assert/strict';
import test from 'node:test';

import { DISK_NAME_MAX, diskDatabase } from '../www/storage.js';

test("without ?disk= the page keeps the C: it always kept", () => {
  assert.equal(diskDatabase(null), 'rust-dos');
});

test('?disk=NAME keeps a C: in a database of its own', () => {
  assert.equal(diskDatabase('keen'), 'rust-dos.disk.keen');
  assert.equal(diskDatabase('Monkey_Island-2.cd'), 'rust-dos.disk.Monkey_Island-2.cd');
  // Names are matched as written: two cases are two disks.
  assert.notEqual(diskDatabase('Keen'), diskDatabase('keen'));
  assert.equal(diskDatabase('x'.repeat(DISK_NAME_MAX)), `rust-dos.disk.${'x'.repeat(DISK_NAME_MAX)}`);
});

test('names the page does not take give no database', () => {
  for (const name of ['', ' keen', 'keen game', 'a/b', 'a\\b', 'ключ', 'x'.repeat(DISK_NAME_MAX + 1), 'a\nb']) {
    assert.equal(diskDatabase(name), null, JSON.stringify(name));
  }
});
