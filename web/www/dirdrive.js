// Directories on the web server as drives (?dir=). A web server can't be
// asked what a directory holds, so the directory has an index file, which
// tools/web_dir_index.py makes: each file's path, size and time. The page
// downloads the index before DOS starts, and the emulator lists the
// drive's files from it. A file's contents are downloaded the first time
// a program opens it, unless the page fetched them in the background
// before then (prefetchList), and kept in memory from then on. What
// programs write goes over the server's files (web/src/dir_drives.rs),
// and the page keeps it in the browser's storage (below).
//
// The emulator runs a DOS call to its end within one animation frame, so
// it can't wait for a download to arrive later: the file is downloaded
// with a synchronous XMLHttpRequest, which holds the page until it is
// there, as a PC waits for its disk. Browsers still allow these on the
// page itself, though developer tools may warn about them. They can't be
// asked for an ArrayBuffer there, so the bytes come as text in the
// x-user-defined character set, which maps each byte to one character.

/// The name of the index file at the top of the directory.
export const INDEX_NAME = 'rust-dos-index.json';

/// What a ?dir= value asks for: {drive, url}, the drive (0 is A:) when
/// the value starts with a letter and a colon ("E:games/PQ3/"), else
/// undefined for the next free one, and the directory's full address,
/// with a slash at the end, resolved against `base` (the page's address).
export function parseDirParam(value, base) {
  let drive;
  const named = /^([a-zA-Z]):(?!\/\/)/.exec(value);
  if (named) {
    drive = named[1].toUpperCase().charCodeAt(0) - 65;
    value = value.slice(2);
  }
  const url = new URL(value || '.', base);
  if (!url.pathname.endsWith('/')) {
    url.pathname += '/';
  }
  url.search = '';
  url.hash = '';
  return { drive, url: url.href };
}

/// The full address of the file at `path` in the index (names with "/"
/// between them, as they are on the server) under the directory at `dir`.
export function fileUrl(dir, path) {
  const names = path.split(/[\\/]/).filter((name) => name && name !== '.' && name !== '..');
  return new URL(names.map(encodeURIComponent).join('/'), dir).href;
}

