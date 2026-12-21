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

/// Download the file at `url` and wait for it: its bytes, or null if it
/// couldn't be downloaded, with what went wrong passed to `warn`.
export function downloadNow(url, warn) {
  try {
    const request = new XMLHttpRequest();
    request.open('GET', url, false);
    request.overrideMimeType('text/plain; charset=x-user-defined');
    request.send();
    if (request.status !== 200) {
      warn(`${url} couldn't be loaded: ${request.status} ${request.statusText}`);
      return null;
    }
    return bytesOfText(request.responseText);
  } catch (error) {
    warn(`${url} couldn't be loaded: ${error.message ?? error}`);
    return null;
  }
}
