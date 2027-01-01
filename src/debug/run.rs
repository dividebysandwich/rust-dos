//! Per-frame hooks: execution batches, breakpoints, pauses and stats.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::journal::{Kind, OpState};
use super::status::at_idle_prompt;
use super::trace::TraceEntry;
use super::{Answer, BreakpointHit, DebugHub, PauseReason, Reply, Spot, heat, journal};
use crate::cpu::{Cpu, CpuFlags, CpuState, Seg};
use crate::exec::{ExecHook, PageOffsets};
use crate::video;

/// `x` as a JSON number, to one `places`th.
fn round(x: f32, places: f64) -> f64 {
    (x as f64 * places).round() / places
}

/// A time in ms, to the hundredth.
fn millis(time: Duration) -> f64 {
    (time.as_secs_f64() * 1e5).round() / 100.0
}

/// What plays the sound: the name to read before trusting a measurement.
pub(super) fn audio_driver(cpu: &Cpu) -> Option<String> {
    cpu.bus
        .audio_device
        .as_ref()
        .map(|device| device.name().to_string())
}

/// `/api/underruns`: `hostframes` says what the numbers are.
pub(super) fn underruns_json(cpu: &Cpu) -> Value {
    let queue_ms = |frames| (rust_dos::audio::AudioBuffer::millis(frames) * 100.0).round() / 100.0;
    let host = &cpu.bus.host_frames;
    let log: Vec<Value> = host
        .underruns()
        .map(|u| {
            json!({
                "event": u.event,
                "at_ms": millis(u.at),
                "gap_ms": millis(u.gap),
                "split_ms": {
                    "cpu": millis(u.split.cpu),
                    "video": millis(u.split.video),
                    "present": millis(u.split.present),
                    "wait": millis(u.split.wait),
                    "other": millis(u.split.other),
                },
                "queued_before_ms": u.queued_before.map(queue_ms),
                "queued_after_ms": u.queued_after.map(queue_ms),
                "target_ms": queue_ms(u.target),
                "speed": round(u.speed, 100.0),
                "gap_speed": u.gap_speed.map(|speed| round(speed, 100.0)),
                "cycles_per_ms": u.cycles_per_ms,
                "dry_checks": u.dry_checks,
                "stretch_ms": millis(u.stretch),
            })
        })
        .collect();
    let look_wait = cpu.bus.audio_feed.looks.longest_wait();
    json!({
        "audio_driver": audio_driver(cpu),
        "events": host.underrun_events(),
        "dry_checks": cpu.bus.audio_underruns,
        // The pumps that dropped sound that came too late for the queue,
        // after a slow frame, and how much they dropped.
        "drops": host.drops().0,
        "dropped_ms": queue_ms(host.drops().1 as usize),
        // The batches `soundguard` slowed down for their sound to come in
        // time, and the emulated time the program lost to it.
        "held_batches": cpu.bus.audio_feed.held.batches,
        "held_ms": cpu.bus.audio_feed.held.time.as_millis() as u64,
        // The longest a look at the sound inside a frame waited after it
        // was due (`soundwatch`), and how late the helper thread asked for
        // one at most.
        "look_wait_ms": look_wait.time.as_secs_f64() * 1000.0,
        "look_wait_emulated_ns": look_wait.emulated_ns,
        "look_late_ms": cpu.bus.audio_feed.looks.helper_late().as_secs_f64() * 1000.0,
        // What the queue keeps on top of its target since the host ran it
        // dry (`audio::Feed`); each record's `target_ms` includes it.
        "queue_growth_ms": queue_ms(cpu.bus.audio_feed.extra_frames()),
        "log": log,
    })
}

/// `/api/frames`: the host's frames after the first `after`, from one start
/// of the frame loop to the next, as far back as `FRAME_WINDOW` goes.
/// `count` is the frames so far, the `after` that asks for the ones after
/// these; `first` is the number of the first given, more than `after` where
/// the ring dropped some. `ms` is each one's wall time and `end_ms` the
/// emulated time at its end.
pub(super) fn frames_json(cpu: &Cpu, after: u64) -> Value {
    let host = &cpu.bus.host_frames;
    let (first, frames) = host.since(after);
    let ms: Vec<f64> = frames.iter().map(|&(wall, _)| millis(wall)).collect();
    let end_ms: Vec<f64> = frames
        .iter()
        .map(|&(_, end)| (end as f64 / 1e4).round() / 100.0)
        .collect();
    json!({
        "count": host.frame_count(),
        "first": first,
        "ms": ms,
        "end_ms": end_ms,
    })
}

impl DebugHub {
    // ----- per-frame hooks ------------------------------------------------

    /// Drain pending requests and feed queued input. Call once per frame,
    /// before the execution batch.
    pub fn poll(&mut self, cpu: &mut Cpu) {
        // (A profile from `--profile` runs without the server.)
        self.profile_poll(cpu);
        // A call back that returned in the last batch, before any request
        // sees its stop.
        self.settle_call_return(cpu);
        let Some(rx) = self.rx.take() else {
            // `--input-script` plays without the server too, at the host's
            // frames unless deterministic mode feeds it (`feed_input`). It
            // waits while the settings window is open.
            if self.deterministic.is_none() && !self.divert {
                self.process_input(cpu);
            }
            return;
        };
        // A save state or speed request is carried out by the front end
        // after this, before any request behind it, so that requests take
        // effect in the order they came: those behind it wait a frame. After
        // a quit nothing more is carried out. The request that ended the
        // front end's wait for one (`wait_for_request`) came first.
        while self.state_requests.is_empty() && self.speed_requests.is_empty() && self.quit.is_none() {
            let Some(req) = self.woken.take().or_else(|| rx.try_recv().ok()) else { break };
            self.handle(cpu, req);
        }
        self.rx = Some(rx);
        self.update_heat(cpu);
        self.end_stopped_capture();

        // Deterministic mode delivers the machine's input at its ticks
        // (`feed_input`); the settings window's goes as it comes.
        if self.deterministic.is_none() || self.divert {
            self.process_input(cpu);
        }
        self.check_run(cpu);

        let mode = (cpu.bus.video_mode, video::frame_size(&cpu.bus));
        if self.last_mode != Some(mode) {
            let (w, h) = cpu.bus.video_mode.dimensions();
            self.emit(json!({
                "type": "video_mode",
                "mode": cpu.bus.video_mode as u8,
                "name": format!("{:?}", cpu.bus.video_mode),
                "width": w, "height": h,
                "frame": {"width": mode.1.0, "height": mode.1.1},
            }));
            self.last_mode = Some(mode);
        }
    }

