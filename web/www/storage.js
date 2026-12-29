// Keeping C: in the browser: its image in IndexedDB, as the pieces the
// emulator counts writes in (Machine.chunk_size()), so saving a change
// writes only the pieces it touched. Pieces of zeros aren't stored. The
// save states' slots are kept there too, by `<game or dos>/<slot>`. The
// record of the files ?zip= copies put on C: (zipcopy.js) is kept with
// C:'s pieces, one entry for each file under `zip:<DOS path>`, so it goes
// when C: does. So are the changes programs made to the drives of
// directories on the server (?dir=, dirdrive.js), under
// `dir:<directory's address>\n<path>`: erasing C: erases them too. The
// archives dropped on the page that the machine restarted with
// (dropped.js) are kept apart from C:, so that erasing C: keeps them for
// the visit, as it keeps a ?zip= in the address.
//
// The page's C: is the database `rust-dos`. A page address with
// ?disk=NAME uses a C: of its own, the database `rust-dos.disk.NAME`,
// which has the same stores, so its save states, its record of ?zip=
// copies and its dropped archives are its own too. Each disk has a
// database of its own, rather than stores in one database, since adding
// a store needs a new version of the database, and a tab open on an
// older version holds the upgrade up until it closes.

const DATABASE = 'rust-dos';
/// The longest NAME ?disk= takes.
export const DISK_NAME_MAX = 64;
const STORE = 'c-drive';
const STATES = 'states';
const DROPPED = 'dropped';
const META = 'meta';
const ZIP = 'zip:';
const DIR = 'dir:';

