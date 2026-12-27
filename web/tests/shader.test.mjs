import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';

const source = readFileSync(new URL('../www/main.js', import.meta.url), 'utf8');

// Extract top-level functions and run the real page code with stubbed globals.
// Their closing braces start at column zero, so tests need no browser parser.
function load(name, globals) {
  const start = source.indexOf(`function ${name}()`);
  assert.notEqual(start, -1);
  const end = source.indexOf('\n}\n', start) + 3;
  return vm.runInNewContext(`${source.slice(start, end)}\n${name}`, globals);
}

for (const [xbrz, visible] of [[false, false], [true, false], [true, true]]) {
  test(`draw uploads ${xbrz ? 'native' : 'composed'} pixels, overlay=${visible}`, () => {
    const buffer = new ArrayBuffer(256);
    new Uint8Array(buffer, 0, 64).fill(17);
    new Uint8Array(buffer, 64, 16).fill(42);
    new Uint8Array(buffer, 128, 64).fill(33);
    let upload;
    let layouts = 0;
    let renders = 0;
    const draw = load('draw', {
      Uint8Array, Uint32Array,
      wasm: { memory: { buffer } },
      machine: {
        screen_width: () => 4,
        screen_height: () => 4,
        screen_pixels: () => 0,
        shader_width: () => 2,
        shader_height: () => 2,
        shader_pixels: () => 64,
        shader_overlay_pixels: () => 128,
        shader_overlay_visible: () => visible,
        shader_revision: () => 7,
        shader_damage: () => 192, shader_damage_count: () => 1,
        shader_overlay_revision: () => 9,
        shader_overlay_top: () => 1, shader_overlay_bottom: () => 3,
      },
      screenGl: {
        native: () => xbrz,
        upload: (...args) => { upload = args; return xbrz; },
        render: () => renders++,
      },
      layout: () => layouts++,
    });
    draw();
    const [pixels, width, height, overlay, revision] = upload;
    assert.equal(revision, xbrz ? 7 : undefined);
    assert.equal(width, xbrz ? 2 : 4);
    assert.equal(height, width);
    assert.equal(pixels.length, width * height * 4);
    assert.ok(pixels.every(value => value === (xbrz ? 42 : 17)));
    if (xbrz && visible) {
      assert.equal(overlay.width, 4);
      assert.equal(overlay.height, 4);
      assert.equal(overlay.pixels.length, 64);
      assert.ok(overlay.pixels.every(value => value === 33));
      assert.equal(overlay.revision, 9);
    } else {
      assert.equal(overlay, null);
    }
    assert.equal(layouts, xbrz ? 1 : 0);
    assert.equal(renders, xbrz ? 0 : 1);
  });
}

function rendererFixture(shader_program = name => ['vertex', name]) {
  const calls = [];
  const events = new Map();
  const warnings = [];
  let textures = 0;
  let framebuffers = 0;
  let boundFramebuffer = null;
  let scissor = [0, 0, 4, 4];
  const enabled = new Set(['DITHER']);
  const logs = [];
  const redraws = [];
  const gl = new Proxy({
    createTexture: () => ++textures,
    createFramebuffer: () => ({ framebuffer: ++framebuffers }),
    bindFramebuffer: (target, value) => {
      calls.push(['bindFramebuffer', target, value]);
      boundFramebuffer = value;
    },
    getParameter: name => name === 'MAX_TEXTURE_SIZE' ? 4096
      : name === 'MAX_VIEWPORT_DIMS' ? [4096, 4096]
      : name === 'SCISSOR_BOX' ? scissor.slice() : boundFramebuffer,
    scissor: (...box) => { scissor = box; calls.push(['scissor', ...box]); },
    isEnabled: state => enabled.has(state),
    enable: state => enabled.add(state),
    disable: state => enabled.delete(state),
    checkFramebufferStatus: () => 'FRAMEBUFFER_COMPLETE',
    getError: () => 'NO_ERROR',
    createProgram: () => ({ shaders: [] }),
    createShader: () => ({}),
    shaderSource: (shader, text) => { shader.text = text; },
    attachShader: (program, shader) => program.shaders.push(shader),
    getProgramParameter: program => !program.shaders.some(shader => shader.text === 'broken'),
    getUniformLocation: (_program, name) => name,
    getProgramInfoLog: () => '',
    getShaderInfoLog: () => '',
    isContextLost: () => false,
  }, {
    get(target, key) {
      if (key in target) return target[key];
      if (/^[A-Z0-9_]+$/.test(key)) return key;
      return (...args) => calls.push([key, ...args]);
    },
  });
  const canvas = {
    width: 4,
    height: 4,
    getContext: () => gl,
    addEventListener: (name, callback) => events.set(name, callback),
  };
  const renderer = load('makeGlScreen', {
    Uint8Array,
    canvas,
    shader_program,
    toast: message => warnings.push(message),
    console: { warn: (...args) => logs.push(args) },
    machine: null,
    draw: () => redraws.push(true),
  })();
  return { renderer, calls, events, warnings, logs, redraws, gl, canvas, enabled };
}

