# CPU speed (cycles) {#cycles}

How fast the emulated processor runs, in instructions per millisecond.

- **auto**: the default. This setting has the emulator watch the frames 
  a game draws and gives it as much speed as needed for the target 
  framerate. This is either determined by the game itself (many use 
  20, 30 or similar hardcoded fps values), the monitor, or user input.
  Games that don't draw full frames (mostly early games from the 1980s)
  run at 3000 cycles. Such games can be forced to a higher cycle value 
  by typing **auto 10000**.
  While they load from their disks, they get all the speed there is, up
  to 200000 for DOS games that need no DOS extender.
  Games for DOS extenders (DOS/4GW) get all the speed there is. 
  Finding the speed takes a few seconds when a game starts.
- **auto 10000-60000**, typed: a range, for a game whose speeds you
  know. It runs at the higher speed, or at the most your computer holds
  under it, and never below the lower one. DOS games that need no DOS
  extender get no more than 200000 of it. If your computer is too slow
  for the lower speed, the game runs in slow motion: type **auto**
  instead, and it may keep its pace, with fewer pictures.
- **max**: as fast as your computer allows. DOS games that need no DOS
  extender get no more than 200000, unless **CPU core** is **dynamic**:
  faster, some of them stop with "Runtime error 200". If **auto** was
  too slow for a game, a range is usually better: it starts at the lower
  speed at once, and warns you if the game runs badly on your computer.
  With a high second number, such as **auto 50000-1000000**, it works much
  like **max** with a least speed.
- A number: a fixed speed. **3000** is about a 286, **10000** a fast
  386, **50000** a fast 486.

If a game runs far too fast (a 1980s game where enemies zip across the
screen, or music plays at double speed), try **1000** to **5000**. If a
game runs too fast or too slow at auto, give it a number.

> **Ctrl+F11** and **Ctrl+Shift+F11** slow down and speed up the CPU
> while a game runs, from the speed it has. At auto, they change to a
> fixed speed.

# Auto speed target {#auto-fps}

The frame rate auto speed aims for, at most. **auto**, the default,
aims for the display's refresh rate (70 for most VGA games): frames
faster than that are never seen.

A number gives games only enough speed for that many frames a second.
A lower one, such as **30**, saves your computer's power where a game
would draw 70 frames a second if it could, or stops one that plays too
fast at high frame rates. A higher one, such as **120**, lets a game
that draws frames it doesn't show go faster. Games that cap their own
frame rate below it stay where they are.

Shown only while the CPU speed is auto.

# Auto: busy Windows at full {#auto-busy-os}

Windows 95 and 98 halt the processor, or wait in a loop the emulator
skips, while nothing runs. Once auto speed has seen a protected-mode
program idle like that, one that keeps it from idling for a whole
measurement, such as a 3D game building its scene, gets all the speed
your computer has. **off** treats it as any other program that draws
no frames, which auto speed slows down to a spinning menu's speed.

Shown only while the CPU speed is auto.

# CPU core {#core}

What runs the games' code:

- **auto**: the fast dynamic recompiler, or the interpreter where the
  recompiler can't run. Best for everything.
- **dynamic**: always the recompiler.
- **normal**: always the interpreter.

Both run games the same way, so there is no need to change this when a
game misbehaves.

# FPU arithmetic {#fpu}

How the floating-point unit (the 387 maths coprocessor) adds and
subtracts:

- **exact**: on 80 bits, as a real 387 does. Every game computes exactly
  what it would on a real PC. The default.
- **fast**: on the host's 64-bit doubles, as multiplications and
  divisions always are. Games that compute a lot with the FPU (Quake,
  flight simulators, 3D benchmarks) need noticeably less host CPU, which
  helps on slow hosts such as a Raspberry Pi.

Fast results can differ from a real machine's in their last digits, and
always round to nearest. Most games never notice. Pick **exact** if a
game draws or behaves oddly in fast mode, or for benchmarks that check
the FPU's precision.

Takes effect at once, on both CPU cores. Saved states load in either
mode.

# Processor {#cpu}

The processor games find: **386**, **486**, **Pentium**, **Pentium
MMX**, **K6-2**, **Pentium Pro**, **Pentium II** or **Pentium III**.

**486** suits almost everything. Pick **Pentium** for late-1990s games
that ask for one, and for 3dfx games; **Pentium MMX** for those that
need MMX; **Pentium II** for programs built for a Pentium Pro or later,
which use its conditional moves (CMOV); **Pentium III** for those that
need SSE. **K6-2** is AMD's Pentium MMX with 3DNow!, for the games with
code of their own for it. **Pentium Pro** is the Pentium II without MMX.
Takes effect at the DOS prompt.

While it says **(auto)**, the processor follows the video card: a
**486**, or a **Pentium III** with a ToadForce, whose games were written
for a Pentium II or better. Picking the ToadForce as the video card puts
a processor older than the Pentium II back to **(auto)**. A processor
you pick stays whatever the card is; **Delete** goes back to the
default.

# BIOS POST screen {#post}

A BIOS's power-on self test before DOS starts, and at each reboot: the
memory counted, the CPU, the drives and the sound cards. **quick** shows
it for a moment, **full** counts the memory as it is tested. **Del** while
it shows opens these settings as a BIOS setup, where **F10** saves them and
restarts the machine; **Esc** skips the memory test.

