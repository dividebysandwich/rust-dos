import assert from 'node:assert/strict';
import test from 'node:test';

import { assignDrives, bytesOfText, dirLabel, downloadNow, drivesNamedIn, fileUrl, parseDirParam } from '../www/dirdrive.js';

const page = 'https://example.com/dos/?dir=games/PQ3';

test('a ?dir= value is a directory address, with a drive if it names one', () => {
  assert.deepEqual(parseDirParam('games/PQ3', page), { drive: undefined, url: 'https://example.com/dos/games/PQ3/' });
  assert.deepEqual(parseDirParam('games/PQ3/', page), { drive: undefined, url: 'https://example.com/dos/games/PQ3/' });
  assert.deepEqual(parseDirParam('e:games/PQ3/', page), { drive: 4, url: 'https://example.com/dos/games/PQ3/' });
  assert.deepEqual(parseDirParam('/pub/Keen 4', page), { drive: undefined, url: 'https://example.com/pub/Keen%204/' });
  // Another site's address isn't a drive letter.
  assert.deepEqual(parseDirParam('https://cdn.example.net/g/?x=1', page), { drive: undefined, url: 'https://cdn.example.net/g/' });
  assert.deepEqual(parseDirParam('D:https://cdn.example.net/g', page), { drive: 3, url: 'https://cdn.example.net/g/' });
});

test("a file's address has each name of its path encoded", () => {
  const dir = 'https://example.com/dos/games/PQ3/';
  assert.equal(fileUrl(dir, 'Read me #1.txt'), 'https://example.com/dos/games/PQ3/Read%20me%20%231.txt');
  assert.equal(fileUrl(dir, 'Saves/100%.sav'), 'https://example.com/dos/games/PQ3/Saves/100%25.sav');
  assert.equal(fileUrl(dir, '../../secret'), 'https://example.com/dos/games/PQ3/secret');
});

test("the label is the directory's name in DOS's 11 characters", () => {
  assert.equal(dirLabel('https://example.com/dos/games/PQ3/'), 'PQ3');
  assert.equal(dirLabel('https://example.com/dos/Police%20Quest%203/'), 'POLICE QUES');
  assert.equal(dirLabel('https://example.com/'), '');
});

test('drives go to the named letters, then the free ones from D:', () => {
  const taken = new Set([2, 25]);
  assert.deepEqual(assignDrives([{}, { drive: 3 }, {}], taken), [4, 3, 5]);
  assert.deepEqual(assignDrives([{}, {}], new Set([2, 3, 4])), [5, 6]);
  const many = Array.from({ length: 23 }, () => ({}));
  assert.equal(assignDrives(many, taken)[22], undefined, 'D: to Y: are 22 letters');
});

test('x-user-defined text gives back the bytes', () => {
  const bytes = [0x00, 0x41, 0x7f, 0x80, 0xff];
  const text = String.fromCharCode(...bytes.map((b) => (b < 0x80 ? b : 0xf700 + b)));
  assert.deepEqual([...bytesOfText(text)], bytes);
});

/// A stand-in for the page's synchronous download from a server that
/// holds `file` (bytes), and sends parts of it if `ranges`: the text is
/// decoded as a browser decodes it, with a byte order mark winning over
/// x-user-defined.
function server(file, ranges = true) {
  const asked = [];
  const decode = (bytes) => {
    for (const [mark, label] of [[[0xef, 0xbb, 0xbf], 'utf-8'], [[0xff, 0xfe], 'utf-16le'], [[0xfe, 0xff], 'utf-16be']]) {
      if (mark.every((b, i) => bytes[i] === b)) {
        return new TextDecoder(label).decode(bytes);
      }
    }
    return String.fromCharCode(...[...bytes].map((b) => (b < 0x80 ? b : 0xf700 + b)));
  };
  const request = (url, range) => {
    asked.push(range ?? 'all');
    const part = ranges && range && /^bytes=(\d+)-(\d*)$/.exec(range);
    if (!part) {
      return { status: 200, statusText: 'OK', text: decode(file), range: null };
    }
    const from = Number(part[1]);
    const to = part[2] === '' ? file.length - 1 : Number(part[2]);
    const text = decode(file.subarray(from, to + 1));
    return { status: 206, statusText: 'Partial Content', text, range: `bytes ${from}-${to}/${file.length}` };
  };
  return { request, asked };
}

test('a file downloads as it is, in one request', () => {
  const file = new Uint8Array([0x4d, 0x5a, 0x90, 0x00, 0xff]);
  const { request, asked } = server(file);
  const warnings = [];
  assert.deepEqual(downloadNow('x', 5, (w) => warnings.push(w), request), file);
  assert.deepEqual(asked, ['all']);
  assert.deepEqual(warnings, []);
});

test('a file that starts with a byte order mark comes back byte for byte', () => {
  for (const start of [[0xef, 0xbb, 0xbf], [0xff, 0xfe], [0xfe, 0xff], [0xff, 0xfe, 0xff, 0xfe]]) {
    const file = new Uint8Array([...start, 0x41, 0xd8, 0x00, 0x9a, 0x42]);
    const { request } = server(file);
    const warnings = [];
    assert.deepEqual([...downloadNow('x', file.length, (w) => warnings.push(w), request)], [...file], `${start}`);
    assert.deepEqual(warnings, []);
  }
});

test('a file that changed since the index comes back whole', () => {
  const file = new Uint8Array([1, 2, 3, 4]);
  assert.deepEqual(downloadNow('x', 2, () => {}, server(file).request), file);
  const warnings = [];
  assert.deepEqual(downloadNow('x', 2, (w) => warnings.push(w), server(file, false).request), file);
  assert.match(warnings[0], /4 bytes where the index says 2/);
});

test('a marked file from a server without parts of files is refused, not changed', () => {
  const file = new Uint8Array([0xff, 0xfe, 0x00, 0xd8, 0x41]);
  const warnings = [];
  assert.equal(downloadNow('x', file.length, (w) => warnings.push(w), server(file, false).request), null);
  assert.match(warnings[0], /byte order mark/);
});

test("the letters an archive's [drives] names are kept from ?dir=", () => {
  const conf = '[sound]\nD=1\n[drives]\nd=CD/GAME.CUE\nF: = DISK.IMG\n# G=old\n2=HDD.IMG\n[autoexec]\nE=x\n';
  assert.deepEqual([...drivesNamedIn(conf)].sort(), [3, 5]);
  assert.deepEqual(assignDrives([{}, {}], new Set([2, 25, ...drivesNamedIn(conf)])), [4, 6]);
});
