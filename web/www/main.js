// Rust-DOS in the browser. The emulator (pkg/, which ../build.sh builds)
// runs one animation frame at a time, as the rust-dos program runs its
// window, with the page's keyboard, mouse, sound and files. C: is a hard
// disk image the page keeps in the browser's storage.
//
// Page parameters: ?zip=URL copies a zip or 7z archive to C: at startup,
// and the archive's own rust-dos.conf applies for the visit, with the disk
// and CD images in the archive that its [drives] names (without [drives],
// the archive's one disk or CD image); ?conf=URL applies a rust-dos.conf
// for the visit; ?run= types a command at the first prompt (all three can
// be given more than once); ?disk=NAME keeps a C: of its own, with its own
// save states, apart from the page's; ?persist=0 keeps C: in memory only;
// ?log sends the emulator's log to the console; ?renderer=2d draws without
// WebGL 2, and so without the CRT shaders. ?section.key=value sets a
// rust-dos.conf setting for this visit only, for example
// ?emulator.cycles=3000&sound.sbtype=sb2. A .zip archive dropped on the
// page with a rust-dos.conf restarts the machine with it, as if the
// address named it with ?zip=, for the rest of the visit (dropped.js).
// ?theme=tv gives the page the look of Turbo Vision (theme-tv.css).
// Files from another site get a C: apart from the page's, and they and
// the commands of a link on another site wait for Start (sources.js).
//
// For a page that has this one in an iframe: ?embed=1 shows the screen
// alone, ?parent=ORIGIN lets the page at that origin drive this one with
// messages (bridge.js), and ?autostart=0 waits for its start command, or
// a click on Start, before DOS starts.

import init, { Machine, shader_program, un7z } from './pkg/rust_dos_web.js';
import { Bridge, Transfer, parentOrigins } from './bridge.js';
import {
  DELETED_NAME,
  INDEX_NAME,
  archiveFolderScope,
  assignDrives,
  changedOnServer,
  dirLabel,
  dirRecordKey,
  downloadNow,
  drivesNamedIn,
  eachAtMost,
  fileUrl,
  folderStamps,
  hiddenKeys,
  parseDirParam,
  prefetchBudget,
  prefetchList,
  requestAllowed,
  serverStamps,
} from './dirdrive.js';
import { archivesFor, visitId } from './dropped.js';
import { UNKNOWN, arrivedFromSite, foreignDatabase, foreignOrigins, listedOrigins, originNames, pagesAround } from './sources.js';
import { DiskStore, DISK_NAME_MAX, diskDatabase } from './storage.js';
import { archiveKind, archivePaths, archiveSettings, filesLeft, kindNotice, pathsFromTop, unzip, zipNames } from './zip.js';
import {
  MANIFEST,
  addedPrograms,
  dirKey,
  dirPrograms,
  dirTargets,
  exportEntries,
  gamesMismatch,
  gamesOf,
  mergeDirEntries,
  planDirRestore,
  planExport,
  planRestore,
  readExport,
  replacedBy,
  writeZip,
} from './saves.js';
import { planZipCopy, stableDosPaths } from './zipcopy.js';

const DRIVE_A = 0;
const DRIVE_C = 2;
const DRIVE_D = 3;
const DRIVE_Y = 24;
const DRIVE_Z = 25;
const SAMPLE_RATE = 44100;
/// How often changes to C: are saved.
const SAVE_EVERY_MS = 2000;
/// How many of a server directory's files download at once in the
/// background (prefetchServerDirs).
const PREFETCH_AT_ONCE = 4;
/// Disk images are read into the emulator this much at a time.
const READ_SLICE = 16 << 20;
/// The size of a new C:, unless Erase C: picked another.
const DEFAULT_C_MEGABYTES = 250;
/// Files dropped on their own that go in a drive rather than on C:.
const DISK_IMAGE = /\.(img|ima|vfd|flp|dsk|iso|chd)$/i;

const CONFIG_KEY = 'rust-dos.conf';
/// Wheel travel that makes a notch, in pixels, and what a line and a page
/// of it are.
const WHEEL_NOTCH = 100;
const WHEEL_UNITS = [1, 33, 400];
const C_SIZE_KEY = 'rust-dos.c-megabytes';
const MUTED_KEY = 'rust-dos.muted';
/// The game profiles, as `Machine.set_games` takes them.
const GAMES_KEY = 'rust-dos.games';

const DEFAULT_CONFIG = `# Rust-DOS settings, in the format of rust-dos.conf. Remove the # in
# front of a setting to use it. They take effect when the machine restarts.

[emulator]
# Display ratio: none, 4:3, 5:4, 16:10 or 16:9.
aspect=4:3
# How the picture is scaled up: sharp (pixels of equal size), hard
# (nearest neighbour) or linear (smooth), without a CRT shader or an
# upscaler.
#filter=sharp
# Smooth pixel art at twice its size first: none, xbrz or 2xsai. It goes
# with any shader, and needs WebGL 2.
#upscaler=none
# A CRT look: none, scanlines, aperture or crt. It needs WebGL 2.
#shader=none
# How far the crt look's tube bends, in percent (0 flat to 100), and how
# much light glows around bright parts (0 none to 100).
#crt_curvature=30
#crt_glow=20
# A monochrome monitor: off (colour), white, amber or green.
#monochrome=off
# CPU speed in instructions per millisecond, or max to run as fast as the
# browser keeps up with. Lower it for old games that run too fast.
#cycles=max
# Processor: 486 (a 486DX with FPU) or 386.
#cpu=486
# The display adapter: svga (VGA with VESA modes), svga_et4000 (Tseng
# ET4000 with HiColor), vga, ega, cga or hercules.
#machine=svga
# RAM in MB, 2 to 64 on a 386, 128 on a 486, 256 on a Pentium, 512 on a
# Pentium MMX. Without this line: 16 up to a Pentium, 32 to 128 with the
# later processors, and 64 at least with builtin_windows=true.
#memsize=16
# Expanded memory (EMS 4.0) for the games that want it, and upper memory
# blocks for LOADHIGH: true or false.
#ems=true
#umb=true
# How fast disks are: maximum, fast, medium or slow.
#hard_disk_speed=maximum
#floppy_disk_speed=maximum

[sound]
# The Sound Blaster: sb16, sbpro2, sbpro1, sb2, gb (Game Blaster) or none.
#sbtype=sb16
#sbbase=220
#irq=7
#dma=1
#hdma=5
# FM synthesizer: auto, opl3, opl2 or dualopl2.
#opl=auto
# The Gravis Ultrasound, with its MIDI patches on drive X:.
#gus=true
# A DAC on the parallel port: none, disney (the Disney Sound Source) or
# covox.
#lpt_dac=none
# The noises the disks make: off, seek-only or on.
#hard_disk_noise=off
#floppy_disk_noise=off

[mixer]
# The volume of each sound source in percent, 0 to 200 (100 is as loud as
# the card makes it), and of everything together.
#master=100
#speaker=100
#sb=100
#fm=100
#gus=100
#midi=100
#cdaudio=100
#disknoise=100
#lptdac=100
# The PC speaker's and the Sound Blaster's filters (on/off, auto/off), and
# a reverb (off, tiny, small, medium, large, huge) and a chorus (off,
# light, normal, strong) for the FM synthesizer and MIDI music, each with
# its dry/wet mix in percent (0 dry, 100 the effect alone, 50 both).
#speaker_filter=on
#sb_filter=auto
#reverb=off
#reverb_mix=50
#chorus=off
#chorus_mix=50

[joystick]
# What the game port has: auto (one gamepad is both joysticks and all four
# buttons, two are a joystick each, and without one the mouse is joystick
# A), 4axis, 2axis, mouse or none.
#joysticktype=auto
# How far a stick moves before it counts, in percent (0 to 90).
#deadzone=10

[autoexec]
# Commands typed at the DOS prompt on startup, before C:\\AUTOEXEC.BAT.
`;

const params = new URLSearchParams(location.search);
const persist = params.get('persist') !== '0';
/// ?embed=1: the screen alone, without the bar and the status line.
const embed = params.get('embed') === '1';
const autostart = params.get('autostart') !== '0';
/// What the site's owner lists in index.html (sources.js): the origins
/// whose games are the site's own, and those whose pages may drive this one.
const ownOrigin = new URL(location.href).origin;
const listedSources = listedOrigins(document, 'rust-dos-sources');
const listedParents = listedOrigins(document, 'rust-dos-parents');
/// The origins of the pages that may drive this one (?parent=), and the
/// values the page can't take as one.
const parents = parentOrigins(params.getAll('parent'), [ownOrigin, ...listedParents.origins]);
/// The messages of the page around this one. Its commands are set at the
/// end, with the functions they call.
const bridge = new Bridge(window.parent !== window ? window.parent : null, parents.origins, {});
/// The C: of its own that ?disk= names, or null for the page's.
const diskName = params.get('disk');
/// The database that keeps C:, or null if ?disk= names none the page
/// takes.
const database = diskDatabase(diskName);
/// The origins of this visit's games that aren't the site's own, once
/// they are downloaded. Their C: is kept apart, and so are their disks
/// (?disk=) and the game profiles made with them.
let foreign = [];

/// The settings the page address gives (?section.key=value), as
/// rust-dos.conf text, how many there are, and the ones it can't take.
function urlSettings() {
  const sections = new Map();
  const skipped = [];
  let count = 0;
  for (const [name, value] of params) {
    const dot = name.indexOf('.');
    if (dot < 0) {
      continue;
    }
    const section = name.slice(0, dot).trim().toLowerCase();
    const key = name.slice(dot + 1).trim();
    if (!/^[a-z0-9_]+$/.test(section) || !key || /[\r\n\[\]=]/.test(name) || /[\r\n]/.test(value)) {
      skipped.push(`?${name} isn't a setting the page address can give`);
    } else if (section === 'autoexec' || section === 'drives') {
      skipped.push(`?${name}: [${section}] can't be set from the page address`);
    } else {
      if (!sections.has(section)) {
        sections.set(section, []);
      }
      sections.get(section).push(`${key}=${value}`);
      count++;
    }
  }
  const text = [...sections].map(([section, lines]) => `[${section}]\n${lines.join('\n')}\n`).join('');
  return { text, count, skipped };
}

const $ = (id) => document.getElementById(id);
const canvas = $('screen');
/// The picture is drawn with WebGL 2, through the CRT shaders, or else put
/// on a 2D canvas as it is. A canvas keeps the kind it is first asked for.
const screenGl = params.get('renderer') === '2d' ? null : makeGlScreen();
const screen2d = screenGl ? null : canvas.getContext('2d', { alpha: false });

let wasm;
let machine;
/// Where C: is kept, or null if it isn't.
let store = null;
/// The machine stopped: EXIT, a crash, or a restart on its way.
let halted = false;

// ---------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------

function remembered(key, fallback) {
  try {
    return localStorage.getItem(key) ?? fallback;
  } catch {
    return fallback;
  }
}

/// Where the game profiles are kept: those made with games from another
/// site start only beside that site's files.
function gamesKey() {
  return foreign.length ? `${GAMES_KEY}.from.${foreign.join(' ')}` : GAMES_KEY;
}

/// Returns whether the browser kept it.
function remember(key, value) {
  try {
    localStorage.setItem(key, value);
    return true;
  } catch {
    // Settings then last until the page closes.
    return false;
  }
}

function toast(message, kind = '') {
  if (kind === 'warn') {
    bridge.emit('error', { message });
  }
  const note = document.createElement('div');
  note.className = `toast ${kind}`;
  note.textContent = message;
  $('toasts').append(note);
  setTimeout(() => note.remove(), kind === 'warn' ? 9000 : 4500);
}

const letter = (drive) => `${String.fromCharCode(65 + drive)}:`;

/// Tasks that load files, one after the other.
let work = Promise.resolve();
function enqueue(task) {
  work = work.then(task).catch((error) => toast(error.message ?? String(error), 'warn'));
  return work;
}

/// A date as DOS dates files.
function dosTime(date) {
  const year = Math.min(Math.max(date.getFullYear(), 1980), 2107);
  return {
    time: (date.getHours() << 11) | (date.getMinutes() << 5) | (date.getSeconds() >> 1),
    date: ((year - 1980) << 9) | ((date.getMonth() + 1) << 5) | date.getDate(),
  };
}

function formatSize(bytes) {
  if (!bytes) {
    return '';
  }
  if (bytes < 1 << 20) {
    return `${Math.round(bytes / 1024)} KB`;
  }
  // Floppies go by thousands of KB: 1.44 MB is 1440 KB.
  if (bytes < 4 << 20) {
    return `${Number((bytes / 1024000).toFixed(2))} MB`;
  }
  return `${Math.round(bytes / 1048576)} MB`;
}

// ---------------------------------------------------------------------
// Sound
// ---------------------------------------------------------------------

/// Web Audio, fed a buffer per frame, each starting where the last ends.
/// The sound goes through `gain`, where a recording takes it, then
/// `output`, which the mute turns down while a recording runs; otherwise
/// the mute suspends it all.
const speaker = {
  context: null,
  gain: null,
  output: null,
  next: 0,
  muted: remembered(MUTED_KEY, '0') === '1',
  /// Where a recording takes the sound (`record`), while one runs.
  tap: null,

  /// Browsers start sound only after the user does something on the page.
  start() {
    if (this.muted && !this.tap) {
      return;
    }
    if (!this.context) {
      try {
        this.context = new AudioContext({ sampleRate: SAMPLE_RATE, latencyHint: 'interactive' });
      } catch {
        this.context = new AudioContext({ latencyHint: 'interactive' });
      }
      this.gain = this.context.createGain();
      this.output = this.context.createGain();
      this.gain.connect(this.output);
      this.output.connect(this.context.destination);
    }
    this.output.gain.value = this.muted ? 0 : 1;
    if (this.context.state === 'suspended') {
      this.context.resume();
    }
  },

  playing() {
    return (!this.muted || this.tap !== null) && this.context?.state === 'running';
  },

  /// The sound as a stream, for a recording, heard or not.
  record() {
    this.tap = true;
    this.start();
    this.tap = this.context.createMediaStreamDestination();
    this.gain.connect(this.tap);
    return this.tap.stream;
  },

  stopRecording() {
    if (this.tap) {
      this.gain.disconnect(this.tap);
      this.tap = null;
    }
    if (this.muted) {
      this.context?.suspend();
    }
  },

  /// Frames waiting to be played. While nothing plays, a queue so full the
  /// emulator keeps its sound to itself.
  queued() {
    if (!this.playing()) {
      return SAMPLE_RATE;
    }
    return Math.max(0, Math.round((this.next - this.context.currentTime) * SAMPLE_RATE));
  },

  /// Play `planar`: the left channel's samples, then the right's.
  play(planar) {
    const frames = planar.length / 2;
    if (!frames || !this.playing()) {
      return;
    }
    const buffer = this.context.createBuffer(2, frames, SAMPLE_RATE);
    buffer.copyToChannel(planar.subarray(0, frames), 0);
    buffer.copyToChannel(planar.subarray(frames), 1);
    const source = this.context.createBufferSource();
    source.buffer = buffer;
    source.connect(this.gain);
    const at = Math.max(this.next, this.context.currentTime);
    source.start(at);
    this.next = at + frames / SAMPLE_RATE;
  },

  setMuted(muted) {
    this.muted = muted;
    remember(MUTED_KEY, muted ? '1' : '0');
    if (muted && !this.tap) {
      this.context?.suspend();
    } else {
      this.start();
    }
  },
};

function showSound() {
  const button = $('sound');
  button.textContent = speaker.muted ? 'Sound off' : 'Sound on';
  button.setAttribute('aria-pressed', String(!speaker.muted));
}

/// Turn the sound off or on, with the Sound button or Ctrl+F8 (`announce`:
/// say so on the screen), and tell the machine's mixer.
function setSound(muted, announce) {
  speaker.setMuted(muted);
  showSound();
  if (machine) {
    guard(() => machine.set_muted(muted, announce));
  }
}

// ---------------------------------------------------------------------
// The theme
// ---------------------------------------------------------------------

/// The page's looks by the names ?theme= gives them, each with the style
/// sheet it adds to style.css. The default adds, and downloads, nothing.
const THEMES = new Map([['default', null], ['tv', 'theme-tv.css']]);
const THEME_KEY = 'rust-dos.theme';
const themeAsked = params.get('theme');
let theme = 'default';

/// What the player picked in this tab in place of the address's ?theme=,
/// which a reload (Save and restart is one) would bring back otherwise.
const themePickKey = `${THEME_KEY}.instead-of.${themeAsked}`;

function themePick() {
  try {
    return themeAsked === null ? null : sessionStorage.getItem(themePickKey);
  } catch {
    return null;
  }
}

/// The theme to show: the tab's pick, else the address's, else the one the
/// browser remembers. A name the page doesn't know gives the default.
function themeToShow(pick, asked, kept) {
  const name = pick ?? asked ?? kept;
  return THEMES.has(name) ? name : 'default';
}

function showTheme(name) {
  if (name === theme) {
    return;
  }
  theme = name;
  document.getElementById('theme-sheet')?.remove();
  const sheet = THEMES.get(name);
  if (sheet) {
    const link = document.createElement('link');
    link.id = 'theme-sheet';
    link.rel = 'stylesheet';
    link.href = sheet;
    // The on-screen keyboard's height isn't the stage's, which layout
    // follows by itself.
    link.addEventListener('load', () => layout());
    link.addEventListener('error', () => {
      if (link.isConnected) {
        toast(`${sheet} couldn't be loaded, so the page has its default look.`, 'warn');
        showTheme('default');
        markTheme();
      }
    });
    document.head.append(link);
  } else {
    layout();
  }
  orderButtons();
}

/// Where a theme stacks a dialog's buttons, as theme-tv.css does at this
/// width, the main one is on top: the buttons then go in the reverse
/// order, on the page too, so that Tab follows what is seen.
const stacksButtons = matchMedia('(max-width: 560px)');

function orderButtons() {
  const stacked = theme !== 'default' && stacksButtons.matches;
  const focused = document.activeElement;
  for (const actions of document.querySelectorAll('.dialog-actions')) {
    if (actions.classList.contains('stacked') !== stacked) {
      actions.classList.toggle('stacked', stacked);
      actions.append(...[...actions.children].reverse());
      // A button that is moved loses the focus.
      if (actions.contains(focused)) {
        focused.focus();
      }
    }
  }
}
stacksButtons.addEventListener('change', orderButtons);

showTheme(themeToShow(themePick(), themeAsked, remembered(THEME_KEY, 'default')));

/// Mark the theme that shows in the Theme dialog.
function markTheme() {
  for (const choice of $('theme-choice').querySelectorAll('input')) {
    choice.checked = choice.value === theme;
  }
}

function openTheme() {
  markTheme();
  $('theme-note').textContent = themeAsked === null
    ? 'This browser remembers the theme.'
    : "This browser remembers the theme. The page's address asks for one too, with ?theme=, and opens with that one in a new tab.";
  openDialog($('theme'));
}
$('open-theme').addEventListener('click', openTheme);
$('open-theme-too').addEventListener('click', openTheme);
$('theme-choice').addEventListener('change', (event) => {
  const name = event.target.value;
  remember(THEME_KEY, name);
  if (themeAsked !== null) {
    try {
      sessionStorage.setItem(themePickKey, name);
    } catch {
      // The pick then lasts until the page is loaded again.
    }
  }
  showTheme(name);
});

// The bar's buttons as a menu, which a theme's narrow bar has.
$('open-menu').addEventListener('click', () => {
  for (const item of $('menu').querySelectorAll('button')) {
    item.textContent = $(item.dataset.for).textContent;
  }
  openDialog($('menu'));
});
$('menu').addEventListener('click', (event) => {
  const item = event.target.closest('button');
  // A click beside the menu is one on the dialog itself.
  if (item || event.target === $('menu')) {
    $('menu').close();
  }
  if (item) {
    $(item.dataset.for).click();
  }
});