# Video card {#machine}

The display card games find, which decides the graphics they choose:

- **Super VGA (VESA)**: a VGA with high-resolution modes. Best for most
  games.
- **S3 Trio64**: for Windows 95 or 3.1 booted from a disk
  image.
- **S3 ViRGE (3D)**, **S3 ViRGE/VX (3D)**: for Direct3D games in
  Windows 95, with S3's driver installed there.
- **Rendition Vérité (3D)**: for DOS games' Vérité versions, such as
  Tomb Raider's (`3DPATCH\RENDVRT` on the Tomb Raider Gold CD).
- **VGA**, **EGA**, **CGA**, **Hercules**: older cards, for games that
  misbehave on newer ones, or to see a game's EGA or CGA graphics.
- **Tandy 1000**, **IBM PCjr**: the home computers some 1980s Sierra games have
  better graphics and sound for.

Takes effect at the DOS prompt.

# 3D drawn by {#renderer}

What draws the pictures of the 3D cards in the window: a 3dfx card (the
add-on, or a Voodoo3 or Banshee as the *Video card*) and the ToadForce.

- **Auto**: your graphics card draws every card, through OpenGL, where
  the window has it, and Rust-DOS on the processor where it hasn't. A
  3dfx card is drawn at a higher resolution (*3dfx OpenGL size*), with
  sharper edges and textures; the ToadForce is faster in most games.
- **OpenGL**: as **Auto**, but OpenGL is tried again on a graphics driver
  that ended an earlier start while it set OpenGL up, which **Auto**
  leaves alone. When the window has no OpenGL, a message says so.
- **Software**: Rust-DOS draws every card on the processor, at the
  card's own resolution, with the card's exact pixels. A 3dfx game can
  run faster this way on a weak graphics chip, or when it reads its
  picture back often; compare the two on the *Stats* page.

# 3dfx Voodoo Graphics {#voodoo}

Adds a 3dfx Voodoo 3D card, for games with a 3dfx or Glide version, such
as Tomb Raider's 3dfx patch. Games without such a version don't use it.

Set *Processor* to **Pentium** too: 3dfx games expect one. Takes effect
at the DOS prompt. A Voodoo3 or Banshee as the *Video card* is a 3dfx
card itself and leaves no room for this one, so the setting isn't shown
then.

# 3dfx memory {#voodoo-memory}

The Voodoo's memory: **12 MB** with two texture units (best) or **4 MB**
with one, as on the cheapest boards. Leave it at 12 MB unless a game
has trouble with it.

# 3dfx OpenGL size {#voodoo-scale}

How many times the Voodoo's resolution OpenGL draws at: **2x** turns
640x480 into 1280x960. Higher is sharper and takes more of your
graphics card.

# 3dfx OpenGL size in the CRT look {#voodoo-scale-shader}

With *3dfx OpenGL size* or *ToadForce OpenGL size* above 1x, **On**
keeps the CRT look's scanlines, mask and glow sized for the card's own
lines, as at 1x. **Off** gives a scanline to every pixel of the bigger
picture, so the lines are finer. Only the CRT looks use it, and it isn't
shown at 1x.

# 3dfx antialiasing {#voodoo-msaa}

Smooths the jagged edges of the 3dfx picture drawn with OpenGL by
multisampling (MSAA): **2x**, **4x** or **8x** samples a pixel, more
being smoother and taking more of your graphics card. It adds to *3dfx
OpenGL size*. Antialiasing forced in your graphics driver's control panel
doesn't reach these pictures; this setting does.

# 3dfx dithering {#voodoo-dither}

The Voodoo stores 16-bit colour and covers the steps between its shades
with a fine pattern of dots where a game turns dithering on. **On** (the
default) gives the OpenGL picture the same pattern, so it looks like the
card's, the dots growing with *3dfx OpenGL size*. **Off** keeps 8 bits a
colour: a cleaner, smoother picture without the pattern or its banding.
**On** costs a little of your graphics card's time and none of the
CPU's. It applies to what the game draws next, so while the game is
paused the picture doesn't change. Only the **OpenGL** renderer uses it;
**Rust-DOS** always draws what the card draws.

# 3dfx anisotropic filtering {#voodoo-anisotropy}

Sharpens textures viewed at an angle with anisotropic filtering: **Off**,
**2x**, **4x**, **8x** or **16x**. It takes effect only when the OpenGL
driver supports it. With *3dfx texture sampling* set to **Unfiltered**,
also blends between mip levels to reduce shimmer, while keeping
nearest-neighbour magnification.

# 3dfx texture sampling {#voodoo-texture-sampling}

- **Default**: keeps the game's texture filtering and, with OpenGL, your
  anisotropic filtering setting.
- **Unfiltered**: nearest-neighbour sampling for sharp, blocky texels,
  without bilinear filtering. With supported OpenGL anisotropic filtering
  enabled, also blends between mip levels and allows anisotropic filtering
  to reduce distant and angled texture shimmer. This may soften textures;
  magnification remains nearest-neighbour. With anisotropy **Off**, or
  with **Rust-DOS**, sampling stays strictly nearest-neighbour.

