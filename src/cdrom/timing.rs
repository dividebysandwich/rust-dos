//! How long a CD-ROM drive takes to read: where the sectors are on the
//! disc and how far the head and the disc have to move to reach them.
//!
//! A pressed CD is one spiral track read at constant linear velocity
//! (CLV): every sector is as long as every other, so a turn of the
//! spiral holds about 9 sectors at the inside and 22 at the outside. A
//! sector's place on the spiral, in turns from address 00:00:00, follows
//! from the linear velocity `v`, the track pitch `p` and the radius `r0`
//! the spiral starts at:
//!
//! ```text
//!   r(a)     = sqrt(r0^2 + p * L * a / pi)     L = v / 75, a in sectors
//!   turns(a) = (r(a) - r0) / p
//! ```
//!
//! The drive spins the disc at a constant rate (CAV), as the drives of
//! 1997 on do for data, so the disc's angle at emulated time `t` is
//! `rps * t` turns. A sector passes under the head when its angle,
//! `turns` modulo 1, is the disc's.
//!
//! That is the drive the emulated IDE port has unless `cd_speed` sets
//! another (`Drive::default`, a 40x drive of 2000). `cd_speed` gives a
//! drive of a rated speed (`Drive::rated`), from 1x to 72x as 86Box
//! offers them, which the DOS and Windows calls that read a CD take
//! their time from too. Drives up to 12x keep the spiral passing at
//! their speed everywhere (CLV), spinning faster at the inside: the
//! sectors come at 75 times the speed a second, and a turn at the sector
//! takes as long as its sectors. Faster ones spin at a constant rate
//! (CAV) that reaches their speed at the outer edge. Their seeks take as
//! long as the drives' data sheets give for a random access
//! (`ACCESS_MS`): a seek over a third of the program area and half a
//! turn's wait at its middle.
//!
//! After a read the drive goes on reading the sectors that follow into
//! its buffer as the disc turns, up to `READ_AHEAD` of them. A read of
//! sectors the buffer holds, or will hold by then, waits only for those
//! still to come. Any other read moves the head to its first sector's
//! radius (`seek_ms`), waits for the sector to come round, and reads its
//! sectors as they pass. Sending the data to the host comes on top: over
//! the IDE port the emulated CPU's PIO transfer takes that time, and an
//! ASPI request, which hands the data over without one, adds
//! `transfer_ms`.
//!
//! Real drives don't take exactly the same time twice: the servo settles
//! a little differently each time. Each read's time varies by up to
//! `JITTER` either way, by an amount worked out from the sector and the
//! emulated time of the read, so a run with `--deterministic` takes the
//! same times every time.
//!
//! An image with DPM data (`dpm::Dpm`, BlindWrite's or Alcohol 120%'s)
//! says where the sectors of the disc it was made from are: the angles a
//! drive measured. Where it has them, they take the place of `turns`
//! (#591). SecuROM 4.8 and StarForce compare read times with those of the
//! pressed disc, whose sectors are where its mastering put them, not where
//! a uniform spiral has them.

use super::dpm::Dpm;

/// How long, in ms, the drive takes to send `bytes` of data to the host
/// when nothing in the emulated machine moves them: the PIO transfer the
/// ATAPI driver would do on a real machine.
pub fn transfer_ms(bytes: usize) -> f64 {
    bytes as f64 / 2048.0 * SEND_MS
}

/// Linear velocity of the spiral, in m/s: the Red Book allows 1.2 to 1.4.
const VELOCITY: f64 = 1.3;
/// Track pitch, in m: the Red Book allows 1.5 to 1.7 um.
const PITCH: f64 = 1.6e-6;
/// The radius of address 00:00:00, in m: where the program area starts.
const START_RADIUS: f64 = 0.025;
/// The outer edge of the program area, in m.
const OUTER_RADIUS: f64 = 0.058;
/// The drive's speed at the outer edge, as a multiple of 1x (75 sectors
/// a second), a 40x drive of 2000: it spins at about 8600 rpm (Plextor
/// lists 8590 for the PX-40TS).
const SPEED: f64 = 40.0;
/// Sectors the drive reads ahead into its buffer after a read: 128 KB.
const READ_AHEAD: i64 = 64;
/// Sending a sector from the buffer to the host, in ms: 2 KB at the
/// 16.6 MB/s of ATA PIO mode 4. The drive's own time doesn't include it:
/// over the IDE port the emulated CPU moves the data itself and takes
/// that time, so only a transfer that happens outside the CPU, such as
/// an ASPI request's, adds it (`transfer_ms`).
const SEND_MS: f64 = 0.125;
/// A seek's time, in ms: settling on the track, and the move across the
/// whole program area, which grows with the root of the distance. A seek
/// over a third of the area then takes 70 ms, about 74 ms with half a
/// turn's wait, where 40x drives list 70 to 85 ms of random access
/// (Pioneer DR-944 70 ms, Plextor PX-40TS 85 ms). Their full-stroke
/// figures (Pioneer: 160 ms and up) are longer than this curve's 121 ms.
const SEEK_SETTLE_MS: f64 = 1.0;
const FULL_STROKE_MS: f64 = 120.0;
/// How much a read's time varies, either way, as a fraction of it.
const JITTER: f64 = 0.02;

