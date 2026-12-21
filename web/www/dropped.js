// Archives dropped on the page, or picked with Add files, that the
// machine restarts with. Such an archive is used as a ?zip= archive is,
// and its settings, like a ?zip= archive's, need the machine made again.
// The page keeps the archive in the browser's storage (storage.js) for the
// visit, which is the browser tab's session: the restart, and every later
// reload of the tab, use it as they would use a ?zip= that the address
// names. A visit in a new tab starts without it.

const VISIT_KEY = 'rust-dos.visit';

/// The visit's id, kept in `session` (sessionStorage), which survives the
/// tab's reloads and goes when the tab closes. Null where the browser
/// gives the page no session storage.
export function visitId(session) {
  try {
    let id = session.getItem(VISIT_KEY);
    if (!id) {
      id = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
      session.setItem(VISIT_KEY, id);
    }
    return id;
  } catch {
    return null;
  }
}

/// The archives that the stored record `record` ({visit, archives}) keeps
/// for the visit `visit`: [{name, file}], none if the record is another
/// visit's (`stale` true: an earlier tab's, which nothing uses again).
export function archivesFor(record, visit) {
  if (!record) {
    return { archives: [], stale: false };
  }
  if (visit === null || record.visit !== visit || !Array.isArray(record.archives)) {
    return { archives: [], stale: true };
  }
  return { archives: record.archives, stale: false };
}
