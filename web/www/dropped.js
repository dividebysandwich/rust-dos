// Archives dropped on the page, or picked with Add files, that the
// machine restarts with. Such an archive is used as a ?zip= archive is,
// and its settings, like a ?zip= archive's, need the machine made again.
// The page keeps the archive in the browser's storage (storage.js) for the
// visit, which is the browser tab's session: the restart, and every later
// reload of the tab at that address, use it as they would use a ?zip=
// that the address names. A visit in a new tab, or at another address,
// starts without it.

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

/// What the stored record `record` ({visit, address, archives, images})
/// keeps for the visit `visit` at the page address `address`: {archives,
/// images, stale}, the archives as [{name, file}] and the disk images
/// dropped with them as [{name, file}]. None if the record is another
/// visit's, an earlier tab's that nothing uses again, or was made at
/// another address, which another ?zip= may name (`stale` true then).
export function archivesFor(record, visit, address) {
  const none = { archives: [], images: [], stale: false };
  if (!record) {
    return none;
  }
  if (visit === null || record.visit !== visit || record.address !== address || !Array.isArray(record.archives)) {
    return { ...none, stale: true };
  }
  return { archives: record.archives, images: Array.isArray(record.images) ? record.images : [], stale: false };
}