test('WebGL handles overlay removal, shader fallback and context restoration', () => {
  const { renderer, calls, events, warnings } = rendererFixture();
  const pixels = new Uint8Array(16);
  renderer.select('none', false, false, [0, 0], 0, 'xbrz');
  assert.equal(renderer.native(2, 2), true);
  assert.ok(calls.some(([name, uniform, value]) =>
    name === 'uniform1i' && uniform === 'u_overlay' && value === 1));
  calls.length = 0;
  assert.equal(
    renderer.upload(pixels, 2, 2, { pixels: new Uint8Array(64), width: 4, height: 4 }),
    true);
  renderer.render();
  assert.ok(calls.some(call =>
    call[0] === 'texImage2D' && call[4] === 4 && call[5] === 4 && call[9] === null));
  assert.ok(calls.some(call => call[0] === 'texSubImage2D' && call[9]?.length === 64));
  assert.ok(calls.some(([name, uniform, width, height]) =>
    name === 'uniform2f' && uniform === 'u_source' && width === 2 && height === 2));
  assert.ok(calls.some(([name, uniform, value]) =>
    name === 'uniform1i' && uniform === 'u_overlay_enabled' && value === 1));
  assert.equal(calls.some(([name]) => name === 'generateMipmap'), false);
  calls.length = 0;
  renderer.upload(pixels, 2, 2, { pixels: new Uint8Array(64), width: 4, height: 4 });
  assert.equal(calls.some(([name]) => name === 'texImage2D'), false);
  assert.ok(calls.some(([name]) => name === 'texSubImage2D'));
  calls.length = 0;
  assert.equal(renderer.upload(pixels, 2, 2), false);
  renderer.render();
  assert.ok(calls.some(([name, uniform, value]) =>
    name === 'uniform1i' && uniform === 'u_overlay_enabled' && value === 0));
  renderer.select('crt', false, false, [0, 0], 0);
  assert.equal(renderer.native(2, 2), false);
  calls.length = 0;
  renderer.upload(pixels, 2, 2);
  assert.ok(calls.some(([name]) => name === 'generateMipmap'));
  renderer.select('broken', false, false, [0, 0], 0);
  assert.equal(renderer.native(2, 2), false);
  assert.equal(warnings.length, 1);
  renderer.select('none', false, false, [0, 0], 0, 'xbrz');
  renderer.upload(pixels, 2, 2, { pixels: new Uint8Array(64), width: 4, height: 4 });
  events.get('webglcontextrestored')();
  renderer.select('none', false, false, [0, 0], 0, 'xbrz');
  calls.length = 0;
  renderer.upload(pixels, 2, 2);
  renderer.render();
  assert.ok(calls.some(([name, uniform, value]) =>
    name === 'uniform1i' && uniform === 'u_overlay_enabled' && value === 0));
  calls.length = 0;
  renderer.upload(pixels, 2, 2, { pixels: new Uint8Array(64), width: 4, height: 4 });
  assert.ok(calls.some(call => call[0] === 'texImage2D' && call[4] === 4 && call[5] === 4));
  assert.ok(calls.some(([name]) => name === 'texSubImage2D'));
});

