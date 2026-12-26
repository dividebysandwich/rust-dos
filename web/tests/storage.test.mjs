import assert from 'node:assert/strict';
import test from 'node:test';

import { DISK_NAME_MAX, DiskStore, diskDatabase } from '../www/storage.js';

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

/// A database whose one store holds `records`, a Map, as far as
/// DiskStore.restore reads it.
function storedDisk(records) {
  const request = (result) => {
    const r = { result };
    queueMicrotask(() => r.onsuccess());
    return r;
  };
  const numbers = [...records.keys()].filter((key) => typeof key === 'number').sort((a, b) => a - b);
  const store = {
    get: (key) => request(records.get(key)),
    count: () => request(numbers.length),
    openCursor: () => {
      const r = {};
      const at = (i) => {
        const key = numbers[i];
        r.result = i < numbers.length ? { key, value: records.get(key), continue: () => queueMicrotask(() => at(i + 1)) } : null;
        r.onsuccess();
      };
      queueMicrotask(() => at(0));
      return r;
    },
  };
  return { transaction: () => ({ objectStore: () => store }) };
}

// Without the size of what is stored, the module's memory grows for each
// piece by itself, which takes Chrome a minute per GB.
test('C: comes back with room made for all its stored pieces first', async (t) => {
  globalThis.IDBKeyRange = { upperBound: (key) => key };
  t.after(() => delete globalThis.IDBKeyRange);
  const meta = { size: 100 * 65536, chunk: 65536 };
  const piece = (n) => new Uint8Array(65536).fill(n);
  const records = new Map([['meta', meta], [0, piece(1)], [7, piece(2)], [99, piece(3)]]);
  const calls = [];
  const machine = {
    begin_image: (size, filled) => calls.push(['begin', size, filled]),
    write_image: (offset, data) => calls.push(['write', offset, data[0]]),
  };
  assert.equal(await new DiskStore(storedDisk(records)).restore(machine, 65536), true);
  assert.deepEqual(calls, [
    ['begin', 100 * 65536, 3 * 65536],
    ['write', 0, 1],
    ['write', 7 * 65536, 2],
    ['write', 99 * 65536, 3],
  ]);
});