// ---------------------------------------------------------------------
// The screen
// ---------------------------------------------------------------------

/// Size the canvas to fill the stage at the selected display ratio, or
/// the picture's native ratio. With WebGL it has the screen's
/// pixels, which the CRT shaders need, and is drawn again.
function layout() {
  const stage = $('stage');
  const style = getComputedStyle(stage);
  // The on-screen keyboard takes the bottom of the stage, and so do the
  // touch controls where a theme has them below the picture, not over it.
  const below = [$('osk'), $('touch')]
    .filter((part) => !part.hidden && getComputedStyle(part).gridRowStart !== '1')
    .reduce((height, part) => height + part.offsetHeight + parseFloat(style.rowGap || '0'), 0);
  const room = {
    width: stage.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight),
    height: stage.clientHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom) - below,
  };
  const ratios = { '4:3': 4 / 3, '5:4': 5 / 4, '16:10': 16 / 10, '16:9': 16 / 9 };
  const aspect = machine?.aspect() ?? 'none';
  const ratio = ratios[aspect] ?? (machine?.screen_width() ?? 640) / (machine?.screen_height() ?? 400);
  let width = room.width;
  let height = width / ratio;
  if (height > room.height) {
    height = room.height;
    width = height * ratio;
  }
  width = Math.max(0, Math.floor(width));
  height = Math.max(0, Math.floor(height));
  canvas.style.width = `${width}px`;
  canvas.style.height = `${height}px`;
  if (screenGl) {
    const scale = window.devicePixelRatio || 1;
    const pixels = { width: Math.max(1, Math.round(width * scale)), height: Math.max(1, Math.round(height * scale)) };
    if (canvas.width !== pixels.width || canvas.height !== pixels.height) {
      canvas.width = pixels.width;
      canvas.height = pixels.height;
    }
    screenGl.render();
  }
}

/// The screen's pixels change with the browser's zoom and between monitors.
function watchPixelRatio() {
  matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`).addEventListener(
    'change',
    () => {
      layout();
      watchPixelRatio();
    },
    { once: true },
  );
}

function draw() {
  const width = machine.screen_width();
  const height = machine.screen_height();
  // The pixels stay in the module's memory; the view is made anew each
  // time, as the memory can grow.
  if (screenGl) {
    const native = screenGl.native(machine.shader_width(), machine.shader_height());
    const sourceWidth = native ? machine.shader_width() : width;
    const sourceHeight = native ? machine.shader_height() : height;
    const pointer = native ? machine.shader_pixels() : machine.screen_pixels();
    const pixels = new Uint8Array(wasm.memory.buffer, pointer, sourceWidth * sourceHeight * 4);
    const overlay = native && machine.shader_overlay_visible() ? {
      pixels: new Uint8Array(wasm.memory.buffer, machine.shader_overlay_pixels(), width * height * 4),
      width,
      height,
      revision: machine.shader_overlay_revision(),
      rows: [machine.shader_overlay_top(), machine.shader_overlay_bottom()],
    } : null;
    const revision = native ? machine.shader_revision() : undefined;
    const damage = native ? new Uint32Array(wasm.memory.buffer,
      machine.shader_damage(), machine.shader_damage_count() * 4) : null;
    const doubled = native && sourceHeight !== height;
    if (screenGl.upload(pixels, sourceWidth, sourceHeight, overlay, revision, damage, doubled)) {
      layout();
    } else {
      screenGl.render();
    }
    return;
  }
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
    layout();
  }
  const pixels = new Uint8ClampedArray(wasm.memory.buffer, machine.screen_pixels(), width * height * 4);
  screen2d.putImageData(new ImageData(pixels, width, height), 0, 0);
}

/// The screen drawn with WebGL 2: the picture as a texture, shown through
/// the upscaler and the look the settings choose, whose shaders come from
/// the emulator (`shader_program`). Null where the browser has no WebGL 2.
function makeGlScreen() {
  const gl = canvas.getContext('webgl2', { alpha: false, antialias: false, depth: false, stencil: false });
  if (!gl) {
    return null;
  }
  let texture;
  let overlayTexture;
  let overlayVisible = false;
  let vao;
  /// The looks compiled so far, by name; null for one that doesn't work.
  let programs;
  /// The picture's size, once there is one.
  let frame;
  let overlayFrame;
  /// The cached passes of `cachedUpscaler`, or null where they don't work.
  let upscalerCache = null;
  let cachedUpscaler = 'none';
  let look = 'none';
  /// What scales the native picture 2x before the look.
  let upscaler = 'none';
  /// Whether the native picture's pixels are doubled on the screen.
  let frameDoubled = false;
  /// The `filter` setting: sharp, hard or linear.
  let scaling = 'sharp';
  /// A monochrome tube, whose phosphor is one colour: no colour mask.
  let mono = false;
  /// How far the CRT look's tube bends, across and down, and how much
  /// light spreads around bright parts.
  let curvature = [0, 0];
  let glow = 0;

  function setUp() {
    overlayTexture = gl.createTexture();
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, overlayTexture);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4));
    overlayVisible = false;
    overlayFrame = null;
    gl.activeTexture(gl.TEXTURE0);
    texture = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    // The vertex shader makes its triangle from the vertex number.
    vao = gl.createVertexArray();
    programs = new Map();
    frame = null;
    upscalerCache = null;
    cachedUpscaler = 'none';
  }

  function compile(name) {
    const sources = shader_program(name);
    const program = gl.createProgram();
    const shaders = [gl.VERTEX_SHADER, gl.FRAGMENT_SHADER].map((type, i) => {
      const shader = gl.createShader(type);
      gl.shaderSource(shader, sources[i]);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
      return shader;
    });
    gl.linkProgram(program);
    const linked = gl.getProgramParameter(program, gl.LINK_STATUS);
    if (!linked) {
      const logs = shaders.map((shader) => gl.getShaderInfoLog(shader));
      console.warn(`The ${name} shader doesn't work here:`, gl.getProgramInfoLog(program), ...logs);
    }
    for (const shader of shaders) {
      gl.deleteShader(shader);
    }
    if (!linked) {
      gl.deleteProgram(program);
      return null;
    }
    gl.useProgram(program);
    gl.uniform1i(gl.getUniformLocation(program, 'u_frame'), 0);
    gl.uniform1i(gl.getUniformLocation(program, 'u_overlay'), 1);
    gl.uniform1i(gl.getUniformLocation(program, 'u_corners'), 2);
    return {
      program,
      source: gl.getUniformLocation(program, 'u_source'),
      output: gl.getUniformLocation(program, 'u_output'),
      mask: gl.getUniformLocation(program, 'u_mask'),
      curvature: gl.getUniformLocation(program, 'u_curvature'),
      glow: gl.getUniformLocation(program, 'u_glow'),
      line: gl.getUniformLocation(program, 'u_line'),
      overlay: gl.getUniformLocation(program, 'u_overlay_enabled'),
      unflipped: gl.getUniformLocation(program, 'u_unflipped'),
      sharp: gl.getUniformLocation(program, 'u_sharp'),
    };
  }

  function program(name) {
    if (!programs.has(name)) {
      programs.set(name, compile(name));
      if (!programs.get(name) && !gl.isContextLost() && !name.includes('-')) {
        toast(`The ${name} shader doesn't work in this browser.`, 'warn');
      }
    }
    return programs.get(name);
  }

  /// Set the texture's filter: the CRT looks read its mipmap. The
  /// picture without one is read linearly when it is sharp or smooth (the
  /// plain look moves where it samples for a sharp one, `u_sharp`), and
  /// from the nearest texel when it is hard.
  function filter() {
    const mipmaps = look !== 'none';
    const magnify = mipmaps || scaling !== 'hard' ? gl.LINEAR : gl.NEAREST;
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, mipmaps ? gl.LINEAR_MIPMAP_LINEAR : magnify);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, magnify);
    if (mipmaps && frame) {
      gl.generateMipmap(gl.TEXTURE_2D);
    }
  }

  function discardTarget(target) {
    if (target) {
      gl.deleteFramebuffer(target.framebuffer);
      gl.deleteTexture(target.texture);
    }
  }

  function makeTarget(width, height) {
    const texture = gl.createTexture();
    const framebuffer = gl.createFramebuffer();
    try {
      if (!texture || !framebuffer) throw new Error('Could not create an upscaler target');
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, texture);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
      gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, framebuffer);
      gl.framebufferTexture2D(gl.DRAW_FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, 0);
      const complete = gl.checkFramebufferStatus(gl.DRAW_FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE;
      const error = gl.getError();
      if (!complete || error !== gl.NO_ERROR) throw new Error('Incomplete upscaler framebuffer');
      return { texture, framebuffer, width, height };
    } catch (error) {
      if (framebuffer) gl.deleteFramebuffer(framebuffer);
      if (texture) gl.deleteTexture(texture);
      throw error;
    }
  }

  function addDamage(rects, rect) {
    let [x, y, w, h] = rect;
    for (let i = 0; i < rects.length;) {
      const [a, b, c, d] = rects[i];
      if ((x <= a + c && a <= x + w && y <= b + d && b <= y + h) || rects.length === 16) {
        const right = Math.max(x + w, a + c);
        const bottom = Math.max(y + h, b + d);
        x = Math.min(x, a);
        y = Math.min(y, b);
        w = right - x;
        h = bottom - y;
        rects.splice(i, 1);
        i = 0;
      } else {
        i++;
      }
    }
    rects.push([x, y, w, h]);
  }

  function sourceDamage(damage, width, height) {
    if (!damage?.length || damage.length % 4 || damage.length > 64) return null;
    // Full changes retain the ordinary upload and cache rebuild fast path.
    if (damage.length === 4 && damage[0] === 0 && damage[1] === 0
        && damage[2] === width && damage[3] === height) return null;
    const rects = [];
    for (let i = 0; i < damage.length; i += 4) {
      const rect = Array.from(damage.slice(i, i + 4));
      const [x, y, w, h] = rect;
      if (!rect.every(Number.isInteger) || x < 0 || y < 0 || w <= 0 || h <= 0
          || x + w > width || y + h > height) return null;
      addDamage(rects, rect);
    }
    return rects;
  }

  function drawPass(entry, target, unflipped, damage) {
    gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, target.framebuffer);
    gl.viewport(0, 0, target.width, target.height);
    gl.useProgram(entry.program);
    gl.uniform2f(entry.source, frame.width, frame.height);
    gl.uniform1i(entry.overlay, 0);
    gl.uniform1i(entry.unflipped, unflipped ? 1 : 0);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, texture);
    if (damage) {
      gl.enable(gl.SCISSOR_TEST);
      for (const [x, y, w, h] of damage) {
        // Corner storage includes the kernels outside the top/left edge.
        gl.scissor(...(unflipped ? [x * 2, y * 2, w * 2, h * 2] : [x, y, w + 1, h + 1]));
        gl.drawArrays(gl.TRIANGLES, 0, 3);
      }
      gl.disable(gl.SCISSOR_TEST);
    } else {
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    }
  }

  /// Whether the upscaler's 2x picture of the native size fits a texture.
  function holdsScaled(width, height) {
    return !!upscalerCache && width < upscalerCache.limit && height < upscalerCache.limit
      && width * 2 <= upscalerCache.limit && height * 2 <= upscalerCache.limit;
  }

  /// Do `work`, which draws into framebuffers of its own, without the
  /// raster state there was, and restore that and the framebuffer.
  function offscreen(work) {
    const framebuffer = gl.getParameter(gl.DRAW_FRAMEBUFFER_BINDING);
    const scissor = gl.getParameter(gl.SCISSOR_BOX);
    const states = [gl.BLEND, gl.DITHER, gl.SCISSOR_TEST].map(state => [state, gl.isEnabled(state)]);
    for (const [state] of states) gl.disable(state);
    try {
      return work();
    } finally {
      gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, framebuffer);
      gl.scissor(...scissor);
      for (const [state, enabled] of states) {
        if (enabled) gl.enable(state);
      }
      gl.activeTexture(gl.TEXTURE0);
    }
  }

  /// The picture at 2x with the overlays on it, as a texture with a mipmap
  /// and its rows in the frame's order, for a CRT look to read.
  function composedPicture() {
    const cache = upscalerCache;
    const { texture: base } = preparePicture(true);
    return offscreen(() => {
      cache.composed ||= makeTarget(frame.width * 2, frame.height * 2);
      const target = cache.composed;
      const entry = cache.display;
      gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, target.framebuffer);
      gl.viewport(0, 0, target.width, target.height);
      gl.useProgram(entry.program);
      gl.uniform1i(entry.overlay, overlayVisible ? 1 : 0);
      gl.uniform1i(entry.unflipped, 1);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, overlayTexture);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, base);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      gl.bindTexture(gl.TEXTURE_2D, target.texture);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      gl.generateMipmap(gl.TEXTURE_2D);
      return target.texture;
    });
  }

  /// Bring the cached passes up to date, with the 2x picture where the
  /// canvas magnifies it or `forLook` asks for it, and return the program
  /// and the texture that show the picture.
  function preparePicture(forLook) {
    const cache = upscalerCache;
    const { width, height } = frame;
    if (width + 1 > cache.limit || height + 1 > cache.limit) {
      throw new Error('The corner texture exceeds the context limit');
    }
    const magnified = forLook || canvas.width >= width * 2 && canvas.height >= height * 2;
    const useCache = magnified && width * 2 <= cache.limit && height * 2 <= cache.limit;
    if (cache.width === width && cache.height === height && cache.cornersValid
        && !cache.cornerDamage.length && (!useCache || cache.scaledValid && !cache.scaledDamage.length)) {
      if (!useCache && cache.corners) {
        gl.activeTexture(gl.TEXTURE2);
        gl.bindTexture(gl.TEXTURE_2D, cache.corners.texture);
      }
      return useCache ? { entry: cache.display, texture: cache.scaled.texture }
        : { entry: cache.resolve, texture };
    }
    return offscreen(() => {
      if (cache.width !== width || cache.height !== height) {
        discardTarget(cache.corners);
        discardTarget(cache.scaled);
        discardTarget(cache.composed);
        cache.corners = cache.scaled = cache.composed = null;
        cache.width = width;
        cache.height = height;
        cache.cornersValid = cache.scaledValid = false;
        cache.cornerDamage.length = cache.scaledDamage.length = 0;
      }
      // xBRZ's 2x pass reads the corners between the pixels.
      if (cache.classify) {
        // The extra row and column preserve kernels outside the top/left.
        cache.corners ||= makeTarget(width + 1, height + 1);
        if (!cache.cornersValid || cache.cornerDamage.length) {
          drawPass(cache.classify, cache.corners, false, cache.cornersValid ? cache.cornerDamage : null);
        }
        gl.activeTexture(gl.TEXTURE2);
        gl.bindTexture(gl.TEXTURE_2D, cache.corners.texture);
      }
      cache.cornersValid = true;
      cache.cornerDamage.length = 0;
      if (useCache) {
        cache.scaled ||= makeTarget(width * 2, height * 2);
        if (!cache.scaledValid || cache.scaledDamage.length) {
          drawPass(cache.resolve, cache.scaled, true, cache.scaledValid ? cache.scaledDamage : null);
          cache.scaledValid = true;
          cache.scaledDamage.length = 0;
        }
        return { entry: cache.display, texture: cache.scaled.texture };
      }
      return { entry: cache.resolve, texture };
    });
  }

  function discardCache() {
    discardTarget(upscalerCache?.corners);
    discardTarget(upscalerCache?.scaled);
    discardTarget(upscalerCache?.composed);
    upscalerCache = null;
  }

  function dropCache(instead, error) {
    console.warn(`${upscaler} cache unavailable; ${instead}`, error);
    discardCache();
  }

  canvas.addEventListener('webglcontextlost', (event) => event.preventDefault());
  canvas.addEventListener('webglcontextrestored', () => {
    setUp();
    if (machine) {
      shownLook = undefined;
      showPicture();
      draw();
    }
  });
  setUp();

  return {
    /// Whether `upload` takes the native picture, of `width` by `height`
    /// pixels, and its overlays apart, for the upscaler. A CRT look reads
    /// the 2x picture from a texture, and without one that can hold it
    /// draws the composed screen.
    native(width, height) {
      return upscaler !== 'none' && (look === 'none' || holdsScaled(width, height));
    },

    /// Draw through the look `name`, or the plain picture scaled as
    /// `filterName` says (sharp, hard or linear), on a colour or a
    /// monochrome (`isMono`) tube that bends and glows as `bend` and
    /// `shine` say, after the upscaler `upscalerName`. One that doesn't
    /// compile is left out.
    select(name, filterName, isMono, bend, shine, upscalerName = 'none') {
      look = program(name) ? name : 'none';
      upscaler = upscalerName !== 'none' && program(upscalerName) ? upscalerName : 'none';
      scaling = filterName;
      mono = isMono;
      curvature = bend;
      glow = shine;
      program(look);
      if (upscaler !== 'none' && cachedUpscaler !== upscaler) {
        discardCache();
        cachedUpscaler = upscaler;
        const passes = upscaler === 'xbrz' ? ['resolve', 'display', 'corners'] : ['resolve', 'display'];
        const entries = passes.map((pass) => program(`${upscaler}-${pass}`));
        upscalerCache = entries.every(Boolean) ? {
          resolve: entries[0], display: entries[1], classify: entries[2],
          limit: Math.min(gl.getParameter(gl.MAX_TEXTURE_SIZE), ...gl.getParameter(gl.MAX_VIEWPORT_DIMS)),
          cornersValid: false, scaledValid: false,
          cornerDamage: [], scaledDamage: [],
        } : null;
        if (!upscalerCache) console.warn(`${upscaler} cache unavailable; using the direct shader`);
      }
      // The look's program for the upscaler's picture.
      if (upscaler !== 'none' && look !== 'none' && upscalerCache && !program(`${look}-upscaled`)) {
        dropCache('drawing without the upscaler', `the ${look} shader for its picture doesn't compile`);
      }
      filter();
    },

    /// Take the picture's pixels (RGBA). `doubled`: the screen shows each
    /// of these native pixels twice as wide and high. Returns whether its
    /// size changed.
    upload(pixels, width, height, overlay = null, revision, damage, doubled = false) {
      overlayVisible = overlay !== null;
      frameDoubled = doubled;
      if (overlayVisible) {
        gl.activeTexture(gl.TEXTURE1);
        gl.bindTexture(gl.TEXTURE_2D, overlayTexture);
        const resized = overlayFrame?.width !== overlay.width || overlayFrame?.height !== overlay.height;
        if (resized) {
          gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, overlay.width, overlay.height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
        }
        if (resized || overlay.revision === undefined || overlayFrame?.revision !== overlay.revision) {
          // The latest band is safe only when no overlay revision was missed.
          const sequential = !resized && overlay.rows && overlayFrame?.revision !== undefined
            && overlay.revision === ((overlayFrame.revision + 1) >>> 0);
          const [top, bottom] = sequential ? overlay.rows : [0, overlay.height];
          const rowBytes = overlay.width * 4;
          gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, top, overlay.width, bottom - top,
            gl.RGBA, gl.UNSIGNED_BYTE, overlay.pixels.subarray(top * rowBytes, bottom * rowBytes));
        }
        if (resized) overlayFrame = { width: overlay.width, height: overlay.height };
        overlayFrame.revision = overlay.revision;
      }
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, texture);
      const resized = frame?.width !== width || frame?.height !== height;
      if (resized) {
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
      }
      if (resized || revision === undefined || frame?.revision !== revision) {
        const sequential = !resized && revision !== undefined && frame?.revision !== undefined
          && revision === ((frame.revision + 1) >>> 0);
        const rects = sequential ? sourceDamage(damage, width, height) : null;
        if (rects) {
          gl.pixelStorei(gl.UNPACK_ROW_LENGTH, width);
          try {
            for (const [x, y, w, h] of rects) {
              gl.texSubImage2D(gl.TEXTURE_2D, 0, x, y, w, h, gl.RGBA, gl.UNSIGNED_BYTE,
                pixels.subarray((y * width + x) * 4));
            }
          } finally {
            gl.pixelStorei(gl.UNPACK_ROW_LENGTH, 0);
          }
        } else {
          gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
        }
        if (upscalerCache) {
          if (rects) {
            for (const [x, y, w, h] of rects) {
              // Resolve reads a five-pixel neighborhood around its source.
              const left = Math.max(0, x - 2), top = Math.max(0, y - 2);
              const right = Math.min(width, x + w + 2), bottom = Math.min(height, y + h + 2);
              const expanded = [left, top, right - left, bottom - top];
              if (upscalerCache.cornersValid) addDamage(upscalerCache.cornerDamage, expanded);
              if (upscalerCache.scaledValid) addDamage(upscalerCache.scaledDamage, expanded);
            }
          } else {
            upscalerCache.cornersValid = upscalerCache.scaledValid = false;
            upscalerCache.cornerDamage.length = upscalerCache.scaledDamage.length = 0;
          }
        }
      }
      if (resized) frame = { width, height };
      frame.revision = revision;
      if (look !== 'none') {
        gl.generateMipmap(gl.TEXTURE_2D);
      }
      return resized;
    },

    /// Draw the picture over the whole canvas.
    render() {
      const direct = look === 'none' && upscaler !== 'none';
      let entry = programs.get(direct ? upscaler : look);
      if (!frame || !frame.width || !frame.height || !entry || gl.isContextLost()) {
        return;
      }
      gl.bindVertexArray(vao);
      let source = texture;
      // The size of `source`, and how many of its rows make a CRT line.
      let [width, height, line] = [frame.width, frame.height, 1];
      const upscaled = this.native(width, height) && look !== 'none' && frame.revision !== undefined;
      if (upscaled) {
        try {
          source = composedPicture();
          entry = programs.get(`${look}-upscaled`);
          width *= 2;
          height *= 2;
          // As `upscaled_line` in shader.rs.
          line = frameDoubled ? 1 : 2;
        } catch (error) {
          dropCache('drawing without the upscaler', error);
          // The composed screen takes the native picture's place.
          draw();
          return;
        }
      }
      if (direct && upscalerCache
          && canvas.width >= frame.width && canvas.height >= frame.height
          && frame.width < upscalerCache.limit && frame.height < upscalerCache.limit) {
        try {
          const prepared = preparePicture(false);
          entry = prepared.entry;
          source = prepared.texture;
        } catch (error) {
          dropCache('using the direct shader', error);
        }
      }
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.useProgram(entry.program);
      gl.uniform2f(entry.source, width, height);
      gl.uniform2f(entry.output, canvas.width, canvas.height);
      gl.uniform1f(entry.mask, mono ? 0 : 1);
      gl.uniform2f(entry.curvature, curvature[0], curvature[1]);
      gl.uniform1f(entry.glow, glow);
      gl.uniform1f(entry.line, line);
      gl.uniform1i(entry.overlay, direct && overlayVisible ? 1 : 0);
      gl.uniform1i(entry.unflipped, 0);
      gl.uniform1i(entry.sharp, scaling === 'sharp' ? 1 : 0);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, overlayTexture);
      gl.bindVertexArray(vao);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, source);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
  };
}