test('xBRZ reuses base passes across overlays and resizes, and restores GL state', () => {
  const { renderer, calls, events, gl, canvas, enabled } = rendererFixture();
  const pixels = new Uint8Array(16);
  const overlay = { pixels: new Uint8Array(64), width: 4, height: 4, revision: 1 };
  const draws = () => calls.filter(([name]) => name === 'drawArrays').length;
  const uploads = () => calls.filter(([name]) => name === 'texSubImage2D');
  const output = { external: true };
  gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, output);
  gl.enable(gl.BLEND);
  gl.enable(gl.SCISSOR_TEST);
  renderer.select('none', false, false, [0, 0], 0, 'xbrz');
  renderer.upload(pixels, 2, 2, overlay, 1);
  calls.length = 0;
  renderer.render();
  assert.equal(draws(), 3, 'classify, resolve 2x, display');
  assert.equal(gl.getParameter(gl.DRAW_FRAMEBUFFER_BINDING), output);
  assert.deepEqual([...enabled].sort(), ['BLEND', 'DITHER', 'SCISSOR_TEST']);
  calls.length = 0;
  renderer.upload(pixels, 2, 2, overlay, 1);
  renderer.render();
  assert.equal(uploads().length, 0);
  assert.equal(draws(), 1);
  calls.length = 0;
  renderer.upload(pixels, 2, 2, { ...overlay, revision: 2 }, 1);
  renderer.render();
  assert.equal(uploads().length, 1);
  assert.equal(uploads()[0][9].length, 64, 'only the overlay uploads');
  assert.equal(draws(), 1);
  calls.length = 0;
  renderer.upload(pixels, 2, 2, { ...overlay, revision: 2 }, 2);
  renderer.render();
  assert.equal(uploads().length, 1);
  assert.equal(uploads()[0][9].length, 16, 'only the source uploads');
  assert.equal(draws(), 3);
  canvas.width = canvas.height = 2;
  calls.length = 0;
  renderer.render();
  assert.equal(draws(), 1, 'small output resolves directly with cached corners');
  calls.length = 0;
  renderer.upload(pixels, 2, 2, null, 3);
  renderer.render();
  assert.equal(draws(), 2, 'classify and direct resolve, without a 2x pass');
  canvas.width = canvas.height = 8;
  calls.length = 0;
  renderer.render();
  assert.equal(draws(), 2, 'reuse corners, build the 2x base and display');
  canvas.width = canvas.height = 10;
  calls.length = 0;
  renderer.render();
  assert.equal(draws(), 1, 'resizing keeps the filtered base');
  calls.length = 0;
  renderer.upload(new Uint8Array(12), 3, 1, null, 4);
  renderer.render();
  assert.equal(draws(), 3);
  assert.equal(calls.filter(([name]) => name === 'deleteFramebuffer').length, 2);
  events.get('webglcontextrestored')();
  renderer.select('none', false, false, [0, 0], 0, 'xbrz');
  calls.length = 0;
  renderer.upload(new Uint8Array(12), 3, 1, null, 4);
  renderer.render();
  assert.equal(uploads().length, 1, 'a restored context uploads even the same revision');
  assert.equal(draws(), 3);
});

test('xBRZ target failure retains direct filtering without retrying the allocation', () => {
  const { renderer, calls, logs, gl, enabled } = rendererFixture();
  const output = { external: true };
  gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, output);
  gl.enable(gl.BLEND);
  gl.enable(gl.SCISSOR_TEST);
  gl.checkFramebufferStatus = () => 'INCOMPLETE';
  renderer.select('none', false, false, [0, 0], 0, 'xbrz');
  renderer.upload(new Uint8Array(16), 2, 2, null, 1);
  calls.length = 0;
  renderer.render();
  renderer.render();
  assert.equal(renderer.native(2, 2), true);
  assert.equal(logs.length, 1);
  assert.equal(calls.filter(([name]) => name === 'drawArrays').length, 2);
  assert.equal(calls.filter(([name]) => name === 'framebufferTexture2D').length, 1);
  assert.equal(gl.getParameter(gl.DRAW_FRAMEBUFFER_BINDING), output);
  assert.deepEqual([...enabled].sort(), ['BLEND', 'DITHER', 'SCISSOR_TEST']);
});

test('xBRZ starts at small output without allocating a 2x target', () => {
  const { renderer, calls, canvas } = rendererFixture();
  canvas.width = canvas.height = 2;
  renderer.select('none', false, false, [0, 0], 0, 'xbrz');
  renderer.upload(new Uint8Array(16), 2, 2, null, 1);
  calls.length = 0;
  renderer.render();
  assert.equal(calls.filter(([name]) => name === 'drawArrays').length, 2);
  assert.equal(calls.some(call => call[0] === 'texImage2D' && call[4] === 4), false);
  assert.equal(calls.filter(([name]) => name === 'framebufferTexture2D').length, 1);
});