Works with both **Rust-DOS** and **OpenGL** and takes effect immediately.
Mip levels, texture wrapping and clamping still follow the game.

# 3dfx gamma {#voodoo-gamma}

The gamma Glide gives the game's 3dfx picture, as the environment
variables **SST_RGAMMA**, **SST_GGAMMA** and **SST_BGAMMA**: **Off**
leaves it to the game. A variable you set yourself, with **SET**, is
yours and stays as you set it. Takes effect at the DOS prompt.

# Another card's GLIDE2X.OVL {#voodoo-glide-file}

Some DOS games bring 3dfx's GLIDE2X.OVL in their folder, and it works with
one card only: with the Voodoo Graphics' file, a game finds no Voodoo2 and
usually crashes. **Ask** (the default) stops the game as it opens the wrong
one and lets you choose. **Use the card's** gives it the right file without
asking, from Z:, and leaves the game's folder as it is. **Use the game's**
always lets it have its own. What you choose when asked is kept here for a
game started from its profile.

# Glide's DOS overlay {#voodoo-overlay}

Games made for the Voodoo Rush and later 3dfx boards, such as Tomb
Raider's Rush version (`3DPATCH\VOORUSH` on the Tomb Raider Gold CD),
don't draw with Glide of their own: they load it from **GLIDE2X.OVL**,
which came with 3dfx's drivers. Each board has its own: the Voodoo
Graphics driver's finds no Voodoo2, as on a real PC. The card's own
overlay drives it, whichever board the game was made for.

It is 3dfx's and doesn't come with Rust-DOS. Enter downloads 3dfx's last
driver for the card you picked (Voodoo Graphics 3.01.00 or Voodoo2
3.02.02) from the Internet Archive, after asking, and keeps its
GLIDE2X.OVL in Rust-DOS's configuration directory. While that card is
in, it is on **Z:**, where games find it on the PATH. A GLIDE2X.OVL in
the game's own folder comes first. A game that looks for it while it is
missing says so.

# PowerVR card {#powervr}

Adds a PowerVR 3D card for games with a PowerVR version: the **PCX1** of
the VideoLogic Apocalypse 3D, or the **PCX2** of the Matrox m3D and
VideoLogic Apocalypse 3Dx. Tomb Raider's PowerVR patch on the Tomb Raider
Gold CD has a program for each (`3DPATCH\PWRVR\TOMBPCX1.EXE` and
`TOMBPCX2.EXE`). The card has no picture of its own: it draws into the
VGA card's memory, so it works with any *Display adapter* with a VESA
BIOS.

Set *Processor* to **Pentium** and *Memory* to **32 MB**: Tomb Raider's
PowerVR version wants 20 MB free. Takes effect at the DOS prompt.

# ReelMagic MPEG card {#reelmagic}

Adds Sigma Designs' ReelMagic, the card that plays MPEG films over the
game's picture, for the DOS games that came in a ReelMagic version:
Return to Zork, The Horde, Lord of the Rings, Dragon's Lair and others.
Their usual versions don't use it.

The games look for the card's driver, which rust-dos brings along: it is
**FMPDRV.EXE** on **Z:**. No driver from the disc is needed. Takes effect
at the DOS prompt.

# PowerVR filtering {#powervr-filter}

How the PowerVR card smooths textures:

- **As the game sets it**: the card's own bilinear filtering, which most
  games turn on. The PCX1 has none; it blends between mip map levels.
- **Point**: blocky, one texel of one mip map level for each pixel. With
  filtering off the card itself still blends two levels.
- **Bilinear**: smoothed, even where the game turns filtering off.

# Extra VESA modes {#vesa-modes}

The VESA modes larger than 1024x768 that DOS programs find, for the ones
that let you pick a larger screen, such as Duke Nukem 3D and other games of
its engine:

- **auto**: 1280x1024 and 1600x1200 in up to 16-bit colour on the Super
  VGA card, and none on the others.
- **none**: no extra modes. Try it if a game stops at its start or draws a
  garbled picture.
- **A size** is added to those of auto, in 256 colours and in 15-, 16- and
  32-bit colour.

A program that knows only the sizes of its time doesn't offer more. Larger
pictures take much more of the emulated processor.

`extra_vesa_modes` in the configuration file takes any size from 320x200
to 4096x4096, such as your screen's own:
`extra_vesa_modes=1920x1080,1366x768`.

# VESA memory {#vesa-memory}

The video memory of the card's VESA modes. With **auto**, games are told
4 MB, or more where an added mode needs it, and a mode larger than 1024x768
has room for the three pictures that games flip between while it is set. If
a game stops in such a mode, try 16.

# Vérité RISC {#verite-risc}

How the Rendition Vérité runs the microcode programs load into it:

- **Emulated**: its RISC processor runs the microcode instruction by
  instruction, as the card does. Every Vérité game and driver works this
  way: Speedy3D games, Windows drivers, and the 3D Blaster PCI games
  written for Creative's CGL.
- **Commands only**: the commands of Rendition's Speedy3D and Windows 2D
  microcode are carried out without running it. Faster, but only for
  Tomb Raider's and vQuake's kind of microcode and the Windows desktop.

Takes effect at the DOS prompt.

# RISC speed {#verite-mhz}

How many million instructions a second the Vérité's RISC runs: **25** as
on the V1000. More draws faster than the card could, in games that wait
for it.

