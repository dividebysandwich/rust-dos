import assert from 'node:assert/strict';
import test from 'node:test';

import { Bridge, Transfer, VERSION, parentOrigins } from '../www/bridge.js';

/// A parent window that keeps what is posted to it: [message, origin].
function parentWindow() {
  const posted = [];
  return { posted, postMessage: (message, origin) => posted.push([message, origin]) };
}

const HOST = 'https://games.example';

/// A bridge to a parent at HOST, with commands that echo, fail and wait.
function bridgeTo(parent, origins = [HOST]) {
  return new Bridge(parent, origins, {
    echo: (message) => ({ said: message.text }),
    fail: () => {
      throw new Error('it broke');
    },
    later: async () => 'done',
    nothing: () => undefined,
  });
}

test('?parent= takes http and https origins only', () => {
  const { origins, refused } = parentOrigins([
    HOST,
    `${HOST}/`,
    'http://localhost:8001',
    'HTTPS://Games.Example',
    '*',
    'null',
    'games.example',
    `${HOST}/play`,
    `${HOST}?x=1`,
    'file:///C:/games',
    'javascript:alert(1)',
  ], [HOST, 'http://localhost:8001']);
  assert.deepEqual(origins, [HOST, 'http://localhost:8001']);
  assert.equal(refused.length, 7);
  assert.match(refused[0], /\?parent=\* isn't taken/);
});

test('?parent= takes only the origins it is allowed', () => {
  const others = ['https://evil.example', `${HOST}:8443`, 'http://games.example', 'https://www.games.example'];
  const { origins, refused } = parentOrigins([...others, HOST], [HOST]);
  assert.deepEqual(origins, [HOST]);
  assert.equal(refused.length, others.length);
  assert.match(refused[0], /https:\/\/evil\.example can't control this one/);
  assert.deepEqual(parentOrigins([HOST], []).origins, []);
});

test('messages from another origin or window are ignored', () => {
  const parent = parentWindow();
  const bridge = bridgeTo(parent);
  const data = { v: 1, type: 'echo', id: 1, text: 'hi' };
  assert.equal(bridge.handle({ source: parent, origin: 'https://evil.example', data }), null);
  assert.equal(bridge.handle({ source: {}, origin: HOST, data }), null);
  assert.equal(bridge.handle({ source: parent, origin: `${HOST}:8443`, data }), null);
  assert.deepEqual(parent.posted, [], 'no reply goes to anyone');
});

test("messages that aren't the bridge's are ignored", () => {
  const parent = parentWindow();
  const bridge = bridgeTo(parent);
  for (const data of [null, 'echo', 42, { type: 'echo' }, []]) {
    assert.equal(bridge.handle({ source: parent, origin: HOST, data }), null, JSON.stringify(data));
  }
  assert.deepEqual(parent.posted, []);
});

test('a command answers with its result and the id it came with', async () => {
  const parent = parentWindow();
  const bridge = bridgeTo(parent);
  await bridge.handle({ source: parent, origin: HOST, data: { v: 1, type: 'echo', id: 'a1', text: 'hi' } });
  await bridge.handle({ source: parent, origin: HOST, data: { v: 1, type: 'later', id: 2 } });
  await bridge.handle({ source: parent, origin: HOST, data: { v: 1, type: 'nothing' } });
  assert.deepEqual(parent.posted, [
    [{ v: VERSION, type: 'reply', id: 'a1', command: 'echo', ok: true, result: { said: 'hi' } }, HOST],
    [{ v: VERSION, type: 'reply', id: 2, command: 'later', ok: true, result: 'done' }, HOST],
    [{ v: VERSION, type: 'reply', id: null, command: 'nothing', ok: true, result: null }, HOST],
  ]);
});

test('failures, unknown commands and other versions answer with an error', async () => {
  const parent = parentWindow();
  const bridge = bridgeTo(parent);
  const send = (data) => bridge.handle({ source: parent, origin: HOST, data });
  const replies = [
    await send({ v: 1, type: 'fail', id: 1 }),
    await send({ v: 1, type: 'export', id: 2 }),
    await send({ v: 1, type: 'toString', id: 3 }),
    await send({ v: 2, type: 'echo', id: 4 }),
    await send({ v: 1, type: 10n, id: 5 }),
  ];
  assert.deepEqual(
    replies.map((reply) => [reply.id, reply.ok]),
    [
      [1, false],
      [2, false],
      [3, false],
      [4, false],
      [5, false],
    ],
  );
  assert.equal(replies[0].error, 'it broke');
  assert.match(replies[1].error, /"export" isn't a command/);
  assert.match(replies[2].error, /isn't a command/, "an Object method isn't a command");
  assert.match(replies[3].error, /version 2/);
  assert.equal(replies[4].command, null, 'a type that is no string still gets an answer');
});

test('events go to the parent at each origin ?parent= names', () => {
  const parent = parentWindow();
  const bridge = bridgeTo(parent, [HOST, 'http://localhost:8001']);
  bridge.emit('program', { name: 'KEEN4E.EXE', type: 'not this', v: 9 });
  assert.deepEqual(parent.posted, [
    [{ name: 'KEEN4E.EXE', v: VERSION, type: 'program' }, HOST],
    [{ name: 'KEEN4E.EXE', v: VERSION, type: 'program' }, 'http://localhost:8001'],
  ]);
});

test('without a parent or ?parent= the bridge says nothing', () => {
  const parent = parentWindow();
  for (const bridge of [bridgeTo(null), bridgeTo(parent, [])]) {
    assert.equal(bridge.open, false);
    bridge.emit('ready');
    assert.equal(bridge.handle({ source: parent, origin: HOST, data: { v: 1, type: 'echo' } }), null);
  }
  assert.deepEqual(parent.posted, []);
});

test("a command's Transfer result moves its buffers to the parent with the reply", async () => {
  const posted = [];
  const parent = { postMessage: (message, origin, transfer) => posted.push([message, origin, transfer]) };
  const data = new ArrayBuffer(4);
  const bridge = new Bridge(parent, [HOST], { export: () => new Transfer({ data, size: 4 }, [data]) });
  await bridge.handle({ source: parent, origin: HOST, data: { v: 1, type: 'export', id: 7 } });
  assert.equal(posted.length, 1);
  const [message, origin, transfer] = posted[0];
  assert.equal(origin, HOST);
  assert.deepEqual(message, { v: VERSION, type: 'reply', id: 7, command: 'export', ok: true, result: { data, size: 4 } });
  assert.deepEqual(transfer, [data]);
});