test('minification skips source-sized passes', () => {
  const { renderer, calls, canvas } = rendererFixture();
  canvas.width = canvas.height = 1;
  renderer.select('none', false, false, [0, 0], 0, 'xbrz');
  renderer.upload(new Uint8Array(16), 2, 2, null, 1);
  calls.length = 0;
  renderer.render();
  assert.equal(calls.filter(([name]) => name === 'drawArrays').length, 1);
  assert.equal(calls.filter(([name]) => name === 'framebufferTexture2D').length, 0);
  canvas.width = canvas.height = 4;
  calls.length = 0;
  renderer.render();
  assert.equal(calls.filter(([name]) => name === 'drawArrays').length, 3);
});

test('viewport limits cannot leave a partially classified corner texture', () => {
  const { renderer, calls, gl, logs } = rendererFixture();
  const getParameter = gl.getParameter;
  gl.getParameter = name => name === 'MAX_VIEWPORT_DIMS' ? [2, 2] : getParameter(name);
  renderer.select('none', false, false, [0, 0], 0, 'xbrz');
  renderer.upload(new Uint8Array(16), 2, 2, null, 1);
  calls.length = 0;
  renderer.render();
  assert.equal(calls.filter(([name]) => name === 'drawArrays').length, 1);
  assert.equal(calls.filter(([name]) => name === 'framebufferTexture2D').length, 0);
  assert.equal(logs.length, 0);
  calls.length = 0;
  renderer.upload(new Uint8Array(4), 1, 1, null, 2);
  renderer.render();
  assert.equal(calls.filter(([name]) => name === 'drawArrays').length, 3);
});

test('xBRZ pass compilation failure keeps the direct shader available', () => {
  const { renderer, calls, warnings, gl } = rendererFixture();
  gl.getProgramParameter = program => !program.shaders.some(shader => shader.text === 'xbrz-corners');
  renderer.select('none', false, false, [0, 0], 0, 'xbrz');
  renderer.upload(new Uint8Array(16), 2, 2, null, 1);
  calls.length = 0;
  renderer.render();
  assert.equal(renderer.native(2, 2), true);
  assert.equal(warnings.length, 0, 'the working filter needs no failure toast');
  assert.equal(calls.filter(([name]) => name === 'drawArrays').length, 1);
});

test('texture limits retain a direct resolve when the 2x target does not fit', () => {
  const { renderer, calls, gl, canvas } = rendererFixture();
  const getParameter = gl.getParameter;
  gl.getParameter = name => name === 'MAX_TEXTURE_SIZE' ? 4 : getParameter(name);
  canvas.width = canvas.height = 12;
  renderer.select('none', false, false, [0, 0], 0, 'xbrz');
  renderer.upload(new Uint8Array(36), 3, 3, null, 1);
  calls.length = 0;
  renderer.render();
  assert.equal(calls.filter(([name]) => name === 'drawArrays').length, 2);
  assert.equal(calls.some(call => call[0] === 'texImage2D' && call[4] === 6), false);
});

test('shader switching cannot reuse composed pixels as the xBRZ base', () => {
  const { renderer, calls } = rendererFixture();
  const pixels = new Uint8Array(16);
  renderer.select('none', false, false, [0, 0], 0, 'xbrz');
  renderer.upload(pixels, 2, 2, null, 1);
  renderer.render();
  renderer.select('crt', false, false, [0, 0], 0);
  renderer.upload(pixels, 2, 2);
  renderer.render();
  renderer.select('none', false, false, [0, 0], 0, 'xbrz');
  calls.length = 0;
  renderer.upload(pixels, 2, 2, null, 1);
  renderer.render();
  assert.equal(calls.filter(([name]) => name === 'texSubImage2D').length, 1);
  assert.equal(calls.filter(([name]) => name === 'drawArrays').length, 3);
});