    /// Wait up to `timeout` for the server's next request, which the next
    /// `poll` takes first. An unpaced run's frame of a paused machine waits
    /// here (`Pacer::wait_for_next_frame`), so that a script's request is
    /// taken at once, and the front end sleeps rather than spins while
    /// none comes. With a request already in hand it returns at once;
    /// without a server, or once it has gone, it sleeps for `timeout`.
    pub fn wait_for_request(&mut self, timeout: Duration) {
        if self.woken.is_some() {
            return;
        }
        let start = Instant::now();
        match self.rx.as_ref().map(|rx| rx.recv_timeout(timeout)) {
            Some(Ok(req)) => self.woken = Some(req),
            Some(Err(mpsc::RecvTimeoutError::Timeout)) => {}
            None | Some(Err(mpsc::RecvTimeoutError::Disconnected)) => {
                std::thread::sleep(timeout.saturating_sub(start.elapsed()))
            }
        }
    }

    /// Prepare for an execution batch. Returns true when the per-instruction
    /// hook (`before_exec`) must run.
    #[inline]
    pub fn begin_batch(&mut self, cpu: &Cpu) -> bool {
        let streaming = self.shared.as_ref().is_some_and(|s| s.trace.receiver_count() > 0);
        self.tracing_now = self.trace_enabled || streaming;
        if self.tracing_now {
            self.batch_t_us = cpu.bus.start_time.elapsed().as_micros() as u64;
        }
        // A `run`'s line waits behind the batch lines. The programs they
        // start may have run without the hook, which counts the starts
        // before the line from here. (Unless the shell took the line at
        // the end of the last batch.)
        self.note_run_line(cpu);
        if self.run_wait.as_ref().is_some_and(|r| r.before.is_none()) && !self.break_program_start && !self.start_once {
            self.seen_starts = cpu.programs.started;
        }
        // Breakpoints and watchpoints are set between batches.
        let lin_kept = self.kept_spots().any(|s| matches!(s, Spot::Lin { .. }));
        self.lin_kept = lin_kept;
        if self.lin_kept || self.breakpoints.iter().any(|s| matches!(s, Spot::Process { .. })) {
            self.drop_ended_spots(cpu);
        } else {
            self.process_lins.clear();
        }
        self.stops_armed = self.temp_breakpoint.is_some()
            || !self.breakpoints.is_empty()
            || self.overrides.active();
        // The hook may not see the machine go on from there.
        if !self.stops_armed {
            self.resumed.clear();
            self.went_on = None;
        }
        let watching = self.tracing_now
            || self.step_budget.is_some()
            || self.break_exceptions != 0
            || self.break_mode_switch
            || !self.watchpoints.is_empty()
            || self.break_program_start
            || self.break_program_exit
            || self.start_once
            || self.start_breakpoint.is_some()
            // Deterministic mode looks at this before each millisecond
            // (`run_deterministic`), so that the hook's runs don't depend
            // on where the host's frames end.
            || (self.deterministic.is_none() && self.wants_address())
            || self.capture.as_ref().is_some_and(|c| c.active())
            || self.coverage.enabled
            // A `run`'s line waits: the hook runs while the shell's code
            // does, which is where the shell takes batch lines, and a batch
            // run without it ends before the shell takes any while the line
            // waits (`StopReason::Hook`). The programs the lines before it
            // start run without the hook.
            || (cpu.batch.marked_line_waits() && cpu.in_shell_code());
        // With only breakpoints, the run-to target and overrides set, the
        // recompiler goes on and leaves the instructions at their offsets
        // to the hook (`stop_offsets`). All else needs every instruction,
        // on the interpreter, as do the return of a call back, a `run`
        // until its program starts and a wait for an address.
        self.every_instruction = watching || self.overrides.calling() || self.run_wait.is_some();
        self.stop_offsets = PageOffsets::NONE;
        let stops = self.breakpoints.iter().copied();
        for spot in stops
            .chain(self.temp_breakpoint)
            .chain(self.overrides.spots())
        {
            self.stop_offsets.insert(spot.page_offset());
        }
        watching || self.stops_armed
    }

    /// Whether a process ended, or the built-in Windows's session did,
    /// while spots are kept by linear address: those in its address space
    /// go before another process can be given its page tables.
    #[inline]
    fn lin_spots_ended(&self, cpu: &Cpu) -> bool {
        self.lin_kept
            && (cpu.programs.processes_ended != self.seen_processes_ended
                || !rust_dos::win32::has_memory(cpu))
    }

    /// Whether the hook has nothing to do at the instruction at `phys_ip`:
    /// only stops are set, and none has its offset in a page. The counts
    /// the hook compares go stale meanwhile, as they do in a batch without
    /// it; what starts to watch one takes it afresh.
    #[inline]
    fn passes_by(&self, cpu: &Cpu, phys_ip: usize) -> bool {
        !self.stop_offsets.has(phys_ip) && !self.per_instruction() && !self.lin_spots_ended(cpu)
    }

    /// Per-instruction hook, called just before an instruction at `phys_ip`
    /// executes. Returns true if execution must stop (the hub is now paused).
    fn check_before_exec(&mut self, cpu: &Cpu, phys_ip: usize, ram: &[u8]) -> bool {
        if self.lin_spots_ended(cpu) {
            self.drop_ended_spots(cpu);
        }
        // An input script waits for this address.
        if let Some(w) = &mut self.wait_address {
            w.check(cpu);
        }
        // Memory the last instruction (or an interrupt handler of the
        // emulator's) changed.
        for w in &mut self.watchpoints {
            let now = w.read(cpu);
            if now != w.value {
                self.watch_hit = Some((w.spot, w.len, w.value, now));
                w.value = now;
                self.enter_pause(PauseReason::Watchpoint);
                return true;
            }
        }
        if cpu.exceptions != self.seen_exceptions {
            self.seen_exceptions = cpu.exceptions;
            let hit = cpu.exception_log.back().is_some_and(|e| e.vector < 32 && self.break_exceptions & (1 << e.vector) != 0);
            if hit {
                self.enter_pause(PauseReason::Exception);
                return true;
            }
        }
        if cpu.mode_switches != self.seen_mode_switches {
            self.seen_mode_switches = cpu.mode_switches;
            if self.break_mode_switch {
                self.enter_pause(PauseReason::ModeSwitch);
                return true;
            }
        }
        if cpu.programs.ended != self.seen_ends {
            self.seen_ends = cpu.programs.ended;
            if self.break_program_exit {
                self.enter_pause(PauseReason::ProgramExit);
                return true;
            }
        }
        // Before the start the run's line made, which no instruction
        // separates from it.
        self.note_run_line(cpu);
        // A program just started: run to its entry point, through any
        // interrupt that comes first.
        if cpu.programs.started != self.seen_starts {
            self.seen_starts = cpu.programs.started;
            // This start uses up `run`'s one stop, even when every start
            // stops anyway.
            let once = std::mem::take(&mut self.start_once);
            if self.break_program_start || once {
                self.start_breakpoint = Some(cpu.programs.entry);
            }
        }
        if self.start_breakpoint == Some(phys_ip) {
            self.start_breakpoint = None;
            self.enter_pause(PauseReason::ProgramStart);
            return true;
        }
        if self.went_on.is_some() {
            self.after_going_on(cpu);
        }
        let resumed = !self.resumed.is_empty() && self.goes_on(cpu);
        if self.stops_armed && self.check_stops(cpu, phys_ip, resumed) {
            return true;
        }

        if let Some(n) = self.step_budget {
            if n == 0 {
                self.step_budget = None;
                self.enter_pause(PauseReason::Step);
                return true;
            }
            self.step_budget = Some(n - 1);
        }

        // After every stop: an instruction the machine stops at is
        // recorded once, as it goes on.
        if let Some(capture) = self.capture.as_deref_mut()
            && capture.active()
        {
            capture.before_exec(cpu);
        }

        if self.coverage.records(cpu.cr3) {
            let cs = cpu.seg_cache(crate::cpu::Seg::CS);
            let code32 = cs.attr & crate::cpu::ATTR_DB != 0;
            self.coverage.record(cs.base.wrapping_add(cpu.eip()), || {
                let (bytes, len) = instruction_bytes(cpu, phys_ip, ram);
                super::trace::instruction_len(&bytes[..len], code32, cpu.pm())
            });
        }

        if self.tracing_now {
            let (bytes, len) = instruction_bytes(cpu, phys_ip, ram);
            self.trace.push(TraceEntry {
                t_us: self.batch_t_us,
                icount: cpu.executed,
                cs: cpu.cs(),
                eip: cpu.eip(),
                gpr: [
                    cpu.eax(),
                    cpu.ecx(),
                    cpu.edx(),
                    cpu.ebx(),
                    cpu.esp(),
                    cpu.ebp(),
                    cpu.esi(),
                    cpu.edi(),
                ],
                ds: cpu.ds(),
                es: cpu.es(),
                ss: cpu.ss(),
                fs: cpu.fs(),
                gs: cpu.gs(),
                eflags: cpu.get_cpu_flags().bits(),
                code32: cpu.seg_cache(crate::cpu::Seg::CS).attr & crate::cpu::ATTR_DB != 0,
                pm: cpu.pm(),
                bytes,
                len: len as u8,
            });
            if self.trace_until.is_some_and(|n| self.trace.total() >= n) {
                self.trace_until = None;
                self.trace_enabled = false;
                self.tracing_now = self.shared.as_ref().is_some_and(|s| s.trace.receiver_count() > 0);
            }
        }
        false
    }