# Board ROM {#verite-rom}

A dump of a Vérité board's 128 KB ROM, for its RISC. The 3D Blaster PCI
games' CGL modules start the card with a loader they copy from the ROM.
Without a dump, Rust-DOS's own loader does the same, so none is needed.
Enter picks the file, Del goes back to the built-in loader.

# Vérité IRQ {#verite-irq}

The interrupt line of the Vérité. **10** suits most games. Battle Race
needs one below 8 (**5** or **7**).

# ToadForce memory {#toadforce-memory}

The video memory of the ToadForce, the card Rust-DOS defines for the
Windows programs it runs without Windows. **64 MB** holds the screen and
the surfaces of any game of the time. **128 MB** leaves more room at the
largest modes; **32 MB** is what the cards of 1999 had.

# ToadForce OpenGL size {#toadforce-scale}

How many times the ToadForce's resolution OpenGL draws full-screen games
at: **2x** turns 1024x768 into 2048x1536, with smoother edges and more
detail in the distance. Higher takes more of your graphics card and its
memory; a size it can't have gets the next lower one, and the log says
which. A game in a window stays at **1x**, and so do recordings.

The change shows once this window is closed: while it is open, the
picture is at 1x.

# ToadForce gamma {#toadforce-gamma}

Brightens or darkens what the ToadForce shows in its 16- and 32-bit
modes, after the brightness the game sets itself. Above **1** the dark
colours come up, which helps a game that looks too dark on today's
screens; below **1** they go down. **Off** shows the game's colours as
they are. The game's own pictures and saved states don't change, but
screenshots and recordings show the setting. Takes effect immediately.

# ToadForce identity {#toadforce-identity}

The card the Windows programs Rust-DOS runs are told they have. Some
games pick their renderer from the card's maker, and give a card they
don't know their slow software renderer or none. **GeForce4 MX 440**,
the default, gives them NVIDIA's card of 2002, which has what the
ToadForce has. **ToadForce** is the card's own name and IDs. The card's
features and memory stay the ToadForce's, and a Windows booted from a
disk image still sees the ToadForce. Takes effect at the DOS prompt.

# Memory {#memsize}

The PC's RAM. **16 MB** runs nearly every DOS game. Windows 95 and a few
late games want **32** or **64 MB**, and Windows games from 1998 on **64**
or **128 MB**.

While it says **(auto)**, the memory follows the processor and the
display adapter: **16 MB** up to a Pentium, **32 MB** with a Pentium MMX,
K6-2 or Pentium Pro, **64 MB** with a Pentium II, and **128 MB** with a
Pentium III or with a ToadForce. With **Built-in Windows** on, or in a
game profile with `windows=builtin`, it is **64 MB** at least, for DOS
programs too. A size you set stays whatever they are; **Delete** goes back
to the default.

How much there can be depends on the processor, as with the motherboards
of its day: up to **64 MB** with a 386, **128 MB** with a 486, **256 MB**
with a Pentium and **512 MB** with a Pentium MMX, K6-2, Pentium Pro,
Pentium II or Pentium III. Picking a smaller
processor brings the memory down to what it takes. Save states and rewind
grow with the memory.

Takes effect the next time Rust-DOS starts: save with **F2**, then restart.

# Expanded memory (EMS) {#ems}

EMS is the memory many games of the early 1990s ask for (they say
"EMS", "expanded memory" or "EMM386"). Leave it **on**. Turn it off only
for a game that says it can't run with EMS or a memory manager.

# Upper memory (UMB) {#umb}

Memory between 640 KB and 1 MB where drivers can go with `LH` (LOADHIGH),
leaving more of the 640 KB for games. Leave it **on**; turn it off only
if a game fails with it.

# DOS high {#dos-high}

Packs DOS's own tables at the bottom of memory, as `DOS=HIGH` in
CONFIG.SYS does, so programs get about 40 KB more of the 640 KB: `MEM`
shows about 617 KB free rather than 576 KB. Leave it **on**.

Programs then load below 64 KB. If an old game says *Packed file is
corrupt* or crashes at start, try it **off**. A change takes effect at the
DOS prompt, unless a TSR is resident.

# DPMI host {#dpmi}

Lets protected-mode games (DOS/4GW, DOS/32A, DJGPP and Borland games, such
as Jazz Jackrabbit) get their memory the modern way. Leave it **on**.

If a protected-mode game crashes at start, turning it **off** is worth a
try: those games then run as on plain DOS.

# Built-in Windows {#builtin-windows}

Runs Windows 3.1, 95 and 98 programs without a Windows to install: type
a Windows program's name at the DOS prompt, as for a DOS program, and it
runs on rust-dos's own Windows. It is the recommended way to run Windows
games; one that needs a real Windows driver runs on a Windows booted
from a disk image instead.

- **auto** (the default) starts it when a Windows program runs, with a
  notice on the screen, and the machine is plain DOS again once that
  program ends: before and after, `C:\WINDOWS` has none of its files.
- **on** has it there from the start, with its files in `C:\WINDOWS`.
- **off** never starts it: a Windows program's DOS stub runs instead and
  says it needs Windows.

A change takes effect at the DOS prompt.

# Windows version {#windows-version}

