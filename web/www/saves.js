// Saves: what the page exports from C: and the save states, imports
// back, and restores of a game's files.
//
// An export is a .zip archive that people can open: a manifest,
// rust-dos-saves.json, then the files under C/ at their DOS paths
// (C/KEEN/SAVEGAM0.CK4), and the save states under states/. The files
// are those a ?zip= archive can't give back: every file on C: but the
// ones still as a ?zip= copy left them (the copy record, zipcopy.js).
// On a C: of its own for one game (?disk=) that is the game's saved games
// and the settings it changed; on a C: with no record it is every file.
// What programs changed on the drives of directories on the server
// (?dir=, dirdrive.js) is under dirs/<n>/, one folder for each such
// drive that has changes: the files made or changed there, at their
// paths in the directory, with the list of the server's files deleted or
// renamed (.rust-dos-deleted) among them, as the drive keeps it.
//
// The manifest:
//
//   {format: 'rust-dos-saves', version: 1 or 2, made: ISO date, disk:
//    NAME or null, games: [{name, dir}], files: [{path, long, size, time,
//    date, entry?}], states: [{key, file, size}], dirs?: [{url, folder,
//    files: [{name, size, time}], folders: [name]}]}
//
// `path` is a file's DOS path and `long` the same path with the long
// names C: keeps for it, which Windows programs see. `games` are the
// ?zip= archives the page copied that visit and the
// directory on C: each went to; `entry` is a file's copy record entry,
// for a file an archive put there that changed since, so that a later
// ?zip= copy keeps the imported file. A `dirs` entry is a directory's
// address (`url`), the folder of the export its changes are in, its
// files with their paths as the program made them (`name`) and their
// dates in milliseconds since 1970, and the folders made there. A later
// version of the format that older pages can't read gets a higher
// `version`: version 2 adds `dirs`, and an export without changes to a
// directory is version 1, which the pages before it read.

import { DELETED_NAME } from './dirdrive.js';

export const FORMAT = 'rust-dos-saves';
export const FORMAT_VERSION = 2;
export const MANIFEST = 'rust-dos-saves.json';
/// The folders of an export that hold C:'s files, the save states and
/// the directories' changes.
const FILES = 'C/';
const STATES = 'states/';
const DIRS = 'dirs/';

/// The files of C: to export: those of `cFiles` ([{path, long, dir,
/// size, time, date}], Machine.c_files) that aren't as the copy record
/// `record` ({path: [size, time, date, crc, long]}) says a ?zip= copy
/// left them. Each is {path, long, size, time, date}, with `entry`, the
/// record's entry, where there is one.
export function planExport(cFiles, record) {
  const out = [];
  for (const file of cFiles) {
    if (file.dir) {
      continue;
    }
    const entry = record[file.path];
    const stamp = [file.size, file.time, file.date];
    if (entry && stamp.every((value, i) => value === entry[i])) {
      continue;
    }
    const exported = { path: file.path, long: file.long ?? file.path.split('\\').join('/'), size: file.size, time: file.time, date: file.date };
    if (entry) {
      exported.entry = entry;
    }
    out.push(exported);
  }
  return out;
}

/// The name in an export of the save state `key` (`<game or dos>/<slot>`):
/// its parts with what isn't a letter, digit, dot, underscore or hyphen
/// made an underscore, and numbered when two come out the same.
export function stateNames(keys) {
  const taken = new Set();
  return keys.map((key) => {
    const base = `${STATES}${key.replace(/[^A-Za-z0-9._-]+/g, '_').replace(/^\.+/, '_')}`;
    let name = `${base}.state`;
    for (let n = 2; taken.has(name.toLowerCase()); n++) {
      name = `${base}-${n}.state`;
    }
    taken.add(name.toLowerCase());
    return name;
  });
}

/// The name in an export of the file at the DOS path `path`.
export function fileName(path) {
  return FILES + path.split('\\').join('/');
}

