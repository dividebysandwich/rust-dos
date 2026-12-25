// Reading .zip archives, as DOS games are passed around in: the files in
// them, stored or deflated (the browser inflates them), with the DOS time
// and date the archive keeps for each. 7z archives are read by the
// emulator's module (main.js `archiveFiles`); `archiveKind` tells the two
// apart by their first bytes.

const END_OF_DIRECTORY = 0x06054b50;
/// The first bytes of a 7z archive.
const SEVEN_Z = [0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c];
const DIRECTORY_ENTRY = 0x02014b50;
const LOCAL_HEADER = 0x04034b50;
/// The most that an archive's files may take: the emulator, which gets
/// them, has no more memory.
const MEMORY_BYTES = 4 * 2 ** 30;

/// What the archive `bytes` is, by its first bytes: 'zip' (a file's local
/// header, or the end of an empty zip's directory), '7z', or null for
/// neither.
export function archiveKind(bytes) {
  if (bytes.length >= 4) {
    const view = new DataView(bytes.buffer, bytes.byteOffset, 4);
    const first = view.getUint32(0, true);
    if (first === LOCAL_HEADER || (first === END_OF_DIRECTORY && bytes.length >= 22)) {
      return 'zip';
    }
  }
  if (bytes.length >= SEVEN_Z.length && SEVEN_Z.every((b, i) => bytes[i] === b)) {
    return '7z';
  }
  return null;
}

/// The notice for the archive `name` of the kind `kind` ('zip' or '7z')
/// when its name ends in the other kind's extension or in neither, as an
/// archive renamed by hand or served with another name does; null when
/// the name says what it is. A .dosz game package is a zip.
export function kindNotice(name, kind) {
  const extension = /\.(zip|dosz|7z)$/i.exec(name)?.[1].toLowerCase();
  if ((extension === 'dosz' ? 'zip' : extension) === kind) {
    return null;
  }
  return `${name} is a ${kind} archive; read as ${kind}`;
}

/// The files of the archive `bytes`: {path, data, time, date, crc}, paths
/// with forward slashes and `crc` the CRC-32 the archive gives. Directories
/// are left out, since their files carry them: the paths of those the
/// archive lists, which can be empty ones, go in `folders`, each with a
/// slash at the end. An archive whose files take more than `limit` bytes
/// is refused before anything is unpacked.
export async function unzip(bytes, folders = [], limit = MEMORY_BYTES) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const end = findEndOfDirectory(view);
  if (end < 0) {
    throw new Error('not a zip archive');
  }
  const count = view.getUint16(end + 10, true);
  let at = view.getUint32(end + 16, true);
  if (count === 0xffff || at === 0xffffffff) {
    throw new Error('ZIP64 archives are not supported');
  }
  if (unpackedSize(view, at, count) > limit) {
    throw new Error(`its files take more than ${Math.floor(limit / 2 ** 20)} MB, more than the page can hold`);
  }
  const files = [];
  for (let n = 0; n < count; n++) {
    if (at + 46 > bytes.length || view.getUint32(at, true) !== DIRECTORY_ENTRY) {
      throw new Error('the archive is damaged');
    }
    const flags = view.getUint16(at + 8, true);
    const method = view.getUint16(at + 10, true);
    const time = view.getUint16(at + 12, true);
    const date = view.getUint16(at + 14, true);
    const crc = view.getUint32(at + 16, true);
    const compressed = view.getUint32(at + 20, true);
    const size = view.getUint32(at + 24, true);
    const nameLength = view.getUint16(at + 28, true);
    const extraLength = view.getUint16(at + 30, true);
    const commentLength = view.getUint16(at + 32, true);
    const local = view.getUint32(at + 42, true);
    const name = decodeName(bytes.subarray(at + 46, at + 46 + nameLength), flags);
    at += 46 + nameLength + extraLength + commentLength;

    const path = name.replace(/\\/g, '/');
    if (path.endsWith('/')) {
      folders.push(path);
      continue;
    }
    if (flags & 1) {
      throw new Error(`${path} is encrypted`);
    }
    if (view.getUint32(local, true) !== LOCAL_HEADER) {
      throw new Error('the archive is damaged');
    }
    const start = local + 30 + view.getUint16(local + 26, true) + view.getUint16(local + 28, true);
    const stored = bytes.subarray(start, start + compressed);
    let data;
    if (method === 0) {
      data = stored;
    } else if (method === 8) {
      data = await inflate(stored, size);
    } else {
      throw new Error(`${path} is packed with a method this page can't unpack (${method})`);
    }
    if (data?.length !== size) {
      throw new Error(`${path} is damaged`);
    }
    files.push({ path, data, time, date, crc });
  }
  return files;
}