// ---------------------------------------------------------------------
// The machine's frames
// ---------------------------------------------------------------------

let frames = 0;
let lastStatus = 0;

/// The standard gamepad's buttons the game port takes, in the order of the
/// bits `Machine.set_gamepad` has them: A, B, X, Y, then the D-pad's up,
/// down, left and right.
const PAD_BUTTONS = [0, 1, 2, 3, 12, 13, 14, 15];
/// Whether the machine had a gamepad in each slot at the last frame.
const padsShown = [false, false];

/// Hand the machine the first two gamepads for the game port, the touch
/// controls after the real ones while they are the joystick.
/// The gamepads, or none where the page may not use them: a frame without
/// allow="gamepad" gets an error.
function gamepads() {
  try {
    return [...(navigator.getGamepads?.() ?? [])];
  } catch {
    return [];
  }
}

function pollGamepads() {
  const pads = gamepads()
    .filter((pad) => pad?.connected)
    .map((pad) => ({
      axes: pad.axes.slice(0, 4),
      buttons: PAD_BUTTONS.reduce((bits, index, bit) => (pad.buttons[index]?.pressed ? bits | (1 << bit) : bits), 0),
    }));
  const touch = touchGamepad();
  if (touch) {
    pads.push(touch);
  }
  for (let slot = 0; slot < 2; slot++) {
    const pad = pads[slot];
    if (!pad) {
      if (padsShown[slot]) {
        machine.set_gamepad(slot, false, [], 0);
        padsShown[slot] = false;
      }
      continue;
    }
    machine.set_gamepad(slot, true, pad.axes, pad.buttons);
    padsShown[slot] = true;
  }
}

window.addEventListener('gamepadconnected', (event) => toast(`Gamepad: ${event.gamepad.id}`));
window.addEventListener('gamepaddisconnected', (event) => toast(`Gamepad unplugged: ${event.gamepad.id}`));

/// Whether a call of frame() waits for the next animation frame.
let framing = false;

function frame(now) {
  framing = false;
  if (halted) {
    return;
  }
  framing = true;
  requestAnimationFrame(frame);
  // The machine waits while a dialog is open, as it does under the rust-dos
  // program's settings window.
  if (document.querySelector('dialog[open]')) {
    return;
  }
  try {
    pollGamepads();
    const changed = machine.run_frame(speaker.queued());
    speaker.play(machine.take_sound());
    if (changed) {
      draw();
    }
    // The built-in Windows' cursor is drawn in the picture, so the
    // browser's pointer would show twice, and a program that hid
    // Windows' cursor shows none or its own.
    canvas.classList.toggle('hidden-pointer', machine.hides_pointer());
    if (bridge.open) {
      runWaitingCommands();
      tellProgram();
    }
    showActivity(machine.take_drive_activity(), now);
    // DOSCONFIG opens the settings window.
    if (machine.settings_open() !== settingsShown) {
      syncSettings();
    }
    if (machine.exit_requested()) {
      saveC();
      halt('DOS was shut down with EXIT.');
      return;
    }
  } catch (error) {
    crash(error);
    return;
  }
  frames++;
  if (now - lastStatus >= 1000) {
    const fps = Math.round((frames * 1000) / (now - lastStatus));
    $('speed').textContent = `${machine.cycles().toLocaleString('en-US')} cycles/ms · ${fps} fps`;
    frames = 0;
    lastStatus = now;
  }
}

function halt(message) {
  halted = true;
  bridge.emit('halted', { message });
  document.exitPointerLock?.();
  $('halt-message').textContent = message;
  $('halt').hidden = false;
}

function crash(error) {
  console.error(error);
  halt(`The emulator stopped: ${error.message ?? error}. Changes to C: from the last few seconds may be lost.`);
}

/// Save C: and load the page again, which makes a new machine. The machine
/// stops first, so that nothing writes C: during the save. If C: can't be
/// saved, the machine goes on and the page says so. Returns whether the
/// page reloads.
async function restart() {
  halted = true;
  await saveC();
  if (saveFailed) {
    halted = false;
    if (!framing) {
      framing = true;
      requestAnimationFrame(frame);
    }
    toast("The machine isn't restarted, so that what C: couldn't save isn't lost.", 'warn');
    return false;
  }
  location.reload();
  return true;
}

// ---------------------------------------------------------------------
// Keyboard and mouse
// ---------------------------------------------------------------------

function forPage(target) {
  return target instanceof Element && target.closest('input, textarea, select, dialog[open]');
}

function guard(action) {
  if (!machine || halted) {
    return false;
  }
  try {
    return action();
  } catch (error) {
    crash(error);
    return false;
  }
}

window.addEventListener('keydown', (event) => {
  // Before DOS starts (?autostart=0 waits on Start), keys work the page.
  if (!machine || !booted || halted || forPage(event.target) || document.querySelector('dialog[open]')) {
    return;
  }
  speaker.start();
  // Ctrl+F12 opens and closes the settings window, Ctrl+Shift+F12 shows
  // and hides the performance overlay, and Ctrl+F10 lets go of the mouse,
  // as in the rust-dos program (and DOSBox).
  if (event.ctrlKey && event.shiftKey && !event.altKey && event.code === 'F12') {
    event.preventDefault();
    if (!event.repeat) {
      guard(() => machine.toggle_overlay());
    }
    return;
  }
  if (event.ctrlKey && !event.altKey && event.code === 'F12') {
    event.preventDefault();
    if (!event.repeat) {
      settingsInput(() => machine.toggle_settings());
    }
    return;
  }
  if (event.ctrlKey && event.code === 'F10') {
    event.preventDefault();
    document.exitPointerLock?.();
    return;
  }
  // Ctrl+F1 saves the machine to the current slot, Ctrl+F2 loads it, and
  // Ctrl+F3 and Ctrl+Shift+F3 pick another; Ctrl+F9 shows them all in the
  // settings window, as in the rust-dos program.
  if (event.ctrlKey && !event.altKey && ['F1', 'F2', 'F3'].includes(event.code)) {
    event.preventDefault();
    if (!event.repeat) {
      guard(() => machine.state_hotkey(Number(event.code.slice(1)), event.shiftKey));
      keepStates();
    }
    return;
  }
  if (event.ctrlKey && !event.altKey && event.code === 'F9') {
    event.preventDefault();
    if (!event.repeat) {
      settingsInput(() => machine.show_states());
    }
    return;
  }
  // Alt+Pause pauses the machine, holding Alt+F12 runs it fast, Ctrl+F11
  // and Ctrl+Shift+F11 slow the CPU down and speed it up, and Ctrl+F8 turns
  // the sound off and on.
  if (event.altKey && !event.ctrlKey && event.code === 'Pause') {
    event.preventDefault();
    if (!event.repeat) {
      guard(() => machine.toggle_pause());
    }
    return;
  }
  if (event.altKey && !event.ctrlKey && event.code === 'F12') {
    event.preventDefault();
    guard(() => machine.set_fast_forward(true));
    return;
  }
  if (event.ctrlKey && !event.altKey && event.code === 'F11') {
    event.preventDefault();
    guard(() => machine.step_speed(event.shiftKey));
    return;
  }
  // Ctrl+F5 saves a screenshot and Ctrl+F7 records video, as the buttons
  // do (and as in the rust-dos program).
  if (event.ctrlKey && !event.altKey && (event.code === 'F5' || event.code === 'F7')) {
    event.preventDefault();
    if (!event.repeat) {
      if (event.code === 'F5') {
        screenshot();
      } else {
        toggleRecording();
      }
    }
    return;
  }
  if (event.ctrlKey && !event.altKey && event.code === 'F8') {
    event.preventDefault();
    if (!event.repeat) {
      setSound(!speaker.muted, true);
    }
    return;
  }
  // The system's and the browser's shortcuts.
  if (event.metaKey) {
    return;
  }
  // The settings window has the keyboard while it is open.
  if (settingsShown) {
    if (event.code !== 'F11') {
      event.preventDefault();
    }
    const ctrl = event.ctrlKey && !event.getModifierState('AltGraph');
    settingsInput(() => machine.settings_key(event.key, ctrl, event.shiftKey));
    return;
  }
  const taken = guard(() => machine.key_down(event.code, event.key, event.getModifierState('AltGraph')));
  // F11 still makes the browser full screen.
  if (taken && event.code !== 'F11') {
    event.preventDefault();
  }
});

window.addEventListener('keyup', (event) => {
  // Fast forward lasts while F12 is held.
  if (event.code === 'F12' && machine) {
    guard(() => machine.set_fast_forward(false));
  }
  if (guard(() => machine.key_up(event.code))) {
    event.preventDefault();
  }
});

function releaseInput() {
  guard(() => machine.release_input());
  guard(() => machine.set_fast_forward(false));
  buttonsDown.clear();
}

window.addEventListener('blur', releaseInput);

/// Where the mouse is on the screen, in its pixels. While the mouse is
/// captured, the page moves it by the mouse's motion.
const pointer = { x: 0, y: 0 };
const buttonsDown = new Set();

/// The right button held still for three seconds opens the settings
/// window (`mouse_menu_hold`), for a TV or a remote without F12: the
/// pending hold, and how far the mouse moved meanwhile.
const MENU_HOLD_MS = 3000;
const MENU_HOLD_TRAVEL = 8;
let menuHold = null;

function menuHoldPress() {
  menuHoldCancel();
  if (!guard(() => machine.mouse_menu_hold())) {
    return;
  }
  const hold = { travel: 0 };
  hold.timer = setTimeout(() => {
    menuHold = null;
    if (buttonsDown.delete(2)) {
      guard(() => machine.mouse_button(2, false));
    }
    openSettings();
  }, MENU_HOLD_MS);
  menuHold = hold;
}

function menuHoldMove(event) {
  if (menuHold) {
    menuHold.travel += Math.abs(event.movementX) + Math.abs(event.movementY);
    if (menuHold.travel > MENU_HOLD_TRAVEL) {
      menuHoldCancel();
    }
  }
}

function menuHoldCancel() {
  if (menuHold) {
    clearTimeout(menuHold.timer);
    menuHold = null;
  }
}
const captured = () => document.pointerLockElement === canvas;

/// The screen pixel under the mouse, through the curve of a curved CRT
/// shader.
function screenPoint(event) {
  const rect = canvas.getBoundingClientRect();
  const [x, y] = machine.frame_point((event.clientX - rect.left) / rect.width, (event.clientY - rect.top) / rect.height);
  return { x, y };
}

function movePointer(event) {
  if (!machine || halted) {
    return;
  }
  if (captured()) {
    // The motion in screen pixels: the program's mickeys keep counting at
    // the edges, where the cursor stops.
    const rect = canvas.getBoundingClientRect();
    const width = machine.screen_width();
    const height = machine.screen_height();
    const dx = (event.movementX * width) / rect.width;
    const dy = (event.movementY * height) / rect.height;
    pointer.x = Math.min(Math.max(pointer.x + dx, 0), width - 1);
    pointer.y = Math.min(Math.max(pointer.y + dy, 0), height - 1);
    guard(() => machine.mouse_move_by(dx, dy));
    return;
  }
  Object.assign(pointer, screenPoint(event));
  guard(() => machine.mouse_move(pointer.x, pointer.y));
}

canvas.addEventListener('pointermove', (event) => {
  // The machine's mouse is still while the settings window is open.
  if (settingsShown) {
    return;
  }
  if (event.pointerType === 'touch') {
    trackpadMove(event);
  } else {
    menuHoldMove(event);
    movePointer(event);
  }
});

canvas.addEventListener('pointerdown', (event) => {
  speaker.start();
  if (!machine || halted) {
    return;
  }
  event.preventDefault();
  // Clicks on the settings window go to it (see below).
  if (settingsShown) {
    return;
  }
  // A finger works the mouse as a trackpad does.
  if (event.pointerType === 'touch') {
    canvas.setPointerCapture(event.pointerId);
    trackpadDown(event);
    return;
  }
  if (event.button === 2) {
    menuHoldPress();
  }
  // A program using the mouse gets it captured by a click, which it
  // doesn't see, as in DOSBox.
  if (event.pointerType === 'mouse' && !captured() && guard(() => machine.mouse_installed())) {
    Object.assign(pointer, screenPoint(event));
    try {
      canvas.requestPointerLock()?.catch?.(() => {});
    } catch {
      // Without capture the mouse still works, up to the screen's edges.
    }
    return;
  }
  movePointer(event);
  buttonsDown.add(event.button);
  guard(() => machine.mouse_button(event.button, true));
});

window.addEventListener('pointerup', (event) => {
  if (event.pointerType === 'touch') {
    trackpadUp(event);
    return;
  }
  if (event.button === 2) {
    menuHoldCancel();
  }
  if (buttonsDown.delete(event.button)) {
    guard(() => machine.mouse_button(event.button, false));
  }
});

canvas.addEventListener('contextmenu', (event) => event.preventDefault());
canvas.addEventListener('pointercancel', (event) => {
  if (event.pointerType === 'touch') {
    trackpadCancel(event);
  }
});

// The settings window takes clicks when they end, not as they start: its
// Insert opens the file picker, which a touch may do only once it ends.
canvas.addEventListener('click', (event) => {
  if (settingsShown && event.button === 0) {
    const { x, y } = screenPoint(event);
    settingsInput(() => machine.settings_click(x, y));
  }
});

/// Wheel travel short of a notch.
let wheelTravel = 0;

canvas.addEventListener(
  'wheel',
  (event) => {
    if (!settingsShown) {
      return;
    }
    event.preventDefault();
    wheelTravel += event.deltaY * (WHEEL_UNITS[event.deltaMode] ?? 1);
    const notches = Math.trunc(wheelTravel / WHEEL_NOTCH);
    if (notches) {
      wheelTravel -= notches * WHEEL_NOTCH;
      // Up is more than 0 for the window.
      settingsInput(() => machine.settings_wheel(-notches));
    }
  },
  { passive: false },
);

document.addEventListener('pointerlockchange', () => {
  canvas.classList.toggle('captured', captured());
  $('mouse-hint').hidden = !captured();
});


// ---------------------------------------------------------------------
// Touch controls and the on-screen keyboard
// ---------------------------------------------------------------------

const TOUCH_KEY = 'rust-dos.touch';
const KEYBOARD_KEY = 'rust-dos.keyboard';
const PAD_MODE_KEY = 'rust-dos.pad-mode';
/// A phone or a tablet: the touch controls show from the start.
const coarsePointer = matchMedia('(pointer: coarse)').matches;

/// The D-pad and the buttons as keys: the arrows, and Enter, Space, Ctrl
/// and Alt (the buttons' order is the joystick's buttons 1 to 4).
const DPAD_KEYS = { up: 'ArrowUp', down: 'ArrowDown', left: 'ArrowLeft', right: 'ArrowRight' };
const PAD_KEYS = ['Enter', 'Space', 'ControlLeft', 'AltLeft'];

/// The touch controls: whether they show, whether they are keys or the
/// joystick, and the directions and buttons held.
const touchPad = {
  shown: false,
  joystick: remembered(PAD_MODE_KEY, 'keys') === 'joystick',
  directions: new Set(),
  buttons: new Set(),
};

/// The touch controls as a gamepad for `pollGamepads`, while they are the
/// joystick: the D-pad's axes and the buttons' bits.
function touchGamepad() {
  if (!touchPad.shown || !touchPad.joystick) {
    return null;
  }
  const d = touchPad.directions;
  const axes = [(d.has('right') ? 1 : 0) - (d.has('left') ? 1 : 0), (d.has('down') ? 1 : 0) - (d.has('up') ? 1 : 0), 0, 0];
  const buttons = [...touchPad.buttons].reduce((bits, button) => bits | (1 << button), 0);
  return { axes, buttons };
}

/// A key of the touch controls or the on-screen keyboard went down or up:
/// to the settings window while it is open, else to DOS.
function touchKey(code, down) {
  speaker.start();
  if (settingsShown) {
    if (down) {
      settingsInput(() => machine.settings_key(settingsKeyName(code), osk.latched.has('ControlLeft') || osk.latched.has('ControlRight'), shiftLatched()));
    }
    return;
  }
  guard(() => (down ? machine.key_down(code, '', false) : machine.key_up(code)));
}

