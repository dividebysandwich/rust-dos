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
// before it would move it: "Readme first.txt", README~1.TXT, would
// become README~2.TXT once "Readme again.txt" took README~1.TXT. So a
// long name that the record has in a directory keeps the DOS name it got
// there (stableDosPaths), and a new one takes a `~N` name that no other
// long name in the record has in that directory.

/// The DOS paths on C: of an archive's files: `named[i]` is the DOS path
/// that Machine.dos_paths gives `paths[i]`, the file's path in the
/// archive, and `record` is the record of earlier copies (planZipCopy).
/// Below the archive's own directory, which keeps the name that
/// Machine.dos_paths gives it, a file or directory whose long name the
/// record has in the same DOS directory (in any case) keeps the DOS name
/// it has there. Any other takes its name in `named`, unless that is a
/// `~N` name that the record or another file of this archive gives
/// another long name in that directory; then it takes the first `~N`
/// name free there. A name that is 8.3 already is its own, so a second
/// archive whose directory has the same DOS name puts its files with
/// such names over the first one's, as a patch does.
///
/// Entries saved before the record kept archive paths have none, so they
/// hold no names: the files they stand for keep the names that `named`
/// gives them.
export function stableDosPaths(paths, named, record) {
  // For each DOS directory, the DOS name of each long name in it and
  // the other way round, uppercased: `aliasOf` by "directory\0long
  // name", `ownerOf` by DOS path.
  const aliasOf = new Map();
  const ownerOf = new Map();
  const claim = (dir, long, dos) => {
    aliasOf.set(`${dir}\0${long}`, dos);
    ownerOf.set(inDir(dir, dos), long);
  };
  for (const [path, entry] of Object.entries(record)) {
    const long = entry[4];
    if (typeof long !== 'string') {
      continue;
    }
    const longParts = split(long.toUpperCase());
    const dosParts = split(path.toUpperCase());
    if (longParts.length !== dosParts.length) {
      continue;
    }
    let dir = '';
    longParts.forEach((part, depth) => {
      claim(dir, part, dosParts[depth]);
      dir = inDir(dir, dosParts[depth]);
    });
  }
  return paths.map((path, i) => {
    const longParts = split(path.toUpperCase());
    const given = split(named[i].toUpperCase());
    let dir = '';
    longParts.forEach((long, depth) => {
      let dos = depth > 0 ? aliasOf.get(`${dir}\0${long}`) : given[0];
      if (dos === undefined) {
        dos = given[depth];
        const held = (name) => ownerOf.has(inDir(dir, name)) && ownerOf.get(inDir(dir, name)) !== long;
        for (let n = 1; dos !== long && held(dos); n++) {
          dos = numbered(given[depth], n);
        }
      }
      claim(dir, long, dos);
      dir = inDir(dir, dos);
    });
    return dir;
  });
}

function inDir(dir, name) {
  return dir ? `${dir}\\${name}` : name;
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
/// it too; if it has no archive path, it gets the file's.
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
      if (last && typeof last[4] !== 'string') {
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