    /// The stops the hook looks for while `stops_armed`: a call back's
    /// return, then an override, whose stop is the one a breakpoint at its
    /// entry would make, then the breakpoints and the run-to target.
    /// With `resumed` the machine goes on from this instruction, and only
    /// the return counts. Returns true if the machine stopped.
    fn check_stops(&mut self, cpu: &Cpu, phys_ip: usize, resumed: bool) -> bool {
        if self.overrides.active() && self.call_returned(cpu) {
            self.enter_pause(PauseReason::CallReturn);
            return true;
        }
        // Nearly every instruction ends here: the lookups below hash.
        if resumed || !self.stop_offsets.has(phys_ip) {
            return false;
        }
        if self.overrides.active() && self.override_fires(cpu, phys_ip) {
            self.enter_pause(PauseReason::Override);
            return true;
        }
        if self.temp_breakpoint.is_some() || !self.breakpoints.is_empty() {
            // The instruction's physical address, and where pages move
            // its linear one: a breakpoint on such a page is kept by that
            // (`Spot::Lin`), and hits wherever the page is by now.
            let here = [
                Spot::running(cpu),
                Some(Spot::Phys(phys_ip)),
                self.running_process_spot(cpu),
            ];
            let here = || here.into_iter().flatten();
            let user = here().find(|s| self.breakpoints.contains(s));
            let target = here().find(|s| self.temp_breakpoint == Some(*s));
            if user.is_some() || target.is_some() {
                if target.is_some() {
                    self.temp_breakpoint = None;
                }
                let once = user.is_some_and(|s| self.once.remove(&s));
                if let Some(spot) = user.filter(|_| once) {
                    self.breakpoints.remove(&spot);
                }
                self.breakpoint_hit = Some(BreakpointHit { user, once, target });
                self.enter_pause(PauseReason::Breakpoint);
                return true;
            }
        }
        false
    }