/// Hold the D-pad's `directions` from now on.
function setDirections(directions) {
  const before = touchPad.directions;
  touchPad.directions = directions;
  for (const [name, code] of Object.entries(DPAD_KEYS)) {
    const now = directions.has(name);
    $('dpad').querySelector(`.${name}`).classList.toggle('down-now', now);
    if (!touchPad.joystick && now !== before.has(name)) {
      touchKey(code, now);
    }
  }
}

/// The directions of a touch at (`x`, `y`) on the D-pad: eight of them,
/// none in its middle.
function dpadDirections(x, y) {
  const rect = $('dpad').getBoundingClientRect();
  const dx = (x - rect.left) / rect.width - 0.5;
  const dy = (y - rect.top) / rect.height - 0.5;
  const directions = new Set();
  if (Math.hypot(dx, dy) < 0.12) {
    return directions;
  }
  const angle = Math.atan2(dy, dx);
  const sector = Math.round(angle / (Math.PI / 4));
  // Sectors from the right, clockwise (down is +y): 0 right, 2 down.
  const names = { 0: ['right'], 1: ['right', 'down'], 2: ['down'], 3: ['down', 'left'], 4: ['left'], '-4': ['left'], '-3': ['left', 'up'], '-2': ['up'], '-1': ['up', 'right'] };
  for (const name of names[sector] ?? []) {
    directions.add(name);
  }
  return directions;
}

function setUpDpad() {
  const dpad = $('dpad');
  dpad.addEventListener('pointerdown', (event) => {
    event.preventDefault();
    speaker.start();
    dpad.setPointerCapture(event.pointerId);
    setDirections(dpadDirections(event.clientX, event.clientY));
  });
  dpad.addEventListener('pointermove', (event) => {
    if (dpad.hasPointerCapture(event.pointerId)) {
      setDirections(dpadDirections(event.clientX, event.clientY));
    }
  });
  for (const type of ['pointerup', 'pointercancel']) {
    dpad.addEventListener(type, () => setDirections(new Set()));
  }
}

/// A button that is held while touched: `press` and `release` run as it
/// goes down and comes up.
function holdButton(button, press, release) {
  let held = false;
  button.addEventListener('pointerdown', (event) => {
    event.preventDefault();
    speaker.start();
    button.setPointerCapture(event.pointerId);
    if (!held) {
      held = true;
      button.classList.add('down-now');
      press();
    }
  });
  const up = () => {
    if (held) {
      held = false;
      button.classList.remove('down-now');
      release();
    }
  };
  button.addEventListener('pointerup', up);
  button.addEventListener('pointercancel', up);
  button.addEventListener('contextmenu', (event) => event.preventDefault());
}

function setUpPadButtons() {
  for (const button of document.querySelectorAll('.pad-button')) {
    const index = Number(button.dataset.button);
    holdButton(
      button,
      () => {
        touchPad.buttons.add(index);
        if (!touchPad.joystick) {
          touchKey(PAD_KEYS[index], true);
        }
      },
      () => {
        touchPad.buttons.delete(index);
        if (!touchPad.joystick) {
          touchKey(PAD_KEYS[index], false);
        }
      },
    );
  }
  holdButton($('pad-esc'), () => touchKey('Escape', true), () => touchKey('Escape', false));
  $('pad-mode').addEventListener('click', () => {
    // Let go of everything held as keys or as the joystick first.
    setDirections(new Set());
    for (const index of touchPad.buttons) {
      if (!touchPad.joystick) {
        touchKey(PAD_KEYS[index], false);
      }
    }
    touchPad.buttons.clear();
    touchPad.joystick = !touchPad.joystick;
    remember(PAD_MODE_KEY, touchPad.joystick ? 'joystick' : 'keys');
    showPadMode();
    toast(touchPad.joystick ? 'The D-pad and buttons are the joystick' : 'The D-pad and buttons are the arrow keys, Enter, Space, Ctrl and Alt');
  });
}

function showPadMode() {
  $('pad-mode').textContent = touchPad.joystick ? 'Joystick' : 'Keys';
  $('pad-mode').setAttribute('aria-pressed', String(touchPad.joystick));
  const labels = touchPad.joystick ? ['1', '2', '3', '4'] : ['Enter', 'Space', 'Ctrl', 'Alt'];
  for (const button of document.querySelectorAll('.pad-button')) {
    button.textContent = labels[Number(button.dataset.button)];
  }
}

function showTouch(shown) {
  touchPad.shown = shown;
  $('touch').hidden = !shown;
  $('touch-toggle').setAttribute('aria-pressed', String(shown));
  remember(TOUCH_KEY, shown ? 'on' : 'off');
  layout();
  if (!shown) {
    setDirections(new Set());
    touchPad.buttons.clear();
  }
}

// The on-screen keyboard: a PC keyboard's keys by their
// `KeyboardEvent.code`, with what they type and, shifted, what else.
// Widths are in keys.
const OSK_ROWS = [
  [['Esc', 'Escape'], ...Array.from({ length: 12 }, (_, i) => [`F${i + 1}`, `F${i + 1}`])],
  [['`', 'Backquote', 1, '`', '~'], ...'1234567890'.split('').map((d, i) => [d, `Digit${d}`, 1, d, '!@#$%^&*()'[i]]), ['-', 'Minus', 1, '-', '_'], ['=', 'Equal', 1, '=', '+'], ['⌫', 'Backspace', 1.8]],
  [['Tab', 'Tab', 1.4], ...'QWERTYUIOP'.split('').map((c) => [c, `Key${c}`, 1, c.toLowerCase(), c]), ['[', 'BracketLeft', 1, '[', '{'], [']', 'BracketRight', 1, ']', '}'], ['\\', 'Backslash', 1.4, '\\', '|']],
  [['Caps', 'CapsLock', 1.7], ...'ASDFGHJKL'.split('').map((c) => [c, `Key${c}`, 1, c.toLowerCase(), c]), [';', 'Semicolon', 1, ';', ':'], ["'", 'Quote', 1, "'", '"'], ['Enter', 'Enter', 2.1]],
  [['Shift', 'ShiftLeft', 2.2], ...'ZXCVBNM'.split('').map((c) => [c, `Key${c}`, 1, c.toLowerCase(), c]), [',', 'Comma', 1, ',', '<'], ['.', 'Period', 1, '.', '>'], ['/', 'Slash', 1, '/', '?'], ['Shift', 'ShiftRight', 2.6]],
  [['Ctrl', 'ControlLeft', 1.5], ['Alt', 'AltLeft', 1.5], ['Space', 'Space', 6, ' ', ' '], ['Alt', 'AltRight', 1.5], ['Ctrl', 'ControlRight', 1.5]],
  [['Ins', 'Insert'], ['Del', 'Delete'], ['Home', 'Home'], ['End', 'End'], ['PgUp', 'PageUp'], ['PgDn', 'PageDown'], ['←', 'ArrowLeft'], ['↑', 'ArrowUp'], ['↓', 'ArrowDown'], ['→', 'ArrowRight']],
];
const MODIFIERS = new Set(['ShiftLeft', 'ShiftRight', 'ControlLeft', 'ControlRight', 'AltLeft', 'AltRight']);
/// The keyboard's keys by code, and the modifiers latched by a tap until
/// the next key.
const osk = { keys: new Map(), latched: new Set() };

const shiftLatched = () => osk.latched.has('ShiftLeft') || osk.latched.has('ShiftRight');

/// What the settings window takes for a key: its `KeyboardEvent.key`.
function settingsKeyName(code) {
  const key = osk.keys.get(code);
  if (key?.char !== undefined) {
    return shiftLatched() ? key.shifted : key.char;
  }
  return { Space: ' ' }[code] ?? code.replace(/Left$|Right$/, '');
}

/// Let go of the latched modifiers, after the key they were for.
function releaseLatched() {
  for (const code of osk.latched) {
    touchKey(code, false);
    osk.keys.get(code)?.button.classList.remove('latched');
  }
  osk.latched.clear();
}

function buildKeyboard() {
  const board = $('osk');
  for (const row of OSK_ROWS) {
    const line = document.createElement('div');
    line.className = 'osk-row';
    for (const [label, code, width = 1, char, shifted] of row) {
      const button = document.createElement('button');
      button.type = 'button';
      button.className = 'osk-key';
      button.tabIndex = -1;
      button.textContent = label;
      button.setAttribute('aria-label', code);
      button.style.setProperty('--width', String(width));
      osk.keys.set(code, { button, char, shifted });
      if (MODIFIERS.has(code)) {
        // A tap holds it for the next key; a second tap lets it go.
        button.addEventListener('pointerdown', (event) => {
          event.preventDefault();
          if (osk.latched.delete(code)) {
            button.classList.remove('latched');
            touchKey(code, false);
          } else {
            osk.latched.add(code);
            button.classList.add('latched');
            touchKey(code, true);
          }
        });
      } else {
        holdButton(
          button,
          () => touchKey(code, true),
          () => {
            touchKey(code, false);
            releaseLatched();
          },
        );
      }
      line.append(button);
    }
    board.append(line);
  }
}

function showKeyboard(shown) {
  $('osk').hidden = !shown;
  $('keyboard-toggle').setAttribute('aria-pressed', String(shown));
  remember(KEYBOARD_KEY, shown ? 'on' : 'off');
  if (!shown) {
    releaseLatched();
  }
  layout();
}

// The screen as a trackpad for the mouse: a finger moves it, a tap
// clicks, a tap with two fingers clicks the right button, and a finger
// held still for a moment holds the left button until it lifts.
const TAP_MS = 250;
const HOLD_MS = 450;
const TAP_TRAVEL = 8;
const trackpad = { touches: new Map(), fingers: 0, held: false, holdTimer: 0 };

function trackpadDown(event) {
  trackpad.touches.set(event.pointerId, { x: event.clientX, y: event.clientY, at: event.timeStamp, travel: 0 });
  trackpad.fingers = Math.max(trackpad.fingers, trackpad.touches.size);
  clearTimeout(trackpad.holdTimer);
  if (trackpad.touches.size === 1) {
    trackpad.holdTimer = setTimeout(() => {
      const touch = trackpad.touches.get(event.pointerId);
      if (touch && touch.travel < TAP_TRAVEL && trackpad.touches.size === 1) {
        trackpad.held = true;
        guard(() => machine.mouse_button(0, true));
      }
    }, HOLD_MS);
  }
}

function trackpadMove(event) {
  const touch = trackpad.touches.get(event.pointerId);
  if (!touch) {
    return;
  }
  const dx = event.clientX - touch.x;
  const dy = event.clientY - touch.y;
  touch.x = event.clientX;
  touch.y = event.clientY;
  touch.travel += Math.hypot(dx, dy);
  // One finger moves the mouse, at the pace of the screen's pixels.
  if (trackpad.touches.size === 1) {
    const rect = canvas.getBoundingClientRect();
    guard(() => machine.mouse_move_by((dx * machine.screen_width()) / rect.width, (dy * machine.screen_height()) / rect.height));
  }
}

/// A touch the browser took over (a gesture): no click, and the button
/// held comes up.
function trackpadCancel(event) {
  trackpad.touches.delete(event.pointerId);
  clearTimeout(trackpad.holdTimer);
  if (trackpad.held && trackpad.touches.size === 0) {
    trackpad.held = false;
    guard(() => machine.mouse_button(0, false));
  }
  if (trackpad.touches.size === 0) {
    trackpad.fingers = 0;
  }
}

function trackpadUp(event) {
  const touch = trackpad.touches.get(event.pointerId);
  trackpad.touches.delete(event.pointerId);
  clearTimeout(trackpad.holdTimer);
  if (!touch) {
    return;
  }
  if (trackpad.held) {
    if (trackpad.touches.size === 0) {
      trackpad.held = false;
      guard(() => machine.mouse_button(0, false));
    }
  } else if (touch.travel < TAP_TRAVEL && event.timeStamp - touch.at < TAP_MS && trackpad.touches.size === 0) {
    // A click the program sees, held long enough for one that polls.
    const button = trackpad.fingers >= 2 ? 2 : 0;
    guard(() => machine.mouse_button(button, true));
    setTimeout(() => guard(() => machine.mouse_button(button, false)), 60);
  }
  if (trackpad.touches.size === 0) {
    trackpad.fingers = 0;
  }
}

function setUpTouch() {
  setUpDpad();
  setUpPadButtons();
  buildKeyboard();
  showPadMode();
  $('touch-toggle').addEventListener('click', () => showTouch(!touchPad.shown));
  $('keyboard-toggle').addEventListener('click', () => showKeyboard($('osk').hidden));
  showTouch(remembered(TOUCH_KEY, coarsePointer ? 'on' : 'off') === 'on');
  showKeyboard(remembered(KEYBOARD_KEY, 'off') === 'on');
}

// ---------------------------------------------------------------------
// C: in the browser's storage
// ---------------------------------------------------------------------

/// Pieces of C: written and not saved yet.
const unsaved = new Set();
/// Entries of the record of ?zip= copies (zipcopy.js) not saved yet, by
/// DOS path. They are saved with the pieces of C: that hold their files.
const unsavedZip = new Map();
/// Records of the changes to the server directories' drives not saved
/// yet, by their keys in the store (dirdrive.js), null for one to delete.
const unsavedDirs = new Map();
/// The `base` of each record kept or about to be (dirdrive.js), by its
/// key in the store, and the server's size and date of each directory's
/// files, by the directory's address.
const dirBases = new Map();
const dirStamps = new Map();
/// Whether C: had no record of ?zip= copies when the page loaded, once
/// the first archive has looked.
let firstZipCopy = null;
let saving = null;
let saveFailed = false;
/// The last save of the server directories' changes failed.
let dirSaveFailed = false;
/// DOS has started, and a program has written C: since then. The new C:
/// that setUpC formats and saves before boot counts for neither, even
/// when its save fails and is tried again after boot.
let booted = false;
let wroteSinceBoot = false;
/// Erase C: is on its way: nothing more is saved.
let erasing = false;

/// Save the pieces of C: written since the last save.
async function saveC() {
  if (!store || erasing || !machine) {
    return;
  }
  try {
    for (const index of machine.written_chunks(DRIVE_C)) {
      unsaved.add(index);
      wroteSinceBoot ||= booted;
    }
  } catch {
    return;
  }
  takeDirChanges();
  if (saving) {
    await saving;
    return saveC();
  }
  if (!unsaved.size && !unsavedZip.size && !unsavedDirs.size) {
    return;
  }
  const indices = [...unsaved];
  unsaved.clear();
  const entries = [...unsavedZip];
  unsavedZip.clear();
  const dirs = [...unsavedDirs];
  unsavedDirs.clear();
  const pieces = indices.map((index) => [index, machine.image_chunk(DRIVE_C, index) ?? null]);
  // The directories' changes go in a transaction of their own, after
  // C:'s: a file too large for the storage that's left then keeps only
  // itself from being saved.
  saving = store
    .save(pieces, entries)
    .then(
      () => {
        if (saveFailed) {
          toast('C: is being saved again.');
        }
        saveFailed = false;
        bridge.emit('saved');
        // A program that wrote C:, such as a game installed from a CD
        // image, has put files there as much as a copy from the page has.
        if (wroteSinceBoot) {
          askToKeepC();
        }
      },
      (error) => {
        for (const index of indices) {
          unsaved.add(index);
        }
        for (const [path, entry] of entries) {
          if (!unsavedZip.has(path)) {
            unsavedZip.set(path, entry);
          }
        }
        if (!saveFailed) {
          toast(`Changes to C: can't be saved in the browser's storage: ${error.message ?? error}`, 'warn');
        }
        saveFailed = true;
      },
    )
    .then(() => dirs.length && store.save([], [], dirs))
    .then(
      () => {
        if (dirs.length && dirSaveFailed) {
          toast('The server directories\' changes are being saved again.');
          dirSaveFailed = false;
        }
      },
      (error) => {
        for (const [key, record] of dirs) {
          if (!unsavedDirs.has(key)) {
            unsavedDirs.set(key, record);
          }
        }
        if (!dirSaveFailed) {
          toast(`Changes to the server directories' drives can't be saved in the browser's storage: ${error.message ?? error}`, 'warn');
        }
        dirSaveFailed = true;
      },
    )
    .finally(() => {
      saving = null;
    });
  await saving;
}

let askedToKeep = false;
/// The ask waits for the page to leave full screen or free the mouse.
let askWaiting = false;

/// Ask the browser not to clear its storage of C: when it runs short of
/// room, once files were put there: by the page, or by a program once
/// DOS has started.
function askToKeepC() {
  if (store && !askedToKeep && navigator.storage?.persist) {
    // Some browsers ask the user, and a prompt over a game in full screen
    // or with the mouse captured would take it away from the game: ask
    // once the page has left both.
    if (document.fullscreenElement || document.pointerLockElement) {
      if (!askWaiting) {
        askWaiting = true;
        const again = () => {
          askWaiting = false;
          askToKeepC();
        };
        document.addEventListener('fullscreenchange', again, { once: true });
        document.addEventListener('pointerlockchange', again, { once: true });
      }
      return;
    }
    askedToKeep = true;
    navigator.storage.persist().catch(() => {});
  }
}

/// Open the browser's storage for C:, unless ?persist=0 keeps C: in
/// memory or ?disk= names no disk the page takes.
async function openStore() {
  const kept = foreign.length && database ? foreignDatabase(foreign, diskName) : database;
  if (persist && !database) {
    // Keeping it in the page's own C: would mix the files of every page
    // that gets the name wrong in with that C:'s.
    toast(
      `?disk=${diskName.length > DISK_NAME_MAX ? `${diskName.slice(0, DISK_NAME_MAX)}…` : diskName} isn't a disk name the page takes (1 to ${DISK_NAME_MAX} letters, digits, dots, underscores and hyphens), so C: is in memory only and is lost when the page closes.`,
      'warn',
    );
  } else if (persist && kept) {
    try {
      store = await DiskStore.open(kept);
    } catch (error) {
      toast(`The browser's storage can't be used, so C: is lost when the page closes: ${error.message ?? error}`, 'warn');
    }
  }
}

/// Take the changes programs made to the server directories' drives
/// (dirdrive.js) into the records to save.
function takeDirChanges() {
  let changes;
  try {
    changes = machine.take_dir_changes();
  } catch {
    return;
  }
  // A program's saved game is as much worth keeping as C:'s files.
  wroteSinceBoot ||= booted && changes.length > 0;
  for (const [scope, key, name, data, time] of changes) {
    const recordKey = dirRecordKey(scope, key);
    if (name == null) {
      unsavedDirs.set(recordKey, null);
      dirBases.delete(recordKey);
      continue;
    }
    const base = dirBases.has(recordKey) ? dirBases.get(recordKey) : (dirStamps.get(scope)?.get(key) ?? null);
    dirBases.set(recordKey, base);
    unsavedDirs.set(recordKey, { name, data, time, base });
  }
}

/// Mount C: as the browser keeps it (openStore), or a new one.
async function setUpC() {
  const chunk = Machine.chunk_size();
  if (store) {
    try {
      if (await store.restore(machine, chunk)) {
        machine.mount_image(DRIVE_C, 'C.IMG', 'hdd');
        return;
      }
    } catch (error) {
      toast(`C: couldn't be read back from the browser's storage, so it starts out empty: ${error.message ?? error}`, 'warn');
    }
  }
  const megabytes = Number(remembered(C_SIZE_KEY, DEFAULT_C_MEGABYTES)) || DEFAULT_C_MEGABYTES;
  machine.format_c(megabytes);
  if (store) {
    try {
      await store.reset(machine.image_size(DRIVE_C), chunk);
      await saveC();
    } catch (error) {
      toast(`C: can't be kept in the browser's storage: ${error.message ?? error}`, 'warn');
      store = null;
    }
  }
}

// ---------------------------------------------------------------------
// Files and disk images
// ---------------------------------------------------------------------