/// Sectors per second at 1x.
const FRAMES: f64 = super::FRAMES_PER_SECOND as f64;

/// The typical random access times that drives' data sheets give, in
/// ms, by the speed they are rated at. Between two speeds the time is
/// taken on a straight line over the logarithm of the speed.
///
/// - 1x and 2x: Apple CD-300, 360 and 295 ms at its normal and double
///   speed (230 to 530 rpm at 1x); Sony's CDU-948S gives 350 and 300.
/// - 4x: Sony CDU-77E, 190 ms.
/// - 8x: Sony CDU-311, 160 ms (CLV, 1600 to 4240 rpm).
/// - 12x: Plextor PX-12TS, 105 ms (CLV, 2400 to 6360 rpm).
/// - 16x: LG CRD-8160B, 100 ms.
/// - 24x: Sony CDU-625, 90 ms.
/// - 32x: Sony CDU-701, 90 ms (CAV, 7000 rpm, 14x to 32x).
/// - 40x: NEC CDR-3001A, 85 ms over a third of the disc (17x to 40x).
/// - 52x: LG GCE-8520B, 100 ms (CAV).
/// - 72x: Kenwood TrueX 72X, under 100 ms over a third of the disc.
const ACCESS_MS: [(u32, f64); 11] = [
    (1, 360.0),
    (2, 295.0),
    (4, 190.0),
    (8, 160.0),
    (12, 105.0),
    (16, 100.0),
    (24, 90.0),
    (32, 90.0),
    (40, 85.0),
    (52, 100.0),
    (72, 100.0),
];

/// How long, in ms, a read from the disc takes with `cd_speed=max`: the
/// least that a program timing it with a clock of 1 ms sees. Several
/// divide by the time they measured (#1389). It stands for no drive.
pub const MAX_READ_MS: f64 = 1.0;

/// The fastest speed `cd_speed` takes, as 86Box's drives have it.
pub const MAX_RATED: u32 = 72;

/// The fastest a drive up to which spins at a constant linear velocity:
/// the Plextor PX-12TS is 12x CLV, the Sony CDU-701 32x CAV, and drives
/// above 12x read the inside of the disc slower than their speed.
const MAX_CLV: u32 = 12;

/// How fast a drive spins and moves its head: the 40x drive of 2000 that
/// the emulated IDE drive is by default, or one of a rated speed
/// (`rated`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drive {
    /// Its speed as a multiple of 1x: everywhere on the disc at constant
    /// linear velocity, at the outer edge at constant angular velocity.
    speed: f64,
    clv: bool,
    /// The seek across the whole program area, in ms (`seek_ms`).
    full_stroke_ms: f64,
}

impl Default for Drive {
    fn default() -> Self {
        Self {
            speed: SPEED,
            clv: false,
            full_stroke_ms: FULL_STROKE_MS,
        }
    }
}

impl Drive {
    /// A drive rated at `speed` (1x to 72x): CLV up to 12x and CAV above,
    /// with a seek across the disc that makes a random access take the
    /// data sheets' time (`ACCESS_MS`).
    pub fn rated(speed: u32) -> Self {
        let speed = speed.clamp(1, MAX_RATED);
        let mut drive = Self {
            speed: speed as f64,
            clv: speed <= MAX_CLV,
            full_stroke_ms: 0.0,
        };
        let half_turn_ms = 500.0 / drive.turns_per_second_at((START_RADIUS + OUTER_RADIUS) / 2.0);
        let third = (1.0f64 / 3.0).sqrt();
        let move_ms = access_ms(speed) - SEEK_SETTLE_MS - half_turn_ms;
        drive.full_stroke_ms = (move_ms / third).max(0.0);
        drive
    }

