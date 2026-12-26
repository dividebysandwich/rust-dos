// Whose games and commands a visit brings. Anyone can write a link to this
// page, and what the link names runs on the machine, so the page tells
// apart what is the site's own from what came from elsewhere:
//
// - A game, configuration or directory (?zip=, ?conf=, ?dir=) is the
//   site's own if it comes from the page's origin, or from one that the
//   site's owner lists in index.html:
//     <meta name="rust-dos-sources" content="https://cdn.example">
//   A visit with any other gets a C: of its own (`foreignDatabase`), none
//   of the site's own files beside it, and waits for Start.
// - Commands in the address (?run=, ?launch.game=) and those of a ?conf=
//   run at once if the player came from a page of the site, or from an origin
//   that the owner lists for pages that may control this one:
//     <meta name="rust-dos-parents" content="https://games.example">
//   Otherwise the page shows them and waits for Start.
//
// web/README.md ("Games from other sites") tells owners and players.

import { originOf } from './bridge.js';

/// The origins in the <meta name=`name`> tags of `document`, separated by
/// spaces or commas: {origins, refused}, `refused` a message for each word
/// that isn't an origin.
export function listedOrigins(document, name) {
  const origins = [];
  const refused = [];
  for (const meta of document.querySelectorAll(`meta[name="${name}"]`)) {
    for (const word of (meta.content ?? '').split(/[\s,]+/).filter(Boolean)) {
      const origin = originOf(word);
      if (origin) {
        origins.push(origin);
      } else {
        refused.push(`${name} in index.html: ${word} isn't an origin such as https://games.example`);
      }
    }
  }
  return { origins, refused };
}

/// An address for a file whose real one the browser doesn't tell, such as
/// one that the site sent on to somewhere that didn't answer.
export const UNKNOWN = 'unknown:';

/// The origins among those of `urls` that are neither `own`, the page's
/// origin, nor `listed`, in order of the alphabet. An address without an
/// origin (data:, UNKNOWN) is "null", which no list can have. A blob: is
/// the page's that made it, and only pages of the site can hand one here.
export function foreignOrigins(urls, own, listed) {
  const foreign = new Set();
  for (const url of urls) {
    const { protocol, origin } = new URL(url);
    const from = /^(https?|blob):$/.test(protocol) ? origin : 'null';
    if (from === 'null' || (from !== own && !listed.includes(from))) {
      foreign.add(from);
    }
  }
  return [...foreign].sort();
}

/// The database that keeps C: for games from `origins`, their disk `name`
/// (?disk=) or the one without a name (null). Null, which keeps nothing,
/// where an origin has no name to keep it by.
export function foreignDatabase(origins, name) {
  const disk = name === null ? '' : ` disk ${name}`;
  return origins.includes('null') ? null : `rust-dos.from.${origins.join(' ')}${disk}`;
}

/// `origins` for the player: their hosts, or that one isn't known.
export function originNames(origins) {
  return origins.map((origin) => (origin === 'null' ? 'an unknown place' : origin.replace(/^https?:\/\//, ''))).join(' and ');
}

/// Whether the player came from a page at `own`, the page's origin, or one
/// of `trusted`. `ancestors` are the origins of the pages around this one
/// (pagesAround), and `referrer` the page that led here. A visit that says
/// nothing about where it came from didn't: any site can have its links
/// leave that out.
export function arrivedFromSite({ ancestors, referrer }, own, trusted) {
  const from = [...ancestors, referrer].filter(Boolean).map((url) => {
    try {
      return new URL(url).origin;
    } catch {
      return 'null';
    }
  });
  return from.length > 0 && from.every((origin) => origin === own || trusted.includes(origin));
}

/// The origins of all the pages around the page in `window`, from the
/// inside out. A browser that doesn't tell them (Firefox) leaves the
/// referrer to go by, which names the page right around this one, so
/// "null" stands for the ones further out.
export function pagesAround(window) {
  const { ancestorOrigins } = window.location;
  if (ancestorOrigins) {
    return Array.from(ancestorOrigins);
  }
  return window.parent !== window && window.parent !== window.top ? ['null'] : [];
}