/// Where on C: the files at the DOS paths `paths` are: their directory,
/// if they are all in one, else C:\.
function whereOnC(paths) {
  const tops = new Set(paths.map((path) => path.split('\\')[0]));
  return tops.size === 1 && paths[0].includes('\\') ? `C:\\${paths[0].split('\\')[0]}` : 'C:\\';
}

/// Copy files to C: ({path, data, time, date}, paths with forward
/// slashes), with names made DOS names, or the DOS paths `paths` if
/// given, and save C: unless `save` is false. The files and directories
/// keep their names from `path` as long names, which Windows programs
/// see. Returns the DOS paths of the files it copied.
function copyToC(copies, paths = Machine.dos_paths(copies.map((copy) => copy.path)), save = true) {
  let copied = 0;
  const failures = [];
  const written = [];
  copies.forEach((copy, i) => {
    try {
      machine.put_file(paths[i], copy.path, copy.data, copy.time, copy.date);
      written.push(paths[i]);
      copied++;
    } catch (error) {
      failures.push(error.message ?? String(error));
    }
  });
  const where = whereOnC(paths);
  if (copied) {
    toast(`Copied ${copied} ${copied === 1 ? 'file' : 'files'} to ${where}`);
  }
  if (failures.length) {
    toast(failures.length === 1 ? failures[0] : `${failures.length} files weren't copied. ${failures[0]}`, 'warn');
  }
  if (save) {
    saveC();
    askToKeepC();
  }
  return written;
}

/// Whether the file `file`, dropped or picked on its own, is an archive
/// whose files archiveFiles reads (a zip or a 7z, which it tells apart by
/// their first bytes), to be used as a ?zip= archive is (addArchives).
async function isArchive(file) {
  return /\.(zip|7z)$/i.test(file.name);
}

/// The emulator's module as it loads (`loadEmulator`), which reads 7z
/// archives.
let emulatorLoading = null;
/// The DOS time and date of a 7z archive's file that has none.
const NO_TIME = { time: 0, date: (1 << 5) | 1 };

/// The files of the archive `bytes` named `name`: {path, data, time,
/// date, crc}. The folders it lists go in `folders`, as unzip puts them
/// there. It is read as a zip or a 7z by its first bytes, whatever
/// its name says; a notice says when the name says otherwise.
async function archiveFiles(name, bytes, folders = []) {
  const kind = archiveKind(bytes);
  if (!kind) {
    // A zip can have other bytes in front of it, as a self-extracting
    // program has: unzip finds it from its end.
    try {
      return await unzip(bytes, folders);
    } catch (error) {
      if (zipNames(bytes).length) {
        throw error;
      }
      throw new Error('not a zip or 7z archive');
    }
  }
  const notice = kindNotice(name, kind);
  if (notice) {
    toast(notice, 'warn');
  }
  if (kind === 'zip') {
    return unzip(bytes, folders);
  }
  await emulatorLoading;
  // The module decodes it all at once, and the page is still until it
  // has: the notice is drawn first. A hidden tab draws no frames, so the
  // wait ends after 100 ms at most.
  toast(`Unpacking ${name}`);
  await new Promise((resolve) => {
    requestAnimationFrame(() => setTimeout(resolve));
    setTimeout(resolve, 100);
  });
  const started = performance.now();
  let archive;
  try {
    archive = un7z(bytes);
  } catch (e) {
    // The module stops with a RuntimeError ("unreachable") when it runs
    // out of memory.
    if (e instanceof WebAssembly.RuntimeError) {
      throw new Error('the browser had no memory left to unpack it');
    }
    throw e;
  }
  const files = [];
  try {
    for (let i = 0; i < archive.count(); i++) {
      const modified = archive.modified(i);
      const when = Number.isNaN(modified) ? NO_TIME : dosTime(new Date(modified));
      files.push({ path: archive.path(i), data: archive.take(i), ...when, crc: archive.crc(i) >>> 0 });
    }
    folders.push(...archive.folders());
  } finally {
    archive.free();
  }
  console.info(`${name}: 7z unpacked in ${Math.round(performance.now() - started)} ms`);
  return files;
}

/// The files of a zip or 7z archive, for C:, and the paths of the folders
/// it lists, for its drives: {files, folders}. They go in a directory
/// named after the archive, unless the files are all in one directory in
/// it already, which the folders are then those of.
async function zipFiles(name, bytes) {
  const listed = [];
  const files = await archiveFiles(name, bytes, listed);
  const tops = new Set(files.map((file) => file.path.split('/')[0]));
  const inOne = tops.size === 1 && files.every((file) => file.path.includes('/'));
  const prefix = inOne ? '' : `${name.replace(/\.(zip|7z)$/i, '')}/`;
  const folders = inOne ? listed.filter((path) => tops.has(path.split('/')[0])) : listed;
  return {
    files: files.map((file) => ({ ...file, path: prefix + file.path })),
    folders: folders.map((path) => prefix + path),
  };
}

/// Add what was dropped or picked ({path, file}): files and folders go on
/// C:, disk images on their own go in a drive, and archives on their own
/// are used as ?zip= archives are (addArchives).
async function addItems(items) {
  const copies = [];
  const archives = [];
  const images = [];
  for (const { path, file } of items) {
    const alone = !path.includes('/');
    try {
      if (alone && (await isArchive(file))) {
        archives.push(file);
      } else if (alone && DISK_IMAGE.test(path)) {
        images.push(file);
      } else {
        const data = new Uint8Array(await file.arrayBuffer());
        copies.push({ path, data, ...dosTime(new Date(file.lastModified)) });
      }
    } catch (error) {
      toast(`${path}: ${error.message ?? error}`, 'warn');
    }
  }
  if (copies.length) {
    copyToC(copies);
  }
  // An archive that restarts the machine takes the images dropped with it
  // along, into the restarted machine.
  if (archives.length && (await addArchives(archives, images))) {
    return;
  }
  for (const file of images) {
    try {
      await insertImage(file);
    } catch (error) {
      toast(`${file.name}: ${error.message ?? error}`, 'warn');
    }
  }
}

/// This visit's id (dropped.js), or null where the browser gives the page
/// no session storage, whose very name can throw then.
function thisVisit() {
  try {
    return visitId(sessionStorage);
  } catch {
    return null;
  }
}

/// Use the archives `files`, dropped or picked, as ?zip= archives are,
/// as dropping a game package on the rust-dos program starts it. One with
/// a rust-dos.conf restarts the machine with it, as Config file's Save
/// and restart does, since its settings apply only to a machine made with
/// them: it is kept for the visit at this address, with the disk images
/// `images` dropped with it, so the machine's restarts and the tab's
/// reloads use it again, as they use a ?zip= in the address. The others
/// have their images put in drives and their files copied to C: at once,
/// as an image or files dropped on their own are, with a ?zip= copy's
/// record (copyZipToC). Returns whether the page restarts.
async function addArchives(files, images = []) {
  const restartWith = [];
  for (const file of files) {
    let zip;
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      // An export of saves goes back where it came from, as Import saves
      // puts it.
      if (zipNames(bytes).includes(MANIFEST)) {
        await importFromPage(file.name, bytes);
        continue;
      }
      zip = { name: file.name, url: file.name, ...(await zipFiles(file.name, bytes)) };
    } catch (error) {
      toast(`${file.name}: ${error.message ?? error}`, 'warn');
      continue;
    }
    const text = archiveSettings(zip.files);
    if (text == null) {
      const taken = await mountArchiveInTurn(zip, '');
      await copyZipToC(zip.url, zip.files, taken, true);
    } else {
      restartWith.push({ file, zip, text });
    }
  }
  if (!restartWith.length) {
    showDrives();
    return false;
  }
  let reason = 'C: is in memory only, and the restart its settings need would empty it';
  const visit = store ? thisVisit() : null;
  if (store && visit === null) {
    reason = "the browser gives the page no session storage, which keeps it for the restart";
  } else if (store) {
    const named = (file) => ({ name: file.name, file });
    try {
      await store.keepDropped({ visit, address: location.href, archives: restartWith.map(({ file }) => named(file)), images: images.map(named) });
      if (await restart()) {
        return true;
      }
      reason = "the machine couldn't be restarted";
      await store.keepDropped(null);
    } catch (error) {
      reason = `the browser can't keep it for a restart: ${error.message ?? error}`;
    }
  }
  // Without a restart, the images go in drives now and the settings are
  // left out.
  for (const { zip } of restartWith) {
    const taken = await mountArchiveInTurn(zip, archiveSettings(zip.files));
    await copyZipToC(zip.url, zip.files, taken, true);
    toast(`${zip.name}'s rust-dos.conf isn't applied: ${reason}.`, 'warn');
  }
  showDrives();
  return false;
}

/// The archives dropped on the page that the machine restarted with, kept
/// for this visit at this address (addArchives): {zips, images}, the
/// archives as {zip} for start(), the way downloadZip gives a ?zip=
/// archive, and the disk images dropped with them. Another visit's, or
/// another address's, are forgotten.
async function droppedArchives() {
  const none = { zips: [], images: [] };
  if (!store) {
    return none;
  }
  try {
    const { archives, images, stale } = archivesFor(await store.dropped(), thisVisit(), location.href);
    if (stale) {
      await store.keepDropped(null);
    }
    const zips = [];
    for (const { name, file } of archives) {
      try {
        zips.push({ zip: { name, url: name, ...(await zipFiles(name, new Uint8Array(await file.arrayBuffer()))) } });
      } catch (error) {
        toast(`${name}: ${error.message ?? error}`, 'warn');
      }
    }
    if (zips.length) {
      const names = zips.map(({ zip }) => zip.name).join(', ');
      toast(`${names}, dropped on the page, ${zips.length === 1 ? 'is' : 'are'} used until this tab closes or goes to another address.`);
    }
    return { zips, images: images.map(({ file }) => file) };
  } catch (error) {
    toast(`The archives dropped on the page can't be read back: ${error.message ?? error}`, 'warn');
    return none;
  }
}

/// The last part of a URL's path, or `fallback`.
function urlName(url, fallback) {
  return decodeURIComponent(new URL(url, location.href).pathname.split('/').pop() || fallback);
}

/// Fetch `url`, and add its address to `urls`, and the one it was sent on
/// to: both have a say in whose file it is. The browser doesn't tell where
/// a file was sent on to when it can't be loaded from there.
async function fetchSource(url, urls) {
  urls.push(new URL(url, location.href).href);
  try {
    const response = await fetch(url);
    urls.push(response.url || UNKNOWN);
    return response;
  } catch (error) {
    urls.push(UNKNOWN);
    throw error;
  }
}

/// Whether a file of a directory may come from `url`: the visit's other
/// files are from there, or it is the site's own.
function fromKnownPlace(url) {
  return foreignOrigins([url], ownOrigin, listedSources.origins).every((origin) => foreign.includes(origin));
}

/// Download the archive at `url`: {name, url, files, folders}, the files
/// and folders of zipFiles and the full address that copyZipToC goes by,
/// or null if it couldn't be loaded, which the page says.
async function downloadZip(url, urls) {
  try {
    const response = await fetchSource(url, urls);
    if (!response.ok) {
      throw new Error(`${response.status} ${response.statusText}`);
    }
    const name = urlName(url, 'download.zip');
    return { name, url: new URL(url, location.href).href, ...(await zipFiles(name, new Uint8Array(await response.arrayBuffer()))) };
  } catch (error) {
    toast(`${url} couldn't be loaded: ${error.message ?? error}`, 'warn');
    return null;
  }
}

/// Download the rust-dos.conf at `url` (?conf=): {from, text, folder}, or
/// null if it couldn't be loaded, which the page says. Its commands start
/// in C:\.
async function downloadConf(url, urls) {
  try {
    const response = await fetchSource(url, urls);
    if (!response.ok) {
      throw new Error(`${response.status} ${response.statusText}`);
    }
    return { from: urlName(url, 'rust-dos.conf'), text: await response.text(), folder: 'C:\\' };
  } catch (error) {
    toast(`${url} couldn't be loaded: ${error.message ?? error}`, 'warn');
    return null;
  }
}

/// Download the index of the directory on the server that the ?dir=
/// value `value` names (dirdrive.js), and the rust-dos.conf at the
/// directory's top if the index lists one: {drive, url, label, index,
/// conf}, the drive undefined unless the value names one and conf null
/// without the file, or null if the index couldn't be loaded, which the
/// page says.
async function downloadDirIndex(value, urls) {
  let indexUrl = value;
  try {
    const { drive, url } = parseDirParam(value, location.href);
    indexUrl = fileUrl(url, INDEX_NAME);
    const response = await fetchSource(indexUrl, urls);
    if (!response.ok) {
      throw new Error(`${response.status} ${response.statusText}`);
    }
    const index = await response.text();
    const files = JSON.parse(index).files;
    const confPath = Array.isArray(files)
      ? files.map((file) => file?.path).find((path) => typeof path === 'string' && path.toLowerCase() === 'rust-dos.conf')
      : undefined;
    let conf = null;
    if (confPath) {
      const confResponse = await fetchSource(fileUrl(url, confPath), urls);
      if (!confResponse.ok) {
        throw new Error(`${confPath}: ${confResponse.status} ${confResponse.statusText}`);
      }
      conf = await confResponse.text();
    }
    return { drive, url, label: dirLabel(url), index, conf };
  } catch (error) {
    toast(`${indexUrl} couldn't be loaded: ${error.message ?? error}`, 'warn');
    return null;
  }
}

/// The directories on the server mounted as drives (?dir=): their
/// addresses, by drive.
const serverDirs = new Map();

/// The changes to the directory at `url` that the browser keeps
/// (dirdrive.js): its records, or none with no storage or when they
/// can't be read, which the page says.
async function keptDirChanges(url) {
  if (!store) {
    return [];
  }
  try {
    return await store.dirRecords(url);
  } catch (error) {
    toast(`The changes made to ${url} earlier can't be read, so its drive starts without them: ${error.message ?? error}`, 'warn');
    return [];
  }
}

/// Mount the directories on the server that `dirs` ({drive, url, label,
/// index, kept}) are, each as its drive with the changes `kept`
/// (keptDirChanges) over it, before DOS starts. Returns a message for
/// each, and whether it is a warning: [message, mounted].
function mountServerDirs(dirs) {
  const warn = (message) => toast(message, 'warn');
  return dirs.map((dir) => {
    if (dir.drive === undefined) {
      return [`${dir.url} isn't mounted: no drive letter is free for it`, false];
    }
    try {
      // The sizes the index gives, which tell a download that went wrong.
      const listed = JSON.parse(dir.index).files;
      const sizes = new Map(Array.isArray(listed) ? listed.map((file) => [file?.path, file?.size]) : []);
      const download = (path) => downloadNow(fileUrl(dir.url, path), sizes.get(path), warn, requestAllowed(fromKnownPlace));
      const kept = dir.kept ?? [];
      const saved = kept.map((record) => [record.name, record.data ?? null, record.time ?? 0]);
      const count = machine.mount_dir(dir.drive, dir.label, dir.index, download, dir.url, saved);
      keepDirDrive(dir.drive, dir.url, kept, serverStamps(listed), 'the server');
      const where = store ? "changes are kept in this browser's storage" : 'changes last for this visit';
      return [`${dir.url} is drive ${letter(dir.drive)} (${count} files; ${where})`, true];
    } catch (error) {
      return [`${dir.url} isn't mounted: ${error.message ?? error}`, false];
    }
  });
}

/// Take the drive `drive`, mounted with the changes `kept` that the
/// browser keeps by `scope`, as a server directory's: its changes are
/// saved (saveDirChanges), exported and restored by `scope`, against the
/// sizes and dates of its files below (`stamps`, from serverStamps or
/// folderStamps). The copies changed here stay; the page says once that
/// `source` (the server, or an archive) changed them since.
function keepDirDrive(drive, scope, kept, stamps, source) {
  serverDirs.set(drive, scope);
  dirStamps.set(scope, stamps);
  for (const record of kept) {
    dirBases.set(dirRecordKey(scope, record.key), record.base ?? null);
  }
  const changed = changedOnServer(kept, stamps);
  for (const key of changed) {
    const record = kept.find((r) => r.key === key);
    const recordKey = dirRecordKey(scope, key);
    dirBases.set(recordKey, stamps.get(key));
    unsavedDirs.set(recordKey, { name: record.name, data: record.data, time: record.time, base: stamps.get(key) });
  }
  if (changed.length) {
    const names = kept.filter((r) => changed.includes(r.key)).map((r) => `${letter(drive)}\\${r.name.replaceAll('/', '\\')}`);
    const shown = names.length > 3 ? `${names.slice(0, 3).join(', ')} and ${names.length - 3} more` : names.join(', ');
    const [them, copies] = names.length > 1 ? ['them', 'The copies changed here are kept'] : ['it', 'The copy changed here is kept'];
    toast(`${shown} changed on ${source} since a program here changed ${them}. ${copies}; Restore game files in Drives puts ${source}'s copy back.`, 'warn');
  }
}

/// Fetch the files of the directories mounted (`dirs`, as
/// mountServerDirs had them) in the background, smallest first, as much
/// of each as ?prefetch= allows (dirdrive.js), and hand each to its drive
/// before a program opens it, which would stop the page until it was
/// downloaded. Files a program opened first, and those the drive's
/// changes replace, are left out.
async function prefetchServerDirs(dirs) {
  const budget = prefetchBudget(params.get('prefetch'));
  if (budget <= 0) {
    return;
  }
  for (const dir of dirs) {
    if (dir.drive === undefined || serverDirs.get(dir.drive) !== dir.url) {
      continue;
    }
    const records = dir.kept ?? [];
    const kept = new Set([...records.filter((record) => record.data != null).map((record) => record.key), ...hiddenKeys(records)]);
    const paths = prefetchList(JSON.parse(dir.index).files, budget, kept);
    const mounted = () => serverDirs.get(dir.drive) === dir.url;
    let files = 0;
    let bytes = 0;
    const started = performance.now();
    await eachAtMost(
      paths,
      PREFETCH_AT_ONCE,
      async (path) => {
        if (machine.dir_has(dir.drive, path)) {
          return;
        }
        try {
          const response = await fetch(fileUrl(dir.url, path));
          if (!response.ok || !fromKnownPlace(response.url)) {
            return;
          }
          const data = new Uint8Array(await response.arrayBuffer());
          if (mounted() && machine.dir_put(dir.drive, path, data)) {
            files++;
            bytes += data.length;
          }
        } catch {
          // A program that opens the file downloads it then.
        }
      },
      mounted,
    );
    console.info(
      `${dir.url}: fetched ${files} of ${paths.length} files (${bytes} bytes) in the background in ${Math.round(performance.now() - started)} ms; ` +
        `programs had to wait for ${machine.dir_fetched(dir.drive)}`,
    );
  }
}

/// The settings files of the archives and ?conf= files that `downloads`
/// ({zip} or {conf}, in the page address's order) brought, as {from,
/// text, folder, archive}, each to lay over the one before. An archive's
/// commands start in its directory on C:, as a game package's start in
/// its root, and its [drives] are mounted (mountArchiveDrives).
function settingsFiles(downloads) {
  const files = [];
  for (const { zip, conf, dir } of downloads) {
    const text = zip && archiveSettings(zip.files);
    if (text != null) {
      const top = Machine.dos_paths(zip.files.map((file) => file.path))[0].split('\\')[0];
      files.push({ from: `${zip.name}'s rust-dos.conf`, text, folder: `C:\\${top}`, archive: true });
    } else if (conf) {
      files.push(conf);
    } else if (dir?.conf != null && dir.drive !== undefined) {
      // A directory's commands start at the top of its drive.
      files.push({ from: `${dir.url}rust-dos.conf`, text: dir.conf, folder: `${letter(dir.drive)}\\` });
    }
  }
  return files;
}

