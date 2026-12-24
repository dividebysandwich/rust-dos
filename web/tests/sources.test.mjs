import assert from 'node:assert/strict';
import test from 'node:test';

import { UNKNOWN, arrivedFromSite, foreignDatabase, foreignOrigins, listedOrigins, originNames, pagesAround } from '../www/sources.js';

const OWN = 'https://dos.example';
const CDN = 'https://cdn.example';
const OTHER = 'https://other.example';

/// A document whose <meta> tags of any name have the contents `contents`.
const page = (...contents) => ({ querySelectorAll: () => contents.map((content) => ({ content })) });

test("the owner's list takes origins, and says which words aren't", () => {
  const { origins, refused } = listedOrigins(page(`${CDN}, http://localhost:8001`, ' https://b.example/ '), 'rust-dos-sources');
  assert.deepEqual(origins, [CDN, 'http://localhost:8001', 'https://b.example']);
  assert.deepEqual(refused, []);
  const bad = ['*', 'null', 'cdn.example', `${CDN}/games`, 'https://*.example', 'data:', 'blob:https://cdn.example', 'file:///C:/games'];
  const wrong = listedOrigins(page(bad.join(' ')), 'rust-dos-sources');
  assert.deepEqual(wrong.origins, []);
  assert.equal(wrong.refused.length, bad.length);
  assert.match(wrong.refused[3], /rust-dos-sources in index\.html: https:\/\/cdn\.example\/games isn't an origin/);
  assert.deepEqual(listedOrigins(page(), 'rust-dos-parents'), { origins: [], refused: [] });
});

test("a file is the site's own by its whole origin, at both ends of a redirect", () => {
  const foreign = (...urls) => foreignOrigins(urls, OWN, [CDN]);
  assert.deepEqual(foreign(`${OWN}/keen.zip`, `${CDN}/pool.zip`), []);
  assert.deepEqual(foreign(`${OWN}/go?to=x`, `${OTHER}/x.zip`), [OTHER], 'sent on from the site');
  assert.deepEqual(foreign(`${OTHER}/x`, `${CDN}/keen.zip`), [OTHER], 'sent on to the site');
  assert.deepEqual(foreign('http://dos.example/a.zip', `${OWN}:8443/a.zip`), ['http://dos.example', `${OWN}:8443`]);
  assert.deepEqual(foreign('data:application/zip;base64,AA'), ['null']);
  assert.deepEqual(foreign(`${OWN}/go`, UNKNOWN), ['null'], 'sent on to a place that failed');
  assert.deepEqual(foreign(`blob:${OWN}/1-2`), [], 'made by a page of the site');
  assert.deepEqual(foreign('blob:null/1-2', `blob:${OTHER}/1-2`), [OTHER, 'null']);
  assert.deepEqual(foreignOrigins(['data:,x'], OWN, ['null']), ['null'], 'no list has it');
});

test('games from other sites get a C: by where they are from', () => {
  const names = [foreignDatabase([OTHER], null), foreignDatabase([OTHER], 'keen'), foreignDatabase([CDN, OTHER], null)];
  assert.equal(names[0], `rust-dos.from.${OTHER}`);
  assert.equal(new Set(names).size, 3);
  assert.equal(foreignDatabase(['null'], 'keen'), null);
  assert.equal(originNames([OTHER, 'http://b.example:81', 'null']), 'other.example and b.example:81 and an unknown place');
});

test('only a visit that says it came from the site did', () => {
  const from = (ancestor, referrer) => arrivedFromSite({ ancestors: [ancestor ?? []].flat(), referrer }, OWN, ['https://games.example']);
  assert.ok(from(undefined, `${OWN}/games.html`));
  assert.ok(from(undefined, 'https://games.example/'));
  assert.ok(from('https://games.example', ''));
  assert.ok(!from(undefined, ''), 'a typed address, or a link that hides where it is');
  assert.ok(!from(undefined, `${OTHER}/`));
  assert.ok(!from(OTHER, `${OWN}/`), "in another site's frame");
  assert.ok(!from('null', `${OWN}/`), 'in a frame without an origin');
  assert.ok(!from([OWN, OTHER], ''), "in the site's own frame in another site's");
  assert.ok(!from(undefined, 'https://dos.example.other.example/'));
});

test('pages further out count, told or not', () => {
  const top = { location: {} };
  top.parent = top.top = top;
  const inner = { location: {}, parent: top, top };
  const deep = { location: {}, parent: inner, top };
  assert.deepEqual([top, inner, deep].map(pagesAround), [[], [], ['null']]);
  assert.deepEqual(pagesAround({ location: { ancestorOrigins: { 0: OWN, 1: OTHER, length: 2 } } }), [OWN, OTHER]);
});