function checkXbrzUpload(shownLook) {
  const memory = new WebAssembly.Memory({ initial: 1 });
  let selected = shownLook?.upscaler;
  let prepared = false;
  const uploads = [];
  let layouts = 0;
  const page = {
    wasm: { memory },
    screenGl: {
      select(...args) { selected = args[5]; },
      native: () => selected === 'xbrz',
      upload(...args) { uploads.push(args); return true; },
      render() { assert.fail('rendered before layout'); },
    },
    machine: {
      screen_width: () => 6, screen_height: () => 4,
      shader_width: () => prepared ? 3 : 0, shader_height: () => prepared ? 2 : 0,
      shader_pixels: () => 64, shader_revision: () => 7,
      shader_damage: () => 128, shader_damage_count: () => 1,
      shader_overlay_visible: () => true, shader_overlay_pixels: () => 256,
      shader_overlay_revision: () => 9,
      shader_overlay_top: () => 1, shader_overlay_bottom: () => 3,
      refresh_picture() {
        assert.equal(prepared, false, 'refreshed twice');
        memory.grow(1);
        new Uint8Array(memory.buffer, 64, 24).fill(42);
        new Uint32Array(memory.buffer, 128, 4).set([1, 0, 2, 1]);
        new Uint8Array(memory.buffer, 256, 96).fill(33);
        prepared = true;
      },
      shader: () => 'none', upscaler: () => 'xbrz', filter: () => 'sharp', mono: () => false,
      shader_curvature: () => [0, 0], shader_glow: () => 0, aspect: () => '4:3',
    },
    shownLook, shownAspect: '4:3', layout() { layouts++; },
  };
  page.draw = load('draw', page);
  const show = load('showPicture', page);
  show();
  assert.equal(selected, 'xbrz');
  assert.equal(uploads.length, 1);
  const [pixels, width, height, overlay, revision, damage] = uploads[0];
  assert.deepEqual([width, height, revision], [3, 2, 7]);
  assert.deepEqual([...pixels], Array(24).fill(42));
  assert.deepEqual([...damage], [1, 0, 2, 1]);
  assert.deepEqual([overlay.width, overlay.height, overlay.revision], [6, 4, 9]);
  assert.deepEqual([...overlay.rows], [1, 3]);
  assert.deepEqual([...overlay.pixels], Array(96).fill(33));
  assert.equal(layouts, 1);
}

test('selecting xBRZ initially uploads the refreshed frame and its damage', () => {
  checkXbrzUpload(undefined);
});

test('changing only the shader to xBRZ uploads the refreshed frame immediately', () => {
  checkXbrzUpload({ name: 'none', filter: 'sharp', mono: false, curvature: [0, 0], glow: 0 });
});


test('overlay uploads use row bands and fall back fully after skipped revisions or restoration', () => {
  const { renderer, calls, events } = rendererFixture();
  const pixels = new Uint8Array(16);
  const overlay = { pixels: new Uint8Array(96), width: 4, height: 6,
    revision: 10, rows: [1, 2] };
  const uploads = () => calls.filter(call => call[0] === 'texSubImage2D' && call[5] === 4);
  renderer.select('none', false, false, [0, 0], 0, 'xbrz');
  renderer.upload(pixels, 2, 2, overlay, 1);
  assert.equal(uploads()[0][4], 0);
  assert.equal(uploads()[0][6], 6);
  calls.length = 0;
  overlay.pixels[16] = 99;
  renderer.upload(pixels, 2, 2, { ...overlay, revision: 11 }, 1);
  assert.equal(uploads().length, 1);
  assert.equal(uploads()[0][4], 1);
  assert.equal(uploads()[0][6], 1);
  assert.equal(uploads()[0][9].length, 16);
  assert.equal(uploads()[0][9][0], 99);
  calls.length = 0;
  renderer.upload(pixels, 2, 2, { ...overlay, revision: 13, rows: [4, 5] }, 1);
  assert.equal(uploads()[0][4], 0);
  assert.equal(uploads()[0][6], 6);
  calls.length = 0;
  renderer.upload(pixels, 2, 2, { ...overlay, revision: 13, rows: [4, 5] }, 1);
  assert.equal(uploads().length, 0);
  renderer.upload(pixels, 2, 2, { ...overlay, revision: 0xffffffff }, 1);
  calls.length = 0;
  renderer.upload(pixels, 2, 2, { ...overlay, revision: 0, rows: [3, 4] }, 1);
  assert.equal(uploads()[0][4], 3);
  assert.equal(uploads()[0][6], 1);
  events.get('webglcontextrestored')();
  renderer.select('none', false, false, [0, 0], 0, 'xbrz');
  calls.length = 0;
  renderer.upload(pixels, 2, 2, { ...overlay, revision: 0, rows: [3, 4] }, 1);
  assert.equal(uploads()[0][4], 0);
  assert.equal(uploads()[0][6], 6);
});