/// The export of `files` ([{path, long, size, time, date, entry?, data}]),
/// `states` ([key, bytes]) and `dirs`, the directories' changes ([{url,
/// entries: [{name, data, time}]}], data and time null for a folder):
/// the manifest and the archive's entries, [{name, data, time, date}],
/// for `writeZip`. `now` is a Date.
export function exportEntries({ files, states, games, disk, now, dirs = [] }) {
  const names = stateNames(states.map(([key]) => key));
  const kept = dirs.filter((dir) => dir.entries.length);
  const manifest = {
    format: FORMAT,
    version: kept.length ? 2 : 1,
    made: now.toISOString(),
    disk,
    games,
    files: files.map(({ path, long, size, time, date, entry }) => (entry ? { path, long, size, time, date, entry } : { path, long, size, time, date })),
    states: states.map(([key, bytes], i) => ({ key, file: names[i], size: bytes.length })),
  };
  if (kept.length) {
    manifest.dirs = kept.map((dir, n) => ({
      url: dir.url,
      folder: `${DIRS}${n}/`,
      files: dir.entries.filter((e) => e.data).map((e) => ({ name: e.name, size: e.data.length, time: e.time })),
      folders: dir.entries.filter((e) => !e.data).map((e) => e.name),
    }));
  }
  const stamp = dosStamp(now);
  return [
    { name: MANIFEST, data: new TextEncoder().encode(`${JSON.stringify(manifest, null, 1)}\n`), ...stamp },
    ...files.map((file) => ({ name: fileName(file.path), data: file.data, time: file.time, date: file.date })),
    ...states.map(([, bytes], i) => ({ name: names[i], data: bytes, ...stamp })),
    ...kept.flatMap((dir, n) =>
      dir.entries
        .filter((e) => e.data)
        .map((e) => ({ name: `${DIRS}${n}/${dirNames(e.name).join('/')}`, data: e.data, ...dosStamp(new Date(e.time)) })),
    ),
  ];
}

/// The names of the path `name` in a directory, without empty ones, `.`
/// and `..`.
function dirNames(name) {
  return name.split(/[\\/]/).filter((part) => part && part !== '.' && part !== '..');
}

/// The key a directory's drive keeps the path `name` by (dir_drives.rs):
/// its names joined by "/", with ASCII letters in lower case.
export function dirKey(name) {
  return dirNames(name)
    .join('/')
    .replace(/[A-Z]/g, (c) => c.toLowerCase());
}

/// Whether `ms` is a time in milliseconds since 1970 within the years DOS
/// dates have, 1980 to 2107.
function dosTime(ms) {
  return Number.isFinite(ms) && ms >= Date.UTC(1980, 0, 1) && ms < Date.UTC(2108, 0, 1);
}

/// The time in milliseconds since 1970 of the DOS `time` and `date`, in
/// the page's time zone, as dosStamp makes them.
export function fromDosStamp(time, date) {
  return new Date(1980 + (date >> 9), ((date >> 5) & 15) - 1, date & 31, time >> 11, (time >> 5) & 63, (time & 31) * 2).getTime();
}

/// The DOS time and date of `date`.
export function dosStamp(date) {
  return {
    time: (date.getHours() << 11) | (date.getMinutes() << 5) | (date.getSeconds() >> 1),
    date: ((Math.max(date.getFullYear(), 1980) - 1980) << 9) | ((date.getMonth() + 1) << 5) | date.getDate(),
  };
}