/// Copy the files of the archive at `url` to C:, all but the ones that
/// the game or the user changed after an earlier visit copied them
/// (zipcopy.js), and record what C: has from it. With C: in memory
/// only, or no record to go by, all of them, as files dropped on the
/// page are. The files the archive's drives took (`taken`, paths from
/// its top) stay out, and out of the record. An archive dropped on the
/// running machine (`dropped`) gets every file only if the record is
/// empty as it copies, not when it was as the page loaded. Returns the
/// DOS paths the archive's files have on C:, with the size, time and
/// date of the archive's version: [{path, size, time, date}].
async function copyZipToC(url, files, taken = [], dropped = false) {
  // The DOS names come from all the files, so that leaving the drives'
  // images out doesn't change another file's.
  const all = files;
  const allNamed = Machine.dos_paths(all.map((file) => file.path));
  const left = filesLeft(all, taken);
  files = left.map((i) => all[i]);
  let record = null;
  try {
    record = store && { ...(await store.zipRecord()), ...Object.fromEntries(unsavedZip) };
  } catch (error) {
    toast(`The record of earlier copies can't be read, so every file of ${url} is copied: ${error.message ?? error}`, 'warn');
  }
  const stamps = (list, paths) => list.map((file, i) => ({ path: paths[i], size: file.data.length, time: file.time, date: file.date }));
  if (!record) {
    if (files.length) {
      copyToC(files, left.map((i) => allNamed[i]));
    }
    return stamps(files, left.map((i) => allNamed[i]));
  }
  // A C: with no record when the page loaded gets every archive's files.
  const empty = Object.keys(record).length === 0;
  const first = dropped ? empty : (firstZipCopy ??= empty);
  // Files changed on C: keep their DOS names. An archive can list a path
  // twice; the last one is what a copy leaves.
  const stampOf = (path) => machine.file_stamp(path);
  const stable = stableDosPaths(
    all.map((file, i) => ({
      long: file.path,
      named: allNamed[i],
      size: file.data.length,
      time: file.time,
      date: file.date,
    })),
    record,
    stampOf,
  );
  const named = left.map((i) => stable[i]);
  const last = new Map(named.map((path, i) => [path, i]));
  const lastOnes = [...last.values()].sort((a, b) => a - b);
  files = lastOnes.map((i) => files[i]);
  const paths = lastOnes.map((i) => named[i]);
  const plan = planZipCopy(
    files.map((file, i) => ({
      path: paths[i],
      long: file.path,
      size: file.data.length,
      time: file.time,
      date: file.date,
      crc: file.crc,
    })),
    record,
    stampOf,
    first,
  );
  let entries = plan.entries;
  if (plan.copy.length) {
    const copies = plan.copy.map((i) => files[i]);
    const written = new Set(copyToC(copies, plan.copy.map((i) => paths[i]), false));
    const failed = new Set(plan.copy.map((i) => paths[i]).filter((path) => !written.has(path)));
    entries = entries.filter(([path]) => !failed.has(path));
  } else if (plan.same.length && !plan.kept.length) {
    toast(`${whereOnC(paths)} has the archive's files already`);
  }
  if (plan.kept.length) {
    const one = plan.kept.length === 1;
    const more = one ? '' : ` and ${plan.kept.length - 1} more files`;
    toast(`Kept C:\\${paths[plan.kept[0]]}${more} as ${one ? 'it is: it' : 'they are: they'} changed on C: after the archive was copied`);
  }
  // The record's entries are saved with the pieces of C: that hold the
  // files, in one transaction.
  for (const [path, entry] of entries) {
    unsavedZip.set(path, entry);
  }
  saveC();
  askToKeepC();
  return stamps(files, paths);
}

/// Mount the disk and CD images that the rust-dos.conf `text` of the
/// archive `zip` names in [drives], from its files, before DOS starts.
/// The drives of its automount folder go on the letters [drives] leaves
/// free. With neither (no [drives] section, or no rust-dos.conf, `text`
/// empty), the archive's one disk or CD image goes in a drive as in the
/// program's `D=game.zip`. Returns the paths from the archive's top of the files
/// the drives took, which aren't copied to C:.
async function mountArchiveDrives(zip, text) {
  const paths = pathsFromTop(zip.files);
  // The folders that are drives, by what their changes are kept by.
  const folders = new Map();
  let result;
  try {
    const hand = (indices) => {
      for (const i of indices) {
        const file = zip.files[i];
        machine.add_archive_file(paths[i], file.data, file.time ?? 0, file.date ?? 0);
      }
      return indices.length;
    };
    // A sheet read by its contents asks for its tracks once it is here.
    hand(machine.plan_archive_drives(zip.name, text, archivePaths(zip)));
    while (hand(machine.more_archive_files())) {}
    for (const folder of machine.archive_folders()) {
      const scope = archiveFolderScope(zip.url, folder);
      const kept = await keptDirChanges(scope);
      folders.set(scope, { folder, kept });
      machine.keep_archive_folder(folder, scope, kept.map((record) => [record.name, record.data ?? null, record.time ?? 0]));
    }
    result = JSON.parse(machine.mount_archive_drives());
  } catch (error) {
    toast(`${zip.name}'s [drives] couldn't be mounted: ${error.message ?? error}`, 'warn');
    return [];
  }
  const { mounted = [], taken = [], dirs = [], warnings = [] } = result;
  for (const { drive, scope } of dirs) {
    const { folder, kept } = folders.get(scope) ?? { folder: '', kept: [] };
    keepDirDrive(drive, scope, kept, folderStamps(zip.files, paths, folder), zip.name);
    archiveFolderDrives.set(drive, folder ? `${zip.name}/${folder}` : zip.name);
  }
  for (const warning of warnings) {
    // The lines' own warnings start with [drives]; the others are about
    // the image picked without them.
    const from = warning.startsWith('[drives]') ? `${zip.name}'s rust-dos.conf` : zip.name;
    toast(`${from}: ${warning}`, 'warn');
  }
  for (const message of mounted) {
    toast(message);
  }
  return taken;
}

/// The archives whose drives are being mounted (mountArchiveInTurn).
let mountingArchives = Promise.resolve();

/// mountArchiveDrives, one archive at a time: the machine's calls from
/// plan_archive_drives to mount_archive_drives are about the last archive
/// planned, and the page reads the browser's storage between them. One
/// dropped while the page mounts an archive of its own waits for that.
function mountArchiveInTurn(zip, text) {
  const mounted = mountingArchives.then(() => mountArchiveDrives(zip, text));
  mountingArchives = mounted.catch(() => {});
  return mounted;
}

/// The archives' folders that are drives keeping their changes as
/// server directories do (mountArchiveDrives): the archive and folder,
/// by drive.
const archiveFolderDrives = new Map();

/// The mounted drives, as the machine lists them.
function drives() {
  return JSON.parse(machine.drives());
}

/// The first drive letter from D: on that isn't taken.
function freeDrive() {
  const taken = new Set(drives().map((drive) => drive.drive));
  for (let drive = DRIVE_D; drive <= DRIVE_Y; drive++) {
    if (!taken.has(drive)) {
      return drive;
    }
  }
  return undefined;
}

/// Put the disk or CD image `file` in `drive`: by default a CD in the CD-ROM
/// drive, a floppy in A: and a hard disk in the next free drive.
async function insertImage(file, drive) {
  const cd = /\.(iso|chd)$/i.test(file.name);
  const floppy = !cd && (/\.86f$/i.test(file.name) || Machine.is_floppy_size(file.size));
  if (drive === undefined) {
    const cdDrive = drives().find((d) => d.kind === 'cdrom');
    drive = cd && cdDrive ? cdDrive.drive : floppy ? DRIVE_A : freeDrive();
  }
  if (drive === undefined) {
    throw new Error('no drive letter is free for it');
  }
  machine.begin_image(file.size, 0);
  for (let at = 0; at < file.size; at += READ_SLICE) {
    machine.write_image(at, new Uint8Array(await file.slice(at, at + READ_SLICE).arrayBuffer()));
  }
  machine.mount_image(drive, file.name, cd ? 'cdrom' : '');
  toast(`${file.name} is in drive ${letter(drive)}`);
  showDrives();
}

/// The files of dropped entries (FileSystemEntry, or File where the
/// browser gives only that), folders with everything in them.
async function droppedFiles(entries) {
  const files = [];
  async function walk(entry, prefix) {
    if (entry instanceof File) {
      files.push({ path: entry.name, file: entry });
    } else if (entry.isFile) {
      const file = await new Promise((resolve, reject) => entry.file(resolve, reject));
      files.push({ path: prefix + entry.name, file });
    } else if (entry.isDirectory) {
      const reader = entry.createReader();
      for (;;) {
        const batch = await new Promise((resolve, reject) => reader.readEntries(resolve, reject));
        if (!batch.length) {
          break;
        }
        for (const child of batch) {
          await walk(child, `${prefix}${entry.name}/`);
        }
      }
    }
  }
  for (const entry of entries) {
    await walk(entry, '');
  }
  return files;
}

let dragDepth = 0;
const draggingFiles = (event) => event.dataTransfer?.types?.includes('Files');

window.addEventListener('dragenter', (event) => {
  if (draggingFiles(event)) {
    event.preventDefault();
    dragDepth++;
    $('drop').hidden = false;
  }
});

window.addEventListener('dragover', (event) => {
  if (draggingFiles(event)) {
    event.preventDefault();
  }
});

window.addEventListener('dragleave', () => {
  dragDepth = Math.max(0, dragDepth - 1);
  if (!dragDepth) {
    $('drop').hidden = true;
  }
});

window.addEventListener('drop', (event) => {
  event.preventDefault();
  dragDepth = 0;
  $('drop').hidden = true;
  if (!machine || halted) {
    return;
  }
  // The entries have to be taken while the drop is being handled.
  const entries = [...event.dataTransfer.items]
    .filter((item) => item.kind === 'file')
    .map((item) => item.webkitGetAsEntry?.() ?? item.getAsFile())
    .filter(Boolean);
  enqueue(async () => addItems(await droppedFiles(entries)));
});

$('add-files').addEventListener('click', () => $('file-input').click());
$('add-folder').addEventListener('click', () => $('folder-input').click());

$('file-input').addEventListener('change', (event) => {
  const files = [...event.target.files];
  event.target.value = '';
  enqueue(() => addItems(files.map((file) => ({ path: file.name, file }))));
});

$('folder-input').addEventListener('change', (event) => {
  const files = [...event.target.files];
  event.target.value = '';
  enqueue(() => addItems(files.map((file) => ({ path: file.webkitRelativePath || file.name, file }))));
});

// ---------------------------------------------------------------------
// Drives: the status strip and the dialog
// ---------------------------------------------------------------------

const KIND_NAMES = { floppy: 'Floppy', hdd: 'Hard disk', cdrom: 'CD-ROM' };

/// What kind of drive `drive` (as `drives` lists it) is, in words.
function kindName(drive) {
  if (archiveFolderDrives.has(drive.drive)) {
    return 'Archive folder';
  }
  return serverDirs.has(drive.drive) ? 'Server directory' : (KIND_NAMES[drive.kind] ?? drive.kind);
}
/// When each drive's light goes out.
const lampUntil = new Map();

function showActivity(mask, now) {
  for (let drive = 0; mask >> drive; drive++) {
    if ((mask >> drive) & 1) {
      lampUntil.set(drive, now + 120);
    }
  }
  for (const lamp of document.querySelectorAll('.chip .lamp')) {
    lamp.classList.toggle('on', (lampUntil.get(Number(lamp.dataset.drive)) ?? 0) > now);
  }
}

/// The drives in the status strip, and in the dialog if it is open.
function showDrives() {
  const chips = $('drive-chips');
  chips.replaceChildren();
  for (const drive of drives()) {
    if (drive.kind === 'virtual' && !serverDirs.has(drive.drive)) {
      continue;
    }
    const chip = document.createElement('button');
    chip.type = 'button';
    chip.className = 'chip';
    chip.title = [kindName(drive), drive.label, drive.image ?? archiveFolderDrives.get(drive.drive) ?? serverDirs.get(drive.drive)].filter(Boolean).join(' · ');
    const lamp = document.createElement('span');
    lamp.className = 'lamp';
    lamp.dataset.drive = drive.drive;
    const name = document.createElement('b');
    name.textContent = drive.letter + ':';
    chip.append(lamp, name, ' ', formatSize(drive.size) || drive.label);
    chip.addEventListener('click', openDrives);
    chips.append(chip);
  }
  if ($('drives').open) {
    fillDrivesDialog();
  }
}

function button(text, action, className = '') {
  const b = document.createElement('button');
  b.type = 'button';
  b.textContent = text;
  b.className = className;
  b.addEventListener('click', action);
  return b;
}

/// Offer `drive`'s image as a file to save.
function download(drive, name) {
  const size = machine.image_size(drive);
  const chunk = Machine.chunk_size();
  const zeros = new Uint8Array(chunk);
  const parts = [];
  for (let index = 0; index * chunk < size; index++) {
    parts.push(machine.image_chunk(drive, index) ?? zeros.subarray(0, Math.min(chunk, size - index * chunk)));
  }
  saveBlob(new Blob(parts, { type: 'application/octet-stream' }), name);
}

/// Offer `blob` as a file called `name` to save.
function saveBlob(blob, name) {
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
}

/// The date and time for a capture's file name, as the rust-dos program
/// names them: 2026-09-25_14-03-07.
function captureStamp() {
  const d = new Date();
  const two = (n) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}_${two(d.getHours())}-${two(d.getMinutes())}-${two(d.getSeconds())}`;
}

/// Save the picture as a PNG image (Screenshot, Ctrl+F5).
function screenshot() {
  const png = guard(() => machine.screenshot_png());
  if (png?.length) {
    saveBlob(new Blob([png], { type: 'image/png' }), `rust-dos_screenshot_${captureStamp()}.png`);
  }
}

/// The video recording running (Record, Ctrl+F7): the screen as the page
/// shows it, CRT look and all, and the sound.
let recording = null;

function toggleRecording() {
  if (recording) {
    recording.stop();
    return;
  }
  if (!window.MediaRecorder || !canvas.captureStream) {
    toast("This browser can't record the screen.", 'warn');
    return;
  }
  const video = canvas.captureStream(60);
  let tracks = video.getVideoTracks();
  try {
    tracks = tracks.concat(speaker.record().getAudioTracks());
  } catch {
    // Without Web Audio, a recording without sound.
  }
  const types = ['video/webm;codecs=vp9,opus', 'video/webm;codecs=vp8,opus', 'video/webm', 'video/mp4'];
  const type = types.find((t) => MediaRecorder.isTypeSupported(t));
  const recorder = new MediaRecorder(new MediaStream(tracks), type ? { mimeType: type } : undefined);
  const chunks = [];
  recorder.addEventListener('dataavailable', (event) => {
    if (event.data.size) {
      chunks.push(event.data);
    }
  });
  recorder.addEventListener('stop', () => {
    speaker.stopRecording();
    video.getTracks().forEach((track) => track.stop());
    const extension = recorder.mimeType.includes('mp4') ? 'mp4' : 'webm';
    saveBlob(new Blob(chunks, { type: recorder.mimeType }), `rust-dos_video_${captureStamp()}.${extension}`);
    recording = null;
    showRecording();
  });
  recorder.start(1000);
  recording = recorder;
  showRecording();
}

function showRecording() {
  const button = $('record');
  button.textContent = recording ? 'Stop recording' : 'Record';
  button.setAttribute('aria-pressed', String(recording !== null));
}

function fillDrivesDialog() {
  const rows = $('drive-rows');
  rows.replaceChildren();
  const mounted = drives();
  for (const drive of mounted) {
    if (drive.kind === 'virtual' && !serverDirs.has(drive.drive)) {
      continue;
    }
    const row = rows.insertRow();
    row.insertCell().textContent = drive.letter + ':';
    row.insertCell().textContent = kindName(drive);
    const label = row.insertCell();
    label.textContent = drive.label;
    const source = drive.drive === DRIVE_C ? null : drive.image ?? archiveFolderDrives.get(drive.drive) ?? serverDirs.get(drive.drive);
    if (source) {
      const image = document.createElement('div');
      image.className = 'image-name';
      image.textContent = source;
      label.append(image);
    }
    row.insertCell().textContent = formatSize(drive.size);
    const actions = row.insertCell();
    actions.className = 'actions-cell';
    if (drive.size && machine.image_size(drive.drive)) {
      // An 86F image is held as its sectors, which download as an .img.
      const image = drive.image && drive.image.replace(/\.86f$/i, '.img');
      const name = drive.drive === DRIVE_C ? 'rust-dos-C.img' : image || `${drive.letter}.img`;
      actions.append(button('Download', () => download(drive.drive, name)));
    }
    if (drive.drive !== DRIVE_C) {
      actions.append(
        button('Eject', () => {
          try {
            machine.unmount(drive.drive);
            serverDirs.delete(drive.drive);
            archiveFolderDrives.delete(drive.drive);
          } catch (error) {
            toast(error.message ?? String(error), 'warn');
          }
          showDrives();
        }),
      );
    }
  }
  $('c-note').textContent = store
    ? `${foreign.length ? `C: is ${diskName === null ? '' : `the disk ${diskName} `}for games from ${originNames(foreign)} alone. It` : diskName === null ? 'C:' : `C: is the disk ${diskName}. It`} is kept in this browser's storage, and is there again the next time you open this page.`
    : 'C: is lost when the page closes: this page is not keeping it in the browser.';

  // Every drive letter but C: and the drives held in memory.
  const select = $('image-drive');
  const chosen = select.value;
  select.replaceChildren();
  const inMemory = new Set(mounted.filter((d) => d.kind === 'virtual' || serverDirs.has(d.drive)).map((d) => d.drive));
  for (let drive = DRIVE_A; drive <= DRIVE_Y; drive++) {
    if (drive === DRIVE_C || inMemory.has(drive)) {
      continue;
    }
    const option = new Option(letter(drive), drive);
    select.append(option);
  }
  select.value = chosen || String(DRIVE_A);
  $('c-size').value = remembered(C_SIZE_KEY, String(DEFAULT_C_MEGABYTES));
  showSaves();
}

function openDialog(dialog) {
  releaseInput();
  document.exitPointerLock?.();
  dialog.showModal();
}

// A closed dialog gives the keyboard back to DOS.
for (const dialog of document.querySelectorAll('dialog')) {
  dialog.addEventListener('close', () => {
    // The menu's Drives has opened its own dialog by now.
    if (!document.querySelector('dialog[open]')) {
      document.activeElement?.blur();
    }
  });
}

function openDrives() {
  if (!machine || halted) {
    return;
  }
  fillDrivesDialog();
  openDialog($('drives'));
}

/// The drive the image being picked goes in, or undefined for whichever
/// suits it.
let imageDrive;

function pickImage(drive) {
  imageDrive = drive;
  $('image-input').click();
}

$('open-drives').addEventListener('click', openDrives);
$('choose-image').addEventListener('click', () => pickImage(Number($('image-drive').value)));
$('image-input').addEventListener('change', (event) => {
  const [file] = event.target.files;
  event.target.value = '';
  if (file) {
    const drive = imageDrive;
    enqueue(() => insertImage(file, drive));
  }
});

$('erase-c').addEventListener('click', async () => {
  remember(C_SIZE_KEY, $('c-size').value);
  erasing = true;
  halted = true;
  try {
    await store?.clear();
  } finally {
    location.reload();
  }
});

// ---------------------------------------------------------------------
// Saves: export, import and restore (saves.js)
// ---------------------------------------------------------------------

/// The ?zip= archives that this visit copied to C:, in the address's
/// order: [{name, files: [{path, size, time, date}]}] with the DOS paths
/// their files have on C:. Restore puts their files back, and an export
/// names their games.
const visitArchives = [];
/// C: is set up and the archives are copied: the `ready` event went.
let cSetUp = false;