test('source damage uploads rectangles and defers scaled work across native output', () => {
  const { renderer, gl, calls, canvas, enabled } = rendererFixture();
  const pixels = new Uint8Array(32 * 24 * 4).map((_, i) => i % 251);
  renderer.select('none', false, false, [0, 0], 0, 'xbrz');
  canvas.width = 64; canvas.height = 48;
  renderer.upload(pixels, 32, 24, null, 0xffffffff);
  renderer.render();
  gl.scissor(7, 8, 9, 10);
  gl.enable(gl.SCISSOR_TEST);
  calls.length = 0;
  const damage = new Uint32Array([3, 4, 1, 1, 27, 20, 1, 1]);
  renderer.upload(pixels, 32, 24, null, 0, damage);
  const uploads = calls.filter(([name]) => name === 'texSubImage2D');
  assert.deepEqual(uploads.map(call => call.slice(3, 7)), [[3, 4, 1, 1], [27, 20, 1, 1]]);
  assert.equal(uploads[0][9][0], pixels[(4 * 32 + 3) * 4]);
  assert.equal(uploads[1][9][0], pixels[(20 * 32 + 27) * 4]);
  assert.deepEqual(calls.filter(([name]) => name === 'pixelStorei').map(call => call[2]), [32, 0]);
  // Pending damage must own its values rather than retaining WASM views.
  damage.fill(0);
  canvas.width = 32; canvas.height = 24;
  renderer.render();
  assert.deepEqual([...gl.getParameter(gl.SCISSOR_BOX)], [7, 8, 9, 10]);
  assert.ok(enabled.has(gl.SCISSOR_TEST));
  assert.ok(calls.some(call => call[0] === 'scissor' && call.slice(1).join() === '1,2,6,6'));
  renderer.upload(pixels, 32, 24, null, 1, [8, 10, 1, 1]);
  renderer.render();
  calls.length = 0;
  canvas.width = 64; canvas.height = 48;
  renderer.render();
  assert.equal(calls.filter(([name]) => name === 'drawArrays').length, 4,
    'three deferred scaled regions and the final display');
  assert.deepEqual([...gl.getParameter(gl.SCISSOR_BOX)], [7, 8, 9, 10]);
  calls.length = 0;
  renderer.render();
  assert.equal(calls.filter(([name]) => name === 'drawArrays').length, 1);
  for (const [revision, hint] of [[3, [1, 1, 1, 1]], [4, [33, 0, 1, 1]], [5, []], [6, [1.5, 1, 1, 1]]]) {
    calls.length = 0;
    renderer.upload(pixels, 32, 24, null, revision, hint);
    assert.deepEqual(calls.find(([name]) => name === 'texSubImage2D').slice(3, 7), [0, 0, 32, 24]);
    renderer.render();
    assert.equal(calls.filter(([name]) => name === 'drawArrays').length, 3);
  }
  calls.length = 0;
  renderer.upload(pixels, 32, 24, null, 7, [0, 0, 1, 1]);
  renderer.render();
  assert.ok(calls.some(call => call[0] === 'scissor' && call.slice(1).join() === '0,0,4,4'));
  assert.ok(calls.some(call => call[0] === 'scissor' && call.slice(1).join() === '0,0,6,6'));
  assert.deepEqual([...gl.getParameter(gl.SCISSOR_BOX)], [7, 8, 9, 10]);

});

function upscaledCrt(doubled, overlay = null) {
  const fixture = rendererFixture();
  const { renderer, calls } = fixture;
  renderer.select('crt', 'sharp', false, [0.03, 0.04], 0.08, 'xbrz');
  assert.equal(renderer.native(2, 2), true);
  renderer.upload(new Uint8Array(16), 2, 2, overlay, 1, null, doubled);
  calls.length = 0;
  renderer.render();
  return fixture;
}

test('a CRT look reads the upscaled picture and keeps the monitor\'s lines', () => {
  for (const doubled of [true, false]) {
    const overlay = { pixels: new Uint8Array(64), width: 4, height: 4, revision: 1 };
    const { calls, renderer } = upscaledCrt(doubled, overlay);
    const draws = () => calls.filter(([name]) => name === 'drawArrays').length;
    const last = (name, uniform) => calls.filter(call => call[0] === name && call[1] === uniform).at(-1);
    assert.equal(draws(), 4, 'classify, resolve, compose with the overlay, CRT');
    // The overlay goes into the picture the CRT look reads.
    const overlays = calls.filter(call => call[0] === 'uniform1i' && call[1] === 'u_overlay_enabled');
    assert.deepEqual(overlays.map(call => call[2]), [0, 0, 1, 0]);
    assert.deepEqual(last('uniform2f', 'u_source').slice(2), [4, 4]);
    assert.equal(last('uniform1f', 'u_line')[2], doubled ? 1 : 2);
    const programs = calls.filter(([name]) => name === 'useProgram');
    assert.equal(programs.at(-1)[1].shaders[1].text, 'crt-upscaled');
    assert.equal(calls.filter(([name]) => name === 'generateMipmap').length, 1);
    calls.length = 0;
    renderer.render();
    assert.equal(draws(), 2, 'the cached passes are reused');
  }
});