/// What the export `zipFiles` (zip.js unzip's files) holds: {manifest,
/// files: [{path, long, data, time, date, entry}], states: [{key,
/// data}], dirs: [{url, entries: [{name, data, time}]}]}, `long` the path
/// with the long names the files had on C: (Machine.put_file), and a
/// directory's entries its changes (data and time null for a folder).
/// Files a person added under C/ or a directory's folder come too, dated
/// as the archive dates them, with their names in it as long names.
/// Throws, with a reason a player can act on, for an archive that isn't
/// an export, one of a later version, or a damaged one.
export function readExport(zipFiles) {
  const byName = new Map(zipFiles.map((file) => [file.path, file]));
  const manifestFile = byName.get(MANIFEST);
  if (!manifestFile) {
    throw new Error(`this isn't an export of saves: it has no ${MANIFEST}. To copy an archive's files to C:, drop it on the page`);
  }
  let manifest;
  try {
    manifest = JSON.parse(new TextDecoder().decode(manifestFile.data));
  } catch {
    throw new Error(`its ${MANIFEST} is damaged`);
  }
  if (!manifest || manifest.format !== FORMAT || !Number.isInteger(manifest.version)) {
    throw new Error(`its ${MANIFEST} isn't the manifest of an export of saves`);
  }
  if (manifest.version > FORMAT_VERSION) {
    throw new Error(`it was made by a newer version of the page (format ${manifest.version}; this page reads ${FORMAT_VERSION}): open it with the newer page`);
  }
  const listed = new Map();
  for (const file of Array.isArray(manifest.files) ? manifest.files : []) {
    if (file && typeof file.path === 'string') {
      listed.set(dosUpper(file.path), file);
    }
  }
  const files = [];
  for (const file of zipFiles) {
    if (!file.path.startsWith(FILES)) {
      continue;
    }
    const parts = file.path.slice(FILES.length).split('/');
    if (parts.some((part) => !part || part === '.' || part === '..')) {
      throw new Error(`${file.path} isn't a path on C:`);
    }
    const path = dosUpper(parts.join('\\'));
    const about = listed.get(path);
    if (about && Number.isInteger(about.size) && about.size !== file.data.length) {
      throw new Error(`${file.path} is damaged: it has ${file.data.length} bytes, and the manifest says ${about.size}`);
    }
    const stamped = about && Number.isInteger(about.time) && Number.isInteger(about.date);
    const long = about && typeof about.long === 'string' && about.long.split(/[/\\]/).length === parts.length ? about.long : parts.join('/');
    files.push({
      path,
      long,
      // A stored entry is a view of the whole archive, which IndexedDB
      // would keep all of with a save state.
      data: file.data.slice(),
      time: stamped ? about.time : file.time,
      date: stamped ? about.date : file.date,
      entry: about && recordEntry(about.entry) ? about.entry : null,
    });
  }
  const states = [];
  for (const state of Array.isArray(manifest.states) ? manifest.states : []) {
    if (!state || typeof state.key !== 'string' || typeof state.file !== 'string') {
      continue;
    }
    const file = byName.get(state.file);
    if (!file) {
      throw new Error(`the save state ${state.key} is missing: there is no ${state.file}`);
    }
    states.push({ key: state.key, data: file.data.slice() });
  }
  return { manifest, files, states, dirs: readDirs(manifest, zipFiles) };
}

/// The directories' changes in an export (readExport).
function readDirs(manifest, zipFiles) {
  const dirs = [];
  const folders = new Set();
  for (const dir of Array.isArray(manifest.dirs) ? manifest.dirs : []) {
    if (!dir || typeof dir.url !== 'string' || typeof dir.folder !== 'string' || !dir.folder.startsWith(DIRS) || !dir.folder.endsWith('/')) {
      continue;
    }
    if (folders.has(dir.folder) || dirs.some((other) => other.url === dir.url)) {
      throw new Error(`${dir.folder} or ${dir.url} is in its ${MANIFEST} twice`);
    }
    folders.add(dir.folder);
    const listed = new Map();
    for (const file of Array.isArray(dir.files) ? dir.files : []) {
      if (file && typeof file.name === 'string') {
        listed.set(dirKey(file.name), file);
      }
    }
    const entries = [];
    const seen = new Set();
    for (const file of zipFiles) {
      if (!file.path.startsWith(dir.folder)) {
        continue;
      }
      const parts = file.path.slice(dir.folder.length).split('/');
      if (parts.some((part) => !part || part === '.' || part === '..')) {
        throw new Error(`${file.path} isn't a path in ${dir.url}`);
      }
      const key = dirKey(parts.join('/'));
      const about = listed.get(key);
      if (about && Number.isInteger(about.size) && about.size !== file.data.length) {
        throw new Error(`${file.path} is damaged: it has ${file.data.length} bytes, and the manifest says ${about.size}`);
      }
      const name = about && dirKey(about.name) === key ? dirNames(about.name).join('/') : parts.join('/');
      const time = about && dosTime(about.time) ? about.time : fromDosStamp(file.time, file.date);
      seen.add(key);
      entries.push({ name, data: file.data.slice(), time });
    }
    for (const name of Array.isArray(dir.folders) ? dir.folders : []) {
      const parts = typeof name === 'string' ? dirNames(name) : [];
      const key = dirKey(parts.join('/'));
      if (parts.length && !seen.has(key)) {
        seen.add(key);
        entries.push({ name: parts.join('/'), data: null, time: null });
      }
    }
    dirs.push({ url: dir.url, entries });
  }
  return dirs;
}