/// The bytes that the files of the archive `view`, whose directory of
/// `count` entries starts at `at`, take unpacked, as the directory says.
function unpackedSize(view, at, count) {
  let total = 0;
  for (let n = 0; n < count && at + 46 <= view.byteLength; n++) {
    total += view.getUint32(at + 24, true);
    at += 46 + view.getUint16(at + 28, true) + view.getUint16(at + 30, true) + view.getUint16(at + 32, true);
  }
  return total;
}

/// The names in the zip archive `bytes`, directories included, read from
/// its directory without unpacking anything: none if it isn't one.
export function zipNames(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const end = findEndOfDirectory(view);
  if (end < 0) {
    return [];
  }
  const names = [];
  let at = view.getUint32(end + 16, true);
  for (let n = view.getUint16(end + 10, true); n > 0; n--) {
    if (at + 46 > bytes.length || view.getUint32(at, true) !== DIRECTORY_ENTRY) {
      break;
    }
    const nameLength = view.getUint16(at + 28, true);
    names.push(decodeName(bytes.subarray(at + 46, at + 46 + nameLength), view.getUint16(at + 8, true)).replace(/\\/g, '/'));
    at += 46 + nameLength + view.getUint16(at + 30, true) + view.getUint16(at + 32, true);
  }
  return names;
}

function findEndOfDirectory(view) {
  // The record is 22 bytes, followed by a comment of up to 64 KB.
  const last = view.byteLength - 22;
  for (let at = last; at >= 0 && at >= last - 0xffff; at--) {
    if (view.getUint32(at, true) === END_OF_DIRECTORY) {
      return at;
    }
  }
  return -1;
}

/// A file name: UTF-8 if the archive says so, else code page 437, of which
/// only the ASCII part matters for DOS names.
function decodeName(raw, flags) {
  if (flags & 0x800) {
    return new TextDecoder().decode(raw);
  }
  return Array.from(raw, (b) => (b < 0x80 ? String.fromCharCode(b) : '_')).join('');
}

/// How many bytes one byte of deflate makes at most: 258 for 2 bits.
const DEFLATE_MOST = 1032;

/// The `size` bytes that `raw` inflates to, or null if it holds more or
/// fewer. No more than `size` are kept, whatever comes out.
async function inflate(raw, size) {
  if (size > raw.length * DEFLATE_MOST) {
    return null;
  }
  const data = new Uint8Array(size);
  const reader = new Blob([raw]).stream().pipeThrough(new DecompressionStream('deflate-raw')).getReader();
  let at = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) {
      return at === size ? data : null;
    }
    if (at + value.length > size) {
      reader.cancel().catch(() => {});
      return null;
    }
    data.set(value, at);
    at += value.length;
  }
}

/// The text of the rust-dos.conf at the top of an archive's files as they
/// go on C: (`C:\GAME\rust-dos.conf`, the archive's root or its one
/// directory), or null if it has none.
export function archiveSettings(files) {
  const conf = files.find((file) => /^[^/]+\/rust-dos\.conf$/i.test(file.path));
  return conf ? new TextDecoder().decode(conf.data) : null;
}

/// The paths of an archive's files from its top, where its rust-dos.conf
/// is and where its [drives] paths start: without the directory that
/// holds them all on C: (main.js `zipFiles`).
export function pathsFromTop(files) {
  return files.map((file) => file.path.slice(file.path.indexOf('/') + 1));
}

/// What the machine plans the drives of an archive ({files, folders},
/// main.js `zipFiles`) from: the paths of its files from its top
/// (pathsFromTop), then those of the folders it lists, which end in a
/// slash.
export function archivePaths({ files, folders = [] }) {
  const listed = pathsFromTop(folders.map((path) => ({ path })));
  return [...pathsFromTop(files), ...listed.filter(Boolean)];
}

/// The indices of the archive's files that go to C:: all but those whose
/// paths from the archive's top are in `taken`, the images its drives
/// took.
export function filesLeft(files, taken) {
  const out = new Set(taken);
  const paths = pathsFromTop(files);
  return paths.flatMap((path, i) => (out.has(path) ? [] : [i]));
}
