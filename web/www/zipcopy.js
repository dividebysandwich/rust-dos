// Which files of a ?zip= archive the page copies to C: on a visit. The
// page keeps a record, beside C:, of each file a ?zip= copy put there:
// its DOS path, and the size, time and date it got and the CRC-32 of its
// contents as the archive gave them. A file on C: that no longer has that
// size, time and date was changed by the game or the user, and is left as
// it is, so a game's settings survive the next visit. One record serves
// all archives, so a second ?zip= that patches the first one's files, or
// an archive moved to a new address, still replaces files nobody changed.

/// Sort the archive's files, [{path, size, time, date, crc}] with `path`
/// the DOS path on C:, by what to do with each:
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
/// `record` is the record, {path: [size, time, date, crc]}; `stampOf(path)`
/// gives the [size, time, date] of the file on C:, or nothing. `entries`
/// in the result are the record's new entries, [path, entry], for the
/// files copied or the same. A kept file's entry stays as it was, which
/// its file on C: no longer matches, so later visits keep it too.
export function planZipCopy(files, record, stampOf, first = Object.keys(record).length === 0) {
  const copy = [];
  const same = [];
  const kept = [];
  const entries = [];
  files.forEach((file, i) => {
    const archive = [file.size, file.time, file.date, file.crc];
    const stamp = stampOf(file.path);
    const last = record[file.path];
    if (first || !stamp) {
      copy.push(i);
    } else if (last && equal(stamp, last.slice(0, 3))) {
      (equal(last, archive) ? same : copy).push(i);
    } else if (equal(stamp, archive.slice(0, 3))) {
      same.push(i);
    } else {
      kept.push(i);
      return;
    }
    entries.push([file.path, archive]);
  });
  return { copy, same, kept, entries };
}

function equal(a, b) {
  return a.length === b.length && Array.prototype.every.call(a, (value, i) => value === b[i]);
}