    /// Turns a second the drive spins the disc at while its head is at
    /// `radius` (m).
    fn turns_per_second_at(&self, radius: f64) -> f64 {
        let radius = if self.clv { radius } else { OUTER_RADIUS };
        self.speed * VELOCITY / (2.0 * std::f64::consts::PI * radius)
    }

    /// Turns a second the drive spins the disc at while its head is at
    /// sector `lba`.
    pub fn turns_per_second(&self, disc: &Geometry, lba: i64) -> f64 {
        self.turns_per_second_at(disc.radius(lba))
    }

    /// How long a seek from radius `from` to radius `to` (m) takes, in
    /// ms: settling on the track, and the move, which grows with the
    /// root of the distance.
    pub fn seek_ms(&self, from: f64, to: f64) -> f64 {
        let stroke = OUTER_RADIUS - START_RADIUS;
        SEEK_SETTLE_MS + self.full_stroke_ms * ((to - from).abs() / stroke).min(1.0).sqrt()
    }

    /// Seconds the drive takes to read on from sector `from` to `to`:
    /// less than none for a `to` before `from`, the time since it passed.
    fn reading(&self, disc: &Geometry, from: i64, to: i64) -> f64 {
        if self.clv {
            (to - from) as f64 / (FRAMES * self.speed)
        } else {
            (disc.turns(to) - disc.turns(from)) / self.turns_per_second(disc, from)
        }
    }

    /// Sectors the drive reads on from sector `from` in `seconds`.
    fn sectors_in(&self, disc: &Geometry, from: i64, seconds: f64) -> f64 {
        if self.clv {
            seconds * FRAMES * self.speed
        } else {
            seconds * self.turns_per_second(disc, from) * disc.sectors_per_turn(from)
        }
    }
}

/// The typical random access time of a drive rated at `speed`, in ms
/// (`ACCESS_MS`).
fn access_ms(speed: u32) -> f64 {
    let at = ACCESS_MS.partition_point(|&(s, _)| s < speed);
    match (at.checked_sub(1).map(|i| ACCESS_MS[i]), ACCESS_MS.get(at)) {
        (_, Some(&(s, ms))) if s == speed => ms,
        (Some((s0, ms0)), Some(&(s1, ms1))) => {
            let f = (speed as f64 / s0 as f64).ln() / (s1 as f64 / s0 as f64).ln();
            ms0 + (ms1 - ms0) * f
        }
        (Some((_, ms)), None) | (None, Some(&(_, ms))) => ms,
        (None, None) => unreachable!(),
    }
}

/// Where the sectors of a disc are.
#[derive(Clone, Copy, Debug)]
pub struct Geometry<'a> {
    velocity: f64,
    pitch: f64,
    start_radius: f64,
    dpm: Option<&'a Dpm>,
}

impl<'a> Geometry<'a> {
    /// A disc mastered at the nominal velocity and pitch, with the DPM
    /// data of its image if it has some.
    pub fn new(dpm: Option<&'a Dpm>) -> Self {
        Self {
            velocity: VELOCITY,
            pitch: PITCH,
            start_radius: START_RADIUS,
            dpm,
        }
    }

    /// The radius of sector `lba`, in m.
    pub fn radius(&self, lba: i64) -> f64 {
        let a = (lba + super::LBA_OFFSET as i64).max(0) as f64;
        let l = self.velocity / FRAMES;
        (self.start_radius * self.start_radius + self.pitch * l * a / std::f64::consts::PI).sqrt()
    }

    /// Turns of the uniform spiral from address 00:00:00 to sector `lba`.
    fn spiral_turns(&self, lba: i64) -> f64 {
        (self.radius(lba) - self.start_radius) / self.pitch
    }

    /// Turns from address 00:00:00 to sector `lba`: by the DPM data where
    /// it has the sector, and the uniform spiral before and after it,
    /// carried on from the data's ends.
    pub fn turns(&self, lba: i64) -> f64 {
        let Some(dpm) = self.dpm else {
            return self.spiral_turns(lba);
        };
        let start = dpm.start as i64;
        let res = dpm.resolution as i64;
        let base = self.spiral_turns(start);
        // The measured angle of sector `start + i * res`, in turns from
        // `start`: entry i - 1 of the data.
        let at = |i: usize| {
            if i == 0 {
                0.0
            } else {
                dpm.angles[i - 1] as f64 / 256.0
            }
        };
        let last = dpm.angles.len();
        if lba <= start {
            return self.spiral_turns(lba);
        }
        let end = start + res * last as i64;
        if lba >= end {
            return base + at(last) + self.spiral_turns(lba) - self.spiral_turns(end);
        }
        let i = ((lba - start) / res) as usize;
        let frac = ((lba - start) % res) as f64 / res as f64;
        base + at(i) + (at(i + 1) - at(i)) * frac
    }