/// The machine once C: is set up; else the command needing it fails.
function withC() {
  ready();
  if (!cSetUp) {
    throw new Error("C: isn't set up yet");
  }
  return machine;
}

/// C:'s files and directories: [{path, dir, size, time, date}].
function cFiles() {
  return JSON.parse(withC().c_files());
}

/// The record of ?zip= copies as it is now, saved or not; empty with C:
/// in memory only.
async function copyRecord() {
  return store ? { ...(await store.zipRecord()), ...Object.fromEntries(unsavedZip) } : {};
}

/// The server directories' drives (?dir=), in drive order: [{drive,
/// url}]. A directory mounted on two drives counts once, by its first:
/// an export has one folder for each address, as the browser keeps one
/// set of changes for it.
function mountedDirs() {
  const seen = new Set();
  return [...serverDirs]
    .sort(([a], [b]) => a - b)
    .filter(([, url]) => !seen.has(url) && seen.add(url))
    .map(([drive, url]) => ({ drive, url }));
}

/// What programs changed on the server directory's drive `drive` (all
/// of it, saved or not): [{name, data, time}], data and time null for a
/// folder.
function dirEntries(drive) {
  return [...machine.dir_entries(drive)].map(([name, data, time]) => ({ name, data, time }));
}

/// `entries` ([{name, data, time}]) as Machine.dir_replace takes them.
function dirSaved(entries) {
  return entries.map((entry) => [entry.name, entry.data ?? null, entry.time ?? 0]);
}

/// How the page names the path `name` on the drive of the directory at
/// `url`: by its drive letter where it is mounted, else by its address.
function dirPathName(drive, url, name) {
  if (dirKey(name) === dirKey(DELETED_NAME)) {
    return drive === undefined ? `${url}: the files deleted or renamed there` : `${letter(drive)} the files deleted or renamed there`;
  }
  return drive === undefined ? `${url}${name}` : `${letter(drive)}\\${name.replaceAll('/', '\\')}`;
}

/// An export of C:'s saves, of the changes to the server directories'
/// drives, and of the save states with `withStates`: {name, bytes, files,
/// states, dirs, dirFiles, failed}, with the number of files of C:, of
/// states, of directories with changes and of their files, and why files
/// or directories of C: couldn't be read.
async function exportSaves(withStates) {
  const record = await copyRecord();
  // C: is listed and read with no wait between, so that a program running
  // on doesn't change a file between the two.
  const listed = cFiles();
  const failed = listed.filter((file) => file.error).map((file) => file.error);
  const files = [];
  for (const file of planExport(listed, record)) {
    const data = machine.read_c_file(file.path);
    if (data) {
      files.push({ ...file, size: data.length, data });
    } else {
      failed.push(`C:\\${file.path} can't be read`);
    }
  }
  const dirs = mountedDirs()
    .map(({ drive, url }) => ({ url, entries: dirEntries(drive) }))
    .filter((dir) => dir.entries.length);
  const dirFiles = dirs.reduce((sum, dir) => sum + dir.entries.filter((entry) => entry.data).length, 0);
  const states = withStates ? machine.state_keys().map((key) => [key, machine.state_data(key)]).filter(([, bytes]) => bytes) : [];
  const bytes = await writeZip(
    exportEntries({ files, states, dirs, games: gamesOf(visitArchives), disk: diskName, now: new Date() }),
  );
  const name = `${diskName ?? 'rust-dos'}-saves_${captureStamp()}.zip`;
  return { name, bytes, files: files.length, states: states.length, dirs: dirs.length, dirFiles, failed };
}

/// The changes the browser keeps for the directory at `url`, which this
/// page doesn't mount: its records (storage.js dirRecords) as entries,
/// [{name, data, time, key, base}].
async function storedDirEntries(url) {
  return (await store.dirRecords(url)).map((record) => ({ ...record, data: record.data ?? null, time: record.time ?? null }));
}

/// What the export `bytes` holds (saves.js readExport), with `mismatch`,
/// why it is another game's, or null, `replaced`, the DOS paths of the
/// files on C: it replaces, `replacedStates`, the keys of the slots
/// whose other save state it replaces, `targets`, where each directory's
/// changes go (saves.js dirTargets), `replacedDir`, the files of the
/// directories' drives that it replaces, `programs`, the files DOS runs
/// that it adds or changes, and `elsewhere`, what it has for directories this page
/// doesn't mount, as the page names them.
async function readSaves(bytes) {
  withC();
  const contents = readExport(await unzip(bytes));
  const same = (a, b) => a.length === b.length && a.every((byte, i) => byte === b[i]);
  const { targets, mismatch: moved } = dirTargets(contents.dirs, mountedDirs());
  // Putting the changes on a drive mounts it again, which closes the
  // files programs have open there: a game running from the drive would
  // lose them.
  for (const { drive } of targets) {
    const open = drive === undefined ? 0 : machine.dir_files_open(drive);
    if (open) {
      throw new Error(
        `a program has ${open === 1 ? 'a file' : `${open} files`} open on ${letter(drive)}, which the import would close: quit the game and import at the DOS prompt`,
      );
    }
  }
  const replacedDir = [];
  const elsewhere = [];
  const stampOf = (path) => machine.file_stamp(path);
  const dataOf = (path) => machine.read_c_file(path);
  const programs = addedPrograms(contents.files, stampOf, dataOf).map((path) => `C:\\${path}`);
  for (const [i, dir] of contents.dirs.entries()) {
    const { drive, url } = targets[i];
    if (drive === undefined && !store) {
      continue;
    }
    const current = drive === undefined ? await storedDirEntries(url) : dirEntries(drive);
    const { replaced } = mergeDirEntries(current, dir.entries);
    replacedDir.push(...replaced.map((name) => dirPathName(drive, url, name)));
    if (drive === undefined) {
      elsewhere.push(`${fileCount(dir.entries.filter((entry) => entry.data).length)} for ${url}`);
    }
    programs.push(...dirPrograms(current, dir.entries).map((name) => dirPathName(drive, url, name)));
  }
  return {
    ...contents,
    targets,
    replacedDir,
    programs,
    elsewhere,
    mismatch: [gamesMismatch(contents.manifest.games, gamesOf(visitArchives)), moved].filter(Boolean).join('; ') || null,
    replaced: replacedBy(contents.files, stampOf, dataOf),
    replacedStates: contents.states
      .filter(({ key, data }) => {
        const now = machine.state_data(key);
        return now && !same(now, data);
      })
      .map(({ key }) => key),
  };
}

/// Put what readSaves read on C:, in the save states' slots and on the
/// server directories' drives: {files, replaced, states, replacedStates,
/// dirs, dirFiles, replacedDirFiles, failed}, with the reasons of what
/// couldn't be written or kept. A file that an archive put on C: and the
/// game changed keeps the record's entry the export has, so a later ?zip=
/// copy keeps it. A directory's changes go over those its drive has
/// (saves.js mergeDirEntries); those of a directory this page doesn't
/// mount go in the browser's storage, by its address, for a later visit.
async function importSaves(contents) {
  withC();
  let files = 0;
  const failed = [];
  let dirs = 0;
  let dirFiles = 0;
  for (const [i, dir] of contents.dirs.entries()) {
    const { drive, url } = contents.targets[i];
    const count = dir.entries.filter((entry) => entry.data).length;
    try {
      if (drive !== undefined) {
        machine.dir_replace(drive, dirSaved(mergeDirEntries(dirEntries(drive), dir.entries).entries));
      } else if (store) {
        // The changes not saved yet, such as those of a drive just
        // ejected, would go over the import's records after it.
        await saveC();
        if (dirSaveFailed) {
          throw new Error("the server directories' earlier changes can't be saved in the browser's storage now");
        }
        const current = await storedDirEntries(url);
        const merged = mergeDirEntries(current, dir.entries).entries;
        const bases = new Map(current.map((entry) => [entry.key, entry.base ?? null]));
        const keys = new Set();
        const writes = merged.map((entry) => {
          const key = dirKey(entry.name);
          keys.add(key);
          return [dirRecordKey(url, key), { name: entry.name, data: entry.data, time: entry.time, base: bases.get(key) ?? null }];
        });
        for (const entry of current) {
          if (!keys.has(entry.key)) {
            writes.push([dirRecordKey(url, entry.key), null]);
          }
        }
        await store.save([], [], writes);
      } else {
        throw new Error("this page doesn't mount it, and C: is in memory only");
      }
      dirs++;
      dirFiles += count;
    } catch (error) {
      failed.push(`The changes to ${url} weren't imported: ${error.message ?? error}`);
    }
  }
  for (const file of contents.files) {
    try {
      machine.put_file(file.path, file.long, file.data, file.time, file.date);
      files++;
      if (file.entry) {
        unsavedZip.set(file.path, file.entry);
      }
    } catch (error) {
      failed.push(error.message ?? String(error));
    }
  }
  for (const { key, data } of contents.states) {
    machine.put_state(key, data);
  }
  if (contents.states.length) {
    if (store) {
      try {
        await store.saveStates(contents.states.map(({ key, data }) => [key, data]));
      } catch (error) {
        failed.push(`The save states can't be kept in the browser's storage, and are lost when the page closes: ${error.message ?? error}`);
      }
    } else if (!statesLost) {
      toast("Save states are lost when the page closes: the page isn't keeping them in the browser's storage.", 'warn');
      statesLost = true;
    }
  }
  if (files || dirs) {
    saveC();
    askToKeepC();
  }
  return {
    files,
    replaced: contents.replaced.length,
    states: contents.states.length,
    replacedStates: contents.replacedStates.length,
    dirs,
    dirFiles,
    replacedDirFiles: contents.replacedDir.length,
    failed,
  };
}

/// What restoring the archives' files and the server directories' files
/// does, before it is done: planRestore's plan for C:, with `dirs`, the
/// plan for each directory's drive (saves.js planDirRestore, with its
/// drive and url). With `made`, the files the game made go too.
function restorePlan(made) {
  withC();
  if (!visitArchives.length && !serverDirs.size) {
    throw new Error('no ?zip= archive was copied to C: and no ?dir= directory is mounted on this visit, so there are no game files to put back');
  }
  if (!store) {
    throw new Error("C: is in memory only, so Restart starts over with the archives' and the server's files");
  }
  const plan = visitArchives.length ? planRestore(visitArchives, cFiles(), made) : { changed: [], made: [], dirs: [] };
  plan.serverDirs = mountedDirs().map(({ drive, url }) => ({
    drive,
    url,
    ...planDirRestore(dirEntries(drive), new Set(dirStamps.get(url)?.keys() ?? []), made),
  }));
  return plan;
}

/// Delete what `plan` says and restart, which copies the archives'
/// files again where they are missing. Returns the counts. Nothing is
/// deleted while C: can't be saved, as the restart then wouldn't happen.
async function restoreGame(plan) {
  await saveC();
  if (saveFailed) {
    throw new Error("C: can't be saved in the browser's storage now, so nothing was changed");
  }
  const failed = [];
  // The drives first: the restart would mount them with the records the
  // browser has, so they have to be saved before anything is deleted.
  let changed = 0;
  let madeCount = 0;
  let dirsChanged = false;
  for (const dir of plan.serverDirs ?? []) {
    if (!dir.back.length && !dir.made.length) {
      continue;
    }
    try {
      machine.dir_replace(dir.drive, dirSaved(dir.keep));
      changed += dir.back.length;
      madeCount += dir.made.length;
      dirsChanged = true;
    } catch (error) {
      failed.push(`${dir.url}: ${error.message ?? error}`);
    }
  }
  if (dirsChanged) {
    await saveC();
    if (dirSaveFailed || saveFailed) {
      throw new Error(
        "the server directories' drives have the server's files back, but that can't be saved in the browser's storage now, so C: is left as it is and the machine isn't restarted",
      );
    }
  }
  for (const path of [...plan.changed, ...plan.made]) {
    try {
      machine.remove_c(path, false);
    } catch (error) {
      failed.push(error.message ?? String(error));
    }
  }
  for (const path of plan.dirs) {
    try {
      machine.remove_c(path, true);
    } catch {
      // Not empty: something in it couldn't be deleted, which `failed`
      // says already.
    }
  }
  changed += plan.changed.length;
  madeCount += plan.made.length;
  if (failed.length) {
    toast(failed.length === 1 ? failed[0] : `${failed.length} files weren't deleted. ${failed[0]}`, 'warn');
  }
  setTimeout(restart);
  return { changed, made: madeCount, failed };
}

/// Ask the player: `title`, `text`, and the lines `list`, with `ok` the
/// button that goes ahead. True if it was clicked.
function ask(title, text, list, ok, { shown = 8, loses = false } = {}) {
  const dialog = $('ask');
  $('ask-title').textContent = title;
  $('ask-text').textContent = text;
  $('ask-list').replaceChildren(
    ...list.slice(0, shown).map((line) => Object.assign(document.createElement('li'), { textContent: line })),
    ...(list.length > shown ? [Object.assign(document.createElement('li'), { textContent: `and ${list.length - shown} more` })] : []),
  );
  $('ask-ok').textContent = ok;
  // For themes: whether the answer loses files the player has.
  $('ask-ok').classList.toggle('loses', loses);
  dialog.returnValue = '';
  openDialog(dialog);
  return new Promise((resolve) => {
    dialog.addEventListener('close', () => resolve(dialog.returnValue === 'ok'), { once: true });
  });
}

/// The saves part of Drives: Restore only where this visit copied an
/// archive that can be put back.
function showSaves() {
  $('restore-row').hidden = !(visitArchives.length || serverDirs.size) || !store;
}

/// `n` files, in words.
const fileCount = (n) => `${n} ${n === 1 ? 'file' : 'files'}`;

/// What an export or import holds, in words: `onC` for C:'s files (left
/// out when there are none and there is something else), the server
/// directories' files and the save states of `counts` ({files, dirs,
/// dirFiles, states}).
function savesCounted(onC, counts) {
  const parts = counts.files || (!counts.dirs && !counts.states) ? [onC] : [];
  if (counts.dirs) {
    parts.push(`${fileCount(counts.dirFiles)} of ${counts.dirs === 1 ? 'a server directory' : `${counts.dirs} server directories`}`);
  }
  if (counts.states) {
    parts.push(`${counts.states} ${counts.states === 1 ? 'save state' : 'save states'}`);
  }
  return parts.length > 1 ? `${parts.slice(0, -1).join(', ')} and ${parts.at(-1)}` : parts[0];
}

$('export-saves').addEventListener('click', async () => {
  try {
    const saves = await exportSaves($('export-states').checked);
    if (!saves.files && !saves.states && !saves.dirs) {
      const where = serverDirs.size ? 'C: and the drives whose changes are kept have' : 'C: has';
      toast($('export-states').checked ? `${where} no saved games or changed files, and there are no save states, to export.` : `${where} no saved games or changed files to export.`);
      return;
    }
    saveBlob(new Blob([saves.bytes], { type: 'application/zip' }), saves.name);
    toast(`Exported ${savesCounted(`${fileCount(saves.files)} of C:`, saves)} to ${saves.name}`);
    if (saves.failed.length) {
      toast(`${saves.failed.length === 1 ? 'This is' : `${saves.failed.length} files or directories are`} not in the export: ${saves.failed.slice(0, 3).join('; ')}`, 'warn');
    }
  } catch (error) {
    toast(`The saves can't be exported: ${error.message ?? error}`, 'warn');
  }
});

$('import-saves').addEventListener('click', () => $('saves-input').click());

/// The Import saves flow for the export `bytes`, called `name`: read it,
/// ask about another game's saves and what it replaces, and import.
async function importFromPage(name, bytes) {
  try {
    const contents = await readSaves(bytes);
    if (contents.mismatch && !(await ask("Another game's saves", `${name}: ${contents.mismatch}. Import them anyway?`, [], 'Import'))) {
      return;
    }
    const replaced = [
      ...contents.replaced.map((path) => `C:\\${path}`),
      ...contents.replacedDir,
      ...contents.replacedStates.map((key) => `Save state ${key}`),
    ];
    if (replaced.length) {
      const text = `${name} replaces ${replaced.length === 1 ? 'this file or save state' : `these ${replaced.length} files and save states`} with its own, and what is there now is lost.`;
      if (!(await ask('Replace files and save states?', text, replaced, 'Replace', { loses: true }))) {
        return;
      }
    }
    // Saved games are data. A program, or a file that goes where the
    // player doesn't see it, is named before it is there.
    const more = [...contents.programs, ...contents.elsewhere];
    if (more.length) {
      const has = [
        contents.programs.length ? 'files that DOS runs' : '',
        contents.elsewhere.length ? "files for a directory that this page doesn't have" : '',
      ].filter(Boolean);
      const text = `${name} adds or changes ${has.join(' and ')}. Import it only if you made it, or trust who did.`;
      if (!(await ask('Import more than saved games?', text, more, 'Import', { shown: 500 }))) {
        return;
      }
    }
    const result = await importSaves(contents);
    toast(`Imported ${savesCounted(`${fileCount(result.files)} to C:`, result)} from ${name}`);
    if (result.failed.length) {
      toast(result.failed.length === 1 ? result.failed[0] : `${result.failed.length} files weren't imported. ${result.failed[0]}`, 'warn');
    }
  } catch (error) {
    toast(`${name} can't be imported: ${error.message ?? error}`, 'warn');
  }
}

$('saves-input').addEventListener('change', async (event) => {
  const [file] = event.target.files;
  event.target.value = '';
  if (file) {
    await importFromPage(file.name, new Uint8Array(await file.arrayBuffer()));
  }
});

$('restore-game').addEventListener('click', async () => {
  try {
    const plan = restorePlan($('restore-made').checked);
    const names = [...new Set([...visitArchives.map((archive) => archive.name), ...plan.serverDirs.map((dir) => dir.url)])].join(', ');
    const lines = [
      ...plan.changed.map((path) => `C:\\${path} (put back)`),
      ...plan.made.map((path) => `C:\\${path} (deleted)`),
      ...plan.serverDirs.flatMap((dir) => [
        ...dir.back.map((name) => `${dirPathName(dir.drive, dir.url, name)} (put back)`),
        ...dir.made.map((name) => `${dirPathName(dir.drive, dir.url, name)} (deleted)`),
      ]),
    ];
    const made = plan.made.length || plan.serverDirs.some((dir) => dir.made.length);
    const text = lines.length
      ? `The files of ${names} that changed are put back as the archive or the server has them${made ? ', the files the game made are deleted' : ''}, and the machine restarts.`
      : `The files of ${names} are as the archive or the server has them. The machine restarts, and copies any that are missing.`;
    if (await ask('Restore game files?', text, lines, 'Restore and restart', { loses: true })) {
      await restoreGame(plan);
    }
  } catch (error) {
    toast(`The game files can't be restored: ${error.message ?? error}`, 'warn');
  }
});

/// The data of the bridge's `import`: an ArrayBuffer, a typed array or a
/// Blob.
async function bytesOf(data) {
  if (data instanceof ArrayBuffer) {
    return new Uint8Array(data);
  }
  if (ArrayBuffer.isView(data)) {
    return new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
  }
  if (data instanceof Blob) {
    return new Uint8Array(await data.arrayBuffer());
  }
  throw new Error('data has to be an ArrayBuffer, a typed array or a Blob');
}

// ---------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------

/// Whether the settings window was open when the page last looked. The
/// emulator draws it over the screen; it has the keyboard and the mouse
/// while it is open.
let settingsShown = false;
let shownAspect;
/// The CRT look and filter WebGL draws with.
let shownLook;

/// Hand the settings window input, then take care of what came of it.
function settingsInput(action) {
  guard(() => {
    action();
    syncSettings();
    showDrives();
  });
}