/// The drive's label: the directory's own name, in the 11 characters a
/// DOS label has.
export function dirLabel(url) {
  const names = new URL(url).pathname.split('/').filter(Boolean);
  const name = decodeURIComponent(names.pop() ?? '');
  return name.replace(/[^A-Za-z0-9 _\-!#$%&'()@^{}~]/g, '').slice(0, 11).trim().toUpperCase();
}

/// The drives (0 is A:) that the [drives] section of the rust-dos.conf
/// text `text` names by letter, as a Set.
export function drivesNamedIn(text) {
  const named = new Set();
  let inDrives = false;
  for (const line of text.split(/\r?\n/)) {
    const section = /^\s*\[([^\]]*)\]/.exec(line);
    if (section) {
      inDrives = section[1].trim().toLowerCase() === 'drives';
      continue;
    }
    const key = inDrives && /^\s*([A-Za-z]):?\s*=/.exec(line);
    if (key) {
      named.add(key[1].toUpperCase().charCodeAt(0) - 65);
    }
  }
  return named;
}

/// The drives the ?dir= values `wanted` ([{drive}], drive undefined for
/// any) get, in order: each named one its own, the others the first free
/// letters from D: on that no drive in `taken` (a Set) has and no other
/// value names. undefined where none is left.
export function assignDrives(wanted, taken) {
  const named = new Set(wanted.map((w) => w.drive).filter((d) => d !== undefined));
  const used = new Set([...taken, ...named]);
  return wanted.map((w) => {
    if (w.drive !== undefined) {
      return w.drive;
    }
    for (let drive = 3; drive <= 24; drive++) {
      if (!used.has(drive)) {
        used.add(drive);
        return drive;
      }
    }
    return undefined;
  });
}

/// The bytes of text read in the x-user-defined character set, which
/// puts the bytes 80h to FFh at U+F780 to U+F7FF.
export function bytesOfText(text) {
  const bytes = new Uint8Array(text.length);
  for (let i = 0; i < text.length; i++) {
    bytes[i] = text.charCodeAt(i) & 0xff;
  }
  return bytes;
}

/// Whether `text` can be bytes read in the x-user-defined character set:
/// a file that starts with a byte order mark (EF BB BF, FF FE or FE FF) is
/// read as UTF-8 or UTF-16 instead, whatever the character set asked for,
/// which loses the mark and can change the rest.
function isBytesText(text) {
  for (let i = 0; i < text.length; i++) {
    const c = text.charCodeAt(i);
    if (c >= 0x80 && (c < 0xf780 || c > 0xf7ff)) {
      return false;
    }
  }
  return true;
}

/// The page's synchronous download (see the top of this file): {status,
/// statusText, text, range, url}, `range` the Content-Range header and
/// `url` where the file came from in the end. `range`
/// asks for part of the file ("bytes=1-").
function requestNow(url, range) {
  const request = new XMLHttpRequest();
  request.open('GET', url, false);
  request.overrideMimeType('text/plain; charset=x-user-defined');
  if (range) {
    request.setRequestHeader('Range', range);
  }
  request.send();
  const { status, statusText, responseText: text } = request;
  return { status, statusText, text, range: request.getResponseHeader('Content-Range'), url: request.responseURL };
}

/// `request` (requestNow), which throws for a file that the server sent on
/// to an address that `allowed` refuses.
export function requestAllowed(allowed, request = requestNow) {
  return (url, range) => {
    const answer = request(url, range);
    if (answer.url && !allowed(answer.url)) {
      throw new Error(`the server sends it on to ${new URL(answer.url).origin}`);
    }
    return answer;
  };
}

/// How many bytes in front of the file a download repairs one byte at a
/// time: enough for byte order marks that follow each other.
const MAX_REPAIR = 8;

/// Download the file at `url`, which the index says has `size` bytes, and
/// wait for it: its bytes, or null if it couldn't be downloaded, with what
/// went wrong passed to `warn`. `request` is `requestNow`, or a stand-in
/// for the tests.
///
/// A file that comes back with another size, or with text that isn't
/// bytes, may have been read as UTF-8 or UTF-16 for a byte order mark at
/// its start. It is downloaded again in parts: its first bytes one at a
/// time, where no mark fits, and from the first byte on whose rest reads
/// as bytes of the size the server gives. The size is then the server's,
/// so a file that changed since the index was made comes back whole too.
export function downloadNow(url, size, warn, request = requestNow) {
  let whole;
  try {
    whole = request(url);
    if (whole.status !== 200) {
      warn(`${url} couldn't be loaded: ${whole.status} ${whole.statusText}`);
      return null;
    }
    if (whole.text.length === size && isBytesText(whole.text)) {
      return bytesOfText(whole.text);
    }
    const head = [];
    for (let at = 0; at <= MAX_REPAIR; at++) {
      if (at > 0) {
        const one = request(url, `bytes=${at - 1}-${at - 1}`);
        if (one.status !== 206 || one.text.length !== 1 || !isBytesText(one.text)) {
          break;
        }
        head.push(one.text.charCodeAt(0) & 0xff);
      }
      const rest = request(url, `bytes=${at}-`);
      const total = Number(/\/(\d+)$/.exec(rest.range ?? '')?.[1]);
      if (rest.status !== 206 || !Number.isFinite(total)) {
        break;
      }
      if (rest.text.length === total - at && isBytesText(rest.text)) {
        const bytes = new Uint8Array(total);
        bytes.set(head);
        bytes.set(bytesOfText(rest.text), at);
        return bytes;
      }
    }
  } catch (error) {
    warn(`${url} couldn't be loaded: ${error.message ?? error}`);
    return null;
  }
  // A server that doesn't send parts of files: the whole download is the
  // file if it reads as bytes, which then most likely changed since the
  // index was made.
  if (isBytesText(whole.text)) {
    warn(`${url} has ${whole.text.length} bytes where the index says ${size}: make the index again`);
    return bytesOfText(whole.text);
  }
  warn(`${url} couldn't be loaded byte for byte: it starts with a byte order mark, and the server doesn't send parts of files`);
  return null;
}

// The drive's changes (lib.rs's `take_dir_changes`) are kept in the
// browser's storage beside C: (storage.js), one record for each file or
// folder under `dir:<directory's address>\n<path in lower case>`, so a
// directory reached from another page address on the site, or mounted
// as another drive, has the same changes. A record holds the path as the
// program made it, a file's contents and date, and the server's size and
// date of the file when it was first changed (`base`), which tells the
// page that the server's copy changed since.

/// The prefix of the records of the directories' changes.
export const DIR_PREFIX = 'dir:';

/// The key of the record of the entry `key` (a path in lower case) of
/// the directory at `scope`.
export function dirRecordKey(scope, key) {
  return `${DIR_PREFIX}${scope}\n${key}`;
}

/// The key, in lower case, that a path in the index has on the drive.
export function indexKey(path) {
  return path
    .split(/[\\/]/)
    .filter((name) => name && name !== '.' && name !== '..')
    .join('/')
    .toLowerCase();
}

/// The server's size and date of each file the index's `files` list:
/// "size time" by its key, which a record's `base` is.
export function serverStamps(files) {
  const stamps = new Map();
  for (const file of Array.isArray(files) ? files : []) {
    if (typeof file?.path === 'string') {
      const key = indexKey(file.path);
      if (!stamps.has(key)) {
        stamps.set(key, `${file.size} ${file.time ?? ''}`);
      }
    }
  }
  return stamps;
}

/// What the browser keeps the changes to the folder `folder` (from the
/// archive's top, "" for the top) of the archive at `url` by, when
/// [drives] makes it a drive: as a ?dir= directory's are kept by its
/// address, with a slash at the end as that has. In lower case, since
/// [drives] names a folder in any case: a later version of the archive
/// that spells it another way has the same saves.
export function archiveFolderScope(url, folder) {
  const path = folder.toLowerCase();
  return `${url}#${path}${path ? '/' : ''}`;
}

/// The archive's size and date of each file in the folder `folder` (as
/// archiveFolderScope takes it), as serverStamps gives a server
/// directory's: "size date.time" by its key in the folder. `files` are
/// the archive's ({data, time, date}) and `paths` their paths from its
/// top.
export function folderStamps(files, paths, folder) {
  const prefix = folder ? `${folder.toLowerCase()}/` : '';
  const stamps = new Map();
  paths.forEach((path, i) => {
    const lower = path.toLowerCase();
    if (lower.startsWith(prefix)) {
      const key = indexKey(path.slice(prefix.length));
      const file = files[i];
      if (key && !stamps.has(key)) {
        stamps.set(key, `${file.data.length} ${file.date ?? 0}.${file.time ?? 0}`);
      }
    }
  });
  return stamps;
}

/// The keys of the files kept (`records`, {key, base}) whose server copy
/// changed since they were first changed here: the index (`stamps`, from
/// serverStamps) gives another size or date for them. A file the server
/// no longer has isn't one: the copy here is all there is.
export function changedOnServer(records, stamps) {
  return records
    .filter((record) => record.base != null && stamps.has(record.key) && stamps.get(record.key) !== record.base)
    .map((record) => record.key);
}

/// The name of the drive's list of the server's files and folders that
/// were deleted or renamed on it, one path a line, which is a file of its
/// changes (overlay.rs's DELETED).
export const DELETED_NAME = '.rust-dos-deleted';

/// The keys of the files and folders of the server's that the drive's
/// changes (`records`, {key, data}) hide: those deleted or renamed away.
export function hiddenKeys(records) {
  const list = records.find((record) => record.key === DELETED_NAME && record.data != null);
  if (!list) {
    return [];
  }
  return new TextDecoder()
    .decode(list.data)
    .split('\n')
    .map((line) => line.trim())
    .filter(Boolean)
    .map(indexKey);
}

/// How many megabytes of a directory's files the page fetches in the
/// background unless ?prefetch= says otherwise.
export const DEFAULT_PREFETCH_MB = 32;

/// The bytes of each directory's files that the ?prefetch= value `value`
/// lets the page fetch in the background: megabytes, "all" for every
/// file, 0 for none; the default for no value or one that isn't a
/// number.
export function prefetchBudget(value) {
  if (value == null || value === '') {
    return DEFAULT_PREFETCH_MB * 1024 * 1024;
  }
  if (value.toLowerCase() === 'all') {
    return Infinity;
  }
  const megabytes = Number(value);
  return Number.isFinite(megabytes) && megabytes >= 0 ? megabytes * 1024 * 1024 : DEFAULT_PREFETCH_MB * 1024 * 1024;
}

/// The paths of the index's files (`files`) to fetch in the background,
/// in order: smallest first, in the index's order where sizes are equal,
/// as many as `budget` bytes hold. Games open their small files (settings,
/// palettes, the main program) at startup more than their large ones, and
/// small ones fetch most files soonest. The files of `skip` (a Set of
/// keys: those the drive's changes have, and those they hide), and those
/// in its folders, are left out.
export function prefetchList(files, budget, skip = new Set()) {
  const skipped = (key) => {
    for (let at = key; at; at = at.slice(0, Math.max(0, at.lastIndexOf('/')))) {
      if (skip.has(at)) {
        return true;
      }
    }
    return false;
  };
  const listed = (Array.isArray(files) ? files : [])
    .map((file, at) => ({ file, at }))
    .filter(({ file }) => typeof file?.path === 'string' && Number.isFinite(file?.size) && file.size >= 0)
    .filter(({ file }) => !skipped(indexKey(file.path)));
  listed.sort((a, b) => a.file.size - b.file.size || a.at - b.at);
  const paths = [];
  let total = 0;
  for (const { file } of listed) {
    if (total + file.size > budget) {
      break;
    }
    total += file.size;
    paths.push(file.path);
  }
  return paths;
}

/// Run `task` on each of `items`, at most `concurrency` at once, while
/// `going()` says to go on. Resolves when all are done.
export async function eachAtMost(items, concurrency, task, going = () => true) {
  let next = 0;
  const worker = async () => {
    while (next < items.length && going()) {
      const item = items[next++];
      await task(item);
    }
  };
  await Promise.all(Array.from({ length: Math.min(concurrency, items.length) }, worker));
}