    /// Where the breakpoints, the run-to target and the watchpoints are.
    fn kept_spots(&self) -> impl Iterator<Item = Spot> + '_ {
        let watched = self.watchpoints.iter().map(|w| w.spot);
        self.breakpoints
            .iter()
            .copied()
            .chain(self.temp_breakpoint)
            .chain(watched)
            .chain(self.overrides.spots())
    }

    /// Drop the breakpoints, the run-to target and the watchpoints kept by
    /// linear address in an address space whose process has ended, and
    /// journal the breakpoints and watchpoints with `process_ended`. A
    /// process that starts later can be given the same page tables and
    /// put other code and data at those addresses, as the same program
    /// started again does; a debugger on Windows forgets a process's
    /// breakpoints when it ends too. A save state's load runs this as
    /// well: the loaded machine has the processes of the moment it was
    /// saved, so a spot in an address space none of them has goes the
    /// same way, and the others stay, as physical ones do.
    ///
    /// A breakpoint of a process of a booted Windows 9x goes when the
    /// process list no longer has its process, while KERNEL32 is found.
    pub(super) fn drop_ended_spots(&mut self, cpu: &Cpu) {
        self.seen_processes_ended = cpu.programs.processes_ended;
        let has_process = self.breakpoints.iter().any(|s| matches!(s, Spot::Process { .. }));
        let live = if has_process { self.win9x_live(cpu) } else { None };
        let process_ended = |s: &Spot| match (*s, &live) {
            (Spot::Process { id, pdb, .. }, Some(live)) => !live.contains(&(pdb, id)),
            _ => false,
        };
        let ended: Vec<Spot> = self
            .breakpoints
            .iter()
            .copied()
            .filter(|s| s.ended(cpu) || process_ended(s))
            .collect();
        for spot in ended {
            self.breakpoints.remove(&spot);
            self.once.remove(&spot);
            let fields = json!({"addr": spot.name(), "process_ended": true});
            self.record(cpu, Kind::BreakpointRemoved, fields);
        }
        if self.temp_breakpoint.is_some_and(|s| s.ended(cpu)) {
            self.temp_breakpoint = None;
        }
        let (ended, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.watchpoints)
            .into_iter()
            .partition(|w| w.spot.ended(cpu));
        self.watchpoints = kept;
        for w in ended {
            let fields = json!({"addr": w.spot.name(), "process_ended": true});
            self.record(cpu, Kind::WatchpointRemoved, fields);
        }
        self.drop_ended_overrides(cpu);
        let lin_kept = self.kept_spots().any(|s| matches!(s, Spot::Lin { .. }));
        self.lin_kept = lin_kept;
        self.process_lins = self
            .breakpoints
            .iter()
            .filter_map(|s| match *s {
                Spot::Process { lin, .. } => Some(lin),
                _ => None,
            })
            .collect();
    }

    /// Call after the execution batch: delivers pause notifications and
    /// streams new trace entries.
    pub fn end_batch(&mut self, cpu: &Cpu) {
        // A process that ended at the batch's last instruction, before
        // its stop lists what is kept.
        if self.lin_kept {
            self.drop_ended_spots(cpu);
        }
        // Programs that started or ended in the batch, then its stop.
        if self.shared.is_some() {
            self.tell_programs(cpu);
        }
        // A call back's return is told once its ESP is back, at the next
        // poll (`settle_call_return`).
        if self.pause_hit != Some(PauseReason::CallReturn) {
            self.flush_stop(cpu);
        }

        if let Some(shared) = &self.shared {
            if shared.trace.receiver_count() > 0 {
                let (entries, dropped) = self.trace.since(self.trace_stream_cursor, self.trace_stream_max);
                self.trace_stream_cursor = self.trace.total();
                if !entries.is_empty() || dropped > 0 {
                    let msg = json!({
                        "type": "trace",
                        "dropped": dropped,
                        "entries": entries.iter().map(|e| e.to_json()).collect::<Vec<_>>(),
                    });
                    let _ = shared.trace.send(Arc::from(msg.to_string()));
                }
            } else {
                self.trace_stream_cursor = self.trace.total();
            }
        }
    }

    /// Account for one execution batch: `executed` instructions (not counting
    /// time skipped while halted) took `exec_time` of host time. `cache_hits`
    /// and `cache_misses` are the decode cache's running totals.
    pub fn record_batch(&mut self, executed: u64, exec_time: Duration, cache_hits: u64, cache_misses: u64) {
        let st = &mut self.stats;
        st.executed += executed;
        st.exec_time += exec_time;
        st.total_executed += executed;
        let wall = st.window_start.elapsed();
        if wall >= Duration::from_secs(1) {
            let exec_secs = st.exec_time.as_secs_f64();
            st.mips = if exec_secs > 0.0 { st.executed as f64 / exec_secs / 1e6 } else { 0.0 };
            st.emulated_mips = st.executed as f64 / wall.as_secs_f64() / 1e6;
            // A loaded save state starts the decode cache's counts again.
            let hits = cache_hits.checked_sub(st.cache_mark.0).unwrap_or(cache_hits);
            let misses = cache_misses.checked_sub(st.cache_mark.1).unwrap_or(cache_misses);
            st.cache_hit_rate = if hits + misses > 0 { hits as f64 / (hits + misses) as f64 } else { 0.0 };
            st.cache_mark = (cache_hits, cache_misses);
            st.executed = 0;
            st.exec_time = Duration::ZERO;
            st.window_start = Instant::now();
        }
    }

    pub(super) fn stats_json(&self, cpu: &Cpu) -> Value {
        let cap = cpu.bus.frame_cap.get().counters();
        let calls = cpu.bus.win32.call_counts;
        let (free_folders, free_stats, free_host_stats, free_host_listings) =
            cpu.bus.disk.free_space_work();
        let (host_stats, host_listings) = rust_dos::hostfs::host_calls();
        fn dynrec_exits(d: &rust_dos::dynrec::DynStats) -> Value {
            const NAMES: [&str; 17] = [
                "", "fault", "smc", "panic", "next", "deadline", "stale", "gp0", "limit", "unlinked", "de", "watched",
                "after", "next_page", "env", "far_env", "stack_top",
            ];
            let mut map = serde_json::Map::new();
            for (k, name) in NAMES.iter().enumerate().skip(1) {
                if d.exits[k] != 0 {
                    map.insert(name.to_string(), json!(d.exits[k]));
                }
            }
            Value::Object(map)
        }
        fn dynrec_calls(calls: Option<&rust_dos::dynrec::Calls>) -> Value {
            let Some(c) = calls else { return Value::Null };
            let mut top: Vec<(usize, u64)> = c.fallback.iter().copied().enumerate().filter(|&(_, n)| n != 0).collect();
            top.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
            let names: Vec<_> = iced_x86::Mnemonic::values().collect();
            let fallback: Vec<Value> =
                top.iter().take(30).map(|&(m, n)| json!([format!("{:?}", names[m]), n])).collect();
            json!({
                "fallback": c.fallback.iter().sum::<u64>(),
                "fallback_top": fallback,
                "revalidate": c.revalidate,
                "memref": c.memref,
                "slow": c.slow,
                "dev": c.dev,
                "port": c.port,
                "load_seg": c.load_seg,
                "lar": c.lar,
                "tsc": c.tsc,
                "smc_check": c.smc_check,
                "win32": c.win32,
                "win32_left": c.win32_left,
                "win32_direct": c.win32_direct,
                "win32_declined": c.win32_declined,
                "fpu": c.fpu,
                "sum_patches": c.sum_patches,
                "sums_left": c.sums_left,
                "fills": c.fills,
                "filled": c.filled,
            })
        }
        let st = &self.stats;
        let d = cpu.dynrec.stats();
        json!({
            // The `core` setting, and whether the dynamic recompiler runs
            // the instructions now.
            "core": cpu.core.name(),
            "recompiler": cpu.dynamic_active(),
            // `cycles=auto`: measurements behind right after a state loaded
            // or the machine entered or left protected mode, which set no
            // limit on the speed (`FRESH`); limits set from falling behind,
            // limits a trial ended whole, and trials that failed (`KEPT_UP`).
            "auto": {
                "fresh_lags": cpu.bus.activity.fresh_lags,
                "limits": cpu.bus.activity.limits.0,
                "limit_lifts": cpu.bus.activity.limits.1,
                "limit_fails": cpu.bus.activity.limits.2,
            },
            // The recompiler's counts since start: blocks translated and
            // their instructions (native: into host code; the others call
            // their interpreter handlers), the instructions decoded for
            // them and the block starts looked at for where they stop
            // (`Engine::stop_for`), blocks translated now, their host code
            // and the links between them, flushes of all of it, blocks
            // entered from the execution loop and the instructions the
            // translated code ran, and blocks that stopped at once for
            // the timer deadline, or because their code had changed
            // (stale) or changed under them (smc).
            "dynrec": {
                "blocks": d.blocks,
                "instructions": d.instructions,
                "native": d.native,
                "decoded": d.decoded,
                "scanned": d.scanned,
                "live_blocks": d.live_blocks,
                "code_bytes": d.code_bytes,
                "links": d.links,
                "flushes": d.flushes,
                "runs": d.runs,
                "executed": d.executed,
                "deadline": d.deadline,
                "stale": d.stale,
                "smc": d.smc,
                "watched": d.watched,
                // Exits of translated code by their kind, and the calls it
                // made into Rust, with the instructions that went through
                // their handlers most (for profiling).
                "exits": dynrec_exits(&d),
                "return_misses": d.return_misses,
                "calls": dynrec_calls(cpu.dynrec.calls()),
            },
            // Busy-wait loops proven to change nothing, proofs that failed,
            // and the instructions skipped (`idle`); heads armed, proofs
            // started and those a timer event or interrupt cut short, and
            // the failures by why.
            "idle_skip": {
                "proofs": cpu.bus.observe.stats.proofs,
                "failures": cpu.bus.observe.stats.failures,
                "skipped": cpu.bus.observe.stats.skipped,
                "failure": cpu.bus.observe.stats.failure,
                "arms": cpu.bus.observe.stats.arms,
                "backed_off": cpu.bus.observe.stats.backed_off,
                "costly": cpu.bus.observe.stats.costly,
                "proving": cpu.bus.observe.stats.proving,
                "shaped": cpu.bus.observe.stats.shaped,
                "modelled": cpu.bus.observe.stats.modelled,
                "starts": cpu.bus.observe.stats.starts,
                "cut": cpu.bus.observe.stats.cut,
                "failed_by": cpu
                    .bus
                    .observe
                    .stats
                    .failed_by
                    .iter()
                    .filter(|(why, _)| !why.is_empty())
                    .copied()
                    .collect::<std::collections::BTreeMap<_, _>>(),
                "heads": cpu.bus.observe.stats.heads.iter().filter(|h| h.arms > 0).map(|h| json!({
                    "at": format!("{:04X}:{:08X}", h.cs, h.eip),
                    "pe": h.pe,
                    "arms": h.arms,
                    "starts": h.starts,
                    "proofs": h.proofs,
                    "failures": h.failures,
                    "cut": h.cut,
                    "failure": h.failure,
                })).collect::<Vec<_>>(),
            },
            // Host speed while executing guest code, excluding idle skips,
            // rendering and frame pacing.
            "mips": (st.mips * 100.0).round() / 100.0,
            // Guest instructions per wall-clock second, as the program sees it.
            "emulated_mips": (st.emulated_mips * 100.0).round() / 100.0,
            "decode_cache_hit_rate": (st.cache_hit_rate * 10000.0).round() / 10000.0,
            // Frames whose time blocked in the host's file reads and opens
            // `cycles=auto` or `max` left out of the host's speed, and that
            // time in ms, since start (`Pacer::leave_out_blocked`).
            "host_blocked": {
                "frames": cpu.bus.host_blocked.frames,
                "ms": (cpu.bus.host_blocked.time.as_secs_f64() * 1e4).round() / 10.0,
            },
            // What `cycles=max` did with the host's measurements since
            // start (`timer::MaxCounts`).
            "max_speed": {
                "falls": cpu.bus.max_counts.falls,
                "held": cpu.bus.max_counts.held,
            },
            "instructions": st.total_executed,
            "fps": (self.fps * 10.0).round() / 10.0,
            // The Stats page's numbers over the last quarter second, and
            // the emulated speed, which the page doesn't show: the frames
            // the program drew a second, the display's refresh rate,
            // emulated seconds a wall second, and in percent the
            // wall time the emulator's main thread worked, the emulated
            // time the CPU sat halted and the instructions the
            // recompiler's code ran; and ms a frame drawing the picture.
            // Null before the first frame.
            "frame": self.frame_stats.as_ref().map(|v| json!({
                "fps": round(v.fps, 10.0),
                "refresh_hz": round(v.refresh_hz, 10.0),
                "emulated_speed": round(v.emulated_speed, 100.0),
                "cpu_use": round(v.cpu_use, 10.0),
                "halted": round(v.halted, 10.0),
                "recompiled": round(v.recompiled, 10.0),
                "render_ms": round(v.render_ms, 100.0),
            })),
            "audio_driver": audio_driver(cpu),
            // What draws the 3dfx card's 3D now, `opengl` or `software`
            // (null without a card): the one to name before quoting
            // `frame`'s numbers.
            "voodoo_renderer": cpu.bus.voodoo.as_ref().map(|v| v.renderer().name()),
            // The mixer's work since start: the PC speaker's eighths of a
            // mix frame taken in one by one, and in blocks while it held a
            // level; and the Ultrasound synthesizer's voice frames and the
            // channel gains it set (null when another synthesizer, or
            // none, takes the MIDI).
            "audio": {
                "speaker_parts": cpu.bus.mixer.speaker_parts,
                "speaker_parts_held": cpu.bus.mixer.speaker_parts_held,
                "gus_synth": cpu.bus.mpu.gus_synth().map(|s| s.counts()).map(|c| json!({
                    "voice_frames": c.voice_frames,
                    "gains": c.gains,
                })),
            },
            // The host's frames, from one start of the frame loop to the
            // next, while the machine runs: the last `FRAME_WINDOW` of
            // them, how long they took together in seconds, and in ms the
            // longest and the nearest-rank percentiles. Null before the
            // first.
            "frame_times": cpu.bus.host_frames.summary().map(|f| json!({
                "frames": f.frames,
                "seconds": millis(f.span) / 1000.0,
                "longest_ms": millis(f.longest),
                "p50_ms": millis(f.p50),
                "p90_ms": millis(f.p90),
                "p99_ms": millis(f.p99),
            })),
            // The calls of the system's functions, built-in or missing,
            // since the program started or a state loaded, those an idle
            // skip passed over included (`Win32::calls`). Then the work on
            // the built-in functions' path since the emulator started
            // (`win32::CallCounts`): the calls made while there were file
            // mappings and the sweeps of them after a call, and the calls
            // the log's trace saw and those whose return address it read
            // apart from their arguments, and the asynchronous reads of
            // the keyboard and the mouse and those that polled the
            // devices.
            "win32_calls": {
                "calls": cpu.bus.win32.calls,
                "with_mappings": calls.with_mappings,
                "mapping_sweeps": calls.mapping_sweeps,
                "traced": calls.traced,
                "caller_reads": calls.caller_reads,
                "device_reads": calls.device_reads,
                "device_polls": calls.device_polls,
            },
            // The work of counting a folder drive's free space since the
            // emulator started: the host folders listed and counted, and
            // the files whose size took a stat instead of coming with
            // their folder's listing, and the host's own path stats and
            // listings that counting the folders made.
            "free_space": {
                "folders": free_folders,
                "stats": free_stats,
                "host_stats": free_host_stats,
                "host_listings": free_host_listings,
            },
            // The host's own file calls on the machine's thread since it
            // started (`hostfs::host_calls`): the paths statted, and the
            // folders listed. An open file's own stat isn't counted.
            "host_files": {
                "stats": host_stats,
                "listings": host_listings,
            },
            // What the frame rate cap did to the frames that came to it
            // since the machine started (`frame_cap::Counters`).
            "fps_cap": {
                "shown": cap.shown,
                "held": cap.held,
                "late": cap.late,
                "reanchors": cap.reanchors,
                "dropped_ms": cap.dropped_ns as f64 / 1e6,
            },
        })
    }

    /// Keep the Stats page's numbers for `/api/stats`.
    pub fn set_frame_stats(&mut self, view: &rust_dos::stats::StatsView) {
        if self.shared.is_some() {
            self.frame_stats = Some(view.clone());
        }
    }

    /// Count a frame of the window's for `fps`, shown anew or not.
    pub fn count_frame(&mut self) {
        self.frames += 1;
        let (mark_t, mark_n) = self.fps_mark;
        let dt = mark_t.elapsed().as_secs_f64();
        if dt >= 1.0 {
            self.fps = (self.frames - mark_n) as f64 / dt;
            self.fps_mark = (Instant::now(), self.frames);
        }
    }

    /// Whether `capture_frame` wants to see the composited frame this frame.
    pub fn wants_frame(&self) -> bool {
        !self.frame_waiters.is_empty() || self.wants_stream()
    }

    fn wants_stream(&self) -> bool {
        self.shared.as_ref().is_some_and(|s| s.screen_subscribers.load(Ordering::Relaxed) > 0)
    }

    /// Whether it wants the frame itself, and not only the window's
    /// picture of it (`shader=true`), which can come from the GPU's copy.
    pub fn wants_plain_frame(&self) -> bool {
        self.frame_waiters.iter().any(|(shader, _, _)| !shader) || self.wants_stream()
    }

    pub fn wants_shader_frame(&self) -> bool {
        self.frame_waiters.iter().any(|(shader, _, _)| *shader)
    }

    /// Hand the composited frame (cached VGA render + cursor overlays) to
    /// screenshot requests and the screen stream.
    /// Watch the machine's writes while a heatmap stream is open, and
    /// publish what they were.
    fn update_heat(&mut self, cpu: &mut Cpu) {
        let Some(shared) = &self.shared else { return };
        let wanted = shared.heat_subscribers.load(Ordering::Relaxed) > 0;
        match (&mut self.heat, wanted) {
            (None, true) => self.heat = Some(heat::Heat::start(&mut cpu.bus)),
            (Some(_), false) => {
                heat::Heat::stop(&mut cpu.bus);
                self.heat = None;
            }
            (Some(heat), true) => {
                heat.sample(&cpu.bus);
                if let Ok(mut message) = shared.heat.lock() {
                    *message = Arc::from(heat.message(&cpu.bus));
                    shared.heat_seq.fetch_add(1, Ordering::Release);
                }
                if let Ok(mut ranges) = shared.heat_ranges.lock() {
                    *ranges = heat.hot_ranges();
                }
            }
            (None, false) => {}
        }
    }

    /// Capture plain output, including readbacks supplied by 3dfx callers.
    pub fn capture_frame(&mut self, screen: &video::Frame) {
        self.capture_frame_with_shader(screen, None);
    }

    /// Supply filtered output separately so plain captures stay unchanged.
    pub fn capture_frame_with_shader(&mut self, screen: &video::Frame, shaded: Option<&video::Frame>) {
        self.count_frame();
        if !self.wants_frame() {
            return;
        }
        for (shader, ctx, w) in std::mem::take(&mut self.frame_waiters) {
            let meta = self.meta(&ctx);
            let reply = match (shader, shaded) {
                (true, Some(frame)) => Reply::Frame(frame.clone()),
                (true, None) => Reply::Error(409, "the OpenGL shader output is unavailable".into()),
                (false, _) => Reply::Frame(screen.clone()),
            };
            let _ = w.send(Answer { reply, meta });
        }
        if let Some(shared) = &self.shared
            && shared.screen_subscribers.load(Ordering::Relaxed) > 0
            && let Ok(mut frame) = shared.frame.lock()
            && *frame != *screen
        {
            frame.clone_from(screen);
            shared.frame_seq.fetch_add(1, Ordering::Release);
        }
    }

    /// Once the shell took a `run`'s command line: the programs started
    /// from then on are its own, and the first of them stops with
    /// `stop_at_entry`. `seen_starts` counts the starts before it: the
    /// per-instruction hook runs while the shell takes batch lines, and
    /// `begin_batch` catches up with the starts it didn't see.
    fn note_run_line(&mut self, cpu: &Cpu) {
        if let Some(run) = self.run_wait.as_mut().filter(|r| r.before.is_none())
            && cpu.batch.reached == Some(run.op)
        {
            run.before = Some(self.seen_starts);
            self.start_once = run.stop_at_entry;
        }
    }

    /// End a `run` operation whose program started, or whose command line
    /// ended at the prompt without starting one. A `run` goes on when its
    /// client stops waiting: how it ends is in the journal.
    fn check_run(&mut self, cpu: &Cpu) {
        // The shell may have taken the line after the batch's last
        // instruction.
        self.note_run_line(cpu);
        let idle = at_idle_prompt(cpu);
        if idle {
            // No program runs, so drop an entry point it never reached
            // (it was closed first).
            self.start_breakpoint = None;
        }
        let Some(run) = &self.run_wait else { return };
        let (op, before, stop_at_entry) = (run.op, run.before, run.stop_at_entry);
        let Some(before) = before else {
            // The prompt is back and the shell never took the line: the
            // batch lines were ended with it (Ctrl+C, the settings window
            // closing the program; `reboot_shell` supersedes the run first).
            if idle {
                self.start_once = false;
                self.run_wait = None;
                self.fail_op(cpu, op, 422, "the command line was dropped with the batch lines before it ran");
            }
            return;
        };
        if cpu.programs.started > before {
            if !stop_at_entry {
                // A start the journal didn't tell (a load brought it): the
                // run is done with the last start told.
                self.run_wait = None;
                let end = self.last_start_seq;
                self.with_journal(|j| j.end_op(op, OpState::Done, end));
                self.wake();
                if self.current_op == Some(op) {
                    self.current_op = None;
                }
            } else if idle {
                self.run_wait = None;
                self.fail_op(cpu, op, 409, "the program ended before it reached its entry point");
            }
        } else if idle {
            self.start_once = false;
            self.run_wait = None;
            self.fail_op(cpu, op, 422, "the command line started no program");
        }
    }

    /// End operation `op` as failed with `status`, appending `op_failed`.
    /// An operation that already ended (a `run` another control request
    /// superseded, or a pause stopped) is left as it is.
    fn fail_op(&mut self, cpu: &Cpu, op: u64, status: u16, error: &str) {
        self.fail_op_with(cpu, op, status, error, json!({}));
    }

    /// `fail_op`, with `extra`'s fields in the `op_failed` entry too.
    pub(super) fn fail_op_with(
        &mut self,
        cpu: &Cpu,
        op: u64,
        status: u16,
        error: &str,
        extra: Value,
    ) {
        let pending = self.with_journal(|j| matches!(j.op(op), journal::OpLookup::Found(o) if o.state == OpState::Pending));
        if pending == Some(true) {
            let message = error.to_string();
            let mut fields = json!({"status": status, "error": error});
            if let Value::Object(extra) = extra {
                fields.as_object_mut().unwrap().extend(extra);
            }
            self.append_then(cpu, Kind::OpFailed, Some(op), fields, move |j, seq| j.fail_op(op, Some(seq), status, message));
        }
        if self.current_op == Some(op) {
            self.current_op = None;
        }
    }

    pub(super) fn enter_pause(&mut self, reason: PauseReason) {
        self.paused = true;
        self.step_budget = None;
        self.pause_hit = Some(reason);
    }

    pub(super) fn resume(&mut self, cpu: &Cpu) {
        if self.paused {
            self.paused = false;
            // A halted processor stopped at no instruction: whatever wakes
            // it goes to one that may have a breakpoint.
            if cpu.state != CpuState::Halted {
                self.stop_here(cpu);
                self.resumed.push(Resumed::at(cpu));
            }
        }
    }

    /// The machine resumes at CS:EIP to stop at a breakpoint there.
    pub(super) fn stop_here(&mut self, cpu: &Cpu) {
        let here = Resumed::at(cpu);
        self.forget_resumes(|r| r.is(&here));
    }

    /// A stop was asked for at `spot`: it counts there too where a handler
    /// comes back to it. The other places the machine resumed at stay.
    pub(super) fn stop_added(&mut self, cpu: &Cpu, spot: Spot) {
        self.forget_resumes(|r| match spot {
            Spot::Lin { cr3, lin } => (r.cr3, r.lin) == (cr3, lin),
            // (Its processes share one CR3.)
            Spot::Process { lin, .. } => r.lin == lin,
            // (Where its page isn't mapped now, the offset in it tells.)
            Spot::Phys(phys) => match cpu.peek_translate(r.lin) {
                Some(p) if r.cr3 == cpu.cr3 => p as usize == phys,
                _ => r.lin as usize & 0xFFF == phys & 0xFFF,
            },
        });
    }

    /// The instruction the machine just went on from is one of them until
    /// the hook has seen whether it faulted, which a stop can come before.
    fn forget_resumes(&mut self, which: impl Fn(&Resumed) -> bool) {
        self.resumed.retain(|r| !which(r));
        self.went_on.take_if(|(r, _)| which(r));
    }

    /// Whether the machine is about to run the instruction it resumed at.
    /// An interrupt that came first runs its handler, whose breakpoints
    /// count, and the handler's IRET comes back here.
    #[cold]
    fn goes_on(&mut self, cpu: &Cpu) -> bool {
        // A task that ended, or a handler on another stack that doesn't
        // return, would keep its place forever.
        let here = Resumed::at(cpu);
        self.resumed
            .retain(|r| here.at_ns.saturating_sub(r.at_ns) <= RESUMED_KEPT_NS);
        let back = self.resumed.iter().any(|r| r.is(&here));
        if back {
            self.went_on = Some((here, cpu.exceptions));
        }
        // An interrupt's frame, and all its handler does, is below the
        // stack the instruction was left with. Anything else that runs
        // with that stack or a higher one is past it: the handler didn't
        // go back. (One that moves to a stack higher in the segment, or a
        // thread that has one, makes the instruction stop once more.)
        let mask = super::overrides::sp_mask(cpu);
        self.resumed.retain(|r| {
            let popped = here.sp.wrapping_sub(r.sp) & mask;
            r.same_run(&here) && (!r.same_stack(&here) || popped > mask / 2)
        });
        back
    }

    /// The instruction the machine went on from has run, or it faulted: its
    /// handler then goes back to it, as after a page came in, and that
    /// isn't another stop (#1112). (A processor sets the resume flag in a
    /// fault's frame for this.)
    #[cold]
    fn after_going_on(&mut self, cpu: &Cpu) {
        const DEBUG: u8 = 1;
        let Some((resumed, exceptions)) = self.went_on.take() else {
            return;
        };
        let new = cpu.exceptions.wrapping_sub(exceptions) as usize;
        let faulted = cpu.exception_log.iter().rev().take(new);
        if faulted
            .into_iter()
            .any(|e| e.vector != DEBUG && (e.cs, e.eip) == (resumed.cs, resumed.eip))
        {
            self.resumed.push(resumed);
        }
    }

    /// Deterministic mode with a client: the machine waits for it before
    /// running anything.
    pub fn pause_at_start(&mut self, cpu: &Cpu) {
        self.enter_pause(PauseReason::Startup);
        self.flush_stop(cpu);
    }

    /// Pause if emulated time reached a resume's `until_ms`, or the time
    /// after the wait that its `until_wait` names. The deterministic front
    /// end asks at every emulated millisecond.
    pub fn time_stop(&mut self, cpu: &Cpu) -> bool {
        if self.wait_stop_due(cpu.bus.clock.now_ns()) {
            self.enter_pause(PauseReason::Wait);
            return true;
        }
        if self.stop_at_ns.is_some_and(|at| cpu.bus.clock.now_ns() >= at) {
            self.stop_at_ns = None;
            self.enter_pause(PauseReason::Time);
            return true;
        }
        false
    }
}