/// Keep up with the settings window: it takes the keyboard and the mouse
/// from DOS as it opens, asks for disk images, saves the settings for the
/// page to keep and changes how the picture is shown.
function syncSettings() {
  const open = machine.settings_open();
  if (open && !settingsShown) {
    releaseInput();
    document.exitPointerLock?.();
  }
  settingsShown = open;
  const drive = machine.take_image_request();
  if (drive !== undefined) {
    pickImage(drive < 0 ? undefined : drive);
  }
  const text = machine.take_saved_config();
  if (text !== undefined && !remember(CONFIG_KEY, text)) {
    toast("The settings can't be kept: this browser doesn't let the page store them.", 'warn');
  }
  const games = machine.take_saved_games();
  if (games !== undefined && !foreign.includes('null') && !remember(gamesKey(), games)) {
    toast("The game profiles can't be kept: this browser doesn't let the page store them.", 'warn');
  }
  keepStates();
  showPicture();
}

let statesLost = false;

/// Keep the save states saved or emptied since the last time in the
/// browser's storage.
function keepStates() {
  const keys = machine.take_state_changes();
  if (!keys.length) {
    return;
  }
  if (!store) {
    if (!statesLost) {
      toast("Save states are lost when the page closes: the page isn't keeping them in the browser's storage.", 'warn');
    }
    statesLost = true;
    return;
  }
  const changes = keys.map((key) => [key, machine.state_data(key) ?? null]);
  store.saveStates(changes).catch((error) => {
    toast(`The save state can't be kept in the browser's storage: ${error.message ?? error}`, 'warn');
  });
}

/// Give the machine the save states the browser keeps.
async function restoreStates() {
  if (!store) {
    return;
  }
  try {
    for (const [key, bytes] of await store.states()) {
      machine.put_state(key, bytes);
    }
  } catch (error) {
    toast(`The save states couldn't be read back from the browser's storage: ${error.message ?? error}`, 'warn');
  }
}

/// Show the picture as the settings have it: stretched to 4:3 or not,
/// sharp, hard or smooth, through an upscaler or not, through a CRT shader
/// or not, on a colour or a monochrome tube, bent and glowing as the CRT
/// look's settings say.
function showPicture() {
  if (screenGl) {
    const look = {
      name: machine.shader(),
      upscaler: machine.upscaler(),
      filter: machine.filter(),
      mono: machine.mono(),
      curvature: Array.from(machine.shader_curvature()),
      glow: machine.shader_glow(),
    };
    const same = ['name', 'upscaler', 'filter', 'mono', 'glow'].every((key) => look[key] === shownLook?.[key]);
    if (!same || look.curvature.join() !== shownLook.curvature.join()) {
      shownLook = look;
      screenGl.select(look.name, look.filter, look.mono, look.curvature, look.glow, look.upscaler);
      machine.refresh_picture();
      const [width, height] = [machine.shader_width(), machine.shader_height()];
      if (machine.screen_width() && machine.screen_height()
        && (!screenGl.native(width, height) || (width && height))) {
        draw();
      }
    }
  } else {
    canvas.classList.toggle('smooth', machine.smooth());
  }
  if (machine.aspect() !== shownAspect) {
    shownAspect = machine.aspect();
    layout();
  }
}

function openSettings() {
  settingsInput(() => {
    if (!machine.settings_open()) {
      machine.toggle_settings();
    }
  });
}

/// The configuration file as text, for what the settings window doesn't
/// have: `[autoexec]`.
function openConfigFile() {
  if (!machine || halted || $('config-file').open) {
    return;
  }
  $('config').value = remembered(CONFIG_KEY, DEFAULT_CONFIG);
  const warnings = $('config-warnings');
  warnings.replaceChildren(
    ...machine.warnings().map((warning) => {
      const item = document.createElement('li');
      item.textContent = warning;
      return item;
    }),
  );
  openDialog($('config-file'));
}

$('open-settings').addEventListener('click', openSettings);
$('open-config').addEventListener('click', openConfigFile);
$('config-defaults').addEventListener('click', () => {
  $('config').value = DEFAULT_CONFIG;
});
$('config-save').addEventListener('click', () => {
  remember(CONFIG_KEY, $('config').value);
  restart();
});

// ---------------------------------------------------------------------
// The rest of the bar
// ---------------------------------------------------------------------

$('sound').addEventListener('click', () => {
  setSound(!speaker.muted, false);
});

$('screenshot').addEventListener('click', () => {
  if (machine) {
    screenshot();
  }
});

$('record').addEventListener('click', () => {
  if (machine) {
    toggleRecording();
  }
});

/// Show the screen in full screen. Throws if the browser won't.
async function fullscreen() {
  await $('stage').requestFullscreen();
  // Keys like Esc and Ctrl+W then go to DOS, where the browser allows it:
  // in a top-level page, never in a frame.
  try {
    await navigator.keyboard?.lock?.();
  } catch {
    // Full screen works without it.
  }
}

$('fullscreen').addEventListener('click', async () => {
  try {
    await fullscreen();
  } catch (error) {
    toast(`Full screen isn't available: ${error.message ?? error}`, 'warn');
  }
});

// Buttons give the keyboard back to DOS once clicked.
document.querySelector('.bar').addEventListener('click', (event) => event.target.closest('button')?.blur());
$('drive-chips').addEventListener('click', (event) => event.target.closest('button')?.blur());

$('restart').addEventListener('click', () => location.reload());

new ResizeObserver(layout).observe($('stage'));
document.addEventListener('fullscreenchange', layout);
if (screenGl) {
  watchPixelRatio();
}

document.addEventListener('visibilitychange', () => {
  if (document.hidden) {
    releaseInput();
    saveC();
  }
});
window.addEventListener('pagehide', () => saveC());

// ---------------------------------------------------------------------
// Start
// ---------------------------------------------------------------------

/// Start the WebAssembly module from pkg/rust_dos_web_bg.wasm.gz, which
/// build.sh makes at about half the plain module's size, and from the plain
/// one where there's no .gz or the browser can't unpack it. A server that
/// sends the .gz with Content-Encoding: gzip has the browser unpack it
/// already: only what starts with gzip's magic bytes is unpacked here.
async function loadEmulator() {
  if (typeof DecompressionStream === 'function') {
    const response = await fetch(new URL('./pkg/rust_dos_web_bg.wasm.gz', import.meta.url)).catch(() => null);
    if (response?.ok) {
      let bytes = new Uint8Array(await response.arrayBuffer());
      if (bytes[0] === 0x1f && bytes[1] === 0x8b) {
        const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip'));
        bytes = new Uint8Array(await new Response(stream).arrayBuffer());
      }
      return init({ module_or_path: bytes });
    }
  }
  return init();
}

async function start() {
  showSound();
  // The archives and settings files download while the emulator loads.
  emulatorLoading = loadEmulator();
  const downloads = [];
  for (const [name, value] of params) {
    // Where the file came from (fetchSource).
    const urls = [];
    if (name === 'zip') {
      downloads.push(downloadZip(value, urls).then((zip) => ({ zip, urls, value })));
    } else if (name === 'conf') {
      downloads.push(downloadConf(value, urls).then((conf) => ({ conf, urls, value })));
    } else if (name === 'dir') {
      downloads.push(downloadDirIndex(value, urls).then((dir) => ({ dir, urls, value })));
    }
  }
  try {
    wasm = await emulatorLoading;
  } catch (error) {
    $('loading').querySelector('p').textContent = `Rust-DOS didn't load: ${error.message ?? error}`;
    bridge.emit('halted', { message: `Rust-DOS didn't load: ${error.message ?? error}` });
    return;
  }
  const sources = (await Promise.all(downloads)).map((source) => ({
    ...source,
    foreign: foreignOrigins(source.urls, ownOrigin, listedSources.origins),
  }));
  foreign = [...new Set(sources.flatMap((source) => source.foreign))].sort();
  // The player is asked before anything is kept or set up.
  const asked = startQuestion(sources);
  if (asked) {
    await startClicked();
    rememberStarted(asked);
    $('loading').hidden = false;
  }
  await openStore();
  const dropped = await droppedArchives();
  // A game from another site reads whatever is on its drives, and could
  // send it back there: none of this site's files go beside it.
  const beside = foreign.length ? sources.filter((source) => !source.foreign.length) : [];
  for (const { value } of beside) {
    toast(`${value} isn't used: it is this site's, and the game is from ${originNames(foreign)}`, 'warn');
  }
  const downloaded = [...sources.filter((source) => !beside.includes(source)), ...dropped.zips];
  // The directories' drives, picked now for their settings files'
  // commands: C: and Z: are the machine's, and the archives' [drives]
  // and automount folders name theirs.
  const dirs = downloaded.map(({ dir }) => dir).filter(Boolean);
  const taken = new Set([DRIVE_C, DRIVE_Z]);
  for (const { zip } of downloaded) {
    const text = zip && archiveSettings(zip.files);
    for (const drive of text == null ? [] : drivesNamedIn(text)) {
      taken.add(drive);
    }
    for (const drive of zip ? Machine.automount_drives(archivePaths(zip)) : []) {
      taken.add(drive);
    }
  }
  assignDrives(dirs, taken).forEach((drive, i) => (dirs[i].drive = drive));
  // The directories' drives come with the changes the browser keeps,
  // which are with C: (openStore, above).
  for (const dir of dirs) {
    dir.kept = await keptDirChanges(dir.url);
  }
  // The saved settings, then each settings file, then the page address's.
  const fromUrl = urlSettings();
  let files;
  let mounted;
  for (;;) {
    files = settingsFiles(downloaded);
    const overrides = [...files.map((file) => file.text), fromUrl.text];
    const folders = files.map((file) => file.folder);
    machine = new Machine(remembered(CONFIG_KEY, DEFAULT_CONFIG), overrides, folders);
    // The directories are mounted at once: one that can't be leaves its
    // rust-dos.conf out, whose commands would start on another drive, and
    // the machine is made again without it.
    mounted = mountServerDirs(dirs);
    const lost = dirs.filter((dir, i) => !mounted[i][1] && dir.conf != null);
    if (!lost.length) {
      break;
    }
    for (const dir of lost) {
      dir.conf = null;
    }
    serverDirs.clear();
    dirStamps.clear();
    dirBases.clear();
    unsavedDirs.clear();
    machine.free();
  }
  machine.set_games(remembered(gamesKey(), '{}'));
  setUpTouch();
  machine.set_muted(speaker.muted, false);
  if (params.has('log')) {
    machine.log_to_console();
  }
  machine.set_shaders_available(screenGl !== null);
  for (const warning of machine.warnings()) {
    toast(`Settings: ${warning}`, 'warn');
  }
  for (const { from, text, archive } of files) {
    for (const warning of Machine.config_warnings(text, Boolean(archive))) {
      toast(`${from}: ${warning}`, 'warn');
    }
    toast(`The settings in ${from} apply to this visit only.`);
  }
  // The lines of the address's settings are the page's, so the warnings
  // leave their numbers out.
  const urlWarnings = Machine.config_warnings(fromUrl.text, false).map((warning) => warning.replace(/^line \d+: /, ''));
  for (const warning of [...fromUrl.skipped, ...urlWarnings]) {
    toast(`Settings: ${warning}`, 'warn');
  }
  if (fromUrl.count) {
    const settings = fromUrl.count === 1 ? '1 setting' : `${fromUrl.count} settings`;
    toast(`${settings} from the page address apply to this visit only.`);
  }
  await setUpC();
  await restoreStates();
  for (const { zip } of downloaded) {
    if (zip) {
      const text = archiveSettings(zip.files);
      const taken = await mountArchiveInTurn(zip, text ?? '');
      visitArchives.push({ name: zip.name, files: await copyZipToC(zip.url, zip.files, taken) });
    }
  }
  for (const file of dropped.images) {
    try {
      await insertImage(file);
    } catch (error) {
      toast(`${file.name}: ${error.message ?? error}`, 'warn');
    }
  }
  for (const [message, ok] of mounted) {
    toast(message, ok ? '' : 'warn');
  }
  showPicture();
  cSetUp = true;
  // A player who clicked Start already isn't asked for a second click,
  // unless a page around this one has something to do first.
  const waits = !autostart && (!asked || bridge.open);
  bridge.emit('ready', { autostart: !waits });
  if (waits) {
    await startClicked();
  }
  const notes = [
    // The box above the prompt is 74 characters wide, which is room for a
    // name of 58.
    ...(store && diskName !== null ? [`C: is the disk ${diskName}.`] : []),
    ...(store && foreign.length ? ['C: is for the games of one site, apart from yours.'] : []),
    store ? "C: is kept in this browser's storage." : 'C: is in memory only, and is lost when the page closes.',
    'Drop files, folders, .zip and .7z archives or disk images here to add them.',
  ];
  const told = machine.boot(notes, params.getAll('run'), params.has('game'));
  if (told) {
    toast(told, 'warn');
  }
  booted = true;
  bridge.emit('booted');
  // ?game= launches a game profile once the startup commands have run.
  for (const game of params.getAll('game')) {
    try {
      machine.launch_game(game);
    } catch (error) {
      toast(error.message ?? String(error), 'warn');
    }
  }
  showDrives();
  layout();
  $('loading').hidden = true;
  framing = true;
  requestAnimationFrame(frame);
  setInterval(saveC, SAVE_EVERY_MS);
  prefetchServerDirs(dirs);
}

// ---------------------------------------------------------------------
// Embedding: ?embed=1 and the messages of the page around this one
// ---------------------------------------------------------------------

if (embed) {
  document.body.classList.add('embed');
}

/// What the player clicked Start for in this tab (startQuestion), which a
/// reload doesn't ask about again.
const STARTED_KEY = 'rust-dos.started';

function rememberStarted(question) {
  try {
    sessionStorage.setItem(STARTED_KEY, question);
  } catch {
    // The page then asks again after a reload.
  }
}

/// Put on the Start screen what the player is to know before the machine
/// is set up with `sources`: that a game is from another site, or the
/// commands of a link that isn't on this one. Returns the question, or
/// null if there is none or it was answered in this tab.
function startQuestion(sources) {
  const arrival = { ancestors: pagesAround(window), referrer: document.referrer };
  if (!foreign.length && arrivedFromSite(arrival, ownOrigin, listedParents.origins)) {
    return null;
  }
  const texts = [...sources.map(({ conf }) => conf?.text ?? ''), urlSettings().text];
  const commands = [...texts.flatMap((text) => Machine.config_commands(text)), ...params.getAll('run')];
  if (!foreign.length && !commands.length) {
    return null;
  }
  const question = JSON.stringify([location.href, foreign, commands]);
  try {
    if (sessionStorage.getItem(STARTED_KEY) === question) {
      return null;
    }
  } catch {
    // No reload is known then.
  }
  const these = commands.length === 1 ? 'this command' : 'these commands';
  $('start-note').textContent = foreign.length
    ? `This game is from ${originNames(foreign)}. It gets a C: of its own, apart from yours.${commands.length ? ` The link runs ${these} there:` : ''}`
    : `The link runs ${these} on your C:. Start only if you trust where you found it.`;
  $('start-commands').replaceChildren(
    ...commands.map((command) => {
      const item = document.createElement('li');
      item.textContent = command;
      return item;
    }),
  );
  $('start-question').hidden = false;
  return question;
}

/// Show Start, and wait until it is clicked or, once the machine is set
/// up, the page around this one sends start.
let askStart = () => {};
async function startClicked() {
  $('loading').hidden = true;
  $('start').hidden = false;
  await new Promise((resolve) => {
    askStart = resolve;
  });
  $('start').hidden = true;
  $('start-question').hidden = true;
}
$('start-button').addEventListener('click', () => {
  speaker.start();
  askStart();
});

/// The machine, once it is set up; else the command needing it fails.
function ready() {
  if (!machine || halted) {
    throw new Error(halted ? 'the machine has stopped' : "the machine isn't set up yet");
  }
  return machine;
}

/// DOS has started; else the command needing it fails.
function running() {
  ready();
  if (!booted) {
    throw new Error("DOS hasn't started yet");
  }
  return machine;
}

/// The string `name` of `message`, or an error.
function text(message, name) {
  if (typeof message[name] !== 'string') {
    throw new Error(`${name} has to be a string`);
  }
  return message[name];
}

/// What the commands give back as their result: the state of the
/// machine.
function status() {
  return {
    booted,
    halted,
    paused: Boolean(machine && booted && !halted && machine.paused()),
    muted: speaker.muted,
    program: machine && booted && !halted ? machine.program() : '',
  };
}

const DIALOGS = {
  drives: () => openDrives(),
  settings: () => openSettings(),
  config: () => openConfigFile(),
  states: () => settingsInput(() => machine.show_states()),
};

bridge.commands = {
  status: () => status(),
  start: () => {
    ready();
    // Sound starts where the browser allows it without a click.
    speaker.start();
    askStart();
    return status();
  },
  pause: () => {
    running().set_paused(true);
    return status();
  },
  resume: () => {
    running().set_paused(false);
    return status();
  },
  // The reply goes first: the page that reloads sends ready again.
  restart: () => {
    setTimeout(restart);
    return null;
  },
  fullscreen: () => fullscreen(),
  mute: () => {
    setSound(true, false);
    return status();
  },
  unmute: () => {
    setSound(false, false);
    return status();
  },
  type: (message) => {
    running().type_text(text(message, 'text'));
    return null;
  },
  exec: (message) => {
    const line = text(message, 'command');
    if (/[\r\n]/.test(line)) {
      throw new Error('command has to be one line');
    }
    running();
    commandsWaiting.push(line);
    runWaitingCommands();
    return null;
  },
  open: (message) => {
    running();
    const name = text(message, 'dialog');
    if (!Object.hasOwn(DIALOGS, name)) {
      throw new Error(`there is no dialog ${JSON.stringify(name)}; there are ${Object.keys(DIALOGS).join(', ')}`);
    }
    DIALOGS[name]();
    return null;
  },
  // The export's zip goes to the parent as an ArrayBuffer it then owns.
  export: async (message) => {
    const states = message.states ?? true;
    if (typeof states !== 'boolean') {
      throw new Error('states has to be true or false');
    }
    const saves = await exportSaves(states);
    const data = saves.bytes.buffer;
    return new Transfer(
      {
        name: saves.name,
        data,
        size: data.byteLength,
        files: saves.files,
        states: saves.states,
        dirs: saves.dirs,
        dirFiles: saves.dirFiles,
        failed: saves.failed,
      },
      [data],
    );
  },
  import: async (message) => {
    const contents = await readSaves(await bytesOf(message.data));
    if (contents.mismatch && message.force !== true) {
      throw new Error(`${contents.mismatch}; send force: true to import them anyway`);
    }
    return importSaves(contents);
  },
  // The reply goes first, then the page restarts, as for restart.
  restore: async (message) => {
    const made = message.made ?? 'keep';
    if (made !== 'keep' && made !== 'delete') {
      throw new Error('made has to be "keep" or "delete"');
    }
    return await restoreGame(restorePlan(made === 'delete'));
  },
};
window.addEventListener('message', (event) => bridge.handle(event));

/// Command lines `exec` sent, which wait for the text `type` is typing:
/// the shell would take one in the middle of a typed line.
const commandsWaiting = [];

function runWaitingCommands() {
  while (commandsWaiting.length && !machine.typing()) {
    machine.run_command(commandsWaiting.shift());
  }
}

/// The program the page around this one was last told runs.
let toldProgram = '';

/// Tell the page around this one which program runs, if that changed.
function tellProgram() {
  const program = machine.program();
  if (program !== toldProgram) {
    toldProgram = program;
    bridge.emit('program', { name: program });
  }
}

for (const message of [...listedSources.refused, ...listedParents.refused, ...parents.refused]) {
  toast(message, 'warn');
}

start();