    /// Sectors a turn holds at sector `lba`.
    pub fn sectors_per_turn(&self, lba: i64) -> f64 {
        let l = self.velocity / FRAMES;
        2.0 * std::f64::consts::PI * self.radius(lba) / l
    }
}

/// The fraction of `x` in [0, 1).
fn wrap(x: f64) -> f64 {
    x - x.floor()
}

/// A number in [-1, 1) from the read's sector and time: the same for the
/// same read, different from one read to the next.
fn jitter(lba: i64, now: f64) -> f64 {
    let mut h = (lba as u64) ^ now.to_bits().rotate_left(29) ^ 0x9E37_79B9_7F4A_7C15;
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^= h >> 33;
    (h >> 11) as f64 / (1u64 << 52) as f64 - 1.0
}

/// What the drive last read: the sectors in its buffer, from `start` up
/// to `next`, which it had read at `since` (seconds of emulated time) and
/// read on from as the disc turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    pub start: i64,
    pub next: i64,
    pub since: f64,
}

crate::state_fields!(Head { start, next, since });

impl Default for Head {
    /// The head at the start of the disc, with nothing in the buffer.
    fn default() -> Self {
        Self {
            start: i64::MAX,
            next: 0,
            since: 0.0,
        }
    }
}

impl Head {
    /// Sectors the drive has read on from `next` by `now`, at most
    /// `READ_AHEAD`: how far reading ahead has taken the head.
    fn ahead(&self, drive: &Drive, disc: &Geometry, now: f64) -> i64 {
        let seconds = (now - self.since).max(0.0);
        (drive.sectors_in(disc, self.next, seconds) as i64).min(READ_AHEAD)
    }

    /// How long, in ms, a SEEK to sector `lba` that starts at `now` takes:
    /// the head moves to the sector's track. The buffer is emptied, and
    /// the drive reads on from the sector once it comes round.
    pub fn seek(&mut self, drive: &Drive, disc: &Geometry, now: f64, lba: i64) -> f64 {
        let rps = drive.turns_per_second(disc, lba);
        let head = self.next + self.ahead(drive, disc, now);
        let seek = drive.seek_ms(disc.radius(head), disc.radius(lba)) / 1000.0;
        let wait = wrap(disc.turns(lba) - rps * (now + seek)) / rps;
        *self = Self {
            start: lba,
            next: lba,
            since: now + seek + wait,
        };
        seek * 1000.0
    }

    /// How long, in ms, a read of `count` sectors from `lba` takes when it
    /// starts at `now` (seconds of emulated time) on the disc `disc`. The
    /// head and the buffer move on to its sectors.
    pub fn read(&mut self, drive: &Drive, disc: &Geometry, now: f64, lba: i64, count: u32) -> f64 {
        let rps = drive.turns_per_second(disc, lba);
        let end = lba + count as i64;
        // The buffer holds the last READ_AHEAD sectors read: reading ahead
        // pushes the oldest out.
        let ahead = self.ahead(drive, disc, now);
        let held = self.start.max(self.next + ahead - READ_AHEAD);
        let (ready, seconds) = if lba >= held && end <= self.next + READ_AHEAD {
            // The buffer has the sectors, or will have them as the disc
            // turns on from `next`: wait for the last one. The sectors
            // before `next` passed the head before `since`, so a read of
            // ones the drive has just read ends when the last of them
            // passed, not when `next - 1` did.
            let ready = self.since + drive.reading(disc, self.next, end);
            (ready, (ready - now).max(0.0))
        } else {
            // Move the head from where reading ahead took it, wait for
            // the sector to come round, and read on.
            let head = self.next + ahead;
            let seek = drive.seek_ms(disc.radius(head), disc.radius(lba)) / 1000.0;
            let target = disc.turns(lba);
            let wait = wrap(target - rps * (now + seek)) / rps;
            let reading = drive.reading(disc, lba, end).max(0.0);
            self.start = lba;
            self.next = lba;
            let ready = now + seek + wait + reading;
            (ready, ready - now)
        };
        if end > self.next {
            self.next = end;
            self.since = ready;
        }
        self.start = self.start.max(self.next - READ_AHEAD);
        seconds * 1000.0 * (1.0 + JITTER * jitter(lba, now))
    }