/// How long the machine has, in its own time, to come back to an
/// instruction it resumed at: a second.
const RESUMED_KEPT_NS: u64 = 1_000_000_000;

/// Where the machine resumed: its instruction and its stack, which tell a
/// return to it from another pass of a loop or a nested call. (On a
/// processor the resume flag does this: an interrupt saves it in its
/// frame and clears it, and IRET brings it back.)
#[derive(Clone, Copy, Debug)]
pub(super) struct Resumed {
    cs: u16,
    eip: u32,
    /// The instruction's linear address.
    lin: u32,
    ss: u16,
    /// SS's base: tasks with an LDT each can have the same selector for
    /// stacks at different places.
    ss_base: u32,
    /// ESP, or SP on a 16-bit stack.
    sp: u32,
    cr3: u32,
    /// FS's base: a thread's own block on Windows. Two copies of a program
    /// on Windows 9x share the page tables, and can have the same stack.
    fs: u32,
    /// The programs and processes that had ended: another one can be loaded
    /// at the same place.
    ended: u64,
    /// The machine's starts: a boot sector starts again at the same place,
    /// with the same stack.
    power_ons: u32,
    /// Whether a system booted from a disk had the machine: the built-in
    /// DOS comes back when that turns it off.
    booted: bool,
    /// When it was there, in the machine's time.
    at_ns: u64,
}

