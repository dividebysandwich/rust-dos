//! `cycles=auto`: the speed a program needs, found from what it does.
//!
//! A game shows how much speed it can use in the frames it draws. While
//! its frame rate follows the speed, it wants more; once the frame rate
//! stays where it is, as the game caps it itself (Stunts at 20 frames a
//! second, Heretic at 35) or waits for the display, more speed only keeps
//! a host core busy; and frames drawn faster than the display shows them
//! are never seen, and some games (Descent) play badly at such rates. So
//! the speed goes up in steps while the frame rate follows, back to where
//! it stopped following, and never past the display's refresh rate, or
//! the frame rate the user asks for instead (`auto_fps`), or the frame
//! rate cap while the program presents through it (`fps_cap`). Under the
//! cap a program counts the frames it shows, as one that waits for the
//! display's retrace counts those the display shows: one held to the
//! cap's rate settles as a game synced to the retrace does, and one that
//! shows fewer, as Grom's menu does between the long steps of its
//! simulation, gets the speed that shows more.
//!
//! A real-mode program's frames get no more than its CPU model ran
//! (`CpuModel::auto_real_most`, a 486DX2-66 for the 486), whatever the
//! host has: such a game paces its main loop by the timer ticks a pass
//! takes, and at the host's speed a pass can end inside one tick
//! (Ultimate Domain divides by the count, #1813).
//!
//! The frames are counted on the bus (`Activity`): page flips, or where a
//! program draws out of sight and copies the finished picture to video
//! memory, the bursts of writes that copy it. A protected-mode program may
//! copy only what changed since the frame before (Alien Legacy): a burst
//! too small to be a frame that reaches across the screen is one too.
//! A movie played in a window of the screen draws its pictures as bursts
//! too small for either, which redraw the same part of it over and over:
//! these count as frames where the window reaches across a quarter of the
//! screen, in real mode only while the program streams from its drives
//! (Ascendancy's intro, Dune's CD videos, `Windows`).
//! Where the bus knows which video memory the display shows (in VESA
//! modes), only writes there count: Gender Wars copies each frame a second
//! time, to a copy of the screen out of sight. In a Banshee's or Voodoo3's
//! own modes, the writes counted are those into the desktop it shows: a
//! Windows game that locks the primary surface (Delta Force) copies its
//! frames there itself.
//! Under the built-in Windows, a program's blits to the primary surface
//! and GDI's drawing on the screen copy the picture in the emulator's own
//! code (Magic & Mayhem blits each frame from system memory): the bursts
//! of what they write into the picture shown are frames by the same rules,
//! counted apart from the program's own writes, which they come before.
//! Only what they change of the picture counts: a blit of the picture
//! the screen shows already is the same picture again, which counts only
//! where nothing changed (Star Wars: Galactic Battlegrounds, #2796).
//! A program that checks for keystrokes that aren't there, calls DOS's
//! idle interrupts or polls for the retrace in a loop is waiting, and has
//! speed to spare, unless it lets a retrace pass that it waited for: one
//! that its frame's instructions ran past, or that an interrupt's
//! instructions covered while it polled. The speed it lost the frame at
//! is then too low, waiting or not (Jungle Jack, #3115).
//!
//! Where there are no frames to go by, a real-mode program runs at the
//! real-mode speed (3000, about a 286, DOSBox's for `cycles=auto`): the
//! speed-sensitive games of the 1980s draw without full frames. While it
//! moves data on its drives, it loads, and gets all the host has, up to
//! 200,000 on the recompiler (`REAL_HOST_MOST`): Wolf's loading screens
//! unpack its data for 25 seconds at 3000 and for 6 at a 486's speed. It
//! does from the second measurement that finds it doing so, as the first
//! may have found DOS loading the program itself, which times its delay
//! loops right after, and not while it waits for the timer most of the
//! time, as a game playing speech from its CD does. Its writes to video
//! memory don't count for that, as those games draw piecemeal all the time.
//! A protected-mode program gets all the host has while it reads and writes
//! (loading, compiling, Windows), and otherwise goes down to a 486's speed,
//! or a quarter of a faster CPU model's clock: it spins in a loop, as game
//! menus do. (It was written for a 386 or better, and paces itself.) Under
//! an operating system that halts the processor when it has nothing to run
//! (Windows, OS/2, Linux, and the built-in Windows, which is known to from
//! the start), a program that keeps it from halting is at work and gets all
//! the host has as well. A DOS program that the emulator's own DPMI host
//! runs has no such system under it: what halts it is its own wait for the
//! timer (Alien Odyssey's intro, whose waits the idle skip skips), and the
//! menu it spins in after that is still a menu. A real-mode program that
//! runs much 32-bit code (`CODE386` instructions) was written for a 386
//! too, and is none of the 1980s games: it goes down to a protected-mode
//! program's least speed instead of the real-mode one, within what its CPU
//! model ran (a fade in Bugfixed runs for seconds without drawing, #2836).
//! The CPU counts such code where it decodes it (`Cpu::code386`), and the
//! instructions it runs from its caches pay nothing for that. Once a
//! program stops reading and writing (a real-mode one, its drives), it goes
//! back to the speed it had at once, not a measurement later: programs time
//! their delay loops right after loading, and a loop timed at all the host
//! has waits for ever (Sam & Max's General MIDI driver counts to a million
//! in a timer tick, and hangs if it gets there first). A driver set up in
//! the middle of the loading can't wait for that: a reset of the Sound
//! Blaster, which comes before a driver times the card, goes back at once
//! (`Bus::end_work_boost`). So does a movie that plays in a window after a
//! load, though it goes on reading: from there its pictures set the speed.

use std::collections::VecDeque;

use crate::bus::Bus;
use crate::speedrange::{Played, RunsBadly, SpeedRange};
use crate::video::VideoMode;

/// Emulated time a measurement takes at least, and at most while it waits
/// for enough frames to go by: a frame more or less is a twentieth.
///
/// The search's first measurement waits for them only where the count
/// changes the kind of step it takes. With room above the speed and no
/// reads on the drives for `WORK_DONE_NS`, frames short of the refresh rate
/// by `FIRST_STEP`, a frame more counted, take a step of `FIRST_STEP` or
/// more whatever their count, and a busy program's frames short of it at
/// all (`AT_REFRESH`) take the step that would bring them to it, which its
/// next measurement judges. Either way the measurement ends at `WINDOW_NS`,
/// once `EARLY_FRAMES` have come after its first frame, and the step goes
/// by a rate that a frame more or less moves by a tenth or so rather than a
/// twentieth. It measures the time since that frame, and the rate of the
/// frames after it: a scene that starts in the middle of the window would
/// read low by the time before it, and a busy program steps by its frame
/// rate (see `FIRST_STEP`); the end of a load before the first frame would
/// count as reads. It counts at once, without a second measurement to
/// agree with (`AGREE`): a game that catches up on frames after a change of
/// speed reads high, and steps less than it needs.
///
/// A busy scene after a waiting one starts far under the speed it needs.
/// Omikron's intro movies hold the speed at 20,000, and the load of its
/// main menu leaves it at the host's estimate then, 33,000 to 91,000, where
/// the menu draws 8 to 28 frames a second; the host runs it at 60 at
/// 210,000. The first measurement waited up to 2 s for 20 frames, and a
/// step capped at `FIRST_STEP` took a second one: 60 frames a second came
/// up to 5 s after the menu's first frame (#1227). Reads are left out
/// because a loading screen's frames come as its data does, and say
/// nothing of the scene after it: Quake's drew 8 frames a second at
/// 20,000, and a step judged on it alone put the knee of its timedemo
/// there (#1160).
const WINDOW_NS: u64 = 500_000_000;
const LONG_WINDOW_NS: u64 = 2_000_000_000;
const ENOUGH_FRAMES: u64 = 20;
/// Chosen: frames after a measurement's first one that its early end (see
/// `WINDOW_NS`) needs. Over three or more, the host's frames of 17 ms that
/// the program's are seen in move a rate of 8 frames a second by 5% at
/// most.
const EARLY_FRAMES: u64 = 3;
/// A measurement that runs at less than this share of real time ends once
/// it has dropped `WINDOW_NS` (`AutoSpeed::update`). It is also the
/// deepest cut one measurement behind makes (`AutoSpeed::decide`): under
/// it, the cut is the same whatever the pace, so a longer measurement
/// can't change how far the speed goes down, and only keeps the program
/// that far behind for longer. Above it, the pace sets the cut, and the
/// measurement takes its whole window: the stalls Quake's loading screen
/// counts as lag (#783) run at 0.6 of real time.
const FAR_BEHIND: f64 = 0.5;
/// Emulated time after a change of speed before a measurement starts.
/// A game that paces its frames by the clock catches up on the frames the
/// slower speed owed it for a second or more, so after a change the
/// frame rate counts once two measurements in a row agree to within
/// `AGREE`, or after `TRIES` of them.
const SETTLE_NS: u64 = 250_000_000;
/// After a step down, which only saves the host's time and can wait, the
/// program settles longer: some adapt to a slower machine for seconds
/// (F-117A draws fewer frames than it can for four), and a step that
/// seems to lose frames goes back up.
const SETTLE_DOWN_NS: u64 = 5_000_000_000;
const AGREE: f64 = 0.15;
const TRIES: u32 = 4;

/// How much more a step up asks for at most, the first time and when the
/// speed it holds at is tried again. Not where a protected-mode program
/// keeps a system that idles from halting (`BUSY`) and doesn't load
/// (`LOADS`): with no time to spare, it draws as many frames as it gets
/// instructions for, and goes by the frames short of the refresh rate all
/// the way, up to the host's estimate. Omikron's main menu after the intro
/// movies drew 8 frames a second at 33,700, and took two steps to reach
/// its 60 at 212,000, the first of them capped at 134,800 (#1227). A
/// program that paces itself by spinning on the clock draws no more frames
/// at the step, and the search goes back to the knee as from any step
/// that gained nothing.
const FIRST_STEP: f64 = 4.0;
const FINE_STEP: f64 = 1.15;
/// A step up whose frame rate grew by at least this share of the speed's
/// growth (in the logarithm) found the program still wanting more: frame
/// rates grow in jumps where a game paces its frames by timer ticks.
const FOLLOWS: f64 = 0.5;
/// A step up is judged against a frame rate measured before it, in the
/// same scene. Two marks say a measurement was of another one, and the
/// search then goes on from the step's own measurement as from its first:
/// - It drew more frames per instruction than the other by more than
///   `AGREE`. One scene can't: below the speed where its frame rate stops
///   following, its frames per instruction stay, and above it they fall.
///   Quake's loading screen drew 8 frames a second at 20,000, and its
///   timedemo 41 at 80,000 right after, 5.2 times the frames for 4 times
///   the speed. Judged as one scene, the timedemo's next readings, 34 to
///   39 at 135,000, put the knee at 98,000 from the loading screen's,
///   where the host keeps up with 250,000 (#1160).
/// - It moved `LOADS` bytes a second or more on its drives, and the one
///   judged didn't: a loading screen's frames come as the data does.
///   Quake's loading moved 1.7 MB a second, and its timedemo 0 to 33 KB,
///   the demo file and the sound.
const LOADS: f64 = 8.0 * WORKING;
/// A hold far under what the host has, with a frame rate short of the one
/// aimed for, tries a probe up: the search stops on what scenes of
/// different weight make of its few measurements, and Quake's timedemo,
/// which draws 24 to 64 frames a second at one speed as its scenes go by,
/// held at 98,000 to 130,000 where the host kept real time at 250,000. It
/// probes only where the search had reason to doubt where it stopped: the
/// step up that ended it drew fewer frames than the speed below it by more
/// than `SAME`, which more speed doesn't do in one scene, and it could go
/// no further then (at what the host had, or behind); or the limits from a
/// host that fell behind ended (`far_more`). A program that draws as many
/// frames at both speeds caps them itself (Doom's 35), and a step that
/// gained a little shows how little more speed gives (Myth). The probe goes
/// up by the frames short of the target, from `TWO_STEPS` (a smaller step
/// gains less than the noise of a mean of `JUDGED`) to `PROBE_STEP`, and
/// never past the speed where frames that follow the speed reach the
/// target, which is as far as a step up from the start of the search goes
/// in the same scene. It goes no higher than the host's estimate over
/// `STALLED`, so that a host that struggles probes as far as it has room
/// for, and where that is less than `TWO_STEPS` there is no probe. It needs
/// no limit from a host that fell behind. A program that sits halted for
/// `SPARE` of a measurement waits with time to spare (a game on the clock,
/// a movie) and has no use for it. The probe is judged on the mean of
/// `JUDGED` measurements: it stays where the frame rate grew by `FOLLOWS`
/// of the speed's growth, and otherwise goes back, and the next one waits
/// `HOLD_WINDOWS` measurements of holding, twice that after each further
/// miss, up to `MOST_PROBE_BACKOFFS` times. A game that caps its own frames
/// and spins (Doom's 35) misses each one, and spends 4 or 5 measurements of
/// every 485 above its speed once the back-off is at its longest. A probe
/// that falls behind, by its measurements or by a step up's watch, is a
/// miss too: the limits it sets end once the host shows far more
/// (`far_more`), which puts the hold in doubt again, and a host that stalls
/// every few frames would fall behind at each probe, a few measurements
/// apart. A measurement of a load (`LOADS`), and the one after it, stay out
/// of a probe's mean: their frames are another scene's. A load that lasts
/// `JUDGED` measurements ends the probe without a miss.
///
/// `PROBE_STEP` is chosen. Quake's timedemo held at 88,000 where it draws
/// 70 frames a second at 190,000, 2.2 times as much; a probe that misses
/// costs `JUDGED` measurements at its speed, so a longer one costs more
/// than it can find.
const PROBE_STEP: f64 = 2.0;
/// Chosen, between the noise and the falls it has to tell apart. In the
/// traces of Quake, Oni and Rage of Mages 2, the mean of `JUDGED` readings
/// at one speed moved 0.6% from the mean before it at the median, 7% at
/// the 90th percentile (a timedemo's scenes come and go within a hold) and
/// 11% at most; Quake's step up from 80,000 drew 7% to 16% fewer frames in
/// eleven runs. One called through noise costs a step up, judged as any
/// other.
const SAME: f64 = 0.05;
/// Chosen. Of 556 readings short of 55 frames a second in the holds of
/// Quake, Oni and Rage of Mages 2, 3 sat halted for more than a tenth of
/// the measurement.
const SPARE: f64 = 0.1;
/// A program halted this share of a measurement or more, and for longer
/// than `RETRACES` retraces a frame, isn't stepped up: its frames don't
/// wait for the processor. One whose frames do waits for its pace (a
/// retrace, a timer tick) only until the next one comes: once a frame
/// takes more than one, that is less than half its time. Wizardry Gold
/// draws its forest 1.5 to 2.4 times a second while it walks, halted for
/// 81% to 97% of each measurement, and steps up to the host's estimate
/// (548,695) froze it for seconds whenever a step's animation spun
/// instead of halting (#1677).
///
/// The time a program waits in a loop the idle skip skips counts as
/// halted, as a DOS game's poll for the retrace does (`idle`).
const WAITS: f64 = 0.5;
/// Retraces a frame a program whose frames wait for the processor may
/// wait for: a DOS game that waits for two after each frame, for 35
/// frames a second on a 70 Hz display, and draws a frame in 1.2 retraces
/// shows one every three, 23 a second, halted for 60% of the time, and
/// at more speed one every two. So does one whose frames take one
/// retrace or two by turns, between half the refresh rate and all of it.
/// Of the time of `fps` frames, `RETRACES` retraces each are
/// `RETRACES * fps / refresh`.
const RETRACES: f64 = 2.0;
/// Chosen: the longest wait is `HOLD_WINDOWS` << 4, 480 measurements of
/// `WINDOW_NS`, four minutes, which keeps a game that misses every probe
/// (Doom's 35) above its speed for 1% of the time, and still probes again
/// within a level.
const MOST_PROBE_BACKOFFS: u32 = 4;
/// Steps down that kept this share of the frames the speed held at lost
/// nothing. Each step is measured against the held frame rate: a game
/// whose frame rate falls a little with each step (Myth's 3Dfx renderer
/// draws 29.8 frames a second at 110,000 and 26 at 44,000, about 2% a
/// step) passes every step measured against the one before it. A step
/// down only saves the host's time, so it may cost no more than the
/// measurements' noise.
const KEPT: f64 = 0.97;
/// Measurements a step down is judged on, that a frame rate needs before it
/// sets the record steps down are held to, and that a hold's frame rate
/// below `KEPT` of the held one is believed after: at one speed Myth
/// measures anything from 26 to 30 frames a second. A frame more or less in
/// a measurement is a twentieth, so Doom's 35 reads anything from 34.3 to
/// 36.4. A record of 36.4 from one measurement would fail steps down that
/// lost nothing; over `JUDGED` one reading weighs a quarter in a mean and
/// at most 0.42 in a hold's smoothed frame rate, less than `KEPT` allows.
const JUDGED: u32 = 4;
/// Kept above the speed the frame rate stopped following at.
const HEADROOM: f64 = 1.1;
/// A frame rate this close to the display's refresh rate is all it shows.
const AT_REFRESH: f64 = 0.95;
/// Measurements the speed holds before trying a little more or less, in
/// turn, and the frame rate falling below this share of what it held at,
/// which tries more (a scene that takes more work). It takes a second such
/// measurement within `JUDGED` of the first: one can be a moment's dip, and
/// Doom's screen wipe fills one measurement at 22 frames a second between
/// two at 35. The dip counts for nothing: the speed it would send up takes
/// minutes to come back, one `SETTLE_DOWN_NS` a step. Falls that keep coming
/// aren't dips, and the good measurements between them don't make up for
/// what those lose, while none of it shows in the smoothed frame rate.
const HOLD_WINDOWS: u32 = 30;
const DROPPED: f64 = 0.8;
/// A step down that lost frames costs them for all of `SETTLE_DOWN_NS` and
/// the measurements after it, so each one doubles the hold after it, up to
/// this many times, until the scene changes. That hold tries more when it
/// ends and the next, of `HOLD_WINDOWS`, tries less, so a try comes every 65
/// measurements, then 95, then 155. A game at its knee would pay for one
/// every half a minute: Doom lost a frame a second to it.
const MOST_BACKOFFS: u32 = 2;
/// A speed that lost frames isn't tried again for a while: a step down is
/// judged over seconds, and what a speed loses depends on the scene. Doom
/// draws all its 35 at 50,000 and 32 at 30,000, losing them in heavy scenes
/// only: a light one passes any step down, and the next heavy one pays for
/// it. So a step down that failed with `SEEN_TWICE` readings short leaves a
/// floor a `FINE_STEP` above it, which steps down stop at. That moves
/// nothing, so a wipe that does the same costs no more than that step tried
/// again later, and no line has to tell the two apart.
///
/// A fall that lasts goes further: the floor goes `TWO_STEPS` above the
/// speed, and the speed with it, as the loss shows up at a speed already
/// below what the heavy scenes want, and the speed the step came from kept
/// the frames of the scene it was judged in only. It lasts if `LASTS` of the
/// measurements around it fall short by more than a frame (`short_of`),
/// which is what a single reading can be off by. (`KEPT` is for a mean of
/// `JUDGED`, and readings go past it on noise alone.) A slope like Myth's
/// stays above that line: it loses little by the step, and the knee reckoned
/// from it does the rest. A fall by `DROPPED` ends the step at once, so what
/// comes after it at the speed the step came from counts: at once back at
/// the frame rate, it was a wipe.
///
/// A floor lapses after `FLOOR_WINDOWS` measurements, about two minutes,
/// which finds a program that got lighter, and a new search clears it. It
/// lapses whole: coming down by steps would rest for minutes in the speeds
/// that lost the frames, where Doom draws 34. Of several losses the highest
/// counts. A loss counts up to `TWO_STEPS` above the least speed that drew
/// the record: a speed that far above what the program runs at isn't too
/// low, and a floor there would pin a run that noise sent up (one at 700,000
/// in a program that holds at 85,000). A heavier scene clears that speed, so
/// a run it sends up can still form a floor there, for as long as it lasts.
const FLOOR_WINDOWS: u32 = 4 * HOLD_WINDOWS;
const SEEN_TWICE: u32 = 2;
const LASTS: u32 = JUDGED - 1;
const TWO_STEPS: f64 = FINE_STEP * FINE_STEP;
/// Emulated time running slower than this share of the host's didn't keep
/// up: the host can't run that speed now, whatever its estimate says (a
/// battle in Myth at 40,000 instructions per ms ran at 0.25 to 0.6 of real
/// time, the sound running dry, while the estimate stayed above 80,000).
/// The pace counts only what the pacer dropped for lag, not a stall's
/// backlog (`STALL_RUN`). It takes a measurement below this share and the
/// pace smoothed over the last ones below it too: a 70 ms hitch of the
/// host that the frames around it don't show as a stall drops 7% of a
/// measurement whatever the speed, and taking a step and the cap for each
/// of those would leave the speed at the floor. The speed then goes no
/// higher than a step below it, or what the host ran if it falls behind
/// again, or if the estimate reads less than that: where much of the host's
/// time goes to each frame rather than each instruction, the estimate reads
/// low once the host falls behind and high while it keeps up (Omikron's
/// software-rendered dialogue). A faster CPU model's least speed keeps under
/// that limit too.
///
/// The limit (`Limit`) is a claim about the host, and it is tested rather
/// than waited out: a host that stops for a moment (a state load, a cold
/// disk read, another process) leaves a few long frames that read as lag,
/// and a limit that rose a step per half a minute held Carmageddon II at
/// 12 frames a second for minutes after a stall of a second (#3812).
/// After the host has kept up at the limit for `lag_wait` windows of
/// emulated time (`WINDOW_NS`; `RETEST` at first), the limit is tried;
/// windows the search spends under it show nothing of its speed and
/// don't count. At `RETEST`, a limit with a speed the host kept up at
/// before it fell (`Limit::back`) ends whole, and a search with frames
/// goes back there, as a step up that is watched frame by frame.
/// Otherwise, or where it waited longer, it rises halfway, in the
/// logarithm, to a step under where the host fell behind (`fell_at`), and
/// by `FINE_STEP` at least, and ends once it passes what the host has. A
/// fall within `AGAIN_WINDOWS` at the speed a trial tried, or under it,
/// fails it: the limit comes back as any limit does, and the wait
/// doubles, up to `LAGGED_WINDOWS`, so a host that can't run a speed
/// meets it after 2, 4 and 8 s and then every 15 s. In a range, that goes
/// on to every minute (`RANGE_LAGGED_WINDOWS`). A fall past that speed, in
/// a range by over a `FINE_STEP`, leaves the trial under judgement. A trial
/// that holds until the next, and each `AGAIN_WINDOWS` without a limit
/// after it, halves the wait again. Under a CPU model's least speed on a
/// host that has less, the speed goes up with the limit, the trial after
/// one that held comes after `RETEST` and goes the whole way back, and one
/// after a trial that failed goes halfway to where it did (`HALVED`). The
/// windows count emulated time, so a low frame rate doesn't stretch the
/// wait: 30 measurements of 20 frames took a minute at 12 frames a second.
///
/// A scene that takes more work says nothing of a limit a lighter one
/// found (Unreal's 60 frame a second fly-through at 100,000 and the 10
/// frame a second one after it, which the host runs at 250,000), so a
/// frame rate that falls by `DROPPED` at the limit multiplies it by
/// `HEAVIER`. Too much meets the limit again at once.
const KEPT_UP: f64 = 0.95;
/// Under the CPU model's least speed, a trial after one that failed goes
/// halfway, in the logarithm, from the speed that holds to the one that
/// failed, and to that one again after halfway held. Halfway has to be
/// this much over the speed that holds, or only the speed that failed is
/// tried. Always tried a `FINE_STEP` up, No One Lives Forever stayed at
/// 44,660 for two minutes on an RG Vita Pro that ran it at 48,026 to
/// 50,995 without a loss.
const HALVED: f64 = 1.02;
const HEAVIER: f64 = 2.0;
/// Under the least speed for the program's CPU, a speed over the host's
/// estimate stays only while the host loses next to no time at it: a
/// measurement under this share of real time, with the smoothed pace under
/// it too, takes the speed to what the host ran. `KEPT_UP` lets a twentieth
/// go, which is a hitch in one measurement and sound that breaks up every
/// second or two in all of them. Chosen: one backlog dropped (`MAX_LAG`) in
/// a measurement of 2 s reads 0.98, and it takes three of those in a row.
const ON_TIME: f64 = 0.99;
/// Under that least speed, while the host's estimate is under it too, the
/// emulated time that a run of dropped backlogs may lose in a measurement
/// before the speed goes down at once, to what the host ran
/// (`AutoSpeed::losing`). In a run, each comes within `WINDOW_NS` of the
/// one before.
/// A program that draws under `ENOUGH_FRAMES` in a window is measured for up
/// to `LONG_WINDOW_NS`: Test Drive 4's race on an RG Vita Pro stayed at
/// 44,753 for 2.5 s, at 0.78 of real time, and the sound broke up 7 times.
/// A dropped backlog loses what it had past a frame, 33 ms or more
/// (`MAX_LAG`), so frames that are a little too long drop two or three.
const LOST_NS: u64 = 100_000_000;
/// The host's time that such a run takes at least, from its first backlog
/// on, before its pace is believed. Two frames of 85 ms in a row drop two
/// backlogs of 68 ms, one frame of emulated time apart: a pace of 0.2,
/// though the host keeps up again right after them. Where frames on time
/// leave the host 15 ms behind, they are no stall for `Backlog` either
/// (`STALL_COST`). Chosen: a scene that runs at 0.78 of real time drops its
/// third backlog 370 ms after the first, and loses no more for this. One
/// at half of real time loses 200 ms before the speed goes down, not 100.
const LOST_OVER_NS: u64 = 250_000_000;
/// The longest wait, in windows, before a limit is tried (see `KEPT_UP`):
/// a host that fails every trial meets the speed it can't run every 15 s.
const LAGGED_WINDOWS: u32 = HOLD_WINDOWS;
/// The same in a range. Its search goes to the estimate, not to the pictures
/// that a speed brings, so where the estimate reads too much, each trial
/// fails: Doom on an RG35XX Pro fell behind four or five times in a minute.
/// A scene that gets lighter waits as long for its speed.
const RANGE_LAGGED_WINDOWS: u32 = 4 * LAGGED_WINDOWS;
/// In a range, a host that goes on losing a hundredth of its time goes down
/// too: a measurement under this share of real time, with the pace smoothed
/// over `EVEN_OVER` windows under it as well. `KEPT_UP` alone lets Doom on
/// that device lose 1.2 % at its estimate for as long as it plays, and at
/// 95 % of the estimate it loses 0.2 %. A frontend's losses come in pieces
/// of 50 ms, 0.92 of a measurement, so it takes about three of them within
/// ten seconds. One or two are a hitch, as games in full time have them.
const RANGE_ON_TIME: f64 = 0.99;
const EVEN_OVER: f64 = 16.0;
/// The first wait, in windows, before that limit is tried: 30 s. The loss
/// takes some ten seconds to show again.
const SLOW_WINDOWS: u32 = RANGE_LAGGED_WINDOWS / 2;
/// The first wait, in windows, before a limit is tried: 2 s of emulated
/// time, the `JUDGED` windows auto believes a frame rate after. The
/// stalls in the kept traces leave the host behind for 1 to 3
/// measurements in a row (Carmageddon II 3, Alice 2, The Sims 2 1), and
/// Alice's frames were back at 17 ms 1.5 s after a state load.
const RETEST: u32 = JUDGED;
/// Falling behind once at less than the host estimate over this is a stall.
const STALLED: f64 = 2.0;
/// Measurements after a `reset` (a state loaded or rewound to, or the
/// machine entered or left protected mode) whose lag sets no limits
/// (`lagged`, `fell_at`): what the start does once, opening files and
/// compiling code, leaves the host behind for a moment that says nothing of
/// what it has. The Sims 2's lot load, from a state saved just after the
/// click that starts it, fell behind in its first measurement (pace 0.57,
/// host estimate 321,000), and the limit held the loading screen at
/// 260,000 to 300,000 for a minute while the estimate read 366,000 to
/// 850,000 (#3292). A host that stays behind falls behind again in the
/// measurement after these, which sets them. A step up's watch
/// (`falling_behind`) still sets them in these: it ends a step the search
/// chose, and is tried like any other limit (`RETEST`).
///
/// Such a measurement arms nothing either (`slipped`):
/// Carmageddon II's first measurement after a state load ran at pace 0.91
/// at 150,000, too little for the smoothed pace to say it lagged, and the
/// next slip, at 207,792, set a limit (#3812).
const FRESH: u32 = 2;
/// A step up that the host doesn't keep up with shows it frame by frame,
/// long before its measurement ends. Each frame runs the emulated time the
/// one before it took on the wall clock, so a frame that takes longer than
/// a frame leaves the next more to run, and where drawing the program's
/// frames is most of the host's cost, a batch long enough to hold two of
/// them takes it twice as long. In Omikron's software-rendered dialogue on
/// a host that keeps up with 27,000, the frames at 29,000 run at 35 to 45
/// ms, and every few seconds one takes 80 ms; the step to the host's
/// estimate, 45,700, made twelve frames of 59 to 117 ms before its
/// measurement ended, and more after it as the game caught up (#856). So
/// until its first measurement is in, a step up is watched frame by frame:
/// `TRY_BEHIND_FRAMES` in a row that leave the host `TRY_BEHIND_NS` behind
/// (a frame and a half), or `TRY_DROPS` backlogs the pacer dropped for lag
/// (`Backlog`), end it at once. Frames that alternate long and short, as a
/// batch with two of the program's frames and one with one do, drop a
/// backlog every other frame without three in a row. One backlog alone
/// doesn't end it: a stall that `Backlog` takes for lag drops one too. A
/// step of more than `FINE_STEP` goes on as one of `FINE_STEP` from where
/// it came, with a step under the speed it fell behind at the most it may
/// go to, and one of `FINE_STEP` goes back there, the most the speed may go
/// to until the host has kept up for a while (`KEPT_UP`). There, the
/// dialogue's frames fall behind less than once in 45 seconds at 23,000,
/// about once in three seconds at 26,000, and more than once a second at
/// 29,000. A hold isn't watched this way: at a speed the host keeps up
/// with, a run of long frames comes now and then, and its measurements say
/// what they cost.
///
/// Once a step has run `STALL_RUN` frames in a row on time, it takes
/// `STALL_FRAMES` late frames in a row to end it, or `TRY_DROPS` drops, as
/// before. A speed past what the host keeps up with makes the frames late
/// from the step on, or alternates late ones with ones that catch up, and
/// never runs that many on time first (see `STALL_RUN`). One a little past
/// what the host has can, and then its frames stay late: Omikron's
/// dialogue at 30,417, a tenth past what the host keeps up with, runs
/// frames of 12 and 23 ms in turn, then ten of about 40 and one of 77, and
/// the pacer drops the backlog. A scene's burst of long frames at a speed
/// the host keeps up with comes and goes in a few frames. Redguard's ship
/// fight on the 7700X ran 33 frames on time at 432,689 after a step up
/// from 360,059, then three of 35, 48 and 36 ms, dropping nothing, and at
/// 414,068 27 on time and then three of 29, 30 and 28 ms. Ended at the
/// third late frame in a row, as before a run on time, both steps went
/// back to 360,059 for 30 measurements, where the fight drew 39 frames a
/// second, against 54 a step higher, which the host kept up with for whole
/// holds (#1567).
///
/// A late frame is the step's only if the step can have made it late. A
/// scene that draws a lot takes the host about as long as it takes the
/// machine, whatever the speed, and after a stall every batch then has two
/// frames' work and stays a frame behind. GLQuake's second map did so for
/// up to 15 frames, 30 to 34 ms behind at 112,500 and as far behind after
/// a step up to 225,000, which the watch ended for it. So where the
/// `TRY_BEHIND_FRAMES` frames before a step were all late, and none was
/// more than `MAX_LAG` behind, a frame after it is late by the step only
/// if it is further behind than the furthest of them by more than
/// `NO_LATER`. That holds until a frame is on time or has its backlog
/// dropped, and backlogs dropped since the step always count. One late
/// frame says nothing: Omikron's opening had one of 48 ms between frames
/// on time just before a step from 26,000 to 40,000, whose frames took 41,
/// 43 and 79 ms.
///
/// The frame such late frames began with can be long enough to start a
/// stall. One that lasts turns out lag at the late frame after
/// `STALL_FRAMES` of them, and all of them and what they dropped then
/// count at once (`Backlog::frame`). In a step that began in between, only
/// that last frame counts, and no backlog: the first ones and what they
/// dropped were before the step. The step's own frames before the last
/// aren't told apart from those, so a step too far ends up to two frames
/// later there. GLQuake had a frame of 292 ms and then some of 26 to 36,
/// the ninth late one two frames before the first of a step.
///
/// A frame more than `MAX_LAG` behind is one backlog dropped, which alone
/// doesn't end a step. Once the step has run `TRY_RAN` frames in a row on
/// time, it isn't a late frame as well: it neither counts among those in a
/// row nor breaks them. GLQuake's first map, as it opens, ran 5 to 8
/// frames of 7 to 11 ms after a step up, and then a burst such as 28, 27
/// and 85 ms or 25, 69 and 31, with frames on time after it. A step past
/// what the host keeps up with drops the next backlog soon after.
const TRY_BEHIND_NS: u64 = 25_000_000;
/// See `TRY_BEHIND_NS`. Chosen: over the few ms such frames differ by. A
/// step too far makes the first frame longer by up to the step, less where
/// part of its cost doesn't follow the speed, and each one after it longer
/// than the last, until they are over this or the pacer drops the backlog.
const NO_LATER: f64 = 1.1;
/// See `TRY_BEHIND_NS`. As many as end a step where they are late.
const TRY_RAN: u32 = TRY_BEHIND_FRAMES;
/// Late, with no backlog for the pacer to drop.
fn as_late(behind_ns: &u64) -> bool {
    (TRY_BEHIND_NS..=MAX_LAG_NS).contains(behind_ns)
}
pub(crate) const TRY_BEHIND_FRAMES: u32 = 3;
const TRY_DROPS: u32 = 2;
/// A host that stops for a moment, or a program that waits for the host's
/// disk, leaves a few long frames among frames that run on time, and the
/// pacer drops their backlog. Magic & Mayhem's battles load from the disk
/// now and then, in one to five frames of 80 to 580 ms in a row between
/// frames of 17. That says nothing of the speed: those frames take as long
/// at any speed. Counted as lag, each load took a step off the speed and
/// set a cap, and with the cap set the next was no stall (`STALLED`)
/// either: three loads took a battle from 112,500 to 74,000, where it
/// never halts and never climbs back. So the backlogs dropped are sorted
/// (`Backlog`), and a stall is late frames (left `TRY_BEHIND_NS` behind or
/// more):
/// - after `STALL_RUN` frames in a row on time, and followed by one on
///   time within `STALL_FRAMES`;
/// - the first of them `STALL_COST` times as far behind as the longest of
///   those on time, and at least `MAX_LAG`: where frames on time leave the
///   host next to nothing behind (`STALL_LEAST_NS`), a frame of twice the
///   usual length would pass for one. A step up past what the host keeps
///   up with makes frames longer by the step; a speed the host keeps up
///   with only just can make a frame that holds two of the program's take
///   twice as long or a little more: Omikron's dialogue at 30,000 has one
///   of 76 ms among frames of 17 now and then. At a new speed, until
///   `STALL_RUN` frames on time at it are in, the frames on time before
///   count too, times the speed's change.
///
/// So is a backlog of that size dropped after a run on time, the host
/// stopping between frames. A late frame after one on time that drops
/// nothing (`MAX_LAG`) and starts no stall doesn't break a run: Magic &
/// Mayhem has one of 30 ms before a load now and then. A second late frame
/// in a row does, and so does a late one the pacer drops the backlog of,
/// which is lag. Loads come in clusters, a frame of 57 ms and one of 600
/// ms a second apart, so a stall needs only a run on time since the last.
/// What a stall dropped counts for nothing, and a step up's watch doesn't
/// count its frames as behind. All else the pacer drops is lag, which
/// measurements (`KEPT_UP`) and a step up's frames (`TRY_DROPS`) go by. A
/// speed past what the host keeps up with makes every frame late, or
/// alternates late ones with ones that catch up (Omikron's dialogue at
/// 29,000), and never runs `STALL_RUN` on time in between. A scene that
/// gets heavier at a speed that ran on time makes its frames longer by a
/// share, not `STALL_COST` times as long. A load or a host hitch during a
/// step up's first frames is still a stall, and late frames that began as
/// one stay one across a change of speed: the validation of this saw Magic
/// & Mayhem's loads end tries with frames of 125 to 431 ms.
///
/// A measurement sorts its frames too (`Frames`), with no run on time
/// needed before a stall: where fewer of its frames are late than on time,
/// late frames `STALL_COST` times as far behind as those on time before
/// them are on average, or more, are the host stopping, and its pace leaves
/// out the lag dropped after them, where the speed is well under what the
/// host has (`STALLED`). Late frames shorter than that stay lag, and so do
/// all at a speed near the host's estimate. Grom's loads (#783) read their
/// files a piece at a time, and with the files not in the host's cache
/// every third frame took 90 to 110 ms among frames of 1 to 7, at whatever
/// speed. Taken for lag, they set caps that held the game's menu at 31,000
/// to 55,000, under the Pentium II's least speed, for minutes. A host
/// behind at a speed is late in most frames, the backlog growing from one
/// frame to the next until the pacer drops it, or its late frames are a few
/// times as long as the others (Omikron's above), and that stays lag.
const STALL_RUN: u32 = 10;
pub(crate) const STALL_FRAMES: u32 = 8;
pub(crate) const STALL_COST: u64 = 6;
const STALL_LEAST_NS: u64 = MAX_LAG_NS.div_ceil(STALL_COST);
const MAX_LAG_NS: u64 = crate::timer::MAX_LAG.as_nanos() as u64;
/// A measurement behind at a speed that another fell behind at, at that
/// speed or less, within this many measurements before, is no stall: the
/// host keeps up there only between heavier moments. Omikron's dialogue at
/// 29,800 falls behind for one measurement in eight, each with a frame of
/// 80 ms, while the smoothed pace stays above `KEPT_UP`.
const AGAIN_WINDOWS: u32 = HOLD_WINDOWS;
/// How many steps of `FINE_STEP` above the record's speed are tried for its
/// frame rate (see `Record`).
const CLIMBS: u32 = 2;
/// A program that spends this share of its time polling is waiting, and
/// its speed goes down by `WAITING_STEP` a measurement.
const WAITING: f64 = 0.3;
const WAITING_STEP: f64 = 0.8;
/// Retraces a program waited for and lost (`Measurement::missed`,
/// `Measurement::overran`) raise the floor at any speed only where they
/// come in `RETRACE_LOSSES` of the last 8 measurements: a speed too low
/// for the program's frames loses them that often, and more speed stops
/// that. Jungle Jack at 20,000 to 26,000 loses one in 1 to 3 measurements
/// of every 4 (#3115). Losses further apart come at any speed, which more
/// speed doesn't stop: Jill of the Jungle's demo, paced by its timer,
/// loses one every few seconds to a minute from 3,000 to 42,000. Those
/// raise it only a little (`lost_retraces_at`, #3141).
const RETRACE_LOSSES: u32 = 3;
/// Keystroke checks and idle calls a second above which a program is
/// waiting: games check once a frame, programs waiting for a key in a loop
/// thousands of times.
const POLLS_PER_SECOND: f64 = 300.0;
/// The least speed of a protected-mode program, which was written for a
/// 386 or better and paces itself: about a 486 at 25 MHz. Less, a game's
/// menus take seconds to draw.
const PROTECTED_LEAST: u32 = 20_000;

/// The most an old real-mode program gets on the recompiler, in
/// instructions per ms, where the host's speed sets its own: at
/// `cycles=auto` while it loads (`AutoSpeed::loading`), and at `cycles=max`
/// with `core=auto` (`Pacer::end_cpu_frame`). The interpreter runs 80,000
/// to 240,000 on a desktop PC of 2026, by how busy that is. A program can
/// time its delay loops in the middle of a load or right after it, before
/// the speed goes back, and the loops were written for the PCs of their
/// day: from about 330,000 the count of Turbo Pascal's CRT unit no longer
/// fits its division by 55, and the program ends with "Runtime error 200".
/// The recompiler runs 600,000 and more. `Cpu::old_program` says which
/// programs are old.
pub(crate) const REAL_HOST_MOST: u32 = 200_000;
/// A real-mode program that has run this many instructions with 32-bit
/// operands or addresses (`Cpu::code386`, counted as they are decoded)
/// was written for a 386. A 1980s or 286-era game that checks for a 486
/// or a Pentium runs about ten (PUSHFD, POPFD, CPUID and their moves),
/// and the emulated CPU always passes the check. A program written for
/// a 386 has hundreds or thousands, decoded again as its code changes:
/// Bugfixed (#2836) has 50 in its loader, 231 a few seconds in and 7
/// million by its morph part.
pub(crate) const CODE386: u32 = 64;
/// A protected-mode program halted this share of a measurement: an
/// operating system's idle loop, which halts while nothing runs.
const IDLES: f64 = 0.5;
/// Under such a system, a program that leaves it halted less than this
/// share of a measurement keeps it busy (the timer and disk interrupts
/// still halt it a little).
const BUSY: f64 = 0.05;
/// The share of a measurement's counts charged for the work of Windows'
/// code that the emulator stands in for (`Bus::stall_charged`), at or
/// above which a measurement without frames says nothing of the program:
/// its time went by in the charges, with few instructions run. Deadlock
/// II's 33 bitmaps at start take over a second at the starting 3000, a
/// window all charged, which looked like a program keeping an idling
/// system busy and went to all the host has before any measurement of
/// the host was taken: 2,000,000. Chosen: half, as a window with more of
/// its time in instructions is the program's.
const CHARGED: f64 = 0.5;
/// The share of a measurement's emulated time that the program lost in
/// batches slowed down for their sound (`SoundGuard`), above which the
/// measurement decides nothing. Those batches ran at less than the speed
/// it is taken to be of, and kept up with the clock by that: the program's
/// frames are fewer, it halts less and misses retraces, all of which ask
/// for more speed, and no lag says that the host can't run even this one.
/// Chosen: more than the 6 % that a host loses whose frames take
/// `timer::MAX_BUSY_SHARE` of its time, as it goes on at
/// `soundguard::SHARE` of what it runs. It keeps up with the speed, and
/// its measurements are right to that much. One that the host fell behind
/// in besides (`KEPT_UP`) counts: its lag says what a slowed batch hides.
/// And two in a row never decide nothing: a game that stalls the host
/// again and again has them all along, and would keep whatever speed it
/// has. A load has up to four in a row (GLQuake), and mostly none or one
/// (Grom, MechCommander).
const SLOWED: f64 = 0.1;
/// Bytes a second written to video memory and moved on drives above which
/// a program without frames is at work; a real-mode program's on drives
/// only. Wolf moves 52 KB a second while it loads.
const WORKING: f64 = 32768.0;
/// How long a real-mode program's stream from its drives lasts after a
/// measurement that found it moving `WORKING`, for its windows' pictures
/// (`AutoSpeed::update`): a player that fills a buffer of a few hundred
/// KB reads once every second or two, and a measurement in between may
/// read nothing.
const STREAM_NS: u64 = 4_000_000_000;
/// A real-mode program that would sit halted for this share of a
/// measurement or more at the real-mode speed isn't loading, whatever its
/// drives move: it waits for the timer with time to spare, as a game
/// playing speech from its CD does, reading a block now and then. Wolf's
/// loading screens halt for 0 to 5% of a measurement at 3000, and the
/// scene loads of Day of the Tentacle and Fate of Atlantis for 0 to 23%.
/// Their speech halts for 39 to 75% and moves 16 to 72 KB a second, past
/// `WORKING` when two blocks fall in one measurement (Fate of Atlantis's
/// office conversation: 37 and 72 KB at 46% and 39%). 30% leaves room on
/// both sides. The share is of the real-mode speed because a program that
/// waits for the timer does as much a second at any speed and halts for
/// the rest: the same speech halts for 99.8% of a measurement at 800,000,
/// and a scene load with a tick's wait in it for most of one.
const LOADING_HALTED: f64 = 0.3;
/// Emulated time without reads and writes (a real-mode program's, on its
/// drives) after which a program that got all the host has for them goes
/// back to the speed it had: less than the four timer ticks a delay loop's
/// timing waits for.
const WORK_DONE_NS: u64 = 100_000_000;
/// What a read of the input status register (3DAh) in a retrace-polling
/// loop takes, the I/O's time and the loop's.
const STATUS_READ_NS: f64 = 1200.0;
/// The windows a speed remembered from the last time holds before more is
/// tried (`AutoSpeed::start_from`): 4 s, twice what a limit of this run
/// waits at first, since a game's start is lighter than its play.
const RESUMED: u32 = 8;
/// The windows of play that count as the start of a game: 30 s. Its menu is
/// lighter than its play, and takes the speed past what that needs, or a
/// range starts at its ideal (`start_too_fast`).
const STARTS: u32 = 60;
/// The windows without play after which a program that shows none counts as
/// started, too: two minutes.
const NO_PLAY: u32 = 240;
/// What a start that falls behind keeps of what the host just ran, and the
/// share of the estimate up to which its speed isn't the reason: Doom's on
/// an RG35XX Pro read 56,000 to 57,000 as its first demo began, which the
/// device then ran at 45,000 to 50,000.
const START_KEEPS: f64 = 0.85;
/// The frames in a row that say how much too slow it is, and what they add
/// to how far it is behind, in nanoseconds: at least `START_ADDS`. One that
/// adds more than `START_STALL` of the time that it ran is a stall, a little
/// more than a display's picture missed, and one that takes off
/// `START_CAUGHT_UP` ends the row.
const START_FRAMES: usize = 12;
const START_ADDS: i64 = 8_000_000;
const START_STALL: f64 = 1.1;
const START_CAUGHT_UP: i64 = 1_500_000;
/// The most of real time that a start runs at which goes down in a step.
/// The search sees less within a few seconds, takes less off and is back
/// sooner: with a step for 3 to 6 % too, one of three starts of Doom on that
/// device kept 29 pictures a second of 33.
const START_SLOW: f64 = 0.9;
/// What a frame takes beside the machine's work, in nanoseconds: RetroArch
/// on that device takes 4.7 ms.
const START_OTHERS: i64 = 5_000_000;
/// The windows of play slower than `BEHIND` in real time at a range's
/// minimum before the player is told: 10 s. Chosen: a dip into a heavy
/// scene is over sooner.
const TOO_SLOW: u32 = 20;
const BEHIND: f64 = 0.9;
/// A program that read `WORKING` a second or more over these windows, 7 s,
/// may play a film: Millennia's player reads the next stretch every 6 s.
const FILM: u32 = 14;
/// Play that reads that much, as a game that streams its level does, looks
/// like a film or a load. It counts too while the player plays, but the
/// player is told only after this many windows of play behind with it: 30 s
/// of the game's time. The play behind that reads less still takes no more
/// than `TOO_SLOW`.
/// Giants: Citizen Kabuto reads 130 to 480 KB a second as it is played.
/// Chosen: a load that shows pictures is over sooner, and in a film the
/// player does nothing, or presses a key to end it.
const READING: u32 = 3 * TOO_SLOW;
/// How long the last key, button or move of the player's counts, in seconds
/// of real time (`real_seconds`). Counted in the game's time, the key that
/// starts a film would last for half a minute where the film runs at a third
/// of its speed.
const PLAYED: f64 = 10.0;

/// Instructions with no write to video memory that end a burst of them:
/// more than an interrupt handler that runs in the middle of a copy takes.
/// Counted in instructions, not time, so that a program draws the same
/// bursts at any speed.
pub(crate) const BURST_GAP: u64 = 5000;
/// Changes of the display start this close together are one flip (the
/// program writes the start address a byte at a time).
const FLIP_GAP_INSTRUCTIONS: u64 = 1000;
/// The longest break, as a share of a frame, between two reads of the
/// status register that a retrace passing in it counts as missed
/// (`Activity::status_read`). Chosen: an interrupt handler that runs over
/// the pulse takes a millisecond or less, and a program that reads the
/// register after its work and waits for its timer reads it a frame or
/// more later.
const MISS_GAP: f64 = 0.25;
/// A speed at which more than this share of a program's frames are shown
/// a retrace late (`Activity::flip_interval`) is short of what its frames
/// need, though they all come: a hitch every few seconds, which the frame
/// rate doesn't show. Prehistorik 2's level 1 flips on its timer, 24 a
/// second, and reads no retrace status while it plays: at 3000 a frame in
/// 48 is held late, at 5000 one in 125, at 10,000 one in 500 (#1733).
/// Chosen: one in 300, between its 7000 and its 10,000.
///
/// A hold whose intervals of the last `POOLED` predict more late frames
/// than that at its speed steps to the lowest speed of `AHEAD` they
/// predict under the line at, and the host has room for, if one is
/// (`Step::Evened`). Over `PACED_FLIPS` intervals there, 12 seconds of
/// that game's, the step holds if the share comes at least halfway to the
/// line (in the logarithm), and its speed is then the least for the
/// program; otherwise it goes back. Over fewer, a frame more or less moves
/// the share past the line.
const UNEVEN: f64 = 1.0 / 300.0;
const PACED_FLIPS: u64 = 300;
/// The flip intervals the predictions pool (`AutoSpeed::pooled_late`),
/// 50 seconds of Prehistorik 2's level 1, measurement by measurement,
/// whatever the speed each ran at. A prediction needs half of them
/// measured at speeds it can be made from. Its late frames come in bursts
/// of a few seconds, a frame or two late in each, a minute or so apart:
/// over one window of `PACED_FLIPS` that held one at 7073 (2.6 frames
/// late, 0.86%), the frames were predicted under the line only at
/// 14,200; over the last 1200, which held two more at 9242, under it
/// from 9354. The runs of #1733 measured 0.02% to 0.18% late from 10,000
/// to 15,000.
const POOLED: u64 = 1200;
/// How near a whole number of retraces an interval between flips is
/// shown for that number (`Activity::flip_interval`).
const SYNCED: f64 = 0.1;
/// The lag-1 autocorrelation of the pooled intervals about the cadence
/// (`Activity::follows`) over which a program draws as fast as it can, and
/// steps for evenness leave it be, if they stray from the cadence by
/// `STRAYS` on average. Over 1200 intervals at a time, A-10 Tank Killer
/// reads over it in 64% to 90% of the pools, up to +0.32, and -0.07 where
/// it draws a still scene. Prehistorik 2's level 1, with the menus before
/// it in its first pool, reads -0.45 to -0.23, and Doom standing -0.50 to
/// -0.43. Shadow Knights, Demon Stalkers and Xenon 2 read -0.50 to +1.07,
/// where their intervals stray from the cadence by 1.2e-5 on average or
/// less, except Demon Stalkers' first pool after a state loads, as its
/// cadence comes down from the first interval (+1.07 at 1.6e-4, #1761).
const FREE_RUNNING: f64 = 0.1;
/// The lag-1 autocorrelation of a full pool under which a program marked
/// as drawing as fast as it can is paced again: under Prehistorik 2's
/// level 1's greatest reading (-0.23), and over A-10 Tank Killer's least
/// (-0.07).
const PACED_AGAIN: f64 = -0.15;
/// The mean square, in retraces, of the intervals' distance from the
/// cadence under which `FREE_RUNNING` isn't judged: A-10 strays by 0.011
/// or more (1.2e-4) at up to 40,000, three times the speed it runs late
/// at.
const STRAYS: f64 = 1e-4;
/// The speeds the share of late frames is predicted at, as many times the
/// speed measured as these: `TWO_STEPS` (a smaller step changes less than
/// the share's noise over `PACED_FLIPS`) and a `FINE_STEP` more at a time,
/// up to 3.5 times. Between them, and from 1, the share is taken as
/// changing in step with the logarithm of the speed.
const AHEAD: [f64; 8] = {
    let mut ahead = [TWO_STEPS; 8];
    let mut i = 1;
    while i < ahead.len() {
        ahead[i] = ahead[i - 1] * FINE_STEP;
        i += 1;
    }
    ahead
};

/// A read of the input status register (`Activity::status_read`): its
/// emulated time, the vertical retraces begun by then, and the
/// instruction counts so far, all of them and those that ran no
/// instruction: the ports' time and halts (`Clock::stalled`,
/// `Clock::idle`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StatusRead {
    pub ns: u64,
    pub retraces: u64,
    pub icount: u64,
    pub waited: u64,
}

impl StatusRead {
    /// Whether instructions ran for half the time from `self` to `to` or
    /// more.
    fn ran(&self, to: &StatusRead) -> bool {
        let all = to.icount.saturating_sub(self.icount);
        let waited = to.waited.saturating_sub(self.waited);
        waited * 2 <= all
    }
}

/// What the running program does that tells the speed it needs, counted
/// as it runs.
//
// `repr(C)`, with the fields translated code counts video writes in first
// (`cpu::layout`): it lies near the start of `Bus`, and these stay at the
// same place whatever changes among the rest.
#[derive(Clone, Debug, Default)]
#[repr(C)]
pub struct Activity {
    /// Bytes written to video memory, and moved on drives.
    pub video_bytes: u64,
    pub io_bytes: u64,
    /// The burst going on: its bytes, and the instruction of its last write.
    burst: u64,
    last_write: u64,
    /// Of the bytes it wrote in the picture shown (`picture`), how many,
    /// and the lowest and highest place in video memory they are at, past
    /// the last. (The recompiler's own writes to the VGA's planes, which
    /// go on a burst without coming here, leave them out.)
    shown_bytes: u64,
    low: u64,
    high: u64,
    /// Bursts of writes to video memory big enough to be a frame copied
    /// there, and page flips: changes of the display start, and the 3dfx
    /// card's buffer swaps.
    pub bursts: u64,
    pub flips: u64,
    /// Bursts too small to be a frame that reached across at least half
    /// the screen: frames copied as the parts of them that changed.
    /// `AutoSpeed::update` counts them for protected-mode programs only.
    pub copies: u64,
    /// Bursts too small to be a frame or a copy that redrew a window big
    /// enough to show a movie in (`Windows`): the movie's pictures.
    pub windows: u64,
    /// Copies that redrew such a window: a movie whose pictures reach
    /// across half the screen, as Dune's CD videos do. They count among
    /// `copies` too; `AutoSpeed::update` takes them as a window's pictures
    /// where copies don't count, in real mode.
    pub window_copies: u64,
    /// Frames the built-in Windows showed for the program: bursts of what
    /// it wrote into the picture shown (`shown_write`) that are a frame,
    /// a copy or a window's picture by the rules above, and changed it.
    pub presents: u64,
    /// The bursts of the built-in Windows' writes into the picture shown
    /// that are a frame, a copy or a window's picture but changed
    /// nothing: the same picture shown again (`shown_write`).
    pub repeats: u64,
    /// The presents that were only a window's pictures: neither a frame
    /// nor a copy.
    pub shown_windows: u64,
    /// Checks for a keystroke that found none, and calls of DOS's and
    /// Windows' idle interrupts.
    pub polls: u64,
    /// Reads of the input status register (3DAh, 3BAh).
    pub status_reads: u64,
    /// Vertical retraces that a program polling the status register let
    /// pass unseen (`status_read`).
    pub missed_retraces: u64,
    /// Vertical retraces that began while a program that found the one
    /// before by polling for it was still at work on its frame
    /// (`status_read`), or before a buffer swap on the 3dfx card that was
    /// due at them came (`swap_made`).
    pub overran_retraces: u64,
    /// Page flips' pacing (`display_start`): the frames shown a retrace
    /// longer than the program's own cadence asks for, an estimate, and
    /// the intervals between flips judged for it. Also, for each speed of
    /// `AHEAD`, the late frames the same intervals would show there.
    pub late_flips: f64,
    pub paced_flips: u64,
    pub late_ahead: [f64; AHEAD.len()],
    /// Of the same intervals, in retraces from the cadence: the products
    /// of each one's with the one's before, and the squares
    /// (`flip_interval`).
    pub follows: f64,
    pub spread: f64,
    /// While `AutoSpeed` gives a protected-mode program all the host has
    /// for its reads and writes, the speed it goes back to after them
    /// (`AutoSpeed::work_return`), for `Bus::end_work_boost`.
    pub work_return: Option<u32>,
    /// The times a program reset hardware it times with delay loops while
    /// it had all the host has for its reads and writes, which ended that
    /// at once (`Bus::end_work_boost`).
    pub work_cuts: u64,
    /// `AutoSpeed::fresh_lags` as of the last frame, for `/api/stats`.
    pub fresh_lags: u64,
    /// `AutoSpeed::limit_counts` as of the last frame, for `/api/stats`:
    /// limits set, limits a trial ended whole, trials that failed.
    pub limits: (u64, u64, u64),
    /// A burst's bytes to count as a frame, and its reach and bytes to
    /// count as a copy.
    burst_min: u64,
    span_min: u64,
    copy_min: u64,
    /// The least reach and the least of a window's biggest burst for its
    /// bursts to count (`Window`), and how far a burst may reach past it
    /// on either side and still redraw it.
    window_span: u64,
    window_min: u64,
    window_slack: u64,
    /// The windows the program's own bursts redraw, and those the built-in
    /// Windows' bursts redraw for it.
    window: Windows,
    shown_window: Windows,
    /// Where the picture shown lies among the offsets writes come with,
    /// from its first byte to past its last (`picture`), and whether that
    /// is known.
    picture: (u64, u64),
    picture_known: bool,
    /// The display start, and the instruction it last changed at.
    start: u32,
    last_flip: u64,
    /// The emulated time of the last flip, the program's cadence (the
    /// interval between its flips, smoothed), and the pauses in a row
    /// since that last changed (`display_start`).
    flip_ns: Option<u64>,
    cadence_ns: f64,
    pauses: u32,
    /// The last interval judged, in retraces from the cadence, unless a
    /// pause came after it.
    off: Option<f64>,
    /// The last read of the status register outside the vertical retrace,
    /// and the last read of it at all.
    outside_retrace: Option<StatusRead>,
    last_read: Option<StatusRead>,
    /// The retrace in which a program polling the status register found
    /// itself, until a retrace after it begins.
    found: Option<u64>,
    /// Whether the program read the status register since its last flip.
    read_since_flip: bool,
    /// The 3dfx card's last buffer swap that waited for a retrace
    /// (`swap_made`).
    last_swap: Option<StatusRead>,
    /// The burst of the built-in Windows' writes going on, and whether
    /// it changed the picture.
    shown: Burst,
    shown_changed: bool,
    /// Whether the built-in Windows set other colours for the screen
    /// since the last of its writes (`recolored`): the burst they join
    /// changes the picture.
    recolor: bool,
}

/// A burst of writes to video memory: its bytes, the instruction of its
/// last write, and the lowest and highest place it wrote.
#[derive(Clone, Copy, Debug)]
struct Burst {
    bytes: u64,
    last: u64,
    low: u64,
    high: u64,
}

impl Default for Burst {
    fn default() -> Self {
        Burst {
            bytes: 0,
            last: 0,
            low: u64::MAX,
            high: 0,
        }
    }
}

/// The parts of the screen a program redraws burst after burst: two, the
/// one redrawn last and the one before it.
///
/// A movie played in a window of the screen draws each picture as a burst
/// too small to be a frame, and too short to reach across half the screen
/// as a copy does. Ascendancy's intro plays in about 300x180 pixels of a
/// 640x480 screen, 12 pictures a second, each written as what changed
/// since the last, from its first row that changed to its last: 1 to 52
/// KB, reaching across 61% to all of the window. Dune's CD videos write
/// 14,560 bytes over rows 5 to 186 of mode 13h. Counted as neither, such
/// a movie had no frames, and `cycles=auto` took its reads for a load and
/// gave it all the host has for the whole movie (#1271). Under the
/// built-in Windows, a program in a small window shows its frames the
/// same way (#529).
///
/// A burst redraws a window when it lies within it, give or take
/// `window_slack`, and reaches across half of it or more: drawing
/// scattered over the window, a sprite or a pointer, reaches less. The
/// window takes in what the burst reached past it. It counts as a picture
/// once the window reaches across a quarter of the screen and a burst
/// wrote a sixteenth of the screen's bytes in it, more than a mouse
/// pointer, a clock or a game's sprite drawn in one place: 16x50 pixels
/// of mode 13h are 3200 bytes, under its 4000. A burst that redraws
/// neither window takes the place of the one redrawn longer ago, or of
/// the other if that one had bursts more than twice its size, but not of
/// a window with such bursts: Ascendancy's captions, drawn under the
/// movie between its pictures, take the second place, and a pointer
/// takes none. A window not redrawn for `FORGET_RETRACES` is forgotten:
/// once a movie ends, the program's menus or panels drawn where it
/// played are no pictures of it.
#[derive(Clone, Copy, Debug, Default)]
struct Windows {
    windows: [Window; 2],
    /// The window redrawn or found last.
    last: usize,
}

/// A window of `Windows`: from `low` to `high` in video memory, the most
/// bytes a burst wrote there, and the retraces since it was last redrawn
/// or found.
#[derive(Clone, Copy, Debug, Default)]
struct Window {
    low: u64,
    high: u64,
    peak: u64,
    idle: u32,
}

/// The retraces a window lasts without a redraw (`Windows`): about two
/// seconds at 70 Hz, many times the gap between a movie's pictures, and
/// room for a still scene drawn as no change at all.
const FORGET_RETRACES: u32 = 140;

impl Windows {
    /// Whether a burst of `bytes` bytes from `low` to `high`, too small to
    /// be a frame, redrew a window that counts, with `span`, `least` and
    /// `slack` as `Activity`'s `window_span`, `window_min` and
    /// `window_slack`.
    fn redrew(
        &mut self,
        bytes: u64,
        low: u64,
        high: u64,
        (span, least, slack): (u64, u64, u64),
    ) -> bool {
        if bytes == 0 || high <= low {
            return false;
        }
        let redraws = |w: &Window| {
            w.high > w.low
                && low.saturating_add(slack) >= w.low
                && high <= w.high.saturating_add(slack)
                && (high - low) * 2 >= w.high - w.low
        };
        if let Some(i) = (0..2)
            .map(|k| (self.last + k) % 2)
            .find(|&i| redraws(&self.windows[i]))
        {
            self.last = i;
            let w = &mut self.windows[i];
            (w.low, w.high, w.peak) = (w.low.min(low), w.high.max(high), w.peak.max(bytes));
            w.idle = 0;
            return w.high - w.low >= span && w.peak >= least;
        }
        let older = 1 - self.last;
        let Some(i) = [older, self.last]
            .into_iter()
            .find(|&i| bytes * 2 >= self.windows[i].peak)
        else {
            return false;
        };
        self.windows[i] = Window {
            low,
            high,
            peak: bytes,
            idle: 0,
        };
        self.last = i;
        false
    }

    /// A vertical retrace began: forget the windows not redrawn for
    /// `FORGET_RETRACES`.
    fn retrace(&mut self) {
        for w in &mut self.windows {
            w.idle += 1;
            if w.idle > FORGET_RETRACES {
                *w = Window::default();
            }
        }
    }
}

/// Where translated code finds `video_write`'s counts (`Activity`'s
/// `video_bytes`, `burst` and `last_write`).
pub(crate) const VIDEO_BYTES_AT: usize = std::mem::offset_of!(Activity, video_bytes);
pub(crate) const BURST_AT: usize = std::mem::offset_of!(Activity, burst);
pub(crate) const LAST_WRITE_AT: usize = std::mem::offset_of!(Activity, last_write);
pub(crate) const SHOWN_BYTES_AT: usize = std::mem::offset_of!(Activity, shown_bytes);
pub(crate) const LOW_AT: usize = std::mem::offset_of!(Activity, low);
pub(crate) const HIGH_AT: usize = std::mem::offset_of!(Activity, high);

impl Activity {
    pub fn new() -> Self {
        Self {
            burst_min: u64::MAX,
            span_min: u64::MAX,
            copy_min: u64::MAX,
            window_span: u64::MAX,
            window_min: u64::MAX,
            low: u64::MAX,
            picture: (0, u64::MAX),
            ..Self::default()
        }
    }

    /// The program wrote `bytes` bytes to video memory at `offset`, at
    /// instruction `at`. (The recompiler counts a block's instructions as
    /// it enters it and gives back those it didn't run, so `at` may go back
    /// a little.) Translated code counts its own writes to the VGA's
    /// planes, the VESA frame buffer and a Banshee's desktop shown the
    /// same way (`dynrec::x64`'s `store_thunk` and `card_count`): what
    /// changes here changes there.
    #[inline]
    pub fn video_write(&mut self, at: u64, offset: u64, bytes: u64) {
        self.video_bytes += bytes;
        if at.saturating_sub(self.last_write) > BURST_GAP {
            // Only what lands in the picture shown makes a frame: Gender
            // Wars writes each frame a second time to a copy of the screen
            // out of sight. Where the picture isn't known, all of a burst
            // counts, the recompiler's plane writes too.
            let shown = if self.picture_known { self.shown_bytes } else { self.burst };
            // Every burst too small for a frame keeps the windows up to
            // date, copies too: Dune's videos reach across half the screen,
            // and a real-mode program's copies don't count by themselves.
            // A copy stays a copy, for the rules of copies in
            // `AutoSpeed::update`: a protected-mode game that copies what
            // changed redraws the same part of the screen too.
            let sizes = self.window_sizes();
            if shown >= self.burst_min {
                self.bursts += 1;
            } else {
                let redrew = self.window.redrew(shown, self.low, self.high, sizes);
                if self.is_copy(shown, self.low, self.high) {
                    self.copies += 1;
                    self.window_copies += u64::from(redrew);
                } else if redrew {
                    self.windows += 1;
                }
            }
            self.burst = 0;
            self.shown_bytes = 0;
            (self.low, self.high) = (u64::MAX, 0);
        }
        self.burst += bytes;
        // Only the part in the picture: a string move without paging comes
        // here whole, and one to the copy out of sight may reach into the
        // picture's first rows.
        let (first, end) = self.picture;
        let (from, to) = (offset.max(first), (offset + bytes).min(end));
        if from < to {
            self.shown_bytes += to - from;
            self.low = self.low.min(from);
            self.high = self.high.max(to);
        }
        self.last_write = at;
    }

    /// Whether a burst of `bytes` bytes too small to be a frame, which
    /// wrote from `low` to `high`, is a copy.
    #[inline]
    fn is_copy(&self, bytes: u64, low: u64, high: u64) -> bool {
        bytes >= self.copy_min && high.saturating_sub(low) >= self.span_min
    }

    /// `n` instruction counts passed on the bus for video memory's
    /// accesses (`bus::video_bus`), which aren't instructions: the gap
    /// that ends a burst leaves them out, so that a frame copied a row at
    /// a time to a slow card stays one burst. Translated code does the
    /// same (`dynrec::x64`'s `bus_time`).
    #[inline]
    pub fn bus_time(&mut self, n: u64) {
        self.last_write += n;
    }

    /// What `Window::redrew` judges a burst by.
    #[inline]
    fn window_sizes(&self) -> (u64, u64, u64) {
        (self.window_span, self.window_min, self.window_slack)
    }

    /// The built-in Windows wrote `bytes` bytes between `low` and `high`
    /// of video memory, in the picture the display shows, at instruction
    /// `at`, for the program: a blit to the primary surface, or GDI's
    /// drawing on the screen. Its bursts count as `presents`, apart from
    /// the program's own writes, which may be the same frame drawn in
    /// video memory out of sight before it is blitted to the screen.
    ///
    /// They don't add to `video_bytes`, the program's output: a program
    /// without frames that only has small things drawn for it (Johnny
    /// Castaway's sprites, through GDI) waits, as on main, and isn't
    /// taken for a program at work and run flat out.
    ///
    /// Only a burst that `changed` the picture is a present: a write of
    /// the bytes the picture already shows draws nothing.
    /// Star Wars: Galactic Battlegrounds blits its whole screen to the
    /// primary surface on each pass of its main loop, and in a battle
    /// most of them show the picture before them again: from 150,000 to
    /// 500,000 cycles a ms, 18 to 170 blits a second showed 13 to 14
    /// pictures. Counted as frames, the blits followed the speed past
    /// the display's refresh rate, and `cycles=auto` held the speed at
    /// its least for frames nobody sees (#2796). Whether a burst is a
    /// frame, a copy or a window's picture goes by all it wrote, as on
    /// main, and any change in it makes it a present: a picture that
    /// changes in a few rows (a battle's units, a pointer) is a new
    /// picture. One that changed nothing is a `repeat`, which
    /// `AutoSpeed::update` counts where nothing changed: a program that
    /// shows its still picture over and over keeps its frames.
    ///
    /// After other colours were set for the screen (`recolored`), the
    /// next burst changes the picture whatever bytes it writes: a fade
    /// or a palette's animation blits the same bytes in new colours.
    pub fn shown_write(&mut self, at: u64, low: u64, high: u64, bytes: u64, changed: bool) {
        let s = self.shown;
        if at.saturating_sub(s.last) > BURST_GAP {
            let sizes = self.window_sizes();
            // A frame or a copy, a window's picture, or neither.
            let (shown, window) = if s.bytes >= self.burst_min {
                (true, false)
            } else {
                let redrew = self.shown_window.redrew(s.bytes, s.low, s.high, sizes);
                let copy = self.is_copy(s.bytes, s.low, s.high);
                (copy || redrew, !copy && redrew)
            };
            if shown && self.shown_changed {
                self.presents += 1;
                self.shown_windows += u64::from(window);
            } else if shown {
                self.repeats += 1;
            }
            self.shown = Burst::default();
            self.shown_changed = false;
        }
        self.shown_changed |= changed || std::mem::take(&mut self.recolor);
        let s = &mut self.shown;
        s.bytes += bytes;
        s.low = s.low.min(low);
        s.high = s.high.max(high);
        s.last = at;
    }

    /// The built-in Windows set other colours for the screen: the bursts
    /// of its writes into the picture shown change it from the next on
    /// (`shown_write`).
    pub fn recolored(&mut self) {
        self.recolor = true;
    }

    /// The display start is `start` at instruction `at`, emulated time
    /// `ns`, with frames of `frame_ns`.
    pub fn display_start(&mut self, at: u64, start: u32, ns: u64, frame_ns: u64) {
        if start != self.start {
            if at.saturating_sub(self.last_flip) > FLIP_GAP_INSTRUCTIONS {
                self.flips += 1;
                if let Some(last) = self.flip_ns.replace(ns) {
                    self.flip_interval(ns.saturating_sub(last) as f64, frame_ns as f64);
                }
            }
            self.start = start;
            self.last_flip = at;
        }
    }

    /// Two flips `interval` ns apart, with frames of `frame` ns.
    ///
    /// The display shows a flip from the next retrace, so a frame stays on
    /// the screen for a whole number of retraces. A program that flips on
    /// its own cadence (Prehistorik 2's timer, 24 a second, against a
    /// display of 70 Hz: 2.93 retraces) shows its frames for the retraces
    /// either side of it, `n` at most (3); one shown for more waited a
    /// retrace for the frame after it, which came late. Where a frame is
    /// drawn before it is flipped, its flip comes as late as the drawing
    /// took, and less speed spreads the intervals: at 3000 that game's
    /// run from 35 to 58 ms, at 10,000 from 38 to 46, and at 20,000 from
    /// 39 to 44.
    ///
    /// Over the retrace's phase, an interval of `interval` is shown for
    /// `n + 1` retraces or more with a chance of `interval / frame - n`, up
    /// to 1, which adds to `late_flips`: whatever the phase is, that counts
    /// the frames held late as the display shows them, and without the
    /// noise of one phase. A flip that waited for the retrace, one within
    /// `SYNCED` of a whole number of retraces or after the program read
    /// the status register, is shown for that whole number: it counts
    /// `round(interval / frame) - n`. Prehistorik 2's level 1 flips 3.05
    /// to 3.07 retraces after the last flip now and then, each shown for
    /// three. Counted so, 1.8% of the frames at 3000 are late, 0.7% at
    /// 5000, 0.15% at 10,000 and none at 20,000.
    ///
    /// The cadence is the interval smoothed over 16 flips. An interval of
    /// two retraces more than `n` or longer is a pause (a scene that
    /// changed, a frame lost whole, which the frame rate shows), counted
    /// neither here nor in the cadence, unless 4 come in a row: then the
    /// program flips at a slower cadence, which starts from it. So is one
    /// two retraces or more under `n`, and 4 of those start a faster
    /// cadence. The first interval starts the cadence too, and is often a
    /// pause; judged from it, the intervals after it would stray from the
    /// cadence by the same sign for the dozens of flips it takes to come
    /// down, and their sums would read as a program drawing as fast as it
    /// can (`follows`, `AutoSpeed::free_running`): from a first interval
    /// of 2 s, Prehistorik 2's level 1 reads +0.94 over its next 1250.
    ///
    /// The same interval at `k` times the speed (`AHEAD`) is predicted to
    /// be as far from the cadence over `k`, and adds to `late_ahead` the
    /// share of a frame it runs over `n` retraces, whole or not: whether a
    /// flip there would wait for the retrace isn't known. The spread
    /// follows the speed that way in both games measured: Prehistorik 2's
    /// level 1 strays from its cadence by 0.110 retraces on average at
    /// 3000, 0.069 at 5000 and 0.036 at 10,000; Doom standing in E1M1 by
    /// 0.044 at 48,000 and 0.017 at 151,000. Predicted from 3000, level
    /// 1's share is 0.92% at 4560 and 0.38% at 6940, against 0.83% at 5000
    /// and 0.37% at 7000 measured in shares of a frame. Doom flips every
    /// 2.002 retraces, 4 ticks of its 140 Hz timer, and a frame that much
    /// over two retraces is late whatever the speed: predicted from
    /// 75,000, 0.51% at 3.5 times that. Predicted in whole retraces, its
    /// frames would come under the line at 3.5 times 48,000, where they
    /// stay as late.
    ///
    /// That holds for programs paced by a timer or the retrace, whose
    /// flips keep to the clock: an interval that runs long takes from the
    /// next. A program that draws as fast as it can has no cadence of its
    /// own: its intervals shrink with more speed, and drift with what it
    /// draws, so one long interval follows another. Its late frames are
    /// the counter's, from a cadence near a whole number of retraces, and
    /// steps don't remove them (A-10 Tank Killer at 12,900 flips every
    /// 0.99 retraces). `follows` and `spread` tell the two apart: their
    /// ratio is the intervals' lag-1 autocorrelation about the cadence.
    fn flip_interval(&mut self, interval: f64, frame: f64) {
        let synced = std::mem::take(&mut self.read_since_flip);
        if self.cadence_ns == 0.0 || frame <= 0.0 {
            self.cadence_ns = interval;
            return;
        }
        // The cadence in whole retraces, rounded up past a twentieth: one
        // of 2.0 retraces measures 1.98 to 2.02.
        let n = (self.cadence_ns / frame - 0.05).ceil().max(1.0);
        if interval >= (n + 2.0) * frame || interval <= (n - 2.0) * frame {
            self.off = None;
            self.pauses += 1;
            if self.pauses >= 4 {
                (self.cadence_ns, self.pauses) = (interval, 0);
            }
            return;
        }
        self.pauses = 0;
        let (cadence, retraces) = (self.cadence_ns / frame, interval / frame);
        let whole = retraces.round();
        let shown = if synced || (retraces - whole).abs() <= SYNCED { whole } else { retraces };
        self.late_flips += (shown - n).clamp(0.0, 1.0);
        for (late, k) in self.late_ahead.iter_mut().zip(AHEAD) {
            *late += (cadence + (retraces - cadence) / k - n).clamp(0.0, 1.0);
        }
        self.paced_flips += 1;
        let off = retraces - cadence;
        self.follows += off * self.off.unwrap_or(0.0);
        self.spread += off * off;
        self.off = Some(off);
        self.cadence_ns += (interval - self.cadence_ns) / 16.0;
    }

    /// The 3dfx card swapped its buffers `swaps` times.
    pub fn swapped(&mut self, swaps: u64) {
        self.flips += swaps;
    }

    pub fn poll(&mut self) {
        self.polls += 1;
    }

    /// The program read the status register (`read`), in a vertical
    /// retrace or not, with frames of `frame_ns`.
    ///
    /// A retrace that began and ended between two reads outside it less
    /// than `MISS_GAP` of a frame apart went by while the program polled
    /// for it: an interrupt handler ran over the whole pulse, and the
    /// program waits a frame more for the next. Prehistorik 2 polls for a
    /// pulse of two scanlines (64 us), and its timer handler of about 2000
    /// instructions takes 0.4 ms at 5000: it misses one frame in 70 there,
    /// one in 450 at 7000, and none at 10,000. A program that reads the
    /// register once after its work and then waits for something else (a
    /// timer tick, its next frame's drawing) reads a frame or more apart
    /// and misses nothing it waits for.
    ///
    /// A program that polled until it found itself in a retrace, and read
    /// the register next after the following retrace began, `MISS_GAP` of
    /// a frame or more later, worked through that retrace: its frame took
    /// longer than one (`overran_retraces`). A next read after the retrace
    /// past that one doesn't count: it comes from a program that stopped
    /// polling for a while, or waits for something else, as for missed
    /// retraces. Jungle Jack finds the retrace and draws for 13 to 14 ms of
    /// a frame of 16.75 at 20,000, and its slowest frames take 17.8: those
    /// come a retrace late. At 40,000 its frames take 10 ms at most
    /// (#3115).
    ///
    /// Either counts only where the program ran instructions for half the
    /// time between the two reads or more (`StatusRead::ran`): more speed
    /// gets back what the instructions took, and nothing of the time that
    /// ports or a halt took. Jungle Jack's music driver writes to the OPL
    /// with 48 reads of its status port for each register, 1 us each on
    /// the ISA bus: a chord takes up to 3.6 ms, over the retrace's pulse
    /// at any speed.
    pub fn status_read(&mut self, read: StatusRead, in_retrace: bool, frame_ns: u64) {
        self.read_since_flip = true;
        let gap = frame_ns as f64 * MISS_GAP;
        let last = self.last_read.replace(read);
        let near = |from: &StatusRead| (read.ns.saturating_sub(from.ns) as f64) < gap;
        if let (Some(at), Some(last)) = (self.found, last)
            && read.retraces > at
        {
            self.found = None;
            if last.retraces == at && read.retraces == at + 1 && !near(&last) && last.ran(&read) {
                self.overran_retraces += 1;
            }
        }
        if in_retrace {
            if last.is_some_and(|last| near(&last)) {
                self.found = Some(read.retraces);
            }
            self.outside_retrace = None;
            return;
        }
        if let Some(before) = self.outside_retrace
            && read.retraces == before.retraces + 1
            && near(&before)
            && before.ran(&read)
        {
            self.missed_retraces += 1;
        }
        self.outside_retrace = Some(read);
    }

    /// The program made a buffer swap on the 3dfx card that waits for a
    /// retrace (`read`, at the swap), `late` where the retrace it was due
    /// at had begun before it came (`Voodoo::swap`).
    ///
    /// A late swap shows a retrace later than the program asked for: its
    /// frame's work went past the retrace, as a frame that works through
    /// one after it polled the status register for it does
    /// (`overran_retraces`). A game that waits for the swap before it
    /// draws the next frame, as the card makes it do once its FIFO fills
    /// behind the swap, draws a frame every two retraces once its frames
    /// take a little more than one: Streets of SimCity at 30 frames a
    /// second, which a step up of `FINE_STEP` doesn't bring back to 60, so
    /// the frame rate alone reads as a game that doesn't follow the speed.
    /// It counts only where instructions ran for half the time from the
    /// swap before or more (`StatusRead::ran`): a game that paces itself
    /// by a timer and halts while it waits swaps late for its own reasons,
    /// which more speed doesn't change.
    pub fn swap_made(&mut self, read: StatusRead, late: bool) {
        let last = self.last_swap.replace(read);
        if late && last.is_some_and(|last| last.ran(&read)) {
            self.overran_retraces += 1;
        }
    }

    /// The machine jumped (a save state loaded): the last status reads
    /// and swap came from another timeline, whose instruction counts say
    /// nothing of what ran since. A count that went back reads as no wait
    /// at all (`StatusRead::ran`), so the first late swap or read after
    /// the load would count as an overran retrace.
    pub fn jumped(&mut self) {
        self.outside_retrace = None;
        self.last_read = None;
        self.found = None;
        self.last_swap = None;
    }

    /// The bytes a burst needs to count as a frame: a quarter of what the
    /// program writes for a screen (`screen_bytes`). A smaller burst counts
    /// as a copy when it reaches across half of that and writes at least a
    /// 128th of it (500 bytes in mode 13h, more than a mouse pointer and a
    /// clock). A burst too small for a frame is a window's picture when it
    /// redraws a window that reaches across a quarter of the screen and
    /// had a sixteenth of its bytes written in one burst, give or take a
    /// 64th of them (`Windows`). Copies and windows only where the
    /// screen's rows follow each other in video memory (`linear`): in the
    /// CGA's, Tandy's and Hercules' graphics they are interleaved, and
    /// text pages lie 4 KB apart. The bus calls this at every vertical
    /// retrace, which ages the windows.
    pub fn set_screen(&mut self, bytes: u64, linear: bool) {
        self.burst_min = (bytes / 4).max(500);
        (self.span_min, self.copy_min) =
            if linear { (bytes / 2, bytes / 128) } else { (u64::MAX, u64::MAX) };
        let window = if linear {
            (bytes / 4, bytes / 16, bytes / 64)
        } else {
            (u64::MAX, u64::MAX, 0)
        };
        // Another screen: the windows found on the last one are gone.
        if window != self.window_sizes() {
            (self.window_span, self.window_min, self.window_slack) = window;
            self.window = Windows::default();
            self.shown_window = Windows::default();
        }
        self.window.retrace();
        self.shown_window.retrace();
    }

    /// Where the picture shown lies among the offsets `video_write` gets,
    /// from its first byte to past its last, where that is known
    /// (`picture`); None takes all of them for the picture.
    pub fn set_picture(&mut self, picture: Option<(u64, u64)>) {
        self.picture = picture.unwrap_or((0, u64::MAX));
        self.picture_known = picture.is_some();
    }

    /// What `set_picture` was last given: the picture among the offsets
    /// `video_write` gets, where it is known.
    pub fn picture(&self) -> Option<(u64, u64)> {
        self.picture_known.then_some(self.picture)
    }
}

/// Where the picture shown lies among the offsets of the program's writes
/// to video memory, where that is known: in a VESA mode, the offsets are
/// video memory's own, and the picture starts at the display start.
/// Elsewhere they are the window's the program wrote through, and the
/// whole window counts. So does all of video memory in a ViRGE's full
/// streams mode: the picture is the primary stream's, and a program that
/// flips pages with its address (as S3D Toolkit programs do) makes no
/// flips here, so its drawing out of sight has to count as before.
pub fn picture(bus: &Bus) -> Option<(u64, u64)> {
    if bus.video_mode != VideoMode::Vesa
        || bus.banshee().is_some_and(|b| b.extended())
        || bus.virge_full_streams()
    {
        return None;
    }
    bus.vbe.picture()
}

/// Whether the screen's rows lie one after the other in video memory in
/// the mode `bus` is in: the EGA's and VGA's graphics and VESA modes, and
/// a Banshee's or Voodoo3's own modes with the desktop not tiled.
pub fn linear_screen(bus: &Bus) -> bool {
    if let Some(b) = bus.banshee().filter(|b| b.extended()) {
        return b.desktop_linear();
    }
    matches!(
        bus.video_mode,
        VideoMode::Ega320x200
            | VideoMode::Ega640x200
            | VideoMode::Ega640x350Mono
            | VideoMode::Ega640x350
            | VideoMode::Vga640x480Mono
            | VideoMode::Vga640x480
            | VideoMode::Graphics320x200
            | VideoMode::Vesa
    )
}

/// The bytes a program writes for a whole screen in the mode `bus` is in:
/// in the 16-colour modes and the unchained 256-colour ones, one plane's.
pub fn screen_bytes(bus: &Bus) -> u64 {
    // A Banshee's or Voodoo3's own modes, which `video_mode` (the VGA's)
    // doesn't describe.
    if let Some(b) = bus.banshee().filter(|b| b.extended()) {
        return b.desktop_bytes() as u64;
    }
    let (w, h) = bus.display_size();
    let pixels = (w * h) as u64;
    match bus.video_mode {
        VideoMode::Text40x25 | VideoMode::Text40x25Color => 2000,
        VideoMode::Text80x25 | VideoMode::Text80x25Color | VideoMode::Mono80x25 => 4000,
        VideoMode::Cga320x200Color | VideoMode::Cga320x200 | VideoMode::Cga640x200 => 16000,
        VideoMode::Tandy160x200x16 | VideoMode::Tandy320x200x16 | VideoMode::Tandy640x200x4 => pixels / 2,
        VideoMode::Graphics320x200 if bus.vga.sequencer_regs[0x04] & 0x08 != 0 => pixels,
        VideoMode::Graphics320x200 => pixels / 4,
        VideoMode::Vesa => bus.vbe.mode.map_or(pixels, |m| pixels * m.bytes_per_pixel().max(1) as u64),
        _ => pixels / 8,
    }
}

/// Whether `RUST_DOS_AUTO_TRACE` is set: then each measurement and the
/// speed it chose go to stderr.
pub(crate) fn trace() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("RUST_DOS_AUTO_TRACE").is_some())
}

/// The frame rate a reading of a program that draws `fps` falls under only
/// by losing frames: a frame less is what one reading can be off by. A
/// measurement counts `ENOUGH_FRAMES`, or what `LONG_WINDOW_NS` holds of a
/// slower program's, of which a frame is a bigger share.
fn short_of(fps: f64) -> f64 {
    let frames = (fps * LONG_WINDOW_NS as f64 / 1e9).clamp(1.0, ENOUGH_FRAMES as f64);
    fps * (1.0 - 1.0 / frames)
}

/// A measurement's start: the counts as they were.
#[derive(Clone, Copy, Debug)]
struct Mark {
    ns: u64,
    icount: u64,
    idle: u64,
    disk_wait: u64,
    handed_over: u64,
    bursts: u64,
    copies: u64,
    windows: u64,
    window_copies: u64,
    flips: u64,
    presents: u64,
    repeats: u64,
    shown_windows: u64,
    polls: u64,
    status_reads: u64,
    missed: u64,
    overran: u64,
    late: f64,
    paced: u64,
    ahead: [f64; AHEAD.len()],
    follows: f64,
    spread: f64,
    output: u64,
    io: u64,
    /// `Bus::charged`.
    charged: u64,
    /// `Bus::frames_drawn`.
    drawn: u64,
    /// The emulated time lost to slowed batches (`Held::time`).
    slowed_ns: u64,
    /// The emulated time dropped behind the wall clock, and the emulated
    /// time that was at. A measurement that isn't settled leaves these for
    /// the next, whose pace covers both.
    lost_ns: u64,
    lost_at: u64,
}

impl Mark {
    fn of(bus: &Bus, lost_ns: u64) -> Self {
        let a = &bus.activity;
        let ns = bus.clock.now_ns();
        Mark {
            lost_ns,
            lost_at: ns,
            ns,
            icount: bus.clock.icount,
            idle: bus.clock.idle,
            disk_wait: bus.clock.disk_wait,
            handed_over: bus.clock.handed_over,
            bursts: a.bursts,
            copies: a.copies,
            windows: a.windows,
            window_copies: a.window_copies,
            flips: a.flips,
            presents: a.presents,
            repeats: a.repeats,
            shown_windows: a.shown_windows,
            polls: a.polls,
            status_reads: a.status_reads,
            missed: a.missed_retraces,
            overran: a.overran_retraces,
            late: a.late_flips,
            paced: a.paced_flips,
            ahead: a.late_ahead,
            follows: a.follows,
            spread: a.spread,
            output: a.video_bytes + a.io_bytes,
            io: a.io_bytes,
            charged: bus.charged,
            drawn: bus.frames_drawn,
            slowed_ns: bus.audio_feed.held.time.as_nanos() as u64,
        }
    }

    /// Since `from`: the share of the instructions run that the processor
    /// sat halted, leaving out its waits for the host's disk and the turns
    /// of Win32 threads skipped while another could run and had work
    /// (`timer::waited`), and the bytes a second moved on drives.
    fn since(&self, from: &Mark) -> (f64, f64) {
        let ran = self.icount.saturating_sub(from.icount).max(1) as f64;
        let idle = self.idle.saturating_sub(from.idle) as f64;
        let disk = self.disk_wait.saturating_sub(from.disk_wait) as f64;
        let handed = self.handed_over.saturating_sub(from.handed_over) as f64;
        let halted = (crate::timer::waited(ran, idle, handed) - disk).max(0.0);
        let seconds = self.ns.saturating_sub(from.ns) as f64 / 1e9;
        (halted / ran, (self.io - from.io) as f64 / seconds)
    }
}

/// A measurement's first frame (`AutoSpeed::first_frame`).
#[derive(Clone, Copy, Debug)]
struct FirstFrame {
    /// The emulated time of the measurement's mark, which says whose first
    /// frame this is.
    of: u64,
    /// The counts at the frame.
    at: Mark,
    /// The frames the measurement had counted by then.
    frames: u64,
    /// The lag of the stalls the measurement had seen by then
    /// (`Frames::late_lag_ns`), which an early end leaves out of its own.
    stall_ns: u64,
}

/// The frame rate steps down keep `KEPT` of. It moves only by more than
/// `KEPT`, so that measurements' noise doesn't walk it down, as the frame
/// rate itself would. It goes up when the program draws more anywhere.
/// Holding below `at` on fewer frames than `KEPT` of it goes back to `at`,
/// and from there up `CLIMBS` steps. It goes down only if that doesn't
/// bring the frames back: the scene got heavier, or it was a lighter one's
/// or a lucky measurement's. Coming down at a speed that steps down had
/// reached would let them go on from a lower frame rate each time, and
/// that is the slide `KEPT` is there to stop.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Record {
    fps: f64,
    /// The least speed known to draw it: a step down that keeps it, or a
    /// hold that draws it, takes this along. From a step past the host's
    /// estimate, that estimate, and from one the host fell behind at, what
    /// it ran: the speed itself is one it can't go back to (see
    /// `Step::Overshot`).
    at: u32,
    /// The steps taken above the speed it was missed at.
    climbed: u32,
}

/// What a measurement found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measurement {
    /// The frames the program drew a second, if it drew any to count.
    pub fps: Option<f64>,
    /// The pictures a second of emulated time that the statistics on the
    /// screen count (`Bus::frames_drawn`). `fps` is for finding the speed,
    /// and can count what never shows: a host far behind may run several
    /// retraces at once and draw only the last one's picture, as in Quake.
    pub shown: f64,
    /// The share of the time it polled (waiting in a loop), and sat
    /// halted (waiting for an interrupt). A slow drive's time, which a
    /// disk service waits out (`Clock::disk_wait`), isn't halted: the
    /// program asked for the data, not to wait. Nor is a Win32 thread's
    /// busy-wait loop that the idle skip skipped while another thread could
    /// run (`Clock::handed_over`): on Windows the loop spins until its
    /// turn ends, and the other thread's work is what more speed brings.
    /// Dark Omen's main thread spins on GetTickCount, PeekMessageA and
    /// DirectInput while its movie decoder works, for 60% of the time at
    /// 150,000; counted as halted, the speed held at 112,500, where the
    /// decoder shows 5 of the movie's 15 pictures a second (#1889).
    pub polling: f64,
    pub halted: f64,
    /// Bytes a second it wrote to video memory and moved on drives: whether
    /// a program without frames does anything.
    pub output: f64,
    /// The share of that moved on drives.
    pub io: f64,
    /// The frame rate to aim for: the display's refresh rate, or the
    /// user's (`auto_fps`), and no more than the frame rate cap's while
    /// the program presents through it.
    pub refresh: f64,
    /// Emulated seconds a second of the host's time: 1 kept real time,
    /// less fell behind (and dropped what it didn't catch up on).
    pub pace: f64,
    /// Vertical retraces the program let pass unseen while it polled for
    /// them (`Activity::status_read`).
    pub missed: u64,
    /// Vertical retraces that began while the program, having found the
    /// one before, was still at work on its frame
    /// (`Activity::status_read`).
    pub overran: u64,
    /// Frames shown a retrace longer than the program's cadence asks for,
    /// an estimate, and the intervals between page flips that were judged
    /// for it (`Activity::flip_interval`), and the late frames predicted
    /// at each speed of `AHEAD`, and the sums that tell a program that
    /// draws as fast as it can (`Activity::follows`).
    pub late: f64,
    pub paced: u64,
    pub ahead: [f64; AHEAD.len()],
    pub follows: f64,
    pub spread: f64,
}

/// The flips' pacing at one speed, over one measurement or summed over
/// several: the frames shown late, the intervals judged, the late frames
/// predicted at each speed of `AHEAD`, and the sums of
/// `Activity::follows` (`Measurement::late`), and whether the program
/// polled the retrace (`kind`).
#[derive(Clone, Copy, Debug, Default)]
struct Paced {
    speed: u32,
    late: f64,
    paced: u64,
    ahead: [f64; AHEAD.len()],
    follows: f64,
    spread: f64,
    polls: bool,
}

/// The kind of play a measurement with flips is: 1 where the program
/// polls the retrace for some of the time (under `WAITING`), as most DOS
/// games do to flip on it, and 0 where it doesn't poll at all, as
/// Prehistorik 2's level 1, paced by its timer. Steps for evenness are
/// predicted and judged on one kind (`Step::Evened`): a game that plays
/// without polling polls on its death and restart screens, which miss a
/// retrace now and then at any speed (#1757).
fn kind(m: &Measurement) -> usize {
    usize::from(m.polling > 0.0)
}

/// Where the search for the speed is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    /// Nothing measured yet to compare with.
    Start,
    /// The host has less than the least speed for the program's CPU
    /// (`protected_least`), and the program runs at the most the estimate
    /// has read. That leaves nothing to search for until it reads that
    /// least speed, and the search starts then.
    Scarce,
    /// The speed went up from `from`, where the program drew `fps`, and
    /// before that from `below` (a speed and its frame rate), which the
    /// program still drew as fast as it could at.
    Raised { from: u32, fps: f64, below: (u32, f64) },
    /// The last step up gained nothing: the speed stays while it measures
    /// what the frame rate is with all it could want, for the record.
    /// `below` is as in `Raised`. The frame rates measured here so far add
    /// up to `sum`, `seen` of them. A step that ended above the host's
    /// estimate, or that the host falls behind at, doesn't stay: Myth's
    /// 142,000 reads a host of 129,000 at once and 90,000 after that, at
    /// 0.9 of real time with the sound running dry.
    Overshot {
        below: (u32, f64),
        sum: f64,
        seen: u32,
    },
    /// The speed went down from `from`, where the program drew `fps`. The
    /// frame rates measured here so far add up to `sum`, `seen` of them, and
    /// `short` of them were short of what the step has to keep, by more than
    /// a reading can be off (`short_of`).
    Lowered {
        from: u32,
        fps: f64,
        sum: f64,
        seen: u32,
        short: u32,
    },
    /// The speed is found, at which the program drew `fps`; `left`
    /// measurements before trying a little more (`more`) or less. `recent`
    /// is the frame rate since, smoothed (games' frame rates jitter), over
    /// `seen` measurements. A measurement that fell by `DROPPED` is in
    /// neither, and sets `dipped`: the measurements left in which another
    /// one is a heavier scene.
    Hold {
        fps: f64,
        left: u32,
        more: bool,
        recent: f64,
        seen: u32,
        dipped: u32,
    },
    /// A probe up from a hold at `from`, which drew `fps` (`PROBE_STEP`).
    /// The frame rates measured here so far add up to `sum`, `seen` of
    /// them, and `loaded` measurements were left out for a load (`LOADS`).
    Probed {
        from: u32,
        fps: f64,
        sum: f64,
        seen: u32,
        loaded: u32,
    },
    /// A step up from a hold at `from`, which drew `fps`, whose frames were
    /// predicted late (`UNEVEN`) for a `late` share of the intervals pooled
    /// there, to where that share is predicted to come under the line
    /// (`AHEAD`). It holds if the share comes far enough toward that, over
    /// the measurements of the kind it was predicted from (`polls`,
    /// `kind`); those of the other kind wait, for no more than
    /// `HOLD_WINDOWS` in a row (`idle`).
    Evened {
        from: u32,
        fps: f64,
        late: f64,
        polls: bool,
        idle: u32,
    },
}

/// What the pacer dropped behind the wall clock, sorted into lag and
/// stalls (`STALL_RUN`). `AutoSpeed` goes by the lag only.
#[derive(Clone, Debug, Default)]
pub struct Backlog {
    /// What the pacer had dropped at the last frame (`Pacer::lost`), and
    /// of that what was lag and what stalls.
    seen_ns: u64,
    lag_ns: u64,
    stalled_ns: u64,
    /// The speed of the last frame, the frames on time since the last
    /// stall or backlog dropped, and those of them at this speed.
    speed: u32,
    on_time: u32,
    at_speed: u32,
    /// How far behind the longest frame on time left the host: of those at
    /// this speed, and of those before, times the speed's change, which
    /// counts until `STALL_RUN` frames on time at this speed are in.
    usual_ns: u64,
    before_ns: u64,
    /// Late frames in a row that began as a stall does, and what was dropped
    /// since the first of them: a stall if a frame on time ends them within
    /// `STALL_FRAMES`, lag otherwise.
    late: Option<(u32, u64)>,
    /// Whether the last frame was late (`TRY_BEHIND_NS`): what the pacer
    /// drops at the next is its backlog, not the host stopping between
    /// frames on time.
    last_late: bool,
}

/// What a frame showed of lag (`Backlog::frame`): how far the emulated
/// time is behind the wall clock at its end, the late frames that count
/// as lag it adds to those in a row before it (none if it ran on time or
/// may be part of a stall), and what the pacer dropped for lag so far.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lag {
    pub behind_ns: u64,
    pub late: u32,
    pub lost_ns: u64,
}

impl Backlog {
    /// After a frame that ran at `speed`: `behind_ns` is the emulated time
    /// the host is behind the wall clock now, and `lost_ns` what the pacer
    /// dropped so far (`Pacer::lost`). What late frames that may yet turn
    /// out a stall dropped counts as lag once they don't.
    pub fn frame(&mut self, behind_ns: u64, lost_ns: u64, speed: u32) -> Lag {
        let dropped = lost_ns.saturating_sub(self.seen_ns);
        self.seen_ns = lost_ns;
        // At another speed, the frames on time before cost what they did
        // times the speed's change, until frames on time at it say what
        // they cost: a step up past what the host keeps up with makes
        // frames longer by about the step, and a stall far more. A step up
        // that a load or a host hitch falls in goes on.
        if speed != self.speed {
            if self.speed > 0 {
                let usual = self.usual().max(STALL_LEAST_NS);
                self.before_ns = (usual as f64 * speed as f64 / self.speed as f64) as u64;
            }
            self.speed = speed;
            self.at_speed = 0;
            self.usual_ns = 0;
        }
        let late = behind_ns >= TRY_BEHIND_NS;
        // After a run on time, far longer than the frames of it.
        let (run, most) = (self.on_time >= STALL_RUN, self.usual().max(STALL_LEAST_NS));
        let stalled = |ns: u64| run && ns >= most * STALL_COST;
        let mut counted = 0;
        match self.late.take() {
            Some((frames, ns)) if !late => self.stall(frames, ns + dropped),
            Some((frames, ns)) if frames < STALL_FRAMES => {
                self.late = Some((frames + 1, ns + dropped));
            }
            Some((frames, ns)) => {
                self.lag_ns += ns + dropped;
                counted = frames + 1;
            }
            None if late && stalled(behind_ns) => self.late = Some((1, dropped)),
            // The host stopped between two frames on time.
            None if !late && !self.last_late && dropped > 0 && stalled(dropped) => {
                self.stall(0, dropped)
            }
            None => {
                self.lag_ns += dropped;
                counted = u32::from(late);
            }
        }
        // A late frame after one on time that drops nothing and opened no
        // stall neither ends a run on time nor counts in it: Magic &
        // Mayhem's loads come after one of 30 ms now and then. One whose
        // backlog the pacer drops, or a second in a row, is the host
        // behind, and ends it.
        let lone = !self.last_late && behind_ns <= MAX_LAG_NS;
        self.last_late = late;
        if self.late.is_some() || dropped > 0 || (late && !lone) {
            self.on_time = 0;
        } else if !late {
            self.on_time += 1;
            self.at_speed += 1;
            self.usual_ns = self.usual_ns.max(behind_ns);
        }
        Lag {
            behind_ns,
            late: counted,
            lost_ns: self.lag_ns,
        }
    }

    /// How far behind a frame on time leaves the host at this speed.
    fn usual(&self) -> u64 {
        if self.at_speed >= STALL_RUN {
            self.usual_ns
        } else {
            self.usual_ns.max(self.before_ns)
        }
    }

    /// `ns` dropped by late frames that ran on time before and after.
    fn stall(&mut self, frames: u32, ns: u64) {
        self.stalled_ns += ns;
        if trace() && ns > 0 {
            eprintln!(
                "[auto] stall: {:.1}ms dropped over {} late frames, {:.1}ms in all",
                ns as f64 / 1e6,
                frames,
                self.stalled_ns as f64 / 1e6
            );
        }
    }

    /// The machine jumped (a save state loaded) or ran ahead of the wall
    /// clock (fast forward): frames before say nothing of those after.
    pub fn start_over(&mut self) {
        *self = Backlog {
            seen_ns: self.seen_ns,
            lag_ns: self.lag_ns,
            stalled_ns: self.stalled_ns,
            ..Backlog::default()
        };
    }

    /// What the pacer dropped for lag so far.
    pub fn lag_ns(&self) -> u64 {
        self.lag_ns
    }

    /// What stalls dropped so far.
    pub fn stalled_ns(&self) -> u64 {
        self.stalled_ns
    }
}

/// The frames of the measurement going on, as `AutoSpeed::falling_behind`
/// sees them, which tell a stall in it from lag (`STALL_RUN`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Frames {
    /// The frames, and of them those late (`TRY_BEHIND_NS`).
    count: u32,
    late: u32,
    /// The lag the pacer dropped after late frames far longer than those
    /// on time before them (`Frames::stalled`).
    late_lag_ns: u64,
    /// How far behind the frames on time left the host, in all.
    on_time_ns: u64,
    /// While the last frame was late, how far behind the least of the late
    /// frames in a row up to it left the host: what the pacer drops at the
    /// next frame is their backlog.
    run_least: Option<u64>,
    /// How far behind the frames on time of the measurement before left
    /// the host on average, which judges late frames until this one has
    /// frames on time of its own (`Frames::start`).
    usual_before: Option<u64>,
    /// What the pacer had dropped for lag at the last frame (`Lag`).
    lost_ns: u64,
}

impl Frames {
    /// A frame that showed `lag`.
    fn frame(&mut self, lag: Lag) {
        let dropped = lag.lost_ns.saturating_sub(self.lost_ns);
        self.lost_ns = lag.lost_ns;
        if self.run_least.is_some_and(|least| self.stalled(least)) {
            self.late_lag_ns += dropped;
        }
        self.count += 1;
        if lag.behind_ns >= TRY_BEHIND_NS {
            self.late_frame(lag.behind_ns);
        } else {
            self.on_time_ns += lag.behind_ns;
            self.run_least = None;
        }
    }

    fn late_frame(&mut self, behind_ns: u64) {
        self.late += 1;
        self.run_least = Some(
            self.run_least
                .map_or(behind_ns, |least| least.min(behind_ns)),
        );
    }

    /// How far behind the frames on time so far left the host on average:
    /// this measurement's, or before it has any, the one's before.
    fn usual(&self) -> Option<u64> {
        match self.count - self.late {
            0 => self.usual_before,
            on_time => Some(self.on_time_ns / on_time as u64),
        }
    }

    /// Whether late frames that left the host `least_ns` behind at the
    /// least are a stall: `STALL_COST` times as far behind as the frames
    /// on time before them are on average (`Frames::usual`), and at least
    /// `MAX_LAG`.
    fn stalled(&self, least_ns: u64) -> bool {
        self.usual()
            .is_some_and(|usual| least_ns >= usual.max(STALL_LEAST_NS) * STALL_COST)
    }

    /// The lag of the stalls in the measurement, which its pace leaves
    /// out (`STALL_RUN`): none where as many frames are late as on time.
    fn stall_ns(&self) -> u64 {
        if self.late >= self.count - self.late {
            return 0;
        }
        self.late_lag_ns
    }

    /// A new measurement starts. The last frames' backlog, if they were
    /// late, is dropped in it, and counts there, judged by the frames on
    /// time before them: the new measurement has none yet. Grom's loads
    /// (#783) stall every third frame, so a measurement ends on one about
    /// as often, and judged by the new measurement alone that stall would
    /// count as lag.
    fn start(&mut self) {
        let run = self.run_least;
        *self = Frames {
            lost_ns: self.lost_ns,
            usual_before: self.usual(),
            ..Frames::default()
        };
        if let Some(least) = run {
            self.count = 1;
            self.late_frame(least);
        }
    }
}

/// The last run of backlogs that the pacer dropped for lag in the
/// measurement going on, and what the host ran in it (`LOST_NS`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Losses {
    /// Which measurement: its mark's `lost_at`.
    of: u64,
    /// The lag in it so far, and the emulated time of the last of it.
    lost_ns: u64,
    at: Option<u64>,
    /// When the run's first backlog showed, the instructions run by then
    /// and what it lost, and from there on the emulated time that ran and
    /// what was dropped.
    from_ns: u64,
    from_count: u64,
    first_ns: u64,
    ran_ns: u64,
    dropped_ns: u64,
}

impl Losses {
    /// The measurement whose mark's `lost_at` is `of` has lost `lost_ns` by
    /// `now_ns`, with the clock's `count` (halts and charges included). The
    /// instructions the host ran a ms of its own time since the run's first
    /// backlog, at a frame that shows another, once the run has lost
    /// `LOST_NS` and taken `LOST_OVER_NS`. Batches slowed for the sound
    /// (`Held`) ran fewer than the speed says, which the time alone doesn't
    /// show, and fewer than the host could. The time before the first says
    /// nothing of a scene that has just become heavier. A backlog more than
    /// `WINDOW_NS` after the last starts another run: hitches that far
    /// apart are no heavier scene, and what they lose over a measurement is
    /// for its end to judge.
    fn ran(&mut self, of: u64, now_ns: u64, count: u64, lost_ns: u64) -> Option<f64> {
        if self.of != of {
            *self = Losses {
                of,
                ..Losses::default()
            };
        }
        let dropped = lost_ns.saturating_sub(self.lost_ns);
        if dropped == 0 {
            return None;
        }
        self.lost_ns = lost_ns;
        let last = self.at.replace(now_ns);
        let ran = last.map(|last| now_ns.saturating_sub(last));
        let Some(ran) = ran.filter(|&ran| ran <= WINDOW_NS) else {
            (self.from_ns, self.from_count, self.first_ns) = (now_ns, count, dropped);
            (self.ran_ns, self.dropped_ns) = (0, 0);
            return None;
        };
        self.ran_ns += ran;
        self.dropped_ns += dropped;
        let took = self.ran_ns + self.dropped_ns;
        let enough = self.first_ns + self.dropped_ns >= LOST_NS && took >= LOST_OVER_NS;
        let counts = count.saturating_sub(self.from_count);
        enough.then(|| counts as f64 * 1e6 / took as f64)
    }
}

/// The most the speed goes to since the host fell behind (`KEPT_UP`).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Limit {
    most: u32,
    /// Windows the host has yet to keep up for before the limit is tried.
    left: u32,
    /// Where the search goes back to when the limit ends whole: the
    /// highest speed of this limit's falls that came after a measurement
    /// with frames that kept up at that speed or more. None where none
    /// did (a step up that was never kept), as the speed it holds then is
    /// what the host had.
    back: Option<u32>,
}

/// What the play in a range found of the host (`AutoSpeed::play_limits`).
#[derive(Clone, Copy, Debug)]
struct PlayLimits {
    lagged: Option<Limit>,
    fell_at: Option<u32>,
    lag_wait: u32,
    tried: Option<(u32, Option<u32>)>,
    slow_host: Option<u32>,
}

/// Play that falls behind at a range's minimum.
#[derive(Clone, Copy, Debug, Default)]
struct PlayBehind {
    /// The windows behind, less those that weren't: none are left once a
    /// heavy scene is over for as long as it lasted.
    left: u32,
    /// All the windows behind since then, and the sum of the shares of real
    /// time that they ran at.
    behind: u32,
    pace: f64,
    /// Those of them that showed pictures, and the sum of how many they
    /// showed a second of real time.
    counted: u32,
    pictures: f64,
    /// Those of them with a frame rate for the search to go by. Without one,
    /// plain `auto` runs a real-mode program at 3000, whatever the host has.
    framed: u32,
}

impl PlayBehind {
    /// Count the `n` windows behind that `m` measured.
    fn add(&mut self, n: u32, m: &Measurement) {
        self.left += n;
        self.behind += n;
        self.pace += n as f64 * m.pace;
        if m.fps.is_some() {
            self.framed += n;
        }
        if m.shown > 0.0 {
            self.counted += n;
            self.pictures += n as f64 * m.shown * m.pace;
        }
    }

    /// Take `n` windows that weren't behind off the count, and forget the
    /// play behind with the last of them.
    fn take_off(&mut self, n: u32) {
        self.left = self.left.saturating_sub(n);
        if self.left == 0 {
            *self = Self::default();
        }
    }
}

/// The real time that a measurement of `n` windows at `pace` took. It lasts
/// `WINDOW_NS` of the game's time a window, but under `FAR_BEHIND` it ends
/// once it has lost `WINDOW_NS` of real time (`AutoSpeed::update`): after
/// 0.7 s at 0.3.
fn real_seconds(n: u32, pace: f64) -> f64 {
    n as f64 * (WINDOW_NS as f64 / 1e9) / pace.max(1.0 - pace)
}

/// What the warning at a range's minimum goes by (`watch_minimum`).
#[derive(Clone, Debug, Default)]
struct Short {
    /// The play behind that reads too little to be a film or a load.
    sure: PlayBehind,
    /// That, and the play behind that reads as they do (`READING`), for as
    /// long as the player plays.
    all: PlayBehind,
    /// What the last windows read, over `FILM` of them: how many each entry
    /// has, and their bytes a second times that.
    reads: VecDeque<(u32, f64)>,
}

/// Finds the speed for `CpuSpeed::Auto`.
#[derive(Clone, Debug)]
pub struct AutoSpeed {
    /// The speed of real-mode programs without frames to go by, and the
    /// least there is.
    base: u32,
    /// The frame rate to aim for in place of the display's refresh rate
    /// (`auto_fps`).
    target_fps: Option<u32>,
    mark: Option<Mark>,
    /// The first frame of the measurement going on, which an early end
    /// measures from (see `WINDOW_NS`).
    first_frame: Option<FirstFrame>,
    /// No measurement starts before this emulated time.
    settle_until: u64,
    /// Since the last change of speed: the frame rates measured that
    /// didn't agree yet, and how many.
    unsettled: Option<(f64, u32)>,
    /// Where the measurements that didn't settle began, which the one that
    /// settles counts its windows from (`windows`).
    unsettled_from: Option<u64>,
    /// The last measurement decided nothing for its slowed batches
    /// (`SLOWED`).
    left_out: bool,
    step: Step,
    /// What steps down keep to. A heavier scene while holding (`DROPPED`)
    /// and a new search clear it. Only measurements the host kept up in set
    /// it; falling behind leaves it, for when the host can run that speed
    /// again.
    held: Option<Record>,
    /// Steps down that lost frames since the search started, up to
    /// `MOST_BACKOFFS`.
    backoffs: u32,
    /// The least speed steps down go to, since a speed under it lost frames,
    /// and the measurements before it lapses (`FLOOR_WINDOWS`).
    floor: Option<(u32, u32)>,
    /// A fall by `DROPPED` ended a step down to this speed: the measurements
    /// that have to stay short for it to count as lost (`LASTS`).
    fell: Option<(u32, u32)>,
    /// The least speed that drew the record in this scene.
    least_held: Option<u32>,
    /// Measurements of holding before the next probe up (`PROBE_STEP`),
    /// and the probes missed in this scene, up to `MOST_PROBE_BACKOFFS`.
    probe_wait: u32,
    probe_misses: u32,
    /// Where the search stopped is in doubt, and a probe may try more
    /// (`PROBE_STEP`). Set where the step up that stopped it drew fewer
    /// frames than the speed below it by more than `SAME` and the search
    /// couldn't go on at once: in one scene more speed draws as many frames
    /// or more, so the scene changed under the step, and the knee reckoned
    /// from the two says nothing. Set too
    /// where the limits from a host that fell behind end (`far_more`): the
    /// search held under them, short of what the host has now. Cleared by
    /// a new search and by a heavier scene, which searches again.
    unsure: bool,
    /// The last measurement moved `LOADS` on its drives.
    loaded: bool,
    /// Since the host last fell behind (`KEPT_UP`): the limit on the
    /// speed until it is tried; the pace, smoothed; and whether the last
    /// measurement fell behind.
    lagged: Option<Limit>,
    pace: f64,
    behind: bool,
    /// The windows a limit waits before it is tried (`RETEST` to
    /// `LAGGED_WINDOWS`, or `RANGE_LAGGED_WINDOWS`, see `KEPT_UP`).
    lag_wait: u32,
    /// A trial under judgement: the speed it tried (the limit raised, or
    /// the speed gone back to), and the limit's `back`. A fall at that
    /// speed or under it before `AGAIN_WINDOWS` at it pass fails it, and in
    /// a range also a step past it.
    tried: Option<(u32, Option<u32>)>,
    /// The least speed a trial failed at, until one holds there. Only
    /// trials under the CPU model's least speed go by it (`HALVED`). And
    /// whether the last of those went halfway to it.
    failed_at: Option<u32>,
    halfway: bool,
    /// What held before that trial in play, which a range goes back to: the
    /// limit, or the speed that the game went back to when one ended.
    tried_from: u32,
    /// Windows without a fall since the last trial, fall or halving of
    /// `lag_wait`, counted while the speed runs at what a trial under
    /// judgement tried, or no limit is set: a limit held says nothing of
    /// the speeds above it.
    calm: u32,
    /// The speed of the last measurement that kept up and was no fall.
    kept_at: Option<u32>,
    /// The windows the measurement being decided spans (`WINDOW_NS`),
    /// at least one.
    windows: u32,
    /// Those of its last part alone, without what didn't settle before it:
    /// about what the next measurement spans.
    last_windows: u32,
    /// The share of the measurement's counts that were charged
    /// (`CHARGED`).
    charged: f64,
    /// Limits set after none was, trials that ended a limit whole, and
    /// trials that failed, for `/api/stats`.
    limits: u64,
    limit_lifts: u64,
    limit_fails: u64,
    /// A measurement fell behind at this speed without the smoothed pace
    /// saying the host lagged, and the measurements left in which another
    /// one behind there says it does (`AGAIN_WINDOWS`).
    slipped: Option<(u32, u32)>,
    /// While a step up waits for its first measurement, the speed it came
    /// from, which the frames are watched for (`TRY_BEHIND_NS`): the frames
    /// in a row behind by that much, the backlogs dropped since it began
    /// (`TRY_DROPS`), and the emulated time dropped so far. `try_fresh`
    /// until the first frame at the new speed is in: what the pacer dropped
    /// at its start was the frame before's backlog, at the speed before.
    /// The frames on time in a row since it began, up to `STALL_RUN`, which
    /// show the host keeps up with it (`TRY_BEHIND_NS`). `try_late_ns` is
    /// how far behind the frames right before it were at most, if all were
    /// late, until one is on time or has its backlog dropped (`NO_LATER`),
    /// and `recent_ns` how far behind the last frames were, the latest
    /// first. `try_ran` is whether the step ran `TRY_RAN` frames in a row on
    /// time.
    trying: Option<u32>,
    try_behind: u32,
    try_drops: u32,
    try_lost_ns: u64,
    try_fresh: bool,
    try_on_time: u32,
    try_ran: bool,
    try_late_ns: u64,
    recent_ns: [u64; TRY_BEHIND_FRAMES as usize],
    /// The least speed the host fell behind at, by a measurement or a step
    /// up's frames, until it keeps up above it. A step up goes no further
    /// than a step under it at once, and past it by `FINE_STEP`; a faster CPU
    /// model's least speed no further than a step past it. The cap after a
    /// fall (`lagged`) lapses once it reaches the host's estimate, and where
    /// that reads far more than the host runs (Omikron's dialogue, see
    /// `decide`), both went there at once: 45,700 where the host ran 27,000.
    fell_at: Option<u32>,
    /// Which of the last 8 measurements lost retraces the program waited
    /// for, the latest in the lowest bit (`RETRACE_LOSSES`).
    retrace_losses: u8,
    /// The speed of the first retrace lost that didn't recur, since the
    /// last reset or the floor last lapsed: such losses raise the floor no
    /// more than `TWO_STEPS` above it (`lost_retraces_at`).
    sparse_from: Option<u32>,
    /// The measurements in a row since `lagged` and `fell_at` were last set
    /// that kept up while the host's estimate read `FIRST_STEP` times the
    /// cap or more, and where measurements set them, `STALLED` times
    /// `slow_host` or more too. The limits end after `JUDGED` of them: the
    /// host that fell behind was slow for a while, and is no more. A step
    /// up's watch goes by a few frames in a row, which the emulator's own
    /// start makes too: Grom's first seconds had three frames of 27 to 62
    /// ms at 38,500, where a minute later the host runs 250,000, and the
    /// limits held its loading and its menu at 37,000 for minutes, under
    /// the Pentium II's least speed (#783). Seconds of host stalls while
    /// Grom loads set them from its measurements, with the estimate down
    /// to 200,000, and held it at 42,000 where the host ran 500,000 once
    /// they ended. Omikron's dialogue falls behind at a speed the host
    /// keeps up with only just, with its estimate under twice the cap (see
    /// `decide`), and keeps them, and so does a program whose frames fall
    /// behind where the estimate reads far more all along: the host isn't
    /// any faster than when they fell behind.
    far_more: u32,
    /// The least host estimate of the measurements that set `lagged` and
    /// `fell_at`, or None where a step up's watch alone set them.
    slow_host: Option<u32>,
    /// Measurements since the last `reset`, up to `FRESH`: lag in those
    /// sets no limits.
    since_reset: u32,
    /// Measurements behind that set no limits for coming too soon after a
    /// start (`FRESH`), for `/api/stats`.
    fresh_lags: u64,
    /// The frames of the measurement going on.
    frames: Frames,
    /// The backlogs dropped in the measurement going on.
    losses: Losses,
    /// The flips' pacing since the speed was what it is (`UNEVEN`).
    paced: Paced,
    /// The pacing of the measurements of the last `POOLED` intervals of
    /// each `kind`, at whatever speed each ran: the late frames predicted
    /// at more speed. Kept until another program, or a reset.
    pool: VecDeque<Paced>,
    /// Steps for evenness (`Step::Evened`) are over: one missed. Late
    /// frames ask for no more speed until the scene gets heavier, or the
    /// search starts over while no step has gained (`even_at`). One that
    /// gained leaves them open: the pool then holds what the step
    /// measured, and the hold steps again only while it predicts the
    /// speed over the line. A program whose frames are late as often
    /// whatever the speed passes a step on noise now and then, and the
    /// next one it takes misses, or the one after. One for each `kind`.
    even_done: [bool; 2],
    /// The speed a step for evenness that gained went to (`Step::Evened`):
    /// the least speed until a DOS program starts or ends (`set_programs`)
    /// or `reset` (a program enters or leaves protected mode, a state
    /// loads), as far as the host has it (`least`), and no more than draws
    /// the display's frames (`decide`). Steps under it show too few frames
    /// to tell whether they lost evenness, and Prehistorik 2's level 1
    /// starts the search over every half a minute or so (when it polls for
    /// the retrace, or draws nothing for a while), from which the frame
    /// rate alone brought it back to 4000.
    even_at: Option<u32>,
    /// The speed the program's first step for evenness came from, for as
    /// long as `even_at` lasts. No step goes past `AHEAD`'s last times it
    /// (3.5): Prehistorik 2's late frames come in bursts, and steps on
    /// one after another took level 1 from 3500 to 18,000, where 7500
    /// keeps it under the line.
    even_from: Option<u32>,
    /// The program draws as fast as it can: a full pool read so
    /// (`FREE_RUNNING`), and none since read under `PACED_AGAIN`. It takes
    /// no steps for evenness, until then or until a DOS program starts or
    /// ends or `reset`. One pool doesn't tell: where A-10 Tank Killer
    /// draws a still scene, its intervals stray from the cadence as a
    /// timer's would. The least speed steps gave stays while the mark
    /// lasts. One for each `kind`, from its own pool.
    free_running: [bool; 2],
    /// DOS programs started and ended so far (`set_programs`).
    programs: u64,
    /// While a program gets all the host has for its reads and writes, the
    /// speed it had before.
    working: Option<u32>,
    /// `Activity::work_cuts` as last seen.
    work_cuts: u64,
    /// The program gets all the host has. The host estimate is its speed
    /// then, so a frame takes it down with the estimate: a measurement at
    /// an estimate that ran high would leave it behind for half a second
    /// (Expendable's sound runs dry). A speed found by the frame rate has
    /// the pace to go by, and waits for that. Slow frames in a row bring
    /// it down sooner than the estimate does (`Pacer::cap_boost` in
    /// `timer.rs`): the speed has no room above what the host runs.
    flat_out: bool,
    /// While `flat_out`, a speed under the host's estimate that slow
    /// frames in a row put on it (`Pacer::cap_boost` in `timer.rs`), and
    /// the speed goes no higher until the next measurement. That one
    /// decides from the estimate and drops the cap, as it drops
    /// `flat_out`: a stall of the host during one boost leaves nothing
    /// behind for the speed it chooses next.
    boost_cap: Option<f64>,
    /// The bytes it had read and written, and when that last changed; and
    /// the same of the bytes moved on drives.
    output: (u64, u64),
    io: (u64, u64),
    /// When a measurement last found the program moving `WORKING` on its
    /// drives (`STREAM_NS`).
    streamed: Option<u64>,
    /// The last measurement found a real-mode program without frames
    /// moving `WORKING` on its drives, and not waiting for the timer
    /// (`LOADING_HALTED`). It loads once a second one does too:
    /// one alone may be its own program file, read as it started, and a
    /// delay loop timed right after that would be timed at all the host
    /// has.
    loading: bool,
    /// The least speed of a protected-mode program for the CPU model
    /// (`CpuModel::auto_least`), when that is more than `PROTECTED_LEAST`.
    protected_least: u32,
    /// The two speeds of `cycles=auto 10000-60000`: nothing is searched for
    /// then (`in_range`), and `base` is the lower one.
    range: Option<SpeedRange>,
    /// While a load gets all the host has in a range (`in_range`), the
    /// limits of the play before it. They hold no load back, and what the
    /// load finds of the host says nothing of the play after it, which
    /// gets them back (`load_over`).
    play_limits: Option<PlayLimits>,
    /// How long the program played at each speed of the range.
    pub(crate) played: Played,
    /// The play behind at the range's minimum. The player is told of it
    /// once (`runs_badly`), and then None counts no more.
    short: Option<Short>,
    /// The windows of play since the game began, up to `STARTS`, and those
    /// without, up to `NO_PLAY`.
    begun: (u32, u32),
    /// In a range, the pace smoothed over `EVEN_OVER` windows.
    even: f64,
    /// When the last step of a start too fast was, how late the last frame
    /// left the host and when that was, and what each of the last ones added
    /// to how much emulated time, with how much work.
    start_cut: u64,
    /// What the host ran before that step, until it falls behind again or
    /// `start_to` ends it: a range's search goes up to it, also past a lower
    /// estimate.
    start_ran: u32,
    /// The speed that step went to, and the measurements in a row whose
    /// estimate was well over it. After `JUDGED` of them, the estimate has
    /// caught up, and `start_ran` ends.
    start_to: Option<(u32, u32)>,
    start_late: u64,
    start_clock: u64,
    start_adds: VecDeque<(i64, i64, i64)>,
    /// The pictures that the last frame left counted, of every kind.
    pictures: u64,
    /// When the last of them came, and whether that was within
    /// `WORK_DONE_NS`.
    drew_at: Option<u64>,
    drawing: bool,
    /// The mouse's motion at the last frame, whether the player did
    /// something in the machine since the last measurement, and the seconds
    /// of real time since they last did (`PLAYED`). Only kept in a range
    /// until its warning (`watch_minimum`).
    motion: (i32, i32),
    acted: bool,
    idle: f64,
    /// Set once when the game runs badly at the range's minimum.
    pub(crate) runs_badly: Option<RunsBadly>,
    /// The most a real-mode program gets for its frames on the CPU model
    /// (`CpuModel::auto_real_most`), if it has one.
    real_most: Option<u32>,
    /// The most the running program gets whatever it does, if it is an old
    /// one (`REAL_HOST_MOST`).
    old_most: Option<u32>,
    /// How many instructions of 32-bit code the real-mode program has
    /// run (`Cpu::code386`). With `CODE386` or more (`runs_386`) it was
    /// written for a 386 or better, as a protected-mode program was, and
    /// none of the speed-sensitive games of the 1980s that the real-mode
    /// speed is for. It goes no slower than a protected-mode program
    /// (`least`), within its CPU model's most (`real_most`), and without
    /// frames it is treated as a protected-mode program that neither
    /// loads nor idles: it steps down to that least speed, by
    /// `WAITING_STEP` a measurement, instead of going to the real-mode
    /// speed at once. Bugfixed (ACME, 1994) runs in real mode with 32-bit
    /// operands throughout. Its morph part's fade steps by the timer ticks
    /// a frame took, and at the 486's 52,800 one frame in three takes
    /// none: the fade then runs 65,536 empty passes, 185 million
    /// instructions without a frame. At the real-mode speed of 3000 that
    /// took a minute, and the parts after it were cut short to keep up
    /// with the music (#2836). Stepping down, it ends in about 8 s, and
    /// at the lower speed each frame after it takes a tick. Keeping
    /// 52,800 ends each stall in 4 s, but the next one comes a few frames
    /// later.
    code386: u32,
    /// The protected-mode system halted at least `IDLES` of a measurement
    /// since it started: it has an idle loop. Kept until the machine goes
    /// back to real mode (a reboot, the program's end), and in save states
    /// (`Cpu::os_idles`).
    idles: bool,
    /// Whether a program that keeps such a system busy gets all the host
    /// has (`auto_busy_os`).
    busy_os: bool,
    /// A client of the emulator's own DPMI host runs: a DOS program, with
    /// no operating system under it. What halts it is its own waiting (a
    /// game's wait for the timer, which the idle skip skips), not a
    /// system's idle loop, so it neither shows one nor keeps one busy.
    dpmi_client: bool,
}

impl AutoSpeed {
    pub fn new(base: u32, target_fps: Option<u32>) -> Self {
        Self {
            base,
            target_fps,
            mark: None,
            first_frame: None,
            settle_until: 0,
            unsettled: None,
            unsettled_from: None,
            left_out: false,
            step: Step::Start,
            held: None,
            backoffs: 0,
            floor: None,
            fell: None,
            least_held: None,
            probe_wait: 0,
            probe_misses: 0,
            unsure: false,
            loaded: false,
            lagged: None,
            pace: 1.0,
            behind: false,
            lag_wait: RETEST,
            tried: None,
            failed_at: None,
            halfway: false,
            tried_from: 0,
            calm: 0,
            kept_at: None,
            windows: 1,
            last_windows: 1,
            charged: 0.0,
            limits: 0,
            limit_lifts: 0,
            limit_fails: 0,
            slipped: None,
            trying: None,
            try_behind: 0,
            try_drops: 0,
            try_lost_ns: 0,
            try_fresh: false,
            try_on_time: 0,
            try_ran: false,
            try_late_ns: 0,
            recent_ns: [0; TRY_BEHIND_FRAMES as usize],
            fell_at: None,
            retrace_losses: 0,
            sparse_from: None,
            far_more: 0,
            slow_host: None,
            since_reset: 0,
            fresh_lags: 0,
            frames: Frames::default(),
            losses: Losses::default(),
            paced: Paced::default(),
            pool: VecDeque::new(),
            even_done: [false; 2],
            even_at: None,
            even_from: None,
            free_running: [false; 2],
            programs: 0,
            working: None,
            work_cuts: 0,
            flat_out: false,
            boost_cap: None,
            output: (0, 0),
            io: (0, 0),
            streamed: None,
            loading: false,
            protected_least: PROTECTED_LEAST,
            range: None,
            play_limits: None,
            played: Played::default(),
            short: Some(Short::default()),
            begun: (0, 0),
            even: 1.0,
            start_cut: 0,
            start_ran: 0,
            start_to: None,
            start_late: 0,
            start_clock: 0,
            start_adds: VecDeque::new(),
            pictures: 0,
            drew_at: None,
            drawing: false,
            motion: (0, 0),
            acted: false,
            idle: PLAYED,
            runs_badly: None,
            real_most: None,
            old_most: None,
            code386: 0,
            idles: false,
            busy_os: true,
            dpmi_client: false,
        }
    }

    /// The same search with another base and target, keeping what it knows
    /// of the machine (the CPU model's least and most speeds, whether the
    /// system idles), `busy_os` and the counts `/api/stats` shows since
    /// power-on (`fresh_lags`, `limits`, `limit_lifts`, `limit_fails`).
    pub fn with(&self, base: u32, target_fps: Option<u32>) -> Self {
        Self {
            protected_least: self.protected_least,
            real_most: self.real_most,
            old_most: self.old_most,
            code386: self.code386,
            idles: self.idles,
            busy_os: self.busy_os,
            dpmi_client: self.dpmi_client,
            fresh_lags: self.fresh_lags,
            limits: self.limits,
            limit_lifts: self.limit_lifts,
            limit_fails: self.limit_fails,
            ..Self::new(base, target_fps)
        }
    }

    /// Run between `range`'s speeds (`in_range`).
    pub fn set_range(&mut self, range: SpeedRange) {
        self.base = range.minimum();
        self.range = Some(range);
    }

    /// The host held `speed` for the program before. It is a limit like one
    /// from a fall, which rises once the host has kept up for `RESUMED`
    /// windows, so that a quiet start doesn't take the program past what
    /// its scenes need.
    pub fn start_from(&mut self, speed: u32) {
        if self.range.is_some_and(|range| speed < range.ideal()) {
            self.lag_wait = RESUMED;
            self.lagged = Some(Limit {
                most: speed,
                left: RESUMED,
                back: None,
            });
        }
    }

    /// Whether the program gets all the host has, its speed following the
    /// host's estimate down (`flat_out`).
    pub fn flat_out(&self) -> bool {
        self.flat_out
    }

    /// The cap slow frames put on the speed of the program getting all
    /// the host has (`boost_cap`), if they did.
    pub fn boost_cap(&self) -> Option<f64> {
        self.boost_cap.filter(|_| self.flat_out)
    }

    /// Cap the speed of the program getting all the host has at `cap`
    /// until the next measurement; nothing if it doesn't get that.
    pub fn cap_boost(&mut self, cap: f64) {
        if self.flat_out {
            self.boost_cap = Some(cap);
        }
    }

    /// Whether the protected-mode system was seen idling.
    pub fn idles(&self) -> bool {
        self.idles
    }

    /// The system was seen idling before (a save state's, `Cpu::os_idles`),
    /// or not.
    pub fn set_idles(&mut self, idles: bool) {
        self.idles = idles;
    }

    /// Give a program that keeps an idling system busy all the host has
    /// (`auto_busy_os`), or treat it as any other.
    pub fn set_busy_os(&mut self, on: bool) {
        self.busy_os = on;
    }

    /// `programs` DOS programs have started and ended so far. The speed a
    /// step for evenness found (`even_at`) is the program's: the next one,
    /// or the shell, starts without it, as a 1980s game that updates the
    /// screen piecemeal would otherwise run at the speed Prehistorik 2's
    /// level 1 needed instead of the real-mode one.
    pub fn set_programs(&mut self, programs: u64) {
        if programs != self.programs {
            self.programs = programs;
            (self.even_at, self.even_from) = (None, None);
            (self.even_done, self.free_running) = ([false; 2], [false; 2]);
            self.pool.clear();
        }
    }

    /// Whether a client of the emulator's own DPMI host runs (`dpmi_client`).
    pub fn set_dpmi_client(&mut self, on: bool) {
        self.dpmi_client = on;
    }

    /// The least speed of a protected-mode program on this CPU model.
    pub fn set_protected_least(&mut self, least: u32) {
        self.protected_least = least.max(PROTECTED_LEAST);
    }

    /// The most a real-mode program gets for its frames on this CPU model,
    /// or `None` for all the host has.
    pub fn set_real_most(&mut self, most: Option<u32>) {
        self.real_most = most;
    }

    /// The most the running program gets whatever it does
    /// (`REAL_HOST_MOST`), if it is an old one that needs it
    /// (`Cpu::old_program`).
    pub fn set_old_most(&mut self, most: Option<u32>) {
        self.old_most = most;
    }

    /// How many instructions of 32-bit code the real-mode program has run
    /// (`code386`).
    pub fn set_code386(&mut self, count: u32) {
        self.code386 = count;
    }

    /// Whether the real-mode program was written for a 386 (`code386`).
    fn runs_386(&self) -> bool {
        self.code386 >= CODE386
    }

    /// The machine left protected mode: whatever runs next hasn't shown
    /// an idle loop yet.
    pub fn left_protected_mode(&mut self) {
        self.idles = false;
        self.reset();
    }

    pub fn base(&self) -> u32 {
        self.base
    }

    pub fn target_fps(&self) -> Option<u32> {
        self.target_fps
    }

    /// Start over, as for another program, or from a machine that jumped
    /// (a save state loaded).
    pub fn reset(&mut self) {
        self.start_over();
        (self.even_at, self.even_from) = (None, None);
        (self.even_done, self.free_running) = ([false; 2], [false; 2]);
        self.pool.clear();
        self.lagged = None;
        self.lag_wait = RETEST;
        self.tried = None;
        (self.failed_at, self.halfway) = (None, false);
        self.calm = 0;
        self.kept_at = None;
        self.pace = 1.0;
        self.behind = false;
        self.slipped = None;
        self.fell_at = None;
        self.retrace_losses = 0;
        self.sparse_from = None;
        self.far_more = 0;
        self.slow_host = None;
        (self.start_ran, self.start_to) = (0, None);
        self.even = 1.0;
        self.since_reset = 0;
    }

    /// Measurements behind that set no limits because they came right
    /// after a `reset` (`FRESH`).
    pub fn fresh_lags(&self) -> u64 {
        self.fresh_lags
    }

    /// Limits set from falling behind where none was set, limits that a
    /// trial ended whole, and trials that failed (see `KEPT_UP`).
    pub fn limit_counts(&self) -> (u64, u64, u64) {
        (self.limits, self.limit_lifts, self.limit_fails)
    }

    /// While a program gets all the host has for its reads and writes, the
    /// speed it goes back to once they end: the one it had before, or less
    /// if the work found the host short of that, or an old program has
    /// started.
    pub fn work_return(&self) -> Option<u32> {
        let before = self.working?;
        let before = self.lagged.map_or(before, |limit| before.min(limit.most));
        Some(self.old_top().map_or(before, |most| before.min(most)))
    }

    /// The host fell behind at `at`. Where that is no faster than what a
    /// trial under judgement tried, the trial failed, and the next waits
    /// twice as long (see `KEPT_UP`). Whether it failed, and its `back`,
    /// if any. A fall past what it tried says nothing of the trial, which
    /// stays under judgement: a step up past `back` that the search takes
    /// after a limit ended whole, behind while `back` kept up. A range's goes
    /// on to the estimate at once, and a step past the trial is part of it.
    fn trial_failed(&mut self, at: u32) -> (bool, Option<u32>) {
        let (past, longest) = match self.range {
            Some(_) => (FINE_STEP, RANGE_LAGGED_WINDOWS),
            None => (1.01, LAGGED_WINDOWS),
        };
        let Some((most, back)) = self
            .tried
            .filter(|&(most, _)| at as f64 <= most as f64 * past)
        else {
            return (false, None);
        };
        self.tried = None;
        let failed = self.failed_at.map_or(at, |failed| failed.min(at));
        self.failed_at = Some(failed);
        self.lag_wait = (self.lag_wait * 2).min(longest);
        self.limit_fails += 1;
        if trace() {
            eprintln!(
                "[auto] a trial failed at {}: it tried {}, next in {} windows",
                at, most, self.lag_wait
            );
        }
        (true, back)
    }

    /// Measure afresh. How the host kept up stays: it says the same of
    /// what the same program does next.
    pub fn start_over(&mut self) {
        self.load_over();
        self.trying = None;
        (self.try_late_ns, self.recent_ns) = Default::default();
        self.mark = None;
        self.settle_until = 0;
        self.unsettled = None;
        self.left_out = false;
        self.restart_search();
        self.working = None;
        self.flat_out = false;
        self.boost_cap = None;
        self.loading = false;
    }

    /// Pools a measurement's pacing, and lets go of those older than the
    /// last `POOLED` intervals.
    fn pool_paced(&mut self, paced: Paced) {
        let polls = paced.polls;
        self.pool.push_back(paced);
        let mut pooled: u64 = self
            .pool
            .iter()
            .filter(|p| p.polls == polls)
            .map(|p| p.paced)
            .sum();
        while let Some(i) = self.pool.iter().position(|p| p.polls == polls)
            && pooled - self.pool[i].paced >= POOLED
        {
            pooled -= self.pool[i].paced;
            self.pool.remove(i);
        }
        if pooled >= POOLED {
            let kind = usize::from(polls);
            let (runs_free, follows) = self.pool_follows(kind);
            if runs_free {
                self.free_running[kind] = true;
            } else if follows < PACED_AGAIN {
                self.free_running[kind] = false;
            }
        }
    }

    /// The pooled intervals' lag-1 autocorrelation about the cadence
    /// (`Activity::follows`), and whether it is that of a program that
    /// draws as fast as it can (`FREE_RUNNING`).
    fn pool_follows(&self, kind: usize) -> (bool, f64) {
        let (mut follows, mut spread, mut paced) = (0.0, 0.0, 0);
        for p in self.pool.iter().filter(|p| usize::from(p.polls) == kind) {
            (follows, spread, paced) = (follows + p.follows, spread + p.spread, paced + p.paced);
        }
        let r = if spread > 0.0 { follows / spread } else { 0.0 };
        (spread >= STRAYS * paced as f64 && r > FREE_RUNNING, r)
    }

    /// The share of frames shown late that the pooled measurements
    /// (`pool`) predict at `speed`: each of those it is 1 to `AHEAD`'s last
    /// times the speed of. None if those hold fewer than half of `POOLED`
    /// intervals.
    fn pooled_late(&self, speed: f64, kind: usize) -> Option<f64> {
        let (mut late, mut paced) = (0.0, 0);
        for p in self.pool.iter().filter(|p| usize::from(p.polls) == kind) {
            let k = speed / p.speed as f64;
            if !(1.0 - 1e-9..=AHEAD[AHEAD.len() - 1] * (1.0 + 1e-9)).contains(&k) {
                continue;
            }
            // Between the speeds either side of `k`, in the logarithm.
            let mut below = (1.0, p.late);
            for (above, ahead) in AHEAD.into_iter().zip(p.ahead) {
                if k <= above || above == AHEAD[AHEAD.len() - 1] {
                    let t = (k.max(1.0) / below.0).ln() / (above / below.0).ln();
                    late += below.1 + (ahead - below.1) * t.min(1.0);
                    break;
                }
                below = (above, ahead);
            }
            paced += p.paced;
        }
        (paced >= POOLED / 2).then(|| late / paced as f64)
    }

    /// Where a step for evenness from `speed` goes (`Step::Evened`), and
    /// the share of frames predicted late at `speed`, if that is over the
    /// line and a speed of `AHEAD` is predicted under it, no more than
    /// `AHEAD`'s last times the speed of the program's first step came from
    /// (`even_from`).
    fn evened_to(&self, speed: f64, kind: usize) -> Option<(f64, f64)> {
        if self.free_running[kind] || self.pool_follows(kind).0 {
            return None;
        }
        let late = self
            .pooled_late(speed, kind)
            .filter(|&late| late > UNEVEN)?;
        let most = AHEAD[AHEAD.len() - 1];
        let to = AHEAD
            .iter()
            .map(|k| speed * k)
            .find(|&to| {
                self.pooled_late(to, kind)
                    .is_some_and(|late| late <= UNEVEN)
            })
            .filter(|&to| self.even_from.is_none_or(|from| to <= from as f64 * most))?;
        Some((to, late))
    }

    /// Whether a step for evenness to `current`, from a hold whose frames
    /// were predicted late for a `was` share, holds on fewer intervals
    /// than `PACED_FLIPS`, half of them or more: by the test of a step
    /// judged on all of them (`Step::Evened`). Its speed is then the least
    /// for the program (`even_at`).
    fn evened_held(&mut self, current: u32, was: f64) -> bool {
        let p = self.paced;
        let held = p.speed == current
            && p.paced >= PACED_FLIPS / 2
            && p.late / p.paced as f64 <= (was * UNEVEN).sqrt();
        if held {
            self.even_at = Some(current.max(self.even_at.unwrap_or(0)));
        }
        held
    }

    /// The search starts again from the next measurement, forgetting the
    /// frame rate it held, and the pacing measured at the speed. While no
    /// step for evenness has gained (`even_at`), steps for evenness are
    /// open again.
    fn restart_search(&mut self) {
        self.step = Step::Start;
        self.held = None;
        self.backoffs = 0;
        self.floor = None;
        self.fell = None;
        self.least_held = None;
        self.probe_wait = 0;
        self.probe_misses = 0;
        self.unsure = false;
        self.paced = Paced::default();
        if self.even_at.is_none() {
            self.even_done = [false; 2];
        }
    }

    /// `speed` lost frames: raises the floor to `over` times it, no higher
    /// than `top`. Returns the floor, the least speed to hold at now.
    fn lost_frames(&mut self, speed: u32, over: f64, top: u32) -> f64 {
        if self.least_held.is_some_and(|least| speed as f64 > least as f64 * TWO_STEPS) {
            return self.floor.map_or(0, |(floor, _)| floor) as f64;
        }
        self.lost_retraces(speed, over, top)
    }

    /// `speed` let retraces pass that the program waited for
    /// (`Measurement::missed`, `Measurement::overran`) as often as a speed
    /// too low for its frames does (`RETRACE_LOSSES`): `lost_frames`, at
    /// any speed. Those count only where the program's instructions took
    /// the time, which more speed gets back, so no noise sends them up
    /// with the speed, and they stop at the speed that runs the program's
    /// frames in time.
    fn lost_retraces(&mut self, speed: u32, over: f64, top: u32) -> f64 {
        let was = self.floor.map_or(0, |(floor, _)| floor);
        let floor = ((speed as f64 * over) as u32).min(top).max(was);
        self.floor = Some((floor, FLOOR_WINDOWS));
        floor as f64
    }

    /// `speed` lost retraces the program waited for: the floor goes a
    /// `FINE_STEP` above it, at any speed where they `recur`
    /// (`RETRACE_LOSSES`). Losses further apart raise the floor too, as
    /// Prehistorik 2's below 10,000 do, but no more than `TWO_STEPS` above
    /// the speed of the first of them (`sparse_from`). A floor raised for
    /// each without that limit climbs for as long as a program runs whose
    /// losses come at any speed, as Jill of the Jungle's demo's do, since
    /// the speed sits at the floor when the next one comes (#3141). The
    /// first counts only up to `TWO_STEPS` above the least speed held, as
    /// in `lost_frames`: a speed that noise sent up that far would set the
    /// limit, and keep a floor, far above what the program runs at.
    fn lost_retraces_at(&mut self, speed: u32, recur: bool, top: u32) -> f64 {
        if recur {
            return self.lost_retraces(speed, FINE_STEP, top);
        }
        let floor = self.floor.map(|(floor, _)| floor);
        let far = self.least_held.is_some_and(|least| speed as f64 > least as f64 * TWO_STEPS);
        let from = match self.sparse_from {
            Some(from) => from,
            None if far => return floor.unwrap_or(0) as f64,
            None => *self.sparse_from.insert(speed),
        };
        let most = (from as f64 * TWO_STEPS) as u32;
        if speed >= most {
            // Kept, for as long as they go on.
            let floor = floor.unwrap_or(most.min(top));
            self.floor = Some((floor, FLOOR_WINDOWS));
            return floor as f64;
        }
        self.lost_retraces(speed, FINE_STEP, top.min(most))
    }

    /// A measurement's count down of the floor (`FLOOR_WINDOWS`). One that
    /// lapses ends the sparse retrace losses that kept it: those that come
    /// after start their own limit (`sparse_from`), so that a scene's
    /// losses aren't held to the speed of another's minutes before.
    fn count_down_floor(&mut self) {
        match self.floor {
            Some((floor, left)) if left > 1 => self.floor = Some((floor, left - 1)),
            Some(_) => {
                self.floor = None;
                self.sparse_from = None;
            }
            None => {}
        }
    }

    /// The frame rate to keep, for a speed that drew `fps`: the record's, if
    /// that is more.
    fn to_keep(&self, fps: f64) -> f64 {
        self.held.map_or(fps, |r| r.fps.max(fps))
    }

    /// After a frame: once a measurement is complete, the speed it asks
    /// for, if that isn't the one `bus` runs at. `protected` says whether
    /// the program switched to protected mode, `host_max` is as fast as
    /// the host keeps up with, as estimated from its frames, and `lost_ns`
    /// the emulated time the host has dropped behind the wall clock so far
    /// for lag, not stalls (`Backlog::frame`).
    pub fn update(
        &mut self,
        bus: &Bus,
        protected: bool,
        host_max: u32,
        lost_ns: u64,
    ) -> Option<u32> {
        let now = Mark::of(bus, lost_ns);
        if now.output != self.output.0 {
            self.output = (now.output, now.ns);
        }
        if now.io != self.io.0 {
            self.io = (now.io, now.ns);
        }
        let cuts = bus.activity.work_cuts;
        if cuts != self.work_cuts {
            self.work_cuts = cuts;
            if self.working.is_some() {
                // The bus went back to the speed in the middle of the
                // frame (`Bus::end_work_boost`): measure afresh from there.
                if trace() {
                    eprintln!("[auto] work cut short: at {}", bus.clock.cycles_per_ms());
                }
                self.start_over();
                self.settle_until = now.ns + SETTLE_NS;
                return None;
            }
        }
        // Only a load runs outside a range. A speed from before it was set,
        // a state's, or a load's that the program left protected mode in
        // ends with the frame: a measurement would run the first half a
        // second of the game at it, where games time their delay loops.
        if let Some(range) = self.range()
            && self.working.is_none()
        {
            let current = bus.clock.cycles_per_ms();
            if range.clamp(current) != current {
                self.start_over();
                self.settle_until = now.ns + SETTLE_NS;
                let limit = self.lagged.map_or(current, |limit| limit.most);
                return Some(range.clamp(current.min(limit)));
            }
        }
        // A real-mode program's work is on its drives only (see `decide`).
        // In a range too (`in_range`).
        let writes = protected && self.range.is_none();
        let worked = if writes { self.output.1 } else { self.io.1 };
        // A picture tells a game that streams its level as it plays from a
        // load, and ends a range's boost at once: a measurement would run
        // the first half a second of play past the ideal.
        let pictures = now.flips + now.presents + now.bursts + now.copies;
        let drew = std::mem::replace(&mut self.pictures, pictures) != pictures;
        if drew {
            self.drew_at = Some(now.ns);
        }
        // A state loaded can take the clock back to before it.
        self.drawing = self
            .drew_at
            .and_then(|at| now.ns.checked_sub(at))
            .is_some_and(|since| since < WORK_DONE_NS);
        if self.range.is_some() && self.short.is_some() {
            self.watch_player(bus);
        }
        let done = now.ns.saturating_sub(worked) >= WORK_DONE_NS || drew && self.range.is_some();
        let current = bus.clock.cycles_per_ms();
        if let Some(before) = self.work_return().filter(|_| done) {
            return self.work_done(before, now.ns, current);
        }
        // Flat out, the speed follows the estimate down, and slow frames in
        // a row may cap it lower (`boost_cap`). An old program that starts
        // at another's speed may time its delay loops at once, so its limit
        // holds from its first frame, flat out or not.
        let most = self
            .boost_cap()
            .map_or(host_max, |cap| host_max.min(cap as u32));
        let cut = (self.flat_out && current > most)
            .then(|| most.max(self.least(protected, most)))
            .into_iter()
            .chain(self.old_top())
            .min()
            .filter(|&speed| speed < current);
        let Some(mark) = self.mark else {
            if now.ns >= self.settle_until {
                self.mark = Some(now);
                self.unsettled_from = None;
                self.frames.start();
            }
            return cut;
        };
        let ns = now.ns.saturating_sub(mark.ns);
        let (bursts, flips) = (now.bursts - mark.bursts, now.flips - mark.flips);
        // Copies only of protected-mode programs: the speed-sensitive
        // real-mode games of the 1980s draw parts of the screen as they go,
        // and keep the real-mode speed. And only without whole frames: a
        // game that copies its view whole and then draws its gauges at the
        // top and the bottom of the screen draws one frame, not two.
        let copies = if protected { now.copies - mark.copies } else { 0 };
        // A window's pictures count in real mode only while the program
        // moves data on its drives (`WORKING`), where without them it
        // would load, at all the host has: Dune's CD videos are real-mode
        // code. Otherwise its windows, as its copies, may be what a game
        // of the 1980s draws as it goes, and it keeps the real-mode speed.
        // A player that fills a big buffer reads in bursts seconds apart,
        // and a measurement between two may read nothing: the stream goes
        // on for `STREAM_NS` after a measurement that found it. There a
        // copy that redraws a window is one of its pictures too, as
        // Dune's are. In protected mode copies count already, and those
        // that redraw a window stay copies: a game copying what changed
        // (Alien Legacy) draws its own frames, not a movie's.
        let streams = (now.io - mark.io) as f64 * 1e9 >= WORKING * ns as f64
            || self
                .streamed
                .is_some_and(|at| now.ns.saturating_sub(at) <= STREAM_NS);
        let windows = if protected {
            now.windows - mark.windows
        } else if streams {
            now.windows - mark.windows + now.window_copies - mark.window_copies
        } else {
            0
        };
        // What the built-in Windows showed comes before the program's own
        // writes: a frame it draws in video memory out of sight and then
        // blits to the screen would count twice.
        let presents = now.presents - mark.presents;
        // The same picture shown again is no frame, where others came
        // (`Activity::shown_write`). A program that only shows one still
        // picture again and again, as a menu or a pause screen may, keeps
        // its frames: without them it would be a program at work with
        // nothing to show, and get all the host has.
        let shown = if presents > 0 {
            presents
        } else {
            now.repeats - mark.repeats
        };
        // A window's pictures among frames are pictures too, not parts of
        // them: Dune's videos draw 12 pictures a second in their window and
        // redraw the whole screen once every second or two.
        let frames = match (flips, shown, bursts) {
            (0, 0, 0) => copies + windows,
            (0, 0, bursts) => bursts.max(windows),
            (0, shown, _) => shown,
            (flips, _, _) => flips,
        };
        if frames > 0 && self.first_frame.is_none_or(|first| first.of != mark.ns) {
            self.first_frame = Some(FirstFrame {
                of: mark.ns,
                at: now,
                frames,
                stall_ns: self.frames.late_lag_ns,
            });
        }
        // The window counts emulated time, which a host far behind runs at
        // a fraction of the wall clock's pace: at a tenth, a window of
        // `LONG_WINDOW_NS` takes 20 wall seconds, all of them at that
        // speed. Once the lag dropped since the mark adds up to
        // `WINDOW_NS` at under `FAR_BEHIND` of real time, the host has
        // been behind for at least that long on the wall clock, and the
        // measurement ends there, settled or not. Shadow of the Horned
        // Rat goes from a debriefing raised to about 500,000, as it halts
        // nearly all the time, to a wait loop of service calls the host
        // runs at 45,000, and ran at a ninth of real time for the 15 s
        // the window took. A host less far behind, as with stalls counted
        // as lag while a game loads (#783), keeps the whole window.
        let dropped = now.lost_ns.saturating_sub(mark.lost_ns);
        if protected && let Some(next) = self.losing(current, &mark, &now, dropped, host_max) {
            return Some(next);
        }
        let behind = dropped >= WINDOW_NS && (ns as f64) < (ns + dropped) as f64 * FAR_BEHIND;
        let waits = ns < WINDOW_NS || (frames > 0 && frames < ENOUGH_FRAMES && ns < LONG_WINDOW_NS);
        let first = self.first_frame.filter(|first| first.of == mark.ns);
        // Only the search's first measurement ends early, so the others
        // don't weigh it at each frame.
        let start = matches!(self.step, Step::Start);
        let early = match first {
            Some(first) if start && !behind && waits && ns >= WINDOW_NS => {
                let most = self
                    .lagged
                    .map_or(host_max, |limit| limit.most.min(host_max));
                let room = current < most.max(self.least(protected, host_max));
                let (halted, io) = now.since(&first.at);
                let busy = self.busy(protected, halted, io);
                let after = frames.saturating_sub(first.frames);
                let refresh = self.refresh(bus, now.ns);
                self.early_rate(now.ns, first.at.ns, after, refresh, room, busy)
            }
            _ => None,
        };
        if !behind && waits && early.is_none() {
            return cut;
        }
        // Slowed batches ran much of it (`SLOWED`): the next measurement
        // starts here, and a step up stays watched until one is in.
        let slowed = now.slowed_ns.saturating_sub(mark.slowed_ns);
        let kept_up = ns as f64 >= (ns + dropped) as f64 * KEPT_UP;
        let slowed_much = slowed as f64 > ns as f64 * SLOWED;
        self.left_out = slowed_much && kept_up && !self.left_out;
        if self.left_out {
            // Still a load for the measurement after it: the host's
            // estimate is low from it (see `have` in `search`).
            self.loaded = now.since(&mark).1 >= LOADS;
            if trace() {
                eprintln!(
                    "[auto] no measurement: {:.1}ms of {:.1}ms lost in slowed batches",
                    slowed as f64 / 1e6,
                    ns as f64 / 1e6
                );
            }
            self.mark = Some(now);
            self.unsettled_from = None;
            self.frames.start();
            return cut;
        }
        self.mark = Some(now);
        // Frames counted from here are the next measurement's, unless this
        // one isn't settled: then both go together.
        let window = self.frames;
        self.frames.start();
        // An early end measures from its first frame (see `WINDOW_NS`).
        let (mark, ns, stall_before) = match (early, first) {
            (Some(_), Some(first)) => {
                (first.at, now.ns.saturating_sub(first.at.ns), first.stall_ns)
            }
            _ => (mark, ns, 0),
        };
        let refresh = self.refresh(bus, now.ns);
        let seconds = ns as f64 / 1e9;
        let (halted, io) = now.since(&mark);
        let polls = (now.polls - mark.polls) as f64 / seconds;
        let status = (now.status_reads - mark.status_reads) as f64 * STATUS_READ_NS / ns as f64;
        // An early end's rate counts alone (see `WINDOW_NS`).
        let mut fps = early.or((frames > 0).then(|| frames as f64 / seconds));
        if let (Some(rate), Some((before, tries)), None) = (fps, self.unsettled, early) {
            let settled = behind || (rate / before - 1.0).abs() <= AGREE || tries + 1 >= TRIES;
            if !settled {
                self.unsettled = Some((rate, tries + 1));
                self.unsettled_from.get_or_insert(mark.ns);
                // What this measurement dropped counts in the next, over
                // the time of both.
                self.mark = Some(Mark {
                    lost_ns: mark.lost_ns,
                    lost_at: mark.lost_at,
                    ..now
                });
                self.frames = window;
                return cut;
            }
            // The first measurement after a change has nothing before it
            // (NaN) and settles alone only when it ended far behind.
            fps = Some(if before.is_nan() {
                rate
            } else {
                (rate + before) / 2.0
            });
        }
        self.unsettled = None;
        // The windows of emulated time it spans, with those that didn't
        // settle before it, which a limit's wait counts (see `KEPT_UP`): 1
        // at 30 frames a second or more, 3 at 12, 4 at `LONG_WINDOW_NS`.
        let from = self.unsettled_from.take().unwrap_or(mark.ns);
        let spans = now.ns.saturating_sub(from) as f64 / WINDOW_NS as f64;
        self.windows = (spans.round() as u32).max(1);
        let last = now.ns.saturating_sub(mark.ns) as f64 / WINDOW_NS as f64;
        self.last_windows = (last.round() as u32).max(1);
        let counts = now.icount.saturating_sub(mark.icount).max(1);
        self.charged = now.charged.saturating_sub(mark.charged) as f64 / counts as f64;
        let paced = now.ns.saturating_sub(mark.lost_at);
        let lost = now.lost_ns.saturating_sub(mark.lost_ns);
        // Only well under what the host has (`STALLED`): Omikron's dialogue,
        // at a speed the host keeps up with only just, has a frame of 80 ms
        // among frames on time in one measurement in eight, which is lag.
        let far_under = bus.clock.cycles_per_ms() as f64 * STALLED < host_max as f64;
        // An early end's lag is that since its first frame, and so are the
        // stalls it leaves out: a stall at the end of a load before that
        // frame would otherwise hide the lag after it.
        let stall = if far_under {
            window.stall_ns().saturating_sub(stall_before).min(lost)
        } else {
            0
        };
        if trace() && stall > 0 {
            eprintln!(
                "[auto] stall in the measurement: {:.1}ms of {:.1}ms dropped, {} late of {} frames",
                stall as f64 / 1e6,
                lost as f64 / 1e6,
                window.late,
                window.count
            );
        }
        let measured = Measurement {
            fps,
            shown: now.drawn.saturating_sub(mark.drawn) as f64 / seconds,
            polling: if polls > POLLS_PER_SECOND { status.max(0.5) } else { status },
            halted,
            output: (now.output - mark.output) as f64 / seconds,
            io,
            refresh,
            pace: paced as f64 / (paced + lost - stall) as f64,
            missed: now.missed - mark.missed,
            overran: now.overran - mark.overran,
            late: now.late - mark.late,
            paced: now.paced - mark.paced,
            ahead: std::array::from_fn(|i| now.ahead[i] - mark.ahead[i]),
            follows: now.follows - mark.follows,
            spread: now.spread - mark.spread,
        };
        if io >= WORKING {
            self.streamed = Some(now.ns);
        }
        // The step up's first measurement is in: the frames kept up with it.
        self.trying = None;
        let working = self.working.take();
        let next = self.decide(current, &measured, protected, host_max);
        // A measurement without frames that `decide` didn't find at work
        // ends the work, though the program still writes a little to video
        // memory, which keeps `done` from coming: Millennia's intro player
        // reads the next stretch of its video from the CD every 6 seconds
        // and writes a few hundred bytes a second in between. Going on
        // from all the host has, it took 11 measurements to step down. One
        // that keeps an idling system busy (`flat_out` without `working`)
        // is at work too, and keeps all the host has.
        let over = working.is_some()
            && self.working.is_none()
            && !self.flat_out
            && measured.fps.is_none();
        // A movie that plays in a window after the load before it ends the
        // work too, though it streams on: the speed goes back to what it
        // was and searches from there, by the movie's pictures. Held where
        // the load left it, all the host has, the search would take a
        // minute or more to come down a step at a time, while the movie
        // paces itself and needs a fraction of it: Ascendancy's intro plays
        // its 12 pictures a second at 1.6 million instructions per ms and
        // at 22,000. Only for a window's pictures: a game's own frames
        // after its load are left as they were (#1223). Under the built-in
        // Windows, the presents are the frames, and a movie shown in a
        // small window is most of them (#529). The same picture shown
        // again (`repeats`) is no movie's.
        let shown_windows = now.shown_windows - mark.shown_windows;
        let movie = working.is_some()
            && measured.fps.is_some()
            && flips == 0
            && if shown == 0 {
                windows > bursts
            } else {
                shown_windows > shown - shown_windows
            };
        if self.working.is_some() || over || movie {
            self.working = working.or(self.working);
        }
        if trace() {
            let longest = bus.host_frames.longest_since(mark.ns);
            let longest = longest.map_or("none".to_string(), |time| {
                format!("{:.1}ms", time.as_secs_f64() * 1e3)
            });
            eprintln!(
                "[auto] {} -> {} (host {}): {:?} {:?} floor={:?} fell={:?} idles={} \
                 code386={} longest_frame={} windows={} limit={:?} wait={} spans={}",
                current,
                next,
                host_max,
                measured,
                self.step,
                self.floor,
                self.fell,
                self.idles,
                self.code386,
                longest,
                windows,
                self.lagged,
                self.lag_wait,
                self.windows
            );
            if movie {
                eprintln!("[auto] a movie in a window after the work");
            }
        }
        // The reads and writes the measurement found ended before it did:
        // going to all the host has for them would only last until the
        // next frame, and time a delay loop that starts after loading at
        // that speed.
        if let Some(before) = self.work_return().filter(|_| done || over || movie) {
            return self.work_done(before, now.ns, current);
        }
        if next == current {
            return None;
        }
        self.mark = None;
        let lowered = matches!(self.step, Step::Lowered { .. });
        self.settle_until = now.ns + if lowered { SETTLE_DOWN_NS } else { SETTLE_NS };
        self.unsettled = Some((f64::NAN, 0));
        // A step up is watched until its first measurement is in, unless
        // it gives the program all the host has, which it may fall behind
        // with.
        if next > current && !self.flat_out {
            self.watch_step(current);
        }
        Some(next)
    }

    /// The frame rate the search aims for: the display's refresh rate, or
    /// `auto_fps` in its place, and no more than the frame rate cap's while
    /// the program presents through it, as a display shows no more than its
    /// refresh rate: more speed only adds to the time its frames are held.
    fn refresh(&self, bus: &Bus, now_ns: u64) -> f64 {
        let refresh = match self.target_fps {
            Some(fps) => fps as f64,
            None => bus.peek_refresh_timing().hz(),
        };
        match bus.frame_cap.get().refresh_timing(now_ns) {
            Some(cap) => refresh.min(cap.hz()),
            None => refresh,
        }
    }

    /// A protected-mode program keeps a system seen idling from halting
    /// (`BUSY`), and doesn't load (`LOADS`): it has no time to spare, and its
    /// frames follow the speed (`FIRST_STEP`).
    fn busy(&self, protected: bool, halted: f64, io: f64) -> bool {
        protected && self.idles && self.busy_os && !self.dpmi_client && halted < BUSY && io < LOADS
    }

    /// The frame rate that ends the search's first measurement early, if
    /// the `after` frames that came after its first one, at `first_ns`,
    /// already decide its step (see `WINDOW_NS`): with `room` above the
    /// speed, no reads on the drives for `WORK_DONE_NS` up to `now_ns`, and
    /// `EARLY_FRAMES` of them. With a frame more, they are short of
    /// `refresh` by `FIRST_STEP`, or of `AT_REFRESH` of it for a `busy`
    /// program.
    fn early_rate(
        &self,
        now_ns: u64,
        first_ns: u64,
        after: u64,
        refresh: f64,
        room: bool,
        busy: bool,
    ) -> Option<f64> {
        let seconds = now_ns.saturating_sub(first_ns) as f64 / 1e9;
        let most = (after + 1) as f64 / seconds;
        let known = room
            && after >= EARLY_FRAMES
            && now_ns.saturating_sub(self.io.1) >= WORK_DONE_NS
            && (most * FIRST_STEP <= refresh || (busy && most < refresh * AT_REFRESH));
        known.then(|| after as f64 / seconds)
    }

    /// Watch the frames of a new step up from `from`, whose late frames
    /// may go on from before it (`NO_LATER`).
    fn watch_step(&mut self, from: u32) {
        self.watch(from);
        if self.recent_ns.iter().all(as_late) {
            self.try_late_ns = self.recent_ns.into_iter().max().unwrap_or(0);
        }
    }

    /// Watch the frames of a step up from `from`, counting none of those
    /// before it: they ran at the speed before.
    fn watch(&mut self, from: u32) {
        self.trying = Some(from);
        self.try_behind = 0;
        self.try_drops = 0;
        self.try_fresh = true;
        self.try_on_time = 0;
        self.try_ran = false;
    }

    /// A probe up (`PROBE_STEP`) gained too little, or fell behind: the
    /// next waits twice as long as this one did, up to
    /// `MOST_PROBE_BACKOFFS` times.
    fn probe_missed(&mut self) {
        self.probe_wait = HOLD_WINDOWS << self.probe_misses;
        self.probe_misses = (self.probe_misses + 1).min(MOST_PROBE_BACKOFFS);
    }

    /// The host fell behind at `speed` (`fell_at`).
    fn fell_behind_at(&mut self, speed: u32) {
        self.fell_at = Some(self.fell_at.map_or(speed, |at| at.min(speed)));
    }

    /// A measurement of play in a range: a host that goes on losing a little
    /// time gets a limit under its speed (`RANGE_ON_TIME`). One that `lagged`
    /// has got its own.
    fn lose_slowly(&mut self, current: u32, m: &Measurement, lagged: bool, host_max: u32) {
        let keeps = (1.0 - 1.0 / EVEN_OVER).powi(self.windows as i32);
        let even = self.even * keeps + m.pace * (1.0 - keeps);
        self.even = if lagged { 1.0 } else { even };
        let least = self.least(true, 0);
        if lagged || m.pace >= RANGE_ON_TIME || even >= RANGE_ON_TIME || current <= least {
            return;
        }
        // One measurement has the loss of several seconds in it, so a
        // smoothed pace says what the host ran: the shorter one where it is
        // lower, as with a loss in each measurement.
        let ran = current as f64 * even.min(self.pace);
        let mut most = (ran * KEPT_UP) as u32;
        self.fell_behind_at(current);
        // What held before a trial does after it.
        if self.trial_failed(current).0 {
            most = most.min(self.tried_from);
        }
        let most = most.max(least);
        self.lag_wait = self.lag_wait.max(SLOW_WINDOWS);
        self.limits += u64::from(self.lagged.is_none());
        self.lagged = Some(Limit {
            most,
            left: self.lag_wait,
            back: Some(current),
        });
        self.calm = 0;
        self.far_more = 0;
        self.slow_host = Some(self.slow_host.map_or(host_max, |h| h.min(host_max)));
        (self.start_ran, self.start_to) = (0, None);
        self.even = 1.0;
        if trace() {
            eprintln!("[auto] {current} loses {:.1} %: {most}", (1.0 - even) * 100.0);
        }
    }

    /// Whether the game is at its start: `STARTS` of play haven't gone by,
    /// nor the time after which there won't be any.
    fn starts(&self) -> bool {
        self.begun.0 < STARTS && self.begun.1 < NO_PLAY
    }

    /// After a frame that ran, before `update`: at the start of a game in a
    /// range, a host that is `MAX_LAG` behind goes down at once, to what it
    /// just ran less a margin. By steps, each after a measurement behind,
    /// Doom's first scene lost up to 0.6 s on a handheld. The estimate reads
    /// too low right after a load, so it goes no lower than half, and from
    /// there up again as after any fall.
    /// `late_ns` is how late the frame left the machine, or in a frontend the
    /// one before it, with all that was lost before. That leaves out what a
    /// frame on time takes, and `behind_ns` has it. The frame's own work took
    /// `worked_ns`.
    pub fn start_too_fast(
        &mut self,
        bus: &Bus,
        protected: bool,
        behind_ns: u64,
        late_ns: u64,
        worked_ns: u64,
        host_max: u32,
    ) -> Option<u32> {
        if !(self.range.is_some() && self.starts() && self.working.is_none()) {
            self.start_adds.clear();
            // What a load loses isn't the play's after it.
            self.start_clock = 0;
            return None;
        }
        // What each frame adds to the time that the game ran.
        let now = bus.clock.now_ns();
        let last = std::mem::replace(&mut self.start_clock, now);
        let ran = now.saturating_sub(last);
        let added = late_ns as i64 - std::mem::replace(&mut self.start_late, late_ns) as i64;
        // The first frame has none before it, and a state loaded can take
        // the clock anywhere.
        if last == 0 || ran == 0 || ran > SETTLE_NS || added < -START_CAUGHT_UP {
            self.start_adds.clear();
            return None;
        }
        self.start_adds.push_back((added, ran as i64, worked_ns as i64));
        if self.start_adds.len() > START_FRAMES {
            self.start_adds.pop_front();
        }
        // A few frames that take far longer are a load's or a stall's, which
        // no speed changes. Half of them are a host far too slow.
        let stalls = |&&(added, ran, _): &&(i64, i64, i64)| added as f64 > ran as f64 * START_STALL;
        let count = self.start_adds.len();
        let stalled = self.start_adds.iter().filter(stalls).count();
        let all = stalled >= 4 && stalled * 2 >= count;
        let counted = self.start_adds.iter().filter(|frame| all || !stalls(frame));
        let (mut frames, mut sum, mut ran, mut worked) = (0, 0, 0, 0);
        for (adds, runs, works) in counted {
            (frames, sum) = (frames + 1, sum + adds);
            (ran, worked) = (ran + runs, worked + works);
        }
        let row: i64 = self.start_adds.iter().map(|&(added, ..)| added).sum();
        // The frames right after a step still catch up.
        let settles = self.start_cut > 0
            && now.checked_sub(self.start_cut).is_some_and(|since| since < SETTLE_NS);
        let behind = behind_ns >= MAX_LAG_NS || row >= MAX_LAG_NS as i64;
        if !behind || frames < 4 || sum < START_ADDS || settles {
            return None;
        }
        let current = bus.clock.cycles_per_ms();
        if host_max as f64 * START_KEEPS >= current as f64 {
            return None;
        }
        // The estimate takes a while to follow a scene that gets heavier,
        // so no more than what the host ran just now either. Where a picture
        // just missed costs a whole one, that reads as half, and its work
        // says more, with room for the frontend's.
        let ran = ran as f64;
        let runs = ran / (ran + sum as f64);
        if runs > START_SLOW {
            return None;
        }
        let by_time = runs * START_KEEPS;
        let by_work = (ran - (frames * START_OTHERS) as f64) / worked.max(1) as f64;
        let holds = host_max.min((current as f64 * by_time.max(by_work)) as u32);
        let least = self.least(protected, holds);
        let next = holds.max(current / 2).max(least);
        if next as f64 > current as f64 / 1.01 {
            return None;
        }
        self.start_over();
        let above = (next as f64 * FINE_STEP) as u32;
        self.fell_at = Some(host_max.max(above).min(current));
        // A speed that failed before waits longer.
        self.trial_failed(current);
        self.lag_wait = self.lag_wait.max(RESUMED);
        self.limits += u64::from(self.lagged.is_none());
        self.lagged = Some(Limit {
            most: next,
            left: self.lag_wait,
            back: None,
        });
        self.tried = None;
        self.calm = 0;
        self.far_more = 0;
        self.slow_host = Some(host_max);
        (self.pace, self.behind, self.slipped) = (1.0, false, None);
        self.even = 1.0;
        self.start_cut = now;
        self.start_ran = (current as f64 * runs) as u32;
        self.start_to = Some((next, 0));
        self.start_adds.clear();
        self.settle_until = now + SETTLE_NS;
        if trace() {
            eprintln!(
                "[auto] {current} -> {next}: the start is {:.1}ms behind (host {host_max})",
                behind_ns as f64 / 1e6
            );
        }
        Some(next)
    }

    /// After a frame that ran, before `update`, with what it showed of lag
    /// (`Backlog::frame`): a step up that the frames show the host doesn't
    /// keep up with (`TRY_BEHIND_NS`) ends, and this is the speed it asks
    /// for instead.
    pub fn falling_behind(&mut self, bus: &Bus, lag: Lag) -> Option<u32> {
        self.frames.frame(lag);
        let fresh = std::mem::take(&mut self.try_fresh);
        // A stall from before the step that turns out lag now: a stall's
        // first frame is over `MAX_LAG`, and while `try_late_ns` is set no
        // frame of the step was (see `TRY_BEHIND_NS`).
        let older = lag.late > 1 && self.try_late_ns > 0;
        let lost = lag.lost_ns > self.try_lost_ns && !older;
        let dropped = lost && !fresh;
        self.try_lost_ns = lag.lost_ns;
        // Once the step has run `STALL_RUN` frames on time, a burst of late
        // frames that ends within `STALL_FRAMES` doesn't end it (see
        // `TRY_BEHIND_NS`).
        let kept = self.try_on_time >= STALL_RUN;
        self.recent_ns.rotate_right(1);
        self.recent_ns[0] = lag.behind_ns;
        // The pacer also drops the backlog of a frame just under `MAX_LAG`,
        // or under it but for its time blocked in the host's file reads
        // (`Pacer::lose`): this frame started from none.
        if lost || !as_late(&lag.behind_ns) {
            self.try_late_ns = 0;
        }
        self.try_behind = match lag.late {
            0 => 0,
            // As late as before the step.
            _ if lag.behind_ns as f64 <= self.try_late_ns as f64 * NO_LATER => 0,
            // Its backlog dropped counts, at the next frame.
            1 if lag.behind_ns > MAX_LAG_NS && self.try_ran => self.try_behind,
            _ if older => self.try_behind + 1,
            late => self.try_behind + late,
        };
        let from = self.trying?;
        if self.working.is_some() {
            self.trying = None;
            return None;
        }
        self.try_drops += u32::from(dropped);
        self.try_on_time = if lag.behind_ns < TRY_BEHIND_NS && !dropped {
            (self.try_on_time + 1).min(STALL_RUN)
        } else if kept {
            STALL_RUN
        } else {
            0
        };
        self.try_ran |= self.try_on_time >= TRY_RAN;
        if trace() {
            eprintln!(
                "[auto] watch from {}: frame behind {:.1}ms, late {}, dropped {}, on time {}",
                from,
                lag.behind_ns as f64 / 1e6,
                self.try_behind,
                u32::from(dropped),
                self.try_on_time
            );
        }
        let drops = self.try_drops;
        let frames = std::mem::take(&mut self.try_behind);
        let most = if kept { STALL_FRAMES } else { TRY_BEHIND_FRAMES };
        if drops < TRY_DROPS && frames < most {
            self.try_behind = frames;
            return None;
        }
        let current = bus.clock.cycles_per_ms();
        self.far_more = 0;
        self.start_ran = 0;
        self.fell_behind_at(current);
        // A step up while a trial is under judgement is the trial's own, or
        // one under it, and in a range also one past it: it failed (see
        // `KEPT_UP`).
        let (trial, tried_back) = self.trial_failed(current);
        let back = self.lagged.and_then(|limit| limit.back).max(tried_back);
        if self.lagged.is_none() {
            self.limits += 1;
        }
        self.calm = 0;
        let fine = (from as f64 * FINE_STEP).round() as u32;
        let next = if current as f64 > fine as f64 * 1.01 && !trial {
            // Still a step up from `from`, as the search had it, watched
            // the same way. The search may climb from there to a step under
            // the speed that fell behind: one that jumped to the host's
            // estimate from far below it (as one does after a load) would
            // otherwise wait for a trial to get back.
            let most = (current as f64 / FINE_STEP).round() as u32;
            self.lagged = Some(Limit {
                most: most.max(fine),
                left: self.lag_wait,
                back,
            });
            self.watch(from);
            fine
        } else {
            // Of any size where a trial failed: back to the speed the host
            // kept before it, at once, with no steps down in between.
            if matches!(self.step, Step::Probed { .. }) {
                self.probe_missed();
            }
            self.trying = None;
            self.lagged = Some(Limit {
                most: from,
                left: self.lag_wait,
                back,
            });
            self.step = Step::Hold {
                fps: f64::NAN,
                left: HOLD_WINDOWS,
                more: false,
                recent: f64::NAN,
                seen: 0,
                dipped: 0,
            };
            from
        };
        if trace() {
            eprintln!(
                "[auto] {} -> {}: a step up from {} behind {:.1}ms for {} frames, {} dropped",
                current,
                next,
                from,
                lag.behind_ns as f64 / 1e6,
                frames,
                drops
            );
        }
        self.mark = None;
        self.settle_until = bus.clock.now_ns() + SETTLE_NS;
        self.unsettled = Some((f64::NAN, 0));
        (next != current).then_some(next)
    }

    /// The measurement from `mark` has lost `lost_ns` by `now`: the speed
    /// to go down to, if the host doesn't run `current` (`LOST_NS`). Only
    /// for a protected-mode program under the least speed for its CPU while
    /// the host's estimate is under that too, at a speed the search found.
    /// A limit can be under the least on a faster host as well, whose loss
    /// the measurement's end judges as long as its estimate stays up. A
    /// step up being watched ends by its frames (`falling_behind`), and
    /// what a start loses sets no limit (`FRESH`). A speed well under what
    /// the host has (`STALLED`), as under a limit that a stall set, is left
    /// to the measurement's end: late frames may be another stall there,
    /// which only a whole measurement tells from lag, by how many of its
    /// frames were on time (`Frames::stall_ns`). So is a load, which a
    /// measurement has to find before it gets all the host has: reads, and
    /// no picture since the run of backlogs began. The host is slow at a
    /// load's own code (Grom's, `soundguard`), and the play after it would
    /// start at that speed.
    fn losing(
        &mut self,
        current: u32,
        mark: &Mark,
        now: &Mark,
        lost_ns: u64,
        host_max: u32,
    ) -> Option<u32> {
        let now_ns = now.ns;
        let count = now.icount;
        let ran = self.losses.ran(mark.lost_at, now_ns, count, lost_ns)?;
        let from = self.losses.from_ns;
        let drew = self.drew_at.is_some_and(|at| at > from);
        if !drew && now_ns.saturating_sub(self.io.1) < WORK_DONE_NS {
            // What it loses doesn't count for the play after it either.
            self.losses.at = None;
            return None;
        }
        let far_under = current as f64 * STALLED < host_max as f64;
        if far_under
            || current >= self.protected_least
            || host_max >= self.protected_least
            || self.range.is_some()
            || self.trying.is_some()
            || self.flat_out
            || self.working.is_some()
            || self.since_reset < FRESH
        {
            return None;
        }
        let least = self.least(true, 0);
        let c = current as f64;
        let most = (ran * KEPT_UP).clamp(c * FAR_BEHIND, c * KEPT_UP).round() as u32;
        let next = most.max(least);
        if next >= current {
            return None;
        }
        // The limit a measurement's end would set (`search`).
        self.fell_behind_at(current);
        let was = self.lagged;
        let (_, tried) = self.trial_failed(current);
        let here = self.kept_at.filter(|&kept| kept >= current);
        let back = here
            .map(|_| current)
            .max(was.and_then(|limit| limit.back))
            .max(tried);
        self.lagged = (most > least).then_some(Limit {
            most,
            left: self.lag_wait,
            back,
        });
        self.limits += u64::from(was.is_none() && self.lagged.is_some());
        let slow = self.slow_host.filter(|_| was.is_some());
        self.slow_host = Some(slow.map_or(host_max, |host| host.min(host_max)));
        (self.calm, self.far_more) = (0, 0);
        self.step = Step::Hold {
            fps: f64::NAN,
            left: HOLD_WINDOWS,
            more: false,
            recent: f64::NAN,
            seen: 0,
            dipped: 0,
        };
        if trace() {
            eprintln!(
                "[auto] {} -> {}: {:.1}ms lost in {:.1}ms, {:.0} run in the last run, limit={:?}",
                current,
                next,
                lost_ns as f64 / 1e6,
                now_ns.saturating_sub(mark.ns) as f64 / 1e6,
                ran,
                self.lagged
            );
        }
        self.mark = None;
        self.settle_until = now_ns + SETTLE_NS;
        self.unsettled = Some((f64::NAN, 0));
        Some(next)
    }

    /// The work the program got all the host has for is done: back to
    /// `before`, the speed it had, at once.
    fn work_done(&mut self, before: u32, now_ns: u64, current: u32) -> Option<u32> {
        if trace() {
            eprintln!("[auto] work done: back to {}", before);
        }
        self.start_over();
        self.settle_until = now_ns + SETTLE_NS;
        (before != current).then_some(before)
    }

    /// The least speed there is: a faster model's, and the one a try for
    /// evenness found (`even_at`), only up to what the host has. A
    /// real-mode program written for a 386 (`runs_386`) has a
    /// protected-mode program's, within what its CPU model ran
    /// (`real_most`): 16,000 on a 386.
    fn least(&self, protected: bool, host_max: u32) -> u32 {
        if let Some(range) = self.range {
            return range.minimum();
        }
        let least = if protected || self.runs_386() {
            let least = self
                .base
                .max(PROTECTED_LEAST)
                .max(self.protected_least.min(host_max));
            match self.real_most {
                Some(most) if !protected => least.min(most.max(self.base)),
                _ => least,
            }
        } else {
            self.base
        };
        least.max(self.even_at.map_or(0, |even| even.min(host_max)))
    }

    /// The least speed for a protected-mode program whose frames the host
    /// can't run in time (`SoundGuard`): a 486's whatever the CPU model,
    /// whose own least (`set_protected_least`) can be more than the host
    /// runs in a load.
    pub(crate) fn least_held(&self) -> u32 {
        if let Some(range) = self.range {
            return range.minimum();
        }
        self.base.max(PROTECTED_LEAST)
    }

    /// The speed to go on at from `current`, after a measurement there.
    ///
    /// Below the speed where it stops, a program's frame rate follows the
    /// speed: from the frame rates at two speeds, one below that point, it
    /// is at the speed the lower one would have grown to the higher frame
    /// rate at.
    ///
    /// A real-mode program with frames goes no faster than its CPU model
    /// ran (`real_most`, see `search`), also where the search keeps the
    /// speed it had: one that comes to its frames from all the host has,
    /// after loading, goes down to it with the first measurement that
    /// counts them. The frames it draws before that, while the loading
    /// boost lasts, still get all the host has (#1820), but for an old
    /// program (`old_top`).
    pub fn decide(&mut self, current: u32, m: &Measurement, protected: bool, host_max: u32) -> u32 {
        let next = self.search(current, m, protected, host_max);
        self.real_top(m, protected).map_or(next, |most| next.min(most))
    }

    /// The most `decide` goes to for the CPU model (`real_most`): only a
    /// real-mode program's frames have one, and it is never under the
    /// real-mode speed `auto` was given. The least speed a step for
    /// evenness found (`even_at`) doesn't raise it: one found on a faster
    /// model, before the settings window changed it, would take the
    /// program past what its CPU ran. Real mode is `protected` false
    /// (`Cpu::pm_latched`), so a game in virtual-8086 mode under a booted
    /// DOS's EMM386 counts as protected and has no most yet (#1822).
    fn real_top(&self, m: &Measurement, protected: bool) -> Option<u32> {
        let model = self
            .real_most
            .filter(|_| !protected && m.fps.is_some() && self.range.is_none())
            .map(|most| most.max(self.base));
        model.into_iter().chain(self.old_top()).min()
    }

    /// `old_most`, and at least the real-mode speed `auto` was given.
    fn old_top(&self) -> Option<u32> {
        self.old_most.map(|most| most.max(self.base))
    }

    /// The range, whose ideal an old program gets only up to `old_most`.
    fn range(&self) -> Option<SpeedRange> {
        let range = self.range?;
        let ideal = self.old_top().map_or(range.ideal(), |most| most.min(range.ideal()));
        SpeedRange::new(range.minimum(), ideal)
    }

    /// The speed to go on at from `current` in a range, where nothing is
    /// searched for: its ideal, or the most the host holds under it.
    /// `have` is what the host has, its limits (`lagged`) left out, and
    /// `back` the speed that a limit which ended goes back to.
    ///
    /// Only a program that loads goes past the ideal, to all the host has:
    /// one in protected mode that moves `LOADS` on its drives, shows no
    /// frames and drew no picture just now. That it writes to video memory,
    /// as `works` goes by in the search, may be a game's own piecemeal
    /// drawing here, and that it shows nothing for a while a pause in it.
    /// The play's limits, a remembered speed's among them (`start_from`),
    /// don't hold a load (`play_limits`): the start of a game on a slow
    /// host would load at the speed its heaviest scenes ran at.
    fn in_range(
        &mut self,
        range: SpeedRange,
        current: u32,
        m: &Measurement,
        protected: bool,
        have: u32,
        back: Option<u32>,
    ) -> u32 {
        let loads = m.io >= LOADS && m.fps.is_none() && !self.drawing;
        let kept_up = m.pace >= KEPT_UP;
        if self.since_reset > FRESH {
            // A game that streams its level shows frames as it reads. The
            // minimum counts also where the host is behind at it: left out,
            // scenes that heavy would leave the quiet ones' speed held.
            let ran = kept_up || current <= range.minimum();
            if ran && (m.io < LOADS || m.fps.is_some()) {
                self.played.add(range.clamp(current), self.windows);
            }
            self.watch_minimum(range, current, m, protected);
        }
        if protected && loads && m.halted < IDLES {
            if self.play_limits.is_none() {
                self.play_limits = Some(PlayLimits {
                    lagged: self.lagged.take(),
                    fell_at: self.fell_at.take(),
                    lag_wait: std::mem::replace(&mut self.lag_wait, RETEST),
                    tried: self.tried.take(),
                    slow_host: self.slow_host.take(),
                });
                self.far_more = 0;
            }
            self.working = Some(range.clamp(current));
            self.flat_out = true;
            let have = self.lagged.map_or(have, |limit| limit.most.min(have));
            return have.max(range.minimum());
        }
        self.load_over();
        let limit = self.lagged.map_or(u32::MAX, |limit| limit.most);
        // One hitch, which the measurements around it don't show, says
        // nothing of what the host runs.
        if self.behind {
            self.start_ran = 0;
        }
        let most = range.clamp(have.max(self.start_ran).min(limit));
        let here = range.clamp(current.min(limit));
        // The host just fell behind here, whatever its estimate says.
        if !kept_up {
            return here.min(most);
        }
        // Where the host keeps up with a speed, an estimate under it says
        // nothing. Only a limit lowers it then, and not one that ends.
        if let Some(back) = back {
            return back.clamp(range.minimum(), most).max(here);
        }
        if current >= most {
            return here;
        }
        let c = current as f64;
        // No further at once than a step under where the host fell behind,
        // and past it a step at a time, as in the search.
        let step = self.fell_at.map_or(f64::INFINITY, |at| {
            (at as f64 / FINE_STEP / c).max(FINE_STEP)
        });
        range.clamp((c * step).min(most as f64) as u32)
    }

    /// No load runs in the range now: the limits of the play before one
    /// count again (`play_limits`).
    fn load_over(&mut self) {
        let Some(play) = self.play_limits.take() else {
            return;
        };
        (self.lagged, self.fell_at) = (play.lagged, play.fell_at);
        (self.lag_wait, self.tried) = (play.lag_wait, play.tried);
        self.slow_host = play.slow_host;
        (self.pace, self.behind, self.slipped) = (1.0, false, None);
        self.far_more = 0;
    }

    /// After a frame, whether the player does something in the machine: a
    /// key, a mouse button or a controller's button or stick is held, or the
    /// mouse moved since the frame before.
    fn watch_player(&mut self, bus: &Bus) {
        let mouse = &bus.mouse;
        let moved = std::mem::replace(&mut self.motion, mouse.motion) != mouse.motion;
        let keys = bus.kbd.held_keys().iter().any(|&keys| keys != 0);
        self.acted |= moved || keys || mouse.buttons != 0 || bus.joystick.held();
    }

    /// Whether plain `auto`, set in place of the `range`, goes under it with
    /// the program that runs, on a host that has no more than that.
    fn auto_helps(&self, range: SpeedRange, protected: bool) -> bool {
        let base = crate::timer::CpuSpeed::default().initial_cycles();
        let auto = self.with(base, self.target_fps);
        range.minimum() > auto.least(protected, 0)
    }

    /// Look for a game that runs badly at its `range`'s minimum, after a
    /// measurement at `current`.
    fn watch_minimum(&mut self, range: SpeedRange, current: u32, m: &Measurement, protected: bool) {
        let Some(short) = &mut self.short else {
            return;
        };
        let n = self.windows;
        self.idle = if std::mem::take(&mut self.acted) {
            0.0
        } else {
            self.idle + real_seconds(n, m.pace)
        };
        let played = self.idle < PLAYED;
        if !played {
            // Nobody plays: what read until now was a film or a load, with
            // the keys that started it or skipped the one before.
            short.all = short.sure;
        }
        short.reads.push_back((n, n as f64 * m.io));
        let mut over: u32 = short.reads.iter().map(|&(n, _)| n).sum();
        while over - short.reads[0].0 >= FILM {
            over -= short.reads.remove(0).map_or(0, |(n, _)| n);
        }
        // A load says nothing of play, unless it shows pictures and the
        // player plays: then the game may stream (`READING`).
        let loads = m.io >= LOADS;
        if loads && !played || (m.fps.is_none() && !self.drawing) {
            return;
        }
        if m.pace >= BEHIND || current > range.minimum() {
            short.all.take_off(n);
            // It may still be a load, which ends no count of play.
            if !loads {
                short.sure.take_off(n);
            }
            return;
        }
        // Nor does a film.
        let read: f64 = short.reads.iter().map(|&(_, bytes)| bytes).sum();
        let reads = loads || read >= WORKING * over.max(FILM) as f64;
        if reads && !played {
            return;
        }
        if !reads {
            short.sure.add(n, m);
        }
        short.all.add(n, m);
        let told = if short.sure.left >= TOO_SLOW {
            short.sure
        } else if short.all.left >= READING {
            short.all
        } else {
            return;
        };
        let pace = told.pace / told.behind as f64;
        self.runs_badly = Some(RunsBadly {
            held: (range.minimum() as f64 * pace) as u32,
            minimum: range.minimum(),
            auto_helps: told.framed * 2 >= told.behind && self.auto_helps(range, protected),
            pace,
            // Counted in most of that time, or they say little of the game.
            // The rest of it counts as time without any.
            pictures: (told.counted * 2 >= told.behind).then(|| told.pictures / told.behind as f64),
        });
        self.short = None;
    }

    /// `decide`'s search, before the CPU model's most for real mode.
    fn search(&mut self, current: u32, m: &Measurement, protected: bool, host_max: u32) -> u32 {
        // Retraces the program lost, and whether it lost them often enough
        // for more speed to stop them (`RETRACE_LOSSES`). A measurement the
        // host fell behind in loses them to the host, a hitch the smoothed
        // pace doesn't show as lagging included: they neither count towards
        // that nor raise the floor.
        let lost = m.missed + m.overran > 0 && m.pace >= KEPT_UP;
        self.retrace_losses = (self.retrace_losses << 1) | lost as u8;
        let losses_recur = lost && self.retrace_losses.count_ones() >= RETRACE_LOSSES;
        let top = host_max.max(self.least(protected, host_max));
        let c = current as f64;
        self.flat_out = false;
        self.boost_cap = None;
        let loading = std::mem::take(&mut self.loading);
        let was_loaded = std::mem::replace(&mut self.loaded, m.io >= LOADS);
        if protected && !self.dpmi_client && m.halted >= IDLES {
            self.idles = true;
        }
        // The host fell behind at this speed: a step less, and no more than
        // that until it has kept up for a while. Behind again right after,
        // down to what it ran (no less than half): a step a measurement
        // from where a step up went too far would leave it behind for
        // many.
        let kept_up = self.pace >= KEPT_UP;
        let pace_before = self.pace;
        self.pace = self.pace * 0.75 + m.pace * 0.25;
        // Behind again where it was a while ago (`AGAIN_WINDOWS`). In a
        // range, `lose_slowly` judges losses that far apart.
        let again_here =
            self.range.is_none() && self.slipped.is_some_and(|(speed, _)| current >= speed);
        let lagged = m.pace < KEPT_UP && (self.pace < KEPT_UP || again_here);
        if m.pace >= KEPT_UP && self.fell_at.is_some_and(|at| c > at as f64 * 1.01) {
            self.fell_at = None;
        }
        // Right after a `reset` (see `FRESH`).
        let fresh = self.since_reset < FRESH;
        self.since_reset = self.since_reset.saturating_add(1);
        self.slipped = match self.slipped {
            _ if lagged => None,
            _ if m.pace < KEPT_UP && !fresh => Some((current, AGAIN_WINDOWS)),
            Some((speed, left)) if left > 1 => Some((speed, left - 1)),
            _ => None,
        };
        let again = std::mem::replace(&mut self.behind, lagged);
        // Behind once at well under what the host runs, after keeping up,
        // it stalled: that says nothing of its limit, and a cap from it
        // would hold back the work of a program that hit one while
        // starting. Behind every other measurement, the smoothed pace stays
        // low, and that is no stall. A cap at the least speed holds nothing
        // but such work back either.
        let stalled = kept_up && self.lagged.is_none() && c * STALLED < top as f64;
        // Right after a `reset` (a state loaded, or the machine entered or
        // left protected mode), the host is busy with what the start does
        // once (files opened, code compiled for the first time), and a
        // limit set from that would hold the program long after: it ends
        // only once the estimate reads `FIRST_STEP` times the limit and
        // `STALLED` times the estimate it was set at, `JUDGED` times in a
        // row (`far_more`). Such a measurement leaves nothing the next ones
        // judge lag by either: the smoothed pace stays as it was, and the
        // next one behind is the first (`behind`, `again`). Kept, the 0.57
        // of the Sims 2's lot load would take the smoothed pace to 0.89,
        // and a third measurement at 0.93, which after one on time says
        // nothing of lag, would set a limit a step under its speed.
        if lagged && !stalled && fresh {
            self.fresh_lags += 1;
            self.pace = pace_before;
            self.behind = false;
            if trace() {
                eprintln!("[auto] behind {:.2} right after a start: no limit", m.pace);
            }
        }
        // Only with frames: a program at work without them runs at all
        // the host has (`flat_out`), and that is no speed to go back to.
        if m.pace >= KEPT_UP && m.fps.is_some() {
            self.kept_at = Some(current);
        }
        // What the host has: its estimate, but no less than what it ran in a
        // measurement it fell behind in, and no more than the cap. The
        // estimate takes all of the host's time for the instructions', and
        // where much of it goes to each frame instead, it reads wrong both
        // ways: the software Voodoo renderer draws Omikron's frames while
        // the emulator waits for the wall clock, so at 20,000 the estimate
        // reads 60,000, and once the emulator waits for the renderer, at
        // 40,000, it reads 12,500 while the host ran 25,600 (#849). That
        // holds from the first measurement behind, before the smoothed pace
        // says it lagged: a step up from 20,000 that the host runs at 0.88
        // of real time would go back to the estimate, half of that.
        //
        // A load's frames are slow in the host's time too (files read cold,
        // data unpacked), and the estimate takes about a second of frames
        // after it to rise again. In a measurement that loaded (`LOADS`) or
        // the one right after it, a speed the host kept up with stays
        // within what it has (one it fell behind at takes the branch
        // above): GLQuake's timedemo kept real time at 161,000 with 59
        // frames a second just after its level loaded, the estimate read
        // 45,000, and the speed went there, where the demo drew 36 to 48
        // frames a second until a heavier scene sent it up (#1530).
        let ran = (c * m.pace * KEPT_UP).round() as u32;
        if let Some((to, row)) = self.start_to {
            let over = host_max as f64 > to as f64 * 1.05;
            let row = if over { row + 1 } else { 0 };
            self.start_to = (row < JUDGED).then_some((to, row));
            if self.start_to.is_none() {
                self.start_ran = 0;
            }
        }
        let have = if m.pace < KEPT_UP {
            host_max.max(ran)
        } else if was_loaded || m.io >= LOADS {
            host_max.max(current)
        } else {
            host_max
        };
        if lagged && !stalled && !fresh {
            let cut = if again {
                (m.pace * KEPT_UP).clamp(FAR_BEHIND, 1.0 / FINE_STEP)
            } else {
                1.0 / FINE_STEP
            };
            // Of the speed that fell behind: an estimate that dipped for the
            // frames it was measured on would hold the limit down after it.
            // Where it dipped below what the host ran, no higher than that:
            // a cap above it would go back there when it next rises.
            let mut most = (c * cut).round() as u32;
            if ran > host_max {
                most = most.min(ran);
            }
            // Not the CPU model's least speed: the cap keeps that under it.
            let least = self.least(protected, 0);
            self.fell_behind_at(current);
            // Where the search goes back to when the limit ends whole: this
            // speed, if the host kept up here before it fell, or the higher
            // of the limit's and a failed trial's (see `Limit::back`).
            let was = self.lagged;
            let (failed, tried) = self.trial_failed(current);
            if failed && self.range.is_some() && self.play_limits.is_none() {
                most = most.min(self.tried_from);
            }
            let here = self
                .kept_at
                .filter(|&kept| kept >= current)
                .map(|_| current);
            let back = here.max(was.and_then(|limit| limit.back)).max(tried);
            self.calm = 0;
            // Limits that hold on keep the least estimate of those that set
            // them, and new ones start from this one's: a heavier scene can
            // end limits after the check below has cleared `slow_host`.
            let slow = self.slow_host.filter(|_| was.is_some());
            // A range's minimum keeps one, whose wait is what keeps the
            // speed from going up again at once.
            let most = if self.range.is_some() { most.max(least) } else { most };
            let limits = most > least || self.range.is_some();
            self.lagged = limits.then_some(Limit {
                most,
                left: self.lag_wait,
                back,
            });
            // Only a limit set: one at the CPU model's least speed isn't.
            self.limits += u64::from(was.is_none() && self.lagged.is_some());
            self.far_more = 0;
            self.slow_host = Some(slow.map_or(host_max, |h| h.min(host_max)));
        }
        // At a game's start, a load or a silent screen says nothing of what
        // the host holds in play: a remembered speed ended in them, and
        // Quake II came to its demo at 92,000 on a handheld that holds
        // 30,000.
        let plays = m.io < LOADS && (m.fps.is_some() || self.drawing);
        // The play's own limits are put away in a load.
        let away = self.play_limits.is_some();
        let tells = plays || away || self.range.is_none() || !self.starts();
        if plays {
            self.begun.0 = (self.begun.0 + self.windows).min(STARTS);
        } else {
            self.begun.1 = (self.begun.1 + self.windows).min(NO_PLAY);
        }
        if self.range.is_some() && plays && !fresh {
            self.lose_slowly(current, m, lagged, host_max);
        }
        // The limits end once the host has shown far more (`far_more`),
        // before a trial would: that ends them with `fell_at`.
        if let Some(Limit { most, .. }) = self.lagged {
            let far = host_max as f64 >= most as f64 * FIRST_STEP
                && self
                    .slow_host
                    .is_none_or(|h| host_max as f64 >= h as f64 * STALLED);
            let more = !lagged && m.pace >= KEPT_UP && far && tells;
            self.far_more = if more { self.far_more + 1 } else { 0 };
            if self.far_more >= JUDGED {
                self.lagged = None;
                self.fell_at = None;
                self.unsure = true;
            }
        }
        // A trial that held for `AGAIN_WINDOWS` at the speed it tried, and
        // each `AGAIN_WINDOWS` without a limit after it, halve the wait.
        // Before the count down below, so that a limit tried in the same
        // measurement halves it once.
        let tried_here = self.tried.is_some_and(|(at, _)| c * 1.01 >= at as f64);
        if !lagged && (tried_here || self.lagged.is_none()) {
            self.calm += self.windows;
            if self.calm >= AGAIN_WINDOWS {
                self.calm = 0;
                self.tried = None;
                self.lag_wait = (self.lag_wait / 2).max(RETEST);
                // The limit that a range's trial raised waits as little.
                if let Some(limit) = self.lagged.as_mut().filter(|_| self.range.is_some()) {
                    limit.left = limit.left.min(self.lag_wait);
                }
            }
        }
        // The limit is tried once the host has kept up for its wait (see
        // `KEPT_UP`). The estimate dipping to the limit doesn't end it.
        let mut restore = None;
        // Under the CPU model's least speed the search doesn't step up by
        // itself (`scarce` below), so a limit that rises takes the speed
        // along: to what the host kept up at before first, and past that
        // only from there. Otherwise a speed that a scene took down would
        // stay there once the first trial failed, however light the scene
        // gets. A trial that holds for `RETEST` there says that the scene
        // is lighter, and the next one goes the whole way back.
        let short = protected
            && self.range.is_none()
            && current < self.protected_least
            && host_max < self.protected_least;
        let mut risen = None;
        // The trial waits for a measurement that can take the speed along:
        // one that kept up, of a program whose frames could use more. In
        // another, the limit would rise away from the speed, and no trial
        // would come again. Nor does one start while the host goes on
        // losing time (`loses` below), which would fail it unseen.
        let wants = m.polling < WAITING
            && m.fps.is_some_and(|fps| {
                fps < m.refresh * AT_REFRESH && m.halted < WAITS.max(RETRACES * fps / m.refresh)
            });
        let losing_time = m.pace < ON_TIME && self.pace < ON_TIME;
        let waits = short && (m.pace < KEPT_UP || losing_time || !wants);
        // A hitch as a trial that ended the limit starts takes the speed
        // down with no limit set, and only one brings it back.
        if short
            && !lagged
            && host_max <= current
            && self.lagged.is_none()
            && let Some((at, back)) = self.tried
            && c * 1.01 < at as f64
        {
            self.lagged = Some(Limit {
                most: current,
                left: self.lag_wait,
                back,
            });
        }
        // However the speed got under its limit (a hitch as a trial starts),
        // the limit comes down to it, or no trial would come. Not where the
        // estimate takes the speed back up.
        if short
            && !lagged
            && host_max <= current
            && let Some(limit) = &mut self.lagged
        {
            limit.most = limit.most.min(current);
        }
        // Only the windows the speed ran at the limit count: under it, the
        // host shows nothing of whether it runs it (a search that holds
        // below for its own reasons).
        let at_limit = self
            .lagged
            .is_some_and(|limit| c * 1.01 >= limit.most as f64);
        if let (false, Some(limit), true) = (lagged, self.lagged, at_limit && tells) {
            let left = limit.left.saturating_sub(self.windows);
            // Under the least speed it is tried at the end of a measurement
            // that is nearest to its wait, if the next takes as long: at the
            // first after it, those of 2 s made 15 s of wait into 16.3.
            let early = if short { self.last_windows / 2 } else { 0 };
            if left > early || waits {
                self.lagged = Some(Limit { left, ..limit });
            } else {
                // The trial before this one held.
                let held = self.tried.is_some();
                if held {
                    self.lag_wait = (self.lag_wait / 2).max(RETEST);
                }
                // One that went halfway to the speed that failed says only
                // that the host runs that much: the speed that failed is
                // next, and the whole way back only once that holds.
                let half_held = short && held && self.halfway;
                let whole = !half_held && (self.lag_wait <= RETEST || (short && held));
                self.calm = 0;
                // The speed that failed holds now.
                if self.failed_at.is_some_and(|at| c * 1.01 >= at as f64) {
                    self.failed_at = None;
                }
                let back = limit.back.filter(|_| whole);
                if self.play_limits.is_none() {
                    // A stall's limit is far under the speed before it.
                    self.tried_from = back.unwrap_or(limit.most);
                }
                if let Some(back) = back {
                    // Steps up past `back` still go a `FINE_STEP` at a time
                    // (`fell_at`): cleared, the next step up would go to
                    // the estimate at once.
                    self.lagged = None;
                    self.fell_at = Some(back);
                    self.unsure = true;
                    (self.pace, self.behind, self.slipped) = (1.0, false, None);
                    self.limit_lifts += 1;
                    restore = Some(back);
                    self.tried = Some((back, Some(back)));
                    self.halfway = false;
                    if trace() {
                        eprintln!(
                            "[auto] limit at {} ends after {} windows: back to {}",
                            limit.most, self.lag_wait, back
                        );
                    }
                } else {
                    // Without a speed the host kept up at to go back to (a
                    // step up that fell behind, a load without frames),
                    // ending it whole would jump: to the estimate, or a
                    // faster CPU model's least speed to a step past where
                    // the host fell behind, two past the limit. Omikron's
                    // dialogue went from 23,000 to 45,000 or 30,417, with
                    // frames of 77 ms until the watch ended them.
                    // Halfway, in the logarithm, to a step under where the
                    // host fell behind, and a step at least.
                    // One from the last time the game was played
                    // (`start_from`) has no fall: halfway to all there is.
                    let all = self.range().map_or(0.0, |range| have.min(range.ideal()) as f64);
                    let under = self.fell_at.map_or(all, |at| at as f64 / FINE_STEP);
                    let most =
                        (limit.most as f64 * FINE_STEP).max((limit.most as f64 * under).sqrt());
                    let most = most as u32;
                    let top = self.range().map_or(top, |range| top.min(range.ideal()));
                    let kept_before = limit.back.filter(|_| short).unwrap_or(0);
                    let (most, top) = if limit.most < kept_before {
                        (most.min(kept_before), top.max(kept_before))
                    } else {
                        (most, top)
                    };
                    // A trial that far has failed: halfway to where it did,
                    // and there again once halfway held or is next to it
                    // (`HALVED`).
                    let failed = self
                        .failed_at
                        .filter(|&at| short && at as f64 <= most as f64 * 1.01);
                    let half = failed.map(|at| (limit.most as f64 * at as f64).sqrt());
                    self.halfway =
                        !half_held && half.is_some_and(|half| half > limit.most as f64 * HALVED);
                    let (most, top) = match (failed, half) {
                        // The limit stays until the speed that failed holds.
                        (Some(_), Some(half)) if self.halfway => {
                            (half as u32, top.max(half as u32 + 1))
                        }
                        (Some(at), _) => (at, top.max(at + 1)),
                        _ => (most, top),
                    };
                    // To what the host has at most, unless the speed is
                    // there already.
                    let up_to = if current < top { top } else { most };
                    risen = short.then_some(most.min(up_to));
                    let left = if short { RETEST } else { self.lag_wait };
                    self.lagged = (most < top).then_some(Limit {
                        most,
                        left,
                        ..limit
                    });
                    self.limit_lifts += u64::from(self.lagged.is_none());
                    self.tried = Some((risen.unwrap_or(most), limit.back));
                    if trace() {
                        eprintln!(
                            "[auto] limit at {} rises to {}, next in {} windows",
                            limit.most, most, left
                        );
                    }
                }
            }
        }
        // Limits that ended, here or as they rose past what the host has,
        // take their slow host with them, and the next limits set their
        // own. Kept, the estimate of a slow start would end the limits of a
        // program that falls behind where the estimate reads far more all
        // along (see `far_more`).
        if self.lagged.is_none() {
            self.far_more = 0;
            self.slow_host = None;
        }
        if let Some(range) = self.range() {
            return self.in_range(range, current, m, protected, have, restore);
        }
        // A faster CPU model's least speed is only up to what the host has,
        // the cap included: an estimate that reads high where the host keeps
        // up would otherwise take the speed back past the cap at once.
        //
        // A real-mode program's frames get no more than its CPU model ran
        // (`real_most`), as the host's estimate isn't a speed of the
        // machine's: a real-mode game paces its main loop by the timer
        // ticks a pass takes, and a pass inside one tick can break it.
        // Ultimate Domain divides by the count, and on a 486 its map went
        // to 108,668 and crashed (#1813). Without frames the program loads
        // (`loading`) or keeps the real-mode speed, as above.
        let real_most = self.real_top(m, protected);
        let host_top = real_most.map_or(top, |most| top.min(most));
        let have = self.lagged.map_or(have, |limit| limit.most.min(have));
        let have = real_most.map_or(have, |most| have.min(most));
        // Frames nobody sees at the speed a step for evenness found, or
        // under it: no least for this scene, which needs only as much as
        // draws the display's frames, and the least comes down to that.
        // Kept, it would hold a scene that flips more often with more speed
        // there: a step in Prehistorik 2's level 1 can go to 17,500 (from
        // 5000, with frames late 2% of the time), and the game's difficulty
        // screen flips twice a frame from 15,000 up (#1753). A scene that
        // polls for the retrace (`WAITING`) doesn't get to the check of the
        // frame rate below, so this comes first.
        if let (Some(fps), Some(even)) = (m.fps, self.even_at)
            && fps > m.refresh / AT_REFRESH
        {
            let enough = (c * m.refresh / fps).round() as u32;
            self.even_at = Some(even.min(enough));
        }
        // A step for evenness that the search starting over cuts short
        // is judged on the intervals it measured, if they are half of
        // `PACED_FLIPS` or more, as it would have been on all of them: it
        // stays, as the least speed for the program (`even_at`), or the
        // search goes on from the speed it came from. Prehistorik 2's
        // level 1 polls the retrace every half a minute or so, and a step
        // it cut short after 180 intervals went back from 10,900 to 3000,
        // where its frames ran late for 20 seconds until the pool asked
        // for the step again. With fewer intervals, going on from the
        // step's speed, the program would climb by steps nothing judged.
        // Only where the search starts over: otherwise the step goes on to
        // `PACED_FLIPS`, and a share under the line over the first half
        // would make the step's speed the least before the whole of it is
        // judged, so that a step that misses there couldn't go back.
        let restarts = m.polling >= WAITING || m.fps.is_none();
        let judged = match self.step {
            Step::Evened { from, late: was, .. } if restarts && current > from => {
                if self.evened_held(current, was) {
                    c
                } else {
                    from as f64
                }
            }
            _ => c,
        };
        // Nor past a step above where the host fell behind (`fell_at`).
        let past_fall = self.fell_at.map(|at| (at as f64 * FINE_STEP) as u32);
        let base = self.least(protected, past_fall.map_or(have, |most| most.min(have)));
        let top = have.max(base);
        let clamp = |speed: f64| (speed.round() as u32).clamp(base, top);
        if m.polling >= WAITING {
            // A program that waits for the retrace for much of the time can
            // still lose frames to it: Jungle Jack polls for 30% to 50% of
            // each measurement at 20,000 to 30,000, and its slowest frames
            // take longer than one there (#3115). The floor its lost frames
            // set stays, and frames lost here as often as a speed too low
            // loses them (`RETRACE_LOSSES`) raise it, so that the speed
            // steps down to it and not past it.
            self.count_down_floor();
            let floor = self.floor;
            self.restart_search();
            self.floor = floor;
            let least = if losses_recur {
                self.lost_retraces(current, FINE_STEP, top)
            } else {
                floor.map_or(0.0, |(floor, _)| floor as f64)
            };
            return clamp((judged * WAITING_STEP).max(least));
        }
        let Some(fps) = m.fps else {
            self.restart_search();
            // A protected-mode program at work without frames loads, or
            // compiles, or is Windows: it reads and writes. Under a system
            // that idles, one that keeps the processor from halting works
            // too (3DMark 2000 builds a scene for seconds, with disk reads
            // the emulator's own services don't see). Otherwise one that
            // does neither spins in a loop, as a game's menu does. A
            // real-mode program loads while it moves data on its drives,
            // from the second measurement running that finds it doing so
            // (`loading`) and runs enough that it wouldn't sit halted for
            // `LOADING_HALTED` of it at the real-mode speed; its writes to
            // video memory are the 1980s games' piecemeal drawing, which
            // keeps the real-mode speed. One written for a 386
            // (`runs_386`) is none of those, and goes on as a protected-mode
            // program that neither loads nor idles: in a demo's loop
            // without frames, it steps down to its least speed.
            let works = if protected {
                m.halted < IDLES && m.output >= WORKING
            } else {
                let running = (1.0 - m.halted) * c;
                self.loading = m.io >= WORKING && running > (1.0 - LOADING_HALTED) * base as f64;
                loading && self.loading
            };
            return if works {
                self.working = Some(clamp(judged));
                self.flat_out = true;
                top
            } else if !protected && !self.runs_386() {
                base
            } else if m.halted >= IDLES {
                clamp(judged)
            } else if self.charged >= CHARGED {
                // Mostly charged: Windows' own work for the program, not
                // the program at work (`CHARGED`).
                clamp(judged)
            } else if self.busy_os && self.idles && !self.dpmi_client && m.halted < BUSY {
                self.flat_out = true;
                top
            } else {
                clamp(judged * WAITING_STEP)
            };
        };
        self.count_down_floor();
        // The flips' pacing at this speed, over the measurements since it
        // was set, and whether too many frames came late (`UNEVEN`). Not
        // from measurements behind: the host's hitches move the flips. A
        // step for evenness counts only the measurements of the `kind` it
        // was predicted from: Prehistorik 2's death and restart screens
        // poll for 4% to 9% of the time and miss a retrace in one
        // measurement of two at any speed, and one judged a step that
        // play, which doesn't poll, would have kept, and sent it back
        // (#1757). The step waits through them, and play after them adds
        // to what play measured before.
        if self.paced.speed != current {
            self.paced = Paced {
                speed: current,
                ..Paced::default()
            };
        }
        let kind = kind(m);
        if !lagged && m.pace >= KEPT_UP && m.paced > 0 {
            if !matches!(self.step, Step::Evened { polls, .. } if usize::from(polls) != kind) {
                let p = &mut self.paced;
                p.late += m.late;
                p.paced += m.paced;
            }
            self.pool_paced(Paced {
                speed: current,
                late: m.late,
                paced: m.paced,
                ahead: m.ahead,
                follows: m.follows,
                spread: m.spread,
                polls: kind == 1,
            });
        }
        let paced = self.paced.paced;
        let late = self.paced.late / paced.max(1) as f64;
        // A step for evenness that ends here missed: more speed drew frames
        // nobody sees (Prehistorik 2's difficulty screen flips twice a
        // frame from 15,000 up), or the host fell behind at it.
        let evened = match self.step {
            Step::Evened { from, polls, .. } if current > from => Some(usize::from(polls)),
            _ => None,
        };
        // A program that runs under the least speed for its CPU on a host
        // that has less than that. While the host keeps up, it has the
        // speed the program runs at, whatever its estimate reads. That can
        // be far too low: the first one (5,682 after a state of No One
        // Lives Forever loaded on an RG Vita Pro, then about 40,000), and
        // one at a speed that leaves a handheld little to do, as it slows
        // its clock then (18,456 in Test Drive 4, which the same device ran
        // at 32,633). So the speed is the most the estimate has read, or
        // what the host kept up at before a limit that ended (`restore`),
        // or a limit that rose (`risen`). Where the host goes on losing
        // time (`ON_TIME`), it is what the host ran or its estimate,
        // whichever is more. A limit goes down with it, or is set there:
        // without one at the speed, no trial comes.
        let scarce = protected
            && current < self.protected_least
            && host_max.max(have) < self.protected_least
            && m.pace >= KEPT_UP;
        let loses = scarce && losing_time;
        if loses && self.lagged.is_none_or(|limit| ran < limit.most) {
            let (_, tried) = self.trial_failed(current);
            let most = ran.max(base);
            let back = match self.lagged {
                Some(limit) => limit.back.max(tried),
                None => Some(current),
            };
            if most < current {
                self.limits += u64::from(self.lagged.is_none());
                self.lagged = Some(Limit {
                    most,
                    left: self.lag_wait,
                    back,
                });
            }
        }
        let kept = scarce.then(|| {
            let most = self.lagged.map_or(u32::MAX, |limit| limit.most);
            let most = past_fall.map_or(most, |past| past.min(most));
            let kept = if loses { ran } else { current };
            let kept = kept.max(restore.or(risen).unwrap_or(0)).min(most);
            base.max(kept.min(self.protected_least))
        });
        // Frames nobody sees: as many less as the frame rate is too high
        // (it follows the speed there).
        if fps > m.refresh / AT_REFRESH {
            if let Some(kind) = evened {
                self.even_done[kind] = true;
            }
            self.step = Step::Hold {
                fps: m.refresh,
                left: HOLD_WINDOWS,
                more: false,
                recent: m.refresh,
                seen: 0,
                dipped: 0,
            };
            let top = top.max(kept.unwrap_or(0));
            return ((c * m.refresh / fps).round() as u32).clamp(base, top);
        }
        // Hold at `speed`, which is known to draw `fps`.
        let hold_drawing = |this: &mut Self, fps: f64, speed: u32, left: u32, more: bool| {
            this.step = Step::Hold {
                fps,
                left,
                more,
                recent: fps,
                seen: 0,
                dipped: 0,
            };
            speed
        };
        // Hold at `speed`; the frame rate to hold is measured there, unless
        // that is here.
        let hold = |this: &mut Self, speed: f64, left: u32, more: bool| {
            let speed = clamp(speed);
            let fps = if speed == current { fps } else { f64::NAN };
            hold_drawing(this, fps, speed, left, more)
        };
        // That leaves nothing to search for.
        if let Some(kept) = kept {
            self.restart_search();
            // Readings scatter: a rise too small to matter would start the
            // watch of a step up again, which a few late frames end.
            if kept as f64 > c * 1.01 {
                // Judged as a step up if the host falls behind there.
                self.step = Step::Raised {
                    from: current,
                    fps,
                    below: (current, fps),
                };
                return kept;
            }
            self.step = Step::Scarce;
            return kept.min(current);
        }
        // A limit that ended whole goes back to where the host kept up
        // before it fell, as a step up that `update` watches frame by
        // frame. `hold` keeps it within what the host has.
        if let Some(back) = restore
            && back as f64 > c * 1.01
        {
            return hold(self, back as f64, HOLD_WINDOWS, false);
        }
        // Whatever the search was doing, it holds there, and measures the
        // frame rate it draws.
        if lagged && current > top {
            if let Some(kind) = evened {
                self.even_done[kind] = true;
            }
            return hold(self, top as f64, HOLD_WINDOWS, false);
        }
        // More, by as much as would take the frame rate to the display's.
        let busy = self.busy(protected, m.halted, m.io);
        // Halted for longer than frames that wait for the processor are
        // (`WAITS`): it waits for something else, and more speed draws no
        // more frames.
        let waits = m.halted >= WAITS.max(RETRACES * fps / m.refresh);
        let up = |this: &mut Self, most: f64, below: (u32, f64)| {
            if fps >= m.refresh * AT_REFRESH || current >= top || waits {
                return hold(this, c, HOLD_WINDOWS, false);
            }
            this.step = Step::Raised { from: current, fps, below };
            // A program that keeps an idling system from halting has no
            // time to spare: its frames follow the speed, and where a step
            // could go `FIRST_STEP` it goes the whole way at once. A hold's
            // try for more (`FINE_STEP`) stays a fine step: it climbs from
            // the knee a step that gained nothing put it at, and the whole
            // way from there would go back to that step.
            let most = if busy && most >= FIRST_STEP {
                f64::INFINITY
            } else {
                most
            };
            // No further at once than a step under where the host fell
            // behind, and past it a step at a time.
            let most = match this.fell_at {
                Some(at) => most.min(at as f64 / FINE_STEP / c).max(FINE_STEP),
                None => most,
            };
            clamp(c * (m.refresh / fps).clamp(FINE_STEP, most))
        };
        let down = |this: &mut Self, fps: f64| {
            // Staying, it goes on from the frame rate judged, not from the
            // last reading: one that ran low would read as frames lost.
            if current <= base {
                return hold_drawing(this, fps, clamp(c), HOLD_WINDOWS, true);
            }
            // A step that would pass the floor stops at it. At the floor,
            // trying more instead, the only way left to go, would climb.
            let to = match this.floor {
                Some((floor, _)) if c / FINE_STEP < floor as f64 => {
                    if floor as f64 * 1.01 >= c {
                        return hold_drawing(this, fps, clamp(c), HOLD_WINDOWS, false);
                    }
                    floor as f64
                }
                _ => c / FINE_STEP,
            };
            this.step = Step::Lowered {
                from: current,
                fps,
                sum: 0.0,
                seen: 0,
                short: 0,
            };
            clamp(to)
        };
        // The step up gained nothing, and `fps` is what the program draws
        // with all it could want: the frame rate to keep, or the reckoning
        // stays under it when more speed still gains a little (Myth, whose
        // frames also wait for the card). Reckon from the speed before the
        // step, and check the reckoning with a small step up once `JUDGED`
        // measurements are in (frame rates that grow in jumps make it too
        // low).
        let overshot = |this: &mut Self, below: (u32, f64), fps: f64| {
            if !lagged && this.held.is_none_or(|r| fps >= r.fps) {
                let ran = if m.pace < KEPT_UP { c * m.pace } else { c };
                this.held = Some(Record {
                    fps,
                    at: clamp(ran),
                    climbed: 0,
                });
            }
            let (low, low_fps) = (below.0 as f64, below.1);
            // Fewer frames at more speed (`SAME`): the scene changed under
            // the step, and the two say nothing of a knee. The search goes
            // on from here as from its first measurement, or where it can't
            // (at what the host has, or behind), holds in doubt. Quake's
            // timedemo drew 40 frames a second at 80,000 and 36 at 139,000,
            // and the knee reckoned from the two held it at 88,000 for the
            // rest of the demo, where it draws 70 at 190,000 (#1160).
            let fell = fps < low_fps * (1.0 - SAME);
            if fell && m.pace >= KEPT_UP && current < top {
                return up(this, FIRST_STEP, (current, fps));
            }
            this.unsure = fell;
            // A step that drew more frames per instruction than the speed
            // below (another scene, `LOADS`) puts the knee at its own speed,
            // which the clamp does.
            let knee = (low * fps / low_fps).clamp(low, c);
            hold(this, knee * HEADROOM, JUDGED, true)
        };
        let here = (current, fps);
        // More frames per instruction than at `(speed, fps)`: another scene
        // (`LOADS`).
        let lighter = |(speed, rate): (u32, f64)| fps / rate > c / speed as f64 * (1.0 + AGREE);
        match self.step {
            // Behind once, as in a hold, says nothing of the speed.
            Step::Scarce if m.pace < KEPT_UP => current,
            Step::Start | Step::Scarce => up(self, FIRST_STEP, here),
            Step::Raised {
                from, fps: before, ..
            } if current > from && (lighter((from, before)) || (was_loaded && m.io < LOADS)) => {
                up(self, FIRST_STEP, here)
            }
            Step::Raised { from, fps: before, below } if current > from => {
                if fps / before >= (c / from as f64).powf(FOLLOWS) {
                    up(self, FIRST_STEP, (from, before))
                } else if c <= from as f64 * FINE_STEP * 1.01 {
                    // A small step that gained nothing: where it came
                    // from was enough. One that drew a fifth fewer frames
                    // (`DROPPED`), which more speed doesn't do, landed in a
                    // heavier scene: the hold keeps what `from` drew to
                    // judge by, and a heavier scene that lasts searches
                    // again from it, as for a step down.
                    if fps < before * DROPPED {
                        return hold_drawing(self, before, clamp(from as f64), HOLD_WINDOWS, false);
                    }
                    hold(self, from as f64, HOLD_WINDOWS, false)
                } else if current > top || m.pace < KEPT_UP {
                    overshot(self, below, fps)
                } else {
                    // A big step may have gone past the point already. This
                    // measurement is the first after a change of speed, so
                    // it is the mean of two.
                    self.step = Step::Overshot {
                        below,
                        sum: fps * 2.0,
                        seen: 2,
                    };
                    current
                }
            }
            Step::Overshot { below, sum, seen } if current > below.0 => {
                let (sum, seen) = (sum + fps, seen + 1);
                // Not at a speed the host stopped keeping up with, or says
                // it won't: what it measured so far has to do.
                if seen < JUDGED && m.pace >= KEPT_UP && current <= top {
                    self.step = Step::Overshot { below, sum, seen };
                    return current;
                }
                overshot(self, below, sum / seen as f64)
            }
            Step::Lowered {
                from,
                fps: before,
                sum,
                seen,
                short,
            } if current < from => {
                let (sum, seen) = (sum + fps, seen + 1);
                let kept = self.to_keep(before);
                let short = short + u32::from(fps < short_of(kept));
                // A frame rate that fell by a fifth is no noise to average
                // out: the program shouldn't wait out the rest of them.
                let dropped = fps < before * DROPPED;
                // Fell by a fifth more than the speed did. In one scene,
                // less speed does that only to frames that wait for the
                // retrace, which fall to a fraction of the refresh rate
                // (60 to 30), and `from` gets them back.
                let heavier = fps < before * (c / from as f64) * DROPPED;
                // A retrace the program let pass while it polled for it
                // (`missed`), or worked through (`overran`), lost a frame
                // to the step, whatever the frame rate reads: back to
                // `from`, as for a step that lost frames, and steps down
                // stop a step above this one.
                if lost && !lagged {
                    let left = HOLD_WINDOWS << self.backoffs;
                    self.backoffs = (self.backoffs + 1).min(MOST_BACKOFFS);
                    let least = self.lost_retraces_at(current, losses_recur, top);
                    let back = clamp((from as f64).max(least));
                    return hold_drawing(self, before, back, left, true);
                }
                if seen < JUDGED && !dropped {
                    self.step = Step::Lowered {
                        from,
                        fps: before,
                        sum,
                        seen,
                        short,
                    };
                    return current;
                }
                let fps = sum / seen as f64;
                if fps >= kept * KEPT {
                    self.held = self.held.map(|r| Record {
                        at: current,
                        climbed: 0,
                        ..r
                    });
                    down(self, fps)
                } else if !heavier && (current as f64) * FINE_STEP * 1.01 < from as f64 {
                    // The host's estimate took the step further than a step
                    // (`clamp`), as it can while the program waits for the
                    // display: what so much less speed lost says nothing of
                    // a step's, and is no loss to back off from. Its frame
                    // rate gives the knee, as for a step that lost frames.
                    // Frames that fell by a fifth more than the speed did
                    // (`heavier`) go on below instead, to hold at `from`
                    // with the frame rate it drew, so that a heavier scene
                    // reads as one. A knee reckoned from such a reading is
                    // past `from` anyway. Oni went from 60 frames a second,
                    // mostly halted, to 7 when its level started, during a
                    // step from 56,895 to 48,952, and the hold measured
                    // afresh took the 21 it drew at 112,500, the CPU
                    // model's least speed, for its own, and climbed a step
                    // at a time from there.
                    let knee = (c * before / fps).clamp(c, from as f64);
                    hold(self, knee * HEADROOM, HOLD_WINDOWS, true)
                } else {
                    let left = HOLD_WINDOWS << self.backoffs;
                    self.backoffs = (self.backoffs + 1).min(MOST_BACKOFFS);
                    let least = if short >= LASTS {
                        self.lost_frames(current, TWO_STEPS, top)
                    } else {
                        if dropped {
                            self.fell = Some((current, LASTS - short));
                        }
                        if short >= SEEN_TWICE {
                            self.lost_frames(current, FINE_STEP, top);
                        }
                        0.0
                    };
                    if fps >= before * KEPT || dropped {
                        // Only the held frame rate stopped it, or a fall by
                        // a fifth, more than a step takes (Doom's screen
                        // wipe): `from` kept enough of that, and a knee
                        // reckoned from this step would put the hold above
                        // it, a little more each time. The hold starts from
                        // what `from` drew, so that a scene that got heavier
                        // during the step reads as one (`DROPPED`): measured
                        // afresh, the fall would be its frame rate to hold.
                        let back = clamp((from as f64).max(least));
                        hold_drawing(self, before, back, left, true)
                    } else {
                        let knee = (c * before / fps).clamp(c, from as f64);
                        hold(self, (knee * HEADROOM).max(least), left, true)
                    }
                }
            }
            Step::Hold {
                fps: held,
                left,
                more,
                recent: before,
                seen: seen_before,
                dipped,
            } => {
                let held = if held.is_nan() { fps } else { held };
                let mut least = 0.0;
                if let Some((speed, short)) = self.fell.take()
                    && fps < short_of(self.to_keep(held))
                {
                    if short > 1 {
                        self.fell = Some((speed, short - 1));
                        self.lost_frames(speed, FINE_STEP, top);
                    } else {
                        least = self.lost_frames(speed, TWO_STEPS, top);
                    }
                }
                // A retrace missed while polling for it (`missed`), or
                // worked through (`overran`): the speed loses frames too
                // few for the frame rate to show, up a step, and steps down
                // stop there.
                if lost && !lagged {
                    least = least.max(self.lost_retraces_at(current, losses_recur, top));
                }
                let recent = if before.is_nan() {
                    fps
                } else {
                    before * 0.75 + fps * 0.25
                };
                let seen = seen_before + 1;
                let low = (recent + fps) / 2.0 < held * DROPPED;
                if low && dipped == 0 {
                    self.step = Step::Hold {
                        fps: held,
                        left,
                        more,
                        recent: before,
                        seen: seen_before,
                        dipped: JUDGED,
                    };
                    // A fall that lasted goes up to its floor all the same.
                    return current.max(clamp(least));
                }
                if low {
                    // A heavier scene: what the last one held at says
                    // nothing of it.
                    self.held = None;
                    self.backoffs = 0;
                    self.fell = None;
                    self.least_held = None;
                    self.probe_misses = 0;
                    self.even_done = [false; 2];
                    self.unsure = false;
                    if !lagged && self.lagged.is_some() && current >= top && top < host_top {
                        let most = (top as f64 * HEAVIER) as u32;
                        self.lagged = (most < host_top).then_some(Limit {
                            most,
                            left: self.lag_wait,
                            back: self.lagged.and_then(|limit| limit.back),
                        });
                        self.step = Step::Raised { from: current, fps, below: here };
                        let more = c * (m.refresh / fps).clamp(FINE_STEP, FIRST_STEP);
                        return (more.round() as u32).clamp(base, most.min(host_top));
                    }
                    return up(self, FIRST_STEP, here);
                }
                if c < least {
                    return hold_drawing(self, held, clamp(least), left, more);
                }
                let record = Record {
                    fps: recent,
                    at: current,
                    climbed: 0,
                };
                let fewer = |r: Record| recent < r.fps * KEPT && seen >= JUDGED;
                // Fewer frames from a program that sits halted (`WAITS`)
                // came from what it waited for, not from the speed.
                let climbs = |r: Record| fewer(r) && !waits;
                match self.held {
                    // Fewer frames than the record's speed drew: back to
                    // it, or further up if it is there, and down from
                    // there as far as that keeps them.
                    Some(r) if climbs(r) && current < r.at.min(top) => {
                        return hold(self, r.at as f64, JUDGED, false);
                    }
                    Some(r) if climbs(r) && r.climbed < CLIMBS && current < top => {
                        let at = clamp(c * FINE_STEP);
                        self.held = Some(Record {
                            at,
                            climbed: r.climbed + 1,
                            ..r
                        });
                        return hold(self, at as f64, JUDGED, false);
                    }
                    // One measurement is no record, as for steps down.
                    _ if lagged || seen < JUDGED => {}
                    None => self.held = Some(record),
                    Some(r) if fewer(r) && current >= r.at.min(host_top) => {
                        self.held = Some(record);
                    }
                    Some(r) if recent * KEPT > r.fps => self.held = Some(record),
                    // It draws the record's frames here, where the reckoning
                    // put it, as a step down would have shown. Left at the
                    // step that went too far, a frame rate that falls short
                    // later goes back up there, and takes minutes to come
                    // down.
                    Some(r) if !fewer(r) && current < r.at => {
                        self.held = Some(Record {
                            at: current,
                            climbed: 0,
                            ..r
                        });
                    }
                    Some(_) => {}
                }
                if seen >= JUDGED
                    && let Some(r) = self.held
                {
                    let least = self.least_held.map_or(r.at, |least| least.min(r.at));
                    self.least_held = Some(least);
                }
                // Frames predicted late too often here (`UNEVEN`), from
                // the intervals pooled: up to the least speed they are
                // predicted under the line at, if the host has room for
                // it, as for probes. Where none is, more speed isn't what
                // they need.
                let room = (host_max as f64 / STALLED).min(top as f64);
                if !self.even_done[kind]
                    && !lagged
                    && m.pace >= KEPT_UP
                    && self.fell_at.is_none()
                    && let Some((to, late)) = self.evened_to(c, kind)
                    && to <= room
                {
                    self.even_from.get_or_insert(current);
                    self.step = Step::Evened {
                        from: current,
                        fps: recent,
                        late,
                        polls: kind == 1,
                        idle: 0,
                    };
                    return clamp(to);
                }
                // A probe up (`PROBE_STEP`), to no more than the frames short
                // of the target ask for, or the host has room for.
                self.probe_wait = self.probe_wait.saturating_sub(1);
                let short = m.refresh / recent;
                let to = (c * short.min(PROBE_STEP))
                    .min(host_max as f64 / STALLED)
                    .min(top as f64);
                let probe = self.unsure
                    && self.probe_wait == 0
                    && seen >= JUDGED
                    && to >= c * TWO_STEPS
                    && m.halted < SPARE
                    && !lagged
                    && m.pace >= KEPT_UP
                    && self.lagged.is_none()
                    && self.fell_at.is_none();
                if probe {
                    self.step = Step::Probed {
                        from: current,
                        fps: recent,
                        sum: 0.0,
                        seen: 0,
                        loaded: 0,
                    };
                    return clamp(to);
                }
                if left > 1 {
                    self.step = Step::Hold {
                        fps: held,
                        left: left - 1,
                        more,
                        recent,
                        seen,
                        dipped: dipped.saturating_sub(1),
                    };
                    current
                } else if more {
                    up(self, FINE_STEP, here)
                } else {
                    down(self, recent)
                }
            }
            Step::Probed {
                from,
                fps: before,
                sum,
                seen,
                loaded,
            } if current > from => {
                // A load (`LOADS`), or the measurement after one: its frames
                // are another scene's, and say nothing of the speed, so the
                // mean leaves it out. Rage of Mages 2 streams 130 to 470 KB a
                // second in play, and a probe that one such measurement
                // ended went back from 25 frames a second at 215,000 to 13
                // at 112,500. A load that lasts `JUDGED` measurements ends
                // the probe, which waits, and missed nothing.
                if m.io >= LOADS || was_loaded {
                    let loaded = loaded + 1;
                    if loaded >= JUDGED {
                        self.probe_wait = HOLD_WINDOWS << self.probe_misses;
                        return hold_drawing(self, before, clamp(from as f64), HOLD_WINDOWS, false);
                    }
                    self.step = Step::Probed {
                        from,
                        fps: before,
                        sum,
                        seen,
                        loaded,
                    };
                    return current;
                }
                // Behind: the host can't run the probe now.
                if m.pace < KEPT_UP {
                    self.probe_missed();
                    return hold_drawing(self, before, clamp(from as f64), HOLD_WINDOWS, false);
                }
                let (sum, seen) = (sum + fps, seen + 1);
                if seen < JUDGED {
                    self.step = Step::Probed {
                        from,
                        fps: before,
                        sum,
                        seen,
                        loaded,
                    };
                    return current;
                }
                let fps = sum / seen as f64;
                if fps >= before * (c / from as f64).powf(FOLLOWS) {
                    if self.held.is_none_or(|r| fps >= r.fps) {
                        self.held = Some(Record {
                            fps,
                            at: current,
                            climbed: 0,
                        });
                    }
                    return hold_drawing(self, fps, current, HOLD_WINDOWS, false);
                }
                self.probe_missed();
                hold_drawing(self, before, clamp(from as f64), HOLD_WINDOWS, false)
            }
            Step::Evened {
                from,
                fps: before,
                late: was,
                polls,
                idle,
            } if current > from => {
                // Behind: the host can't run it now, and its hitches move
                // the flips.
                if lagged || m.pace < KEPT_UP {
                    self.even_done[usize::from(polls)] = true;
                    return hold_drawing(self, before, clamp(from as f64), HOLD_WINDOWS, false);
                }
                // A scene that brings no intervals of the step's kind (it
                // polls where play didn't, or the other way round, or it
                // copies its frames) holds the search at the step's speed
                // while it waits, whatever its frames ask for. After
                // `HOLD_WINDOWS` of them in a row, the step is judged on
                // what it measured, as one the search cut short.
                let idle = if m.paced > 0 && kind == usize::from(polls) {
                    0
                } else {
                    idle + 1
                };
                if paced < PACED_FLIPS && idle >= HOLD_WINDOWS {
                    return if self.evened_held(current, was) {
                        hold_drawing(self, fps, current, HOLD_WINDOWS, false)
                    } else {
                        hold_drawing(self, before, clamp(from as f64), HOLD_WINDOWS, false)
                    };
                }
                if paced < PACED_FLIPS {
                    self.step = Step::Evened {
                        from,
                        fps: before,
                        late: was,
                        polls,
                        idle,
                    };
                    return current;
                }
                // Not closer to the line than to the share predicted
                // before, in the logarithm: the late frames come whatever
                // the speed, and the step goes back. The share here is
                // measured over few intervals, so a step can miss on noise:
                // until one has gained, the search starting over tries
                // again (`even_done`). Otherwise they came from too little
                // speed, and this is the least speed for the program
                // (`even_at`). The hold steps again if the pool, with this
                // speed's intervals in it, still predicts it over the line
                // (one window here can miss a burst of late frames).
                if late > (was * UNEVEN).sqrt() {
                    self.even_done[usize::from(polls)] = true;
                    return hold_drawing(self, before, clamp(from as f64), HOLD_WINDOWS, false);
                }
                self.even_at = Some(current.max(self.even_at.unwrap_or(0)));
                hold_drawing(self, fps, current, HOLD_WINDOWS, false)
            }
            // The speed changed from elsewhere: measure from here.
            Step::Raised { .. }
            | Step::Overshot { .. }
            | Step::Lowered { .. }
            | Step::Probed { .. }
            | Step::Evened { .. } => up(self, FIRST_STEP, here),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: u32 = 800_000;

    /// A search past the measurements right after its start (`FRESH`),
    /// for tests of the limits that lag sets.
    fn past_start(mut auto: AutoSpeed) -> AutoSpeed {
        auto.since_reset = FRESH;
        auto
    }

    /// A limit at `most` with `left` windows to its trial, and no speed to
    /// go back to.
    fn limit(most: u32, left: u32) -> Option<Limit> {
        Some(Limit {
            most,
            left,
            back: None,
        })
    }

    /// A measurement without frames, of a program that keeps real time.
    const STILL: Measurement = Measurement {
        fps: None,
        shown: 0.0,
        polling: 0.0,
        halted: 0.0,
        output: 0.0,
        io: 0.0,
        refresh: 70.0,
        pace: 1.0,
        missed: 0,
        overran: 0,
        late: 0.0,
        paced: 0,
        ahead: [0.0; AHEAD.len()],
        follows: 0.0,
        spread: 0.0,
    };

    /// A game that draws `per_cycle` frames a second for each instruction
    /// per ms, up to `cap` frames a second.
    fn game(per_cycle: f64, cap: f64) -> impl Fn(u32) -> Measurement {
        move |speed| Measurement {
            fps: Some((speed as f64 * per_cycle).min(cap)),
            shown: 0.0,
            polling: 0.0,
            halted: 0.0,
            output: 0.0,
            io: 0.0,
            refresh: 70.0,
            pace: 1.0,
            missed: 0,
            overran: 0,
            late: 0.0,
            paced: 0,
            ahead: [0.0; AHEAD.len()],
            follows: 0.0,
            spread: 0.0,
        }
    }

    /// The speeds `auto` runs `program` at, one a measurement.
    fn run(program: impl Fn(u32) -> Measurement, protected: bool, measurements: usize) -> Vec<u32> {
        let mut auto = AutoSpeed::new(3000, None);
        let mut speed = 3000;
        (0..measurements)
            .map(|_| {
                speed = auto.decide(speed, &program(speed), protected, HOST);
                speed
            })
            .collect()
    }

    /// The speeds a range runs `program` at on a host that runs `host`
    /// instructions per ms in each measurement: what it gets of each, and
    /// what it estimates of the host with the reserve taken off.
    fn play(
        auto: &mut AutoSpeed,
        mut speed: u32,
        program: impl Fn(usize) -> Measurement,
        host: impl Fn(usize) -> u32,
        measurements: usize,
    ) -> Vec<u32> {
        (0..measurements)
            .map(|i| {
                let pace = (host(i) as f64 / speed as f64).min(1.0);
                let m = Measurement { pace, ..program(i) };
                speed = auto.decide(speed, &m, true, (host(i) as f64 * 0.85) as u32);
                speed
            })
            .collect()
    }

    fn ranged(minimum: u32, ideal: u32) -> AutoSpeed {
        let mut auto = AutoSpeed::new(3000, None);
        auto.set_range(SpeedRange::new(minimum, ideal).unwrap());
        auto
    }

    /// Frames at half the display's rate, whatever the speed.
    fn plays(_: usize) -> Measurement {
        game(0.0, 0.0)(0).with_fps(Some(30.0))
    }

    impl Measurement {
        fn with_fps(self, fps: Option<f64>) -> Self {
            Self { fps, ..self }
        }

        fn with_io(self, io: f64) -> Self {
            Self { io, ..self }
        }
    }

    /// `auto` would stay at the real-mode speed of 3000 for a program that
    /// draws no frames, and go past the ideal for one that draws few.
    #[test]
    fn a_range_runs_at_its_ideal_on_a_host_that_has_it() {
        for fps in [None, Some(5.0), Some(500.0)] {
            for protected in [false, true] {
                let mut auto = ranged(10_000, 60_000);
                auto.set_real_most(Some(52_800));
                auto.set_protected_least(112_500);
                let m = plays(0).with_fps(fps);
                let mut speed = 10_000;
                for _ in 0..40 {
                    speed = auto.decide(speed, &m, protected, HOST);
                }
                assert_eq!(speed, 60_000, "{fps:?} {protected}");
            }
        }
    }

    /// Turbo Pascal's CRT unit fails from about 330,000 on, whatever the
    /// range's ideal. A minimum over the limit was asked for.
    #[test]
    fn an_old_program_gets_a_range_only_up_to_its_limit() {
        let m = plays(0);
        for (minimum, most) in [(10_000, REAL_HOST_MOST), (250_000, 250_000)] {
            let mut auto = ranged(minimum, 600_000);
            assert_eq!(auto.decide(600_000, &m, false, HOST), 600_000);
            auto.set_old_most(Some(REAL_HOST_MOST));
            let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
            cpu.bus.set_cycles_per_ms(600_000);
            assert_eq!(auto.update(&cpu.bus, false, HOST, 0), Some(most), "at once");
            let mut speed = minimum;
            for _ in 0..40 {
                speed = auto.decide(speed, &m, false, HOST);
                assert!(speed <= most, "{speed}");
            }
            assert_eq!(speed, most);
        }
    }

    #[test]
    fn a_range_holds_what_the_host_has_under_its_ideal() {
        let mut auto = ranged(10_000, 60_000);
        let speeds = play(&mut auto, 10_000, plays, |_| 40_000, 200);
        let late = speeds[4..].iter().filter(|&&s| s > 42_000).count();
        assert!(late <= 10, "{speeds:?}");
        assert!(speeds[4..].iter().all(|&s| s >= 28_000), "{speeds:?}");
        let held = auto.played.held().unwrap();
        assert!((28_000..=40_000).contains(&held), "{held}");
    }

    /// A quiet scene, a heavy one in which the host runs half as many
    /// instructions, and a quiet one again.
    #[test]
    fn a_range_follows_a_heavy_scene_down_and_up_again() {
        let mut auto = ranged(10_000, 60_000);
        let host = |i| if (60..160).contains(&i) { 30_000 } else { 90_000 };
        let speeds = play(&mut auto, 10_000, plays, host, 260);
        assert!(speeds[10..60].iter().all(|&s| s == 60_000), "{speeds:?}");
        assert!(speeds[66..160].iter().all(|&s| s <= 35_000), "{speeds:?}");
        assert!(speeds[200..].iter().all(|&s| s == 60_000), "{speeds:?}");
        // The next start goes by the heavy scene.
        assert!(auto.played.held().unwrap() <= 35_000);
    }

    #[test]
    fn a_remembered_speed_that_is_wrong_is_left_in_seconds() {
        // Far too high: a handheld on its battery now.
        let mut auto = ranged(10_000, 60_000);
        auto.start_from(55_000);
        let speeds = play(&mut auto, 55_000, plays, |_| 20_000, 60);
        assert!(speeds[5..].iter().all(|&s| s <= 23_500), "{speeds:?}");
        // Far too low, 20 measurements of half a second.
        for host in [70_000, 100_000, 800_000] {
            let mut auto = ranged(10_000, 60_000);
            auto.start_from(12_000);
            let speeds = play(&mut auto, 12_000, plays, |_| host, 60);
            assert!(speeds[20..].iter().all(|&s| s >= 50_000), "{host}: {speeds:?}");
        }
        // Right: it stays, and what the host's estimate says of a quiet
        // start doesn't take it up at once.
        let mut auto = ranged(10_000, 60_000);
        auto.start_from(26_000);
        let speeds = play(&mut auto, 26_000, plays, |_| 90_000, 6);
        assert_eq!(speeds, [26_000; 6]);
    }

    /// A host too slow for the minimum: the speed stays there, and the
    /// player is told once, after 10 s of play.
    #[test]
    fn a_range_never_goes_under_its_minimum() {
        // Of its 30 frames a second, the host shows 20.
        let shows = |i| Measurement { shown: 20.0, ..plays(i) };
        let mut auto = ranged(20_000, 60_000);
        let speeds = play(&mut auto, 20_000, shows, |_| 14_000, 19);
        assert!(speeds.iter().all(|&s| s >= 20_000), "{speeds:?}");
        assert_eq!(auto.runs_badly, None);
        let speeds = play(&mut auto, 20_000, shows, |_| 14_000, 200);
        assert!(speeds.iter().all(|&s| s >= 20_000), "{speeds:?}");
        let badly = auto.runs_badly.take().unwrap();
        assert!((13_000..=15_000).contains(&badly.held), "{badly:?}");
        assert!(badly.minimum == 20_000 && (0.69..0.71).contains(&badly.pace), "{badly:?}");
        // A second of the game takes the host longer than a second.
        assert!((13.5..=14.5).contains(&badly.pictures.unwrap()), "{badly:?}");
        play(&mut auto, 20_000, plays, |_| 14_000, 200);
        assert_eq!(auto.runs_badly, None);
    }

    /// A host that holds the range isn't told of, with dips of 3 s and heavy
    /// scenes of 8 s each minute for half an hour: at its ideal, where it
    /// only just holds the minimum, and where it is always 6 % late.
    #[test]
    fn a_game_that_holds_its_range_is_not_told_of() {
        for holds in [300_000, 51_000, 47_000] {
            let mut auto = ranged(50_000, 100_000);
            let host = |i| match i % 120 {
                30..36 | 80..96 => 30_000,
                _ => holds,
            };
            let mut speed = 50_000;
            for i in 0..3600 {
                speed = play(&mut auto, speed, plays, |_| host(i), 1)[0];
                assert_eq!(auto.runs_badly, None, "{holds}: {i}");
            }
        }
    }

    /// Heavy scenes minutes apart don't add up where the play between them
    /// reads from a drive, and the numbers told are of the play behind.
    #[test]
    fn play_on_time_ends_the_count_of_the_play_behind() {
        let reads = |_| Measurement { io: 1.5 * WORKING, ..plays(0) };
        let mut auto = ranged(50_000, 100_000);
        for _ in 0..20 {
            play(&mut auto, 50_000, plays, |_| 30_000, 16);
            play(&mut auto, 50_000, reads, |_| 300_000, 120);
        }
        assert_eq!(auto.runs_badly, None);
        let mut auto = ranged(10_000, 60_000);
        play(&mut auto, 10_000, plays, |_| 6_000, 12);
        play(&mut auto, 60_000, plays, |_| 90_000, 6);
        assert_eq!(auto.runs_badly, None);
        play(&mut auto, 10_000, plays, |_| 6_000, 20);
        let badly = auto.runs_badly.unwrap();
        assert!((5_900..=6_100).contains(&badly.held), "{badly:?}");
        assert!((0.59..0.61).contains(&badly.pace), "{badly:?}");
    }

    /// Nor is a game that reads a sound of 16 KB every 2 s a film, and a load
    /// on time doesn't end the count of the play before it.
    #[test]
    fn sounds_and_loads_do_not_hide_play_behind() {
        let sounds = |i| plays(i).with_io(if i % 4 == 0 { WORKING } else { 0.0 });
        let mut auto = ranged(20_000, 60_000);
        play(&mut auto, 20_000, sounds, |_| 14_000, 24);
        assert!(auto.runs_badly.is_some());
        let mut auto = ranged(20_000, 60_000);
        let loads = |_| plays(0).with_fps(None).with_io(2.0 * LOADS);
        play(&mut auto, 20_000, plays, |_| 14_000, 16);
        play(&mut auto, 20_000, loads, |_| 90_000, 16);
        // It may be a film for 7 s after.
        play(&mut auto, 20_000, plays, |_| 14_000, 26);
        assert!(auto.runs_badly.is_some());
    }

    /// Nor does what a game reads as it is played put the warning of its
    /// other play off, or change the numbers told: 10 s of it are enough
    /// after scenes that streamed, and a load on time that draws a bar right
    /// after a click doesn't end the count of the play before it.
    #[test]
    fn what_a_played_game_reads_does_not_hide_its_other_play_behind() {
        let reads = |io: f64| move |i| plays(i).with_io(io);
        // The measurement in which the player, who plays all along, is told.
        let told = |auto: &mut AutoSpeed, program: &dyn Fn(usize) -> Measurement, host, windows| {
            (0..windows).find(|_: &u32| {
                auto.acted = true;
                play(auto, 20_000, program, |_| host, 1);
                auto.runs_badly.is_some()
            })
        };
        let mut auto = ranged(20_000, 60_000);
        assert_eq!(told(&mut auto, &reads(4.0 * WORKING), 8_000, 40), None);
        assert_eq!(told(&mut auto, &plays, 60_000, 36), None);
        assert_eq!(told(&mut auto, &plays, 14_000, 40), Some(19));
        let badly = auto.runs_badly.unwrap();
        assert!((0.69..0.71).contains(&badly.pace), "{badly:?}");
        let mut auto = ranged(20_000, 60_000);
        assert_eq!(told(&mut auto, &plays, 14_000, 16), None);
        assert_eq!(told(&mut auto, &reads(2.0 * LOADS), 90_000, 16), None);
        // It may be a film for 7 s after.
        assert!(told(&mut auto, &plays, 14_000, 26).is_some());
    }

    /// Pictures counted in two of three measurements are two thirds as many
    /// a second, and in one of four too few to tell of.
    #[test]
    fn the_pictures_of_a_game_that_runs_badly_are_those_of_all_its_time() {
        let told = |counts: fn(usize) -> bool| {
            let mut auto = ranged(20_000, 60_000);
            let shows = |i: usize| Measurement {
                shown: if counts(i) { 20.0 } else { 0.0 },
                ..plays(i)
            };
            play(&mut auto, 20_000, shows, |_| 14_000, 60);
            auto.runs_badly.unwrap().pictures
        };
        let most = told(|i| i % 3 != 0).unwrap();
        assert!((8.5..=10.0).contains(&most), "{most}");
        assert_eq!(told(|i| i % 4 == 0), None);
    }

    /// A game that only redraws parts of the screen has no frames to count,
    /// and is told of all the same.
    #[test]
    fn a_game_without_frames_that_draws_is_told_of() {
        let mut auto = ranged(20_000, 60_000);
        auto.drawing = true;
        play(&mut auto, 20_000, |_| plays(0).with_fps(None), |_| 14_000, 60);
        assert_eq!(auto.runs_badly.unwrap().pictures, None);
    }

    /// Loads and films behind at the minimum aren't told of, and don't hide
    /// that the play between them is.
    #[test]
    fn only_play_behind_at_the_minimum_is_told_of() {
        let loads = |_| Measurement { io: LOADS, ..plays(0) };
        let film = |_| Measurement { io: 2.0 * WORKING, ..plays(0).with_fps(Some(12.0)) };
        let unpacks = |_| plays(0).with_fps(None);
        // One of 150 KB a second that fills a buffer every 6 s.
        let buffered = |i| film(i).with_io(if i % 12 == 0 { 1_800_000.0 } else { 0.0 });
        for program in [&loads as &dyn Fn(usize) -> Measurement, &film, &unpacks, &buffered] {
            let mut auto = ranged(20_000, 60_000);
            play(&mut auto, 20_000, program, |_| 14_000, 100);
            assert_eq!(auto.runs_badly, None);
            let between = |i| if i % 40 < 12 { program(i) } else { plays(i) };
            play(&mut auto, 20_000, between, |_| 14_000, 100);
            assert!(auto.runs_badly.is_some());
        }
    }

    /// A game that streams its level as it is played is told of, after 30 s:
    /// Giants: Citizen Kabuto reads 130 to 480 KB a second and draws 15
    /// pictures at 0.53 of real time on an RG Vita Pro.
    #[test]
    fn a_game_that_streams_while_it_is_played_is_told_of() {
        for io in [130.0 * 1024.0, 480.0 * 1024.0] {
            // The player does something every five seconds of the game. One
            // that only redraws parts of the screen has no frames to count.
            let told = |host, fps: Option<f64>| {
                let streams = |i| plays(i).with_io(io).with_fps(fps);
                let mut auto = ranged(200_000, 650_000);
                auto.drawing = fps.is_none();
                (0..1000).find(|i| {
                    auto.acted |= i % 10 == 0;
                    play(&mut auto, 200_000, streams, |_| host, 1);
                    auto.runs_badly.is_some()
                })
            };
            for fps in [Some(15.0), None] {
                let after = told(106_000, fps).unwrap();
                assert!((59..66).contains(&after), "{io} {fps:?}: {after}");
                // On a computer that holds the range, it isn't.
                assert_eq!(told(230_000, fps), None, "{io} {fps:?}");
            }
        }
    }

    /// A key counts for 10 s of the player's time. A late film with one every
    /// 13 s isn't play, and it is with one every 7 s: at 0.3 of its speed,
    /// where a measurement takes 0.7 s, and at 0.6, where it takes 0.8.
    #[test]
    fn a_key_counts_for_as_long_as_the_player_sees() {
        let film = |i| plays(i).with_io(4.0 * WORKING);
        for (host, every, told) in [
            (60_000, 18, false),
            (60_000, 10, true),
            (120_000, 16, false),
            (120_000, 9, true),
        ] {
            let mut auto = ranged(200_000, 650_000);
            for i in 0..200 {
                auto.acted |= i % every == 0;
                play(&mut auto, 200_000, film, |_| host, 1);
            }
            assert_eq!(auto.runs_badly.is_some(), told, "{host} {every}");
        }
    }

    /// A key pressed in a film, or clicks at a load that shows pictures,
    /// make neither of them play, and nor do those that skip one after the
    /// other.
    #[test]
    fn a_key_in_a_film_or_a_load_does_not_make_it_play() {
        for io in [2.0 * WORKING, 2.0 * LOADS] {
            let reads = |i| plays(i).with_io(io);
            let mut auto = ranged(20_000, 60_000);
            for i in 0..1000 {
                auto.acted |= i % 50 < 15;
                play(&mut auto, 20_000, reads, |_| 14_000, 1);
            }
            assert_eq!(auto.runs_badly, None, "{io}");
        }
    }

    /// A key, a button or a stick held and a move of the mouse are the
    /// player's play, and a worn stick at rest isn't.
    #[test]
    fn what_the_player_does_is_play() {
        use crate::joystick::{PAD_RIGHT, PadState};
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let mut auto = ranged(20_000, 60_000);
        let mut acts = |bus: &Bus| {
            auto.watch_player(bus);
            std::mem::take(&mut auto.acted)
        };
        let pad = |x, buttons| {
            Some(PadState {
                axes: [x, 0.0, 0.0, 0.0],
                buttons,
            })
        };
        assert!(!acts(bus));
        crate::keyboard::key_event(bus, 0x11, false, true, None);
        assert!(acts(bus) && acts(bus));
        crate::keyboard::key_event(bus, 0x11, false, false, None);
        assert!(!acts(bus));
        bus.mouse.buttons = 1;
        assert!(acts(bus));
        bus.mouse.buttons = 0;
        assert!(!acts(bus));
        bus.mouse.motion.0 += 3;
        assert!(acts(bus) && !acts(bus));
        for (held, x, buttons) in [(true, -0.9, 0), (true, 0.0, PAD_RIGHT), (false, 0.1, 0)] {
            bus.joystick.set_pad(0, pad(x, buttons));
            assert_eq!(acts(bus), held);
        }
    }

    /// Plain `auto` is worth trying only where it goes under the range.
    #[test]
    fn auto_is_named_only_where_it_goes_under_the_minimum() {
        for (minimum, helps) in [(6_000, false), (20_000, false), (30_000, true)] {
            let mut auto = ranged(minimum, 650_000);
            play(&mut auto, minimum, plays, |_| minimum / 2, 40);
            assert_eq!(auto.runs_badly.unwrap().auto_helps, helps, "{minimum}");
        }
        // Without frames to count, `auto` can go far under what the host has.
        let mut auto = ranged(30_000, 650_000);
        auto.drawing = true;
        let redraws = |i| plays(i).with_fps(None);
        play(&mut auto, 30_000, redraws, |_| 15_000, 40);
        assert!(!auto.runs_badly.unwrap().auto_helps);
        // A real-mode program goes down to 3000, and one written for a 386
        // to 20,000, or on that model to the 16,000 it ran.
        let mut auto = ranged(20_000, 650_000);
        let helps = |auto: &AutoSpeed, minimum| {
            auto.auto_helps(SpeedRange::new(minimum, 650_000).unwrap(), false)
        };
        assert!(helps(&auto, 3_001) && !helps(&auto, 3_000));
        auto.set_code386(CODE386);
        assert!(helps(&auto, 20_001) && !helps(&auto, 20_000));
        auto.set_real_most(crate::cpu::CpuModel::I386.auto_real_most());
        assert!(helps(&auto, 16_001) && !helps(&auto, 16_000));
    }

    /// A game's first heavy scene on a host that is `behind_ms` more behind
    /// with each frame at `speed`, with the `estimate`: the frames until it
    /// goes down, and the speed it goes to.
    fn first_scene(
        auto: &mut AutoSpeed,
        speed: u32,
        estimate: u32,
        behind_ms: u64,
    ) -> Option<(u64, u32)> {
        heavy_scene(auto, speed, estimate, |_| (16, behind_ms, 16 + behind_ms))
    }

    /// The same with the milliseconds that each frame runs, adds and works.
    /// As the program does, it drops a backlog over `MAX_LAG`.
    fn heavy_scene(
        auto: &mut AutoSpeed,
        speed: u32,
        estimate: u32,
        frames: impl Fn(u64) -> (u64, u64, u64),
    ) -> Option<(u64, u32)> {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(speed);
        let (mut behind, mut late) = (12_000_000, 12_000_000);
        (1..60).find_map(|frame| {
            let (runs, adds, works) = frames(frame);
            bus.clock.icount += runs * speed as u64;
            behind += adds * 1_000_000;
            late += adds * 1_000_000;
            if behind > MAX_LAG_NS + 12_000_000 {
                behind = 12_000_000;
            }
            let works = works * 1_000_000;
            Some((frame, auto.start_too_fast(bus, true, behind, late, works, estimate)?))
        })
    }

    /// Doom on the RG35XX Pro: 80,000 in its menu, and a scene of which the
    /// device runs 48,000. One step takes it there, within 0.2 s.
    #[test]
    fn a_start_that_falls_behind_goes_down_in_one_step() {
        let mut auto = ranged(20_000, 80_000);
        let (frames, speed) = first_scene(&mut auto, 80_000, 56_500, 11).unwrap();
        assert!(frames <= 12 && (40_000..=48_000).contains(&speed), "{frames} {speed}");
        // It holds, though the next scene's estimate reads more.
        let speeds = play(&mut auto, speed, plays, |_| 66_000, 7);
        assert!(speeds.iter().all(|&s| s == speed), "{speeds:?}");
        // A little too slow, which the search deals with.
        assert_eq!(first_scene(&mut ranged(20_000, 80_000), 80_000, 56_500, 1), None);
        // On time, nothing happens.
        assert_eq!(first_scene(&mut ranged(20_000, 80_000), 80_000, 56_500, 0), None);
        // The estimate hasn't followed the scene yet: by what the frames
        // took, a quarter too long, the device runs 64,500 of it.
        let late = first_scene(&mut ranged(20_000, 80_000), 80_000, 82_000, 4);
        assert!((52_000..=56_000).contains(&late.unwrap().1), "{late:?}");
        // Frames of 60 ms between others as it loads: no speed changes those.
        let loads = |frame| if frame % 3 == 0 { (16, 43, 59) } else { (16, 0, 14) };
        let load = heavy_scene(&mut ranged(20_000, 80_000), 80_000, 56_500, loads);
        assert_eq!(load, None);
        // The range's minimum is the least here.
        let start = first_scene(&mut ranged(45_000, 250_000), 60_000, 30_000, 4);
        assert_eq!(start.unwrap().1, 45_000);
        assert_eq!(first_scene(&mut ranged(45_000, 250_000), 45_000, 30_000, 4), None);
    }

    /// An RG35XX Pro ran Doom at 95 % of real time for 40 seconds: the
    /// estimate read 46,000 and the device held 40,400, as part of each
    /// frame is RetroArch's own. No frame is late by much, so the start's
    /// step leaves it to the search, which has to see it and slow down. In a
    /// range, only that lowers the speed here.
    #[test]
    fn a_small_steady_loss_in_a_frontend_is_noticed_and_ends() {
        let play = |holds: f64| {
            let mut auto = ranged(20_000, 60_000);
            let mut lag = crate::frontendlag::FrontendLag::default();
            lag.shown_at(Some(59.0));
            let (shown, own) = (16.95, 4.7);
            let (mut speed, mut now, mut late, mut seen) = (43_450, 0.0, 0.0, 0.0);
            // When it first slowed down, and the time lost in each half.
            let (mut slowed, mut behind) = (None, [0.0; 2]);
            while now < 60_000.0 {
                for _ in 0..30 {
                    let work = (shown - own) * speed as f64 / holds;
                    let took = (own + work).max(shown - late);
                    let ms = |ms: f64| std::time::Duration::from_secs_f64(ms / 1000.0);
                    lag.frame(ms(took), ms(work), Some(10));
                    now += took;
                    late = f64::max(late + took - shown, 0.0);
                    // RetroArch's sound buffer is empty: this is heard.
                    behind[(now >= 30_000.0) as usize] += f64::max(late - 64.0, 0.0);
                    late = late.min(64.0);
                }
                let lost = lag.lost().as_secs_f64() * 1000.0;
                let pace = 500.0 / (500.0 + lost - seen);
                seen = lost;
                let m = Measurement { pace, ..plays(0) };
                let next = auto.decide(speed, &m, true, 46_000);
                if next < speed && slowed.is_none() {
                    slowed = Some(now);
                }
                if next.abs_diff(speed) > speed / 20 {
                    lag.forget();
                }
                speed = next;
            }
            (slowed, behind)
        };
        let (slowed, behind) = play(40_400.0);
        assert!(slowed.is_some_and(|at| at < 6_000.0), "{slowed:?} {behind:?}");
        // Unnoticed, it would lose 2,600 ms in each.
        assert!(behind[0] < 750.0 && behind[1] < 300.0, "{behind:?}");
        // One that holds what the estimate says stays as it is.
        assert_eq!(play(48_000.0), (None, [0.0; 2]));
    }

    /// The device holds 44,000 and estimates 47,000, so a range's search
    /// tries too much each time. It waits longer after each fall, whether a
    /// start's step or a measurement saw it, and comes back up when the
    /// game gets lighter.
    #[test]
    fn a_range_with_an_estimate_too_high_falls_behind_ever_more_rarely() {
        let mut auto = ranged(22_000, 80_000);
        let (_, mut speed) = first_scene(&mut auto, 80_000, 29_000, 11).unwrap();
        assert_eq!(speed, 40_000);
        let mut falls = Vec::new();
        // About four minutes.
        for window in 0..480 {
            let next = play_estimated(&mut auto, speed, 44_000, 47_000, 1)[0];
            if next < speed {
                falls.push(window);
            }
            speed = next;
        }
        assert!(speed >= 38_000, "{speed}");
        let after = |from| falls.iter().filter(|&&window| window >= from).count();
        // Once a minute at the most in the end.
        assert!(after(120) <= 3 && after(300) <= 2, "{falls:?}");
        let lighter = play_estimated(&mut auto, speed, 70_000, 66_000, 300);
        assert!(lighter[299] >= 60_000, "{lighter:?}");

        // Where the start's step goes down again, the wait doubles too.
        let climbs = |windows| {
            let mut auto = ranged(22_000, 80_000);
            let (_, speed) = first_scene(&mut auto, 80_000, 29_000, 4).unwrap();
            let up = play_estimated(&mut auto, speed, 60_000, 47_000, windows);
            (auto, up)
        };
        let (mut auto, up) = climbs(12);
        first_scene(&mut auto, up[11], 47_000, 11).unwrap();
        assert_eq!(auto.lag_wait, 2 * RESUMED);
        // Without one, it goes no further than the estimate, which has
        // caught up.
        let (_, up) = climbs(20);
        assert!(up[19] > 46_000 && up.iter().all(|&s| s <= 47_000), "{up:?}");
    }

    /// A game at 60,000, which the host holds, right after a stall of about
    /// a second and the return to that speed.
    fn back_after_a_stall() -> AutoSpeed {
        let mut auto = ranged(20_000, 60_000);
        let mut speed = play_estimated(&mut auto, 60_000, 60_000, 60_000, 60)[59];
        assert_eq!(speed, 60_000);
        for _ in 0..2 {
            let m = Measurement { pace: 0.4, ..plays(0) };
            speed = auto.decide(speed, &m, true, 60_000);
        }
        assert!(speed < 30_000, "{speed}");
        for _ in 0..12 {
            speed = play_estimated(&mut auto, speed, 60_000, 60_000, 1)[0];
            if speed == 60_000 {
                return auto;
            }
        }
        panic!("still at {speed}");
    }

    /// A small hitch then is judged by its own loss. It took the speed to the
    /// stall's limit again, under half, for half a minute.
    #[test]
    fn a_hitch_after_a_stall_does_not_bring_the_stalls_limit_back() {
        let mut auto = back_after_a_stall();
        let mut speed = 60_000;
        let mut window = |pace| {
            let m = Measurement { pace, ..plays(0) };
            speed = auto.decide(speed, &m, true, 60_000);
            speed
        };
        window(1.0);
        let after = window(0.82);
        assert!((50_000..60_000).contains(&after), "{after}");
        for _ in 0..12 {
            let speed = window(1.0);
            assert!(speed >= 50_000, "{speed}");
        }
    }

    /// Where the scene is too heavy for the speed that is back, it still
    /// comes down in a few measurements, whatever the estimate says.
    #[test]
    fn a_heavier_scene_after_a_stall_brings_the_speed_down() {
        for estimate in [35_000, 60_000] {
            let mut auto = back_after_a_stall();
            let speeds = play_estimated(&mut auto, 60_000, 35_000, estimate, 9);
            let down = speeds[3..].iter().all(|&speed| speed <= 36_000);
            assert!(down, "{estimate}: {speeds:?}");
        }
    }

    /// The seconds at which a loss of 50 ms was counted in play, and when the
    /// speed first goes down, if it does: a measurement takes 0.58 s.
    fn slow_loss(pieces: &[f64]) -> Option<(f64, u32)> {
        let mut auto = ranged(22_000, 80_000);
        play_estimated(&mut auto, 48_000, 80_000, 48_000, 20);
        let mut speed = 48_000;
        (0..90).find_map(|window| {
            let (from, to) = (14.0 + window as f64 * 0.58, 14.58 + window as f64 * 0.58);
            let lost = pieces.iter().filter(|&&at| (from..to).contains(&at)).count();
            let m = Measurement { pace: 0.58 / (0.58 + lost as f64 * 0.05), ..plays(0) };
            speed = auto.decide(speed, &m, true, 48_000);
            (speed < 48_000).then_some((to, speed))
        })
    }

    /// Doom on an RG35XX Pro in a range, as its recorded frames are counted:
    /// three runs that lost 1.0 to 1.2 % go down within 15 s, by about 7 %.
    /// Runs in full time have up to two such pieces and stay as they are.
    #[test]
    fn a_small_loss_that_goes_on_lowers_a_range() {
        for run in [
            [20.0, 23.0, 25.0, 27.0, 28.0, 31.0],
            [20.0, 22.0, 24.0, 26.0, 27.0, 33.0],
            [20.0, 21.0, 23.0, 39.0, 41.0, 46.0],
        ] {
            let (at, speed) = slow_loss(&run).unwrap();
            assert!(at < 29.0 && (43_500..46_000).contains(&speed), "{at} {speed}");
        }
        for run in [&[][..], &[59.0], &[37.0, 56.0], &[44.0, 48.0], &[20.5, 21.5]] {
            assert_eq!(slow_loss(run), None, "{run:?}");
        }
        // Without a range, a loss under a twentieth sets no limit.
        let mut auto = AutoSpeed::new(3000, None);
        let m = Measurement { pace: 0.98, ..plays(0) };
        for _ in 0..100 {
            auto.decide(48_000, &m, true, 48_000);
        }
        assert!(auto.lagged.is_none() && auto.even == 1.0);
    }

    /// The same device for four minutes: it loses 0.2 % up to 95 % of the
    /// estimate, 1.3 % at it and 2.8 % at 5 % over it, in pieces of 50 ms.
    #[test]
    fn a_range_plays_within_half_a_percent_of_real_time() {
        let mut auto = ranged(22_000, 80_000);
        let (mut speed, mut owed, mut lost, mut ran) = (48_000, 0.0, 0.0, 0.0);
        let windows = 410;
        for window in 0..windows {
            let estimate = 48_000 + [0, 700, -900, 300, -400][window % 5];
            let over = speed as f64 / 48_000.0;
            let share = 0.002 + ((over - 0.95).max(0.0) * 0.22).min(0.05);
            owed += 580.0 * share;
            let mut piece = 0.0;
            if owed > 50.0 {
                piece = std::mem::take(&mut owed);
            }
            lost += piece;
            let m = Measurement { pace: 580.0 / (580.0 + piece), ..plays(0) };
            speed = auto.decide(speed, &m, true, estimate as u32);
            ran += speed as f64 / windows as f64;
        }
        let share = lost / (windows as f64 * 580.0);
        assert!(share < 0.006 && ran > 44_000.0, "{share} {ran}");
    }

    /// A host that is far too slow goes down as soon: the program's batches
    /// grow by half each until it drops them, and a display that shows every
    /// second or third picture adds one or two whole ones.
    #[test]
    fn a_start_far_too_fast_goes_down_at_once() {
        let step = |frames: fn(u64) -> (u64, u64, u64)| {
            heavy_scene(&mut ranged(20_000, 80_000), 80_000, 82_000, frames).unwrap()
        };
        let batches = step(|frame| {
            [(16, 8, 24), (24, 12, 36), (36, 18, 54), (54, 27, 81)][frame as usize % 4]
        });
        assert!(batches.0 <= 6 && (43_000..=47_000).contains(&batches.1), "{batches:?}");
        for (every, name) in [(step(|_| (16, 17, 32)), "second"), (step(|_| (16, 34, 48)), "third")]
        {
            assert!(every.0 <= 6 && every.1 == 40_000, "{name}: {every:?}");
        }
        // Each frame just misses its picture, which leaves the host waiting
        // for the next: it isn't twice too slow.
        let misses = step(|_| (16, 17, 17));
        assert!((50_000..=53_000).contains(&misses.1), "{misses:?}");
        // Every third picture takes twice as long.
        let some = step(|frame| (16, if frame % 3 == 0 { 17 } else { 0 }, 17));
        assert!(some.0 <= 13 && (48_000..=56_000).contains(&some.1), "{some:?}");
    }

    /// A menu's frames work for 3 ms and the play's for 14, on time. The
    /// first of those and a hitch after them don't make the host too slow.
    #[test]
    fn a_scene_that_gets_heavier_on_time_and_a_hitch_are_no_start_too_fast() {
        let frames = |frame| match frame {
            0..10 => (16, 0, 3),
            14 => (16, 43, 59),
            _ => (16, 0, 14),
        };
        assert_eq!(heavy_scene(&mut ranged(20_000, 80_000), 80_000, 82_000, frames), None);
    }

    /// A fast computer that something holds up for a moment has an estimate
    /// far over the range: it stays at the ideal.
    #[test]
    fn a_fast_computers_start_keeps_the_ideal() {
        assert_eq!(first_scene(&mut ranged(20_000, 80_000), 80_000, 400_000, 5), None);
        assert_eq!(first_scene(&mut ranged(20_000, 80_000), 80_000, 95_000, 5), None);
    }

    /// Carmageddon II's race on an RG Vita Pro, which runs 73,000 of it and
    /// estimates 62,000: the step goes under both, and the speed comes back
    /// up to what the device runs.
    #[test]
    fn a_start_comes_back_up_past_an_estimate_too_low() {
        let mut auto = ranged(40_000, 90_000);
        let step = heavy_scene(&mut auto, 90_000, 62_000, |_| (16, 4, 20)).unwrap();
        assert!(step.1 <= 62_000, "{step:?}");
        // One measurement reads more, which says nothing yet.
        let mut speeds = play_estimated(&mut auto, step.1, 73_000, 62_000, 2);
        speeds.extend(play_estimated(&mut auto, speeds[1], 73_000, 66_000, 1));
        speeds.extend(play_estimated(&mut auto, speeds[2], 73_000, 62_000, 97));
        assert!(speeds[60..].iter().all(|&s| s >= 64_000), "{speeds:?}");
        assert!(speeds.iter().all(|&s| s <= 80_000), "{speeds:?}");
    }

    /// A hitch in one measurement after that leaves the speed where it is: it
    /// doesn't go back to the estimate for good.
    #[test]
    fn a_hitch_leaves_a_start_that_came_back_past_the_estimate() {
        let mut auto = ranged(40_000, 90_000);
        let step = heavy_scene(&mut auto, 90_000, 62_000, |_| (16, 4, 20)).unwrap();
        let speed = play_estimated(&mut auto, step.1, 73_000, 62_000, 100)[99];
        assert!(speed >= 64_000, "{speed}");
        let hitch = Measurement { pace: 0.91, ..plays(0) };
        let speed = auto.decide(speed, &hitch, true, 62_000);
        assert!(speed >= 64_000, "{speed}");
        let after = play_estimated(&mut auto, speed, 73_000, 62_000, 60);
        assert!(after.iter().all(|&s| s >= 64_000), "{speed}: {after:?}");
    }

    /// The speeds as a game plays on a host that runs `host` cycles and
    /// estimates `estimate`.
    fn play_estimated(
        auto: &mut AutoSpeed,
        mut speed: u32,
        host: u32,
        estimate: u32,
        windows: usize,
    ) -> Vec<u32> {
        (0..windows)
            .map(|_| {
                let pace = (host as f64 / speed as f64).min(1.0);
                let m = Measurement { pace, ..plays(0) };
                speed = auto.decide(speed, &m, true, estimate);
                speed
            })
            .collect()
    }

    /// The estimate reads 14,000 right after a load, on a host that runs
    /// 70,000: half the speed is the least, and it comes back up.
    #[test]
    fn an_estimate_far_too_low_costs_a_start_half_its_speed_at_most() {
        let mut auto = ranged(20_000, 80_000);
        let (_, speed) = first_scene(&mut auto, 80_000, 14_000, 4).unwrap();
        assert_eq!(speed, 40_000);
        let speeds = play(&mut auto, speed, plays, |_| 70_000, 60);
        assert!(speeds[40..].iter().all(|&s| s >= 55_000), "{speeds:?}");
    }

    /// Only a start in a range, and not its loads.
    #[test]
    fn a_step_down_from_a_start_ends_with_it() {
        let mut auto = AutoSpeed::new(3000, None);
        assert_eq!(first_scene(&mut auto, 80_000, 40_000, 4), None);
        let mut auto = ranged(20_000, 80_000);
        auto.working = Some(80_000);
        assert_eq!(first_scene(&mut auto, 80_000, 40_000, 4), None);
        let mut auto = ranged(20_000, 80_000);
        play(&mut auto, 80_000, plays, |_| 200_000, STARTS as usize);
        assert_eq!(first_scene(&mut auto, 80_000, 40_000, 4), None);
    }

    /// A load that is over soon after the measurement that found it can leave
    /// the host behind, in frames that each take twice their time. The play
    /// after it is on time and keeps its speed.
    #[test]
    fn what_a_short_load_loses_is_not_the_starts() {
        const MS: u64 = 1_000_000;
        let mut auto = ranged(20_000, 80_000);
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.set_cycles_per_ms(80_000);
        let mut late = 0;
        for frame in 0..20 {
            auto.working = (4..10).contains(&frame).then_some(80_000);
            if auto.working.is_some() {
                late += 16 * MS;
            }
            cpu.bus.clock.icount += 16 * 80_000;
            let step = auto.start_too_fast(&cpu.bus, true, 14 * MS, late, 14 * MS, 56_500);
            assert_eq!(step, None, "{frame}");
        }
    }

    /// Quake II's second start on an RG Vita Pro, which holds 30,000 of its
    /// demo: menus and loads that the host runs far more of come first, and
    /// the remembered speed is still there after them.
    #[test]
    fn a_remembered_speed_outlasts_the_loads_before_the_play() {
        let mut auto = ranged(20_000, 250_000);
        auto.start_from(30_000);
        let load = |fps| Measurement { io: 4.0 * LOADS, ..plays(0).with_fps(fps) };
        let silent = plays(0).with_fps(None);
        let mut speed = 30_000;
        for m in [silent, load(Some(12.0)), silent, load(None)] {
            for _ in 0..8 {
                speed = auto.decide(speed, &m, true, 125_000);
            }
        }
        // The load's boost is over with its first picture.
        speed = auto.work_return().unwrap_or(speed);
        assert_eq!(auto.decide(speed, &plays(0), true, 60_000), 30_000);
        // And it rises once the game plays.
        let speeds = play(&mut auto, 30_000, plays, |_| 125_000, 30);
        assert!(speeds[25..].iter().all(|&s| s > 60_000), "{speeds:?}");
    }

    /// A load has all the host has. The game after it doesn't, nor one
    /// that shows nothing for some seconds, streams its music or draws
    /// piecemeal meanwhile; nor does a load in real mode.
    #[test]
    fn only_a_load_goes_past_the_ideal() {
        let load = Measurement { io: LOADS, output: LOADS, ..plays(0).with_fps(None) };
        let mut auto = ranged(10_000, 60_000);
        let mut speed = 60_000;
        for _ in 0..4 {
            speed = auto.decide(speed, &load, true, HOST);
            assert!(speed == HOST && auto.flat_out());
            assert_eq!(auto.work_return(), Some(60_000));
        }
        let silent = plays(0).with_fps(None);
        let after = [
            plays(0),
            silent,
            Measurement { io: 176_400.0, ..silent },
            Measurement { output: 4.0 * LOADS, ..silent },
        ];
        for m in after {
            let mut auto = auto.clone();
            let mut speed = speed;
            for _ in 0..20 {
                speed = auto.decide(speed, &m, true, HOST);
                assert!(speed <= 60_000 && !auto.flat_out(), "{m:?}: {speed}");
            }
        }
        let mut auto = ranged(10_000, 60_000);
        for _ in 0..20 {
            assert!(auto.decide(60_000, &load, false, HOST) <= 60_000);
        }
    }

    /// A remembered speed is the play's. A game that starts with a load
    /// gets all the host has for it, and a load that falls behind leaves
    /// the play the limit it had.
    #[test]
    fn a_load_neither_has_the_plays_limits_nor_leaves_its_own() {
        let load = Measurement {
            io: LOADS,
            ..plays(0).with_fps(None)
        };
        let mut auto = past_start(ranged(10_000, 60_000));
        auto.start_from(26_000);
        assert_eq!(auto.decide(26_000, &load, true, HOST), HOST);
        assert_eq!(auto.work_return(), Some(26_000));
        let behind = Measurement { pace: 0.5, ..load };
        let speed = auto.decide(HOST, &behind, true, HOST);
        assert!(speed < HOST, "{speed}");
        auto.start_over();
        assert_eq!(auto.decide(26_000, &plays(0), true, HOST), 26_000);
    }

    /// Scenes that the host doesn't even hold the minimum in are the ones
    /// that the next start goes by.
    #[test]
    fn a_minimum_that_the_host_falls_behind_at_is_remembered() {
        let mut auto = ranged(20_000, 60_000);
        let host = |i| if i < 60 { 90_000 } else { 14_000 };
        play(&mut auto, 20_000, plays, host, 200);
        assert_eq!(auto.played.held(), Some(20_000));
    }

    /// A measurement behind takes the speed no higher, however much the
    /// host's estimate reads, and a limit that ends takes it no lower,
    /// however little.
    #[test]
    fn what_the_host_ran_counts_before_its_estimate_in_a_range() {
        let mut auto = past_start(ranged(10_000, 60_000));
        let behind = |pace| Measurement { pace, ..plays(0) };
        assert_eq!(auto.decide(30_000, &behind(0.9), true, HOST), 30_000);

        let mut auto = past_start(ranged(10_000, 60_000));
        assert_eq!(auto.decide(60_000, &plays(0), true, HOST), 60_000);
        assert_eq!(auto.decide(60_000, &behind(0.5), true, 20_000), 28_500);
        for _ in 0..20 {
            assert_eq!(auto.decide(28_500, &plays(0), true, 20_000), 28_500);
        }
    }

    #[test]
    fn a_game_that_draws_ever_faster_stops_at_the_refresh_rate() {
        // Descent: 0.8 frames a second for each 1000 instructions per ms.
        let speeds = run(game(0.0008, f64::INFINITY), true, 40);
        let settled = speeds[10];
        assert!((70_000..=95_000).contains(&settled), "{:?}", speeds);
        assert!(speeds[10..].iter().all(|&s| s.abs_diff(settled) < settled / 5), "{:?}", speeds);
    }

    #[test]
    fn a_game_that_caps_its_frames_stops_where_they_stop_following() {
        // Stunts: 20 frames a second from about 11000 on.
        let speeds = run(game(20.0 / 11_000.0, 20.0), false, 40);
        let settled = speeds[12];
        assert!((11_000..=16_000).contains(&settled), "{:?}", speeds);
        // Heretic: 35 from about 60000 on.
        let speeds = run(game(35.0 / 60_000.0, 35.0), true, 60);
        assert!((60_000..=85_000).contains(&speeds[12]), "{:?}", speeds);
        // A while later it tries less, finds that loses frames, and goes
        // back.
        assert!(speeds[12..].iter().all(|&s| s >= 45_000), "{:?}", speeds);
        assert!(speeds[59] >= 60_000, "{:?}", speeds);
    }

    #[test]
    fn a_game_whose_frames_grow_slower_than_the_speed() {
        // F-117A: its frame rate grows in jumps of whole timer ticks, 4 at
        // 3000, 10 at 12000, and stays at 16.5 from 20000 on.
        let f117 = |speed: u32| Measurement {
            fps: Some(match speed {
                0..=3000 => 4.0,
                3001..=12_000 => 4.0 + 6.0 * (speed - 3000) as f64 / 9000.0,
                12_001..=20_000 => 10.0 + 6.5 * (speed - 12_000) as f64 / 8000.0,
                _ => 16.5,
            }),
            shown: 0.0,
            polling: 0.0,
            halted: 0.0,
            output: 0.0,
            io: 0.0,
            refresh: 70.0,
            pace: 1.0,
            missed: 0,
            overran: 0,
            late: 0.0,
            paced: 0,
            ahead: [0.0; AHEAD.len()],
            follows: 0.0,
            spread: 0.0,
        };
        let speeds = run(f117, false, 60);
        assert!((20_000..=30_000).contains(&speeds[59]), "{:?}", speeds);
    }

    /// A game for a Pentium II that draws 3 pictures a second at 22,000, and
    /// the speed after each reading of the host.
    fn on_hosts_under_the_least(auto: &mut AutoSpeed, hosts: &[u32]) -> Vec<u32> {
        auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
        let game = game(3.0 / 22_000.0, 60.0);
        let mut speed = 22_000;
        let at = hosts.iter().map(|&host| {
            speed = auto.decide(speed, &game(speed), true, host);
            speed
        });
        at.collect()
    }

    /// A host with less than the CPU model's least speed keeps up at 40,000:
    /// an estimate that reads less there doesn't lower the speed.
    #[test]
    fn a_low_estimate_leaves_a_speed_the_host_keeps_up_with() {
        let mut auto = past_start(holding(3.0));
        let speeds = on_hosts_under_the_least(&mut auto, &[40_000, 18_456, 52_000, 41_000]);
        assert_eq!(speeds, [40_000, 40_000, 52_000, 52_000]);
    }

    /// No One Lives Forever on an RG Vita Pro: the first estimate after its
    /// state loaded is far too low, and costs one measurement.
    #[test]
    fn a_first_estimate_far_too_low_doesnt_hold_the_speed_down() {
        let mut auto = AutoSpeed::new(3000, None);
        let speeds = on_hosts_under_the_least(&mut auto, &[5_682, 33_527, 33_407, 40_401]);
        assert_eq!(speeds, [22_000, 33_527, 33_527, 40_401]);
    }

    /// A limit from lag holds, whatever the estimate says of the host.
    #[test]
    fn a_host_under_the_least_speed_keeps_to_a_limit() {
        let mut auto = past_start(holding(3.0));
        auto.lagged = limit(23_000, 1_000);
        let speeds = on_hosts_under_the_least(&mut auto, &[30_000; 6]);
        assert!(speeds.iter().all(|&s| s <= 23_000), "{speeds:?}");
    }

    /// A first estimate far too low on a host that has the least speed: the
    /// next one starts the search, which goes to that speed at once.
    #[test]
    fn a_host_that_has_the_least_speed_after_all_gets_it() {
        let mut auto = AutoSpeed::new(3000, None);
        let speeds = on_hosts_under_the_least(&mut auto, &[5_682, 120_000]);
        assert_eq!(speeds, [22_000, 112_500]);
    }

    /// Readings a little over the speed are scatter, and no step up, whose
    /// watch would take a few late frames for a speed the host can't run.
    #[test]
    fn a_reading_hardly_higher_is_no_step_up() {
        let mut auto = past_start(holding(3.0));
        let speeds = on_hosts_under_the_least(&mut auto, &[40_000, 40_300, 41_000]);
        assert_eq!(speeds, [40_000, 40_000, 41_000]);
    }

    /// One measurement behind at the most the host was seen to have, as a
    /// hitch leaves it, costs no speed.
    #[test]
    fn a_hitch_on_a_host_under_the_least_speed_costs_no_speed() {
        let mut auto = past_start(holding(3.0));
        let speeds = on_hosts_under_the_least(&mut auto, &[40_000, 40_000]);
        assert_eq!(speeds, [40_000, 40_000]);
        let behind = Measurement {
            pace: 0.9,
            ..game(3.0 / 22_000.0, 60.0)(40_000)
        };
        assert_eq!(auto.decide(40_000, &behind, true, 30_000), 40_000);
    }

    /// A busy PC's estimate can dip under the CPU model's least speed too.
    /// That says nothing of the speed over it that the search found.
    #[test]
    fn an_estimate_that_dips_leaves_what_the_search_found() {
        let mut auto = past_start(holding(40.0));
        auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
        let m = game(40.0 / 200_000.0, 60.0)(200_000);
        for host in [300_000, 90_000, 90_000] {
            assert_eq!(auto.decide(200_000, &m, true, host), 200_000, "{host}");
        }
    }

    /// Frames past the display's rate, 80 a second of 70, ask for an eighth
    /// less speed, and a low estimate takes no more than that.
    #[test]
    fn a_low_estimate_takes_no_more_than_the_frames_nobody_sees() {
        let mut auto = past_start(holding(80.0));
        auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
        let m = game(80.0 / 32_633.0, 100.0)(32_633);
        assert_eq!(auto.decide(32_633, &m, true, 18_456), 28_554);
    }

    /// A host that loses 2% of every measurement doesn't keep up, though
    /// each is over `KEPT_UP`: the speed goes to what the host ran. One or
    /// two such measurements are hitches.
    #[test]
    fn a_small_loss_that_goes_on_takes_the_speed_down() {
        let mut auto = past_start(holding(11.0));
        auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
        let mut speed = 51_000;
        let speeds = [0.98, 0.98, 0.98, 1.0, 1.0].map(|pace| {
            let m = Measurement {
                pace,
                ..game(11.0 / 51_000.0, 60.0)(speed)
            };
            speed = auto.decide(speed, &m, true, 42_000);
            speed
        });
        assert_eq!(speeds, [51_000, 51_000, 47_481, 47_481, 47_481]);
    }

    /// A limit that ends goes back to where the host kept up before it
    /// fell, though the estimate reads less at the limit's speed.
    #[test]
    fn a_limit_that_ends_goes_back_past_a_low_estimate() {
        let mut auto = past_start(holding(10.0));
        auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
        auto.fell_at = Some(32_633);
        auto.lagged = Some(Limit {
            most: 28_376,
            left: 1,
            back: Some(32_633),
        });
        let m = game(10.0 / 28_376.0, 60.0)(28_376);
        assert_eq!(auto.decide(28_376, &m, true, 25_000), 32_633);
        assert_eq!(auto.lagged, None);
    }

    /// Myth's 3Dfx renderer, as measured: its frame rate at speeds from
    /// 9000 to the game's cap of 30 a second. Above 40,000 each step down
    /// loses 1-3% of the frames.
    fn myth(speed: u32) -> Measurement {
        const CURVE: [(f64, f64); 7] = [
            (9_000.0, 3.0),
            (36_000.0, 20.6),
            (44_000.0, 26.0),
            (56_000.0, 27.7),
            (75_000.0, 28.8),
            (110_000.0, 29.8),
            (130_000.0, 30.0),
        ];
        let c = speed as f64;
        let above = CURVE
            .iter()
            .position(|p| p.0 >= c)
            .unwrap_or(CURVE.len() - 1)
            .max(1);
        let ((x0, y0), (x1, y1)) = (CURVE[above - 1], CURVE[above]);
        let fps = (y0 + (y1 - y0) * (c - x0) / (x1 - x0)).clamp(1.0, 30.0);
        Measurement {
            fps: Some(fps),
            refresh: 60.0,
            ..STILL
        }
    }

    #[test]
    fn steps_down_lose_no_more_than_kept_of_the_held_frame_rate() {
        let speeds = run(myth, true, 300);
        let fps = |speed| myth(speed).fps.unwrap();
        // Steps down stop within 3% of the 30 frames a second and go back
        // up; the one that went too far is judged and left.
        let later = &speeds[100..];
        assert!(later.iter().all(|&s| s >= 60_000), "{:?}", speeds);
        let fewer = later.iter().filter(|&&s| fps(s) < 28.7).count();
        assert!(fewer <= later.len() / 5, "{:?}", speeds);
        // And it holds where the last step that kept enough went, without
        // creeping up a little after each step that didn't.
        let last = later[later.len() - 1];
        let most = later.iter().filter(|&&s| s == last).count();
        assert!(most >= later.len() * 4 / 5, "{:?}", speeds);
    }

    #[test]
    fn a_frame_rate_held_faster_than_the_host_goes_now_does_not_stop_steps_down() {
        // Myth again, with the host slowed to 100,000 after a while: the
        // record's speed can't be reached again, and what the hold at
        // 100,000 draws is the frame rate to keep.
        let mut auto = AutoSpeed::new(3000, None);
        let mut speed = 3000;
        let mut speeds = Vec::new();
        for i in 0..400 {
            let host = if i < 150 { HOST } else { 100_000 };
            speed = auto.decide(speed, &myth(speed), true, host);
            speeds.push(speed);
        }
        let below = speeds[300..].iter().filter(|&&s| s < 100_000).count();
        assert!(below >= 100 / 3, "{:?}", speeds);
    }

    /// The speeds `auto` runs Myth at, one a measurement, on a host that
    /// keeps real time up to `keeps_up(i)` instructions per ms at the
    /// `i`th measurement and falls behind in proportion above it, while
    /// its estimate says it has `HOST`.
    fn run_myth_behind(keeps_up: impl Fn(usize) -> u32, measurements: usize) -> Vec<u32> {
        let mut auto = AutoSpeed::new(3000, None);
        let mut speed = 3000;
        (0..measurements)
            .map(|i| {
                let pace = (keeps_up(i) as f64 / speed as f64).min(1.0);
                speed = auto.decide(
                    speed,
                    &Measurement {
                        pace,
                        ..myth(speed)
                    },
                    true,
                    HOST,
                );
                speed
            })
            .collect()
    }

    #[test]
    fn a_speed_the_host_does_not_keep_up_with_is_left() {
        // Myth's battle: for 150 measurements the host keeps real time up
        // to 40,000 only, below the 50,000 the speed held at before and
        // the frame rate held there.
        let battle = 150..300;
        let speeds = run_myth_behind(
            |i| {
                if battle.contains(&i) {
                    40_000
                } else {
                    u32::MAX
                }
            },
            450,
        );
        assert!(speeds[battle.start - 1] >= 45_000, "{:?}", speeds);
        // Measured behind (`speeds[i]` is the speed of measurement i + 1):
        // the first, and a few when a step up tries more again. The host
        // estimate here stays far above the host, so each takes a second
        // measurement to tell it from a stall.
        let behind = |s: &&u32| **s as f64 * 0.95 > 40_000.0;
        let lost = speeds[battle.start - 1..battle.end - 1]
            .iter()
            .filter(behind)
            .count();
        assert!(lost <= battle.len() / 7, "{} behind: {:?}", lost, speeds);
        // Without sliding to the floor, and back up after the battle.
        assert!(
            speeds[battle.start..].iter().all(|&s| s >= 25_000),
            "{:?}",
            speeds
        );
        assert!(speeds[400..].iter().all(|&s| s >= 40_000), "{:?}", speeds);
    }

    #[test]
    fn a_host_that_stalls_for_a_moment_costs_a_step_not_the_slide() {
        // The whole host stalls during a measurement: emulated time runs
        // at about a fifth of real time there, whatever the speed.
        let speeds = run_myth_behind(|i| if i == 200 { 10_000 } else { u32::MAX }, 450);
        assert!(speeds[200..].iter().all(|&s| s >= 30_000), "{:?}", speeds);
        assert!(speeds[400..].iter().all(|&s| s >= 40_000), "{:?}", speeds);
    }

    /// Noise of up to `share` of the frame rate, as Myth's measurements have.
    fn noise(seed: &mut u32, share: f64) -> f64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 17;
        *seed ^= *seed << 5;
        1.0 + share * (*seed as f64 / u32::MAX as f64 * 2.0 - 1.0)
    }

    #[test]
    fn noise_does_not_walk_the_speed_down_or_send_it_far_up() {
        // Over many seeds: noise that reads as a gain now and then sends
        // one run up for a while, and it comes back.
        let (mut slow, mut high, mut all) = (0, 0, 0);
        for run in 1..41u32 {
            let mut auto = AutoSpeed::new(3000, None);
            let (mut speed, mut seed) = (3000, run.wrapping_mul(0x9E37_79B9) | 1);
            let mut speeds = Vec::new();
            for _ in 0..3000 {
                let m = myth(speed);
                let fps = m.fps.map(|fps| fps * noise(&mut seed, 0.06));
                speed = auto.decide(speed, &Measurement { fps, ..m }, true, HOST);
                speeds.push(speed);
            }
            let later = &speeds[300..];
            slow += later.iter().filter(|&&s| s < 50_000).count();
            high += later.iter().filter(|&&s| s > 300_000).count();
            all += later.len();
            let mean = later.iter().map(|&s| s as f64).sum::<f64>() / later.len() as f64;
            assert!((60_000.0..=200_000.0).contains(&mean), "{}", mean);
        }
        // A tenth of the time is about what the game's own runs spend there.
        assert!(slow <= all / 10, "{} of {} slow", slow, all);
        // A floor that forms while a run is up holds it there until it lapses,
        // 120 measurements at a time.
        assert!(high <= all / 150, "{} of {} high", high, all);
    }

    #[test]
    fn deep_stalls_now_and_then_do_not_compound() {
        // The host loses half of a measurement every so often: each costs
        // a step, which comes back before the next.
        for every in [40, 80, 200] {
            let mut auto = AutoSpeed::new(3000, None);
            let mut speed = 3000;
            let mut speeds = Vec::new();
            for i in 0..2000 {
                let pace = if i > 200 && i % every == 0 { 0.5 } else { 1.0 };
                let m = Measurement {
                    pace,
                    ..myth(speed)
                };
                speed = auto.decide(speed, &m, true, HOST);
                speeds.push(speed);
            }
            let later = &speeds[400..];
            assert!(later.iter().all(|&s| s >= 44_000), "{}: {:?}", every, later);
            let mean = later.iter().map(|&s| s as f64).sum::<f64>() / later.len() as f64;
            assert!(mean >= 70_000.0, "{}: {}", every, mean);
        }
    }

    #[test]
    fn a_stall_while_starting_does_not_hold_back_the_work_after_it() {
        // Unreal Gold's first measurement, at the real-mode speed with a
        // host estimate not settled yet, and a stall at the speed of a
        // menu: neither says what the host runs when the loading starts.
        for (speed, host) in [(3000, 4000), (40_000, 450_000)] {
            let mut auto = AutoSpeed::new(3000, None);
            let stalled = Measurement {
                pace: 0.5,
                output: 1_000_000.0,
                ..STILL
            };
            auto.decide(speed, &stalled, true, host);
            let work = Measurement {
                output: 1_000_000.0,
                ..STILL
            };
            assert_eq!(auto.decide(20_000, &work, true, 450_000), 450_000);
        }
    }

    #[test]
    fn a_program_without_frames_stays_near_what_the_host_keeps_up_with() {
        // Magic & Mayhem's battles: the host runs 140,000, and light frames
        // now and then make its estimate several times that.
        let mut auto = AutoSpeed::new(3000, None);
        let (mut speed, mut seed) = (200_000, 0x1234_5678);
        let mut paces = Vec::new();
        for i in 0..400 {
            let pace = (140_000.0 / speed as f64).min(1.0);
            let m = Measurement {
                pace,
                output: 50_000.0,
                ..STILL
            };
            let estimate = 200_000.0
                * if i % 7 == 0 {
                    2.5
                } else {
                    noise(&mut seed, 0.2)
                };
            speed = auto.decide(speed, &m, true, estimate as u32);
            paces.push(pace);
        }
        let later = &paces[100..];
        let mean = later.iter().sum::<f64>() / later.len() as f64;
        assert!(mean >= 0.9, "{}: {:?}", mean, paces);
        assert!(later.iter().all(|&pace| pace >= 0.5), "{:?}", paces);
    }

    #[test]
    fn hitches_of_the_host_do_not_take_the_speed_to_the_floor() {
        // One backlog dropped in a measurement every 20 seconds or so,
        // whatever the speed: the host otherwise keeps up.
        let mut auto = AutoSpeed::new(3000, None);
        let mut speed = 3000;
        let mut speeds = Vec::new();
        for i in 0..1000 {
            let pace = if i > 200 && i % 40 == 0 { 0.93 } else { 1.0 };
            let m = Measurement {
                pace,
                ..myth(speed)
            };
            speed = auto.decide(speed, &m, true, HOST);
            speeds.push(speed);
        }
        assert!(speeds[200..].iter().all(|&s| s >= 60_000), "{:?}", speeds);
    }

    #[test]
    fn a_host_estimate_rising_past_the_lagged_cap_raises_it() {
        // A Pentium II's least speed, 112500, is the host's estimate while
        // that is less, and no more than the cap. Behind at 60000, the cap
        // is a step less, under the least speed the estimate gives.
        let mut auto = past_start(AutoSpeed::new(3000, None));
        auto.set_protected_least(112_500);
        let behind = Measurement {
            pace: 0.5,
            ..myth(60_000)
        };
        assert_eq!(auto.decide(60_000, &behind, true, 60_000), 52_174);
        // The estimate rises to 70000 and holds the least speed there no
        // more than the cap does. With no speed the host kept up at to go
        // back to, the cap rises once the speed has run at it for
        // `RETEST` windows, a step or halfway to a step under where the
        // host fell behind, and ends once it rises past the estimate. The
        // search steps up to each new cap in its own time.
        let mut speed = 52_174;
        let cap = |auto: &AutoSpeed| auto.lagged.map(|limit| limit.most);
        let mut caps = vec![cap(&auto)];
        for _ in 0..4 * HOLD_WINDOWS {
            speed = auto.decide(speed, &myth(speed), true, 70_000);
            assert!(cap(&auto).is_none_or(|most| speed <= most), "{speed}");
            if caps.last() != Some(&cap(&auto)) {
                caps.push(cap(&auto));
            }
        }
        assert_eq!(caps, [Some(52_174), Some(60_000), Some(69_000), None]);
        assert_eq!(auto.limit_counts(), (1, 1, 0));
        // The speed goes to the least speed the estimate gives.
        assert_eq!(speed, 70_000);
    }

    /// Carmageddon II on the grid (#3812): 30 frames a second from 180,689
    /// up, fewer below in proportion.
    fn carma(speed: u32) -> Measurement {
        Measurement {
            fps: Some((speed as f64 * 30.0 / 180_689.0).min(30.0)),
            refresh: 60.0,
            ..STILL
        }
    }

    #[test]
    fn a_stall_of_seconds_costs_seconds() {
        // The host stalls for about a second and a quarter in three
        // measurements in a row, as it did after Carmageddon II's state
        // load, while its estimate stays at 220,000. On main the limit this
        // set rose a step for each 30 measurements, and the game drew 12
        // to 18 frames a second for minutes.
        let mut auto = past_start(AutoSpeed::new(3000, None));
        let mut speed = 3000;
        for _ in 0..200 {
            speed = auto.decide(speed, &carma(speed), true, 220_000);
        }
        // At a speed it holds at, which a measurement there kept up with.
        for _ in 0..100 {
            let was = speed;
            speed = auto.decide(speed, &carma(speed), true, 220_000);
            if speed == was {
                break;
            }
        }
        let before = speed;
        assert!(before >= 180_689, "{before}");
        for pace in [0.34, 0.91, 0.48] {
            let m = Measurement {
                pace,
                ..carma(speed)
            };
            speed = auto.decide(speed, &m, true, 220_000);
        }
        assert!(speed < before / 2, "{speed}: cut as deep as on main");
        let mut after = Vec::new();
        for _ in 0..RETEST + 2 {
            speed = auto.decide(speed, &carma(speed), true, 220_000);
            after.push(speed);
        }
        assert!(after.contains(&before), "{before}: {after:?}");
        assert_eq!(auto.lagged, None);
        assert_eq!(auto.limit_counts(), (1, 1, 0));
    }

    #[test]
    fn carmageddon_iis_stall_as_traced_is_over_in_seconds() {
        // The paces and host estimates of Carmageddon II's measurements 7 to
        // 45 after its state load on main (#3812), each measurement 20
        // frames or more. The stall left 12, 13 and 14 behind at 0.34, 0.91
        // and 0.48 of real time, and main held 67,807 from there to 44.
        const TRACE: [(f64, u32); 39] = [
            (0.91, 156_007),
            (1.00, 207_792),
            (0.94, 222_267),
            (1.00, 222_463),
            (0.92, 209_463),
            (0.34, 221_195),
            (0.91, 212_584),
            (0.48, 226_419),
            (1.00, 211_231),
            (1.00, 212_684),
            (1.00, 203_254),
            (1.00, 215_112),
            (0.96, 212_681),
            (1.00, 204_588),
            (1.00, 190_250),
            (1.00, 209_658),
            (1.00, 194_710),
            (1.00, 201_059),
            (1.00, 207_396),
            (1.00, 197_663),
            (1.00, 182_411),
            (1.00, 184_852),
            (1.00, 205_543),
            (1.00, 199_260),
            (1.00, 204_560),
            (1.00, 200_484),
            (1.00, 201_851),
            (1.00, 197_908),
            (1.00, 203_556),
            (1.00, 211_911),
            (1.00, 209_408),
            (1.00, 209_706),
            (1.00, 212_960),
            (1.00, 153_649),
            (1.00, 185_443),
            (1.00, 194_375),
            (1.00, 193_600),
            (1.00, 184_641),
            (1.00, 199_913),
        ];
        let mut auto = AutoSpeed::new(3000, None);
        let mut speed = 150_000;
        let mut speeds = Vec::new();
        for (pace, host) in TRACE {
            let m = Measurement {
                pace,
                ..carma(speed)
            };
            speed = auto.decide(speed, &m, true, host);
            speeds.push(speed);
        }
        // The last measurement behind is the eighth: back where the game
        // draws its 30 frames a second within `RETEST` and a few after it.
        let after = &speeds[8..8 + RETEST as usize + 3];
        assert!(after.iter().any(|&s| s >= 180_689), "{speeds:?}");
        let low = speeds[8..].iter().filter(|&&s| s < 150_000).count();
        assert!(low <= RETEST as usize + 2, "{speeds:?}");
    }

    #[test]
    fn a_slip_right_after_a_start_arms_no_cut() {
        // Carmageddon II's first measurement after its state load ran at
        // 0.91 of real time, too little for the smoothed pace to say the
        // host lagged. On main it armed `slipped`, and a slip of 0.94 at a
        // higher speed later set a limit (#3812).
        let mut auto = AutoSpeed::new(3000, None);
        let at = |speed, pace| Measurement {
            pace,
            ..carma(speed)
        };
        auto.decide(150_000, &at(150_000, 0.91), true, 220_000);
        assert_eq!(auto.slipped, None);
        auto.decide(150_000, &at(150_000, 1.0), true, 220_000);
        auto.decide(207_792, &at(207_792, 0.94), true, 220_000);
        assert_eq!((auto.lagged, auto.fell_at), (None, None));
        // Later the same pair is a fall, as before.
        auto.decide(207_792, &at(207_792, 1.0), true, 220_000);
        auto.decide(207_792, &at(207_792, 0.94), true, 220_000);
        assert!(auto.lagged.is_some());
    }

    #[test]
    fn a_host_that_cannot_run_a_speed_meets_it_less_and_less_often() {
        // A game that draws its 30 frames a second from 120,000 up, on a
        // host whose estimate reads 160,000. It keeps up with 140,000 at
        // first, and then only with 100,000 (another program took the
        // rest). The trials of the speed it held come after 4, 8, 16 and
        // then 30 windows, and fail.
        let program = |speed: u32| Measurement {
            fps: Some((speed as f64 * 30.0 / 120_000.0).min(30.0)),
            refresh: 60.0,
            ..STILL
        };
        let mut auto = past_start(AutoSpeed::new(3000, None));
        let mut speed = 90_000;
        let (mut behind, mut fails) = (Vec::new(), Vec::new());
        for i in 0..400 {
            let host = if i < 100 { 140_000.0 } else { 100_000.0 };
            let pace = (host / speed as f64).min(1.0);
            let m = Measurement {
                pace,
                ..program(speed)
            };
            if i >= 100 && pace < KEPT_UP {
                behind.push(i);
            }
            let failed = auto.limit_counts().2;
            speed = auto.decide(speed, &m, true, 160_000);
            if auto.limit_counts().2 > failed {
                fails.push(i);
            }
        }
        let gaps: Vec<usize> = fails.windows(2).map(|w| w[1] - w[0]).collect();
        let report = format!("fails {fails:?}, behind {behind:?}");
        assert!(gaps.len() >= 4, "{report}");
        // The waits grow, and a host that keeps failing meets the speed
        // every `LAGGED_WINDOWS` at most, main's rate at 30 frames a
        // second.
        assert!(gaps[..3].windows(2).all(|w| w[1] > w[0]), "{report}");
        let late = &gaps[3..];
        assert!(
            late.iter().all(|&gap| gap > LAGGED_WINDOWS as usize),
            "{report}"
        );
        assert_eq!(auto.lag_wait, LAGGED_WINDOWS);
        // Behind for a measurement or two each time.
        assert!(behind.len() <= 2 * (fails.len() + 2), "{report}");
    }

    #[test]
    fn a_trial_that_holds_halves_the_wait() {
        // A limit that failed its trials twice waits 16 windows at its
        // speed, then rises halfway to where the host fell behind. Each
        // trial that holds until the next halves the wait, and the limit
        // ends once it rises to what the host has. The game draws more at
        // each speed up, so the search goes up to each limit.
        // The estimate stays under `FIRST_STEP` times the limits, which
        // would end them (`far_more`).
        const HOST: u32 = 300_000;
        let wants = |speed: u32| Measurement {
            fps: Some(speed as f64 / 10_000.0),
            refresh: 60.0,
            ..STILL
        };
        let mut auto = past_start(AutoSpeed::new(3000, None));
        auto.lag_wait = 4 * RETEST;
        auto.fell_at = Some(400_000);
        auto.lagged = limit(100_000, 1);
        let mut speed = 100_000;
        let mut waits = Vec::new();
        for _ in 0..8 * HOLD_WINDOWS {
            let was = auto.lagged.map(|limit| limit.most);
            speed = auto.decide(speed, &wants(speed), true, HOST);
            match auto.lagged {
                Some(limit) if was != Some(limit.most) => waits.push(limit.left),
                Some(_) => {}
                None => break,
            }
        }
        assert_eq!(waits, [4 * RETEST, 2 * RETEST, RETEST]);
        assert_eq!(auto.lagged, None);
        assert_eq!(auto.lag_wait, RETEST);
        assert_eq!(auto.limit_counts(), (0, 1, 0));
    }

    #[test]
    fn calm_windows_forget_a_failed_trial() {
        // After a trial failed, each `AGAIN_WINDOWS` without a limit halves
        // the wait again, down to `RETEST`; a limit held counts none.
        const HOST: u32 = 150_000;
        let mut auto = past_start(AutoSpeed::new(3000, None));
        auto.lag_wait = LAGGED_WINDOWS;
        auto.lagged = limit(50_000, 1000);
        for _ in 0..2 * AGAIN_WINDOWS {
            auto.decide(50_000, &STILL, true, HOST);
        }
        assert_eq!(auto.lag_wait, LAGGED_WINDOWS, "a limit held is no calm");
        auto.lagged = None;
        let mut waits = Vec::new();
        for _ in 0..4 {
            for _ in 0..AGAIN_WINDOWS {
                auto.decide(50_000, &STILL, true, HOST);
            }
            waits.push(auto.lag_wait);
        }
        assert_eq!(
            waits,
            [LAGGED_WINDOWS / 2, LAGGED_WINDOWS / 4, RETEST, RETEST]
        );
    }

    #[test]
    fn a_failed_limit_rises_halfway_to_where_it_fell() {
        let rise = |most: u32, fell_at: u32| {
            let mut auto = past_start(AutoSpeed::new(3000, None));
            auto.lag_wait = 2 * RETEST;
            auto.fell_at = Some(fell_at);
            auto.lagged = limit(most, 1);
            auto.decide(most, &STILL, true, HOST);
            auto.lagged.map(|limit| limit.most)
        };
        // Halfway in the logarithm to a step under 400,000.
        let under = 400_000.0 / FINE_STEP;
        let half = (100_000.0 * under).sqrt() as u32;
        assert_eq!(rise(100_000, 400_000), Some(half));
        // A step at least, once the two are close.
        let step = (300_000.0 * FINE_STEP) as u32;
        assert_eq!(rise(300_000, 330_000), Some(step));
        // And no limit once it reaches what the host has.
        assert_eq!(rise(750_000, 900_000), None);
    }

    #[test]
    fn a_long_measurement_counts_the_windows_it_spans() {
        // At 12 frames a second a measurement of 20 frames spans three
        // windows: the limit is tried after two of them, not four.
        let mut auto = past_start(AutoSpeed::new(3000, None));
        let kept = |left| {
            Some(Limit {
                most: 50_000,
                left,
                back: Some(60_000),
            })
        };
        auto.lagged = kept(RETEST);
        auto.windows = 3;
        auto.decide(50_000, &STILL, true, HOST);
        assert_eq!(auto.lagged, kept(RETEST - 3));
        auto.decide(50_000, &STILL, true, HOST);
        assert_eq!(auto.lagged, None);
    }

    #[test]
    fn a_watch_that_ends_a_trial_goes_back_to_the_speed_kept() {
        // A limit at 60,000 ended whole, and the search went back to
        // 100,000, where the host kept up before it fell. Its frames fall
        // behind again: back to 60,000 at once, which is the limit, with
        // no steps down in between, and the next trial waits twice as long.
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let mut auto = past_start(AutoSpeed::new(3000, None));
        auto.tried = Some((100_000, Some(100_000)));
        bus.set_cycles_per_ms(100_000);
        auto.watch(60_000);
        let behind = TRY_BEHIND_NS + 3_000_000;
        for _ in 1..TRY_BEHIND_FRAMES {
            assert_eq!(auto.falling_behind(bus, unsorted(behind, 0)), None);
        }
        assert_eq!(auto.falling_behind(bus, unsorted(behind, 0)), Some(60_000));
        assert_eq!(auto.trying, None, "no further steps watched");
        assert_eq!(
            auto.lagged,
            Some(Limit {
                most: 60_000,
                left: 2 * RETEST,
                back: Some(100_000),
            })
        );
        assert_eq!((auto.tried, auto.lag_wait), (None, 2 * RETEST));
        assert_eq!(auto.limit_counts(), (1, 0, 1));
    }

    #[test]
    fn a_fall_past_the_speed_a_trial_tried_leaves_it_under_judgement() {
        // The search went back to 100,000 as a limit ended whole, kept up
        // there, and stepped up past it to 115,000, whose frames fall
        // behind. That says nothing of 100,000: the trial stays, and the
        // next limit waits no longer.
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let mut auto = past_start(AutoSpeed::new(3000, None));
        auto.tried = Some((100_000, Some(100_000)));
        bus.set_cycles_per_ms(115_000);
        auto.watch(100_000);
        let behind = TRY_BEHIND_NS + 3_000_000;
        for _ in 1..TRY_BEHIND_FRAMES {
            assert_eq!(auto.falling_behind(bus, unsorted(behind, 0)), None);
        }
        assert_eq!(auto.falling_behind(bus, unsorted(behind, 0)), Some(100_000));
        assert_eq!(auto.lagged, limit(100_000, RETEST));
        assert_eq!(
            (auto.tried, auto.lag_wait),
            (Some((100_000, Some(100_000))), RETEST)
        );
        assert_eq!(auto.limit_counts(), (1, 0, 0));
    }

    #[test]
    fn the_limit_goes_back_to_where_the_host_kept_up() {
        const HOST: u32 = 220_000;
        let behind = |speed| Measurement {
            pace: 0.7,
            ..carma(speed)
        };
        // Kept up at 150,000, then behind there: back to 150,000.
        let mut auto = past_start(AutoSpeed::new(3000, None));
        auto.decide(150_000, &carma(150_000), true, HOST);
        auto.decide(150_000, &behind(150_000), true, HOST);
        assert_eq!(auto.lagged.and_then(|limit| limit.back), Some(150_000));
        // A deeper cut in the same fall keeps it.
        let most = auto.lagged.unwrap().most;
        auto.decide(most, &behind(most), true, HOST);
        assert!(auto.lagged.unwrap().most < most);
        assert_eq!(auto.lagged.and_then(|limit| limit.back), Some(150_000));
        // A step up from 150,000 that was never kept, behind at once: no
        // speed to go back to above the limit.
        let mut auto = past_start(AutoSpeed::new(3000, None));
        auto.decide(150_000, &carma(150_000), true, HOST);
        auto.decide(200_000, &behind(200_000), true, HOST);
        assert!(auto.lagged.is_some());
        assert_eq!(auto.lagged.and_then(|limit| limit.back), None);
        // Nor a boost's speed, kept up at without frames.
        let mut auto = past_start(AutoSpeed::new(3000, None));
        auto.decide(400_000, &STILL, true, HOST);
        auto.decide(400_000, &behind(400_000), true, HOST);
        assert!(auto.lagged.is_some());
        assert_eq!(auto.lagged.and_then(|limit| limit.back), None);
    }

    #[test]
    fn a_lighter_scene_held_at_does_not_stop_later_steps_down() {
        // Heretic, which draws half as many frames again for a few
        // seconds while it holds (looking at the sky), up to 50.
        let heretic = game(35.0 / 60_000.0, 35.0);
        let mut auto = AutoSpeed::new(3000, None);
        let mut speed = 3000;
        let mut speeds = Vec::new();
        for i in 0..80 {
            let mut m = heretic(speed);
            if (15..20).contains(&i) {
                m.fps = m.fps.map(|fps| (fps * 1.5).min(50.0));
            }
            speed = auto.decide(speed, &m, true, HOST);
            speeds.push(speed);
        }
        // The lighter scene comes while the speed holds, so it is held at.
        assert!(
            speeds[14..20].iter().all(|&s| s == speeds[14]),
            "{:?}",
            speeds
        );
        // Back to 35 at the same speed, the 50 says nothing of what a step
        // down loses: it tries one against the 35.
        assert!(speeds[20..].iter().any(|&s| s < speeds[14]), "{:?}", speeds);
    }

    #[test]
    fn a_slightly_heavier_scene_goes_back_to_the_held_speed() {
        // Myth: a tenth fewer frames, too few to be a heavier scene by
        // `DROPPED`, while the speed holds below the one that drew 30.
        let mut auto = AutoSpeed::new(3000, None);
        let mut speed = 3000;
        for _ in 0..100 {
            speed = auto.decide(speed, &myth(speed), true, HOST);
        }
        let held = speed * 2;
        auto.held = Some(Record {
            fps: 30.0,
            at: held,
            climbed: 0,
        });
        let mut most = 0;
        for _ in 0..12 {
            let m = myth(speed);
            let heavier = Measurement {
                fps: m.fps.map(|fps| fps * 0.9),
                ..m
            };
            speed = auto.decide(speed, &heavier, true, HOST);
            most = most.max(speed);
        }
        assert!((held..=held * 4 / 3).contains(&most), "{}", most);
    }

    #[test]
    fn a_slightly_heavier_scene_does_not_lower_what_steps_down_keep_to() {
        // Steps down took the record's speed to 60,000, and the scene now
        // draws 26 there: more speed may bring the 30 back, so it climbs
        // to find out, and the record stays until it has.
        let mut auto = AutoSpeed::new(3000, None);
        let (mut speed, mut speeds) = (60_000, Vec::new());
        auto.held = Some(Record {
            fps: 30.0,
            at: speed,
            climbed: 0,
        });
        auto.step = Step::Hold {
            fps: 26.0,
            left: HOLD_WINDOWS,
            more: false,
            recent: 26.0,
            seen: 0,
            dipped: 0,
        };
        for _ in 0..JUDGED * 2 + 1 {
            // More speed gains the scene its frames back from 75,000 on.
            let fps = if speed >= 75_000 { 30.0 } else { 26.0 };
            let m = Measurement {
                fps: Some(fps),
                ..STILL
            };
            speed = auto.decide(speed, &m, true, HOST);
            speeds.push(speed);
            assert_eq!(auto.held.map(|r| r.fps), Some(30.0), "{:?}", speeds);
        }
        assert!(speeds.iter().any(|&s| s >= 75_000), "{:?}", speeds);
        // Where there is no such speed, the record comes down above where
        // it was missed.
        let mut auto = AutoSpeed::new(3000, None);
        let mut speed = 60_000;
        auto.held = Some(Record {
            fps: 30.0,
            at: speed,
            climbed: 0,
        });
        auto.step = Step::Hold {
            fps: 26.0,
            left: HOLD_WINDOWS,
            more: false,
            recent: 26.0,
            seen: 0,
            dipped: 0,
        };
        while auto.held.is_some_and(|r| r.fps == 30.0) {
            let m = Measurement {
                fps: Some(26.0),
                ..STILL
            };
            speed = auto.decide(speed, &m, true, HOST);
        }
        assert!(
            auto.held.is_some_and(|r| r.fps == 26.0 && r.at > 70_000),
            "{:?}",
            auto.held
        );
    }

    /// Doom's `i`th measurement at `speed`: frames follow the speed up to
    /// the game's cap of 35 a second, from about 60,000, and a cap measured
    /// over half a second reads a frame high or low.
    fn doom(speed: u32, i: usize) -> Measurement {
        let reading: f64 = [35.3, 35.3, 34.3, 35.3, 34.8][i % 5];
        Measurement {
            fps: Some(reading.min(speed as f64 * 35.0 / 60_000.0)),
            ..STILL
        }
    }

    /// `auto` with Doom settled, holding and `measurements` in.
    fn doom_settled(measurements: usize) -> (AutoSpeed, u32) {
        let mut auto = AutoSpeed::new(3000, None);
        let mut speed = 3000;
        for i in 0..measurements {
            speed = auto.decide(speed, &doom(speed, i), false, HOST);
        }
        (auto, speed)
    }

    #[test]
    fn a_screen_wipe_leaves_the_speed_and_the_record() {
        let (mut auto, mut speed) = doom_settled(300);
        assert!((60_000..=95_000).contains(&speed), "{}", speed);
        let (held, step) = (auto.held, auto.step);
        let wipe = Measurement {
            fps: Some(21.8),
            ..STILL
        };
        assert_eq!(auto.decide(speed, &wipe, false, HOST), speed);
        assert_eq!(auto.held, held);
        // The next measurement goes on from where the search was.
        speed = auto.decide(speed, &doom(speed, 0), false, HOST);
        assert!(speed <= 95_000, "{}", speed);
        match (auto.step, step) {
            (Step::Hold { seen, .. }, Step::Hold { seen: before, .. }) => {
                assert_eq!(seen, before + 1)
            }
            other => panic!("{:?}", other),
        }
    }

    #[test]
    fn a_lucky_measurement_at_an_overshoot_sets_no_record() {
        // A wipe across two measurements sends the speed up from 80,000,
        // and the first measurement up there reads 36.36. At that record
        // steps down that lost nothing read as a loss, and the speed walks
        // down over minutes from above where it went.
        let (mut auto, mut speed) = doom_settled(300);
        let wipe = Measurement {
            fps: Some(21.8),
            ..STILL
        };
        speed = auto.decide(speed, &wipe, false, HOST);
        speed = auto.decide(speed, &wipe, false, HOST);
        let top = speed;
        assert!(top > 200_000, "{}", top);
        let lucky = Measurement {
            fps: Some(36.36),
            ..STILL
        };
        speed = auto.decide(speed, &lucky, false, HOST);
        let mut speeds = vec![speed];
        for i in 0..120 {
            speed = auto.decide(speed, &doom(speed, i), false, HOST);
            speeds.push(speed);
        }
        let record = auto.held.map_or(0.0, |r| r.fps);
        assert!(record * KEPT < 34.9, "{}: {:?}", record, speeds);
        assert!(speeds.iter().all(|&s| s <= top), "{:?}", speeds);
        assert!(speeds[100..].iter().all(|&s| s <= 95_000), "{:?}", speeds);
    }

    /// Past the host's estimate, as Myth's step to 142,000 is: 28.7 frames
    /// a second at 68,000, and 30 at the step.
    fn past_the_estimate(host: u32) -> (AutoSpeed, u32) {
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Raised {
            from: 68_000,
            fps: 28.7,
            below: (34_000, 28.7),
        };
        let speed = auto.decide(142_000, &drawing(30.0), true, host);
        (auto, speed)
    }

    fn drawing(fps: f64) -> Measurement {
        Measurement {
            fps: Some(fps),
            ..STILL
        }
    }

    #[test]
    fn a_step_past_the_host_estimate_does_not_stay() {
        let (auto, speed) = past_the_estimate(100_000);
        assert!(matches!(auto.step, Step::Hold { .. }), "{:?}", auto.step);
        assert!(speed <= 100_000, "{}", speed);
    }

    #[test]
    fn the_host_estimate_falling_ends_a_stay() {
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Overshot {
            below: (34_000, 28.7),
            sum: 60.0,
            seen: 2,
        };
        let speed = auto.decide(142_000, &drawing(30.0), true, 100_000);
        assert!(matches!(auto.step, Step::Hold { .. }), "{:?}", auto.step);
        assert!(speed <= 100_000, "{}", speed);
    }

    #[test]
    fn a_record_past_the_host_estimate_comes_back_to_the_estimate() {
        // Going back to 142,000 for the record's frames would run the sound
        // dry again, each time the frame rate dips under it.
        let (auto, _) = past_the_estimate(120_000);
        let record = auto.held.expect("a record");
        assert_eq!(record.at, 120_000);
        assert_eq!(record.fps, 30.0);
    }

    #[test]
    fn a_step_within_the_host_estimate_stays_until_judged() {
        let (mut auto, speed) = past_the_estimate(800_000);
        assert_eq!(speed, 142_000);
        assert!(matches!(auto.step, Step::Overshot { seen: 2, .. }));
        assert_eq!(auto.decide(speed, &drawing(30.0), true, 800_000), speed);
        assert!(auto.decide(speed, &drawing(30.0), true, 800_000) < speed);
        assert!(matches!(auto.step, Step::Hold { .. }), "{:?}", auto.step);
        assert_eq!(auto.held.expect("a record").at, speed);
    }

    #[test]
    fn a_speed_cut_below_the_step_during_a_stay_starts_from_there() {
        // The reckoning takes its range from the step: a host that took the
        // speed under where the step began leaves it none.
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Overshot {
            below: (68_000, 28.7),
            sum: 60.0,
            seen: 2,
        };
        auto.decide(30_000, &drawing(28.0), true, 30_000);
        assert!(
            !matches!(auto.step, Step::Overshot { .. }),
            "{:?}",
            auto.step
        );
    }

    /// Doom's scenes: light ones draw 35 at any of these speeds, and heavy
    /// ones need 48,000.
    fn scene(speed: u32, i: usize) -> Measurement {
        let needs = if i % 40 < 20 { 25_000.0 } else { 48_000.0 };
        drawing((speed as f64 * 35.0 / needs).min(35.0))
    }

    /// Over `scene`, with a floor or without: the mean frame rate, and the
    /// measurements under the speed the light scenes want most of.
    fn in_scenes(floor: bool) -> (f64, usize) {
        let (mut auto, mut speed) = doom_settled(300);
        let mut frames = Vec::new();
        let mut under = 0;
        for i in 0..4000 {
            let m = scene(speed, i);
            frames.extend(m.fps);
            if i > 1000 && speed < 40_000 {
                under += 1;
            }
            if !floor {
                // Then no speed is near enough to what it runs at to count.
                auto.least_held = Some(1);
            }
            speed = auto.decide(speed, &m, false, HOST);
        }
        let later = &frames[1000..];
        (later.iter().sum::<f64>() / later.len() as f64, under)
    }

    #[test]
    fn a_light_scene_does_not_take_the_speed_back_under_a_heavy_one() {
        let (with, under) = in_scenes(true);
        let (without, _) = in_scenes(false);
        assert!(with >= 34.8 && with > without, "{} {}", with, without);
        // A floor that lapses costs a step under that speed, and no more.
        assert!(under <= 3000 / FLOOR_WINDOWS as usize * JUDGED as usize, "{}", under);
    }

    #[test]
    fn steps_down_stop_at_the_floor_until_it_lapses() {
        let mut auto = AutoSpeed::new(3000, None);
        auto.floor = Some((70_000, 2));
        auto.step = Step::Hold {
            fps: 35.0,
            left: 1,
            more: false,
            recent: 35.0,
            seen: JUDGED,
            dipped: 0,
        };
        // A step from 75,000 would pass the floor: it stops at the floor.
        assert_eq!(auto.decide(75_000, &drawing(35.0), false, HOST), 70_000);
        assert!(matches!(auto.step, Step::Lowered { from: 75_000, .. }));
        assert_eq!(auto.floor, Some((70_000, 1)));
        // At the floor, it holds.
        auto.step = Step::Hold {
            fps: 35.0,
            left: 1,
            more: false,
            recent: 35.0,
            seen: JUDGED,
            dipped: 0,
        };
        auto.floor = Some((70_000, 2));
        assert_eq!(auto.decide(70_000, &drawing(35.0), false, HOST), 70_000);
        assert!(matches!(auto.step, Step::Hold { more: false, .. }));
        assert_eq!(auto.floor, Some((70_000, 1)));
        auto.decide(70_000, &drawing(35.0), false, HOST);
        assert_eq!(auto.floor, None);
    }

    /// A step down from 60,000 to 52,174 with no reading in yet, holding to
    /// 35 frames a second.
    fn stepped_down() -> AutoSpeed {
        let mut auto = AutoSpeed::new(3000, None);
        auto.held = Some(Record {
            fps: 35.0,
            at: 60_000,
            climbed: 0,
        });
        auto.step = Step::Lowered {
            from: 60_000,
            fps: 35.0,
            sum: 0.0,
            seen: 0,
            short: 0,
        };
        auto
    }

    #[test]
    fn a_fall_that_lasts_goes_up_to_the_floor() {
        // Two steps above the loss, a step above what kept the frames in
        // the scene it was judged in: Doom's heavy scenes want that.
        let mut auto = stepped_down();
        for _ in 0..3 {
            assert_eq!(auto.decide(52_174, &drawing(32.0), false, HOST), 52_174);
        }
        let speed = auto.decide(52_174, &drawing(32.0), false, HOST);
        assert_eq!(auto.floor.map(|f| f.0), Some(69_000));
        assert_eq!(speed, 69_000);
    }

    #[test]
    fn a_fall_that_lasts_needs_no_more_than_the_noise_line() {
        // 0.954 of the frames, with one good reading in the mean: Doom at
        // 31,303 in its heavy scenes. No line of its own would see this.
        let mut auto = stepped_down();
        for fps in [35.0, 33.0, 33.0, 32.5] {
            auto.decide(52_174, &drawing(fps), false, HOST);
        }
        assert_eq!(auto.floor.map(|f| f.0), Some(69_000));
    }

    #[test]
    fn a_reading_or_two_of_a_wipe_is_no_loss() {
        // One or two readings take the mean under the line, and don't last.
        let mut auto = stepped_down();
        for fps in [35.0, 29.0, 35.0, 35.0] {
            auto.decide(52_174, &drawing(fps), false, HOST);
        }
        assert_eq!(auto.floor, None);
        // Two leave a floor over that step, with the speed no higher for it.
        let mut auto = stepped_down();
        let mut speed = 52_174;
        for fps in [35.0, 29.0, 30.0, 35.0] {
            speed = auto.decide(52_174, &drawing(fps), false, HOST);
        }
        assert_eq!(auto.floor.map(|f| f.0), Some(60_000));
        assert!(speed < 69_000, "{}", speed);
    }

    #[test]
    fn a_fall_by_a_fifth_that_stays_at_the_speed_above_is_a_loss() {
        let mut auto = stepped_down();
        let mut speed = auto.decide(52_174, &drawing(26.0), false, HOST);
        assert_eq!(speed, 60_000);
        speed = auto.decide(speed, &drawing(30.0), false, HOST);
        assert_eq!(speed, 60_000);
        speed = auto.decide(speed, &drawing(30.0), false, HOST);
        assert_eq!(auto.floor.map(|f| f.0), Some(69_000));
        assert_eq!(speed, 69_000);
    }

    #[test]
    fn a_fall_by_a_fifth_that_ends_at_once_is_a_wipe() {
        let mut auto = stepped_down();
        let mut speed = auto.decide(52_174, &drawing(22.0), false, HOST);
        speed = auto.decide(speed, &drawing(30.0), false, HOST);
        for _ in 0..8 {
            speed = auto.decide(speed, &drawing(35.0), false, HOST);
        }
        assert_eq!(auto.floor.map(|f| f.0), Some(60_000));
        assert_eq!(auto.fell, None);
        assert_eq!(speed, 60_000);
    }

    #[test]
    fn a_heavier_scene_at_the_floor_a_fall_went_up_to_is_one() {
        // Measured afresh at the floor, the heavy scene's frame rate would be
        // the one to hold, and the speed would stop far short of what it
        // wants: 105,000 at 15 frames a second.
        let mut auto = stepped_down();
        let mut speed = 52_174;
        for fps in [33.0, 33.0, 26.0] {
            speed = auto.decide(speed, &drawing(fps), false, HOST);
        }
        assert_eq!(speed, 69_000);
        let heavy = |speed: u32| drawing((speed as f64 * 35.0 / 240_000.0).min(35.0));
        for _ in 0..3 {
            speed = auto.decide(speed, &heavy(speed), false, HOST);
        }
        assert!(speed >= 240_000, "{}: {:?}", speed, auto.step);
    }

    #[test]
    fn a_fall_that_lasts_into_a_dip_goes_up_to_the_floor() {
        let mut auto = stepped_down();
        let mut speed = auto.decide(52_174, &drawing(26.0), false, HOST);
        speed = auto.decide(speed, &drawing(27.0), false, HOST);
        assert_eq!(speed, 60_000);
        speed = auto.decide(speed, &drawing(21.0), false, HOST);
        assert_eq!(auto.floor.map(|f| f.0), Some(69_000));
        assert_eq!(speed, 69_000);
        assert!(matches!(auto.step, Step::Hold { dipped: JUDGED, .. }));
    }

    #[test]
    fn a_fall_lasts_by_the_same_line_as_the_step_it_ended() {
        // 32.9 is short of the record of 35.3, if not of the 34.4 that the
        // speed above was drawing when the step left it.
        let mut auto = stepped_down();
        auto.held = Some(Record {
            fps: 35.3,
            at: 60_000,
            climbed: 0,
        });
        auto.step = Step::Lowered {
            from: 60_000,
            fps: 34.4,
            sum: 0.0,
            seen: 0,
            short: 0,
        };
        let speed = auto.decide(52_174, &drawing(27.0), false, HOST);
        auto.decide(speed, &drawing(32.9), false, HOST);
        assert_eq!(auto.fell, Some((52_174, 1)));
    }

    #[test]
    fn a_frame_more_or_less_of_a_slow_program_is_no_loss() {
        // A measurement of a program at 5 frames a second counts 10 or 11,
        // so it reads 5 or 5.5 and nothing changed.
        let mut auto = AutoSpeed::new(3000, None);
        auto.held = Some(Record {
            fps: 5.4,
            at: 20_000,
            climbed: 0,
        });
        auto.step = Step::Lowered {
            from: 20_000,
            fps: 5.4,
            sum: 0.0,
            seen: 0,
            short: 0,
        };
        for fps in [5.0, 5.0, 5.0, 5.5] {
            auto.decide(17_391, &drawing(fps), false, HOST);
        }
        assert_eq!(auto.floor, None);
    }

    #[test]
    fn a_scene_that_gets_heavier_during_a_step_down_is_one() {
        // It goes back to where the step came from, and that speed drew 35.
        // Measured afresh there, the heavy scene's frame rate would be the
        // one to hold, and the record would follow it down.
        let mut auto = AutoSpeed::new(3000, None);
        auto.held = Some(Record {
            fps: 35.0,
            at: 18_762,
            climbed: 0,
        });
        auto.step = Step::Lowered {
            from: 18_762,
            fps: 35.0,
            sum: 0.0,
            seen: 0,
            short: 0,
        };
        let heavy = |speed: u32| drawing(speed as f64 * 35.0 / 60_000.0);
        let mut speed = auto.decide(16_315, &heavy(16_315), false, HOST);
        assert_eq!(speed, 18_762);
        speed = auto.decide(speed, &heavy(speed), false, HOST);
        assert_eq!(speed, 18_762);
        speed = auto.decide(speed, &heavy(speed), false, HOST);
        assert!(speed >= 60_000, "{}: {:?}", speed, auto.step);
        assert_eq!(auto.held, None);
    }

    #[test]
    fn a_wipe_during_a_step_down_changes_nothing_at_the_speed_it_came_from() {
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Lowered {
            from: 66_000,
            fps: 35.0,
            sum: 0.0,
            seen: 0,
            short: 0,
        };
        let speed = auto.decide(57_391, &drawing(21.8), false, HOST);
        assert_eq!(speed, 66_000);
        assert_eq!(auto.decide(speed, &drawing(35.0), false, HOST), speed);
        assert!(matches!(auto.step, Step::Hold { fps, .. } if fps == 35.0));
    }

    #[test]
    fn a_step_the_host_estimate_cut_deep_goes_to_the_knee() {
        // Unreal at its 60 Hz cap: the estimate read 122,015 while the host
        // kept up at 403,909, and the step down went there. Back at 403,909
        // with a doubled hold, the speed stayed at the cap for a minute and
        // its heaviest frames ran the sound dry.
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Lowered {
            from: 403_909,
            fps: 59.6,
            sum: 0.0,
            seen: 0,
            short: 0,
        };
        let speed = auto.decide(122_015, &drawing(31.2), true, 412_301);
        let knee = 122_015.0 * 59.6 / 31.2 * HEADROOM;
        assert!((speed as f64 - knee).abs() < 1000.0, "{}: {:?}", speed, auto.step);
        assert_eq!(auto.backoffs, 0);
        assert_eq!(auto.floor, None);
        assert_eq!(auto.fell, None);
    }

    #[test]
    fn stopping_at_the_floor_goes_on_from_the_frame_rate_judged() {
        // The last reading of a hold ran low, but not by `DROPPED`. From
        // that alone the frames that follow would read as short of the
        // record, and more speed would go after them.
        let mut auto = AutoSpeed::new(3000, None);
        auto.floor = Some((70_000, 500));
        auto.held = Some(Record {
            fps: 35.0,
            at: 70_000,
            climbed: 0,
        });
        auto.step = Step::Hold {
            fps: 35.0,
            left: 1,
            more: false,
            recent: 35.0,
            seen: 20,
            dipped: 0,
        };
        let mut speed = auto.decide(70_000, &drawing(31.0), false, HOST);
        for _ in 0..8 {
            assert_eq!(speed, 70_000, "{:?}", auto.step);
            speed = auto.decide(speed, &drawing(35.0), false, HOST);
        }
    }

    #[test]
    fn a_loss_far_above_the_held_speed_sets_no_floor() {
        let mut auto = AutoSpeed::new(3000, None);
        auto.least_held = Some(85_000);
        auto.lost_frames(500_000, TWO_STEPS, HOST);
        assert_eq!(auto.floor, None);
        auto.lost_frames(100_000, TWO_STEPS, HOST);
        assert_eq!(auto.floor.map(|f| f.0), Some(132_249));
    }

    #[test]
    fn a_floor_keeps_to_the_most_and_a_new_search_clears_it() {
        let mut auto = AutoSpeed::new(3000, None);
        auto.lost_frames(40_000, TWO_STEPS, HOST);
        assert_eq!(auto.floor, Some((52_899, FLOOR_WINDOWS)));
        auto.lost_frames(20_000, TWO_STEPS, HOST);
        assert_eq!(auto.floor.map(|f| f.0), Some(52_899));
        auto.lost_frames(1_000_000, TWO_STEPS, HOST);
        assert_eq!(auto.floor.map(|f| f.0), Some(HOST));
        auto.restart_search();
        assert_eq!(auto.floor, None);
    }

    /// Doom's demo as three runs recorded it, one `speed host fps` a line,
    /// runs parted by a blank line: 240 s at auto, muted on the real driver. A
    /// reading under the cap gives that moment's work, so it scales to any
    /// speed. One at the cap says only that it needs no more than it had:
    /// run slower, it reads the same, which makes the replay lighter than
    /// the game below what was recorded, never heavier.
    const DOOM: &str = include_str!("autospeed_doom.txt");

    /// `text`'s runs, whichever line ends git checked it out with.
    fn runs(text: &str) -> Vec<Vec<&str>> {
        let lines: Vec<&str> = text.lines().collect();
        lines.split(|l| l.is_empty()).map(<[&str]>::to_vec).collect()
    }

    fn replay(run: &[&str]) -> (Vec<u32>, Option<usize>) {
        let readings: Vec<Vec<f64>> = run
            .iter()
            .map(|l| l.split(' ').map(|n| n.parse().unwrap()).collect())
            .collect();
        let mut auto = AutoSpeed::new(3000, None);
        let mut speed = readings[0][0] as u32;
        let mut speeds = Vec::new();
        let mut floored = None;
        for (i, reading) in readings.iter().enumerate() {
            let (at, host, fps) = (reading[0], reading[1], reading[2]);
            let m = match fps {
                // Loading, before the first frames.
                0.0 => Measurement {
                    output: 2.0e6,
                    ..STILL
                },
                34.0.. => drawing(fps),
                _ => drawing((fps * speed as f64 / at).min(35.0)),
            };
            speeds.push(speed);
            speed = auto.decide(speed, &m, true, host as u32);
            if floored.is_none() && auto.floor.is_some() {
                floored = Some(i);
            }
        }
        (speeds, floored)
    }

    #[test]
    fn doom_as_recorded_gets_its_floor_at_the_first_heavy_scene() {
        let doom = runs(DOOM);
        assert_eq!(doom.len(), 3);
        assert_eq!(runs(&DOOM.replace('\n', "\r\n")), doom);
        for run in &doom {
            let (speeds, floored) = replay(run);
            let floored = floored.expect("a floor");
            assert!(floored < 130, "{}: {:?}", floored, speeds);
            // The step that set it takes a measurement to leave, and a floor
            // that lapses costs the two steps down to the speed that lost.
            let band = speeds[floored + 2..].iter().filter(|&&s| s < 37_000).count();
            assert!(band <= 2 * JUDGED as usize, "after {}: {:?}", floored, speeds);
        }
    }

    #[test]
    fn a_hold_sets_no_record_from_its_first_measurements() {
        for held in [None, Some(35.0)] {
            let mut auto = AutoSpeed::new(3000, None);
            auto.held = held.map(|fps| Record {
                fps,
                at: 80_000,
                climbed: 0,
            });
            auto.step = Step::Hold {
                fps: f64::NAN,
                left: HOLD_WINDOWS,
                more: false,
                recent: f64::NAN,
                seen: 0,
                dipped: 0,
            };
            let lucky = Measurement {
                fps: Some(36.36),
                ..STILL
            };
            auto.decide(80_000, &lucky, false, HOST);
            assert_eq!(auto.held.map(|r| r.fps), held);
            // Enough of them are a frame rate.
            for _ in 1..JUDGED {
                auto.decide(80_000, &lucky, false, HOST);
            }
            assert!(auto.held.is_some_and(|r| r.fps > 36.0));
        }
    }

    #[test]
    fn a_record_at_an_overshoot_is_what_the_speed_draws_on_average() {
        // Myth's record comes from the step that went too far, as it must
        // for steps down to stop at 97% of the 30 it draws up there, and
        // the mean of its noise is as good as one measurement of it.
        let mut auto = AutoSpeed::new(3000, None);
        let (mut speed, mut seed) = (3000, 0x1234_5678);
        while !matches!(auto.step, Step::Overshot { .. }) {
            let m = myth(speed);
            let fps = m.fps.map(|fps| fps * noise(&mut seed, 0.06));
            speed = auto.decide(speed, &Measurement { fps, ..m }, true, HOST);
        }
        let overshoot = speed;
        for reading in [31.0, 28.0] {
            let m = Measurement {
                fps: Some(reading),
                refresh: 60.0,
                ..STILL
            };
            assert!(auto.held.is_none());
            speed = auto.decide(speed, &m, true, HOST);
        }
        let record = auto.held.unwrap();
        assert!((29.0..31.0).contains(&record.fps), "{:?}", record);
        assert_eq!(record.at, overshoot);
        assert!(speed < overshoot);
    }

    #[test]
    fn an_overshoot_the_host_does_not_keep_up_with_is_left_at_once() {
        // Myth: the record is still what was measured up there, and the
        // speed doesn't stay for the rest of the measurements.
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Overshot {
            below: (68_000, 28.7),
            sum: 60.0,
            seen: 2,
        };
        let m = Measurement {
            pace: 0.93,
            ..myth(142_000)
        };
        assert!(auto.decide(142_000, &m, true, HOST) < 100_000);
        // Its speed is what the host ran, so that a frame rate under the
        // record doesn't go back to where the sound ran dry.
        assert_eq!(auto.held.map(|r| r.at), Some(132_060));
    }

    #[test]
    fn a_step_the_host_does_not_keep_up_with_does_not_stay() {
        // The measurement that finds the overshoot is the first to fall
        // behind, too little yet for `lagged` to limit the speed.
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Raised {
            from: 68_000,
            fps: 28.7,
            below: (34_000, 28.7),
        };
        let m = Measurement {
            pace: 0.93,
            ..drawing(30.0)
        };
        assert!(auto.decide(142_000, &m, true, HOST) < 142_000);
        assert!(matches!(auto.step, Step::Hold { .. }), "{:?}", auto.step);
        assert_eq!(auto.held.map(|r| r.at), Some(132_060));
    }

    #[test]
    fn a_hold_that_draws_the_record_takes_its_speed_along() {
        // The overshoot sets the record, and the reckoning holds far below
        // it. A frame rate that falls a little short later goes up a step
        // from there, and not back to the overshoot.
        let (mut auto, mut speed) = doom_settled(300);
        let record = auto.held.expect("a record");
        assert_eq!(record.at, speed, "{:?}", auto.step);
        let short = drawing(29.0);
        speed = auto.decide(speed, &short, false, HOST);
        assert!(speed <= record.at * 6 / 5, "{} {:?}", speed, record);
    }

    #[test]
    fn falls_that_keep_coming_are_a_heavier_scene() {
        // Every other measurement needs more than twice the speed, and
        // none of those fall into the smoothed frame rate. With what the
        // scene wants it draws 35 throughout.
        let (mut auto, mut speed) = doom_settled(300);
        let mut frames = Vec::new();
        for i in 0..200 {
            let needs = if i % 2 == 0 { 60_000.0 } else { 160_000.0 };
            let fps = (speed as f64 * 35.0 / needs).min(35.0);
            frames.push(fps);
            speed = auto.decide(speed, &drawing(fps), false, HOST);
        }
        let later = &frames[100..];
        let mean = later.iter().sum::<f64>() / later.len() as f64;
        assert!(mean >= 33.0, "{}: {}", mean, speed);
    }

    #[test]
    fn dips_seconds_apart_are_left_alone() {
        // Some land on steps down, which go back to where they came from
        // and no higher, or each would add `HEADROOM`.
        for every in [6, 7, 20, 23] {
            let (mut auto, mut speed) = doom_settled(300);
            for i in 0..3000 {
                let m = if i % every == 0 {
                    drawing(21.8)
                } else {
                    Measurement {
                        fps: doom(speed, i).fps,
                        ..STILL
                    }
                };
                speed = auto.decide(speed, &m, false, HOST);
                assert!(speed <= 110_000, "{}: {} at {}", every, speed, i);
            }
        }
    }

    #[test]
    fn steps_down_that_lose_frames_are_tried_less_and_less_often() {
        // Doom in a scene whose knee is at 40,000: where it comes from is
        // right, and a step below that loses frames each time.
        let scene = |speed: u32| Measurement {
            fps: Some((speed as f64 * 35.0 / 40_000.0).min(35.0)),
            ..STILL
        };
        let mut auto = AutoSpeed::new(3000, None);
        let mut speed = 3000;
        let mut tries = Vec::new();
        for i in 0..1000 {
            speed = auto.decide(speed, &scene(speed), false, HOST);
            if matches!(auto.step, Step::Lowered { seen: 0, .. }) && speed < 40_000 {
                tries.push(i);
            }
        }
        assert!(tries.len() >= 4, "{:?}", tries);
        let gaps: Vec<usize> = tries.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(gaps[0] >= HOLD_WINDOWS as usize, "{:?}", gaps);
        assert!(
            *gaps.last().unwrap() >= 4 * HOLD_WINDOWS as usize,
            "{:?}",
            gaps
        );
        // A heavier scene starts over.
        assert_eq!(auto.backoffs, MOST_BACKOFFS);
        for _ in 0..2 {
            let m = Measurement {
                fps: Some(10.0),
                ..STILL
            };
            speed = auto.decide(40_000, &m, false, HOST);
        }
        assert_eq!(auto.backoffs, 0, "{}", speed);
    }

    #[test]
    fn a_step_down_that_loses_a_fifth_of_the_frames_is_left_at_once() {
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Lowered {
            from: 100_000,
            fps: 30.0,
            sum: 0.0,
            seen: 0,
            short: 0,
        };
        let m = Measurement {
            fps: Some(20.0),
            refresh: 60.0,
            ..STILL
        };
        assert_eq!(auto.decide(87_000, &m, true, HOST), 100_000);
    }

    #[test]
    fn a_heavier_scene_gets_more() {
        let mut auto = AutoSpeed::new(3000, None);
        let light = game(35.0 / 30_000.0, 35.0);
        let heavy = game(35.0 / 60_000.0, 35.0);
        let mut speed = 3000;
        for _ in 0..15 {
            speed = auto.decide(speed, &light(speed), false, HOST);
        }
        assert!(speed < 45_000, "{}", speed);
        for _ in 0..8 {
            speed = auto.decide(speed, &heavy(speed), false, HOST);
        }
        assert!(speed >= 60_000, "{}", speed);
    }

    #[test]
    fn no_frames_to_go_by() {
        let nothing = |halted, output| {
            move |_| Measurement {
                halted,
                output,
                ..STILL
            }
        };
        // Real mode, writing to video memory: the real-mode speed;
        // protected mode: all the host has while it reads and writes,
        // unless it sits halted.
        assert_eq!(run(nothing(0.0, 1e6), false, 3), [3000, 3000, 3000]);
        assert_eq!(run(nothing(0.0, 1e6), true, 2), [HOST, HOST]);
        assert_eq!(run(nothing(0.9, 1e6), true, 2), [PROTECTED_LEAST, PROTECTED_LEAST]);
        // Spinning without doing anything, it gets less.
        let mut auto = AutoSpeed::new(3000, None);
        assert_eq!(auto.decide(100_000, &nothing(0.0, 100.0)(0), true, HOST), 80_000);
    }

    #[test]
    fn a_real_mode_program_with_32_bit_code_steps_down_to_a_386s_least() {
        // A fade in Bugfixed runs without frames after drawing at 43,000
        // (#2836): it steps down to the protected-mode least speed, and
        // stays there, where 16-bit code goes to 3000 at once.
        let mut auto = AutoSpeed::new(3000, None);
        auto.set_real_most(crate::cpu::CpuModel::I486.auto_real_most());
        assert_eq!(auto.decide(43_000, &STILL, false, HOST), 3000);
        // A CPU check's few instructions don't make it 386 code.
        auto.set_code386(CODE386 - 1);
        assert_eq!(auto.decide(43_000, &STILL, false, HOST), 3000);
        auto.set_code386(CODE386);
        let mut speed = 43_000;
        let mut speeds = Vec::new();
        for _ in 0..6 {
            speed = auto.decide(speed, &STILL, false, HOST);
            speeds.push(speed);
        }
        assert_eq!(speeds, [34_400, 27_520, 22_016, 20_000, 20_000, 20_000]);
        // Its frames still go no faster than its CPU ran, and no slower
        // than that least.
        let speeds = (0..20).fold(vec![3000], |mut speeds, _| {
            let speed = *speeds.last().unwrap();
            speeds.push(auto.decide(speed, &game(1e-4, f64::INFINITY)(speed), false, HOST));
            speeds
        });
        assert!(speeds[1..].iter().all(|&s| (20_000..=52_800).contains(&s)), "{:?}", speeds);
        // On a 386, its least is what the 386 ran.
        auto.set_real_most(crate::cpu::CpuModel::I386.auto_real_most());
        assert_eq!(auto.decide(43_000, &STILL, false, HOST), 34_400);
        assert_eq!(auto.decide(17_000, &STILL, false, HOST), 16_000);
    }

    #[test]
    fn a_real_mode_program_loads_on_its_drives_only() {
        let doing = |output, io| {
            move |_| Measurement {
                output,
                io,
                ..STILL
            }
        };
        // Drawing piecemeal, as the games of the 1980s do, it keeps the
        // real-mode speed; moving data on its drives, as Wolf does for 25
        // seconds at 3000, it loads, from the second measurement on.
        assert_eq!(run(doing(1e6, 0.0), false, 3), [3000, 3000, 3000]);
        assert_eq!(run(doing(1e6, 52_000.0), false, 3), [3000, HOST, HOST]);
        assert_eq!(run(doing(1e6, 1000.0), false, 2), [3000, 3000]);
        let mut auto = AutoSpeed::new(3000, None);
        auto.decide(3000, &doing(52_000.0, 52_000.0)(0), false, HOST);
        assert_eq!(auto.working, None, "one measurement may be its own file");
        auto.decide(3000, &doing(52_000.0, 52_000.0)(0), false, HOST);
        assert_eq!(auto.working, Some(3000), "where it goes back to");
    }

    #[test]
    fn a_real_mode_program_loading_once_keeps_its_speed() {
        // DOS loads a game's program file, and the game times its delay
        // loop: a measurement in between, then one with the drives still.
        let doing = |io| Measurement { io, ..STILL };
        let mut auto = AutoSpeed::new(3000, None);
        assert_eq!(auto.decide(3000, &doing(200_000.0), false, HOST), 3000);
        assert_eq!(auto.decide(3000, &doing(0.0), false, HOST), 3000);
        assert_eq!(auto.decide(3000, &doing(52_000.0), false, HOST), 3000);
        assert_eq!(auto.working, None);
    }

    #[test]
    fn a_real_mode_program_halted_while_its_drives_move_plays_speech() {
        let doing = |io, halted| Measurement {
            io,
            halted,
            ..STILL
        };
        let pair = |a: Measurement, b: Measurement| {
            let mut auto = AutoSpeed::new(3000, None);
            auto.set_old_most(Some(REAL_HOST_MOST));
            let first = auto.decide(3000, &a, false, HOST);
            (first, auto.decide(3000, &b, false, HOST), auto.working)
        };
        // Fate of Atlantis's office conversation, read from the CD as it
        // plays: the processor waits for the timer between the blocks.
        let speech = pair(doing(37_253.0, 0.46), doing(72_178.0, 0.39));
        assert_eq!(speech, (3000, 3000, None));
        // Wolf loading a level, and a scene load in Day of the Tentacle,
        // which halts a little between its reads.
        let wolf = pair(doing(363_698.0, 0.0), doing(77_304.0, 0.0));
        assert_eq!(wolf, (3000, REAL_HOST_MOST, Some(3000)));
        let scene = pair(doing(68_573.0, 0.2), doing(110_309.0, 0.22));
        assert_eq!(scene, (3000, REAL_HOST_MOST, Some(3000)));
        // At all the host has, the share halted is of that speed: the
        // speech halts for nearly all of a measurement, and a scene load
        // that waits for a tick between its reads for most of one, while
        // it runs far more than it would at 3000.
        let boosted = |halted| {
            let mut auto = AutoSpeed::new(3000, None);
            auto.set_old_most(Some(REAL_HOST_MOST));
            auto.decide(3000, &doing(363_698.0, 0.0), false, HOST);
            auto.decide(3000, &doing(77_304.0, 0.0), false, HOST);
            auto.decide(REAL_HOST_MOST, &doing(72_178.0, halted), false, HOST)
        };
        assert_eq!(boosted(0.998), 3000);
        // The interpreter gives it all it runs, and the recompiler a program
        // in big real mode.
        let mut interpreted = AutoSpeed::new(3000, None);
        interpreted.decide(3000, &doing(363_698.0, 0.0), false, HOST);
        assert_eq!(interpreted.decide(3000, &doing(77_304.0, 0.0), false, HOST), HOST);
        assert_eq!(boosted(0.9), REAL_HOST_MOST);
        // On a host that runs less, all it has.
        let mut slow = AutoSpeed::new(3000, None);
        slow.set_old_most(Some(REAL_HOST_MOST));
        slow.decide(3000, &doing(363_698.0, 0.0), false, 20_000);
        assert_eq!(slow.decide(3000, &doing(77_304.0, 0.0), false, 20_000), 20_000);
    }

    /// A program that runs at all the host has starts an old one, which
    /// times its delay loops right away.
    #[test]
    fn an_old_program_started_at_anothers_speed_gets_its_limit_at_once() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.set_cycles_per_ms(HOST);
        let mut auto = AutoSpeed::new(3000, None);
        for flat_out in [true, false] {
            auto.flat_out = flat_out;
            auto.set_old_most(None);
            assert_eq!(auto.update(&cpu.bus, false, HOST, 0), None);
            auto.set_old_most(Some(REAL_HOST_MOST));
            assert_eq!(auto.update(&cpu.bus, false, HOST, 0), Some(REAL_HOST_MOST));
        }
        // It doesn't go back to the other's speed after a load, either.
        auto.working = Some(HOST);
        assert_eq!(auto.work_return(), Some(REAL_HOST_MOST));
    }

    #[test]
    fn a_slow_drives_time_isnt_halted() {
        // Reading 30 KB in each half a second, which a disk service waits
        // out for 300 ms (`floppy_disk_speed`), or the program halts for.
        let program = |drive: bool| {
            let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
            cpu.bus.set_cycles_per_ms(3000);
            let mut auto = AutoSpeed::new(3000, None);
            let bus = &mut cpu.bus;
            assert_eq!(auto.update(bus, false, HOST, 0), None);
            let mut measure = || {
                bus.clock.icount += 3000 * 500;
                bus.clock.idle += 3000 * 300;
                if drive {
                    bus.clock.disk_wait += 3000 * 300;
                }
                bus.activity.io_bytes += 30_000;
                auto.update(bus, false, HOST, 0)
            };
            (measure(), measure())
        };
        assert_eq!(program(true), (None, Some(HOST)));
        assert_eq!(program(false), (None, None));
    }

    #[test]
    fn work_over_before_its_measurement_ends_keeps_the_speed() {
        // Moving data on its drives in the first 100 ms of a measurement
        // and nothing after: no frame at all the host has.
        let program = |still_ms: u64| {
            let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
            cpu.bus.set_cycles_per_ms(3000);
            let mut auto = AutoSpeed::new(3000, None);
            auto.loading = true;
            let bus = &mut cpu.bus;
            assert_eq!(auto.update(bus, false, HOST, 0), None);
            bus.clock.icount += 3000 * (500 - still_ms);
            bus.activity.io_bytes += 64_000;
            assert_eq!(auto.update(bus, false, HOST, 0), None);
            bus.clock.icount += 3000 * still_ms;
            auto.update(bus, false, HOST, 0)
        };
        assert_eq!(program(400), None);
        assert_eq!(program(10), Some(HOST));
    }

    #[test]
    fn a_real_mode_program_goes_back_once_its_drives_are_still() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(HOST);
        let mut auto = AutoSpeed::new(3000, None);
        auto.working = Some(3000);
        let mut protected = auto.clone();
        bus.activity.io_bytes += 4096;
        assert_eq!(auto.update(bus, false, HOST, 0), None);
        assert_eq!(protected.update(bus, true, HOST, 0), None);
        // Drawing for 200 ms more, its drives still: a protected-mode
        // program writing to video memory is at work, a real-mode one isn't.
        bus.clock.icount += HOST as u64 * 200;
        bus.activity.video_bytes += 64_000;
        assert_eq!(auto.update(bus, false, HOST, 0), Some(3000));
        assert_eq!(protected.update(bus, true, HOST, 0), None);
    }

    #[test]
    fn a_measurement_without_work_or_frames_goes_back_at_once() {
        // Millennia's intro player after reading a stretch of its video:
        // a few hundred bytes a second to video memory keep the work from
        // being done by the clock, but the measurement finds none.
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(HOST);
        let mut auto = AutoSpeed::new(3000, None);
        auto.working = Some(PROTECTED_LEAST);
        assert_eq!(auto.update(bus, true, HOST, 0), None);
        for _ in 0..10 {
            bus.clock.icount += HOST as u64 * 50;
            bus.activity.video_bytes += 20;
            if let Some(speed) = auto.update(bus, true, HOST, 0) {
                assert_eq!(speed, PROTECTED_LEAST);
                assert_eq!(auto.work_return(), None);
                return;
            }
        }
        panic!("no measurement");
    }

    #[test]
    fn a_load_that_ends_in_a_busy_system_keeps_all_the_host_has() {
        // Under a system seen idling, a program that loaded and then keeps
        // it busy without frames or output (3DMark 2000 building a scene)
        // is at work: it stays at all the host has.
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(HOST);
        let mut auto = AutoSpeed::new(3000, None);
        auto.set_idles(true);
        auto.working = Some(PROTECTED_LEAST);
        assert_eq!(auto.update(bus, true, HOST, 0), None);
        for _ in 0..10 {
            bus.clock.icount += HOST as u64 * 50;
            bus.activity.video_bytes += 20;
            assert_eq!(auto.update(bus, true, HOST, 0), None);
            if auto.flat_out() {
                assert_eq!(auto.work_return(), None);
                return;
            }
        }
        panic!("no measurement");
    }

    #[test]
    fn a_program_at_work_keeps_the_speed_to_go_back_to() {
        let mut auto = AutoSpeed::new(3000, None);
        let loading = Measurement {
            output: 1e6,
            ..STILL
        };
        assert_eq!(auto.decide(PROTECTED_LEAST, &loading, true, HOST), HOST);
        assert_eq!(auto.working, Some(PROTECTED_LEAST), "where it goes back to");
        // Anything else isn't work.
        let spinning = Measurement { output: 0.0, ..loading };
        auto.working = None;
        auto.decide(HOST, &spinning, true, HOST);
        assert_eq!(auto.working, None);
    }

    /// The Sims 2's lot load (#3292): one measurement behind right after
    /// the start sets no limit (`FRESH`), and the loading screen that
    /// follows, with no frames, never halted and reading its files, gets
    /// all the host has. Behind later, the limit is set as before.
    #[test]
    fn a_program_at_work_isnt_held_by_lag_right_after_its_start() {
        let mut auto = AutoSpeed::new(3000, None);
        let loading = Measurement {
            output: 1e6,
            io: 1e6,
            ..STILL
        };
        let mut speed = auto.decide(300_000, &loading, true, 330_000);
        let behind = Measurement {
            pace: 0.6,
            ..loading
        };
        speed = auto.decide(speed, &behind, true, 321_145);
        assert_eq!(auto.lagged, None, "no limit right after the start");
        assert_eq!(auto.fresh_lags(), 1);
        for _ in 0..4 {
            speed = auto.decide(speed, &loading, true, 650_000);
        }
        assert_eq!(speed, 650_000, "all the host has");
        // Later, the same lag is the host's and sets a limit.
        auto.decide(speed, &behind, true, 321_145);
        assert!(auto.lagged.is_some());
        assert_eq!(auto.fresh_lags(), 1);
        // A state loaded starts it over.
        auto.reset();
        auto.decide(300_000, &behind, true, 321_145);
        assert_eq!(auto.lagged, None);
        assert_eq!(auto.fresh_lags(), 2);
        // Another speed or frame rate starts a new search, and the count
        // goes on.
        assert_eq!(auto.with(3000, Some(30)).fresh_lags(), 2);
        // The lag right after the start leaves nothing behind: a dip after
        // it that wouldn't say the host lagged after a measurement on time
        // doesn't either.
        let mut auto = AutoSpeed::new(3000, None);
        let speed = auto.decide(300_000, &loading, true, 330_000);
        let speed = auto.decide(speed, &behind, true, 321_145);
        let dip = Measurement {
            pace: 0.93,
            ..loading
        };
        auto.decide(speed, &dip, true, 321_145);
        assert_eq!((auto.lagged, auto.fell_at), (None, None));
        assert_eq!(auto.fresh_lags(), 1);
    }

    #[test]
    fn a_program_given_all_the_host_has_follows_it_down_at_once() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(HOST);
        let mut auto = AutoSpeed::new(3000, None);
        let loading = Measurement {
            output: 1e6,
            ..STILL
        };
        assert_eq!(auto.decide(PROTECTED_LEAST, &loading, true, HOST), HOST);
        // The next frame, no measurement yet.
        assert_eq!(auto.update(bus, true, HOST / 2, 0), Some(HOST / 2));
        assert_eq!(
            auto.update(bus, true, HOST, 0),
            None,
            "up takes a measurement"
        );
        // Never below the least speed.
        assert_eq!(auto.update(bus, true, 1000, 0), Some(PROTECTED_LEAST));
        // A speed that isn't all the host has stays until a measurement.
        auto.reset();
        assert_eq!(auto.update(bus, true, HOST / 2, 0), None);
    }

    #[test]
    fn a_work_boost_cut_short_on_the_bus_measures_afresh() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(HOST);
        let mut auto = AutoSpeed::new(3000, None);
        let loading = Measurement {
            output: 1e6,
            ..STILL
        };
        assert_eq!(auto.decide(PROTECTED_LEAST, &loading, true, HOST), HOST);
        assert_eq!(auto.work_return(), Some(PROTECTED_LEAST));
        // No faster than the host kept up with while it worked.
        auto.lagged = limit(15_000, LAGGED_WINDOWS);
        assert_eq!(auto.work_return(), Some(15_000));
        auto.lagged = None;
        // A driver resets its sound card in the middle of the loading.
        bus.activity.work_return = auto.work_return();
        bus.end_work_boost();
        assert_eq!(bus.clock.cycles_per_ms(), PROTECTED_LEAST);
        assert_eq!(auto.update(bus, true, HOST, 0), None, "the bus is there already");
        assert_eq!(auto.work_return(), None);
        assert_eq!(auto.settle_until, bus.clock.now_ns() + SETTLE_NS);
        // A cut is news only once: a boost after it isn't cut by it again.
        assert_eq!(auto.decide(PROTECTED_LEAST, &loading, true, HOST), HOST);
        assert_eq!(auto.update(bus, true, HOST, 0), None);
        assert_eq!(auto.work_return(), Some(PROTECTED_LEAST));
    }

    /// A game that reads its level as it plays, at twice what a load reads.
    /// Its first picture after a load ends the load's speed with that
    /// frame, and it stays at the ideal from then on.
    #[test]
    fn a_game_that_streams_its_level_stays_at_the_ideal() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let mut auto = ranged(10_000, 60_000);
        bus.set_cycles_per_ms(60_000);
        let mut frame = |auto: &mut AutoSpeed, draws: bool| {
            let speed = bus.clock.cycles_per_ms();
            bus.clock.icount += speed as u64 * 1000 / 60;
            bus.activity.io_bytes += (2.0 * LOADS / 60.0) as u64;
            if draws {
                bus.activity.swapped(1);
            }
            if let Some(next) = auto.update(bus, true, HOST, 0) {
                bus.set_cycles_per_ms(next);
            }
            bus.clock.cycles_per_ms()
        };
        let load: Vec<u32> = (0..240).map(|_| frame(&mut auto, false)).collect();
        assert_eq!(load[239], HOST, "{load:?}");
        let play: Vec<u32> = (0..600).map(|n| frame(&mut auto, n % 4 == 0)).collect();
        assert!(play.iter().all(|&speed| speed == 60_000), "{play:?}");
        // Nor do pictures too uneven for a frame rate make it a load.
        let uneven = |n: u32| n % 5 == 0 || n % 7 == 0;
        let play: Vec<u32> = (0..600).map(|n| frame(&mut auto, uneven(n))).collect();
        assert!(play.iter().all(|&speed| speed == 60_000), "{play:?}");
    }

    /// The speed of the prompt before the game, and a load's when the
    /// program left protected mode in it, end with the frame.
    #[test]
    fn a_speed_outside_the_range_ends_with_the_frame() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let mut auto = ranged(10_000, 60_000);
        bus.set_cycles_per_ms(3000);
        assert_eq!(auto.update(bus, false, HOST, 0), Some(10_000));
        bus.set_cycles_per_ms(HOST);
        assert_eq!(auto.update(bus, false, HOST, 0), Some(60_000));
        auto.start_from(26_000);
        assert_eq!(auto.update(bus, false, HOST, 0), Some(26_000));
    }

    #[test]
    fn work_done_goes_back_no_higher_than_the_host_keeps_up_with() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(HOST);
        let mut auto = AutoSpeed::new(3000, None);
        auto.working = Some(200_000);
        // Behind while it worked.
        auto.lagged = limit(150_000, LAGGED_WINDOWS);
        bus.clock.icount += HOST as u64 * 200;
        assert_eq!(auto.update(bus, true, HOST, 0), Some(150_000));
        assert_eq!(auto.lagged, limit(150_000, LAGGED_WINDOWS));
    }

    #[test]
    fn the_pace_of_measurements_taken_together_covers_their_time() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(100_000);
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Hold {
            fps: 60.0,
            left: HOLD_WINDOWS,
            more: true,
            recent: 60.0,
            seen: 0,
            dipped: 0,
        };
        auto.unsettled = Some((f64::NAN, 0));
        assert_eq!(auto.update(bus, true, HOST, 0), None);
        // Half a second each, dropping 25 ms each: the first is the one
        // after a change of speed, which doesn't count yet.
        for (i, lost_ns) in [25_000_000, 50_000_000].into_iter().enumerate() {
            bus.clock.icount += 50_000_000;
            bus.activity.swapped(30);
            assert_eq!(auto.update(bus, true, HOST, lost_ns), None, "{}", i);
        }
        assert_eq!(auto.unsettled, None);
        let pace = 1.0 / 1.05;
        assert!(
            (auto.pace - (0.75 + 0.25 * pace)).abs() < 1e-3,
            "{}",
            auto.pace
        );
    }

    #[test]
    fn a_host_far_behind_ends_the_measurement_on_the_wall_clock() {
        // 400,000 a millisecond on a host that runs 35,000: a tenth of a
        // second of emulated time with one frame takes more than a second
        // on the wall clock, and the pacer drops the rest.
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(400_000);
        let mut auto = AutoSpeed::new(3000, None);
        assert_eq!(auto.update(bus, true, 35_000, 0), None);
        bus.clock.icount += 400_000 * 100;
        bus.activity.swapped(1);
        let next = auto.update(bus, true, 35_000, WINDOW_NS);
        assert!(next.is_some_and(|s| s < 400_000), "{next:?}");
    }

    /// Of measurements with batches slowed down for their sound, every
    /// second one counts, and any that the host fell behind in.
    #[test]
    fn slowed_batches_leave_out_no_two_measurements_in_a_row() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(100_000);
        let mut auto = AutoSpeed::new(3000, None);
        let mut lost = 0;
        assert_eq!(auto.update(bus, true, 100_000, lost), None);
        // Half a second with 30 frames, `slowed` ms of it lost in slowed
        // batches and `behind` ms dropped for lag.
        let mut counts = |auto: &mut AutoSpeed, slowed, behind: u64| {
            // Held, so that no measurement changes the speed.
            auto.step = Step::Hold {
                fps: 60.0,
                left: HOLD_WINDOWS,
                more: true,
                recent: 60.0,
                seen: 0,
                dipped: 0,
            };
            auto.windows = 0;
            bus.clock.icount += 100_000 * 501;
            bus.activity.swapped(30);
            bus.audio_feed.held.time += std::time::Duration::from_millis(slowed);
            lost += behind * 1_000_000;
            auto.update(bus, true, 100_000, lost);
            // What a measurement that counts sets.
            auto.windows > 0
        };
        let slowed: Vec<bool> = (0..4).map(|_| counts(&mut auto, 100, 0)).collect();
        assert_eq!(slowed, [false, true, false, true]);
        assert!(counts(&mut auto, 100, 60), "the host fell behind");
        // A program that starts, or a state that loads, starts over.
        assert!(!counts(&mut auto, 100, 0));
        assert!(auto.left_out);
        auto.start_over();
        assert!(!auto.left_out);
    }

    /// A load whose measurement is left out for its slowed batches still
    /// was one: GLQuake after it, at the speed the host keeps up with,
    /// isn't cut to the estimate the load left behind (#1530).
    #[test]
    fn a_load_left_out_for_its_slowed_batches_was_a_load() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(161_000);
        let mut auto = AutoSpeed::new(3000, None);
        assert_eq!(auto.update(bus, true, 45_000, 0), None);
        bus.clock.icount += 161_000 * 501;
        bus.activity.io_bytes += 1 << 20;
        bus.audio_feed.held.time += std::time::Duration::from_millis(100);
        assert_eq!(auto.update(bus, true, 45_000, 0), None);
        assert!(auto.left_out);
        bus.clock.icount += 161_000 * 501;
        bus.activity.swapped(30);
        let next = auto.update(bus, true, 45_000, 0);
        assert!(next.is_none_or(|speed| speed >= 161_000), "{next:?}");
    }

    #[test]
    fn a_host_far_behind_right_after_a_change_judges_its_own_frames() {
        // The first measurement after a change of speed has no frame rate
        // before it to agree with, and one that ends far behind counts
        // its own frames. Far under what the host has, after keeping up,
        // it is a stall, and the hold goes on with what it drew.
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(100_000);
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Hold {
            fps: 60.0,
            left: HOLD_WINDOWS,
            more: true,
            recent: 60.0,
            seen: 0,
            dipped: 0,
        };
        auto.unsettled = Some((f64::NAN, 0));
        assert_eq!(auto.update(bus, true, HOST, 0), None);
        bus.clock.icount += 100_000 * 100;
        bus.activity.swapped(6);
        auto.update(bus, true, HOST, WINDOW_NS);
        let Step::Hold { recent, .. } = auto.step else {
            panic!("{:?}", auto.step)
        };
        assert!(recent.is_finite(), "{:?}", auto.step);
    }

    #[test]
    fn a_host_behind_every_other_measurement_is_not_stalling() {
        // Well under the host's estimate, and behind half the time: each
        // one comes right after a measurement that kept up.
        let mut auto = AutoSpeed::new(3000, None);
        let mut speed = 40_000;
        for i in 0..8 {
            let m = Measurement {
                pace: if i % 2 == 0 { 0.5 } else { 1.0 },
                ..myth(speed)
            };
            speed = auto.decide(speed, &m, true, HOST);
        }
        assert!(auto.lagged.is_some(), "{:?}", auto.lagged);
    }

    #[test]
    fn a_host_estimate_dipping_to_the_cap_does_not_end_it() {
        // Magic & Mayhem's light frames push the estimate far above the
        // host, and a stall sinks it for a moment.
        let mut auto = AutoSpeed::new(3000, None);
        auto.lagged = limit(140_000, LAGGED_WINDOWS);
        let work = Measurement {
            output: 1e6,
            ..STILL
        };
        assert_eq!(auto.decide(140_000, &work, true, 130_000), 130_000);
        assert_eq!(auto.decide(130_000, &work, true, 500_000), 140_000);
    }

    #[test]
    fn a_limit_comes_from_the_speed_not_an_estimate_that_dipped() {
        // Unreal's 60 frame a second scene takes the estimate down with it,
        // under the 91,850 the host ran: the speed and the cap go to what it
        // ran, with `KEPT_UP`'s margin.
        let mut auto = past_start(AutoSpeed::new(3000, None));
        auto.pace = 0.9;
        let behind = Measurement {
            pace: 0.8,
            ..game(0.0005, 60.0)(114_817)
        };
        assert_eq!(auto.decide(114_817, &behind, true, 78_135), 87_261);
        assert_eq!(auto.lagged, limit(87_261, RETEST));
        // An estimate above what it ran is the limit, and the cap a step
        // less than the speed.
        let mut auto = past_start(AutoSpeed::new(3000, None));
        auto.pace = 0.9;
        assert_eq!(auto.decide(114_817, &behind, true, 95_000), 95_000);
        assert_eq!(auto.lagged, limit(99_841, RETEST));
    }

    #[test]
    fn a_heavier_scene_lifts_a_limit_a_lighter_one_found() {
        let mut auto = AutoSpeed::new(3000, None);
        auto.lagged = limit(80_000, LAGGED_WINDOWS);
        auto.step = Step::Hold {
            fps: 45.0,
            left: HOLD_WINDOWS,
            more: false,
            recent: 45.0,
            seen: JUDGED,
            dipped: 0,
        };
        let scene = |fps| Measurement {
            fps: Some(fps),
            refresh: 60.0,
            ..STILL
        };
        assert_eq!(auto.decide(80_000, &scene(45.0), true, HOST), 80_000);
        // Doubled once it isn't a dip, and no further until the host shows
        // it can run that.
        assert_eq!(auto.decide(80_000, &scene(10.0), true, HOST), 80_000);
        assert_eq!(auto.decide(80_000, &scene(10.0), true, HOST), 160_000);
        assert_eq!(auto.lagged, limit(160_000, RETEST));
    }

    #[test]
    fn a_waiting_program_gets_less() {
        let mut auto = AutoSpeed::new(3000, None);
        let waiting = Measurement {
            polling: 0.5,
            ..STILL
        };
        let mut speed = 100_000;
        for _ in 0..30 {
            speed = auto.decide(speed, &waiting, false, HOST);
        }
        assert_eq!(speed, 3000);
        // Protected-mode programs no slower than a 486.
        for _ in 0..30 {
            speed = auto.decide(speed, &waiting, true, HOST);
        }
        assert_eq!(speed, PROTECTED_LEAST);
    }

    #[test]
    fn a_target_frame_rate_takes_the_refresh_rates_place() {
        // Descent at `auto_fps=35`, which `update` aims for in place of
        // the display's 70.
        let descent = |speed: u32| Measurement { refresh: 35.0, ..game(0.0008, f64::INFINITY)(speed) };
        let speeds = run(descent, true, 40);
        let settled = speeds[10];
        assert!((35_000..=48_000).contains(&settled), "{:?}", speeds);
        assert!(speeds[10..].iter().all(|&s| s.abs_diff(settled) < settled / 5), "{:?}", speeds);
    }

    #[test]
    fn a_busy_program_under_a_system_that_idles_gets_all_the_host_has() {
        let measure = |halted| Measurement {
            halted,
            refresh: 60.0,
            ..STILL
        };
        // 3DMark 2000 building a scene: no frames, no I/O it can see, never
        // halted. Before the system was seen idling, it is a spinning menu.
        let mut auto = AutoSpeed::new(3000, None);
        assert_eq!(auto.decide(100_000, &measure(0.0), true, HOST), 80_000);
        // Windows' desktop halts most of the time; after that, the same
        // program is at work.
        assert_eq!(auto.decide(80_000, &measure(0.95), true, HOST), 80_000);
        assert_eq!(auto.decide(80_000, &measure(0.0), true, HOST), HOST);
        assert_eq!(auto.decide(HOST, &measure(0.01), true, HOST), HOST);
        // One that halts some of the time isn't busy.
        assert_eq!(auto.decide(100_000, &measure(0.2), true, HOST), 80_000);
        // A new search (another speed, a state loaded) keeps what it knows.
        let mut kept = auto.with(3000, None);
        kept.reset();
        assert_eq!(kept.decide(100_000, &measure(0.0), true, HOST), HOST);
        // Not with `auto_busy_os=false`.
        let mut off = kept.with(3000, None);
        off.set_busy_os(false);
        assert_eq!(off.decide(100_000, &measure(0.0), true, HOST), 80_000);
        // Back in real mode, nothing is known.
        kept.left_protected_mode();
        assert_eq!(kept.decide(100_000, &measure(0.0), true, HOST), 80_000);
        // A real-mode program halting says nothing.
        let mut dos = AutoSpeed::new(3000, None);
        dos.decide(3000, &measure(0.95), false, HOST);
        assert_eq!(dos.decide(100_000, &measure(0.0), true, HOST), 80_000);
    }

    #[test]
    fn a_window_charged_for_windows_work_is_not_a_busy_program() {
        use crate::timer::MAX_CYCLES;
        // Deadlock II at the starting 3000 under the built-in Windows: its
        // bitmaps' charges fill the first window, with no frames and few
        // instructions run. Busy-looking, it went to all the host has
        // while the host wasn't measured yet: 2,000,000.
        let measure = Measurement {
            refresh: 60.0,
            ..STILL
        };
        let new = |charged| {
            let mut auto = AutoSpeed::new(3000, None);
            auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
            auto.set_idles(true);
            auto.charged = charged;
            auto
        };
        let mut charged = new(1.0);
        let least = charged.least(true, MAX_CYCLES);
        assert_eq!(charged.decide(3000, &measure, true, MAX_CYCLES), least);
        assert!(!charged.flat_out());
        // Without charges, the same window is a program keeping an idling
        // system busy, as before.
        let mut busy = new(0.0);
        assert_eq!(busy.decide(3000, &measure, true, MAX_CYCLES), MAX_CYCLES);
        assert!(busy.flat_out());
    }

    #[test]
    fn charges_leave_a_measurement_with_frames_as_it_was() {
        // Frames say what the program needs, charged or not.
        let measure = game(0.0005, 60.0);
        let mut plain = AutoSpeed::new(3000, None);
        let mut charged = AutoSpeed::new(3000, None);
        let (mut a, mut b) = (20_000, 20_000);
        for _ in 0..8 {
            charged.charged = 0.8;
            a = plain.decide(a, &measure(a), true, HOST);
            b = charged.decide(b, &measure(b), true, HOST);
            assert_eq!(a, b);
        }
    }

    #[test]
    fn a_dos_extender_program_that_waited_is_not_a_system_that_idles() {
        let measure = |halted| Measurement {
            halted,
            refresh: 60.0,
            ..STILL
        };
        // Alien Odyssey under the built-in DPMI host: its intro waits for
        // the timer most of the time, then its menu spins without frames.
        // The menu is a game's menu, at a 486's speed, not a program
        // keeping an idling system busy.
        let mut game = AutoSpeed::new(3000, None);
        game.set_dpmi_client(true);
        assert_eq!(game.decide(100_000, &measure(0.95), true, HOST), 100_000);
        assert!(!game.idles());
        assert_eq!(game.decide(100_000, &measure(0.0), true, HOST), 80_000);
        // A state saved while it was taken for one (`Cpu::os_idles`)
        // changes nothing.
        game.set_idles(true);
        assert_eq!(game.decide(80_000, &measure(0.0), true, HOST), 64_000);
        // The same waits without the host's client: a system's idle loop.
        let mut system = AutoSpeed::new(3000, None);
        system.decide(100_000, &measure(0.95), true, HOST);
        assert!(system.idles());
        assert_eq!(system.decide(100_000, &measure(0.0), true, HOST), HOST);
    }

    #[test]
    fn a_faster_model_goes_less_far_down() {
        let waiting = Measurement {
            polling: 0.5,
            ..STILL
        };
        let settle = |auto: &mut AutoSpeed, protected, host| {
            let mut speed = 200_000;
            for _ in 0..30 {
                speed = auto.decide(speed, &waiting, protected, host);
            }
            speed
        };
        let mut auto = AutoSpeed::new(3000, None);
        auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
        assert_eq!(settle(&mut auto, true, HOST), 112_500);
        // Not past what the host has, and not for real-mode programs.
        assert_eq!(settle(&mut auto, true, 60_000), 60_000);
        assert_eq!(settle(&mut auto, false, HOST), 3000);
        // The 486 keeps the 486's.
        auto.set_protected_least(crate::cpu::CpuModel::I486.auto_least());
        assert_eq!(settle(&mut auto, true, HOST), PROTECTED_LEAST);
    }

    #[test]
    fn a_real_mode_game_goes_no_faster_than_its_cpu_ran() {
        // Ultimate Domain's map (#1813): its frame rate follows the speed,
        // 23 frames a second at 51,000, as far as the host goes. Past about
        // 78,500 a pass of its main loop can end inside one timer tick,
        // and the game divides by the ticks it counted.
        let map = game(0.00045, f64::INFINITY);
        let speeds = |most: Option<u32>, protected| {
            let mut auto = AutoSpeed::new(3000, None);
            auto.set_real_most(most);
            let mut speed = 3000;
            (0..40)
                .map(|_| {
                    speed = auto.decide(speed, &map(speed), protected, HOST);
                    speed
                })
                .collect::<Vec<_>>()
        };
        let free = speeds(None, false);
        assert!(free.iter().any(|&s| s > 100_000), "{:?}", free);
        let most = crate::cpu::CpuModel::I486.auto_real_most();
        assert_eq!(most, Some(52_800));
        let on_a_486 = speeds(most, false);
        assert!(on_a_486.iter().all(|&s| s <= 52_800), "{:?}", on_a_486);
        assert!(on_a_486[39] >= 40_000, "{:?}", on_a_486);
        // A protected-mode program has the model's least speed instead.
        let protected = speeds(most, true);
        assert!(protected.iter().any(|&s| s > 100_000), "{:?}", protected);
        // The Pentium and later models have no speed of their own here. On
        // the recompiler, an old program gets no more than the interpreter
        // ran.
        assert_eq!(crate::cpu::CpuModel::Pentium.auto_real_most(), None);
        let mut auto = AutoSpeed::new(3000, None);
        auto.set_old_most(Some(REAL_HOST_MOST));
        let mut speed = 3000;
        for _ in 0..40 {
            speed = auto.decide(speed, &map(speed), false, HOST);
            assert!(speed <= REAL_HOST_MOST, "{speed}");
        }
        assert!(speed > 100_000, "{speed}");

        // Loading without frames goes past the model's speed, and the
        // first measurement of the frames after it goes down to it.
        let doing = |io| Measurement { io, ..STILL };
        let mut auto = AutoSpeed::new(3000, None);
        auto.set_real_most(most);
        auto.set_old_most(Some(REAL_HOST_MOST));
        auto.decide(3000, &doing(363_698.0), false, HOST);
        assert_eq!(auto.decide(3000, &doing(77_304.0), false, HOST), REAL_HOST_MOST);
        assert!(auto.decide(REAL_HOST_MOST, &map(REAL_HOST_MOST), false, HOST) <= 52_800);
        // A least speed for evenness (`even_at`) found on a faster model
        // doesn't raise the most either. The settings window changes the
        // model while the program runs, and a hold (`Step::Hold`) keeps
        // the speed the search had.
        let mut auto = AutoSpeed::new(3000, None);
        auto.even_at = Some(90_000);
        auto.step = Step::Hold {
            fps: f64::NAN,
            left: HOLD_WINDOWS,
            more: false,
            recent: f64::NAN,
            seen: 0,
            dipped: 0,
        };
        assert_eq!(auto.clone().decide(90_000, &map(90_000), false, HOST), 90_000);
        auto.set_real_most(most);
        assert_eq!(auto.decide(90_000, &map(90_000), false, HOST), 52_800);
        // A search started afresh keeps the model's most.
        assert_eq!(auto.with(3000, None).real_most, most);
    }

    /// Omikron's first dialogue on the software Voodoo renderer (#849), on
    /// a host that runs `per_instruction` instructions per ms of the
    /// program's own, and whose render workers take `per_frame` seconds of
    /// its time for each frame. The frame rate follows the speed, 0.9
    /// frames a second for each 1000 instructions per ms. Returns the
    /// measurement at `speed` and the host's estimate there: as the
    /// emulator measures it, with the frames drawn while it waits for the
    /// wall clock, the program's own speed (give or take a quarter) while
    /// the host keeps up, and half of what it runs once it falls behind and
    /// waits for the workers.
    fn omikron(
        speed: u32,
        per_instruction: f64,
        per_frame: f64,
        seed: &mut u32,
    ) -> (Measurement, u32) {
        let fps = speed as f64 * 0.0009;
        let host_time = speed as f64 / per_instruction + fps * per_frame;
        let pace = (1.0 / host_time).min(1.0);
        let estimate = if pace < 1.0 {
            speed as f64 * pace * 0.5
        } else {
            per_instruction * noise(seed, 0.25)
        };
        let m = Measurement {
            fps: Some(fps),
            refresh: 60.0,
            pace,
            ..STILL
        };
        (m, estimate as u32)
    }

    /// The frames a second `auto` shows of Omikron's dialogue on average,
    /// as a share of the most the host can show at real time, and the share
    /// of real time the emulated time kept.
    fn run_omikron(per_instruction: f64, per_frame: f64) -> (f64, f64) {
        let mut auto = AutoSpeed::new(3000, None);
        auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
        let (mut speed, mut seed) = (PROTECTED_LEAST, 0x2468_ace1);
        let (mut shown, mut kept) = (0.0, 0.0);
        let measured = 500;
        for i in 0..100 + measured {
            let (m, estimate) = omikron(speed, per_instruction, per_frame, &mut seed);
            if i >= 100 {
                shown += m.fps.unwrap() * m.pace;
                kept += m.pace;
            }
            speed = auto.decide(speed, &m, true, estimate);
        }
        // Real time ends where the host's time for a second runs out.
        let limit = 1.0 / (1.0 / per_instruction + 0.0009 * per_frame);
        let best = limit * 0.0009;
        (shown / measured as f64 / best, kept / measured as f64)
    }

    #[test]
    fn a_program_whose_frames_cost_the_host_finds_the_speed_it_keeps_up_with() {
        // The 7700X: 60,000 of the program's own, a 60th of a second for
        // each frame, real time up to 31,600. On main, the estimate behind
        // took the speed to 20,000 (18 frames a second, 0.65 of the most),
        // and the one at 20,000 back to 60,000, half of real time, every 30
        // measurements.
        let (shown, kept) = run_omikron(60_000.0, 1.0 / 60.0);
        assert!(shown >= 0.9, "{shown} of the frames, {kept} of real time");
        assert!(kept >= 0.98, "{shown} of the frames, {kept} of real time");
        // A host with half the workers (4 cores) draws a frame in a 30th:
        // real time up to 21,400, near the least speed, which shows 0.94 of
        // the frames by itself. Main kept 0.976 of real time there, its
        // trips to 60,000 falling behind.
        let (shown, kept) = run_omikron(60_000.0, 1.0 / 30.0);
        assert!(shown >= 0.9, "{shown} of the frames, {kept} of real time");
        assert!(kept >= 0.98, "{shown} of the frames, {kept} of real time");
    }

    /// Omikron's dialogue frame by frame on the 7700X, as measured at fixed
    /// speeds (#856): the host runs 60,000 of the program's own instructions
    /// a ms, and the renderer's workers take 40 ms to draw each of its
    /// frames, 0.9 a second for each 1000 instructions per ms. They draw one
    /// while the emulator goes on, and the next frame waits for it: real
    /// time ends at 27,800. Each host frame runs the emulated time the one
    /// before it took, or a frame's if that was less, and the backlog past
    /// 50 ms is dropped, as `Pacer::batch_end` does, so a batch that holds
    /// two of the program's frames waits for a whole drawing. Returns each
    /// host frame's time in ms and speed from the 30th second on, and the
    /// share of real time kept there.
    fn omikron_frames(seconds: f64) -> (Vec<f64>, Vec<u32>, f64) {
        const FRAME: f64 = 1.0 / 60.0;
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(PROTECTED_LEAST);
        let mut auto = AutoSpeed::new(3000, None);
        auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
        let (mut behind, mut lost, mut drawn, mut wall) = (0.0f64, 0.0, 0.0, 0.0);
        let mut drawn_by = 0.0;
        let mut sorted = Backlog::default();
        let (mut times, mut speeds, mut kept) = (Vec::new(), Vec::new(), (0.0, 0.0));
        while wall < seconds {
            let speed = bus.clock.cycles_per_ms() as f64;
            let span = paced_span(behind, &mut lost);
            drawn += speed * 0.0009 * span;
            let frames = drawn.floor();
            drawn -= frames;
            // The instructions' time, with the frames among them, each of
            // which waits for the one before it to be drawn.
            let part = span * speed / 60_000.0 / (frames + 1.0);
            let mut at = wall;
            for _ in 0..frames as u32 {
                at = (at + part).max(drawn_by);
                drawn_by = at + 0.040;
            }
            let cost = at + part - wall;
            behind = cost;
            wall += cost.max(FRAME);
            if wall >= 30.0 {
                times.push(cost.max(FRAME) * 1e3);
                speeds.push(speed as u32);
                kept = (kept.0 + span, kept.1 + cost.max(FRAME));
            }
            bus.clock.icount += (span * 1e3 * speed) as u64;
            bus.activity.swapped(frames as u64);
            // The estimate reads what the host runs of the program's own
            // instructions, give or take, without the drawing.
            let lag = sorted.frame((behind * 1e9) as u64, (lost * 1e9) as u64, speed as u32);
            let next = auto
                .falling_behind(bus, lag)
                .or_else(|| auto.update(bus, true, 45_000, lag.lost_ns));
            if let Some(next) = next {
                bus.set_cycles_per_ms(next);
            }
        }
        (times, speeds, kept.0 / kept.1)
    }

    /// The emulated time a host frame runs, as `Pacer::batch_end` has it,
    /// after one that left the host `behind` seconds behind: that, or a
    /// frame's if it was less, and past `MAX_LAG` a frame's, with the rest
    /// added to `lost`.
    fn paced_span(behind: f64, lost: &mut f64) -> f64 {
        const FRAME: f64 = 1.0 / 60.0;
        let backlog = behind.max(FRAME);
        if backlog > crate::timer::MAX_LAG.as_secs_f64() {
            *lost += backlog - FRAME;
            FRAME
        } else {
            backlog
        }
    }

    /// A frame's lag as `Backlog::frame` gives it, with nothing taken for a
    /// stall: a frame `behind_ns` behind is late.
    fn unsorted(behind_ns: u64, lost_ns: u64) -> Lag {
        Lag {
            behind_ns,
            late: u32::from(behind_ns >= TRY_BEHIND_NS),
            lost_ns,
        }
    }

    /// The speeds in turn, and for how many frames.
    fn in_turn(speeds: &[u32]) -> Vec<(u32, usize)> {
        let mut turns: Vec<(u32, usize)> = Vec::new();
        for &speed in speeds {
            match turns.last_mut() {
                Some((at, frames)) if *at == speed => *frames += 1,
                _ => turns.push((speed, 1)),
            }
        }
        turns
    }

    #[test]
    fn a_speed_the_host_falls_behind_at_costs_no_long_frame() {
        // Judged by measurements alone, a step past what the host keeps up
        // with ran until the pacer dropped the backlog, more than once, and
        // a speed it fell behind at for one measurement in eight stayed:
        // frames of 60 ms and more, twice the others (#856).
        let (times, speeds, kept) = omikron_frames(150.0);
        let turns = in_turn(&speeds);
        let longest = times.iter().copied().fold(0.0, f64::max);
        assert!(longest < 50.0, "{longest} ms: {turns:?}");
        // Still as fast as the host keeps up with, most of the time.
        let mean = speeds.iter().map(|&s| s as f64).sum::<f64>() / speeds.len() as f64;
        assert!(mean >= 23_000.0, "{mean}: {turns:?}");
        assert!(kept >= 0.99, "{kept} of real time: {turns:?}");
    }

    #[test]
    fn a_jump_cut_short_climbs_back_to_a_step_under_where_it_fell_behind() {
        // Delta Force after a state loads (#856): the first measurement
        // takes the speed from 278,000 to the host's estimate, 610,000, a
        // little more than the host keeps up with. Cut back to a step above
        // 278,000, the search goes on to a step under 610,000 with its next
        // measurement, where the host keeps up, rather than waiting for
        // the limit's trial there.
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let mut auto = AutoSpeed::new(3000, None);
        auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
        let frames = |speed: u32| Measurement {
            fps: Some(speed as f64 * 0.00005),
            refresh: 60.0,
            pace: 1.0,
            ..STILL
        };
        let up = auto.decide(278_229, &frames(278_229), true, 609_961);
        assert_eq!(up, 609_961);
        bus.set_cycles_per_ms(up);
        auto.trying = Some(278_229);
        let behind = TRY_BEHIND_NS + 3_000_000;
        for _ in 1..TRY_BEHIND_FRAMES {
            assert_eq!(auto.falling_behind(bus, unsorted(behind, 0)), None);
        }
        let cut = auto.falling_behind(bus, unsorted(behind, 0)).unwrap();
        assert_eq!(cut, (278_229.0 * FINE_STEP).round() as u32);
        let next = auto.decide(cut, &frames(cut), true, 609_961);
        let under = (609_961.0 / FINE_STEP).round() as u32;
        assert!((under - 1..=under).contains(&next), "{next}");
    }

    #[test]
    fn a_step_ups_watch_counts_only_its_own_frames() {
        // Two long frames at 20,000, then a step up to 23,000: one frame
        // behind at 23,000 isn't three in a row, and what the pacer drops
        // at the start of its first frame is the backlog of the last frame
        // at 20,000.
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let mut auto = AutoSpeed::new(3000, None);
        let behind = TRY_BEHIND_NS + 3_000_000;
        assert_eq!(auto.falling_behind(bus, unsorted(behind, 0)), None);
        assert_eq!(auto.falling_behind(bus, unsorted(behind, 0)), None);
        bus.set_cycles_per_ms(23_000);
        auto.watch(20_000);
        assert_eq!(auto.falling_behind(bus, unsorted(behind, 60_000_000)), None);
        assert_eq!(auto.trying, Some(20_000));
        // One backlog of its own dropped is what a host that stopped once
        // leaves: the try goes on. A second ends it.
        assert_eq!(auto.falling_behind(bus, unsorted(0, 120_000_000)), None);
        assert_eq!(auto.falling_behind(bus, unsorted(0, 120_000_000)), None);
        assert_eq!(auto.trying, Some(20_000));
        assert_eq!(
            auto.falling_behind(bus, unsorted(0, 180_000_000)),
            Some(20_000)
        );
        assert_eq!(auto.trying, None);
    }

    #[test]
    fn a_step_the_host_kept_up_with_outlasts_a_burst_of_late_frames() {
        // Redguard's ship fight (#1567): a step up from 360,059 to 432,689
        // ran 33 frames on time, then three late ones that dropped nothing.
        const MS: u64 = 1_000_000;
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let mut auto = AutoSpeed::new(3000, None);
        bus.set_cycles_per_ms(432_689);
        auto.watch(360_059);
        for i in 0..33 {
            let behind = (12 + i % 8) * MS;
            assert_eq!(auto.falling_behind(bus, unsorted(behind, 0)), None);
        }
        for behind in [35, 48, 36, 30] {
            assert_eq!(auto.falling_behind(bus, unsorted(behind * MS, 0)), None);
        }
        assert_eq!(auto.trying, Some(360_059));
        assert_eq!(auto.falling_behind(bus, unsorted(14 * MS, 0)), None);
        // Late frames that last aren't a burst: the host is behind at the
        // step, whether they grow or not.
        for _ in 1..STALL_FRAMES {
            assert_eq!(auto.falling_behind(bus, unsorted(40 * MS, 0)), None);
        }
        let cut = auto.falling_behind(bus, unsorted(40 * MS, 0));
        assert_eq!(cut, Some((360_059.0 * FINE_STEP).round() as u32));
    }

    /// A step up from 112,500 to 225,000 right after frames `before` it,
    /// in ms behind. Gives what each frame `after` it ended the step at, up
    /// to the first that did; a frame over `MAX_LAG` has its backlog
    /// dropped at the next.
    fn ends_a_step(auto: &mut AutoSpeed, before: &[u64], after: &[u64]) -> Vec<bool> {
        const MS: u64 = 1_000_000;
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let (mut lost, mut backlog) = (auto.try_lost_ns, 0);
        let mut lag = |behind: u64| {
            lost += backlog;
            backlog = if behind * MS > MAX_LAG_NS {
                behind * MS
            } else {
                0
            };
            unsorted(behind * MS, lost)
        };
        for &behind in before {
            assert_eq!(auto.falling_behind(bus, lag(behind)), None);
        }
        bus.set_cycles_per_ms(225_000);
        auto.watch_step(112_500);
        let mut ended = Vec::new();
        for &behind in after {
            let cut = auto.falling_behind(bus, lag(behind));
            ended.push(cut.is_some());
            if cut.is_some() {
                assert_eq!(cut, Some((112_500.0 * FINE_STEP).round() as u32));
                break;
            }
        }
        ended
    }

    #[test]
    fn frames_as_late_before_a_step_dont_end_it() {
        let run = |before: &[u64], after: &[u64]| {
            ends_a_step(&mut AutoSpeed::new(3000, None), before, after)
        };
        // GLQuake's second map: as late at 225,000 as at 112,500, until its
        // scene gets lighter. A frame on time ends it, and late ones after
        // that are the step's.
        let map = [32, 34, 33, 31, 34, 32, 14, 32, 32, 32];
        assert_eq!(
            run(&[72, 34, 33, 32], &map),
            [[false; 9].as_slice(), &[true]].concat()
        );
        // Frames that the step made longer end it at the third.
        assert_eq!(run(&[34, 33, 32], &[38, 42, 47]), [false, false, true]);
        // As do those over `NO_LATER` times as late, and no others.
        let edge = [34, 35, 36, 37, 38, 39];
        assert_eq!(
            run(&[33, 33, 33], &edge),
            [false, false, false, false, false, true]
        );
        // Only the last frames before it say how late they were.
        assert_eq!(run(&[48, 30, 31, 30], &[45, 45, 45]), [false, false, true]);
        // One late frame before it says nothing (Omikron's opening).
        assert_eq!(run(&[12, 48, 12], &[41, 43, 79]), [false, false, true]);
        // Nor do some after a frame on time.
        assert_eq!(run(&[14, 33, 33], &[33, 33, 33]), [false, false, true]);
        // Backlogs dropped end it, however late the frames were before.
        assert_eq!(
            run(&[33, 33, 33], &[33, 60, 15, 60, 15]),
            [false, false, false, false, true]
        );
    }

    #[test]
    fn a_backlog_dropped_leaves_late_frames_to_the_step() {
        // Each frame is 33 ms behind, before the step and after it. The
        // pacer drops one's backlog all the same, as the frame was also
        // blocked in a file read: those after it start from none, and are
        // late by the step.
        const MS: u64 = 1_000_000;
        let ends_at = |dropped_at: usize| {
            let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
            let bus = &mut cpu.bus;
            let mut auto = AutoSpeed::new(3000, None);
            for _ in 0..TRY_BEHIND_FRAMES {
                assert_eq!(auto.falling_behind(bus, unsorted(33 * MS, 0)), None);
            }
            bus.set_cycles_per_ms(225_000);
            auto.watch_step(112_500);
            (0..10).position(|i| {
                let lost = if i >= dropped_at { 16 * MS } else { 0 };
                auto.falling_behind(bus, unsorted(33 * MS, lost)).is_some()
            })
        };
        assert_eq!(ends_at(10), None);
        assert_eq!(ends_at(4), Some(6));
        // The backlog of the last frame before the step.
        assert_eq!(ends_at(0), Some(2));
    }

    #[test]
    fn a_stall_from_before_a_step_counts_only_its_last_frame() {
        // GLQuake's second map after frames on time: the frame of 72 ms may
        // start a stall, which turns out lag at its ninth late frame, the
        // step's fifth. The first four and the backlog of 72 ms were before
        // the step. Gives the frame `after` it that ended the step.
        const MS: u64 = 1_000_000;
        let run = |after: &[u64]| {
            let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
            let bus = &mut cpu.bus;
            bus.set_cycles_per_ms(112_500);
            let mut auto = AutoSpeed::new(3000, None);
            let mut sorted = Backlog::default();
            let (mut lost, mut last) = (0, 0);
            let mut lag = |behind: u64, speed: u32| {
                if last > MAX_LAG_NS {
                    lost += last;
                }
                last = behind * MS;
                sorted.frame(last, lost, speed)
            };
            let on_time = [9; STALL_RUN as usize];
            for behind in on_time.into_iter().chain([72, 34, 33, 32]) {
                assert_eq!(auto.falling_behind(bus, lag(behind, 112_500)), None);
            }
            bus.set_cycles_per_ms(225_000);
            auto.watch_step(112_500);
            after.iter().position(|&behind| {
                let lag = lag(behind, 225_000);
                auto.falling_behind(bus, lag).is_some()
            })
        };
        // One frame later than before the step, and the others as late.
        assert_eq!(run(&[32, 34, 33, 31, 38, 32, 32]), None);
        // One backlog of the step's own.
        assert_eq!(run(&[32, 34, 33, 31, 34, 14, 60, 15]), None);
        assert_eq!(run(&[32, 34, 33, 31, 34, 14, 60, 15, 60, 15]), Some(9));
        // Frames that the step made longer still end it.
        assert_eq!(run(&[45, 46, 47, 48, 49, 49, 49]), Some(6));
    }

    #[test]
    fn one_long_frame_after_frames_on_time_counts_as_a_drop_alone() {
        let run = |after: &[u64]| ends_a_step(&mut AutoSpeed::new(3000, None), &[], after);
        // GLQuake's first map: its bursts, then frames on time.
        for burst in [[28, 27, 85, 13], [26, 32, 76, 13], [25, 69, 31, 11]] {
            assert_eq!(run(&[&[9, 9, 9], burst.as_slice()].concat()), [false; 7]);
        }
        // A third late frame of the others ends the step, and so does a
        // second backlog dropped.
        let ends_last = |frames: usize| [vec![false; frames - 1], vec![true]].concat();
        assert_eq!(run(&[9, 9, 9, 25, 69, 31, 30]), ends_last(7));
        assert_eq!(run(&[9, 9, 9, 25, 69, 15, 69, 15]), ends_last(8));
        // Without the frames on time first, it can't be told from a step
        // too far.
        assert_eq!(run(&[33, 67, 33]), ends_last(3));
        assert_eq!(run(&[9, 9, 40, 43, 79]), ends_last(5));
    }

    #[test]
    fn a_new_start_forgets_how_late_frames_were() {
        // A state loaded between the late frames and the step: they were
        // another program's.
        let mut auto = AutoSpeed::new(3000, None);
        assert_eq!(ends_a_step(&mut auto, &[33, 33, 33], &[33, 33]), [false; 2]);
        auto.start_over();
        assert_eq!(
            ends_a_step(&mut auto, &[], &[33, 33, 33]),
            [false, false, true]
        );
    }

    #[test]
    fn a_step_that_kept_up_still_ends_at_its_second_drop() {
        // A run on time changes how late frames count, not drops: two
        // backlogs dropped end the step as they would before the run.
        const MS: u64 = 1_000_000;
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let mut auto = AutoSpeed::new(3000, None);
        bus.set_cycles_per_ms(432_689);
        auto.watch(360_059);
        for _ in 0..STALL_RUN + 2 {
            assert_eq!(auto.falling_behind(bus, unsorted(14 * MS, 0)), None);
        }
        assert_eq!(auto.falling_behind(bus, unsorted(14 * MS, 60 * MS)), None);
        assert_eq!(auto.falling_behind(bus, unsorted(14 * MS, 60 * MS)), None);
        let cut = auto.falling_behind(bus, unsorted(14 * MS, 120 * MS));
        assert_eq!(cut, Some((360_059.0 * FINE_STEP).round() as u32));
    }

    #[test]
    fn a_step_late_before_a_run_on_time_ends_at_its_third_late_frame() {
        // Late frames before the step has run `STALL_RUN` on time end it as
        // they come, whether they grow or not: the step is too far.
        const MS: u64 = 1_000_000;
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let mut auto = AutoSpeed::new(3000, None);
        bus.set_cycles_per_ms(432_689);
        auto.watch(360_059);
        for _ in 0..STALL_RUN - 1 {
            assert_eq!(auto.falling_behind(bus, unsorted(14 * MS, 0)), None);
        }
        assert_eq!(auto.falling_behind(bus, unsorted(35 * MS, 0)), None);
        assert_eq!(auto.falling_behind(bus, unsorted(30 * MS, 0)), None);
        let cut = auto.falling_behind(bus, unsorted(28 * MS, 0));
        assert_eq!(cut, Some((360_059.0 * FINE_STEP).round() as u32));
    }

    #[test]
    fn a_backlog_after_frames_on_time_is_a_stall_and_one_that_lasts_is_lag() {
        const MS: u64 = 1_000_000;
        let on_time = 5 * MS;
        let mut sorted = Backlog::default();
        let run = |sorted: &mut Backlog, lost: u64, speed: u32| {
            for _ in 0..STALL_RUN {
                assert_eq!(sorted.frame(on_time, lost, speed).late, 0);
            }
        };
        run(&mut sorted, 0, 100_000);
        // Magic & Mayhem's disk loads: frames of 434 and 84 ms, each of
        // whose backlog the next frame drops, then frames on time again.
        // None of them counts as late for a step up's watch.
        assert_eq!(sorted.frame(434 * MS, 0, 100_000).late, 0);
        assert_eq!(sorted.frame(84 * MS, 417 * MS, 100_000).late, 0);
        let lag = sorted.frame(on_time, 484 * MS, 100_000);
        assert_eq!((lag.late, lag.lost_ns), (0, 0));
        assert_eq!(sorted.stalled_ns(), 484 * MS);
        // The host stopping between two frames on time.
        run(&mut sorted, 484 * MS, 100_000);
        assert_eq!(sorted.frame(on_time, 600 * MS, 100_000).lost_ns, 0);
        assert_eq!(sorted.stalled_ns(), 600 * MS);
        // Its loads come in clusters: a frame of 57 ms, and a second later,
        // after one of 30 ms that drops nothing, frames of 616 and 185 ms.
        // All of them are stalls; the frame of 30 ms is late for the watch.
        run(&mut sorted, 600 * MS, 100_000);
        assert_eq!(sorted.frame(57 * MS, 600 * MS, 100_000).late, 0);
        assert_eq!(sorted.frame(on_time, 607 * MS, 100_000).lost_ns, 0);
        run(&mut sorted, 607 * MS, 100_000);
        assert_eq!(sorted.frame(30 * MS, 607 * MS, 100_000).late, 1);
        assert_eq!(sorted.frame(616 * MS, 607 * MS, 100_000).late, 0);
        assert_eq!(sorted.frame(185 * MS, 1173 * MS, 100_000).late, 0);
        assert_eq!(sorted.frame(on_time, 1308 * MS, 100_000).lost_ns, 0);
        assert_eq!(sorted.stalled_ns(), 1308 * MS);
        // A long frame right after a stall is lag: no run on time came
        // between.
        assert_eq!(sorted.frame(100 * MS, 1308 * MS, 100_000).late, 1);
        assert_eq!(sorted.frame(on_time, 1358 * MS, 100_000).lost_ns, 50 * MS);
        // Late frames that go on past `STALL_FRAMES` are lag from the first,
        // and count as late for the watch all at once.
        run(&mut sorted, 1358 * MS, 100_000);
        let mut lost = 1358 * MS;
        for _ in 0..STALL_FRAMES {
            lost += 40 * MS;
            assert_eq!(sorted.frame(60 * MS, lost, 100_000).late, 0);
        }
        lost += 40 * MS;
        let lag = sorted.frame(60 * MS, lost, 100_000);
        assert_eq!(lag.late, STALL_FRAMES + 1);
        let lagged = lost - 1308 * MS;
        assert_eq!(lag.lost_ns, lagged);
        // A step up to twice the speed makes frames up to twice as long,
        // and late ones a few times that are lag at once. A load in the
        // first frames after it is still a stall.
        run(&mut sorted, lost, 100_000);
        assert_eq!(sorted.frame(40 * MS, lost, 200_000).late, 1);
        run(&mut sorted, lost, 200_000);
        assert_eq!(sorted.frame(431 * MS, lost, 400_000).late, 0);
        lost += 414 * MS;
        assert_eq!(sorted.frame(on_time, lost, 400_000).lost_ns, lagged);
        assert_eq!(sorted.stalled_ns(), 1722 * MS);
        // Late frames that began as a stall stay one across a change of
        // speed.
        run(&mut sorted, lost, 400_000);
        assert_eq!(sorted.frame(300 * MS, lost, 400_000).late, 0);
        assert_eq!(sorted.frame(200 * MS, lost + 250 * MS, 440_000).late, 0);
        lost += 400 * MS;
        assert_eq!(sorted.frame(on_time, lost, 440_000).lost_ns, lagged);
        assert_eq!(sorted.stalled_ns(), 2122 * MS);
        // Omikron's dialogue a step past what the host keeps up with: its
        // frames take 17 ms, and one now and then holds two of the game's
        // and takes 76. That is the speed's doing, and lag at once.
        for _ in 0..STALL_RUN {
            sorted.frame(17 * MS, lost, 30_000);
        }
        assert_eq!(sorted.frame(76 * MS, lost, 30_000).late, 1);
        let lag = sorted.frame(17 * MS, lost + 59 * MS, 30_000);
        assert_eq!(lag.lost_ns, lagged + 59 * MS);
    }

    #[test]
    fn a_late_frame_ends_a_run_when_its_backlog_drops_or_another_follows() {
        const MS: u64 = 1_000_000;
        let mut sorted = Backlog::default();
        for _ in 0..STALL_RUN {
            sorted.frame(17 * MS, 0, 100_000);
        }
        // A frame of 80 ms is under the bar of frames of 17 and is lag. The
        // pacer drops its backlog at the next frame, which a step down to
        // 60,000 makes on time: that is still its lag, not the host
        // stopping between frames on time, though the bar fell with the
        // speed.
        assert_eq!(sorted.frame(80 * MS, 0, 100_000).late, 1);
        let lag = sorted.frame(10 * MS, 63 * MS, 60_000);
        assert_eq!(lag.lost_ns, 63 * MS);
        assert_eq!(sorted.stalled_ns(), 0);
        // Late frames that drop nothing, many in a row: the host only just
        // keeps up, and the run on time before them says nothing of a long
        // frame after them.
        for _ in 0..STALL_RUN {
            sorted.frame(10 * MS, 63 * MS, 60_000);
        }
        for _ in 0..5 {
            assert_eq!(sorted.frame(40 * MS, 63 * MS, 60_000).late, 1);
        }
        assert_eq!(sorted.frame(80 * MS, 63 * MS, 60_000).late, 1);
        let lag = sorted.frame(10 * MS, 126 * MS, 60_000);
        assert_eq!(lag.lost_ns, 126 * MS);
        assert_eq!(sorted.stalled_ns(), 0);
    }

    #[test]
    fn frames_on_time_at_the_speed_before_count_only_until_some_at_the_new_one_are_in() {
        const MS: u64 = 1_000_000;
        let on_time = 5 * MS;
        let mut sorted = Backlog::default();
        let run = |sorted: &mut Backlog, lost: u64, speed: u32| {
            for _ in 0..STALL_RUN {
                assert_eq!(sorted.frame(on_time, lost, speed).late, 0);
            }
        };
        // A jump from 3000 to 112,500 makes the frames before count 37.5
        // times as long: a frame of 431 ms right after it is lag.
        run(&mut sorted, 0, 3000);
        assert_eq!(sorted.frame(431 * MS, 0, 112_500).late, 1);
        assert_eq!(sorted.frame(on_time, 381 * MS, 112_500).lost_ns, 381 * MS);
        // Once frames on time at the new speed are in, they alone say what
        // a frame costs, and the same frame is a stall.
        run(&mut sorted, 381 * MS, 112_500);
        assert_eq!(sorted.frame(431 * MS, 381 * MS, 112_500).late, 0);
        assert_eq!(sorted.frame(on_time, 762 * MS, 112_500).lost_ns, 381 * MS);
        assert_eq!(sorted.stalled_ns(), 381 * MS);
        // Frames on time 5 ms behind would make one of 30 ms a stall;
        // `STALL_LEAST_NS` holds the bar at `MAX_LAG`.
        assert_eq!(sorted.frame(30 * MS, 762 * MS, 112_500).late, 1);
        // After a save state loads, frames before say nothing: a long frame
        // is lag, and what was dropped before isn't counted again.
        sorted.start_over();
        assert_eq!(sorted.frame(431 * MS, 762 * MS, 112_500).late, 1);
        let lag = sorted.frame(on_time, 1143 * MS, 112_500);
        assert_eq!(lag.lost_ns, 762 * MS);
        assert_eq!(sorted.stalled_ns(), 381 * MS);
    }

    /// A pacer for the tests, frame by frame (`paced_span`), for a program
    /// whose instructions the host runs `host_rate` of a ms. The program
    /// draws 20 frames a second whatever the speed.
    #[derive(Default)]
    struct Paced {
        behind: f64,
        lost: f64,
        drawn: f64,
        sorted: Backlog,
    }

    impl Paced {
        /// A frame that takes the host `stall` seconds on top of its
        /// instructions, with the estimate `host_max`: the speed a step up's
        /// watch cut to, and the speed a measurement asked for.
        fn frame(
            &mut self,
            auto: &mut AutoSpeed,
            bus: &mut Bus,
            host_rate: f64,
            stall: f64,
            host_max: u32,
        ) -> (Option<u32>, Option<u32>) {
            let speed = bus.clock.cycles_per_ms();
            let span = paced_span(self.behind, &mut self.lost);
            self.drawn += 20.0 * span;
            let frames = self.drawn.floor();
            self.drawn -= frames;
            bus.clock.icount += (span * 1e3 * speed as f64) as u64;
            bus.activity.swapped(frames as u64);
            self.behind = span * speed as f64 / host_rate + stall;
            let lost_ns = (self.lost * 1e9) as u64;
            let lag = self
                .sorted
                .frame((self.behind * 1e9) as u64, lost_ns, speed);
            let cut = auto.falling_behind(bus, lag);
            let next = match cut {
                Some(_) => None,
                None => auto.update(bus, true, host_max, lag.lost_ns),
            };
            if let Some(speed) = cut.or(next) {
                bus.set_cycles_per_ms(speed);
            }
            (cut, next)
        }
    }

    /// What a program at 40,000 instructions per ms does on a host that
    /// runs 60,000 of them, and has read 40,000 all along.
    fn light_scene(auto: &mut AutoSpeed, bus: &mut Bus, paced: &mut Paced) {
        bus.set_cycles_per_ms(40_000);
        for _ in 0..240 {
            paced.frame(auto, bus, 60_000.0, 0.0, 40_000);
        }
        assert_eq!(bus.clock.cycles_per_ms(), 40_000);
    }

    /// From there, a scene of which the host runs 31,200: the speed that
    /// follows, and the ms lost until then.
    fn heavier_scene(auto: &mut AutoSpeed, bus: &mut Bus, paced: &mut Paced) -> (u32, f64) {
        heavier_scene_read_as(26_000, auto, bus, paced)
    }

    /// The same with an estimate of `host_max`.
    fn heavier_scene_read_as(
        host_max: u32,
        auto: &mut AutoSpeed,
        bus: &mut Bus,
        paced: &mut Paced,
    ) -> (u32, f64) {
        let lost = paced.lost;
        for _ in 0..600 {
            paced.frame(auto, bus, 31_200.0, 0.0, host_max);
            let speed = bus.clock.cycles_per_ms();
            if speed != 40_000 {
                return (speed, (paced.lost - lost) * 1e3);
            }
        }
        panic!("the speed stays at 40,000");
    }

    /// Test Drive 4's race on an RG Vita Pro ran at 0.78 of real time until
    /// a measurement of two seconds and more had ended. The speed goes to
    /// 95% of what the host runs once 100 ms are lost, and is back within 5
    /// s of the light scene's return.
    #[test]
    fn a_heavier_scene_takes_the_speed_down_before_the_measurement_ends() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let mut auto = past_start(AutoSpeed::new(3000, None));
        auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
        let mut paced = Paced::default();
        light_scene(&mut auto, bus, &mut paced);
        let (speed, lost) = heavier_scene(&mut auto, bus, &mut paced);
        assert!((100.0..150.0).contains(&lost), "{lost} ms");
        assert!((29_000..=30_200).contains(&speed), "{speed}");
        let from = bus.clock.now_ns();
        while bus.clock.cycles_per_ms() != 40_000 {
            paced.frame(&mut auto, bus, 60_000.0, 0.0, 26_000);
            let since = bus.clock.now_ns() - from;
            assert!(since < 5_000_000_000, "{:?}", auto.lagged);
        }
    }

    /// After `seconds` of the heavy scene, how long the speed takes to be
    /// back in the light one, and the seconds the trials of more speed lost
    /// in the heavy one.
    fn way_back(seconds: u64) -> (f64, f64) {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let mut auto = past_start(AutoSpeed::new(3000, None));
        auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
        let mut paced = Paced::default();
        light_scene(&mut auto, bus, &mut paced);
        heavier_scene(&mut auto, bus, &mut paced);
        let (from, lost) = (bus.clock.now_ns(), paced.lost);
        while bus.clock.now_ns() - from < seconds * 1_000_000_000 {
            paced.frame(&mut auto, bus, 31_200.0, 0.0, 26_000);
        }
        let lost = paced.lost - lost;
        let from = bus.clock.now_ns();
        for _ in 0..3600 {
            if bus.clock.cycles_per_ms() >= 40_000 {
                assert_eq!(bus.clock.cycles_per_ms(), 40_000);
                return ((bus.clock.now_ns() - from) as f64 / 1e9, lost);
            }
            paced.frame(&mut auto, bus, 60_000.0, 0.0, 26_000);
        }
        panic!("{} {:?}", bus.clock.cycles_per_ms(), auto.lagged);
    }

    /// Trials of more speed in a heavy scene fail, and lose next to
    /// nothing. Once the scene is light again, the speed is back within the
    /// wait for the next trial, 15 s at most, and the 2 to 3 s each of the
    /// two trials up to the speed that failed, though the host's estimate
    /// reads far less.
    #[test]
    fn the_speed_comes_back_after_a_long_heavy_scene() {
        for (seconds, most) in [(5, 10.0), (10, 15.0), (20, 18.0), (30, 18.0), (60, 18.0)] {
            let (took, lost) = way_back(seconds);
            assert!(lost < 0.3, "{seconds} s: {lost} s lost");
            assert!(took < most, "{seconds} s: back after {took} s");
        }
    }

    /// No One Lives Forever on an RG Vita Pro: a fall from 59,026 left it at
    /// 44,660, and each trial went to 51,358 and failed, for two minutes.
    /// On a host that runs 50,000, the speed is within 4% of that after 30
    /// s and stays there, with next to nothing lost.
    #[test]
    fn a_trial_after_one_that_failed_goes_halfway() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let mut auto = past_start(AutoSpeed::new(3000, None));
        auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
        auto.lagged = Some(Limit {
            most: 44_660,
            left: RETEST,
            back: None,
        });
        auto.fell_at = Some(59_026);
        bus.set_cycles_per_ms(44_660);
        let mut paced = Paced::default();
        let (mut least, mut instructions, mut ns) = (u32::MAX, 0, 0);
        let start = bus.clock.now_ns();
        for _ in 0..7_800 {
            let (at, count) = (bus.clock.now_ns() - start, bus.clock.icount);
            paced.frame(&mut auto, bus, 50_000.0, 0.0, 38_000);
            if at > 30_000_000_000 {
                least = least.min(bus.clock.cycles_per_ms());
                instructions += bus.clock.icount - count;
                ns += bus.clock.now_ns() - start - at;
            }
        }
        assert!(least >= 48_000, "{least}");
        assert!(paced.lost < 0.3, "{} s lost", paced.lost);
        let mean = instructions as f64 * 1e6 / ns as f64;
        assert!(mean > 48_500.0, "{mean}");
    }

    /// Halfway holds: the speed that failed comes next, not the one before
    /// the fall, and that one only once the failed speed holds too.
    #[test]
    fn after_halfway_holds_the_speed_that_failed_comes_next() {
        let mut auto = past_start(AutoSpeed::new(3000, None));
        let m = at_limit(&mut auto, 1);
        (auto.fell_at, auto.failed_at) = (Some(34_000), Some(34_000));
        let mut speeds = vec![30_000];
        for _ in 0..12 {
            let speed = auto.decide(speeds[speeds.len() - 1], &m, true, 26_000);
            if speed != speeds[speeds.len() - 1] {
                speeds.push(speed);
            }
        }
        assert_eq!(speeds, [30_000, 31_937, 34_000, 40_000]);
        assert_eq!(auto.failed_at, None);
    }

    /// A trial comes due at the end of the measurement that is nearest to
    /// its wait: with two windows left, one of four windows is. What didn't
    /// settle before it says nothing of how long the next one takes.
    #[test]
    fn a_long_measurement_makes_no_wait_longer() {
        let next = |left: u32, last: u32| {
            let mut auto = past_start(AutoSpeed::new(3000, None));
            let m = at_limit(&mut auto, left);
            (auto.windows, auto.last_windows) = (4, last);
            auto.decide(30_000, &m, true, 26_000)
        };
        assert_eq!((next(6, 4), next(7, 4)), (34_500, 30_000));
        assert_eq!(next(5, 1), 30_000);
    }

    /// At its limit, a program at 30 frames a second on a host that keeps
    /// up.
    fn at_limit(auto: &mut AutoSpeed, left: u32) -> Measurement {
        auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
        auto.lagged = Some(Limit {
            most: 30_000,
            left,
            back: Some(40_000),
        });
        auto.fell_at = Some(40_000);
        auto.lag_wait = 16;
        auto.step = Step::Scarce;
        Measurement {
            fps: Some(30.0),
            pace: 1.0,
            ..STILL
        }
    }

    /// A trial that comes due in a measurement that lost 8% waits for the
    /// next. The limit alone went up, and the speed stayed under it.
    #[test]
    fn a_trial_waits_for_a_measurement_that_kept_up() {
        let mut auto = past_start(AutoSpeed::new(3000, None));
        let m = at_limit(&mut auto, 1);
        let hitched = Measurement { pace: 0.92, ..m };
        assert_eq!(auto.decide(30_000, &hitched, true, 26_000), 30_000);
        assert_eq!(auto.lagged.map(|limit| limit.most), Some(30_000));
        assert_eq!(auto.decide(30_000, &m, true, 26_000), 34_500);
    }

    /// A hitch in the first measurement of a trial takes the speed down a
    /// little, and the limit with it. The limit stayed over the speed, and
    /// no trial came again.
    #[test]
    fn a_hitch_as_a_trial_starts_leaves_the_way_back_open() {
        let mut auto = past_start(AutoSpeed::new(3000, None));
        let m = at_limit(&mut auto, 1);
        let mut speed = auto.decide(30_000, &m, true, 26_000);
        assert_eq!(speed, 34_500);
        let hitched = Measurement { pace: 0.94, ..m };
        speed = auto.decide(speed, &hitched, true, 26_000);
        assert!((28_000..34_500).contains(&speed), "{speed}");
        for _ in 0..40 {
            speed = auto.decide(speed, &m, true, 26_000);
        }
        assert_eq!(speed, 40_000, "{:?}", auto.lagged);
    }

    /// The same where the trial went the whole way back and ended the limit:
    /// the speed stayed at what the hitch left.
    #[test]
    fn a_hitch_after_the_whole_way_back_leaves_it_open() {
        let mut auto = past_start(AutoSpeed::new(3000, None));
        let m = at_limit(&mut auto, 1);
        auto.lag_wait = RETEST;
        let mut speed = auto.decide(30_000, &m, true, 26_000);
        assert_eq!((speed, auto.lagged), (40_000, None));
        let hitched = Measurement { pace: 0.94, ..m };
        speed = auto.decide(speed, &hitched, true, 26_000);
        assert!((28_000..40_000).contains(&speed), "{speed}");
        for _ in 0..40 {
            speed = auto.decide(speed, &m, true, 26_000);
        }
        assert_eq!(speed, 40_000, "{:?}", auto.lagged);
    }

    /// A slow loss with no limit sets one, so that the speed comes back once
    /// it ends. Test Drive 4's race stayed at 28,946 for 80 s after one.
    #[test]
    fn a_slow_loss_without_a_limit_leaves_the_way_back_open() {
        let mut auto = past_start(AutoSpeed::new(3000, None));
        let m = at_limit(&mut auto, 1);
        (auto.lagged, auto.fell_at) = (None, None);
        let losing = Measurement { pace: 0.98, ..m };
        let mut speed = 40_000;
        for _ in 0..4 {
            speed = auto.decide(speed, &losing, true, 26_000);
        }
        assert!((26_000..39_000).contains(&speed), "{speed}");
        for _ in 0..80 {
            speed = auto.decide(speed, &m, true, 26_000);
        }
        // A last step of 1% or less isn't taken.
        let back = (39_604..=40_000).contains(&speed);
        assert!(back, "{speed} {:?}", auto.lagged);
    }

    /// A slow loss at a trial's time fails no trial: none has started.
    #[test]
    fn a_trial_waits_for_a_slow_loss_to_end() {
        let mut auto = past_start(AutoSpeed::new(3000, None));
        let m = at_limit(&mut auto, 1);
        auto.pace = 0.97;
        let losing = Measurement { pace: 0.96, ..m };
        let speed = auto.decide(30_000, &losing, true, 26_000);
        assert!(speed < 30_000, "{speed}");
        assert_eq!((auto.lag_wait, auto.limit_fails), (16, 0));
    }

    /// A program at the display's rate or waiting half of the time gains
    /// nothing from a trial: the limit and the speed stay.
    #[test]
    fn a_program_that_needs_no_more_speed_gets_no_trial() {
        let next = |fps: f64, halted: f64| {
            let mut auto = past_start(AutoSpeed::new(3000, None));
            let m = Measurement {
                fps: Some(fps),
                halted,
                ..at_limit(&mut auto, 1)
            };
            let next = auto.decide(30_000, &m, true, 26_000);
            (next, auto.lagged.map(|limit| limit.most))
        };
        assert_eq!(next(70.0, 0.0), (30_000, Some(30_000)));
        assert_eq!(next(15.0, 0.6), (30_000, Some(30_000)));
        assert_eq!(next(30.0, 0.0), (34_500, Some(34_500)));
    }

    /// A host that loses 3% at the limit takes the limit down with the
    /// speed, so that trials go on from there.
    #[test]
    fn a_slow_loss_takes_the_limit_down_too() {
        let mut auto = past_start(AutoSpeed::new(3000, None));
        let m = Measurement {
            pace: 0.97,
            ..at_limit(&mut auto, 16)
        };
        let speed = (0..4)
            .map(|_| auto.decide(30_000, &m, true, 26_000))
            .find(|&speed| speed != 30_000)
            .expect("the speed goes down");
        assert!((27_000..28_500).contains(&speed), "{speed}");
        assert_eq!(auto.lagged.map(|limit| limit.most), Some(speed));
        assert_eq!(auto.lagged.and_then(|limit| limit.back), Some(40_000));
    }

    /// One frame of 300 ms among frames on time costs no speed. A scene
    /// that loses less than that in frames a little too long does.
    #[test]
    fn a_hitch_takes_no_speed_where_a_heavier_scene_does() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let mut auto = past_start(AutoSpeed::new(3000, None));
        auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
        let mut paced = Paced::default();
        light_scene(&mut auto, bus, &mut paced);
        paced.frame(&mut auto, bus, 60_000.0, 0.3, 40_000);
        for _ in 0..120 {
            paced.frame(&mut auto, bus, 60_000.0, 0.0, 40_000);
            assert_eq!(bus.clock.cycles_per_ms(), 40_000);
        }
        assert!(paced.lost > 0.25, "{} s", paced.lost);
        let (_, lost) = heavier_scene(&mut auto, bus, &mut paced);
        assert!(lost < 150.0, "{lost} ms");
    }

    /// Two frames of 85 ms in a row, on a host that has a tenth to spare.
    /// Its frames on time leave it 15 ms behind, so these are lag and no
    /// stall. They lose 137 ms at a fifth of real time, and cost no speed.
    #[test]
    fn two_long_frames_in_a_row_take_no_speed() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let mut auto = past_start(AutoSpeed::new(3000, None));
        auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
        let mut paced = Paced::default();
        light_scene(&mut auto, bus, &mut paced);
        for i in 0..240 {
            let stall = if matches!(i, 130 | 131) { 0.07 } else { 0.0 };
            paced.frame(&mut auto, bus, 40_000.0 / 0.9, stall, 40_000);
            assert_eq!(bus.clock.cycles_per_ms(), 40_000, "frame {i}");
        }
        let lag = paced.sorted.lag_ns();
        assert!(lag > LOST_NS, "{lag} ns");
    }

    /// Backlogs of 40 ms every 0.7 s are hitches, however many come in a
    /// measurement. Every 150 ms, they are a scene the host runs at 0.79.
    #[test]
    fn only_backlogs_close_together_say_what_the_host_ran() {
        const MS: u64 = 1_000_000;
        let mut losses = Losses::default();
        for i in 1..=8 {
            let ran = losses.ran(0, i * 700 * MS, i * 7_000_000, i * 40 * MS);
            assert_eq!(ran, None);
        }
        assert_eq!(losses.ran(0, 5_750 * MS, 57_500_000, 360 * MS), None);
        let ran = losses.ran(0, 5_900 * MS, 59_000_000, 400 * MS).unwrap();
        assert!((ran - 10_000.0 * 300.0 / 380.0).abs() < 1e-6, "{ran}");
        // Batches slowed for the sound ran two thirds of the instructions.
        let mut slowed = Losses::default();
        assert_eq!(slowed.ran(0, 100 * MS, 0, 40 * MS), None);
        assert_eq!(slowed.ran(0, 250 * MS, 1_000_000, 80 * MS), None);
        let ran = slowed.ran(0, 400 * MS, 2_000_000, 120 * MS).unwrap();
        assert!((ran - 2_000_000.0 / 380.0).abs() < 1e-6, "{ran}");
        // The next measurement starts without them.
        assert_eq!(losses.ran(1, 6_050 * MS, 60_500_000, 40 * MS), None);
    }

    /// Six frames that each drop 60 ms as a measurement starts: at the most
    /// the host has, that is a scene too heavy for it. On a host that reads
    /// two and a half times the speed it may be a stall, and the
    /// measurement goes on.
    #[test]
    fn well_under_what_the_host_has_a_measurement_judges_its_late_frames() {
        let next = |host_max: u32| {
            let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
            let bus = &mut cpu.bus;
            let mut auto = past_start(AutoSpeed::new(3000, None));
            auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
            bus.set_cycles_per_ms(40_000);
            assert_eq!(auto.update(bus, true, host_max, 0), None);
            (1..=6u64).find_map(|i| {
                bus.clock.icount += 40_000 * 17;
                bus.activity.swapped(1);
                auto.update(bus, true, host_max, i * 60_000_000)
            })
        };
        assert_eq!(next(40_000), Some(PROTECTED_LEAST));
        assert_eq!(next(100_000), None);
    }

    /// A load that starts while the game is measured: after a last picture,
    /// each frame reads 20 KB and drops 40 ms. That takes no speed from the
    /// play after it. The same frames with pictures are a heavier scene.
    #[test]
    fn a_load_takes_no_speed_before_the_measurement_ends() {
        let next = |draws: u64| {
            let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
            let bus = &mut cpu.bus;
            let mut auto = past_start(AutoSpeed::new(3000, None));
            auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
            bus.set_cycles_per_ms(40_000);
            assert_eq!(auto.update(bus, true, 40_000, 0), None);
            bus.activity.swapped(1);
            (1..=12u64).find_map(|i| {
                bus.clock.icount += 40_000 * 17;
                bus.activity.io_bytes += 20_000;
                bus.activity.swapped(draws);
                auto.update(bus, true, 40_000, i * 40_000_000)
            })
        };
        assert_eq!(next(1), Some(PROTECTED_LEAST));
        assert_eq!(next(0), None);
    }

    /// Only a speed under the CPU model's least goes down before the
    /// measurement ends, on a host that has less: one at it or over it, one
    /// in a range, and one under it whose host reads as much, lose more
    /// first.
    #[test]
    fn only_a_speed_under_the_least_goes_down_before_the_measurement_ends() {
        let lost_at = |mut auto: AutoSpeed, least: u32, host_max: u32| {
            let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
            let bus = &mut cpu.bus;
            auto.set_protected_least(least);
            let mut paced = Paced::default();
            light_scene(&mut auto, bus, &mut paced);
            heavier_scene_read_as(host_max, &mut auto, bus, &mut paced).1
        };
        let lost = |auto, least| lost_at(auto, least, 26_000);
        let auto = || past_start(AutoSpeed::new(3000, None));
        let under = lost(auto(), 40_500);
        assert!(under < 150.0, "{under} ms");
        let under = lost_at(auto(), 40_500, 40_499);
        assert!(under < 150.0, "{under} ms");
        let others = [
            lost(auto(), 40_000),
            lost(auto(), 30_000),
            lost(past_start(ranged(20_000, 40_000)), 112_500),
            lost_at(auto(), 40_500, 40_500),
        ];
        assert!(others.iter().all(|&ms| ms > 200.0), "{others:?} ms");
    }

    #[test]
    fn a_start_spent_in_charges_does_not_go_to_all_the_host_has() {
        use crate::timer::MAX_CYCLES;
        // Frames of nothing but charges at the starting 3000, under a
        // system seen idling, before any measurement of the host
        // (`host_max` at `MAX_CYCLES`).
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let mut auto = AutoSpeed::new(3000, None);
        auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
        auto.set_idles(true);
        bus.set_cycles_per_ms(3000);
        let mut speeds = Vec::new();
        for _ in 0..120 {
            bus.stall_charged(16_666_667);
            if let Some(speed) = auto.update(bus, true, MAX_CYCLES, 0) {
                speeds.push(speed);
                bus.set_cycles_per_ms(speed);
            }
        }
        assert!(!speeds.is_empty());
        assert!(speeds.iter().all(|&s| s < MAX_CYCLES), "{speeds:?}");
    }

    #[test]
    fn isolated_stalls_neither_end_a_step_up_nor_take_the_speed_down() {
        // Magic & Mayhem's battle at a Pentium II's least speed, on a host
        // that runs 800,000 of its instructions a ms: its disk loads stall
        // the host for single frames of 100 to 580 ms, or a few in a row,
        // between frames on time. Counted as lag, the first took a step off
        // the speed and set a cap, and with the cap set the next was no
        // stall either: three of them took it to 74,000.
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let least = crate::cpu::CpuModel::PentiumII.auto_least();
        let mut auto = AutoSpeed::new(3000, None);
        auto.set_protected_least(least);
        bus.set_cycles_per_ms(least);
        const HOST: f64 = 800_000.0;
        let mut paced = Paced::default();
        for _ in 0..120 {
            paced.frame(&mut auto, bus, HOST, 0.0, HOST as u32);
        }
        // A step up, watched, with a stall of three frames from its second
        // frame on.
        let from = bus.clock.cycles_per_ms();
        auto.start_over();
        bus.set_cycles_per_ms((from as f64 * FINE_STEP) as u32);
        auto.watch(from);
        assert_eq!(paced.frame(&mut auto, bus, HOST, 0.0, HOST as u32).0, None);
        for stall in [0.214, 0.163, 0.187] {
            assert_eq!(
                paced.frame(&mut auto, bus, HOST, stall, HOST as u32).0,
                None
            );
            assert!(auto.trying.is_some());
        }
        // Then a stall every four seconds for a minute, whatever the search
        // does meanwhile.
        for i in 0..3600 {
            let stall = match i % 240 {
                180 => 0.552,
                181 => 0.198,
                _ => 0.0,
            };
            let (cut, _) = paced.frame(&mut auto, bus, HOST, stall, HOST as u32);
            assert_eq!(cut, None, "frame {i}");
            assert!(bus.clock.cycles_per_ms() >= least, "frame {i}");
        }
        assert_eq!(auto.lagged, None);
        assert_eq!(auto.fell_at, None);
        assert!(paced.sorted.lag_ns() == 0, "{:?}", paced.sorted);
    }

    #[test]
    fn steady_lag_still_ends_a_step_up_and_takes_the_speed_down() {
        // The host runs 150,000 of the program's instructions a ms: a step
        // up from 112,500, where its frames run on time, to twice that falls
        // behind from the first frame, and ends within the frames the watch
        // takes.
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let least = crate::cpu::CpuModel::PentiumII.auto_least();
        let mut auto = AutoSpeed::new(3000, None);
        auto.set_protected_least(least);
        bus.set_cycles_per_ms(least);
        let mut paced = Paced::default();
        for _ in 0..120 {
            paced.frame(&mut auto, bus, 150_000.0, 0.0, 150_000);
        }
        let from = bus.clock.cycles_per_ms();
        auto.start_over();
        bus.set_cycles_per_ms(from * 2);
        auto.watch(from);
        let cut = (0..TRY_BEHIND_FRAMES)
            .find_map(|_| paced.frame(&mut auto, bus, 150_000.0, 0.0, 150_000).0);
        assert!(cut.is_some_and(|speed| speed < from * 2), "{cut:?}");
        // A host that runs 80,000 a ms while its estimate reads ten times
        // that: the measurements behind take the speed down to what it
        // keeps up with.
        for _ in 0..1200 {
            paced.frame(&mut auto, bus, 80_000.0, 0.0, 800_000);
        }
        let speed = bus.clock.cycles_per_ms();
        assert!(speed <= 80_000, "{speed}, {:?}", auto.lagged);
        assert!(paced.sorted.lag_ns() > 0);
    }

    #[test]
    fn a_stall_without_a_run_on_time_before_it_is_one_in_its_measurement() {
        // Grom's loads (#783), on a host that runs 800,000 of the program's
        // instructions a ms: a frame of 70 ms of the host's own, which the
        // frames on time around it make a stall, and four frames later one
        // of 260 ms, which has no run on time before it, and which the frame
        // watch takes for lag. Its measurement is a stall: its other frames
        // ran on time.
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let least = crate::cpu::CpuModel::PentiumII.auto_least();
        let mut auto = AutoSpeed::new(3000, None);
        auto.set_protected_least(least);
        bus.set_cycles_per_ms(least);
        let mut paced = Paced::default();
        for i in 0..2400 {
            let stall = match i % 240 {
                120 => 0.070,
                124 => 0.260,
                _ => 0.0,
            };
            paced.frame(&mut auto, bus, 800_000.0, stall, 800_000);
            assert!(bus.clock.cycles_per_ms() >= least, "frame {i}");
        }
        assert!(paced.sorted.lag_ns() > 0, "{:?}", paced.sorted);
        assert_eq!((auto.lagged, auto.fell_at), (None, None));
    }

    #[test]
    fn a_stall_that_ends_a_measurement_is_one_in_the_next() {
        // Grom's loads (#783) stall every third frame, so a measurement ends
        // on one about as often. The pacer drops its backlog at the next
        // frame, in the next measurement, which judges it by the frames on
        // time before it, and counts it once.
        let mut frames = Frames::default();
        for _ in 0..10 {
            frames.frame(unsorted(5_000_000, 0));
        }
        frames.frame(unsorted(90_000_000, 0));
        assert_eq!(frames.stall_ns(), 0);
        frames.start();
        for _ in 0..10 {
            frames.frame(unsorted(5_000_000, 40_000_000));
        }
        assert_eq!(frames.stall_ns(), 40_000_000);
        // Late frames a few times as long as those on time before them
        // stay lag across the start too.
        let mut frames = Frames::default();
        for _ in 0..10 {
            frames.frame(unsorted(10_000_000, 0));
        }
        frames.frame(unsorted(30_000_000, 0));
        frames.start();
        for _ in 0..10 {
            frames.frame(unsorted(5_000_000, 20_000_000));
        }
        assert_eq!(frames.stall_ns(), 0);
    }

    #[test]
    fn stalls_every_few_frames_are_left_out_of_the_pace() {
        // Grom's loads with its files not in the host's cache (#783): every
        // third frame stalls the host for 90 ms, between frames on time.
        // Too close together for the frame watch's run on time
        // (`STALL_RUN`), they are lag to it, and the measurements leave them
        // out of the pace (`Frames`): the speed keeps the Pentium II's
        // least.
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let least = crate::cpu::CpuModel::PentiumII.auto_least();
        let mut auto = AutoSpeed::new(3000, None);
        auto.set_protected_least(least);
        bus.set_cycles_per_ms(least);
        let mut paced = Paced::default();
        let mut probes = 0;
        for i in 0..1800 {
            let stall = if i % 3 == 2 { 0.090 } else { 0.0 };
            let was = matches!(auto.step, Step::Probed { .. });
            paced.frame(&mut auto, bus, 800_000.0, stall, 800_000);
            assert!(bus.clock.cycles_per_ms() >= least, "frame {i}");
            probes += u32::from(!was && matches!(auto.step, Step::Probed { .. }));
        }
        assert!(paced.sorted.lag_ns() > 0, "{:?}", paced.sorted);
        // No limits from the measurements, which would have a slow host.
        // A step up's watch still sees the drops, and limits the probes
        // that fall behind, which back off.
        assert!(auto.pace >= KEPT_UP, "{}", auto.pace);
        assert_eq!(auto.slow_host, None);
        assert!(probes <= 3, "{probes} probes");
    }

    #[test]
    fn a_step_ups_watch_while_starting_ends_once_the_host_shows_more() {
        // Grom's first seconds (#783): while the emulator starts, the host's
        // estimate reads 38,800, and a step up to it falls behind for three
        // frames. Then the game loads with the estimate at 500,000, and its
        // menu draws a frame a second for each 2000 instructions per ms.
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let least = crate::cpu::CpuModel::PentiumII.auto_least();
        let mut auto = AutoSpeed::new(3000, None);
        auto.set_protected_least(least);
        bus.set_cycles_per_ms(38_794);
        auto.watch(37_090);
        let behind = 29_300_000;
        for _ in 1..TRY_BEHIND_FRAMES {
            assert_eq!(auto.falling_behind(bus, unsorted(behind, 0)), None);
        }
        assert_eq!(auto.falling_behind(bus, unsorted(behind, 0)), Some(37_090));
        assert_eq!(auto.lagged, limit(37_090, RETEST));
        // The limits end after `JUDGED` measurements with the estimate at
        // four times the cap or more, and the load gets all the host has.
        let work = Measurement {
            output: 2e6,
            ..STILL
        };
        let mut speed = 37_090;
        for _ in 0..JUDGED {
            speed = auto.decide(speed, &work, true, 500_000);
        }
        assert_eq!((auto.lagged, auto.fell_at), (None, None));
        assert_eq!(speed, 500_000);
        // The menu keeps the Pentium II's least speed.
        let menu = game(1.0 / 2000.0, 60.0);
        for _ in 0..200 {
            speed = auto.decide(speed, &menu(speed), true, 500_000);
            assert!(speed >= least, "{speed}");
        }
        // A measurement behind without a stall still takes it down.
        let behind = Measurement {
            pace: 0.6,
            ..menu(speed)
        };
        let down = auto.decide(speed, &behind, true, 60_000);
        assert!(down < least, "{down}");
    }

    #[test]
    fn limits_from_seconds_of_stalls_end_once_the_host_shows_more() {
        // Grom's load with seconds of host stalls (#783): its frames come at
        // 500 a second, two measurements are mostly stalls, the host's
        // estimate falls to about the speed, and the measurements behind
        // set the limits, which take the speed to under the Pentium II's
        // least. Then the stalls end, the estimate reads 500,000, and the
        // menu draws a frame a second for each 8000 instructions per ms.
        let least = crate::cpu::CpuModel::PentiumII.auto_least();
        let mut auto = past_start(AutoSpeed::new(3000, None));
        auto.set_protected_least(least);
        let load = game(1.0 / 400.0, 1000.0);
        let mut speed = 199_249;
        for _ in 0..2 {
            let stalled = Measurement {
                pace: 0.3,
                ..load(speed)
            };
            speed = auto.decide(speed, &stalled, true, speed + speed / 25);
        }
        assert!(auto.lagged.is_some());
        assert!(speed < least, "{speed}");
        let menu = game(1.0 / 8000.0, 60.0);
        let mut back = None;
        for i in 0..20 {
            speed = auto.decide(speed, &menu(speed), true, 500_000);
            if speed >= least {
                back = back.or(Some(i));
            }
        }
        assert_eq!((auto.lagged, auto.fell_at), (None, None));
        assert!(back.is_some_and(|i| i <= JUDGED as usize), "{back:?}");
        assert!(speed >= least, "{speed}");
    }

    #[test]
    fn limits_that_ended_leave_no_slow_host_behind() {
        // Limits from a slow start, with the estimate at 7,500, rose past
        // what the host has and ended. A program that falls behind later,
        // while the estimate reads far more all along, keeps the limits it
        // sets: the host is no faster than when it fell behind.
        let program = game(1.0 / 4000.0, 1000.0);
        let behind = |speed| Measurement {
            pace: 0.6,
            ..program(speed)
        };
        let mut auto = past_start(AutoSpeed::new(3000, None));
        auto.slow_host = Some(7_500);
        let mut speed = 100_000;
        auto.decide(speed, &program(speed), true, HOST);
        assert_eq!(auto.slow_host, None);
        auto.decide(speed, &behind(speed), true, HOST);
        speed = auto.decide(speed, &behind(speed), true, HOST);
        assert!(auto.lagged.is_some());
        // Until the limit's trial, the estimate reading far more doesn't
        // end it.
        for _ in 1..RETEST {
            speed = auto.decide(speed, &program(speed), true, HOST);
        }
        assert!(auto.lagged.is_some(), "{speed}");
        assert_eq!(auto.far_more, 0);
        // Limits a heavier scene ended after that measurement's check: the
        // next fall behind starts its own slow host.
        let mut auto = past_start(AutoSpeed::new(3000, None));
        auto.slow_host = Some(7_500);
        auto.pace = 0.9;
        auto.decide(100_000, &behind(100_000), true, HOST);
        assert!(auto.lagged.is_some());
        assert_eq!(auto.slow_host, Some(HOST));
    }

    #[test]
    fn a_first_measurement_behind_goes_to_what_the_host_ran() {
        // Omikron's dialogue where frames cost the host less (#849): a step
        // up from 20,000 runs at 0.88 of real time, not enough for the
        // smoothed pace to say the host lagged, and the estimate reads half
        // of what the host ran. The speed goes to what it ran, as it would
        // once lagged, not to the estimate.
        let mut auto = AutoSpeed::new(3000, None);
        auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
        let frames = |speed: u32, pace: f64| Measurement {
            fps: Some(speed as f64 * 0.0009),
            refresh: 60.0,
            pace,
            ..STILL
        };
        let up = auto.decide(20_000, &frames(20_000, 1.0), true, 46_804);
        assert_eq!(up, 46_804);
        assert_eq!(auto.decide(up, &frames(up, 0.88), true, 20_594), 39_128);
        assert_eq!(auto.lagged, None);
    }

    /// Alien Legacy's frame copy where little changed: its REPE CMPSD loop
    /// writes the last dword of each of the 200 rows it compares, ten
    /// instructions apart.
    fn copy_changes(bus: &mut Bus) {
        for row in 0..200 {
            bus.clock.icount += 10;
            bus.write_32(0xA0000 + row * 320 + 316, 0x0101_0101);
        }
    }

    #[test]
    fn a_frame_copied_as_what_changed_counts() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        crate::interrupts::int10::set_mode(&mut cpu, 0x13);
        let bus = &mut cpu.bus;
        bus.activity.set_screen(screen_bytes(bus), linear_screen(bus));
        for _ in 0..5 {
            bus.clock.icount += 100_000;
            copy_changes(bus);
        }
        // The last one ends with the next write.
        bus.clock.icount += 100_000;
        bus.write_8(0xA0000, 1);
        assert_eq!((bus.activity.bursts, bus.activity.copies), (0, 5));
        // A sprite of the same bytes in one place is no frame.
        for _ in 0..5 {
            bus.clock.icount += 100_000;
            for row in 0..50 {
                bus.clock.icount += 10;
                for x in (160..176).step_by(4) {
                    bus.write_32(0xA0000 + (100 + row) * 320 + x, 0x0202_0202);
                }
            }
        }
        bus.clock.icount += 100_000;
        bus.write_8(0xA0000, 1);
        assert_eq!((bus.activity.bursts, bus.activity.copies), (0, 5));
        // Nor is a mouse pointer at the top and a clock at the bottom.
        for _ in 0..5 {
            bus.clock.icount += 100_000;
            for row in 0..16 {
                bus.write_32(0xA0000 + row * 320 + 100, 0x0303_0303);
                bus.write_32(0xA0000 + (190 + row % 8) * 320 + 280, 0x0303_0303);
            }
        }
        bus.clock.icount += 100_000;
        bus.write_8(0xA0000, 1);
        assert_eq!((bus.activity.bursts, bus.activity.copies), (0, 5));
    }

    #[test]
    fn interleaved_rows_make_no_copies() {
        // CGA graphics: odd rows 8 KB above the even ones, so two rows of
        // a sprite reach across half the screen's 16,000 bytes.
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        crate::interrupts::int10::set_mode(&mut cpu, 0x04);
        let bus = &mut cpu.bus;
        bus.activity.set_screen(screen_bytes(bus), linear_screen(bus));
        for _ in 0..5 {
            bus.clock.icount += 100_000;
            for row in 0..200 {
                bus.write_8(0xB8000 + (row % 2) * 0x2000 + (row / 2) * 80 + 40, 0xFF);
            }
        }
        bus.clock.icount += 100_000;
        bus.write_8(0xB8000, 1);
        assert_eq!((bus.activity.bursts, bus.activity.copies), (0, 0));
    }

    /// The speeds `auto` runs a game at that draws a frame in memory in
    /// `per_frame` instructions, as fast as it can, and copies to the
    /// screen only what changed, for `seconds` of emulated time.
    fn run_copying(protected: bool, per_frame: u64, seconds: u64) -> Vec<u32> {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        crate::interrupts::int10::set_mode(&mut cpu, 0x13);
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(3000);
        let mut auto = AutoSpeed::new(3000, None);
        let mut speeds = Vec::new();
        while bus.clock.now_ns() < seconds * 1_000_000_000 {
            bus.clock.icount += per_frame;
            copy_changes(bus);
            bus.sync_display();
            // Keeping real time: nothing dropped.
            if let Some(speed) = auto.update(bus, protected, 2_000_000, 0) {
                bus.set_cycles_per_ms(speed);
                speeds.push(speed);
            }
        }
        speeds
    }

    #[test]
    fn a_game_that_copies_what_changed_gets_the_speed_its_frames_need() {
        // 1.2 million instructions a frame: the 70 frames a second the
        // display shows at about 84,000 instructions per ms.
        let speeds = run_copying(true, 1_200_000, 60);
        let settled = *speeds.last().unwrap();
        assert!((70_000..=100_000).contains(&settled), "{:?}", speeds);
        assert!(speeds.iter().all(|&s| s <= 200_000), "{:?}", speeds);
        // A real-mode program's copies don't count: the real-mode speed.
        assert!(run_copying(false, 1_200_000, 10).iter().all(|&s| s == 3000));
    }

    /// The speeds `auto` runs a program at under the frame rate cap `cap`,
    /// aiming for `target` frames a second, from 200,000 instructions per
    /// ms on for `seconds` of emulated time. The program draws a frame in
    /// `frame` instructions and shows it with a present that doesn't wait
    /// for the retrace.
    fn run_presenting(cap: crate::frame_cap::Cap, target: u32, frame: u64, seconds: u64) -> Vec<u32> {
        run_presenting_by(cap, target, &[frame], seconds)
    }

    /// `run_presenting` with each frame taking the next of `frames`
    /// instructions, in turn.
    fn run_presenting_by(
        cap: crate::frame_cap::Cap,
        target: u32,
        frames: &[u64],
        seconds: u64,
    ) -> Vec<u32> {
        let mut next = frames.iter().cycle();
        let frame = move |bus: &mut Bus| {
            bus.clock.icount += next.next().unwrap();
            1
        };
        run_program(cap, target, seconds, frame).0
    }

    /// Whether the last three speeds of `held` are within 10% of the
    /// least and the most of the last three of `free`.
    fn ends_within(held: &[u32], free: &[u32]) -> bool {
        let free = &free[free.len() - 3..];
        let low = free.iter().min().unwrap() * 9 / 10;
        let high = free.iter().max().unwrap() * 11 / 10;
        held[held.len() - 3..].iter().all(|speed| (low..=high).contains(speed))
    }

    #[test]
    fn uneven_frames_under_the_frame_rate_cap_dont_take_the_speed_down() {
        use crate::frame_cap::Cap;
        // Frames of 150,000 and 1,350,000 instructions by turns, 267 a
        // second at 200,000 as with 750,000 each (#1137). Under the cap
        // they show 60 at any speed above 45,000, and the speed comes
        // down as a synced game's does, to where it goes without the cap.
        let works = [150_000, 1_350_000];
        let free = run_presenting_by(Cap::Off, 60, &works, 150);
        let held = run_presenting_by(Cap::Auto, 60, &works, 150);
        assert!(held.iter().all(|&speed| speed > 35_000), "{held:?}");
        assert!(ends_within(&held, &free), "{held:?}, without {free:?}");
        // A frame presented twice, the second present at once: the hold of
        // the second is no reason to take the speed down.
        let works = [1_500_000, 0];
        let held = run_presenting_by(Cap::Auto, 60, &works, 60);
        assert!(held.iter().all(|&speed| speed > 40_000), "{held:?}");
    }

    #[test]
    fn the_frame_rate_cap_doesnt_change_the_speed_a_program_gets() {
        use crate::frame_cap::Cap;
        // 750,000 instructions a frame: 267 frames a second at 200,000
        // instructions per ms, and 60 at 45,000. Without a cap the speed
        // comes down to where the frames are the 60 it aims for.
        let free = run_presenting(Cap::Off, 60, 750_000, 60);
        let settled = *free.last().unwrap();
        assert!((40_000..=60_000).contains(&settled), "{:?}", free);
        // Held to 60, the program shows 60 at any speed above that, as
        // a game synced to a 60 Hz display does. The speed comes down as
        // that game's does, by steps that try less, to the same speed.
        let (synced_speeds, _) = run_program(Cap::Off, 60, 150, synced(750_000));
        let near = |a: u32, b: u32| a.abs_diff(b) <= b / 20;
        for cap in [Cap::Auto, Cap::Fps(60)] {
            let held = run_presenting(cap, 60, 750_000, 150);
            let (end, synced_end) = (*held.last().unwrap(), *synced_speeds.last().unwrap());
            assert!(near(end, synced_end), "{cap:?}: {held:?}, synced {synced_speeds:?}");
            assert!((40_000..=60_000).contains(&end), "{held:?}");
        }
        // A cap of 30 is the rate the speed aims for (the cap shows no
        // more), and the speed ends where aiming for 30 without a cap
        // takes it.
        let free = run_presenting(Cap::Off, 30, 750_000, 150);
        let held = run_presenting(Cap::Fps(30), 60, 750_000, 150);
        assert!(ends_within(&held, &free), "{held:?}, without {free:?}");
    }

    /// The speeds `auto` runs a program at under the frame rate cap `cap`,
    /// aiming for `target` frames a second, from 200,000 instructions per
    /// ms on for `seconds` of emulated time (at least ten), and the frames
    /// it showed a second over the last ten. `frame` runs the program up
    /// to its next present (instructions, and waits on the clock through
    /// `idle_until`) and gives the number of presents it makes then, one
    /// after the other. A held present's thread blocks, and the machine
    /// idles.
    fn run_program(
        cap: crate::frame_cap::Cap,
        target: u32,
        seconds: u64,
        frame: impl FnMut(&mut Bus) -> u32,
    ) -> (Vec<u32>, f64) {
        let machine = Machine {
            cap,
            target,
            ..Machine::default()
        };
        let ran = machine.run(seconds, frame);
        (
            ran.speeds[1..].iter().map(|&(_, speed)| speed).collect(),
            ran.shown,
        )
    }

    /// What `run_program` runs a program on: the frame rate cap, the frame
    /// rate aimed for, the speed it starts at, the host's estimate at an
    /// emulated time, and the emulated time dropped behind the wall clock
    /// for lag up to then.
    struct Machine {
        cap: crate::frame_cap::Cap,
        target: u32,
        start: u32,
        host: fn(u64) -> u32,
        lost: fn(u64) -> u64,
    }

    impl Default for Machine {
        fn default() -> Self {
            Self {
                cap: crate::frame_cap::Cap::Off,
                target: 60,
                start: 200_000,
                host: |_| HOST,
                lost: |_| 0,
            }
        }
    }

    /// A run on a `Machine`.
    struct Ran {
        /// Each speed `auto` ran at, and from when.
        speeds: Vec<(u64, u32)>,
        /// The frames shown a second over the last ten seconds.
        shown: f64,
        /// The probes up (`PROBE_STEP`) begun.
        probes: u32,
        /// The emulated time run, and of it above the speed each probe
        /// came from.
        ns: u64,
        probing_ns: u64,
    }

    impl Ran {
        /// The speed from `from_s` seconds on, weighed by the emulated time
        /// each held, and the least and most of it.
        fn from(&self, from_s: u64) -> (u32, u32, u32) {
            let from = from_s * 1_000_000_000;
            let (mut sum, mut least, mut most) = (0.0, u32::MAX, 0);
            for (i, &(at, speed)) in self.speeds.iter().enumerate() {
                let end = self.speeds.get(i + 1).map_or(self.ns, |&(next, _)| next);
                if end <= from {
                    continue;
                }
                sum += (end - at.max(from)) as f64 * speed as f64;
                (least, most) = (least.min(speed), most.max(speed));
            }
            ((sum / (self.ns - from) as f64) as u32, least, most)
        }
    }

    impl Machine {
        fn run(&self, seconds: u64, mut frame: impl FnMut(&mut Bus) -> u32) -> Ran {
            let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
            let bus = &mut cpu.bus;
            bus.set_cycles_per_ms(self.start);
            bus.frame_cap.set(self.cap);
            let mut auto = AutoSpeed::new(3000, Some(self.target));
            let mut ran = Ran {
                speeds: vec![(0, self.start)],
                shown: 0.0,
                probes: 0,
                ns: 0,
                probing_ns: 0,
            };
            let last_from = seconds.saturating_sub(10) * 1_000_000_000;
            let mut shown = 0;
            let mut probing = None;
            while bus.clock.now_ns() < seconds * 1_000_000_000 {
                let before = bus.clock.now_ns();
                for _ in 0..frame(bus) {
                    while let Some(until) = bus.frame_cap.wait(bus.clock.now_ns(), None) {
                        idle_until(bus, until);
                    }
                    bus.frame_cap.shown(bus.clock.now_ns());
                    bus.activity.swapped(1);
                    shown += u64::from(bus.clock.now_ns() >= last_from);
                }
                let now = bus.clock.now_ns();
                if probing.is_some_and(|from| bus.clock.cycles_per_ms() > from) {
                    ran.probing_ns += now - before;
                }
                if let Some(speed) = auto.update(bus, true, (self.host)(now), (self.lost)(now)) {
                    bus.set_cycles_per_ms(speed);
                    ran.speeds.push((now, speed));
                }
                match auto.step {
                    Step::Probed { from, .. } => {
                        ran.probes += u32::from(probing.is_none());
                        probing = Some(from);
                    }
                    _ => probing = None,
                }
            }
            ran.ns = bus.clock.now_ns();
            ran.shown = shown as f64 / 10.0;
            ran
        }
    }

    /// The machine idles until `ns`, as a thread that waits does.
    fn idle_until(bus: &mut Bus, ns: u64) {
        let left = ns.saturating_sub(bus.clock.now_ns());
        let idle = (left * bus.clock.cycles_per_ms() as u64).div_ceil(1_000_000);
        bus.clock.icount += idle;
        bus.clock.idle += idle;
    }

    /// A program that runs a step of its simulation on the clock, as
    /// Grom's menu does: once 33 ms have passed since the last step
    /// ended, a step of `step` instructions, then frames of `frame`
    /// instructions until the next is due.
    fn stepping(step: u64, frame: u64) -> impl FnMut(&mut Bus) -> u32 {
        let mut due = 0;
        move |bus| {
            if bus.clock.now_ns() >= due {
                bus.clock.icount += step;
                due = bus.clock.now_ns() + 33_000_000;
            }
            bus.clock.icount += frame;
            1
        }
    }

    /// A program that draws a frame of `work` instructions `fps` times a
    /// second on the clock, and presents it `presents` times.
    fn on_the_clock(fps: u64, work: u64, presents: u32) -> impl FnMut(&mut Bus) -> u32 {
        let mut next = 0;
        move |bus| {
            idle_until(bus, next);
            next = bus.clock.now_ns().max(next) + 1_000_000_000 / fps;
            bus.clock.icount += work;
            presents
        }
    }

    /// A program that draws frames of `work` instructions and waits for
    /// the next retrace of a 60 Hz display to show each.
    fn synced(work: u64) -> impl FnMut(&mut Bus) -> u32 {
        move |bus| {
            bus.clock.icount += work;
            let refresh = 1_000_000_000 / 60;
            idle_until(bus, bus.clock.now_ns().div_ceil(refresh) * refresh);
            1
        }
    }

    #[test]
    fn a_program_held_in_bursts_between_steps_gets_the_speed_to_show_the_cap() {
        use crate::frame_cap::Cap;
        // Steps of 20 million instructions (133 ms at 150,000), frames of
        // 420,000 (2.8 ms). Without the cap it draws twelve frames in the
        // 33 ms after each step, of which a display of 60 Hz shows two or
        // three, and counts as drawing 60 at a low speed. Under the cap
        // the frames it shows count, and the speed goes up until the
        // steps are short enough to show the cap's rate, short of all
        // the host has.
        let (free, _) = run_program(Cap::Off, 60, 180, stepping(20_000_000, 420_000));
        let (held, shown) = run_program(Cap::Auto, 60, 180, stepping(20_000_000, 420_000));
        let settled = &held[held.len() - 4..];
        assert!(shown >= 57.0, "{shown}: {held:?}");
        assert!(settled.iter().all(|&speed| speed < HOST / 2), "{held:?}");
        assert!(
            settled.iter().all(|&speed| speed > *free.last().unwrap()),
            "{held:?}, without {free:?}"
        );
    }

    #[test]
    fn programs_held_short_of_the_cap_for_other_reasons_get_no_more_speed() {
        use crate::frame_cap::Cap;
        // Frame-driven, one long frame and two short ones (#1137); a game
        // that draws 30 frames a second on the clock, as Myth: The Fallen
        // Lords does; and a movie of 15 frames a second whose every frame
        // is presented twice, the second present held a frame time. None
        // shows more with more speed, and each settles where it does
        // without the cap.
        let works = [1_400_000, 50_000, 50_000];
        let free = run_presenting_by(Cap::Off, 60, &works, 240);
        let held = run_presenting_by(Cap::Auto, 60, &works, 240);
        assert!(ends_within(&held, &free), "{held:?}, without {free:?}");
        for (fps, work, presents) in [(30, 1_000_000, 1), (15, 2_000_000, 2)] {
            let (free, _) = run_program(Cap::Off, 60, 120, on_the_clock(fps, work, presents));
            let (held, _) = run_program(Cap::Auto, 60, 120, on_the_clock(fps, work, presents));
            assert!(ends_within(&held, &free), "{fps}: {held:?}, without {free:?}");
        }
    }

    /// Dark Omen's movies (#1889): a decoder thread needs `work`
    /// instructions a picture, gives up its turn with Sleep(0) after each,
    /// and shows at most 15 a second, while the main thread spins on the
    /// clock and input, which the idle skip skips to the end of each of
    /// its 20 ms turns. While the decoder works, those turns are `handed`
    /// over (`Clock::handed_over`); while it waits for its next picture,
    /// they are plain waits. The first two seconds are the desktop, halted.
    fn decoding(work: u64, handed: bool) -> impl FnMut(&mut Bus) -> u32 {
        const TURN_NS: u64 = 20_000_000;
        let (mut start, mut shown, mut done) = (None, 0, 0);
        move |bus| {
            let now = bus.clock.now_ns();
            if now < 2_000_000_000 {
                idle_until(bus, now + 100_000_000);
                return 0;
            }
            let start = *start.get_or_insert(now);
            let due = (now - start) * 15 / 1_000_000_000 + 1;
            if shown >= due {
                idle_until(bus, start + (due * 1_000_000_000).div_ceil(15));
                return 0;
            }
            let turn = TURN_NS * bus.clock.cycles_per_ms() as u64 / 1_000_000;
            let ran = turn.min(work - done);
            bus.clock.icount += ran;
            done += ran;
            let picture = done == work;
            if picture {
                (done, shown) = (0, shown + 1);
            }
            bus.clock.icount += turn;
            bus.clock.idle += turn;
            if handed {
                bus.clock.handed_over += turn;
            }
            u32::from(picture)
        }
    }

    #[test]
    fn a_thread_that_spins_while_another_works_is_not_halted() {
        // 7.8 million instructions a picture, as Dark Omen's decoder takes,
        // from a Pentium II's least speed, where the game's load left it.
        let machine = Machine {
            start: 112_500,
            ..Machine::default()
        };
        let ran = machine.run(60, decoding(7_800_000, true));
        assert!(ran.shown >= 14.0, "{}: {:?}", ran.shown, ran.speeds);
        // The turns counted as halted held the speed where the decoder
        // showed fewer than two thirds of the pictures.
        let held = machine.run(60, decoding(7_800_000, false));
        assert!(held.shown < 10.0, "{}: {:?}", held.shown, held.speeds);
    }

    /// A movie that keeps up: a decoder thread takes `work` instructions a
    /// picture and shows 15 a second, and between pictures it spins on the
    /// clock as the main thread does. Both loops are skipped to the end of
    /// their turns, and each thread could take the processor from the
    /// other, so with `handed` the skipped turns are handed over
    /// (`Clock::handed_over`), though neither thread has work.
    fn spinning(work: u64, handed: bool) -> impl FnMut(&mut Bus) -> u32 {
        let (mut start, mut shown) = (None, 0);
        move |bus| {
            let now = bus.clock.now_ns();
            let start = *start.get_or_insert(now);
            let due = (now - start) * 15 / 1_000_000_000 + 1;
            if shown >= due {
                let idle = bus.clock.idle;
                idle_until(bus, start + (due * 1_000_000_000).div_ceil(15));
                if handed {
                    bus.clock.handed_over += bus.clock.idle - idle;
                }
                return 0;
            }
            bus.clock.icount += work;
            shown += 1;
            1
        }
    }

    #[test]
    fn threads_that_all_spin_wait() {
        // The turns handed over count as work only as far as a thread
        // worked: two threads that spin while there is nothing to do wait
        // as a halted program does, and more speed brings nothing.
        let machine = Machine {
            start: 112_500,
            ..Machine::default()
        };
        let spun = machine.run(60, spinning(1_000_000, true));
        let halted = machine.run(60, spinning(1_000_000, false));
        let (_, _, most) = spun.from(0);
        let (_, _, halted_most) = halted.from(0);
        assert!(most <= halted_most, "{:?} {:?}", spun.speeds, halted.speeds);
        assert!(spun.shown >= 14.0, "{}", spun.shown);
    }

    /// A machine that starts at 20,000.
    fn from_20000() -> Machine {
        Machine {
            start: 20_000,
            ..Machine::default()
        }
    }

    /// The machine runs until `ns` without halting, as a program that
    /// waits in a loop does.
    fn busy_until(bus: &mut Bus, ns: u64) {
        let left = ns.saturating_sub(bus.clock.now_ns());
        bus.clock.icount += (left * bus.clock.cycles_per_ms() as u64).div_ceil(1_000_000);
    }

    /// Quake's timedemo after its loading screen: for `loading_ns`, a
    /// frame each 125 ms with 212 KB from the drive (1.7 MB a second), and
    /// then scenes of 1.5 s whose frames take `least` to twice that many
    /// instructions, each frame 10% more or less.
    fn timedemo(loading_ns: u64, least: u64) -> impl FnMut(&mut Bus) -> u32 {
        let mut i = 0u64;
        move |bus| {
            let now = bus.clock.now_ns();
            if now < loading_ns {
                busy_until(bus, (now / 125_000_000 + 1) * 125_000_000);
                bus.activity.io_bytes += 212_500;
                return 1;
            }
            i += 1;
            let scene = now / 1_500_000_000;
            let weight = (scene.wrapping_mul(2_654_435_761) >> 7) % 1000;
            let jitter = (i.wrapping_mul(40_503) >> 3) % 200;
            bus.clock.icount += least * (1000 + weight) / 1000 * (900 + jitter) / 1000;
            1
        }
    }

    #[test]
    fn a_timedemo_after_its_loading_screen_gets_the_speed_the_host_has() {
        // Frames of 7 to 14 million instructions: 57 to 28 frames a second
        // at 400,000, half of what the host has, as far as a probe goes.
        // The loading screen draws 8 a second at 20,000; judged as one
        // scene with the timedemo, the knee came out near 20,000 (#1160).
        let from_20000 = from_20000();
        let ran = from_20000.run(150, timedemo(2_100_000_000, 7_000_000));
        let (mean, least, _) = ran.from(90);
        assert!(mean >= 300_000 && least >= 200_000, "{:?}", ran.speeds);
        // A cluster of stalls while it loads (#783): the host's estimate
        // reads 75,000, and 60% of the time dropped counts as lag.
        let stalls = Machine {
            host: |ns| if ns < 2_100_000_000 { 75_000 } else { HOST },
            lost: |ns| ns.min(2_100_000_000) * 6 / 10,
            ..from_20000
        };
        let ran = stalls.run(150, timedemo(2_100_000_000, 7_000_000));
        let (mean, least, _) = ran.from(90);
        assert!(mean >= 300_000 && least >= 200_000, "{:?}", ran.speeds);
    }

    #[test]
    fn a_step_up_into_a_lighter_scene_is_judged_from_there() {
        // Quake (#1160): its loading screen drew 8 frames a second at
        // 20,000, and the timedemo 41 at 80,000 right after, 5.1 times the
        // frames for 4 times the speed: another scene. The search goes on
        // from 80,000 as from its first measurement, and when the next step
        // draws fewer frames, that tells it the scene changed again, and it
        // goes on. Judged from the loading screen's 8, the timedemo's 36 at
        // the next step put the knee at 90,000.
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Raised {
            from: 20_000,
            fps: 8.0,
            below: (5_000, 2.0),
        };
        let at = |fps| Measurement {
            fps: Some(fps),
            ..STILL
        };
        let mut speed = auto.decide(80_000, &at(41.0), true, HOST);
        let Step::Raised { below, .. } = auto.step else {
            panic!("{:?}", auto.step)
        };
        assert_eq!(below.0, 80_000);
        for _ in 0..JUDGED - 1 {
            speed = auto.decide(speed, &at(36.0), true, HOST);
        }
        assert!(speed > 136_000, "{speed}: {:?}", auto.step);
    }

    #[test]
    fn a_heavier_scene_under_a_step_up_does_not_stop_the_search() {
        // The step up from 20,000 lands in a heavier scene: 40 frames a
        // second there, 32 at 80,000, and the knee reckoned from the two
        // is under 20,000. The scene's frames follow the speed, a frame for
        // each 2500 instructions per ms, a quarter more or less from one
        // measurement to the next as Quake's timedemo does, which the
        // small steps up a hold tries can't tell from noise but now and
        // then. The search goes on from 80,000 to the refresh rate, 70
        // frames a second at 175,000.
        let mut auto = AutoSpeed::new(3000, None);
        let mut speed = 20_000;
        let mut speeds = Vec::new();
        let mut seed = 1;
        for i in 0..120 {
            let per = if i == 0 { 500.0 } else { 2500.0 };
            let m = Measurement {
                fps: Some(speed as f64 / per * noise(&mut seed, 0.25)),
                ..STILL
            };
            speed = auto.decide(speed, &m, true, HOST);
            speeds.push(speed);
        }
        // Within 20 measurements, ten seconds, about as long as Quake's
        // timedemo runs: the small steps a hold tries take minutes.
        assert!(speeds[20..].iter().all(|&s| s >= 120_000), "{speeds:?}");
    }

    #[test]
    fn a_long_run_of_scenes_does_not_swing() {
        // Ten minutes of scenes whose frames take 12 to 24 million
        // instructions, short of 60 frames a second at any speed the host
        // has: the speed goes up to what the host has, and probes don't
        // keep coming, or swing it up and down.
        let ran = from_20000().run(600, timedemo(2_100_000_000, 12_000_000));
        let (mean, least, most) = ran.from(300);
        let tail = &ran.speeds[ran.speeds.len().saturating_sub(20)..];
        assert!(
            mean >= 300_000 && least * 2 >= most,
            "{least} to {most}: {tail:?}"
        );
        assert!(ran.probes <= 12, "{} probes: {tail:?}", ran.probes);
    }

    #[test]
    fn programs_with_nothing_to_gain_get_no_probes() {
        // Synced to the display, on the clock at 30, a movie, frame-driven:
        // none is short of the target and busy at once.
        let frame_driven = || {
            let mut i = 0;
            move |bus: &mut Bus| {
                bus.clock.icount += [1_400_000, 50_000, 50_000][i % 3];
                i += 1;
                1
            }
        };
        let none = |ran: Ran, what: &str| assert_eq!(ran.probes, 0, "{what}: {:?}", ran.speeds);
        none(Machine::default().run(240, synced(750_000)), "synced");
        none(
            Machine::default().run(240, on_the_clock(30, 1_000_000, 1)),
            "30",
        );
        none(
            Machine::default().run(240, on_the_clock(15, 2_000_000, 2)),
            "movie",
        );
        none(Machine::default().run(240, frame_driven()), "frame-driven");
    }

    #[test]
    fn a_game_that_spins_to_its_own_rate_pays_little_for_probes() {
        // Doom's 35 frames a second, waiting for the timer in a loop: the
        // step that found it drew as many frames at more speed, and over ten
        // minutes probes take a few percent of the time at most. The speed
        // it holds stays.
        let doom = || {
            let mut next = 0;
            move |bus: &mut Bus| {
                busy_until(bus, next);
                next = bus.clock.now_ns().max(next) + 1_000_000_000 / 35;
                bus.clock.icount += 1_000_000;
                1
            }
        };
        let ran = from_20000().run(600, doom());
        let share = ran.probing_ns as f64 / ran.ns as f64;
        assert!(share <= 0.03, "{share}, {} probes", ran.probes);
        let (mean, least, _) = ran.from(60);
        assert!(least as f64 >= mean as f64 * 0.8, "{:?}", ran.speeds);
    }

    /// A hold at `speed` drawing `fps`, judged.
    fn holding(fps: f64) -> AutoSpeed {
        let mut auto = AutoSpeed::new(3000, None);
        auto.unsure = true;
        auto.step = Step::Hold {
            fps,
            left: HOLD_WINDOWS,
            more: false,
            recent: fps,
            seen: JUDGED,
            dipped: 0,
        };
        auto
    }

    #[test]
    fn a_probe_goes_no_further_than_the_search_from_the_start() {
        // A game paced by its delay loops: its frames follow the speed, a
        // frame for each 4000 instructions per ms. From the start the search
        // takes it to the refresh rate, 70 frames a second at 280,000; a
        // probe from a hold at 60,000 goes no further.
        let program = game(1.0 / 4000.0, 1000.0);
        let start = *run(&program, true, 60).iter().max().unwrap();
        let mut auto = holding(15.0);
        let mut speed = 60_000;
        let mut most = 0;
        for _ in 0..200 {
            speed = auto.decide(speed, &program(speed), true, HOST);
            most = most.max(speed);
        }
        assert!(most <= start + start / 20, "{most}, from the start {start}");
        assert!(
            speed >= start - start / 5,
            "{speed}, from the start {start}"
        );
    }

    #[test]
    fn probes_that_miss_back_off() {
        // Doom's 35 frames a second held in doubt, as after a step whose
        // scene got heavier: each probe misses, and over ten minutes of
        // measurements the probes take under 3% of them.
        let mut auto = holding(35.0);
        let mut speed = 60_000;
        let (mut probing, mut probes) = (0, 0);
        for i in 0..1200 {
            let was = matches!(auto.step, Step::Probed { .. });
            speed = auto.decide(speed, &doom(speed, i), true, HOST);
            let now = matches!(auto.step, Step::Probed { .. });
            probing += usize::from(now);
            probes += usize::from(now && !was);
        }
        assert!(
            probes >= 3 && probing <= 1200 * 3 / 100,
            "{probes} probes, {probing}"
        );
        assert_eq!(auto.probe_misses, MOST_PROBE_BACKOFFS);
    }

    #[test]
    fn no_probe_while_a_host_limit_holds() {
        // A hold far under the host, short of the refresh rate, with the
        // cap a cluster of stalls set: no probe until the limits end.
        let program = game(1.0 / 4000.0, 1000.0);
        let mut auto = holding(15.0);
        auto.lagged = limit(70_000, LAGGED_WINDOWS);
        auto.slow_host = Some(60_000);
        for _ in 0..JUDGED - 1 {
            let speed = auto.decide(60_000, &program(60_000), true, HOST);
            assert!(!matches!(auto.step, Step::Probed { .. }), "{speed}");
        }
    }

    #[test]
    fn a_host_that_struggles_probes_as_far_as_it_has_room_for() {
        // A hold at 60,000 drawing 15 frames a second, a quarter of the 70
        // aimed for, on a host whose estimate reads 200,000: the probe goes
        // to half of that, 100,000, short of the 120,000 it would go to
        // with room.
        let program = game(1.0 / 4000.0, 1000.0);
        let mut auto = holding(15.0);
        let up = auto.decide(60_000, &program(60_000), true, 200_000);
        assert!(matches!(auto.step, Step::Probed { .. }), "{:?}", auto.step);
        assert_eq!(up, 100_000);
        // At 80,000, half the estimate is less than `TWO_STEPS` up: no
        // probe.
        let mut auto = holding(20.0);
        let speed = auto.decide(80_000, &program(80_000), true, 200_000);
        assert!(matches!(auto.step, Step::Hold { .. }), "{:?}", auto.step);
        assert_eq!(speed, 80_000);
    }

    #[test]
    fn a_hold_not_in_doubt_gets_no_probe() {
        // As short of the target as a probe asks for, with room on the
        // host, but the step that stopped the search gained a little, which
        // tells where the program's frames stop following the speed.
        let program = game(1.0 / 4000.0, 1000.0);
        let mut auto = holding(15.0);
        auto.unsure = false;
        for _ in 0..2 * HOLD_WINDOWS {
            let speed = auto.decide(60_000, &program(60_000), true, HOST);
            assert!(!matches!(auto.step, Step::Probed { .. }), "{speed}");
        }
    }

    #[test]
    fn a_heavier_scene_under_a_long_step_down_searches_again() {
        // Oni (#783): a step down that the host's estimate took a little
        // further than a step, from 56,895 to 48,952, while the game
        // started its level and went from 60 frames a second to 7. The
        // hold keeps the 60 to judge by, and the heavier scene starts the
        // search again.
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Lowered {
            from: 56_895,
            fps: 60.0,
            sum: 0.0,
            seen: 0,
            short: 0,
        };
        let heavy = game(7.0 / 48_952.0, 1000.0);
        let mut speed = auto.decide(48_952, &heavy(48_952), true, HOST);
        assert!(
            matches!(auto.step, Step::Hold { fps, .. } if fps == 60.0),
            "{:?}",
            auto.step
        );
        for _ in 0..3 {
            speed = auto.decide(speed, &heavy(speed), true, HOST);
        }
        assert!(speed > 200_000, "{speed}");
    }

    #[test]
    fn a_heavier_scene_under_a_small_step_up_searches_again() {
        // A step up of `FINE_STEP` that draws half the frames landed in a
        // heavier scene: the hold back at 100,000 keeps the 40 frames a
        // second it drew there, and the heavier scene starts the search
        // again.
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Raised {
            from: 100_000,
            fps: 40.0,
            below: (100_000, 40.0),
        };
        let heavy = game(20.0 / 115_000.0, 1000.0);
        let mut speed = auto.decide(115_000, &heavy(115_000), true, HOST);
        assert_eq!(speed, 100_000);
        assert!(
            matches!(auto.step, Step::Hold { fps, .. } if fps == 40.0),
            "{:?}",
            auto.step
        );
        for _ in 0..3 {
            speed = auto.decide(speed, &heavy(speed), true, HOST);
        }
        assert!(speed > 200_000, "{speed}");
    }

    #[test]
    fn a_frame_rate_halved_by_the_retrace_under_a_long_step_down_holds() {
        // A game that waits for a 60 Hz retrace, with work for 70 frames a
        // second at 100,000: a step down that the host's estimate took to
        // 84,000 leaves it work for 58.8, and it shows 30. That falls by a
        // fifth more than the speed did, as a heavier scene's frames do,
        // but back at 100,000 it shows its 60 again, and the hold there
        // keeps them without searching again.
        let retrace = |speed: u32| {
            let work = 70.0 * speed as f64 / 100_000.0;
            Measurement {
                fps: Some(60.0 / (60.0 / work).ceil()),
                refresh: 60.0,
                ..STILL
            }
        };
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Lowered {
            from: 100_000,
            fps: 60.0,
            sum: 0.0,
            seen: 0,
            short: 0,
        };
        let mut speed = auto.decide(84_000, &retrace(84_000), true, HOST);
        assert!(
            matches!(auto.step, Step::Hold { fps, .. } if fps == 60.0),
            "{:?}",
            auto.step
        );
        for _ in 0..HOLD_WINDOWS {
            assert_eq!(speed, 100_000);
            assert!(matches!(auto.step, Step::Hold { .. }), "{:?}", auto.step);
            speed = auto.decide(speed, &retrace(speed), true, HOST);
        }
    }

    #[test]
    fn a_load_during_a_probe_is_left_out_of_its_mean() {
        // A load in a probe's measurements (`LOADS`) draws frames of
        // another scene, which say nothing of the speed: the mean leaves
        // it out and the one after it, and the probe goes on. Rage of
        // Mages 2 streams its data in play, a measurement of it at a time.
        let program = game(1.0 / 4000.0, 1000.0);
        let mut auto = holding(15.0);
        let up = auto.decide(60_000, &program(60_000), true, HOST);
        assert!(
            matches!(auto.step, Step::Probed { .. }) && up > 60_000,
            "{up}"
        );
        let loading = Measurement {
            io: LOADS,
            fps: Some(1.0),
            ..program(up)
        };
        let mut speed = up;
        for i in 0..JUDGED + 2 {
            let m = if i == 1 { &loading } else { &program(up) };
            speed = auto.decide(speed, m, true, HOST);
        }
        assert_eq!(speed, up);
        assert!(matches!(auto.step, Step::Hold { .. }), "{:?}", auto.step);
        assert_eq!(auto.probe_misses, 0);

        // A load that lasts `JUDGED` measurements ends the probe: it goes
        // back and waits, and counts no miss.
        let mut auto = holding(15.0);
        let up = auto.decide(60_000, &program(60_000), true, HOST);
        let mut back = up;
        for _ in 0..JUDGED {
            back = auto.decide(back, &loading, true, HOST);
        }
        assert_eq!(back, 60_000);
        assert_eq!(auto.probe_misses, 0);
        assert!(auto.probe_wait > 0);
    }

    /// A step up from 80,000, which drew 40 frames a second, to 140,000,
    /// judged on `JUDGED` measurements of 30 there.
    fn overshot_by_fewer_frames(host: u32) -> (AutoSpeed, u32) {
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Overshot {
            below: (80_000, 40.0),
            sum: 30.0 * (JUDGED - 1) as f64,
            seen: JUDGED - 1,
        };
        let m = Measurement {
            fps: Some(30.0),
            ..STILL
        };
        let speed = auto.decide(140_000, &m, true, host);
        (auto, speed)
    }

    #[test]
    fn a_step_up_that_draws_fewer_frames_searches_on_below_the_host() {
        // Fewer frames at more speed: another scene under the step. With
        // room on the host, the search goes on from the step's speed.
        let (auto, speed) = overshot_by_fewer_frames(HOST);
        assert!(
            matches!(auto.step, Step::Raised { from: 140_000, .. }),
            "{:?}",
            auto.step
        );
        assert!(speed > 140_000, "{speed}");
        assert!(!auto.unsure);
    }

    #[test]
    fn a_step_up_that_draws_fewer_frames_at_the_host_holds_in_doubt() {
        // At what the host has, the search can't go on: it holds a step's
        // headroom above the speed below, in doubt, which a probe may try.
        let (auto, speed) = overshot_by_fewer_frames(140_000);
        assert!(matches!(auto.step, Step::Hold { .. }), "{:?}", auto.step);
        assert_eq!(speed, 88_000);
        assert!(auto.unsure);
    }

    #[test]
    fn a_hold_under_limits_that_end_probes() {
        // A hold short of the target under limits from a host that fell
        // behind: once the host shows far more (`far_more`) the limits end,
        // and the hold under them is in doubt, which a probe tries.
        let program = game(1.0 / 4000.0, 1000.0);
        let mut auto = holding(15.0);
        auto.unsure = false;
        auto.lagged = limit(70_000, LAGGED_WINDOWS);
        auto.slow_host = Some(60_000);
        let mut probed = false;
        for _ in 0..2 * JUDGED {
            auto.decide(60_000, &program(60_000), true, HOST);
            probed |= matches!(auto.step, Step::Probed { .. });
        }
        assert_eq!(auto.lagged, None);
        assert!(probed, "{:?}", auto.step);
    }

    #[test]
    fn a_probe_that_falls_behind_is_a_miss() {
        let program = game(1.0 / 4000.0, 1000.0);
        let mut auto = holding(15.0);
        let up = auto.decide(60_000, &program(60_000), true, HOST);
        assert!(
            matches!(auto.step, Step::Probed { .. }) && up > 60_000,
            "{up}"
        );
        let behind = Measurement {
            pace: 0.6,
            ..program(up)
        };
        let back = auto.decide(up, &behind, true, HOST);
        assert!(back <= 60_000, "{back}");
        assert_eq!(auto.probe_misses, 1);
        assert!(auto.probe_wait > 0);
    }

    #[test]
    fn a_frame_drawn_out_of_sight_and_then_shown_counts_once() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(100_000);
        // 640x480 at 16 bits: the picture at 0, a back buffer after it.
        let screen = 640 * 480 * 2;
        bus.activity.set_screen(screen, true);
        let mut auto = AutoSpeed::new(3000, None);
        assert_eq!(auto.update(bus, true, HOST, 0), None);
        // 30 frames a second, each drawn by the program in the back
        // buffer and then blitted to the screen by the built-in Windows.
        let half_frame = 100_000_000 / 60;
        while auto.update(bus, true, HOST, 0).is_none() {
            bus.clock.icount += half_frame;
            let at = bus.clock.icount;
            bus.activity.video_write(at, screen, screen);
            bus.clock.icount += half_frame;
            let at = bus.clock.icount;
            bus.activity.shown_write(at, 0, screen, screen, true);
        }
        // Both count, and the frame rate goes by the frames shown: about
        // 30 (a burst ends with the next, so a measurement's edges are a
        // frame off), where both together would be 60.
        assert!(bus.activity.bursts >= 20 && bus.activity.presents >= 20);
        let Step::Raised { fps, .. } = auto.step else {
            panic!("{:?}", auto.step);
        };
        assert!((27.0..=32.0).contains(&fps), "{fps}");
    }

    #[test]
    fn the_same_picture_shown_again_is_no_frame() {
        let mut a = Activity::new();
        let screen = 1024 * 768;
        a.set_screen(screen, true);
        let mut at = 0;
        // Four blits of the whole screen for each picture, as Star Wars:
        // Galactic Battlegrounds makes them (#2796): the first changes it.
        for blit in 0..20 {
            at += 100_000;
            a.shown_write(at, 0, screen, screen, blit % 4 == 0);
        }
        // A blit that changes only a few rows (a battle's units, a
        // pointer) shows a new picture.
        at += 100_000;
        a.shown_write(at, 0, 700 * 1024, 700 * 1024, false);
        a.shown_write(at + 10, 700 * 1024, 732 * 1024, 32 * 1024, true);
        a.shown_write(at + 20, 732 * 1024, screen, 36 * 1024, false);
        a.shown_write(at + 100_000, 0, 4, 4, true);
        assert_eq!((a.presents, a.repeats), (6, 15));
    }

    #[test]
    fn a_still_picture_blitted_to_a_window_is_shown_again() {
        // A program in a window of 400x300 pixels of the desktop blits
        // the same picture there: too small for a frame or a copy, and
        // the window's (found by the first blit) as on main.
        let mut a = Activity::new();
        let screen = 1024 * 768;
        a.set_screen(screen, true);
        let (low, high) = (100 * 1024 + 300, 399 * 1024 + 700);
        let mut at = 0;
        for _ in 0..6 {
            at += 100_000;
            a.shown_write(at, low, high, 400 * 300, false);
        }
        a.shown_write(at + 100_000, 0, 4, 4, false);
        assert_eq!((a.presents, a.repeats), (0, 5));
    }

    #[test]
    fn the_same_bytes_in_other_colours_are_a_picture() {
        // A fade blits the same bytes in new colours: the blit after the
        // colours changed is a picture, the others are repeats.
        let mut a = Activity::new();
        let screen = 640 * 480;
        a.set_screen(screen, true);
        let mut at = 0;
        for blit in 0..4 {
            if blit == 2 {
                a.recolored();
            }
            at += 100_000;
            a.shown_write(at, 0, screen, screen, false);
        }
        a.shown_write(at + 100_000, 0, 4, 4, false);
        assert_eq!((a.presents, a.repeats), (1, 3));
    }

    /// The frame rate `AutoSpeed` measures for a program that shows
    /// `pictures` pictures a second, each blitted to the screen `blits`
    /// times, of which the first `changed` change it.
    fn measured_blitting(pictures: u64, blits: u64, changed: u64) -> f64 {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(100_000);
        let screen = 1024 * 768;
        bus.activity.set_screen(screen, true);
        let mut auto = AutoSpeed::new(3000, None);
        assert_eq!(auto.update(bus, true, HOST, 0), None);
        let gap = 100_000_000 / pictures / blits;
        while auto.update(bus, true, HOST, 0).is_none() {
            for blit in 0..blits {
                bus.clock.icount += gap;
                let at = bus.clock.icount;
                bus.activity
                    .shown_write(at, 0, screen, screen, blit < changed);
            }
        }
        let Step::Raised { fps, .. } = auto.step else {
            panic!("{:?}", auto.step);
        };
        fps
    }

    #[test]
    fn a_picture_blitted_again_counts_once() {
        // 15 pictures a second in 60 blits: the frame rate is 15, far
        // from the display's, and the search climbs from it. Counted as
        // frames, the blits would be at the refresh rate already.
        let fps = measured_blitting(15, 4, 1);
        assert!((13.0..=16.5).contains(&fps), "{fps}");
    }

    #[test]
    fn a_still_picture_shown_again_keeps_its_frames() {
        // Nothing changes: the blits are what the program shows, as before.
        let fps = measured_blitting(10, 3, 0);
        assert!((27.0..=32.0).contains(&fps), "{fps}");
    }

    #[test]
    fn a_copy_out_of_sight_is_no_frame() {
        // Gender Wars' missions in VESA mode 101h (640x480, 256 colours):
        // each frame copies what changed to the picture shown, and the
        // same to a second copy of the screen just after it, out of sight.
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        let mode = crate::video::vbe::find_mode(0x101, false).unwrap();
        bus.vbe.set_mode(&mode, false, false);
        bus.video_mode = VideoMode::Vesa;
        bus.set_cycles_per_ms(25_000);
        let mut auto = AutoSpeed::new(3000, None);
        assert_eq!(auto.update(bus, true, HOST, 0), None);
        // 30 frames a second, 38,000 bytes of each copied to both.
        let page = 640 * 480;
        let half_frame = 25_000_000 / 60;
        while auto.update(bus, true, HOST, 0).is_none() {
            for base in [0, page] {
                bus.clock.icount += half_frame;
                for row in (0..480).step_by(4) {
                    bus.clock.icount += 10;
                    let at = bus.clock.icount;
                    bus.activity.video_write(at, base + row * 640 + 200, 320);
                }
                bus.sync_display();
            }
        }
        // The copies out of sight count for nothing: about 30 frames a
        // second, where both would be 60, the display's refresh rate.
        assert_eq!(bus.activity.bursts, 0);
        let Step::Raised { fps, .. } = auto.step else {
            panic!("{:?}", auto.step);
        };
        assert!((27.0..=32.0).contains(&fps), "{fps}");
    }

    #[test]
    fn writes_out_of_sight_make_no_copy() {
        // Gender Wars with its view scrolled: the picture starts three
        // rows into video memory, and the copy out of sight, a screen
        // further on, writes a little before the picture and in its first
        // rows as well.
        let page = 640 * 480;
        let mut a = Activity::new();
        a.set_screen(page, true);
        a.set_picture(Some((1932, 1932 + page)));
        let mut at = 0;
        for _ in 0..5 {
            for base in [1932, page] {
                at += 100_000;
                a.video_write(at, 368, 64);
                for row in (0..480).step_by(4) {
                    at += 10;
                    a.video_write(at, base + row * 640, 320);
                }
            }
        }
        // The last one ends with the next write. The copies after the
        // first redraw its window, and stay copies.
        a.video_write(at + 100_000, 1932, 1);
        assert_eq!((a.bursts, a.copies, a.windows, a.window_copies), (0, 5, 0, 4));
    }

    #[test]
    fn a_move_into_the_picture_counts_only_its_part_there() {
        // The same, with each screen copied whole by one string move, as
        // one without paging writes the frame buffer: the copy out of sight
        // reaches into the picture's first three rows, which are no frame.
        let page = 640 * 480;
        let mut a = Activity::new();
        a.set_screen(page, true);
        a.set_picture(Some((1932, 1932 + page)));
        let mut at = 0;
        for _ in 0..5 {
            for base in [1932, page] {
                at += 100_000;
                a.video_write(at, base, page);
            }
        }
        a.video_write(at + 100_000, 1932, 1);
        assert_eq!((a.bursts, a.copies), (5, 0));
    }

    #[test]
    fn small_drawing_shown_for_a_program_isnt_work() {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(100_000);
        let screen = 640 * 480 * 2;
        bus.activity.set_screen(screen, true);
        let mut auto = AutoSpeed::new(3000, None);
        assert_eq!(auto.update(bus, true, HOST, 0), None);
        // A screen saver's 32x32 sprite drawn by GDI 20 times a second:
        // 40 KB a second, more than a program at work writes, but no
        // frames.
        let sprite = 32 * 32 * 2;
        let step = 100_000_000 / 20;
        let speed = loop {
            bus.clock.icount += step;
            let at = bus.clock.icount;
            bus.activity
                .shown_write(at, 100_000, 100_000 + 640 * 2 * 32, sprite, true);
            if let Some(speed) = auto.update(bus, true, HOST, 0) {
                break speed;
            }
        };
        assert_eq!(bus.activity.presents, 0);
        assert!(speed < 100_000, "{speed}");
    }

    #[test]
    fn never_more_than_the_host_has() {
        let speeds = run(game(0.00001, f64::INFINITY), true, 20);
        assert!(speeds.iter().all(|&s| s <= HOST));
        assert_eq!(*speeds.last().unwrap(), HOST);
    }

    /// A protected-mode program, never halted, under a system seen idling
    /// if `idles`, that starts drawing `blank_ns` after the search starts at
    /// `start` right after a change of speed, as a scene after a load does,
    /// reading `loads` bytes a ms until then. Each frame takes `work`
    /// instructions, and frames come no faster than 60 a second (it spins
    /// until the next one), reading `reads` bytes each. Returns each speed
    /// the search asks for in the first 6 s, with the emulated time it asks
    /// at.
    fn busy_scene(
        idles: bool,
        start: u32,
        (blank_ns, loads): (u64, u64),
        work: u64,
        reads: u64,
    ) -> Vec<(u64, u32)> {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(start);
        let mut auto = AutoSpeed::new(3000, Some(60));
        auto.set_idles(idles);
        auto.unsettled = Some((f64::NAN, 0));
        let mut speeds = Vec::new();
        while bus.clock.now_ns() < 6_000_000_000 {
            let speed = bus.clock.cycles_per_ms() as u64;
            if bus.clock.now_ns() < blank_ns {
                bus.clock.icount += speed;
                bus.activity.io_bytes += loads;
            } else {
                bus.clock.icount += work.max(speed * 1000 / 60);
                bus.activity.io_bytes += reads;
                bus.activity.swapped(1);
            }
            if let Some(next) = auto.update(bus, true, 430_000, 0) {
                speeds.push((bus.clock.now_ns(), next));
                bus.set_cycles_per_ms(next);
            }
        }
        speeds
    }

    #[test]
    fn a_busy_scene_after_a_load_reaches_its_frame_rate_in_one_step() {
        // Omikron's main menu after the intro movies (#1227): the load
        // leaves the speed at the host's estimate then, here 33,700, where
        // the menu draws about 9.6 frames a second, and 70,000, where it
        // draws 20; it draws its 60 at 210,000. It starts 0.3 s into the
        // first measurement, which ends early on the frames after the
        // first, and steps the whole way at once; also where the load reads
        // 5 MB a second until the menu's first frame, as the window holds
        // the end of the load.
        for start in [33_700, 70_000] {
            let speeds = busy_scene(true, start, (300_000_000, 0), 3_500_000, 0);
            let (at, first) = speeds[0];
            assert!(at < 1_000_000_000, "{speeds:?}");
            assert!((205_000..=240_000).contains(&first), "{speeds:?}");
        }
        for start in [33_700, 70_000] {
            let speeds = busy_scene(true, start, (300_000_000, 5000), 3_500_000, 0);
            let (at, first) = speeds[0];
            assert!(at < 1_000_000_000, "{speeds:?}");
            assert!((205_000..=240_000).contains(&first), "{speeds:?}");
            assert!(
                speeds.iter().all(|&(_, speed)| speed >= 205_000),
                "{speeds:?}"
            );
        }
    }

    #[test]
    fn a_first_measurement_waits_for_its_frames_where_their_count_decides() {
        // 9.6 frames a second while the program reads its drives with each
        // frame: a loading screen's frames come as its data does (#1160).
        // The measurement waits for 20 frames, the one after the change of
        // speed to agree with it, and the step goes no further than
        // `FIRST_STEP`.
        let speeds = busy_scene(true, 33_700, (0, 0), 3_500_000, 200_000);
        let (at, first) = speeds[0];
        assert!(at >= 2 * LONG_WINDOW_NS, "{speeds:?}");
        assert_eq!(first, 33_700 * 4, "{speeds:?}");
        // 30 frames a second under a system not seen idling: short of 60 by
        // less than `FIRST_STEP`, so the count decides the step, and the
        // measurement and the one that agrees with it wait for 20 frames
        // each.
        let speeds = busy_scene(false, 33_700, (0, 0), 1_100_000, 0);
        let frame_ns = 1_100_000 * 1_000_000 / 33_700;
        assert!(speeds[0].0 >= 39 * frame_ns, "{speeds:?}");
        // Under one that idles, the program is busy, and steps by its frame
        // rate whatever the count.
        let speeds = busy_scene(true, 33_700, (0, 0), 1_100_000, 0);
        assert!(speeds[0].0 < 39 * frame_ns, "{speeds:?}");
    }

    #[test]
    fn a_busy_program_under_a_system_that_idles_steps_all_the_way() {
        // Omikron's main menu (#1227): 8 frames a second at 33,700, never
        // halted, under the built-in Windows, which halts when it idles.
        let first = |idles: bool, dpmi: bool, halted: f64, io: f64, host: u32| {
            let mut auto = AutoSpeed::new(3000, None);
            auto.set_idles(idles);
            auto.set_dpmi_client(dpmi);
            let m = Measurement {
                fps: Some(8.0),
                halted,
                io,
                refresh: 60.0,
                ..STILL
            };
            auto.decide(33_700, &m, true, host)
        };
        assert_eq!(first(true, false, 0.0, 0.0, HOST), 252_750);
        // No further than the host's estimate.
        assert_eq!(first(true, false, 0.0, 0.0, 200_000), 200_000);
        // Halted a fifth of the time, it has time to spare, and steps by
        // `FIRST_STEP`; so does one under a system not seen idling, whose
        // halts say nothing, a DOS program on the emulator's DPMI host, and
        // one that loads.
        assert_eq!(first(true, false, 0.2, 0.0, HOST), 134_800);
        assert_eq!(first(false, false, 0.0, 0.0, HOST), 134_800);
        assert_eq!(first(true, true, 0.0, 0.0, HOST), 134_800);
        assert_eq!(first(true, false, 0.0, LOADS, HOST), 134_800);
    }

    #[test]
    fn a_busy_program_paced_by_the_clock_climbs_from_its_knee_a_fine_step_at_a_time() {
        // Never halted under a system seen idling, it is busy, but it
        // spins on the clock to 30 frames a second at any speed over
        // 30,000. The first step goes the whole way, gains nothing, and
        // the knee holds at 55,000. A hold's try for more is a fine step
        // (`FINE_STEP`): the whole way to twice the speed, as from the
        // start, would gain nothing again and come back, every 3.5 s.
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(50_000);
        let mut auto = AutoSpeed::new(3000, Some(60));
        auto.set_idles(true);
        auto.unsettled = Some((f64::NAN, 0));
        let mut speeds = Vec::new();
        while bus.clock.now_ns() < 30_000_000_000 {
            let speed = bus.clock.cycles_per_ms() as u64;
            bus.clock.icount += (speed * 1000 / 30).max(1_000_000);
            bus.activity.swapped(1);
            if let Some(next) = auto.update(bus, true, HOST, 0) {
                speeds.push((bus.clock.now_ns(), next));
                bus.set_cycles_per_ms(next);
            }
        }
        assert_eq!(speeds[0].1, 100_000, "{speeds:?}");
        assert!(
            speeds
                .iter()
                .filter(|&&(at, _)| at > 9_000_000_000)
                .all(|&(_, speed)| speed <= 63_250),
            "{speeds:?}"
        );
    }

    /// GLQuake's timedemo as it loads its level (`LOADS`), at 0.9 of real
    /// time, on a Pentium II (#1530).
    fn quake_level_load() -> Measurement {
        Measurement {
            fps: Some(13.7),
            io: 4_960_000.0,
            output: 4_960_000.0,
            refresh: 59.93,
            pace: 0.88,
            ..STILL
        }
    }

    fn quake_demo(fps: f64) -> Measurement {
        Measurement {
            fps: Some(fps),
            io: 8_000.0,
            output: 8_000.0,
            refresh: 59.93,
            ..STILL
        }
    }

    fn pentium_ii() -> AutoSpeed {
        let mut auto = AutoSpeed::new(3000, None);
        auto.set_protected_least(crate::cpu::CpuModel::PentiumII.auto_least());
        auto.set_idles(true);
        auto
    }

    #[test]
    fn a_speed_kept_up_with_after_a_load_is_not_cut_to_the_host_estimate() {
        // The estimate reads low for a second after the load: its frames
        // took long in the host's time too.
        let mut auto = pentium_ii();
        auto.decide(3000, &STILL, true, 1200);
        auto.decide(20_000, &STILL, true, 658_000);
        auto.decide(140_000, &quake_level_load(), true, 279_000);
        let speed = auto.decide(161_000, &quake_demo(59.4), true, 45_000);
        assert_eq!(speed, 161_000);
    }

    #[test]
    fn a_speed_the_host_falls_behind_at_after_a_load_still_goes_down() {
        // The same load, then a scene the host runs at 0.6 of real time:
        // what it kept up with in the load says nothing of that.
        let mut auto = pentium_ii();
        auto.decide(3000, &STILL, true, 1200);
        auto.decide(20_000, &STILL, true, 658_000);
        auto.decide(140_000, &quake_level_load(), true, 279_000);
        let behind = Measurement {
            pace: 0.6,
            ..quake_demo(40.0)
        };
        let speed = auto.decide(161_000, &behind, true, 45_000);
        let ran = (161_000.0 * 0.6 * KEPT_UP).round() as u32;
        assert!(speed <= ran, "{speed}");
        // And kept up with right after the load, then behind in the
        // heavier scene after it.
        let mut auto = pentium_ii();
        auto.decide(3000, &STILL, true, 1200);
        auto.decide(20_000, &STILL, true, 658_000);
        auto.decide(140_000, &quake_level_load(), true, 279_000);
        let kept = auto.decide(161_000, &quake_demo(59.4), true, 45_000);
        assert_eq!(kept, 161_000);
        let mut speed = kept;
        for _ in 0..2 {
            speed = auto.decide(speed, &behind, true, 45_000);
        }
        assert!(speed < kept, "{speed}");
    }

    /// Prehistorik 2's difficulty screen at `speed`, measurement `i`: it
    /// waits for each retrace (70 Hz), halted most of the time, and the
    /// flips it is counted by read 58 to 72 a measurement, as its scroll
    /// stops for a frame now and then. Under 10,000 its timer handler
    /// runs over the retrace pulse now and then, and it misses one: once
    /// in 450 frames at 7000, once in 70 at 5000 (one a measurement).
    fn prehistorik2(speed: u32, i: usize, missed: &mut f64) -> Measurement {
        const READS: [f64; 10] = [69.7, 69.7, 60.0, 69.7, 70.0, 71.9, 58.1, 69.7, 69.7, 64.0];
        let rate = (10_000.0 - speed as f64).max(0.0) / 5000.0;
        *missed += 0.5 * rate.powi(3);
        let miss = missed.floor();
        *missed -= miss;
        Measurement {
            fps: Some(READS[i % READS.len()]),
            shown: 0.0,
            polling: 0.006,
            halted: 0.94,
            output: 105_000.0,
            io: 0.0,
            refresh: 70.09,
            pace: 1.0,
            missed: miss as u64,
            overran: 0,
            late: 0.0,
            paced: 0,
            ahead: [0.0; AHEAD.len()],
            follows: 0.0,
            spread: 0.0,
        }
    }

    /// A read of the status register at `ns`, after `retraces`, with an
    /// instruction a nanosecond and `waited` of them on ports or halted.
    fn read(ns: u64, retraces: u64, waited: u64) -> StatusRead {
        StatusRead {
            ns,
            retraces,
            icount: ns,
            waited,
        }
    }

    #[test]
    fn a_retrace_missed_while_polling_for_it_counts() {
        let frame = 14_268_000;
        let pulse = |n: u64| n * frame + 13_000_000;
        let mut a = Activity::new();
        // Polling up to the pulse, an interrupt over all of it, polling
        // again after: one missed.
        a.status_read(read(pulse(0) - 5000, 0, 0), false, frame);
        a.status_read(read(pulse(0) + 400_000, 1, 0), false, frame);
        assert_eq!(a.missed_retraces, 1);
        // Seen the next time: nothing more.
        a.status_read(read(pulse(1) + 10, 2, 0), true, frame);
        a.status_read(read(pulse(1) + 70_000, 2, 0), false, frame);
        assert_eq!(a.missed_retraces, 1);
        // Read once after the work, then not until a frame later: a
        // program that waits for its timer, not for the retrace.
        a.status_read(read(pulse(2) + 100_000, 3, 0), false, frame);
        assert_eq!(a.missed_retraces, 1);
        assert_eq!(a.overran_retraces, 0);
    }

    #[test]
    fn a_retrace_missed_while_ports_took_the_time_doesnt_count() {
        // Jungle Jack's music driver writes a chord to the OPL over the
        // pulse: 2 ms, 1.9 of them reading its status port. More speed
        // doesn't get those back.
        let frame = 16_747_000;
        let pulse = |n: u64| n * frame + 15_000_000;
        let mut a = Activity::new();
        a.status_read(read(pulse(0) - 5000, 0, 0), false, frame);
        a.status_read(read(pulse(0) + 2_000_000, 1, 1_900_000), false, frame);
        assert_eq!(a.missed_retraces, 0);
        // The same handler of instructions at a low speed: one missed.
        a.status_read(read(pulse(1) - 5000, 1, 1_900_000), false, frame);
        a.status_read(read(pulse(1) + 2_000_000, 2, 1_900_000), false, frame);
        assert_eq!(a.missed_retraces, 1);
    }

    #[test]
    fn a_frame_drawn_past_the_next_retrace_overran_it() {
        let frame = 16_747_000;
        let pulse = |n: u64| n * frame + 15_000_000;
        let mut a = Activity::new();
        // Polling into the retrace, then a frame drawn in 14 ms, and
        // polling for the next retrace: nothing lost.
        a.status_read(read(pulse(0) - 5000, 0, 0), false, frame);
        a.status_read(read(pulse(0) + 10, 1, 0), true, frame);
        a.status_read(read(pulse(0) + 14_000_000, 1, 0), false, frame);
        a.status_read(read(pulse(1) - 5000, 1, 0), false, frame);
        a.status_read(read(pulse(1) + 10, 2, 0), true, frame);
        assert_eq!(a.overran_retraces, 0);
        // A frame drawn in 17.8 ms: the next retrace began before the
        // program looked for it.
        a.status_read(read(pulse(1) + 17_800_000, 3, 0), false, frame);
        assert_eq!(a.overran_retraces, 1);
        // Found again by polling, then a frame that took as long waiting
        // on ports: nothing more speed would get back.
        a.status_read(read(pulse(3) - 5000, 3, 0), false, frame);
        a.status_read(read(pulse(3) + 10, 4, 0), true, frame);
        a.status_read(read(pulse(3) + 17_800_000, 5, 10_000_000), false, frame);
        assert_eq!(a.overran_retraces, 1);
        // A program that reads the register once a frame and happened on
        // a retrace hadn't polled for it: nothing.
        a.status_read(read(pulse(6) + 10, 7, 10_000_000), true, frame);
        a.status_read(read(pulse(7) + 10_000, 8, 10_000_000), false, frame);
        assert_eq!(a.overran_retraces, 1);
        assert_eq!(a.missed_retraces, 0);
    }

    #[test]
    fn a_late_swap_of_a_program_at_work_overran_its_retrace() {
        let frame = 16_683_000;
        let mut a = Activity::new();
        // The first swap has none before it to be judged by.
        a.swap_made(read(frame, 1, 0), true);
        assert_eq!(a.overran_retraces, 0);
        // On time, then late after a frame of work.
        a.swap_made(read(2 * frame, 2, 0), false);
        a.swap_made(read(4 * frame, 4, 1_000_000), true);
        assert_eq!(a.overran_retraces, 1);
        // Late after a frame spent halted (a game that waits for its
        // timer): more speed gets nothing back.
        a.swap_made(read(6 * frame, 6, 1_000_000 + 2 * frame), true);
        assert_eq!(a.overran_retraces, 1);
    }

    #[test]
    fn a_read_two_retraces_after_the_one_found_overran_nothing() {
        // Polling into the retrace, then no read until after the retrace
        // past the next, instructions all the while: a program that went
        // on to work that doesn't poll, or waits for its timer.
        let frame = 16_747_000;
        let pulse = |n: u64| n * frame + 15_000_000;
        let mut a = Activity::new();
        a.status_read(read(pulse(0) - 5000, 0, 0), false, frame);
        a.status_read(read(pulse(0) + 10, 1, 0), true, frame);
        a.status_read(read(pulse(2) + 1_000_000, 3, 0), false, frame);
        assert_eq!(a.overran_retraces, 0);
        // The retrace after it is found again and overrun: one.
        a.status_read(read(pulse(3) - 5000, 3, 0), false, frame);
        a.status_read(read(pulse(3) + 10, 4, 0), true, frame);
        a.status_read(read(pulse(3) + 17_800_000, 5, 0), false, frame);
        assert_eq!(a.overran_retraces, 1);
    }

    #[test]
    fn a_game_that_waits_for_the_retrace_keeps_the_floor_its_lost_frames_set() {
        // Jungle Jack at 20,000: it polls for the retrace for 30% to 50%
        // of each measurement, and its slowest frames run past the next
        // retrace in most measurements (#3115).
        let mut auto = AutoSpeed::new(20_000, None);
        let m = |polling: f64, overran: u64| Measurement {
            fps: Some(58.0),
            polling,
            refresh: 59.7,
            overran,
            ..game(1.0, 58.0)(20_000)
        };
        let floor = |auto: &AutoSpeed| auto.floor.map_or(0, |f| f.0);
        // Frames lost while it polls for much of the measurement: the
        // search starts over. Two losses could come at any speed
        // (`RETRACE_LOSSES`): no floor yet.
        auto.decide(20_000, &m(0.4, 1), true, HOST);
        auto.decide(20_000, &m(0.4, 1), true, HOST);
        assert_eq!(floor(&auto), 0);
        // The third in a row: from a step up, which is the floor.
        let speed = auto.decide(20_000, &m(0.4, 1), true, HOST);
        assert!((22_999..=23_000).contains(&floor(&auto)), "{:?}", auto.floor);
        assert_eq!(speed, floor(&auto));
        // Polling as much, nothing lost: the search starts over again,
        // and the speed stays at the floor instead of stepping down.
        let speed = auto.decide(speed, &m(0.4, 0), true, HOST);
        assert!((22_999..=23_000).contains(&floor(&auto)), "{:?}", auto.floor);
        assert_eq!(speed, floor(&auto));
        // Another frame lost: a step more.
        let speed = auto.decide(speed, &m(0.4, 1), true, HOST);
        assert!((26_448..=26_450).contains(&floor(&auto)), "{:?}", auto.floor);
        assert_eq!(speed, floor(&auto));
    }

    #[test]
    fn retraces_lost_until_the_speed_runs_the_frames_in_time_keep_their_floor() {
        // Like Jungle Jack: below 30,000 its slowest frames run past the
        // next retrace in every measurement, and from there in none.
        for polling in [0.1, 0.4] {
            let mut auto = AutoSpeed::new(20_000, None);
            let m = |speed: u32| Measurement {
                fps: Some(58.0),
                polling,
                refresh: 59.7,
                overran: u64::from(speed < 30_000),
                ..game(1.0, 58.0)(speed)
            };
            let mut speed = 20_000;
            for _ in 0..20 {
                speed = auto.decide(speed, &m(speed), true, HOST);
            }
            assert!(speed >= 30_000, "{speed} at polling {polling}");
            // Nothing lost from there: the floor holds the speed for as
            // long as it lasts (`FLOOR_WINDOWS`).
            for i in 0..FLOOR_WINDOWS - 20 {
                speed = auto.decide(speed, &m(speed), true, HOST);
                assert!(speed >= 30_000, "{speed} at {i}, polling {polling}");
            }
        }
    }

    #[test]
    fn retraces_lost_now_and_then_at_any_speed_raise_the_floor_two_steps_at_most() {
        // Like Jill of the Jungle's demo, paced by its timer at 18 frames
        // a second: it loses a retrace now and then, two measurements apart
        // at times, at any speed, which more speed doesn't stop. Each loss
        // used to raise the floor a step, so the speed climbed for as long
        // as the program ran (#3141). Now they raise it no more than two
        // steps above where they began.
        for polling in [0.1, 0.4] {
            let mut auto = AutoSpeed::new(20_000, None);
            let mut speed = 20_000;
            let mut settled = 0;
            let mut floor = None;
            for i in 0..600 {
                let m = Measurement {
                    fps: Some(18.0),
                    polling,
                    halted: 0.45,
                    refresh: 70.0,
                    missed: u64::from(i % 9 == 0 || i % 9 == 2),
                    ..game(1.0, 18.0)(speed)
                };
                speed = auto.decide(speed, &m, true, HOST);
                if i == 100 {
                    settled = speed;
                    floor = auto.floor.map(|(floor, _)| floor);
                }
                if i > 100 {
                    assert_eq!(auto.floor.map(|(floor, _)| floor), floor, "at {i}");
                    assert!(
                        speed as f64 <= settled as f64 * TWO_STEPS,
                        "{speed} at {i} after {settled}, polling {polling}"
                    );
                }
            }
        }
    }

    #[test]
    fn retraces_lost_before_a_reset_dont_count_after_it() {
        // Two losses, then another program or a save state loaded: one
        // loss after that is one in the last 8, no floor.
        let mut auto = AutoSpeed::new(20_000, None);
        let m = Measurement {
            fps: Some(58.0),
            polling: 0.4,
            refresh: 59.7,
            overran: 1,
            ..game(1.0, 58.0)(20_000)
        };
        auto.decide(20_000, &m, true, HOST);
        auto.decide(20_000, &m, true, HOST);
        auto.reset();
        auto.decide(20_000, &m, true, HOST);
        assert_eq!(auto.floor, None);
    }

    #[test]
    fn retraces_lost_while_the_host_fell_behind_dont_count() {
        // Two losses in measurements the host fell behind in, then one
        // where it kept up: one loss of the program's own, no floor.
        let mut auto = AutoSpeed::new(20_000, None);
        let m = Measurement {
            fps: Some(58.0),
            polling: 0.4,
            refresh: 59.7,
            overran: 1,
            ..game(1.0, 58.0)(20_000)
        };
        let behind = Measurement { pace: 0.5, ..m };
        auto.decide(20_000, &behind, true, HOST);
        auto.decide(20_000, &behind, true, HOST);
        auto.decide(20_000, &m, true, HOST);
        assert_eq!(auto.retrace_losses, 0b001);
        // A hitch of the host, which the smoothed pace doesn't show as
        // lagging, loses them to the host too.
        let hitch = Measurement { pace: 0.9, ..m };
        auto.decide(20_000, &hitch, true, HOST);
        assert_eq!(auto.retrace_losses, 0b0010);
    }

    #[test]
    fn a_sparse_retrace_loss_far_above_the_held_speed_sets_no_floor() {
        // A run that noise sent up to 500,000, in a program that holds at
        // 85,000: neither a floor nor the limit of sparse losses there.
        let mut auto = AutoSpeed::new(3000, None);
        auto.least_held = Some(85_000);
        auto.lost_retraces_at(500_000, false, HOST);
        assert_eq!((auto.floor, auto.sparse_from), (None, None));
        // At the speed it holds at, a step up.
        auto.lost_retraces_at(85_000, false, HOST);
        assert_eq!(auto.sparse_from, Some(85_000));
        assert!((97_749..=97_750).contains(&auto.floor.map_or(0, |f| f.0)));
    }

    #[test]
    fn a_floor_that_lapses_ends_the_limit_of_sparse_retrace_losses() {
        // Losses now and then at 3000, then none until the floor lapses:
        // those of a later scene at 20,000 raise it from there.
        let mut auto = AutoSpeed::new(3000, None);
        auto.lost_retraces_at(3000, false, HOST);
        assert_eq!(auto.sparse_from, Some(3000));
        for _ in 0..FLOOR_WINDOWS {
            auto.count_down_floor();
        }
        assert_eq!((auto.floor, auto.sparse_from), (None, None));
        auto.lost_retraces_at(20_000, false, HOST);
        assert_eq!(auto.sparse_from, Some(20_000));
        assert!((22_999..=23_000).contains(&auto.floor.map_or(0, |f| f.0)));
    }

    #[test]
    fn a_game_that_polls_for_the_retrace_keeps_a_speed_that_misses_none() {
        // From the speed of a save state, as #1590's runs started.
        let mut auto = AutoSpeed::new(3000, None);
        let mut speed = 10_000;
        let (mut acc, mut missed, mut sum) = (0.0, 0, 0u64);
        let n = 2000;
        for i in 0..n {
            let m = prehistorik2(speed, i, &mut acc);
            missed += m.missed;
            speed = auto.decide(speed, &m, false, 2_000_000);
            sum += speed as u64;
        }
        // Main went down to 5000 to 8000 and missed one a few seconds,
        // over 500 here.
        let mean = sum / n as u64;
        assert!(missed <= 40, "{missed} missed, mean speed {mean}");
        assert!((8500..=13_000).contains(&mean), "{mean}");
    }

    /// Wizardry Gold walking in its forest at any speed: a frame or two a
    /// second, as the party moves, and halted for most of each
    /// measurement under the built-in Windows, whose idle loop halts.
    fn wizardry(i: usize) -> Measurement {
        const READS: [(f64, f64); 4] = [(1.49, 0.81), (2.37, 0.93), (1.49, 0.96), (1.98, 0.95)];
        let (fps, halted) = READS[i % READS.len()];
        Measurement {
            fps: Some(fps),
            halted,
            refresh: 59.94,
            ..STILL
        }
    }

    #[test]
    fn a_program_halted_most_of_the_time_is_not_stepped_up() {
        let mut auto = pentium_ii();
        let mut speed = 150_000;
        for i in 0..200 {
            speed = auto.decide(speed, &wizardry(i), true, HOST);
            assert!(speed <= 150_000, "{speed} at {i}");
        }
    }

    #[test]
    fn a_program_halted_for_its_retraces_is_stepped_up() {
        // Waiting for two retraces after each frame of 1.2 (23 frames a
        // second at 70 Hz, halted 60%), and frames of one retrace and two
        // by turns (40 at 60 Hz, halted 56%): more speed draws more.
        for (fps, halted, refresh) in [(23.4, 0.6, 70.09), (40.0, 0.56, 59.94)] {
            let mut auto = AutoSpeed::new(3000, None);
            let m = Measurement {
                fps: Some(fps),
                halted,
                refresh,
                ..STILL
            };
            let speed = auto.decide(10_000, &m, false, HOST);
            assert!(speed > 10_000, "{speed} at {fps} frames a second");
        }
    }

    /// Prehistorik 2's level 1 at 3000: the intervals between its flips in
    /// microseconds (to 100) and how many there were, from a port log
    /// (deterministic, 2870 intervals).
    const LEVEL1_3000: [u32; 380] = [
        14500, 1, 15900, 1, 23300, 1, 23800, 1, 24000, 1, 24400, 1, 24700, 2, 25200, 1, 25600, 1,
        26500, 1, 26800, 1, 26900, 1, 27100, 1, 27200, 2, 27300, 1, 27900, 2, 28100, 1, 28500, 2,
        28900, 1, 29500, 1, 29600, 1, 30600, 1, 30900, 1, 31200, 1, 31600, 1, 31900, 1, 32400, 1,
        32600, 2, 32800, 1, 32900, 1, 33100, 1, 33200, 1, 33600, 2, 33700, 1, 34100, 1, 34300, 2,
        34600, 1, 34700, 1, 34800, 1, 34900, 2, 35100, 3, 35200, 1, 35400, 2, 35500, 1, 35600, 1,
        35700, 1, 35800, 3, 35900, 2, 36000, 1, 36200, 2, 36400, 3, 36500, 2, 36600, 1, 36700, 4,
        36800, 2, 36900, 4, 37000, 6, 37100, 8, 37200, 5, 37300, 8, 37400, 3, 37500, 3, 37600, 5,
        37700, 4, 37800, 4, 37900, 5, 38000, 5, 38100, 9, 38200, 5, 38300, 9, 38400, 3, 38500, 16,
        38600, 4, 38700, 7, 38800, 10, 38900, 16, 39000, 23, 39100, 19, 39200, 15, 39300, 18,
        39400, 29, 39500, 37, 39600, 47, 39700, 46, 39800, 37, 39900, 33, 40000, 50, 40100, 159,
        40200, 51, 40300, 44, 40400, 67, 40500, 52, 40600, 74, 40700, 76, 40800, 41, 40900, 40,
        41000, 48, 41100, 86, 41200, 360, 41300, 63, 41400, 45, 41500, 60, 41600, 51, 41700, 84,
        41800, 74, 41900, 48, 42000, 30, 42100, 32, 42200, 72, 42300, 82, 42400, 25, 42500, 27,
        42600, 31, 42700, 60, 42800, 36, 42900, 28, 43000, 15, 43100, 15, 43200, 25, 43300, 17,
        43400, 24, 43500, 15, 43600, 11, 43700, 17, 43800, 9, 43900, 9, 44000, 12, 44100, 9, 44200,
        7, 44300, 9, 44400, 19, 44500, 7, 44600, 4, 44700, 8, 44800, 7, 44900, 10, 45000, 3, 45100,
        5, 45200, 5, 45300, 4, 45400, 3, 45500, 4, 45600, 3, 45700, 3, 45800, 4, 45900, 2, 46000,
        2, 46200, 2, 46300, 2, 46400, 1, 46500, 5, 46700, 3, 46800, 5, 47100, 5, 47300, 2, 47400,
        1, 47600, 1, 47800, 2, 48100, 1, 48300, 1, 48700, 1, 48800, 1, 49100, 1, 49300, 2, 50100,
        1, 51100, 1, 51400, 1, 51500, 1, 51700, 1, 51900, 1, 52000, 1, 52100, 1, 53400, 1, 53500,
        1, 54200, 1, 54400, 1, 54500, 1, 54700, 1, 55100, 1, 55300, 2, 55500, 1, 55800, 1, 56000,
        3, 56400, 2, 56600, 2, 57100, 1, 57600, 1, 58100, 1, 911900, 1, 995800, 1,
    ];

    /// Doom standing in E1M1 at 48,000: the intervals between its flips in
    /// microseconds (to 10) and how many there were, from a port log
    /// (deterministic, 2099 intervals).
    const E1M1_48000: [u32; 888] = [
        22660, 1, 23250, 1, 23600, 1, 24190, 1, 24280, 1, 24610, 1, 24850, 1, 25080, 1, 25170, 1,
        25210, 1, 25270, 1, 25410, 1, 25440, 3, 25450, 1, 25480, 2, 25500, 1, 25510, 1, 25520, 1,
        25550, 1, 25590, 2, 25640, 2, 25670, 1, 25680, 1, 25710, 1, 25720, 1, 25770, 1, 25800, 3,
        25810, 4, 25830, 2, 25850, 1, 25890, 2, 25900, 1, 25920, 3, 25940, 1, 25960, 4, 25980, 1,
        26010, 3, 26020, 2, 26030, 1, 26050, 2, 26070, 1, 26080, 1, 26120, 1, 26140, 2, 26160, 1,
        26190, 2, 26210, 3, 26240, 1, 26260, 1, 26270, 1, 26280, 1, 26290, 1, 26320, 1, 26330, 2,
        26340, 1, 26360, 2, 26370, 1, 26380, 1, 26400, 1, 26410, 1, 26420, 1, 26430, 1, 26480, 1,
        26510, 1, 26520, 1, 26530, 2, 26580, 1, 26610, 2, 26670, 1, 26680, 1, 26690, 1, 26700, 3,
        26710, 1, 26730, 1, 26750, 1, 26860, 1, 26870, 1, 26900, 1, 26920, 1, 26930, 2, 26960, 2,
        26970, 1, 27000, 1, 27040, 3, 27060, 3, 27070, 1, 27080, 1, 27090, 1, 27110, 2, 27130, 1,
        27150, 1, 27160, 1, 27170, 3, 27180, 3, 27190, 3, 27200, 2, 27210, 3, 27220, 1, 27230, 2,
        27240, 1, 27250, 1, 27260, 2, 27270, 1, 27280, 1, 27290, 1, 27310, 1, 27320, 3, 27330, 2,
        27340, 1, 27360, 1, 27380, 1, 27390, 4, 27400, 2, 27410, 2, 27420, 1, 27430, 2, 27440, 8,
        27450, 4, 27460, 5, 27470, 2, 27480, 4, 27490, 2, 27500, 3, 27510, 2, 27520, 11, 27530, 3,
        27540, 4, 27550, 3, 27560, 5, 27570, 1, 27580, 2, 27610, 4, 27630, 4, 27640, 2, 27660, 1,
        27690, 3, 27700, 2, 27710, 1, 27720, 3, 27730, 2, 27740, 3, 27750, 3, 27760, 2, 27780, 3,
        27790, 1, 27800, 1, 27810, 4, 27820, 5, 27830, 3, 27840, 4, 27850, 3, 27860, 5, 27870, 2,
        27880, 1, 27890, 1, 27900, 2, 27910, 1, 27920, 5, 27930, 3, 27940, 1, 27950, 4, 27960, 6,
        27970, 5, 27980, 1, 27990, 2, 28000, 3, 28010, 3, 28020, 5, 28030, 1, 28040, 7, 28050, 6,
        28060, 3, 28070, 3, 28080, 1, 28090, 3, 28100, 4, 28110, 2, 28120, 3, 28130, 7, 28140, 8,
        28150, 4, 28160, 2, 28170, 5, 28180, 5, 28190, 9, 28200, 7, 28210, 7, 28220, 12, 28230, 16,
        28240, 24, 28250, 23, 28260, 13, 28270, 12, 28280, 7, 28290, 14, 28300, 6, 28310, 11,
        28320, 13, 28330, 18, 28340, 15, 28350, 17, 28360, 12, 28370, 8, 28380, 10, 28390, 9,
        28400, 9, 28410, 9, 28420, 8, 28430, 5, 28440, 15, 28450, 9, 28460, 7, 28470, 10, 28480,
        27, 28490, 21, 28500, 28, 28510, 18, 28520, 33, 28530, 30, 28540, 31, 28550, 19, 28560, 63,
        28570, 46, 28580, 72, 28590, 40, 28600, 28, 28610, 21, 28620, 28, 28630, 8, 28640, 19,
        28650, 20, 28660, 25, 28670, 32, 28680, 9, 28690, 15, 28700, 14, 28710, 15, 28720, 8,
        28730, 9, 28740, 12, 28750, 11, 28760, 14, 28770, 12, 28780, 35, 28790, 16, 28800, 19,
        28810, 13, 28820, 12, 28830, 14, 28840, 12, 28850, 20, 28860, 19, 28870, 22, 28880, 8,
        28890, 7, 28900, 8, 28910, 4, 28920, 6, 28930, 3, 28940, 5, 28950, 2, 28960, 9, 28970, 5,
        28980, 5, 28990, 2, 29000, 2, 29010, 3, 29020, 3, 29030, 3, 29040, 5, 29050, 7, 29060, 7,
        29070, 1, 29080, 3, 29090, 7, 29100, 12, 29110, 6, 29120, 2, 29130, 5, 29140, 3, 29150, 4,
        29160, 5, 29170, 5, 29180, 5, 29190, 5, 29200, 1, 29210, 1, 29220, 3, 29230, 2, 29240, 3,
        29250, 1, 29270, 3, 29280, 1, 29290, 1, 29300, 1, 29310, 1, 29320, 1, 29330, 1, 29340, 2,
        29350, 4, 29370, 7, 29380, 3, 29390, 4, 29410, 3, 29430, 3, 29450, 1, 29460, 1, 29470, 4,
        29480, 2, 29490, 2, 29500, 2, 29510, 3, 29520, 2, 29530, 4, 29540, 3, 29550, 6, 29560, 1,
        29570, 1, 29580, 1, 29590, 2, 29600, 3, 29610, 4, 29620, 4, 29630, 7, 29640, 5, 29660, 1,
        29670, 3, 29680, 3, 29690, 4, 29700, 4, 29710, 2, 29730, 1, 29740, 5, 29750, 4, 29760, 1,
        29770, 1, 29780, 2, 29790, 1, 29800, 1, 29810, 3, 29830, 2, 29840, 3, 29850, 2, 29860, 5,
        29870, 4, 29880, 1, 29890, 2, 29900, 1, 29910, 2, 29920, 2, 29930, 4, 29940, 1, 29950, 1,
        29960, 1, 29970, 3, 29980, 1, 30030, 1, 30070, 1, 30080, 2, 30150, 2, 30170, 1, 30200, 2,
        30260, 1, 30280, 1, 30310, 1, 30350, 1, 30360, 1, 30370, 1, 30400, 1, 30430, 4, 30450, 2,
        30500, 1, 30510, 1, 30560, 2, 30660, 2, 30670, 2, 30690, 1, 30710, 2, 30720, 1, 30740, 1,
        30750, 1, 30760, 1, 30770, 2, 30790, 2, 30800, 1, 30820, 1, 30850, 1, 30870, 1, 30890, 3,
        30900, 1, 30910, 2, 30940, 3, 30950, 1, 30970, 3, 30980, 1, 30990, 1, 31010, 1, 31040, 2,
        31050, 1, 31100, 2, 31120, 2, 31130, 2, 31140, 1, 31190, 1, 31200, 1, 31220, 1, 31230, 1,
        31240, 1, 31250, 1, 31290, 1, 31300, 2, 31310, 2, 31330, 2, 31340, 2, 31370, 1, 31380, 1,
        31390, 2, 31400, 1, 31420, 1, 31430, 1, 31460, 1, 31470, 1, 31490, 1, 31500, 1, 31520, 2,
        31550, 1, 31560, 2, 31580, 1, 31620, 1, 31640, 1, 31720, 3, 31730, 1, 31760, 1, 31780, 1,
        31790, 1, 31920, 1, 32010, 1, 32370, 1, 32720, 1, 32840, 1, 32860, 1, 33400, 1, 33770, 1,
        34800, 1,
    ];

    /// The frames of the logs below: the VGA's 70.086 Hz.
    const FRAME_NS: f64 = 1e9 / 70.086;

    /// A program that flips on its own cadence: the intervals between its
    /// flips (in retraces) at `at`, of which it draws one at random for
    /// each flip. At another speed each is as much closer to their mean as
    /// the speed is higher (`Activity::flip_interval`), or the same where
    /// `at` is None.
    struct Flipper {
        activity: Activity,
        intervals: Vec<f64>,
        mean: f64,
        at: Option<u32>,
        seed: u32,
    }

    impl Flipper {
        /// From a log's intervals in µs and how many there were.
        fn new(log: &[u32], at: Option<u32>, mut seed: u32) -> Flipper {
            let mut intervals = Vec::new();
            for &[us, count] in log.as_chunks::<2>().0 {
                let retraces = us as f64 * 1e3 / FRAME_NS;
                intervals.extend(std::iter::repeat_n(retraces, count as usize));
            }
            for i in (1..intervals.len()).rev() {
                noise(&mut seed, 1.0);
                intervals.swap(i, seed as usize % (i + 1));
            }
            let mean = intervals.iter().sum::<f64>() / intervals.len() as f64;
            Flipper {
                activity: Activity::new(),
                intervals,
                mean,
                at,
                seed,
            }
        }

        /// `m` with the pacing of the next `flips` intervals at `speed`.
        fn measure(&mut self, speed: u32, flips: usize, m: Measurement) -> Measurement {
            let a = &mut self.activity;
            let (late, paced, ahead) = (a.late_flips, a.paced_flips, a.late_ahead);
            let (follows, spread) = (a.follows, a.spread);
            let flips = if self.intervals.is_empty() { 0 } else { flips };
            for _ in 0..flips {
                noise(&mut self.seed, 1.0);
                let x = self.intervals[self.seed as usize % self.intervals.len()];
                let x = match self.at {
                    Some(at) => self.mean + (x - self.mean) * at as f64 / speed as f64,
                    None => x,
                };
                a.flip_interval(x * FRAME_NS, FRAME_NS);
            }
            Measurement {
                late: a.late_flips - late,
                paced: a.paced_flips - paced,
                ahead: std::array::from_fn(|i| a.late_ahead[i] - ahead[i]),
                follows: a.follows - follows,
                spread: a.spread - spread,
                ..m
            }
        }

        /// The shares of late frames over all the intervals once, in an
        /// order a seed shuffled: as measured, and as predicted at each
        /// speed of `AHEAD`.
        fn shares(log: &[u32]) -> (f64, [f64; AHEAD.len()]) {
            let f = Flipper::new(log, None, 0x1755);
            let mut a = Activity::new();
            for x in &f.intervals {
                a.flip_interval(x * FRAME_NS, FRAME_NS);
            }
            let paced = a.paced_flips as f64;
            (a.late_flips / paced, a.late_ahead.map(|late| late / paced))
        }
    }

    /// Prehistorik 2's level 1 at 3000: 24 frames a second on its timer,
    /// halted most of the time, no retrace polled for.
    const LEVEL1: Measurement = Measurement {
        fps: Some(23.95),
        halted: 0.6,
        output: 120_000.0,
        refresh: 70.09,
        ..STILL
    };

    #[test]
    fn level_1_at_3000_is_predicted_under_the_line_from_about_7000() {
        let (late, ahead) = Flipper::shares(&LEVEL1_3000);
        assert!((late - 0.0175).abs() < 0.0005, "{late}");
        // 6940 and 7980; 0.37% was measured at 7000.
        assert_eq!(AHEAD.iter().position(|&k| k * 3000.0 > 7000.0), Some(5));
        assert!(ahead[4] > UNEVEN && ahead[5] < UNEVEN, "{ahead:?}");
        // Under half the line at 10,550; 0.19% was measured at 10,000.
        // (0.15% in the log's order, 0.17% shuffled: its intervals that
        // run long are followed by ones that run short, which keeps the
        // cadence steadier.)
        assert!(ahead[6] > UNEVEN / 2.0, "{ahead:?}");
        assert!((ahead[7] - UNEVEN / 2.0).abs() < 0.0002, "{ahead:?}");
    }

    #[test]
    fn doom_standing_is_predicted_over_the_line_at_every_speed_ahead() {
        // It flips every 2.002 retraces, and a frame in 400 is predicted
        // late from that alone, at any speed. (Its frames that took three
        // retraces count as shown: 1.06%.)
        let (late, ahead) = Flipper::shares(&E1M1_48000);
        assert!((late - 0.0106).abs() < 0.0005, "{late}");
        assert!(ahead.iter().all(|&late| late > 2.0 * UNEVEN), "{ahead:?}");
    }

    /// The speed `auto` runs `game` at over `n` measurements from `speed`,
    /// weighed by measurement, from the `from`th on, the share of the
    /// frames shown late in that time, and the steps for evenness taken.
    /// Every `restart` measurements the game polls the retrace for one,
    /// which starts the search over (Prehistorik 2's level 1 does every
    /// half a minute or so).
    fn run_flips(
        game: &mut Flipper,
        m: Measurement,
        speed: u32,
        protected: bool,
        restart: usize,
    ) -> (u32, f64, u32) {
        let (n, from) = (2000, 400);
        let flips = (m.fps.unwrap() / 2.0).round() as usize;
        let mut auto = AutoSpeed::new(3000, None);
        let (mut speed, mut sum, mut late, mut paced, mut steps) = (speed, 0, 0.0, 0, 0);
        for i in 0..n {
            let m = if i % restart == restart - 1 {
                Measurement {
                    polling: WAITING,
                    ..m
                }
            } else {
                game.measure(speed, flips, m)
            };
            if i >= from {
                (sum, late, paced) = (sum + speed as u64, late + m.late, paced + m.paced);
            }
            let stepping = matches!(auto.step, Step::Evened { .. });
            speed = auto.decide(speed, &m, protected, 2_000_000);
            steps += u32::from(!stepping && matches!(auto.step, Step::Evened { .. }));
        }
        let mean = (sum / (n - from) as u64) as u32;
        (mean, late / paced as f64, steps)
    }

    #[test]
    fn frames_shown_late_at_a_low_speed_take_level_1_up() {
        // Main holds it at 3000 to 4560, where its frame rate is all
        // there, with a frame in 50 to 100 shown late.
        let runs = [0x1733, 0x1734, 0x1735, 0x1736].map(|seed| {
            let mut game = Flipper::new(&LEVEL1_3000, Some(3000), seed);
            run_flips(&mut game, LEVEL1, 3000, false, 60)
        });
        for (speed, late, steps) in runs {
            assert!(speed >= 7000, "{runs:?}");
            assert!(late <= 0.004, "{runs:?}");
            assert!(steps <= 8, "{runs:?}");
        }
    }

    #[test]
    fn steps_for_evenness_go_no_further_than_three_and_a_half_times() {
        // At 9000, frames as late as level 1's at 3000, 1200 of them:
        // 27,531 is the least speed of `AHEAD` predicted under the line.
        // After a first step from 3000 none goes past 10,560 (3000 x
        // 3.52), and after one from 8000 the step goes there.
        let mut game = Flipper::new(&LEVEL1_3000, Some(3000), 0x1733);
        let mut auto = AutoSpeed::new(3000, None);
        for _ in 0..100 {
            let m = game.measure(3000, 12, LEVEL1);
            auto.pool_paced(super::Paced {
                speed: 9000,
                late: m.late,
                paced: m.paced,
                ahead: m.ahead,
                ..Default::default()
            });
        }
        let (to, _) = auto.evened_to(9000.0, 0).unwrap();
        assert!((to / 9000.0 - AHEAD[6]).abs() < 1e-9, "{to}");
        auto.even_from = Some(3000);
        assert_eq!(auto.evened_to(9000.0, 0), None);
        auto.even_from = Some(8000);
        assert_eq!(auto.evened_to(9000.0, 0).map(|(to, _)| to), Some(to));
    }

    #[test]
    fn a_program_that_draws_as_fast_as_it_can_takes_no_steps_for_evenness() {
        // As A-10 Tank Killer near 12,900: a frame every 0.96 retraces,
        // its drawing time drifting with the scene, so that one long
        // interval follows another. The intervals over a retrace count
        // as late, more than the line allows, and more speed is predicted
        // to take them under it: without the sums that tell such a
        // program, it steps. With them, it doesn't.
        let mut a = Activity::new();
        let (mut auto, mut blind) = (AutoSpeed::new(3000, None), AutoSpeed::new(3000, None));
        let (mut seed, mut drift, mut steps, mut blind_steps) = (0x1755, 0.0, 0, 0);
        let flat_out = Measurement {
            fps: Some(72.8),
            halted: 0.0,
            ..LEVEL1
        };
        for _ in 0..200 {
            let (late, paced, ahead) = (a.late_flips, a.paced_flips, a.late_ahead);
            let (follows, spread) = (a.follows, a.spread);
            for _ in 0..36 {
                drift = 0.7 * drift + 0.1 * (noise(&mut seed, 1.0) - 1.0);
                a.flip_interval((0.96 + drift) * FRAME_NS, FRAME_NS);
            }
            let m = Measurement {
                late: a.late_flips - late,
                paced: a.paced_flips - paced,
                ahead: std::array::from_fn(|i| a.late_ahead[i] - ahead[i]),
                follows: a.follows - follows,
                spread: a.spread - spread,
                ..flat_out
            };
            for (auto, steps, m) in [
                (&mut auto, &mut steps, m),
                (
                    &mut blind,
                    &mut blind_steps,
                    Measurement { follows: 0.0, ..m },
                ),
            ] {
                let stepping = matches!(auto.step, Step::Evened { .. });
                auto.decide(12_900, &m, false, HOST);
                *steps += u32::from(!stepping && matches!(auto.step, Step::Evened { .. }));
            }
        }
        assert!(a.late_flips / a.paced_flips as f64 > UNEVEN);
        assert!(
            a.follows > FREE_RUNNING * a.spread,
            "{} {}",
            a.follows,
            a.spread
        );
        assert!(auto.free_running[0] && !blind.free_running[0]);
        assert_eq!(steps, 0);
        assert!(blind_steps > 0);
    }

    #[test]
    fn a_program_drawn_flat_out_is_paced_again_once_its_intervals_say_so() {
        // A pool that reads as drawing flat out marks the program; level
        // 1's intervals, a long one followed by a short one, take the mark
        // away, and its least speed stays meanwhile.
        let mut auto = AutoSpeed::new(3000, None);
        auto.even_at = Some(9000);
        let pool = |auto: &mut AutoSpeed, follows: f64, n: usize| {
            for _ in 0..n {
                auto.pool_paced(super::Paced {
                    speed: 3000,
                    paced: 20,
                    follows,
                    spread: 2.0,
                    ..Default::default()
                });
            }
        };
        pool(&mut auto, 1.0, 60);
        assert!(auto.free_running[0]);
        assert_eq!(auto.even_at, Some(9000));
        // Halfway: the pool reads about +0.1, neither.
        pool(&mut auto, -0.6, 30);
        assert!(auto.free_running[0]);
        pool(&mut auto, -0.6, 30);
        assert!(!auto.free_running[0]);
    }

    #[test]
    fn flips_that_wait_for_the_retrace_count_whole_retraces() {
        let frame = FRAME_NS;
        let mut a = Activity::new();
        a.flip_interval(3.0 * frame, frame);
        // Near three: shown for three, none late.
        a.flip_interval(3.06 * frame, frame);
        assert_eq!(a.late_flips, 0.0);
        // Between three and four, without a read of the status register:
        // the share of a frame over three.
        a.flip_interval(3.3 * frame, frame);
        assert!((a.late_flips - 0.3).abs() < 1e-9, "{}", a.late_flips);
        // With one, whole: three.
        a.status_read(read(0, 0, 0), false, frame as u64);
        a.flip_interval(3.3 * frame, frame);
        assert!((a.late_flips - 0.3).abs() < 1e-9, "{}", a.late_flips);
        // Near four: a whole frame late.
        a.flip_interval(3.95 * frame, frame);
        assert!((a.late_flips - 1.3).abs() < 1e-9, "{}", a.late_flips);
        assert_eq!(a.paced_flips, 4);
    }

    #[test]
    fn doom_standing_decides_as_without_the_pacing() {
        for seed in [0x1733, 0x1734, 0x1735, 0x1736] {
            let doom = Measurement {
                fps: Some(35.0),
                ..LEVEL1
            };
            let mut game = Flipper::new(&E1M1_48000, Some(48_000), seed);
            let paced = run_flips(&mut game, doom, 75_000, true, 2000);
            // The same intervals, none of them judged.
            let mut game = Flipper::new(&[], None, seed);
            let unpaced = run_flips(&mut game, doom, 75_000, true, 2000);
            assert_eq!(paced.0, unpaced.0);
            assert_eq!(paced.2, 0);
        }
    }

    /// A game on a timer, 24 frames a second (2.92 retraces apart), whose
    /// frames come a retrace late `per` times in a thousand whatever the
    /// speed.
    fn slips(per: u32) -> Vec<u32> {
        let retrace = (FRAME_NS / 1e3).round() as u32;
        vec![41_700, 1000 - per, 41_700 + retrace, per]
    }

    #[test]
    fn frames_late_whatever_the_speed_step_up_little() {
        // 0.5% late, predicted under the line at twice the speed or so,
        // where it is as late. Half the steps pass on noise, and the
        // first that does brings the share under the line, or a step that
        // misses after it ends them for the program: one step up at most.
        for seed in [0x1733, 0x1734, 0x1735, 0x1736, 0x1737, 0x1738] {
            let mut game = Flipper::new(&slips(5), None, seed);
            let (speed, _, steps) = run_flips(&mut game, LEVEL1, 10_000, false, 60);
            assert!(steps <= 34, "{speed}, {steps}");
            assert!(speed <= 40_000, "{speed}, {steps}");
        }
    }

    /// Prehistorik 2's level 1, 60 measurements of 20 intervals each from
    /// a run of #1755's first version (the last 1200 intervals before
    /// its step from 7073 to 16,360): the speed each ran at, the frames
    /// shown late, and those predicted at each speed of `AHEAD`. They
    /// hold three bursts of late frames: two at 9242 and one at 7073.
    #[rustfmt::skip]
    const LEVEL1_BURSTS: [(u32, f64, [f64; 8]); 60] = [
        (9242, 0.0, [0.0; 8]),
        (9242, 0.004, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        (9242, 0.0, [0.0; 8]),
        (10628, 0.0, [0.0; 8]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.005, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        (9242, 0.008, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.002, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        (9242, 0.181, [0.11, 0.081, 0.056, 0.034, 0.015, 0.0, 0.0, 0.0]),
        (9242, 0.156, [0.087, 0.059, 0.035, 0.014, 0.0, 0.0, 0.0, 0.0]),
        (9242, 0.353, [0.206, 0.147, 0.096, 0.051, 0.012, 0.0, 0.0, 0.0]),
        (9242, 0.178, [0.107, 0.078, 0.053, 0.031, 0.012, 0.0, 0.0, 0.0]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.019, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        (9242, 0.033, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        (9242, 0.087, [0.033, 0.013, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.0, [0.0; 8]),
        (9242, 0.0, [0.0; 8]),
        (8037, 0.0, [0.0; 8]),
        (8037, 0.0, [0.0; 8]),
        (8037, 0.0, [0.0; 8]),
        (6430, 0.025, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        (18394, 0.0, [0.0; 8]),
        (18394, 0.0, [0.0; 8]),
        (18394, 0.0, [0.0; 8]),
        (7073, 0.0, [0.0; 8]),
        (7073, 0.0, [0.0; 8]),
        (7073, 0.0, [0.0; 8]),
        (7073, 0.0, [0.0; 8]),
        (8134, 0.017, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        (7073, 0.209, [0.13, 0.097, 0.07, 0.045, 0.024, 0.006, 0.0, 0.0]),
        (7073, 0.569, [0.367, 0.285, 0.214, 0.153, 0.099, 0.052, 0.012, 0.0]),
        (7073, 1.446, [0.942, 0.738, 0.56, 0.406, 0.272, 0.155, 0.054, 0.0]),
        (7073, 0.326, [0.217, 0.173, 0.135, 0.101, 0.072, 0.047, 0.025, 0.006]),
        (7073, 0.037, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        (7073, 0.0, [0.0; 8]),
        (7073, 0.0, [0.0; 8]),
        (7073, 0.0, [0.0; 8]),
        (7073, 0.0, [0.0; 8]),
        (7073, 0.0, [0.0; 8]),
        (7073, 0.0, [0.0; 8]),
        (7073, 0.0, [0.0; 8]),
        (7073, 0.001, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        (7073, 0.0, [0.0; 8]),
    ];

    #[test]
    fn a_burst_of_late_frames_steps_as_far_as_the_intervals_around_it_ask() {
        let pooled = |rows: &[(u32, f64, [f64; 8])]| {
            let mut auto = AutoSpeed::new(3000, None);
            for &(speed, late, ahead) in rows {
                auto.pool_paced(super::Paced {
                    speed,
                    late,
                    paced: 20,
                    ahead,
                    ..Default::default()
                });
            }
            auto
        };
        let mut auto = pooled(&LEVEL1_BURSTS);
        // 380 intervals measured at 7073 or less: too few to tell.
        assert_eq!(auto.evened_to(7073.0, 0), None);
        // The burst at 7073 alone, over the 300 intervals there, was
        // predicted under the line only at twice the speed (14,226), and
        // under half of it at 16,360, where the first version went. With
        // the bursts at 9242, which were fewer frames late at more speed,
        // and half the pool measured at 7073 or less, the frames are
        // predicted under it from 9354 (0.22%).
        for _ in 0..11 {
            auto.pool_paced(super::Paced {
                speed: 7073,
                paced: 20,
                ..Default::default()
            });
        }
        let (to, late) = auto.evened_to(7073.0, 0).unwrap();
        assert_eq!(to.round(), 9354.0);
        assert!((late - 0.00434).abs() < 0.0001, "{late}");
        // Wherever the bursts came in those intervals.
        let mut rows: Vec<_> = auto
            .pool
            .iter()
            .map(|p| (p.speed, p.late, p.ahead))
            .collect();
        for turn in [17, 29] {
            rows.rotate_left(turn);
            let (again, was) = pooled(&rows).evened_to(7073.0, 0).unwrap();
            assert_eq!(again, to);
            assert!((was - late).abs() < 1e-12);
        }
    }

    #[test]
    fn steps_for_evenness_that_draw_frames_nobody_sees_go_back() {
        // A scene at the display's rate that flips twice a frame with
        // the speed of a step, as Prehistorik 2's difficulty screen does
        // from 15,000 up (#1753). The step back holds steps off for the
        // scene.
        let mut game = Flipper::new(&slips(5), None, 0x1753);
        let mut auto = AutoSpeed::new(3000, None);
        let (mut speed, mut steps) = (10_000, 0);
        for _ in 0..2000 {
            let stepping = matches!(auto.step, Step::Evened { .. });
            let m = Measurement {
                fps: Some(if stepping { 131.0 } else { 69.8 }),
                ..LEVEL1
            };
            let m = game.measure(speed, 12, m);
            speed = auto.decide(speed, &m, false, 2_000_000);
            steps += u32::from(!stepping && matches!(auto.step, Step::Evened { .. }));
        }
        assert_eq!(steps, 1);
        assert!(auto.even_at.is_none());
    }

    #[test]
    fn the_speed_found_even_is_the_least_until_another_program() {
        let mut auto = AutoSpeed::new(3000, None);
        auto.even_at = Some(9000);
        // Polling for the retrace starts the search over a step down,
        // which stops at the speed found even.
        let polling = Measurement {
            polling: WAITING,
            ..LEVEL1
        };
        assert_eq!(auto.decide(9000, &polling, false, HOST), 9000);
        assert_eq!(auto.even_at, Some(9000));
        auto.reset();
        assert_eq!(auto.decide(9000, &polling, false, HOST), 7200);
        // A DOS program that starts or ends takes it away too.
        auto.even_at = Some(9000);
        auto.set_programs(1);
        assert_eq!(auto.decide(9000, &polling, false, HOST), 7200);
    }

    #[test]
    fn a_step_for_evenness_cut_short_after_enough_intervals_is_judged() {
        // Prehistorik 2's level 1, stepped from 3553 to 10,869, polls the
        // retrace after 180 intervals there with 0.08 frames late: the
        // step stays, as the least speed for the program.
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Evened {
            from: 3553,
            fps: 24.29,
            late: 0.01,
            polls: false,
            idle: 0,
        };
        auto.paced = super::Paced {
            speed: 10_869,
            late: 0.08,
            paced: 180,
            ..super::Paced::default()
        };
        let polling = Measurement {
            polling: WAITING,
            ..LEVEL1
        };
        assert_eq!(auto.decide(10_869, &polling, false, HOST), 10_869);
        assert_eq!(auto.even_at, Some(10_869));
        assert_eq!(auto.decide(10_869, &polling, false, HOST), 10_869);
        // As many late there as before the step: it goes back.
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Evened {
            from: 3553,
            fps: 24.29,
            late: 0.01,
            polls: false,
            idle: 0,
        };
        auto.paced = super::Paced {
            speed: 10_869,
            late: 1.8,
            paced: 180,
            ..super::Paced::default()
        };
        assert_eq!(auto.decide(10_869, &polling, false, HOST), 3000);
        assert_eq!(auto.even_at, None);
    }

    #[test]
    fn a_step_predicted_from_play_waits_through_a_scene_that_polls() {
        // Prehistorik 2's level 1, stepped from 3000 to 7000: 200
        // intervals of play with none late, then its death screen, which
        // polls the retrace for 7% of the time and misses it twice in each
        // measurement, then play again. The death screen's frames go into
        // the pool of their own kind, not into play's or into the step's
        // judgement, which play completes: the step stays.
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Evened {
            from: 3000,
            fps: 23.95,
            late: 0.0175,
            polls: false,
            idle: 0,
        };
        let play = Measurement {
            paced: 20,
            ..LEVEL1
        };
        let dying = Measurement {
            polling: 0.07,
            missed: 2,
            overran: 0,
            late: 2.0,
            ..play
        };
        for _ in 0..10 {
            assert_eq!(auto.decide(7000, &play, false, HOST), 7000);
        }
        let play_pool = |auto: &AutoSpeed| auto.pool.iter().filter(|p| !p.polls).count();
        let pooled = play_pool(&auto);
        for _ in 0..20 {
            assert_eq!(auto.decide(7000, &dying, false, HOST), 7000);
        }
        assert_eq!(play_pool(&auto), pooled);
        assert_eq!(auto.pool.len(), pooled + 20);
        assert_eq!((auto.paced.late, auto.paced.paced), (0.0, 200));
        for _ in 0..4 {
            assert_eq!(auto.decide(7000, &play, false, HOST), 7000);
        }
        assert!(matches!(auto.step, Step::Evened { .. }));
        assert_eq!(auto.decide(7000, &play, false, HOST), 7000);
        assert_eq!(auto.even_at, Some(7000));
        assert!(!auto.even_done[0]);
    }

    #[test]
    fn a_game_whose_play_polls_steps_from_its_own_pool() {
        // Frames as late as level 1's at 3000, from a game that polls the
        // retrace for a moment before each flip: its pool predicts a step
        // for it, and play that doesn't poll, pooled after it, neither
        // predicts one nor pushes its intervals out of the pool.
        let mut game = Flipper::new(&LEVEL1_3000, Some(3000), 0x1757);
        let mut auto = AutoSpeed::new(3000, None);
        let mut pool = |auto: &mut AutoSpeed, polls: bool, late: bool| {
            for _ in 0..100 {
                let m = game.measure(3000, 12, LEVEL1);
                auto.pool_paced(super::Paced {
                    speed: 3000,
                    late: if late { m.late } else { 0.0 },
                    paced: m.paced,
                    ahead: if late { m.ahead } else { [0.0; AHEAD.len()] },
                    polls,
                    ..Default::default()
                });
            }
        };
        pool(&mut auto, true, true);
        let (to, _) = auto.evened_to(3000.0, 1).unwrap();
        assert_eq!(auto.evened_to(3000.0, 0), None);
        pool(&mut auto, false, false);
        assert_eq!(auto.evened_to(3000.0, 1).map(|(to, _)| to), Some(to));
        assert_eq!(auto.evened_to(3000.0, 0), None);
    }

    #[test]
    fn a_step_predicted_from_play_that_polls_is_judged_on_it() {
        // Stepped from 3000 to 7000 on play that polls the retrace: frames
        // late in a scene that doesn't poll wait, and the step is judged
        // on play that polls. One that misses there ends steps from play
        // that polls only.
        let step = Step::Evened {
            from: 3000,
            fps: 23.95,
            late: 0.0175,
            polls: true,
            idle: 0,
        };
        let polling = Measurement {
            polling: 0.05,
            paced: 20,
            ..LEVEL1
        };
        let still = Measurement {
            polling: 0.0,
            late: 2.0,
            ..polling
        };
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = step;
        for _ in 0..10 {
            assert_eq!(auto.decide(7000, &polling, false, HOST), 7000);
            assert_eq!(auto.decide(7000, &still, false, HOST), 7000);
        }
        assert_eq!((auto.paced.late, auto.paced.paced), (0.0, 200));
        for _ in 0..5 {
            assert_eq!(auto.decide(7000, &polling, false, HOST), 7000);
        }
        assert_eq!(auto.even_at, Some(7000));
        // As late as before the step: it goes back.
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = step;
        let late = Measurement {
            late: 0.4,
            ..polling
        };
        for _ in 0..14 {
            assert_eq!(auto.decide(7000, &late, false, HOST), 7000);
        }
        assert_eq!(auto.decide(7000, &late, false, HOST), 3000);
        assert_eq!(auto.even_done, [false, true]);
    }

    #[test]
    fn a_step_for_evenness_cut_short_goes_back() {
        // The search starts over (Prehistorik 2's level 1 polls the
        // retrace for a moment) before the step from 4000 is judged: it
        // goes on from 4000, a step down, as if there had been no step.
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Evened {
            from: 4000,
            fps: 23.95,
            late: 0.02,
            polls: false,
            idle: 0,
        };
        let polling = Measurement {
            polling: WAITING,
            ..LEVEL1
        };
        assert_eq!(auto.decide(10_000, &polling, false, HOST), 3200);
        assert!(auto.even_at.is_none() && !auto.even_done[0]);
    }

    #[test]
    fn the_speed_found_even_gives_way_to_frames_nobody_sees() {
        // Prehistorik 2's difficulty screen at 25,000, a least a step in
        // level 1 could find: it polls for the retrace and flips twice a
        // frame from 15,000 up (#1753). The search steps down from there,
        // as far as draws the display's frames.
        let screen = Measurement {
            fps: Some(131.0),
            polling: WAITING,
            ..LEVEL1
        };
        let mut auto = AutoSpeed::new(3000, None);
        auto.even_at = Some(25_000);
        assert_eq!(auto.decide(25_000, &screen, false, HOST), 20_000);
        assert_eq!(auto.even_at, Some(13_376));
        // Without the poll, the frame rate takes it down that far at once.
        let mut auto = AutoSpeed::new(3000, None);
        auto.even_at = Some(25_000);
        let drawn = Measurement {
            polling: 0.0,
            ..screen
        };
        assert_eq!(auto.decide(25_000, &drawn, false, HOST), 13_376);
        // Frames nobody sees well above it leave it as it is.
        assert_eq!(auto.decide(60_000, &drawn, false, HOST), 32_102);
        assert_eq!(auto.even_at, Some(13_376));
    }

    #[test]
    fn a_flip_shown_a_retrace_late_counts() {
        let frame = 14_268_000.0;
        let mut a = Activity::new();
        // 24 flips a second against 70 Hz: 2.93 retraces apart.
        for _ in 0..40 {
            a.flip_interval(41_800_000.0, frame);
        }
        assert_eq!(a.late_flips, 0.0);
        assert_eq!(a.late_ahead, [0.0; AHEAD.len()]);
        // Half a retrace more than three: shown for four half the time,
        // and at 1.32 times the speed, 0.43 retraces past the cadence.
        a.flip_interval(3.5 * frame, frame);
        assert!((a.late_flips - 0.5).abs() < 1e-6, "{}", a.late_flips);
        let cadence = 41_800_000.0 / frame;
        let ahead = cadence + (3.5 - cadence) / TWO_STEPS - 3.0;
        assert!((a.late_ahead[0] - ahead).abs() < 1e-6, "{:?}", a.late_ahead);
        assert!(
            a.late_ahead.windows(2).all(|w| w[1] < w[0]),
            "{:?}",
            a.late_ahead
        );
        // A pause of a second counts for nothing.
        a.flip_interval(1e9, frame);
        assert!((a.late_flips - 0.5).abs() < 1e-6, "{}", a.late_flips);
        assert_eq!(a.paced_flips, 40);
    }

    #[test]
    fn a_step_for_evenness_judged_late_over_its_intervals_goes_back() {
        // Stepped from 3000 to 7000: 160 intervals with none late, then
        // 140 with 7 late. Over its 300 intervals the share (2.3%) is no
        // closer to the line than before the step, and the step goes
        // back. The first 150 intervals alone don't make it the least
        // speed: only a search that starts over judges a step on them.
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Evened {
            from: 3000,
            fps: 23.95,
            late: 0.0175,
            polls: false,
            idle: 0,
        };
        let play = Measurement {
            paced: 20,
            ..LEVEL1
        };
        let late = Measurement { late: 1.0, ..play };
        for _ in 0..8 {
            assert_eq!(auto.decide(7000, &play, false, HOST), 7000);
        }
        for _ in 0..6 {
            assert_eq!(auto.decide(7000, &late, false, HOST), 7000);
        }
        assert_eq!(auto.even_at, None);
        assert_eq!(auto.decide(7000, &late, false, HOST), 3000);
        assert_eq!(auto.even_at, None);
        assert!(auto.even_done[0]);
    }

    #[test]
    fn a_step_for_evenness_without_intervals_to_judge_it_ends() {
        // Stepped from 3000 to 7000, after which the game copies its
        // frames into video memory: no intervals between flips come, and
        // its frames fall short of what it drew. The step doesn't wait
        // for intervals for ever: it goes back, and the search goes on.
        let mut auto = AutoSpeed::new(3000, None);
        auto.step = Step::Evened {
            from: 3000,
            fps: 23.95,
            late: 0.0175,
            polls: false,
            idle: 0,
        };
        let copied = Measurement {
            fps: Some(12.0),
            halted: 0.0,
            ..LEVEL1
        };
        let mut speed = 7000;
        for _ in 0..HOLD_WINDOWS * 2 {
            speed = auto.decide(speed, &copied, false, HOST);
        }
        assert!(!matches!(auto.step, Step::Evened { .. }), "{speed}");
        assert_eq!(auto.even_at, None);
    }

    #[test]
    fn a_cadence_that_starts_from_a_pause_reads_as_the_program_paces() {
        // Prehistorik 2's level 1 after a first interval of its own
        // cadence, of 2 s, and of ten retraces: the cadence comes to the
        // game's within a few flips, and the lag-1 autocorrelation of the
        // next 1250 intervals reads -0.03 (shuffled), as from the game's
        // own cadence. Judged from the first interval's cadence, they read
        // +0.94 and +0.83, as a program drawing as fast as it can.
        let reads = |first: f64| {
            let game = Flipper::new(&LEVEL1_3000, None, 0x1733);
            let mut a = Activity::new();
            a.flip_interval(first, FRAME_NS);
            for x in game.intervals.iter().take(1250) {
                a.flip_interval(x * FRAME_NS, FRAME_NS);
            }
            a.follows / a.spread
        };
        let own = reads(Flipper::new(&LEVEL1_3000, None, 0x1733).mean * FRAME_NS);
        for first in [2e9, 10.0 * FRAME_NS] {
            let r = reads(first);
            assert!(r < FREE_RUNNING && (r - own).abs() < 0.01, "{r} {own}");
        }
    }

    /// Dune's CD videos in mode 13h: each picture 160 bytes on every other
    /// row from 5 to 186, 14,560 bytes, under the 16,000 of a frame.
    fn dune_picture(a: &mut Activity, at: &mut u64) {
        for row in (5..187).step_by(2) {
            *at += 10;
            a.video_write(*at, row * 320 + 80, 160);
        }
    }

    #[test]
    fn a_movie_in_a_window_counts_its_pictures() {
        let mut a = Activity::new();
        a.set_screen(64_000, true);
        let mut at = 0;
        for _ in 0..5 {
            at += 100_000;
            dune_picture(&mut a, &mut at);
        }
        // The last one ends with the next write, and the first only finds
        // the window. They reach across half the screen: copies that
        // redraw a window.
        a.video_write(at + 100_000, 0, 1);
        assert_eq!((a.bursts, a.copies, a.windows, a.window_copies), (0, 5, 0, 4));
        // Ascendancy's intro on a 640x480 VESA screen: each picture what
        // changed since the last, from its first row that changed to its
        // last, between rows 151 and 328, a few bytes of each row to all
        // 300 of them; and a pointer drawn beside it now and then, which
        // leaves the window as it is. A change of rows 151 to 200 alone
        // reaches across less than half the window: no picture.
        let mut a = Activity::new();
        a.set_screen(640 * 480, true);
        a.set_picture(Some((0, 640 * 480)));
        let changes = [
            (151, 328, 300),
            (151, 328, 40),
            (180, 328, 120),
            (151, 300, 8),
            (151, 200, 300),
            (151, 328, 300),
            (220, 328, 60),
        ];
        for (i, (first, last, bytes)) in changes.into_iter().enumerate() {
            at += 100_000;
            for row in first..last {
                at += 10;
                a.video_write(at, row * 640 + 170, bytes);
            }
            if i % 3 == 1 {
                at += 100_000;
                for row in 0..16 {
                    a.video_write(at, row * 640 + 600, 16);
                }
            }
        }
        a.video_write(at + 100_000, 0, 1);
        assert_eq!((a.bursts, a.copies, a.windows), (0, 0, 5));
    }

    #[test]
    fn small_drawing_in_one_place_is_no_window() {
        // A 16x50 sprite in mode 13h drawn over and over, 3200 bytes, and a
        // 300x20 bar on a 640x480 screen: the one too few bytes, the other
        // too low.
        let mut a = Activity::new();
        a.set_screen(64_000, true);
        let mut at = 0;
        for _ in 0..10 {
            at += 100_000;
            for row in 100..150 {
                at += 10;
                a.video_write(at, row * 320 + 160, 16);
                a.video_write(at, row * 320 + 176, 48);
            }
        }
        a.video_write(at + 100_000, 0, 1);
        let mut b = Activity::new();
        b.set_screen(640 * 480, true);
        for _ in 0..10 {
            at += 100_000;
            for row in 400..420 {
                at += 10;
                b.video_write(at, row * 640 + 170, 300);
            }
        }
        b.video_write(at + 100_000, 0, 1);
        // Nor in the CGA's interleaved rows.
        let mut c = Activity::new();
        c.set_screen(16_000, false);
        for _ in 0..10 {
            at += 100_000;
            for row in 0..200 {
                at += 10;
                c.video_write(at, (row % 2) * 0x2000 + (row / 2) * 80, 40);
            }
        }
        c.video_write(at + 100_000, 0, 1);
        assert_eq!((a.windows, b.windows, c.windows), (0, 0, 0));
    }

    #[test]
    fn a_small_window_shown_for_a_program_presents_its_frames() {
        // A 320x200 window at 32 bits on the built-in desktop of 640x480
        // (#529): 256,000 bytes a frame, under the 307,200 of a frame, and
        // its rows reach across 512,000, under the 614,400 of a copy.
        let mut a = Activity::new();
        let screen = 640 * 480 * 4;
        a.set_screen(screen, true);
        let (low, high) = (100 * 2560 + 640, 300 * 2560 + 640 + 1280);
        let mut at = 0;
        for _ in 0..6 {
            at += 100_000;
            a.shown_write(at, low, high, 320 * 200 * 4, true);
        }
        a.shown_write(at + 100_000, 0, 4, 4, true);
        assert_eq!((a.presents, a.shown_windows), (5, 5));
    }

    /// A picture of a movie in mode 13h that is neither a frame nor a
    /// copy: 160 bytes on each row from 50 to 144, 15,200 bytes, reaching
    /// across 30,480 of the 32,000 a copy needs.
    fn window_picture(a: &mut Activity, at: &mut u64) {
        for row in 50..145 {
            *at += 10;
            a.video_write(*at, row * 320 + 80, 160);
        }
    }

    #[test]
    fn a_window_not_redrawn_is_forgotten() {
        // A movie, then a menu's panel drawn where it played: 4,000 bytes,
        // over rows 60 to 109. Right after the movie the panel redraws its
        // window; two seconds of retraces later it only finds one anew.
        let panel = |a: &mut Activity, at: &mut u64| {
            for row in 60..110 {
                *at += 10;
                a.video_write(*at, row * 320 + 100, 80);
            }
        };
        for retraces in [0, FORGET_RETRACES + 1] {
            let mut a = Activity::new();
            a.set_screen(64_000, true);
            let mut at = 0;
            for _ in 0..3 {
                at += 100_000;
                window_picture(&mut a, &mut at);
            }
            at += 100_000;
            a.video_write(at, 0, 1);
            assert_eq!(a.windows, 2);
            for _ in 0..retraces {
                a.set_screen(64_000, true);
            }
            at += 100_000;
            panel(&mut a, &mut at);
            a.video_write(at + 100_000, 0, 1);
            assert_eq!(a.windows, if retraces == 0 { 3 } else { 2 }, "{retraces}");
        }
    }

    /// The speeds `auto` runs a movie player at for `seconds` of emulated
    /// time, from 3000 instructions per ms. It reads `load_ms` of data
    /// first, never halted and drawing nothing, then shows 12 pictures a
    /// second in a window with `picture`, each decoded in `work`
    /// instructions, and halts until the next one is due, while its drive
    /// streams 160 KB a second into a buffer, however fast it decodes.
    /// Also the pictures it showed a second over the last 20 seconds.
    fn play_movie(
        protected: bool,
        picture: fn(&mut Activity, &mut u64),
        load_ms: u64,
        work: u64,
        seconds: u64,
    ) -> (Vec<u32>, f64) {
        let mut cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        crate::interrupts::int10::set_mode(&mut cpu, 0x13);
        let bus = &mut cpu.bus;
        bus.set_cycles_per_ms(3000);
        bus.activity
            .set_screen(screen_bytes(bus), linear_screen(bus));
        let mut auto = AutoSpeed::new(3000, None);
        let mut speeds = Vec::new();
        let mut update = |bus: &mut Bus, auto: &mut AutoSpeed| {
            if let Some(speed) = auto.update(bus, protected, HOST, 0) {
                bus.set_cycles_per_ms(speed);
                speeds.push(speed);
            }
        };
        while bus.clock.now_ns() < load_ms * 1_000_000 {
            bus.clock.icount += bus.clock.cycles_per_ms() as u64;
            bus.activity.io_bytes += 1000;
            update(bus, &mut auto);
        }
        let start = bus.clock.now_ns();
        let (end, last) = (
            start + seconds * 1_000_000_000,
            start + (seconds - 20) * 1_000_000_000,
        );
        let period = 1_000_000_000 / 12;
        let (mut due, mut shown) = (start, 0);
        while bus.clock.now_ns() < end {
            let now = bus.clock.now_ns();
            if now < due {
                let wait = (due - now) * bus.clock.cycles_per_ms() as u64 / 1_000_000;
                bus.clock.icount += wait + 1;
                bus.clock.idle += wait;
            }
            bus.clock.icount += work;
            let mut at = bus.clock.icount;
            picture(&mut bus.activity, &mut at);
            bus.clock.icount = at;
            let read = 160_000 * bus.clock.now_ns() / 1_000_000_000;
            bus.activity.io_bytes = bus.activity.io_bytes.max(read);
            bus.sync_display();
            if bus.clock.now_ns() >= last {
                shown += 1;
            }
            // A picture that comes late doesn't hold back the next.
            due = (due + period).max(bus.clock.now_ns().saturating_sub(period));
            update(bus, &mut auto);
        }
        (speeds, shown as f64 / 20.0)
    }

    #[test]
    fn a_movie_streamed_from_the_drive_gets_the_speed_of_its_pictures() {
        // 2,000,000 instructions a picture: 12 a second need 24,000
        // instructions per ms. Without its pictures, the reads were a load
        // for the whole movie, at all the host has (#1271). With them, the
        // speed comes down as a game's does, to where its steps down keep
        // `KEPT` of the pictures. Dune's pictures are copies, which count
        // in protected mode as they did, with no early end of the load:
        // there they are a game's own frames (#1223).
        let cases: [(bool, fn(&mut Activity, &mut u64)); 3] = [
            (false, dune_picture),
            (false, window_picture),
            (true, window_picture),
        ];
        for (protected, picture) in cases {
            for load_ms in [0, 1500] {
                let (speeds, rate) = play_movie(protected, picture, load_ms, 2_000_000, 90);
                let case = format!("{protected} {load_ms}: {rate} {speeds:?}");
                let settled = *speeds.last().unwrap_or_else(|| panic!("{case}"));
                assert!(rate >= 12.0 * KEPT * KEPT, "{case}");
                assert!((20_000..=40_000).contains(&settled), "{case}");
                assert!(speeds.iter().rev().take(3).all(|&s| s < HOST / 8), "{case}");
            }
        }
    }
}
