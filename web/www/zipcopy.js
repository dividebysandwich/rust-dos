// Which files of a ?zip= archive the page copies to C: on a visit. The
// page keeps a record, beside C:, of each file a ?zip= copy put there:
// its DOS path, and the size, time and date it got, the CRC-32 of its
// contents as the archive gave them and its path in the archive. A file
// on C: that no longer has that size, time and date was changed by the
// game or the user, and is left as it is, so a game's settings survive
// the next visit. One record serves all archives, so a second ?zip= that
// patches the first one's files, or an archive moved to a new address,
// still replaces files nobody changed.
//
// C: has 8.3 names only. A long name in an archive gets a `~N` name
// numbered among its directory's names in that archive
// (Machine.dos_paths), so a newer archive that adds a name sorting
// before it moves it: "Readme first.txt", README~1.TXT, becomes
// README~2.TXT once "Readme again.txt" takes README~1.TXT. For a file
// nobody changed that is fine: it is copied again under its new name,
// and C: has the names a first copy would give, which a page's ?run=
// and an archive's rust-dos.conf go by. A file that was changed keeps
// its name and its changes (stableDosPaths), and the file that would
// take its name gets another.

/// The DOS paths on C: of an archive's files, [{long, named, size, time,
/// date}]: `long` is the file's path in the archive and `named` the DOS
/// path that Machine.dos_paths gives it. `record` and `stampOf` are
/// planZipCopy's.
///
/// Each file takes its name in `named`, except where the record has a file
/// at a DOS path that was changed on C: since that copy (and isn't this
/// archive's version of the file named for that path, as dropping the
/// archive on the page leaves it). That file and the directories on its way
/// keep their DOS names, if this archive still has the file, and a file or
/// directory of another archive path that `named` puts there takes the
/// first `~N` name in its directory that no other file of the archive
/// takes, the record doesn't have and C: doesn't hold. The archive's own
/// directory always keeps the name in `named`, and so does a name that is
/// 8.3 already.
///
/// Entries saved before the record kept archive paths have none, so they
/// keep no names.
export function stableDosPaths(files, record, stampOf) {
  const longs = files.map((file) => split(file.long));
  const given = files.map((file) => split(file.named.toUpperCase()));
  if (longs.some((parts, i) => parts.length !== given[i].length || !parts.length)) {
    return files.map((file) => file.named);
  }
  const givenAt = new Map(given.map((parts, i) => [parts.join('\\'), i]));
  // Long names are matched in any case, as DOS matches names. The record's
  // DOS paths of files and directories, with the long name each one's
  // last part stands for, or '' where its entry has no archive path.
  const recordedBy = new Map();
  for (const withLong of [false, true]) {
    for (const [path, entry] of Object.entries(record)) {
      const dosParts = split(path.toUpperCase());
      const longParts = typeof entry[4] === 'string' ? split(entry[4].toUpperCase()) : [];
      if ((longParts.length === dosParts.length) !== withLong) {
        continue;
      }
      for (let depth = 1; depth < dosParts.length; depth++) {
        recordedBy.set(dosParts.slice(0, depth + 1).join('\\'), withLong ? longParts[depth] : '');
      }
    }
  }
  // The names that changed files keep: by "DOS directory\0long name", and
  // the long names that hold them, by DOS path.
  const pins = new Map();
  const heldBy = new Map();
  for (const [path, entry] of Object.entries(record)) {
    const long = entry[4];
    const dosParts = split(path.toUpperCase());
    const longParts = typeof long === 'string' ? split(long.toUpperCase()) : [];
    if (longParts.length !== dosParts.length || longParts.length < 2) {
      continue;
    }
    const stamp = stampOf(path);
    if (!stamp || equal(stamp, entry.slice(0, 3))) {
      continue;
    }
    const at = givenAt.get(dosParts.join('\\'));
    if (at !== undefined && equal(stamp, [files[at].size, files[at].time, files[at].date])) {
      continue;
    }
    let dir = dosParts[0];
    for (let depth = 1; depth < dosParts.length; depth++) {
      pins.set(`${dir}\0${longParts[depth]}`, dosParts[depth]);
      heldBy.set(`${dir}\\${dosParts[depth]}`, longParts[depth]);
      dir = `${dir}\\${dosParts[depth]}`;
    }
  }
  // Name each depth of the archive's directory tree in turn, by the
  // directory its parents went to.
  const result = given.map((parts) => [parts[0]]);
  const deepest = Math.max(...longs.map((parts) => parts.length));
  for (let depth = 1; depth < deepest; depth++) {
    // The files in each DOS directory, by the long name at this depth.
    const dirs = new Map();
    longs.forEach((parts, i) => {
      if (parts.length > depth) {
        const dir = result[i].join('\\');
        if (!dirs.has(dir)) {
          dirs.set(dir, new Map());
        }
        const names = dirs.get(dir);
        if (!names.has(parts[depth])) {
          names.set(parts[depth], []);
        }
        names.get(parts[depth]).push(i);
      }
    });
    for (const [dir, names] of dirs) {
      const taken = new Set();
      const givenOf = (long) => given[names.get(long)[0]][depth];
      const assign = (long, name) => {
        taken.add(name);
        for (const i of names.get(long)) {
          result[i].push(name);
        }
        names.delete(long);
      };
      // 8.3 names first, then the names changed files keep, then the rest.
      for (const long of [...names.keys()]) {
        if (givenOf(long) === long.toUpperCase() && !taken.has(givenOf(long))) {
          assign(long, givenOf(long));
        }
      }
      for (const long of [...names.keys()]) {
        const pin = pins.get(`${dir}\0${long.toUpperCase()}`);
        if (pin !== undefined && !taken.has(pin)) {
          assign(long, pin);
        }
      }
      const waiting = new Set([...names.keys()].map(givenOf));
      for (const long of [...names.keys()]) {
        const name = givenOf(long);
        const upper = long.toUpperCase();
        waiting.delete(name);
        const held = (candidate) => {
          const owner = heldBy.get(`${dir}\\${candidate}`);
          return taken.has(candidate) || (owner !== undefined && owner !== upper);
        };
        const mine = (candidate) => recordedBy.get(`${dir}\\${candidate}`) === upper;
        const used = (candidate) => {
          const path = `${dir}\\${candidate}`;
          return (
            held(candidate) ||
            waiting.has(candidate) ||
            (!mine(candidate) && (recordedBy.has(path) || stampOf(path)))
          );
        };
        let dos = name;
        if (held(dos)) {
          // Where an earlier visit moved it, if that is free, so each
          // visit puts it in the same place.
          const before = [...recordedBy.keys()].find(
            (path) => path.startsWith(`${dir}\\`) && !path.slice(dir.length + 1).includes('\\') && mine(path.slice(dir.length + 1)),
          );
          dos = before && !used(before.slice(dir.length + 1)) ? before.slice(dir.length + 1) : dos;
          for (let n = 1; used(dos); n++) {
            dos = numbered(name, n);
          }
        }
        assign(long, dos);
      }
    }
  }
  return result.map((parts) => parts.join('\\'));
}