    /// `read` with `cd_speed=max`: `MAX_READ_MS` for a read that needs
    /// sectors from the disc, however many, and nothing for one of
    /// sectors the drive has, which are those it last read (`Kept` holds
    /// those read before). A read that
    /// carries on from there takes that time too, and with it the drive
    /// reads `READ_AHEAD` sectors on, which then take nothing. So a
    /// program that reads a file's header and then times its next read of
    /// the disc sees some time pass, and one that reads a whole file in
    /// small pieces waits once every `READ_AHEAD` sectors, not once a
    /// piece.
    pub fn read_at_max(&mut self, now: f64, lba: i64, count: u32) -> f64 {
        let end = lba + count as i64;
        if lba >= self.start && end <= self.next {
            return 0.0;
        }
        let goes_on = (self.start..=self.next).contains(&lba);
        *self = Self {
            start: lba.max(end - READ_AHEAD),
            next: if goes_on { end + READ_AHEAD } else { end },
            since: now + MAX_READ_MS / 1000.0,
        };
        MAX_READ_MS
    }

    /// The drive's work ended by `now` (seconds of emulated time) at the
    /// latest: a host that finished a command in no emulated time leaves
    /// the drive reading on from where it is at `now`. Otherwise a run of
    /// such reads would carry the time of each on to the next, and the
    /// drive would fall further behind the machine with each.
    pub fn done_by(&mut self, now: f64) {
        self.since = self.since.min(now);
    }
}

/// How many sectors `Kept` holds: 1.25 MB, so that a file's start is
/// still there after 1 MB of another file, as on Windows 98 SE
/// (`fixtures/probe-cd-read-time`). Windows reads most of
/// 1 MB read in a row again; keeping all of it is the emulator's choice.
const KEPT: i64 = 640;

/// The sectors of files that the built-in Windows read last from a disc
/// with `cd_speed=max`, which take no time to read again: Windows' CD
/// file system keeps what single reads gave in memory. DOS without a
/// disk cache reads it again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    /// Runs of sectors, from the first up to the second, oldest first.
    runs: Vec<(i64, i64)>,
}

crate::state_fields!(Kept { runs });

impl Kept {
    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    /// Whether all of the `count` sectors from `lba` are kept.
    pub fn has(&self, lba: i64, count: u32) -> bool {
        let end = lba + count as i64;
        let mut at = lba;
        while at < end {
            let run = self.runs.iter().rev().find(|run| (run.0..run.1).contains(&at));
            let Some(run) = run else {
                return false;
            };
            at = run.1;
        }
        true
    }