impl Resumed {
    fn at(cpu: &Cpu) -> Resumed {
        Resumed {
            cs: cpu.cs(),
            eip: cpu.eip(),
            lin: cpu.seg_cache(Seg::CS).base.wrapping_add(cpu.eip()),
            ss: cpu.ss(),
            ss_base: cpu.seg_cache(Seg::SS).base,
            sp: cpu.esp() & super::overrides::sp_mask(cpu),
            cr3: cpu.cr3,
            fs: cpu.seg_cache(Seg::FS).base,
            ended: cpu
                .programs
                .ended
                .wrapping_add(cpu.programs.processes_ended),
            power_ons: cpu.bus.power_ons,
            booted: cpu.bus.boot.is_some(),
            at_ns: cpu.bus.clock.now_ns(),
        }
    }

    /// Whether the two are the same place, whenever the machine was there.
    fn is(&self, other: &Resumed) -> bool {
        let place = |r: &Resumed| (r.cs, r.eip, r.lin, r.sp, r.fs);
        place(self) == place(other) && self.same_stack(other) && self.same_run(other)
    }

    /// Whether the stack was the same segment in the same address space,
    /// so that their stack pointers compare.
    fn same_stack(&self, other: &Resumed) -> bool {
        let stack = |r: &Resumed| (r.ss, r.ss_base, r.cr3);
        stack(self) == stack(other)
    }