The version of Windows the built-in Windows says it is: **95** (the
default), **98** or **98 SE**. Most games and setups were tested under
**98 SE**. Under 95 a program that needs a function Windows 98 added
doesn't start, and its message names this setting. Set it in the
game's profile to keep it for that game. A change takes effect for the
next Windows program that starts when none runs.

# Windows language {#windows-locale}

The language edition of Windows 98 the built-in Windows is, by its
locale: **en-US English (United States)** is the default. A program
made for another language's Windows, such as a Russian or a Japanese
game, needs that language here to show its text: its letters are read
in that language's code page, and the dates, numbers and sorting
follow it. The keyboard still types the US layout's characters. Set it
in the game's profile to keep it for that game. A change takes effect
for the next Windows program that starts when none runs.

# Windows resolution {#windows-resolution}

The size of the built-in Windows' desktop, as Display Properties sets
it on Windows. **auto** is 800x600. A game whose window is bigger
than the desktop shows only its top left part: pick a bigger size. A
game that fills the screen only in a 640x480 window shows inside a
black border at 800x600: pick **640x480**. Set it in the game's profile
to keep it for that game. A change takes effect for the next Windows
program that starts when none runs.

# Windows color depth {#windows-color-depth}

The depth of the built-in Windows' desktop. **auto** is the display
card's own, True Color on most. A game that says it needs 256 colors,
or warns that the display is set for more, as The Vampire's Coffin
does, needs **8-bit**; one that says it needs a 16-bit screen needs
**16-bit**, and one that needs True Color on a card whose desktop is
16 bits needs **True Color**, 24 bits on an S3 ViRGE and 32 on the
other cards. Set it in the game's profile to keep it for that game. A
change takes effect for the next Windows program that starts at the
DOS prompt.

Display Properties, which some games open, sets this too: the depth
picked there shows here and lasts for the run, until you change it
here or a game's profile sets a depth of its own. Save to keep it,
for the game that runs if one does.

# Open games after setup {#open-games-after-setup}

After a Windows setup typed at the DOS prompt makes shortcuts, the
settings window opens at them on the Games page, under *Installed in
Windows*. With it **off**, nothing opens; the Games page lists them
either way, and `WIN` at the prompt opens it.

# Reported DOS version {#dos-version}

The DOS version games are told. **5.00** suits nearly everything. A
program that complains about the DOS version may want **6.22**. Disk
tools for Windows 95's disks want its DOS: **7.00** as in the first
Windows 95, **7.10** as in the later ones with FAT32.

# ANSI.SYS {#ansi-sys}

Whether DOS's screen output understands ANSI.SYS's escape codes, the
colours and cursor moves of menus written for DOSBox. Leave it **on**;
turn it off only for a program that misbehaves when it finds ANSI.SYS
installed, as on a DOS without it in CONFIG.SYS.

# IDE hard disks {#ide-hard-disks}

Only matters for a system booted from a disk image with `BOOT`, such as
Windows 95: **on** lets it reach its hard disks with its own fast
drivers. Leave it on.

# CD-ROM drive (BOOT) {#boot-cdrom}

Only matters for a system booted from a disk image with `BOOT`.
**always** gives it a CD-ROM drive even when no CD is mounted, so that a
CD image or a folder of yours can go in while it runs: mount it on a CD
drive letter in the *Drives* page. **with a CD** gives it one only when a
CD is mounted as it boots, as older rust-dos did; a system installed
without a CD-ROM drive then finds no new hardware.

# Floppy controller (BOOT) {#floppy-controller}

Only matters for a system booted from a disk image with `BOOT`, such as
Windows 95: **on** gives it a floppy disk controller, so that its own
floppy driver reads and writes the disks in A: and B:. Leave it on.

# Hard disk speed {#hard-disk-speed}

Slows the hard disk down to the speed of the time. **maximum** is as fast
as your computer, and loads games quickly.

A slower disk makes loading as long as it was, which a few games need to
play their music or animations in step, and it sounds more real with the
*Hard disk noise*.

# Floppy disk speed {#floppy-disk-speed}

Slows floppy disks down to the speed of real floppy drives. **maximum**
loads instantly. Slower speeds are for the feel of it, with the
*Floppy disk noise*.

# CD-ROM speed {#cd-speed}

Slows CD-ROM drives down to a real drive's speed, from **1x** (150 KB a
second) to **72x**. **max**, the default, takes 1 ms a read.

A game made for a slow drive can play its videos, sounds or opening too
fast with **max**: give it the drive it was made for, such as **2x** for
a game of 1993, in that game's settings. The drive also takes a real
one's time to find what it reads, about a third of a second on the
slowest.

# Joystick {#joystick}

What is plugged into the game port:

- **auto**: your game controllers (Xbox or PlayStation style). With
  none plugged in, the mouse acts as the joystick.
- **one controller, 4 axes**: both sticks, for flight simulators.
- **two controllers**: one joystick each, for two players.
- **the mouse**: the mouse is the joystick.
- **none**: no game port, for games that go wrong when they find one.

Most games need calibrating in their setup: leave the stick centred when
asked.

# Deadzone {#deadzone}

How far a controller's stick has to move before it counts. Raise it if
the game drifts in one direction while you don't touch the stick.

