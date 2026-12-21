import assert from 'node:assert/strict';
import test from 'node:test';

import { assignDrives, bytesOfText, dirLabel, fileUrl, parseDirParam } from '../www/dirdrive.js';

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