    /// Whether the same programs ran at both: after one ended, or the
    /// machine started again, nothing comes back.
    fn same_run(&self, other: &Resumed) -> bool {
        let run = |r: &Resumed| (r.ended, r.power_ons, r.booted);
        run(self) == run(other)
    }
}

/// Whether a halted processor may go on: a reset waits, or interrupts are
/// on and the PICs would let one through, now or when a device asks.
/// (Movement of the host's mouse also ends a HLT, which a step doesn't
/// wait for.)
pub(super) fn can_wake(cpu: &Cpu) -> bool {
    // IRQ 2 is the second PIC's, not a device's.
    let open = || (0..16).any(|irq| irq != 2 && cpu.bus.pic.would_take(irq));
    cpu.bus.reset_requested
        || (cpu.get_cpu_flag(CpuFlags::IF) && (cpu.bus.interrupt_requested() || open()))
}

impl ExecHook for DebugHub {
    #[inline]
    fn before_exec(&mut self, cpu: &Cpu, phys_ip: usize, ram: &[u8]) -> bool {
        // Nearly every instruction of the interpreter's ends here.
        if self.passes_by(cpu, phys_ip) {
            return false;
        }
        self.check_before_exec(cpu, phys_ip, ram)
    }

    /// The HLT was a step's last instruction, or no interrupt or reset can
    /// end it for the rest of them.
    fn while_halted(&mut self, cpu: &Cpu) -> bool {
        if self
            .step_budget
            .is_some_and(|left| left == 0 || !can_wake(cpu))
        {
            self.step_budget = None;
            self.enter_pause(PauseReason::Step);
            return true;
        }
        false
    }