# Gamepad {#pad-mode}

What the first game controller is for a game without its own gamepad
mapping:

- **auto**: keys while the computer has no keyboard, as on a handheld,
  else the joystick. In the libretro core, keys until the game reads the
  joystick.
- **the joystick**: the game port's joystick.
- **keys**: the D-pad and the left stick are the arrow keys, **B**
  Ctrl, **A** Alt, **Y** Space, **X** Shift, **Start** Enter, **Select**
  Esc, **L** and **R** Page Up and Page Down, **L2** Tab and **R2**
  Backspace.

Switch while the game runs: keys in its menus, the joystick in play.
Many Windows games look for a joystick only when they start. Start those
with **the joystick**.

In the libretro core, this counts while the device type of port 1 in
RetroArch's Controls menu is **Automatic**.

# Right stick as mouse {#pad-mouse}

While the gamepad is keys, the right stick moves the mouse, and **L2**
and **R2** are its right and left buttons in place of Tab and Backspace.

# Map the gamepad's buttons {#pad-buttons}

What each of the pad's buttons, sticks and triggers presses in a game:
its profile's `[gamepad]` lines. This opens on the game playing; **P** on
the Games page opens on any game. With no game profile playing, it makes
one first, as *+ New game* does.

The face buttons go by where they are: **B** the bottom one, **A** the
right, **X** the top and **Y** the left, whatever letters your pad has
there. Below the inputs are the action wheel's items, which show around
the picture while a button bound to the wheel is held.

- **Enter**, then up to four keys on the keyboard, binds the row to them
  (pressed together). **Enter** ends, **Esc** cancels.
- **L** lists the rest: mouse moves and buttons, the joystick, the action
  wheel and every key by name. **Enter** binds the row to one, **Right**
  adds one. With the pad, **A** opens this list.
- **W** types what the button does, **Del** clears the row and **R** takes
  the mapping back to what the profile has.
- Opened from the keyboard, pressing a button on the pad finds its row;
  **F** turns that off, so the pad moves through the list.
- **F2** saves it into the profile, keeping the file's other lines. The
  game playing uses it at once.

A game can play with a mapping from the almanac, if you said yes to it.
This then opens on that one: **F2** makes it yours, with your changes.
Clear every row and press **F2** to be rid of it.

In the libretro core, RetroArch's Controls menu decides which of your
pad's buttons is which RetroPad button; this maps those to the PC.

# Keyboard layout {#keyboard-layout}

The keyboard layout DOS types in. **auto** takes your computer's layout.
Pick one if the characters come out wrong. `KEYB` at the prompt changes
it too.

# Mouse sensitivity {#mouse-sensitivity}

Multiplies captured mouse movement on both axes. **1.0** (the default)
keeps the original speed; lower values slow it down and higher values
speed it up. The range is **0.1 to 10.0**. Left and Right step by
**0.1**. Enter lets you type a value; Delete restores **1.0**. Uncaptured
pointer positioning is unchanged.

# Mouse auto capture {#mouse-autocapture}

When **on**, the mouse cursor is captured by the DOS window as soon as 
it moves over the window, provided the current DOS program uses the mouse.
The capture is released the moment the DOS cursor travels past the edge
of the screen.
Games that steer with the mouse retain it until **Ctrl+Alt** is pressed.

When **off**, the mouse is captured by clicking in the window, or by
pressing **Ctrl+Alt** or **Ctrl+F10**.

# Mouse capture messages {#mouse-capture-messages}

When **on**, each mouse capture/release action will show a notification
message on the top of the screen. While helpful for new users, turning it
**off** can help reduce notification noise.

# Hold right button for settings {#mouse-menu-hold}

When **on** (the default), holding the right mouse button for **1.5
seconds** without moving the mouse opens this settings window, for
setups with no keyboard or no F12 key, such as a TV with a remote. The
program still sees the press, and a release as the window opens. Moving
the mouse while holding the button keeps it an ordinary press. Turn it
**off** for a game that has you hold the right button still.

# Hold Select+Start for settings {#pad-menu-hold}

When **on** (the default), holding a gamepad's **Select** and **Start**
together for **one second** opens this settings window, and closes it
again, for a handheld or a TV with only a gamepad. The game sees the two
buttons until the window opens, and no button of the pad from then
until every one is let go. In the window, the D-pad or the left stick
moves, **L** and **R** change the page, and **L2** and **R2** scroll a
page. The face buttons go by where they are: the **right** one chooses,
the **bottom** one goes back, the **left** one shows this help, and the
**top** one saves (F2). Turn it **off** for a game that has you hold
both buttons.

# Hold Select+R for keyboard {#pad-keyboard-hold}

When **on** (the default), holding a gamepad's **Select** and **R**
together for **one second** opens an on-screen keyboard over the
picture, and closes it again, to type with a gamepad alone: a save's
name, a serial key, a word from the manual, or a key the game's mapping
doesn't have. While this settings window is open, it types into the
window's text fields.