/// The parts of a path, split at / and \, as Machine.dos_paths takes
/// them.
function split(path) {
  return path.split(/[/\\]/).filter((part) => part && part !== '.' && part !== '..');
}

/// The 8.3 name `name` gets with the number `n`: what comes before its
/// `~` (or its first six characters), cut so the name stays 8.3, then
/// `~n` and its extension.
function numbered(name, n) {
  const dot = name.lastIndexOf('.');
  const stem = dot > 0 ? name.slice(0, dot) : name;
  const ext = dot > 0 ? name.slice(dot) : '';
  const tilde = stem.lastIndexOf('~');
  const start = (tilde > 0 ? stem.slice(0, tilde) : stem).slice(0, 6);
  const suffix = `~${n}`;
  return start.slice(0, 8 - suffix.length) + suffix + ext;
}

/// Sort the archive's files, [{path, long, size, time, date, crc}] with
/// `path` the DOS path on C: and `long` the path in the archive, by what
/// to do with each:
///
/// - `copy`: C: doesn't have it, it is as the last copy left it and the
///   archive has another version, or `first` (C: had no record when the
///   page loaded: it is new, or was filled before records were kept),
///   when every file is copied as it always was;
/// - `same`: it is as the last copy left it, and that was this version,
///   or it has the archive's size, time and date already, so there is
///   nothing to write;
/// - `kept`: changed on C: since the last copy, or not put there by one:
///   left alone.
///
/// `record` is the record, {path: [size, time, date, crc, long]}; entries
/// saved before the record kept archive paths have no `long`.
/// `stampOf(path)` gives the [size, time, date] of the file on C:, or
/// nothing. `entries` in the result are the record's new entries, [path,
/// entry], for the files copied or the same. A kept file's entry stays as
/// it was, which its file on C: no longer matches, so later visits keep
/// it too. One with no archive path gets the file's if the archive's
/// CRC-32 is the one it has, which a file the names moved to doesn't.
export function planZipCopy(files, record, stampOf, first = Object.keys(record).length === 0) {
  const copy = [];
  const same = [];
  const kept = [];
  const entries = [];
  files.forEach((file, i) => {
    const archive = [file.size, file.time, file.date, file.crc, file.long];
    const stamp = stampOf(file.path);
    const last = record[file.path];
    if (first || !stamp) {
      copy.push(i);
    } else if (last && equal(stamp, last.slice(0, 3))) {
      (equal(last.slice(0, 4), archive.slice(0, 4)) ? same : copy).push(i);
    } else if (equal(stamp, archive.slice(0, 3))) {
      same.push(i);
    } else {
      kept.push(i);
      if (last && typeof last[4] !== 'string' && last[3] === file.crc) {
        entries.push([file.path, [...last.slice(0, 4), file.long]]);
      }
      return;
    }
    entries.push([file.path, archive]);
  });
  return { copy, same, kept, entries };
}

function equal(a, b) {
  return a.length === b.length && Array.prototype.every.call(a, (value, i) => value === b[i]);
}