    fn per_instruction(&self) -> bool {
        // Until the machine is back at the instruction it resumed at, the
        // hook follows its stack (`goes_on`). (Deterministic mode starts a
        // wait for an address in the batch.)
        self.every_instruction
            || !self.resumed.is_empty()
            || self.went_on.is_some()
            || self.wants_address()
    }

    fn stop_offsets(&self) -> PageOffsets {
        self.stop_offsets
    }

    /// A program that ended stops the machine before the shell goes on to
    /// the next line of its batch file (another program, or EXIT).
    fn before_shell(&mut self, cpu: &Cpu) -> bool {
        if cpu.programs.ended != self.seen_ends {
            self.seen_ends = cpu.programs.ended;
            if self.break_program_exit {
                self.enter_pause(PauseReason::ProgramExit);
                return true;
            }
        }
        false
    }
}

/// The 15 bytes from the instruction at `phys_ip`, CS:EIP, for the
/// trace, and how many of them there are. Those past the end of its page
/// are from the page after it in linear memory, which needn't follow it
/// in RAM. `exec::trap_bytes` reads a service trap across a page the
/// same way for the CPU, through the TLB with a fault where this walks
/// the tables and stops: a change to how one crosses a page belongs in
/// the other too.
fn instruction_bytes(cpu: &Cpu, phys_ip: usize, ram: &[u8]) -> ([u8; 15], usize) {
    let mut bytes = [0u8; 15];
    let in_page = (0x1000 - (phys_ip & 0xFFF)).min(bytes.len());
    let mut len = 0;
    for (i, byte) in bytes[..in_page].iter_mut().enumerate() {
        let Some(&b) = ram.get(phys_ip + i) else {
            return (bytes, len);
        };
        *byte = b;
        len += 1;
    }
    let cs = cpu.seg_cache(crate::cpu::Seg::CS).base;
    let next = cs.wrapping_add(cpu.eip()).wrapping_add(in_page as u32);
    if len == bytes.len() || next & 0xFFF != 0 {
        return (bytes, len);
    }
    let Some(phys) = cpu.peek_translate(next) else {
        return (bytes, len);
    };
    for byte in bytes[in_page..].iter_mut() {
        let Some(&b) = ram.get(phys as usize + len - in_page) else {
            break;
        };
        *byte = b;
        len += 1;
    }
    (bytes, len)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::{CR0_PE, CR0_PG, Seg};
    use rust_dos::win32::TRAP;

    /// The physical pages of the code page at 400000h and of the page
    /// after it in linear memory, which aren't next to each other.
    const FIRST: usize = 0x2_0000;
    const SECOND: usize = 0x3_0000;

    /// A CPU with paging on and CS:EIP at 400FFDh, 3 bytes before the end
    /// of its page, where a trap of the built-in Windows, `FE 3E 34`,
    /// runs on into the next page: 12h there, or no page without
    /// `present`. The RAM after `FIRST` holds 99h.
    fn split_code(present: bool) -> Box<Cpu> {
        const CODE: u32 = 0x40_0000;
        const DIRECTORY: usize = 0x1_0000;
        const TABLE: usize = 0x1_1000;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let entry = |phys: usize| phys as u32 | 7;
        cpu.bus
            .write_32(DIRECTORY + (CODE as usize >> 22) * 4, entry(TABLE));
        cpu.bus.write_32(TABLE, entry(FIRST));
        cpu.bus
            .write_32(TABLE + 4, if present { entry(SECOND) } else { 0 });
        for (i, b) in [0xFE, TRAP, 0x34, 0x99].into_iter().enumerate() {
            cpu.bus.write_8(FIRST + 0xFFD + i, b);
        }
        cpu.bus.write_8(SECOND, 0x12);
        cpu.cr3 = DIRECTORY as u32;
        cpu.cr0 |= CR0_PE | CR0_PG;
        let cs = cpu.seg_cache(Seg::CS).base;
        cpu.set_eip((CODE + 0xFFD).wrapping_sub(cs));
        cpu
    }

    #[test]
    fn an_instruction_running_on_into_another_page_traces_its_bytes_from_there() {
        let cpu = split_code(true);
        let (bytes, len) = instruction_bytes(&cpu, FIRST + 0xFFD, cpu.bus.ram());
        assert_eq!(len, 15);
        assert_eq!(bytes[..4], [0xFE, TRAP, 0x34, 0x12]);
    }

    #[test]
    fn an_instruction_running_into_a_missing_page_traces_the_bytes_of_its_own() {
        let cpu = split_code(false);
        let (bytes, len) = instruction_bytes(&cpu, FIRST + 0xFFD, cpu.bus.ram());
        assert_eq!(bytes[..len], [0xFE, TRAP, 0x34]);
    }
}
