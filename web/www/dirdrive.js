// Directories on the web server as drives (?dir=). A web server can't be
// asked what a directory holds, so the directory has an index file, which
// tools/web_dir_index.py makes: each file's path, size and time. The page
// downloads the index before DOS starts, and the emulator lists the
// drive's files from it. A file's contents are downloaded the first time
// a program opens it, and kept in memory from then on.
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
/// statusText, text, range}, `range` the Content-Range header. `range`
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
  return { status, statusText, text, range: request.getResponseHeader('Content-Range') };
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