The D-pad or the left stick moves over the keys, and the **right** face
button presses one, holding it down while the button is held. The
**bottom** button closes the keyboard, the **top** one is Backspace, the
**left** one Space, and **Start** Enter. **L** latches Shift, and Shift,
Ctrl, Alt and AltGr on the keyboard stay down for the next key, so
Ctrl+C takes two presses; AltGr types a key's third character, such as
a German layout's backslash and @. **R** or the **Fn** key turns to the
function keys, the cursor block and the keypad, and **L2** moves the
keyboard between the bottom and the top of the picture. A click or a tap
on a key presses it too. The keys show what the machine's keyboard
layout types with them.

The game sees the two buttons until the keyboard opens, and no button of
the pad while it is open. Turn it **off** for a game that has you hold
both buttons.

# Game fixes {#game-fixes}

When **on** (the default), Rust-DOS fixes a few games that go wrong on
real PCs too, or that can't work without their original disks, once it
recognises them: the Sound Blaster music and effects of Prehistorik 2
and Blues Brothers: Jukebox Adventure, which click at every note and sit
far below the centre line, the hang of Jukebox Adventure's title music
after about 75 seconds, and the disk checks of MicroProse's games. Other
programs don't change. **off** runs them all as a real PC would. To
leave out one fix, name it in `game_fixes_off` in the configuration
file; CONFIGURATION.md lists them.

A configuration can also list the only fixes it allows, as
`game_fixes=name,name`, or allow none with `game_fixes=none`. This then
shows **only listed** or **none**, until you pick **on** or **off**,
which replaces the list.

# Leave out wrappers {#bypass-wrappers}

Releases for today's Windows, such as GOG's, put DLLs beside some games
that stand in for parts of the old Windows: nGlide for a 3dfx card,
ogg-winmm or DxWnd's for the music CD, and others for DirectDraw. When
this is **on** (the default), a Windows game gets Rust-DOS's own DLL in
place of the ones that Rust-DOS knows, and the music that came with one
becomes an audio CD in a drive of its own, unless you mounted a CD. Other
DLLs aren't touched, and nothing on your disk changes. With **off** there
is no such CD, and without a 3dfx card a game that loads Glide gets the
file beside it. It still gets Rust-DOS's own WINMM and DDRAW, unless it
names the folder of its file. Takes effect when a game starts.

# Known-good notice {#known-good-notice}

A game can come with a metadata file that says someone validated that
it runs well with the configuration it comes with. When this is **on**
(the default), a notice says so for a moment as such a game starts,
with the configuration's revision and author. If the configuration
was changed since, a warning names the first setting that differs
instead, and the Games page can restore them. Turn it **off** to start
games without the notice or the warning.

# Pause in settings window {#pause-in-settings}