test('a CRT look without an upscaler reads the composed picture', () => {
  const { renderer, calls } = rendererFixture();
  renderer.select('crt', 'sharp', false, [0, 0], 0);
  assert.equal(renderer.native(2, 2), false);
  renderer.upload(new Uint8Array(16), 2, 2);
  calls.length = 0;
  renderer.render();
  assert.equal(calls.filter(([name]) => name === 'drawArrays').length, 1);
  const programs = calls.filter(([name]) => name === 'useProgram');
  assert.deepEqual(programs.map(([, program]) => program.shaders[1].text), ['crt']);
});

test('a CRT look whose program for the 2x picture is broken goes without the upscaler', () => {
  const { renderer, calls, warnings } =
    rendererFixture(name => ['vertex', name === 'crt-upscaled' ? 'broken' : name]);
  renderer.select('crt', 'sharp', false, [0, 0], 0, 'xbrz');
  assert.equal(renderer.native(2, 2), false, 'the composed screen is drawn');
  renderer.upload(new Uint8Array(16), 2, 2);
  calls.length = 0;
  renderer.render();
  assert.equal(calls.filter(([name]) => name === 'drawArrays').length, 1);
  assert.equal(warnings.length, 0);
});

test('a CRT look draws the composed screen where the 2x picture does not fit', () => {
  const { renderer, gl } = rendererFixture();
  const getParameter = gl.getParameter;
  gl.getParameter = name => name === 'MAX_TEXTURE_SIZE' ? 4 : getParameter(name);
  renderer.select('crt', 'sharp', false, [0, 0], 0, 'xbrz');
  assert.equal(renderer.native(2, 2), true);
  assert.equal(renderer.native(3, 3), false);
  renderer.select('none', 'sharp', false, [0, 0], 0, 'xbrz');
  assert.equal(renderer.native(3, 3), true, 'the direct shader needs no 2x texture');
});

test('a failed 2x texture leaves the CRT look with the composed screen', () => {
  const { renderer, gl, logs, calls, redraws } = rendererFixture();
  gl.checkFramebufferStatus = () => 'INCOMPLETE';
  renderer.select('crt', 'sharp', false, [0, 0], 0, 'xbrz');
  renderer.upload(new Uint8Array(16), 2, 2, null, 1);
  renderer.render();
  assert.equal(logs.length, 1);
  assert.equal(redraws.length, 1, 'the page draws the composed screen at once');
  assert.equal(renderer.native(2, 2), false);
  renderer.upload(new Uint8Array(64), 4, 4);
  calls.length = 0;
  renderer.render();
  assert.equal(calls.filter(([name]) => name === 'drawArrays').length, 1);
});

test('2xSaI has no corner pass, and takes the place of xBRZ\'s passes', () => {
  const { renderer, calls, warnings } = rendererFixture();
  const pixels = new Uint8Array(16);
  const draws = () => calls.filter(([name]) => name === 'drawArrays').length;
  renderer.select('none', 'sharp', false, [0, 0], 0, 'xbrz');
  renderer.upload(pixels, 2, 2, null, 1);
  renderer.render();
  calls.length = 0;
  renderer.select('none', 'sharp', false, [0, 0], 0, '2xsai');
  assert.equal(calls.filter(([name]) => name === 'deleteFramebuffer').length, 2);
  assert.equal(renderer.native(2, 2), true);
  renderer.render();
  assert.equal(draws(), 2, 'resolve 2x, display');
  calls.length = 0;
  renderer.render();
  assert.equal(draws(), 1, 'the 2x picture is reused');
  renderer.select('crt', 'sharp', false, [0, 0], 0, '2xsai');
  calls.length = 0;
  renderer.upload(pixels, 2, 2, null, 2);
  renderer.render();
  assert.equal(draws(), 3, 'resolve 2x, compose, CRT');
  assert.equal(warnings.length, 0);
});