/// The changes of a directory's drive, `current` ([{name, data, time}],
/// data and time null for a folder), with those of an import, `imported`,
/// put over them: {entries, replaced}. An imported file or folder takes
/// the place of what `current` has at its path, and of what is in it
/// for a file; the rest of `current` stays. The lists of deleted names
/// (DELETED_NAME) are joined, so what either deleted or renamed away of
/// the server's files is hidden. `replaced` are the paths of the files
/// of `current` that an imported file with other contents, or a folder,
/// replaces, of those in a folder an imported file replaces, and of
/// those where an imported entry needs a folder.
export function mergeDirEntries(current, imported) {
  const byKey = new Map(current.map((entry) => [dirKey(entry.name), entry]));
  const replaced = [];
  const deletedKey = dirKey(DELETED_NAME);
  for (const entry of imported) {
    const key = dirKey(entry.name);
    if (!key) {
      continue;
    }
    const now = byKey.get(key);
    if (key === deletedKey && now?.data && entry.data) {
      byKey.set(key, { name: now.name, data: joinDeleted(now.data, entry.data), time: Math.max(now.time, entry.time) });
      continue;
    }
    if (now?.data && !(entry.data && sameBytes(now.data, entry.data))) {
      replaced.push(now.name);
    }
    // A file of `current` where the imported entry has a folder on its
    // path would hide it.
    const parts = key.split('/');
    for (let depth = 1; depth < parts.length; depth++) {
      const above = byKey.get(parts.slice(0, depth).join('/'));
      if (above?.data) {
        replaced.push(above.name);
        byKey.delete(parts.slice(0, depth).join('/'));
      }
    }
    if (entry.data) {
      for (const other of [...byKey.keys()]) {
        if (other.startsWith(`${key}/`)) {
          if (byKey.get(other).data) {
            replaced.push(byKey.get(other).name);
          }
          byKey.delete(other);
        }
      }
    }
    // A folder over a folder or a file over a file keeps nothing of
    // what was there; a folder over a file replaces it too.
    byKey.set(key, entry);
  }
  return { entries: [...byKey.values()], replaced };
}

/// The list of deleted names `a` with the names of `b` it lacks.
function joinDeleted(a, b) {
  const lines = (data) =>
    new TextDecoder()
      .decode(data)
      .split('\n')
      .map((line) => line.trim())
      .filter(Boolean);
  const out = lines(a);
  const keys = new Set(out.map(dirKey));
  for (const line of lines(b)) {
    if (!keys.has(dirKey(line))) {
      keys.add(dirKey(line));
      out.push(line);
    }
  }
  return new TextEncoder().encode(`${out.join('\n')}\n`);
}

function sameBytes(a, b) {
  return a.length === b.length && a.every((byte, i) => byte === b[i]);
}

/// Where each directory of an import (`dirs`, readExport's) goes on a
/// page whose directories' drives are `mounted` ([{drive, url}], in drive
/// order): [{url, drive, to}], `to` the address of the drive's directory,
/// or drive and `to` undefined where none is left for it. A directory
/// goes to the drive of the same address; the others go, in order, to
/// the drives that no directory of the import has the address of, and
/// `mismatch` says which, for the page to ask: null when all addresses
/// match. A directory left without a drive keeps its own address.
export function dirTargets(dirs, mounted) {
  const used = new Set(dirs.map((dir) => dir.url));
  const free = mounted.filter((drive) => !used.has(drive.url));
  const moved = [];
  const targets = dirs.map((dir) => {
    const same = mounted.find((drive) => drive.url === dir.url);
    if (same) {
      return { url: dir.url, drive: same.drive, to: same.url };
    }
    const other = free.shift();
    if (other) {
      moved.push(`the changes to ${dir.url} would go to ${other.url}`);
      return { url: dir.url, drive: other.drive, to: other.url };
    }
    return { url: dir.url, drive: undefined, to: undefined };
  });
  return { targets, mismatch: moved.length ? moved.join(', ') : null };
}

