import assert from 'node:assert/strict';
import test from 'node:test';

import {
  DEFAULT_PREFETCH_MB,
  archiveFolderScope,
  assignDrives,
  bytesOfText,
  changedOnServer,
  dirLabel,
  dirRecordKey,
  downloadNow,
  drivesNamedIn,
  eachAtMost,
  fileUrl,
  folderStamps,
  hiddenKeys,
  indexKey,
  parseDirParam,
  prefetchBudget,
  prefetchList,
  requestAllowed,
  serverStamps,
} from '../www/dirdrive.js';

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

test("a directory's changes are kept by its address and the path in lower case", () => {
  assert.equal(dirRecordKey('https://example.com/g/PQ3/', 'saves/game1.sav'), 'dir:https://example.com/g/PQ3/\nsaves/game1.sav');
  assert.equal(indexKey('./Saves\\Game One.SAV'), 'saves/game one.sav');
  assert.equal(indexKey('../PQ3//SIERRA.EXE'), 'pq3/sierra.exe');
});

test("a file changed here whose server copy changed since is told apart", () => {
  const stamps = serverStamps([
    { path: 'GO.BAT', size: 8, time: '1993-05-12T14:30:08' },
    { path: 'Saves/One.sav', size: 10 },
    { path: 'go.bat', size: 99 },
  ]);
  assert.equal(stamps.get('go.bat'), '8 1993-05-12T14:30:08', 'the first of two paths in any case');
  const records = [
    { key: 'go.bat', base: '8 1993-05-12T14:30:08' },
    { key: 'saves/one.sav', base: '9 ' },
    { key: 'new.txt', base: null },
    { key: 'gone.txt', base: '1 ' },
  ];
  assert.deepEqual(changedOnServer(records, stamps), ['saves/one.sav']);
});

test('?prefetch= gives megabytes, all or none', () => {
  const mb = 1024 * 1024;
  assert.equal(prefetchBudget(null), DEFAULT_PREFETCH_MB * mb);
  assert.equal(prefetchBudget(''), DEFAULT_PREFETCH_MB * mb);
  assert.equal(prefetchBudget('0'), 0);
  assert.equal(prefetchBudget('100'), 100 * mb);
  assert.equal(prefetchBudget('0.5'), mb / 2);
  assert.equal(prefetchBudget('ALL'), Infinity);
  assert.equal(prefetchBudget('lots'), DEFAULT_PREFETCH_MB * mb);
  assert.equal(prefetchBudget('-3'), DEFAULT_PREFETCH_MB * mb);
});

test('prefetch takes the smallest files first, as many as the budget holds', () => {
  const files = [
    { path: 'BIG.DAT', size: 5000 },
    { path: 'GAME.EXE', size: 300 },
    { path: 'A.CFG', size: 20 },
    { path: 'B.CFG', size: 20 },
    { path: 'SAVES/ONE.SAV', size: 10 },
    { path: 'BROKEN' },
  ];
  assert.deepEqual(prefetchList(files, Infinity), ['SAVES/ONE.SAV', 'A.CFG', 'B.CFG', 'GAME.EXE', 'BIG.DAT']);
  assert.deepEqual(prefetchList(files, 350), ['SAVES/ONE.SAV', 'A.CFG', 'B.CFG', 'GAME.EXE']);
  assert.deepEqual(prefetchList(files, 49), ['SAVES/ONE.SAV', 'A.CFG']);
  assert.deepEqual(prefetchList(files, 0), []);
  assert.deepEqual(prefetchList(files, Infinity, new Set(['saves/one.sav', 'big.dat'])), ['A.CFG', 'B.CFG', 'GAME.EXE']);
  assert.deepEqual(prefetchList(files, Infinity, new Set(['saves', 'game.exe'])), ['A.CFG', 'B.CFG', 'BIG.DAT']);
});

test("the files and folders the drive's changes hide are those its list of deleted names has", () => {
  const list = new TextEncoder().encode('Read me.txt\nSAVES/Old\n\n');
  assert.deepEqual(hiddenKeys([{ key: 'go.bat', data: new Uint8Array(1) }, { key: '.rust-dos-deleted', data: list }]), ['read me.txt', 'saves/old']);
  assert.deepEqual(hiddenKeys([{ key: 'saves', data: null }]), []);
});

test('prefetch runs at most so many at once, and stops when told', async () => {
  let running = 0;
  let most = 0;
  const done = [];
  await eachAtMost([1, 2, 3, 4, 5, 6, 7], 3, async (n) => {
    running++;
    most = Math.max(most, running);
    await new Promise((resolve) => setTimeout(resolve, 5));
    running--;
    done.push(n);
  });
  assert.equal(most, 3);
  assert.deepEqual(done.sort(), [1, 2, 3, 4, 5, 6, 7]);
  const some = [];
  await eachAtMost([1, 2, 3, 4], 1, async (n) => some.push(n), () => some.length < 2);
  assert.deepEqual(some, [1, 2]);
});

// An archive's folder drive keeps its changes apart from the archive's
// other folders and from other archives, and its files' stamps change
// when the archive's copy of a file does, as a server's index's do.
test('archive folder drives: scope and stamps', () => {
  assert.equal(archiveFolderScope('games/a.zip', 'DATA'), 'games/a.zip#data/');
  // [drives] names the folder in any case.
  assert.equal(archiveFolderScope('games/a.zip', 'Data'), archiveFolderScope('games/a.zip', 'DATA'));
  assert.equal(archiveFolderScope('games/a.zip', ''), 'games/a.zip#');
  assert.notEqual(archiveFolderScope('games/a.zip', 'DATA'), archiveFolderScope('games/b.zip', 'DATA'));
  const files = [
    { data: new Uint8Array(3), time: 1, date: 2 },
    { data: new Uint8Array(5), time: 3, date: 4 },
    { data: new Uint8Array(7), time: 5, date: 6 },
  ];
  const paths = ['Data/SAVE.DAT', 'data/Sub/X.TXT', 'GAME.EXE'];
  const stamps = folderStamps(files, paths, 'DATA');
  assert.deepEqual([...stamps], [
    ['save.dat', '3 2.1'],
    ['sub/x.txt', '5 4.3'],
  ]);
  assert.deepEqual([...folderStamps(files, paths, '').keys()], ['data/save.dat', 'data/sub/x.txt', 'game.exe']);
});

test('a file that the server sends on to an unknown origin is not loaded', () => {
  const from = (url) => () => ({ status: 200, statusText: 'OK', text: 'abc', range: null, url });
  const load = (url) => {
    const warnings = [];
    const allowed = (address) => new URL(address).origin === 'https://dos.example';
    const bytes = downloadNow('https://dos.example/d/A.EXE', 3, (w) => warnings.push(w), requestAllowed(allowed, from(url)));
    return [bytes && bytes.length, warnings.join()];
  };
  assert.deepEqual(load('https://dos.example/v2/A.EXE'), [3, '']);
  const [bytes, warning] = load('https://other.example/A.EXE');
  assert.equal(bytes, null);
  assert.match(warning, /sends it on to https:\/\/other\.example/);
});
