// The page's postMessage bridge, for a page that has it in an iframe. The
// page takes messages only from the window that holds the iframe, and
// only from the origins the page address names with ?parent=ORIGIN that
// are the page's own or that the site's owner lists (sources.js). A
// message is an object with `v: 1` and a `type`; a command can carry an
// `id`, which its reply carries back. Events go to the parent at each of
// those origins: the browser hands a message only to the one the parent
// window is at. web/README.md ("Embedding") lists the messages.

/// The version of the messages, `v` in each one.
export const VERSION = 1;

/// The http or https origin that `value` is, such as
/// https://games.example, or null if it is anything else.
export function originOf(value) {
  try {
    const url = new URL(value);
    const written = [url.origin, `${url.origin}/`].includes(value.toLowerCase());
    return /^https?:$/.test(url.protocol) && written && !value.includes('*') ? url.origin : null;
  } catch {
    return null;
  }
}

/// The origins of `values` (?parent=, each an origin such as
/// https://games.example) that are in `allowed`, as {origins, refused}:
/// `refused` has why for each of the others.
export function parentOrigins(values, allowed) {
  const origins = [];
  const refused = [];
  for (const value of values) {
    const origin = originOf(value);
    if (value === '*') {
      refused.push(`?parent=* isn't taken: name the origin of the page that embeds this one`);
    } else if (!origin) {
      refused.push(`?parent=${value} isn't an origin such as https://games.example`);
    } else if (!allowed.includes(origin)) {
      refused.push(`The page at ${origin} can't control this one: its site's owner has to list it (rust-dos-parents in index.html)`);
    } else if (!origins.includes(origin)) {
      origins.push(origin);
    }
  }
  return { origins, refused };
}

/// A command's result whose `transfer` objects (ArrayBuffers in it) move
/// to the parent with the reply, rather than being copied, and are gone
/// from the page then.
export class Transfer {
  constructor(result, transfer) {
    this.result = result;
    this.transfer = transfer;
  }
}

/// The bridge between the page and the window that holds it (`parent`):
/// `commands` has a function for each command, by type, which gets the
/// message and returns the reply's `result` (or a promise of it), or
/// throws an Error whose message the reply's `error` carries.
export class Bridge {
  constructor(parent, origins, commands) {
    this.parent = parent;
    this.origins = origins;
    this.commands = commands;
  }

  /// Whether the page has a parent to talk to.
  get open() {
    return Boolean(this.parent) && this.origins.length > 0;
  }

  /// Take a `message` event. Returns a promise of the reply it sent, or
  /// null for a message it ignored: one from another window or origin,
  /// or one that isn't an object with a `v`.
  handle(event) {
    if (!this.open || event.source !== this.parent || !this.origins.includes(event.origin)) {
      return null;
    }
    const message = event.data;
    if (!message || typeof message !== 'object' || !('v' in message)) {
      return null;
    }
    const answer = (reply, transfer = []) => {
      const out = {
        v: VERSION,
        type: 'reply',
        id: message.id ?? null,
        command: typeof message.type === 'string' ? message.type : null,
        ...reply,
      };
      this.parent.postMessage(out, event.origin, transfer);
      return out;
    };
    if (message.v !== VERSION) {
      return Promise.resolve(answer({ ok: false, error: `messages of version ${message.v} aren't taken; this page takes version ${VERSION}` }));
    }
    const command = typeof message.type === 'string' && Object.hasOwn(this.commands, message.type) ? this.commands[message.type] : null;
    if (!command) {
      const named = typeof message.type === 'string' ? JSON.stringify(message.type) : 'a message without a string type';
      return Promise.resolve(answer({ ok: false, error: `${named} isn't a command` }));
    }
    return Promise.resolve()
      .then(() => command(message))
      .then(
        (result) =>
          result instanceof Transfer
            ? answer({ ok: true, result: result.result }, result.transfer)
            : answer({ ok: true, result: result ?? null }),
        (error) => answer({ ok: false, error: error?.message ?? String(error) }),
      );
  }

  /// Tell the parent about an event: {v, type, ...fields}.
  emit(type, fields = {}) {
    if (!this.open) {
      return;
    }
    const message = { ...fields, v: VERSION, type };
    for (const origin of this.origins) {
      this.parent.postMessage(message, origin);
    }
  }
}