/// What restoring a directory's drive keeps of its changes (`entries`,
/// [{name, data, time}]): the server's files that changed come back, and
/// so do those deleted or renamed, as the list of deleted names goes;
/// with `made`, the files and folders made there go too. `serverKeys` is
/// a Set of the keys of the server's files (dirdrive.js serverStamps,
/// which folds case as toLowerCase does). A folder the server has, which
/// a file changed in it puts among the changes, isn't one the game made:
/// it is dropped with `made` without being named, and kept without.
/// Returns {keep, back, made}: the entries kept, and the paths of those
/// dropped, put back from the server or deleted.
export function planDirRestore(entries, serverKeys, made) {
  const serverFolders = new Set();
  for (const key of serverKeys) {
    const parts = key.split('/');
    for (let depth = 1; depth < parts.length; depth++) {
      serverFolders.add(parts.slice(0, depth).join('/'));
    }
  }
  const keep = [];
  const back = [];
  const gone = [];
  for (const entry of entries) {
    const key = dirNames(entry.name).join('/').toLowerCase();
    if (dirKey(entry.name) === dirKey(DELETED_NAME) || (entry.data && serverKeys.has(key))) {
      back.push(entry.name);
    } else if (!entry.data && serverFolders.has(key)) {
      if (!made) {
        keep.push(entry);
      }
    } else if (made) {
      gone.push(entry.name);
    } else {
      keep.push(entry);
    }
  }
  return { keep, back, made: gone };
}

/// Whether `entry` is an entry of the copy record: [size, time, date,
/// crc] and the path in the archive, as zipcopy.js keeps them.
function recordEntry(entry) {
  return (
    Array.isArray(entry) &&
    (entry.length === 4 || (entry.length === 5 && typeof entry[4] === 'string')) &&
    entry.slice(0, 4).every((value) => Number.isInteger(value) && value >= 0)
  );
}

/// Why the export with the games `theirs` doesn't belong on a C: with the
/// games `ours` ([{name, dir}] each), or null if it does: when both name
/// games, at least one directory on C: has to be the same. An export, or
/// a page, with no games goes anywhere.
export function gamesMismatch(theirs, ours) {
  const dirs = (games) => (Array.isArray(games) ? games : []).filter((game) => game && typeof game.dir === 'string');
  const a = dirs(theirs);
  const b = dirs(ours);
  if (!a.length || !b.length) {
    return null;
  }
  const mine = new Set(b.map((game) => dosUpper(game.dir)));
  if (a.some((game) => mine.has(dosUpper(game.dir)))) {
    return null;
  }
  const list = (games) => games.map((game) => `C:\\${game.dir} (${game.name})`).join(', ');
  return `these saves are for ${list(a)}, and this page has ${list(b)}`;
}

/// Whether C: has the file `file` of an import (readExport) as it is.
/// `stampOf(path)` gives the [size, time, date] of the file on C:, or
/// nothing, and `dataOf(path)` its contents.
function isOnC(file, stampOf, dataOf) {
  const stamp = stampOf(file.path);
  if (!stamp || stamp[0] !== file.data.length || stamp[1] !== file.time || stamp[2] !== file.date) {
    return false;
  }
  const data = dataOf(file.path);
  return Boolean(data) && sameBytes(data, file.data);
}

/// The files of an import that replace a file on C: with other contents:
/// their DOS paths. `stampOf` and `dataOf` are as isOnC takes them.
export function replacedBy(files, stampOf, dataOf) {
  return files.filter((file) => stampOf(file.path) && !isOnC(file, stampOf, dataOf)).map((file) => file.path);
}