function done(request) {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

function finished(transaction) {
  return new Promise((resolve, reject) => {
    transaction.oncomplete = () => resolve();
    transaction.onerror = () => reject(transaction.error);
    transaction.onabort = () => reject(transaction.error ?? new Error('storage transaction aborted'));
  });
}

/// The database that keeps the disk `name` (?disk=NAME), or the page's
/// own C: for null. Null if `name` isn't a name the page takes: 1 to
/// DISK_NAME_MAX letters, digits, dots, underscores and hyphens. Names
/// are matched as they are written, so `Keen` and `keen` are two disks.
export function diskDatabase(name) {
  if (name === null) {
    return DATABASE;
  }
  const pattern = new RegExp(`^[A-Za-z0-9._-]{1,${DISK_NAME_MAX}}$`);
  return pattern.test(name) ? `${DATABASE}.disk.${name}` : null;
}

export class DiskStore {
  constructor(db) {
    this.db = db;
  }

  /// The browser's store for C:, in the database `database`
  /// (diskDatabase), or null if it has none (private windows of some
  /// browsers, blocked site data).
  static async open(database = DATABASE) {
    if (!('indexedDB' in globalThis)) {
      return null;
    }
    // Version 1 kept C: only; version 2 adds the save states, version 3
    // the dropped archives. A disk's own database made at version 2 gets
    // the dropped archives' store the same way.
    const request = indexedDB.open(database, 3);
    request.onupgradeneeded = () => {
      const db = request.result;
      for (const name of [STORE, STATES, DROPPED]) {
        if (!db.objectStoreNames.contains(name)) {
          db.createObjectStore(name);
        }
      }
    };
    // A tab of the page from before the version holds the database open
    // and keeps the upgrade waiting, until it closes.
    const blocked = new Promise((resolve, reject) => {
      request.onblocked = () => reject(new Error('a tab with an older version of this page holds it: close that tab and reload this one'));
    });
    const db = await Promise.race([done(request), blocked]);
    // Let a later version's page upgrade the database: this one then
    // stops saving, as its storage is gone.
    db.onversionchange = () => db.close();
    return new DiskStore(db);
  }

  /// Put the stored C: into `machine` as the image `begin_image` starts,
  /// ready for `mount_image`. False if there is none stored with pieces of
  /// `chunkSize` bytes.
  async restore(machine, chunkSize) {
    const transaction = this.db.transaction(STORE, 'readonly');
    const store = transaction.objectStore(STORE);
    const meta = await done(store.get(META));
    if (!meta || meta.chunk !== chunkSize) {
      return false;
    }
    // Numbers sort before strings, so this is every piece and not the
    // meta record.
    const pieces = IDBKeyRange.upperBound(Number.MAX_SAFE_INTEGER);
    machine.begin_image(meta.size, (await done(store.count(pieces))) * chunkSize);
    await new Promise((resolve, reject) => {
      const cursor = store.openCursor(pieces);
      cursor.onsuccess = () => {
        const at = cursor.result;
        if (!at) {
          resolve();
          return;
        }
        try {
          machine.write_image(at.key * chunkSize, at.value);
        } catch (error) {
          reject(error);
          return;
        }
        at.continue();
      };
      cursor.onerror = () => reject(cursor.error);
    });
    return true;
  }

  /// Start over with an empty C: of `size` bytes. The changes to the
  /// server directories stay: the page has read them already, and their
  /// drives count them as saved.
  async reset(size, chunkSize) {
    const transaction = this.db.transaction(STORE, 'readwrite');
    const store = transaction.objectStore(STORE);
    store.delete(IDBKeyRange.upperBound(Number.MAX_SAFE_INTEGER));
    store.delete(IDBKeyRange.bound(ZIP, `${ZIP}\uffff`));
    store.put({ size, chunk: chunkSize }, META);
    await finished(transaction);
  }

  /// Forget the stored C:, so the next start makes a new one.
  async clear() {
    const transaction = this.db.transaction(STORE, 'readwrite');
    transaction.objectStore(STORE).clear();
    await finished(transaction);
  }

  /// The record of the files ?zip= copies put on C:: {DOS path: entry}.
  async zipRecord() {
    const transaction = this.db.transaction(STORE, 'readonly');
    const store = transaction.objectStore(STORE);
    const range = IDBKeyRange.bound(ZIP, `${ZIP}\uffff`);
    const [keys, values] = await Promise.all([done(store.getAllKeys(range)), done(store.getAll(range))]);
    return Object.fromEntries(keys.map((key, i) => [key.slice(ZIP.length), values[i]]));
  }

  /// The changes kept for the directory at `scope` (dirdrive.js): its
  /// records, each {key, name, data, time, base}, data and time null for
  /// a folder.
  async dirRecords(scope) {
    const transaction = this.db.transaction(STORE, 'readonly');
    const store = transaction.objectStore(STORE);
    const prefix = `${DIR}${scope}\n`;
    const range = IDBKeyRange.bound(prefix, `${prefix}\uffff`);
    const [keys, values] = await Promise.all([done(store.getAllKeys(range)), done(store.getAll(range))]);
    return keys.map((key, i) => ({ ...values[i], key: key.slice(prefix.length) }));
  }

  /// Store pieces of C:: [number, bytes], with null bytes for a piece of
  /// zeros, and with them `entries` of the record of ?zip= copies: [DOS
  /// path, entry] each, and `dirs` of the records of the directories'
  /// changes: [key, record], with a null record for one that is gone.
  async save(pieces, entries = [], dirs = []) {
    const transaction = this.db.transaction(STORE, 'readwrite');
    const store = transaction.objectStore(STORE);
    for (const [index, bytes] of pieces) {
      if (bytes) {
        store.put(bytes, index);
      } else {
        store.delete(index);
      }
    }
    for (const [path, entry] of entries) {
      store.put(entry, ZIP + path);
    }
    for (const [key, record] of dirs) {
      if (record) {
        store.put(record, key);
      } else {
        store.delete(key);
      }
    }
    await finished(transaction);
  }

  /// The save states kept: [key, bytes] each.
  async states() {
    const transaction = this.db.transaction(STATES, 'readonly');
    const store = transaction.objectStore(STATES);
    const [keys, values] = await Promise.all([done(store.getAllKeys()), done(store.getAll())]);
    return keys.map((key, i) => [key, values[i]]);
  }

  /// Keep save states: [key, bytes], with null bytes for a slot emptied.
  async saveStates(changes) {
    const transaction = this.db.transaction(STATES, 'readwrite');
    const store = transaction.objectStore(STATES);
    for (const [key, bytes] of changes) {
      if (bytes) {
        store.put(bytes, key);
      } else {
        store.delete(key);
      }
    }
    await finished(transaction);
  }

  /// The record of the archives dropped on the page that the machine
  /// restarted with: {visit, address, archives, images} (dropped.js), or
  /// undefined.
  async dropped() {
    const transaction = this.db.transaction(DROPPED, 'readonly');
    return done(transaction.objectStore(DROPPED).get(DROPPED));
  }

  /// Keep `record` as the dropped archives' record, in place of the one
  /// before, or forget it with null.
  async keepDropped(record) {
    const transaction = this.db.transaction(DROPPED, 'readwrite');
    const store = transaction.objectStore(DROPPED);
    if (record) {
      store.put(record, DROPPED);
    } else {
      store.delete(DROPPED);
    }
    await finished(transaction);
  }
}