    /// Keep the `count` sectors from `lba`, and let go of the oldest ones
    /// over `KEPT`.
    pub fn add(&mut self, lba: i64, count: u32) {
        let end = lba + count as i64;
        match self.runs.last_mut() {
            Some(last) if last.1 == lba => last.1 = end,
            _ => self.runs.push((lba, end)),
        }
        let mut over = self.runs.iter().map(|run| run.1 - run.0).sum::<i64>() - KEPT;
        while over > 0 {
            let first = &mut self.runs[0];
            let gone = over.min(first.1 - first.0);
            first.0 += gone;
            over -= gone;
            if first.0 == first.1 {
                self.runs.remove(0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sectors_read_last_are_kept() {
        let mut kept = Kept::default();
        kept.add(100, 2);
        kept.add(102, 2);
        kept.add(9000, 5);
        assert!(kept.has(101, 3) && kept.has(9000, 5));
        assert!(!kept.has(99, 2) && !kept.has(103, 2));
        // 640 sectors in all: the oldest go first.
        kept.add(20_000, 633);
        assert!(!kept.has(100, 2) && kept.has(102, 2) && kept.has(9000, 5));
        kept.add(50_000, 10_000);
        assert!(!kept.has(9000, 1) && !kept.has(50_000, 1) && kept.has(59_360, 640));
    }

    #[test]
    fn small_reads_at_max_wait_once_for_what_the_drive_reads_ahead() {
        let mut head = Head::default();
        let mut read = |lba, count| head.read_at_max(0.0, lba, count);
        // 651 sectors in a row, one at a time: the first, the second and
        // one in each 65 after it wait for the disc, not every one.
        let total: f64 = (0..651).map(|i| read(1000 + i, 1)).sum();
        assert_eq!(total, 11.0 * MAX_READ_MS);
        // The last sector again is in the drive, and one elsewhere isn't.
        assert_eq!(read(1650, 1), 0.0);
        assert_eq!(read(100_000, 1), MAX_READ_MS);
        // A long read takes no more, and pushes its start out of the
        // drive.
        assert_eq!(read(5000, 10_000), MAX_READ_MS);
        assert_eq!(read(5000, 1), MAX_READ_MS);
    }

    #[test]
    fn the_spiral_holds_9_to_22_sectors_a_turn() {
        let disc = Geometry::new(None);
        let inner = disc.sectors_per_turn(-150);
        assert!((inner - 9.06).abs() < 0.01, "{inner}");
        // 74 minutes of spiral at 1.3 m/s and 1.6 um reach 59.7 mm.
        let end = 74 * 60 * 75 - 150;
        let outer = disc.radius(end);
        assert!((outer - 0.0597).abs() < 0.0001, "{outer}");
        let spt = disc.sectors_per_turn(end);
        assert!((spt - 21.64).abs() < 0.01, "{spt}");
    }

    #[test]
    fn a_turn_of_sectors_is_a_turn_of_the_spiral() {
        let disc = Geometry::new(None);
        for lba in [0, 50_000, 200_000] {
            let spt = disc.sectors_per_turn(lba);
            let turned = disc.turns(lba + spt.round() as i64) - disc.turns(lba);
            assert!((turned - 1.0).abs() < 0.06, "{lba}: {turned}");
        }
    }

    #[test]
    fn a_40x_drive_spins_at_about_8600_rpm() {
        let rpm = Drive::default().turns_per_second(&Geometry::new(None), 0) * 60.0;
        assert!((rpm - 8562.0).abs() < 10.0, "{rpm}");
    }

    #[test]
    fn a_rated_drive_up_to_12x_reads_75_sectors_a_second_per_x_everywhere() {
        let disc = Geometry::new(None);
        for speed in [1, 2, 4, 8, 12] {
            let drive = Drive::rated(speed);
            assert!(drive.clv, "{speed}");
            for lba in [0, 150_000, 300_000] {
                let s = drive.reading(&disc, lba, lba + 750);
                let want = 10.0 / speed as f64;
                assert!((s - want).abs() < 1e-9, "{speed}x at {lba}: {s}");
            }
        }
        // The Apple CD-300 spins at 230 to 530 rpm at 1x.
        let one = Drive::rated(1);
        let inner = one.turns_per_second(&disc, -150) * 60.0;
        let outer = one.turns_per_second_at(OUTER_RADIUS) * 60.0;
        assert!((inner - 497.0).abs() < 5.0 && (outer - 214.0).abs() < 5.0, "{inner} {outer}");
    }

    #[test]
    fn a_rated_drive_above_12x_reaches_its_speed_at_the_outer_edge() {
        let disc = Geometry::new(None);
        let drive = Drive::rated(32);
        assert!(!drive.clv);
        // Sony's CDU-701 reads at 14x to 32x, at 7000 rpm.
        let rpm = drive.turns_per_second(&disc, 0) * 60.0;
        assert!((rpm - 6850.0).abs() < 50.0, "{rpm}");
        let x = |lba: i64| drive.sectors_in(&disc, lba, 1.0) / FRAMES;
        assert!((x(-150) - 13.8).abs() < 0.2, "{}", x(-150));
        assert!(x(330_000) > 30.0, "{}", x(330_000));
    }

    #[test]
    fn a_rated_drive_s_random_access_takes_its_data_sheet_s_time() {
        let mid = (START_RADIUS + OUTER_RADIUS) / 2.0;
        let third = (OUTER_RADIUS - START_RADIUS) / 3.0;
        for &(speed, ms) in &ACCESS_MS {
            let drive = Drive::rated(speed);
            let half_turn = 500.0 / drive.turns_per_second_at(mid);
            let access = drive.seek_ms(mid, mid + third) + half_turn;
            assert!((access - ms).abs() < 0.01, "{speed}x: {access}");
        }
        // The 1x curve's full stroke comes out at the 450 ms that the
        // Mitsumi CRMC-FX001's specification gives (quoted in alt.cd-rom,
        // September 1993).
        let full = Drive::rated(1).seek_ms(START_RADIUS, OUTER_RADIUS);
        assert!((full - 450.0).abs() < 10.0, "{full}");
    }

    #[test]
    fn every_speed_has_an_access_time_between_its_neighbours() {
        for speed in 1..MAX_RATED {
            let (a, b) = (access_ms(speed), access_ms(speed + 1));
            assert!(a > 0.0 && b > 0.0, "{speed}");
            let i = ACCESS_MS.partition_point(|&(s, _)| s <= speed);
            if i > 0 && i < ACCESS_MS.len() {
                let (lo, hi) = (ACCESS_MS[i - 1].1, ACCESS_MS[i].1);
                assert!(a >= lo.min(hi) - 1e-9 && a <= lo.max(hi) + 1e-9, "{speed}: {a}");
            }
        }
        assert!((access_ms(2) - 295.0).abs() < 1e-9);
        assert_eq!(Drive::rated(0), Drive::rated(1));
        assert_eq!(Drive::rated(99), Drive::rated(72));
    }

    #[test]
    fn seeks_take_longer_the_further_they_go() {
        let short = Drive::default().seek_ms(0.030, 0.0301);
        let half = Drive::default().seek_ms(0.030, 0.0465);
        let full = Drive::default().seek_ms(0.025, 0.058);
        assert!(short < 8.0, "{short}");
        assert!(short < half && half < full, "{short} {half} {full}");
        assert!((full - 121.0).abs() < 0.01, "{full}");
    }

    /// The time of a read without the jitter.
    fn exact(head: &mut Head, disc: &Geometry, now: f64, lba: i64, count: u32) -> f64 {
        let ms = head.read(&Drive::default(), disc, now, lba, count);
        ms / (1.0 + JITTER * jitter(lba, now))
    }

    #[test]
    fn the_sectors_after_a_read_come_from_the_buffer() {
        let disc = Geometry::new(None);
        let rps = Drive::default().turns_per_second(&Geometry::new(None), 0);
        let mut head = Head::default();
        let first = exact(&mut head, &disc, 0.5, 1000, 1);
        // Straight after: the next 16 come as the disc turns.
        let then = 0.5 + first / 1000.0;
        let next = exact(&mut head, &disc, then, 1001, 16);
        let turning = (disc.turns(1017) - disc.turns(1001)) / rps * 1000.0;
        let early = (then - head_ready(first, 0.5)) * 1000.0;
        assert!((next - (turning - early)).abs() < 1e-6, "{next} {turning}");
        // A second later the drive has read them all ahead: 16 more are
        // there at once.
        let later = exact(&mut head, &disc, then + 1.0, 1017, 16);
        assert!(later.abs() < 1e-9, "{later}");
    }

    #[test]
    fn reading_ahead_pushes_the_oldest_sectors_out_of_the_buffer() {
        let disc = Geometry::new(None);
        let mut head = Head::default();
        exact(&mut head, &disc, 0.5, 1000, 16);
        // A second later the drive has read 64 sectors on from 1016, which
        // is all the buffer holds: 1016 is still there, 1015 is gone.
        let kept = exact(&mut head, &disc, 1.5, 1016, 1);
        assert!(kept.abs() < 1e-9, "{kept}");
        let mut head = Head::default();
        exact(&mut head, &disc, 0.5, 1000, 16);
        let gone = exact(&mut head, &disc, 1.5, 1015, 1);
        assert!(gone > SEEK_SETTLE_MS, "{gone}");
    }

    #[test]
    fn a_seek_moves_the_head_and_the_read_after_it_waits_for_its_sector() {
        let disc = Geometry::new(None);
        let rps = Drive::default().turns_per_second(&Geometry::new(None), 0);
        let mut head = Head::default();
        exact(&mut head, &disc, 1.0, 1000, 1);
        let near = { head }.seek(&Drive::default(), &disc, 1.01, 1100);
        let far = head.seek(&Drive::default(), &disc, 1.01, 300_000);
        assert!(near < far && far > 100.0, "{near} {far}");
        // The read waits for the sector to come round after the seek.
        let now = 1.01 + far / 1000.0;
        let ms = exact(&mut head, &disc, now, 300_000, 1);
        let wait = wrap(disc.turns(300_000) - rps * now) / rps * 1000.0;
        let read = (disc.turns(300_001) - disc.turns(300_000)) / rps * 1000.0;
        assert!((ms - (wait + read)).abs() < 1e-6, "{ms} {wait}");
    }

    /// When the first read of a test had its sector: when it ended.
    fn head_ready(ms: f64, now: f64) -> f64 {
        now + ms / 1000.0
    }

    #[test]
    fn a_skip_past_the_buffer_waits_for_its_sector_to_come_round() {
        let disc = Geometry::new(None);
        let rps = Drive::default().turns_per_second(&Geometry::new(None), 0);
        let mut head = Head::default();
        let first = exact(&mut head, &disc, 1.0, 10_000, 1);
        let now = 1.0 + first / 1000.0;
        let ms = exact(&mut head, &disc, now, 10_200, 1);
        // The head read ahead a little while the first sector was sent.
        let ahead = (now - head_ready(first, 1.0)) * rps * disc.sectors_per_turn(10_001);
        let from = disc.radius(10_001 + ahead as i64);
        let seek = Drive::default().seek_ms(from, disc.radius(10_200));
        let wait = wrap(disc.turns(10_200) - rps * (now + seek / 1000.0)) / rps * 1000.0;
        let read = (disc.turns(10_201) - disc.turns(10_200)) / rps * 1000.0;
        assert!((ms - (seek + wait + read)).abs() < 1e-6, "{ms}");
        assert!(ms > seek && ms < seek + 1000.0 / rps + read);
    }

    #[test]
    fn where_a_skip_lands_on_the_disc_sets_its_time() {
        // Reads of sector n + 100 straight after sector n: the time each
        // takes follows where its sector is round the disc from where the
        // head lands, so it varies along the disc by up to a turn.
        let disc = Geometry::new(None);
        let turn = 1000.0 / Drive::default().turns_per_second(&Geometry::new(None), 0);
        let times: Vec<f64> = (0..40)
            .map(|i| {
                let mut head = Head::default();
                let n = 20_000 + i * 337;
                let first = exact(&mut head, &disc, 3.0, n, 1);
                exact(&mut head, &disc, 3.0 + first / 1000.0, n + 100, 1)
            })
            .collect();
        let (lo, hi) = times
            .iter()
            .fold((f64::MAX, 0.0f64), |(lo, hi), &t| (lo.min(t), hi.max(t)));
        assert!(hi - lo > turn / 2.0 && hi - lo < turn, "{lo} {hi} {turn}");
    }

    #[test]
    fn a_read_of_sectors_just_read_waits_for_none_after_them() {
        // 16 sectors, then the first of them again a millisecond before
        // the last has passed the head: the first passed long before.
        let disc = Geometry::new(None);
        let mut head = Head::default();
        let first = exact(&mut head, &disc, 1.0, 1000, 16);
        let now = 1.0 + first / 1000.0 - 0.001;
        let again = exact(&mut head, &disc, now, 1000, 1);
        assert!(again.abs() < 1e-9, "{again}");
    }

    #[test]
    fn reads_done_by_a_time_leave_the_drive_reading_on_from_it() {
        // Reads a host finished in no time, one after another at the same
        // moment: each takes the time of its own sectors, not that of the
        // ones before it as well.
        let disc = Geometry::new(None);
        let mut head = Head::default();
        exact(&mut head, &disc, 1.0, 1000, 1);
        head.done_by(1.0);
        let one = exact(&mut head, &disc, 1.0, 1001, 16);
        head.done_by(1.0);
        let two = exact(&mut head, &disc, 1.0, 1017, 16);
        assert!(two > one * 0.9 && two < one * 1.01, "{one} {two}");
    }

    #[test]
    fn a_read_takes_the_same_time_for_the_same_sector_and_time() {
        let disc = Geometry::new(None);
        let mut a = Head::default();
        let mut b = Head::default();
        let drive = Drive::default();
        assert_eq!(
            a.read(&drive, &disc, 2.0, 5000, 1),
            b.read(&drive, &disc, 2.0, 5000, 1)
        );
        // And varies by at most JITTER from one read to the next.
        let ratios: Vec<f64> = (0..50)
            .map(|i| {
                let now = 2.0 + i as f64 / 1000.0;
                let ms = Head::default().read(&Drive::default(), &disc, now, 5000, 1);
                ms / exact(&mut Head::default(), &disc, now, 5000, 1)
            })
            .collect();
        assert!(ratios.iter().all(|r| (r - 1.0).abs() <= JITTER + 1e-9));
        assert!(ratios.iter().any(|r| (r - 1.0).abs() > JITTER / 4.0));
    }

    #[test]
    fn dpm_data_says_where_its_sectors_are() {
        // Every 100th sector from 1000, a turn and a half apart each.
        let dpm = Dpm {
            start: 1000,
            resolution: 100,
            angles: vec![384, 768, 1152],
        };
        let disc = Geometry::new(Some(&dpm));
        let plain = Geometry::new(None);
        let base = plain.turns(1000);
        assert_eq!(disc.turns(500), plain.turns(500));
        assert!((disc.turns(1100) - (base + 1.5)).abs() < 1e-9);
        assert!((disc.turns(1150) - (base + 2.25)).abs() < 1e-9);
        assert!((disc.turns(1300) - (base + 4.5)).abs() < 1e-9);
        // After the data the spiral goes on from its last sector.
        let after = disc.turns(1400) - disc.turns(1300);
        assert!((after - (plain.turns(1400) - plain.turns(1300))).abs() < 1e-9);
    }
}