/// The characters that a DOS name can't have, which a drive's names lose
/// or refuse (src/fat.rs, src/disk.rs).
const NOT_IN_DOS_NAMES = /[^A-Za-z0-9!#$%&'()\-@^_`{}~\u0080-\uffff.]/g;

/// The name `name` as DOS cuts it: at most 8 characters, a dot and 3, in
/// upper case.
function dosCut(name) {
  const parts = name.replace(NOT_IN_DOS_NAMES, '').replace(/\.+$/, '').split('.');
  const extension = parts.length > 1 ? `.${parts.pop().slice(0, 3)}` : '';
  return dosUpper(parts.join('.').slice(0, 8) + extension);
}

/// Whether a file of the name or path `name` is one that DOS runs: a
/// program, a batch file or CONFIG.SYS, as DOS cuts its name.
export function runsInDos(name) {
  const last = dosCut(name.split(/[/\\]/).at(-1));
  return /\.(BAT|COM|EXE|PIF|SCR)$/.test(last) || last === 'CONFIG.SYS';
}

/// The files of an import that DOS runs and that C: doesn't have as they
/// are: their DOS paths as DOS cuts them, those that DOS runs as it
/// starts first. A file whose long name is a program's counts, and has it
/// behind its path, since a program can be started by it. `stampOf` and
/// `dataOf` are as isOnC takes them.
export function addedPrograms(files, stampOf, dataOf) {
  const paths = files
    .filter((file) => (runsInDos(file.path) || runsInDos(file.long)) && !isOnC(file, stampOf, dataOf))
    .map((file) => {
      const path = file.path.split('\\').map(dosCut).join('\\');
      return runsInDos(file.path) ? path : `${path} (${file.long})`;
    });
  const atStart = (path) => path === 'AUTOEXEC.BAT' || path === 'CONFIG.SYS';
  return [...paths.filter(atStart), ...paths.filter((path) => !atStart(path))];
}

/// The files of a directory's changes in an import, `imported`, that DOS
/// runs and that aren't in `current`, the changes its drive has, as they
/// are: their names. They can take the place of the server's.
export function dirPrograms(current, imported) {
  const byKey = new Map(current.map((entry) => [dirKey(entry.name), entry]));
  return imported
    .filter((entry) => {
      const now = byKey.get(dirKey(entry.name))?.data;
      return entry.data && runsInDos(entry.name) && !(now && sameBytes(now, entry.data));
    })
    .map((entry) => entry.name);
}

/// DOS's upper case of `name`: ASCII letters only, as C:'s names are
/// matched (fat.rs). Other characters stay, since toUpperCase would make
/// another DOS name of them.
export function dosUpper(name) {
  return name.replace(/[a-z]/g, (c) => c.toUpperCase());
}

/// The directory on C: of an archive's files ([{path}], DOS paths): the
/// deepest one that holds them all, or null where one is at the top of
/// C:. An archive packed as GAMES\KEEN\... has GAMES\KEEN, so the other
/// games in C:\GAMES aren't its.
export function gameDir(files) {
  let common = null;
  for (const file of files) {
    const parts = dosUpper(file.path).split('\\').slice(0, -1);
    if (!parts.length) {
      return null;
    }
    if (common === null) {
      common = parts;
    } else {
      let same = 0;
      while (same < common.length && same < parts.length && common[same] === parts[same]) {
        same++;
      }
      common = common.slice(0, same);
      if (!common.length) {
        return null;
      }
    }
  }
  return common && common.join('\\');
}

/// What restoring the archives' files deletes from C:. `archives` are
/// the ?zip= archives of the visit, [{files: [{path, size, time,
/// date}]}] with DOS paths; `cFiles` is C: (Machine.c_files). The result
/// is {changed, made, dirs}: the archives' files that differ from the
/// archive's version, which the restart copies again, the files in the
/// archives' directories (gameDir) that no archive has (with `made`),
/// and the directories left empty then, deepest first.
export function planRestore(archives, cFiles, made) {
  const own = new Map();
  const games = archives.map((archive) => gameDir(archive.files)).filter(Boolean);
  const holding = new Set();
  for (const archive of archives) {
    for (const file of archive.files) {
      const path = dosUpper(file.path);
      own.set(path, [file.size, file.time, file.date]);
      const parts = path.split('\\');
      for (let depth = 1; depth < parts.length; depth++) {
        holding.add(parts.slice(0, depth).join('\\'));
      }
    }
  }
  const changed = [];
  const madeFiles = [];
  const dirs = [];
  for (const file of cFiles) {
    const path = dosUpper(file.path);
    const inGame = games.some((dir) => path.startsWith(`${dir}\\`));
    if (file.dir) {
      if (made && inGame && !holding.has(path)) {
        dirs.push(file.path);
      }
    } else if (own.has(path)) {
      const stamp = own.get(path);
      if (stamp[0] !== file.size || stamp[1] !== file.time || stamp[2] !== file.date) {
        changed.push(file.path);
      }
    } else if (made && inGame) {
      madeFiles.push(file.path);
    }
  }
  dirs.sort((a, b) => b.split('\\').length - a.split('\\').length);
  return { changed, made: madeFiles, dirs };
}

/// The games of the archives of a visit, [{name, dir}]: the directory on
/// C: each archive's files went to (gameDir), for those that went to one.
export function gamesOf(archives) {
  return archives.flatMap((archive) => {
    const dir = gameDir(archive.files);
    return dir ? [{ name: archive.name, dir }] : [];
  });
}

// ---------------------------------------------------------------------
// Writing a .zip archive
// ---------------------------------------------------------------------

let crcTable = null;

/// The CRC-32 of `bytes`, as .zip archives give it.
export function crc32(bytes) {
  if (!crcTable) {
    crcTable = new Uint32Array(256);
    for (let n = 0; n < 256; n++) {
      let c = n;
      for (let k = 0; k < 8; k++) {
        c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
      }
      crcTable[n] = c >>> 0;
    }
  }
  let crc = 0xffffffff;
  for (let i = 0; i < bytes.length; i++) {
    crc = crcTable[(crc ^ bytes[i]) & 0xff] ^ (crc >>> 8);
  }
  return (crc ^ 0xffffffff) >>> 0;
}

async function deflate(bytes) {
  // Browsers from before 'deflate-raw' throw on it: the entry is stored.
  try {
    const stream = new Blob([bytes]).stream().pipeThrough(new CompressionStream('deflate-raw'));
    return new Uint8Array(await new Response(stream).arrayBuffer());
  } catch {
    return null;
  }
}

/// A .zip archive of `entries` ([{name, data, time, date}], names with
/// forward slashes), each deflated where that makes it smaller. Names are
/// UTF-8. Throws for what zip.js takes for ZIP64, which it can't read: 65,535
/// entries or more, or the archive's directory at 4 GB or later.
export async function writeZip(entries) {
  if (entries.length >= 0xffff) {
    throw new Error(`an export holds 65,534 files and save states at most, and this one has ${entries.length}`);
  }
  const encoder = new TextEncoder();
  const parts = [];
  const directory = [];
  let offset = 0;
  for (const entry of entries) {
    const name = encoder.encode(entry.name);
    const crc = crc32(entry.data);
    const packed = entry.data.length ? await deflate(entry.data) : null;
    const deflated = packed !== null && packed.length < entry.data.length;
    const body = deflated ? packed : entry.data;
    const method = deflated ? 8 : 0;
    const local = new DataView(new ArrayBuffer(30));
    local.setUint32(0, 0x04034b50, true);
    local.setUint16(4, 20, true);
    local.setUint16(6, 0x800, true);
    local.setUint16(8, method, true);
    local.setUint16(10, entry.time, true);
    local.setUint16(12, entry.date, true);
    local.setUint32(14, crc, true);
    local.setUint32(18, body.length, true);
    local.setUint32(22, entry.data.length, true);
    local.setUint16(26, name.length, true);
    const central = new DataView(new ArrayBuffer(46));
    central.setUint32(0, 0x02014b50, true);
    central.setUint16(4, 20, true);
    central.setUint16(6, 20, true);
    central.setUint16(8, 0x800, true);
    central.setUint16(10, method, true);
    central.setUint16(12, entry.time, true);
    central.setUint16(14, entry.date, true);
    central.setUint32(16, crc, true);
    central.setUint32(20, body.length, true);
    central.setUint32(24, entry.data.length, true);
    central.setUint16(28, name.length, true);
    central.setUint32(42, offset, true);
    parts.push(new Uint8Array(local.buffer), name, body);
    directory.push(new Uint8Array(central.buffer), name);
    offset += 30 + name.length + body.length;
    if (offset >= 0xffffffff) {
      throw new Error('an export holds 4 GB at most');
    }
  }
  const size = directory.reduce((sum, part) => sum + part.length, 0);
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true);
  end.setUint16(8, entries.length, true);
  end.setUint16(10, entries.length, true);
  end.setUint32(12, size, true);
  end.setUint32(16, offset, true);
  const all = [...parts, ...directory, new Uint8Array(end.buffer)];
  const out = new Uint8Array(all.reduce((sum, part) => sum + part.length, 0));
  let at = 0;
  for (const part of all) {
    out.set(part, at);
    at += part.length;
  }
  return out;
}
