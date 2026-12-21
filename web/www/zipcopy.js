// Which files of a ?zip= archive the page copies to C: on a visit. The
// page keeps a record for each archive's address of the files it put on
// C: from there, with the size, time and date each was given. A file on
// C: that no longer has them was changed by the game or the user, and is
// left as it is, so a game's settings survive the next visit.

/// Sort the archive's files, [{path, size, time, date}] with `path` the
/// DOS path on C:, by what to do with each: `copy` (missing on C:, or as
/// the last copy left it), `same` (C: has the archive's own size, time
/// and date for it already, so there is nothing to write) and `kept`
/// (changed on C: since: left alone). `record` is the record of the last
/// copy from this address ({path: [size, time, date]}, empty for none),
/// `stampOf(path)` the [size, time, date] of the file on C:, or nothing.
/// `record` in the result is the new record: the files C: now has the
/// archive's versions of.
export function planZipCopy(files, record, stampOf) {
  const copy = [];
  const same = [];
  const kept = [];
  const next = {};
  files.forEach((file, i) => {
    const archive = [file.size, file.time, file.date];
    const stamp = stampOf(file.path);
    if (stamp && sameStamp(stamp, archive)) {
      same.push(i);
    } else if (!stamp || sameStamp(stamp, record[file.path])) {
      copy.push(i);
    } else {
      kept.push(i);
      return;
    }
    next[file.path] = archive;
  });
  return { copy, same, kept, record: next };
}

function sameStamp(a, b) {
  return !!a && !!b && a.length === 3 && b.length === 3 && a.every((value, i) => value === b[i]);
}