**On every page** (the default) pauses the program while this
settings window is open. **Not on Mixer and Stats** lets it run on
those two pages, to be heard and measured; **off** lets it run on behind
the window. On the Mixer and Stats pages, **Space** (a gamepad's
Start, or the RetroPad's Y) runs a paused program, and pauses a running
one. In a LAN room it always runs on,
whatever this says, as the other players' games would wait for it.

# Priority on a busy PC {#priority}

How Rust-DOS shares a busy Windows computer with other programs. **Auto**
(the default) gives it a higher priority while a program runs and this
window is in front, so that a download, a virus scan or a compiler in
the background doesn't make the game stutter or its sound break up.
Paused, minimised or in the background, it goes back to normal.

**Normal** never raises it: choose this if other programs, such as one
that records or streams the game, get too little time. **Higher whenever
a program runs** raises it in the background too, which can help with a
VR headset while another window is in front on the desktop.

# Rewind {#rewind}

When **on**, Rust-DOS keeps the last minutes of play: hold **Alt+F11**
(rewind's key, if the hotkeys changed it) to go back in time, for
instance right before you fell into that pit. It goes back slowly at
first and faster the longer you hold it. Let go and the game waits
there: press Alt+F11 or **Left** (the arrow key, or Left on a gamepad)
to step back one state, **Right** to step forward one, up to where you
started, or any other key, mouse button or gamepad button to play on.
Hold Alt+F11 again to go further back quickly.

# Rewind memory {#rewind-memory}

How much memory rewind may take. More memory rewinds further back. The
default **256 MB** is plenty for most games. A Windows game with a 3D
card can need more than one state takes: rewind then says so when it is
turned on, and keeps no states until this is raised.

# Rewind interval {#rewind-interval}

How much of the game passes between the states rewind keeps (**2 s** by
default). Taking a state is a short pause for the emulator, longer the
more memory the machine has. If a large game stutters every moment with
rewind on, a longer interval makes the pauses rarer, and rewind goes
back in longer steps.

# Capture folder {#capture-dir}

Where screenshots (**Ctrl+F5**), sound recordings (**Ctrl+F6**) and
videos (**Ctrl+F7**) go. Enter types a folder of your own.

# Capture window & overlay {#record-ui}

Whether screenshots and videos show this settings window and the
performance overlay when they are open. **off** captures the game alone.

# Capture CRT shader {#record-shader}

Whether screenshots and videos show the picture through the CRT shader,
as it looks in the window. **off** captures the plain picture.

# Edit the [autoexec] commands {#autoexec}

Commands that run each time Rust-DOS starts, before you get the prompt,
as in a DOS `AUTOEXEC.BAT`. For example, to mount a CD and start a game:

```
MOUNT D ~/game-files/my-game/disc.cue
C:
CD GAME
GAME.EXE
```

**F2** saves them, **Esc** leaves them as they were. They run at the next
start. While a game profile plays, this edits that game's commands.

# Shell suggestions {#shell-suggestions}

When **on**, the DOS prompt suggests the rest of the line you are typing
in dark grey, from the newest matching line in the history or else from the
first name **Tab** would complete. **Right** or **End** takes the
suggestion, **Ctrl+Right** takes its next word, and **Enter** runs only
what you typed.

# Shell colors {#shell-colors}

When **on**, the prompt and the line typed at it are colored: built-in
commands, programs, unknown commands, switches and arguments each have
their own color. The colors are set in the `[shell]` section of the
configuration file (`prompt_color`, `command_color` and so on).
**off** keeps the screen's own color.

# Save shell history {#save-shell-history}

When **on**, the lines typed at the DOS prompt are kept in
`shell_history.txt` in the Rust-DOS settings folder, so **Up**, **Ctrl+R**
and **F7** find them again after a restart. When **off**, the history lasts
only until Rust-DOS quits. A line that begins with a space is never kept.
The `HISTORY` command lists the lines, and `HISTORY CLEAR` forgets them.

# Portable mode {#portable-mode}

Choose **On** and restart Rust-DOS. A new setup keeps its settings and
library in `portable-data` beside the program. This saves immediately.
Existing files stay in place. **Off** restores normal startup, which
still uses a `rust-dos.conf` beside the program if one exists. Passing
`--portable` forces portable mode for that run. Use **Games > C** to see
the current locations.

# Check for updates {#version-check}

When **on**, Rust-DOS asks rust-dos.com at startup whether a newer version
is out. If there is one, a notification says so over the picture and a line
under the box above the first DOS prompt names it. The request has your
Rust-DOS's version and the time, and nothing about your games. None goes
out before you have agreed once: Rust-DOS asks at its first start. **Off**
skips the check. Press **F2** to save in the base configuration before starting a
game profile. The change takes effect at the next start.

# Automatic almanac lookup {#almanac-setting}

As a game starts, Rust-DOS looks it up in almanac.rust-dos.com, which has
the settings players found best. It sends the program file's name, size and
checksums, and nothing else, and only once you have agreed: Rust-DOS asks
before the first lookup. If the almanac has settings that differ from
yours, Rust-DOS asks whether to use them.

**ask before using its settings** is the default. **use its settings
without asking** does so for programs started from the DOS prompt; a game
on the Games page keeps its own. **off** sends nothing. *Fetch settings
from Almanac* works either way.

A game on the Games page keeps the settings you accept in its profile. A
program from the prompt plays with them, and your own come back once it has
ended. **F2** meanwhile saves your own, with what you changed since the
program started. To keep the almanac's, pick the game in *Fetch settings
from Almanac*, then press **F2**. Once you have accepted, you are asked
about a game again only when one of these settings has changed. After *Not
now* you are asked again the next time you run Rust-DOS.

The start waits three seconds at most, and **Esc** or a click ends the
wait. Without a connection the game starts with your settings.

Only the emulated machine's settings come from the almanac: the CPU,
memory, sound cards and the like, never drives, commands or paths. Some,
such as the memory size, take effect the next time Rust-DOS starts. Press
**F2** to save this setting.

The question can offer a player's gamepad mapping too. A game with a
mapping of your own keeps yours. In the libretro core, on a device with a
touchscreen, it can offer how players use that in the game as well.

# The Almanac {#almanac}

almanac.rust-dos.com collects players' reports on how games run in
Rust-DOS and with which settings.

*Fetch settings from Almanac* lists the games the almanac has for the
program started last (a √ marks those whose version has this very file)
and those named like it. Type another name and press **Enter** to search
again. **Enter** on a game puts its settings in place: the ones a
moderator blessed, or else the ones most reports chose. **F2** saves them,
into the game's profile while one plays. Where players gave the game's
program and installer, the game's profile gets them as its `[launch]` at
once, unless it says how the game starts already: the next start installs
the game if it isn't there, and starts it. **Enter** on another game puts
that game's in place of a `[launch]` that the almanac gave, while the
comment line in it that says so stays. A player's gamepad mapping goes into
the game's profile at once too, unless it has one of your own.

*Report settings to Almanac* sends the settings as they are now, with
how the game played: pick the rating with the arrow keys, fill in the
game's year, publisher and your notes if you like, then press **Enter**
on the game. A game the almanac doesn't have yet is added by the name
typed. The program's name and checksums go with the report, so others
with the same version find it. The year and publisher fill in what the
almanac doesn't know of the game, and the notes show with your report.

If you mapped the gamepad's buttons for the game, the *Gamepad* row says
whether the mapping is sent. **Left** and **Right** change that, and
**Enter** shows its lines. The almanac shows them, with your words, to
everybody. The *Touch* row sends the profile's `[touch]` settings or not.
What may have come with the game isn't sent unless you turn it on.

If you set a speed range (**auto 10000-60000**), the *Speeds* row can send
it. Turn it on only if you played the game at both speeds.

While a game launched from its profile plays, the year, publisher and
notes come from the profile and are kept in it, and the profile's UUID
goes with the report: reporting the game again replaces your report
on it instead of adding another, so it can follow your settings as
they change. Without a profile, each report is a new one.
