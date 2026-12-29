//! Function overrides: a client runs a function of the guest's in its own
//! code instead of the guest's instructions.
//!
//! When the machine reaches an armed entry point it stops there, before
//! the instruction, with reason `override`. The client reads the machine
//! as at any stop and answers with `complete`: the memory the function
//! writes, its registers on return and how it returns, which the hub
//! applies at once, or `original`, which runs the guest's code. While it
//! works it may `call` guest functions: the hub pushes the arguments and a
//! return address that leads back to where the machine stopped, runs the
//! function, and stops again when it returns there (`call_return`).
//! Overrides fire inside such a call too, so the client's calls nest as
//! deep as the guest's own.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use super::journal::{Kind, OpKind};
use super::status::{bytes_record, cs_ip, parse_regs, regs_json, set_reg, wake};
use super::{DebugHub, PauseReason, Reply, Spot, parse_addr, parse_hex, pm};
use crate::cpu::{ATTR_DB, Cpu, CpuState, Seg};
use rust_dos::f80::F80;
use rust_dos::instructions::fpu::control;

/// How an overridden function returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ret {
    /// RET: the return offset, in the code's operand size.
    Near,
    /// RETF: the offset, then the code segment's selector.
    Far,
    /// Nothing is popped: the completion sets CS:EIP (and the stack) as
    /// its registers say, for a function that doesn't return to its
    /// caller.
    None,
}

impl Ret {
    pub fn parse(s: &str) -> Result<Ret, String> {
        match s {
            "near" => Ok(Ret::Near),
            "far" => Ok(Ret::Far),
            "none" => Ok(Ret::None),
            _ => Err(format!("ret '{s}': near, far or none")),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Ret::Near => "near",
            Ret::Far => "far",
            Ret::None => "none",
        }
    }
}

/// An armed entry point.
pub(super) struct Override {
    ret: Ret,
    /// Bytes of arguments the function pops on return (RET n).
    pop: u32,
    /// The bytes the entry has to hold for the override to fire: the code
    /// of the function it was set for, where other code can come to the
    /// same address (an overlay, the next program loaded there).
    code: Option<Vec<u8>>,
    name: Option<String>,
    /// Stops at the entry, answers with the function's effect, and
    /// answers that ran the original.
    hits: u64,
    completed: u64,
    originals: u64,
}

/// An override that stopped the machine and has no answer yet: where the
/// machine was then. Its answer is taken only there, with the calls back
/// made since returned.
struct Activation {
    spot: Spot,
    cs: u16,
    eip: u32,
    ss: u16,
    sp: u32,
    /// Calls back under way when it fired.
    depth: usize,
    ret: Ret,
    pop: u32,
}

/// A call back into the guest, made with `call`: it returns to `cs:eip`,
/// where the machine stood, and has returned once the machine is there
/// with the stack above `slot`, the offset its return address was pushed
/// to. A deeper call of the same code returns there with the stack
/// below it.
pub(super) struct CallFrame {
    id: u64,
    cs: u16,
    eip: u32,
    ss: u16,
    slot: u32,
    /// ESP before the arguments were pushed, which the return gets back.
    esp: u32,
    /// The machine stopped in a HLT, which the call ended and its return
    /// gives back, unless an interrupt came during the call: the program
    /// goes on waiting for its interrupt. The count of interrupts taken
    /// when the call began tells.
    halted: Option<u64>,
}

/// The state of overrides and calls back that the hub keeps.
#[derive(Default)]
pub(super) struct Overrides {
    armed: HashMap<Spot, Override>,
    activations: Vec<Activation>,
    calls: Vec<CallFrame>,
    /// A call back that returned, whose ESP is put back before its stop
    /// is told (`DebugHub::settle_call_return`).
    returned: Option<CallFrame>,
    /// Fields for the stop the hook just made.
    pub(super) stop: Option<Value>,
}

impl Overrides {
    /// Whether the per-instruction hook has anything to look for.
    #[inline]
    pub(super) fn active(&self) -> bool {
        !self.armed.is_empty() || !self.calls.is_empty()
    }

    /// Whether a call back is under way.
    #[inline]
    pub(super) fn calling(&self) -> bool {
        !self.calls.is_empty()
    }

    pub(super) fn spots(&self) -> impl Iterator<Item = Spot> + '_ {
        self.armed.keys().copied()
    }

    /// Forget the activations and the calls back, whose frames belong to
    /// a machine that is gone (a load, a reboot).
    pub(super) fn forget_frames(&mut self) {
        self.activations.clear();
        self.calls.clear();
        self.returned = None;
    }

    /// Disarm all; returns how many were armed.
    pub(super) fn clear(&mut self) -> usize {
        self.forget_frames();
        std::mem::take(&mut self.armed).len()
    }
}

/// What a `complete` request asks for.
pub struct Complete {
    /// Run the guest's own code instead.
    pub original: bool,
    /// Bytes to write, at addresses `PUT /api/memory` takes.
    pub memory: Vec<(String, Vec<u8>)>,
    pub registers: Map<String, Value>,
    pub fpu: Option<FpuWrite>,
    /// The return, when this call's differs from the override's.
    pub ret: Option<Ret>,
    pub pop: Option<u32>,
    /// Clock counts to let pass, as if the function's instructions ran.
    pub charge: u64,
    /// Resume the machine once it is applied.
    pub resume: bool,
}

/// What a `call` request asks for.
pub struct Call {
    pub addr: String,
    pub far: bool,
    /// The arguments, first first: they are pushed last to first, so the
    /// first is next to the return address.
    pub args: Vec<u32>,
    pub registers: Map<String, Value>,
    /// The width of the pushes, when it isn't the target code's operand
    /// size.
    pub bits: Option<u32>,
}

/// A change to the x87 FPU (`PUT /api/registers/fpu`, and a completion's
/// `fpu`), made in this order: the control word, the status word (with
/// the stack top in bits 11-13, as FLDENV loads it), the tag word (empty
/// or not, per physical register), `top`, then `pop` pops, `push` pushes
/// (the last pushed is ST(0)), and `st` sets registers by stack position.
#[derive(Default)]
pub struct FpuWrite {
    control: Option<u16>,
    status: Option<u16>,
    tag: Option<u16>,
    top: Option<usize>,
    pop: usize,
    push: Vec<F80>,
    st: Vec<(usize, F80)>,
}

/// A register's value: 20 hex digits are its 80 bits, a JSON number is a
/// double.
fn f80_value(v: &Value) -> Result<F80, String> {
    match v {
        Value::Number(n) => {
            let mut x = F80::new();
            x.set_f64(n.as_f64().ok_or("not a number")?);
            Ok(x)
        }
        Value::String(s) => {
            let hex = s.trim();
            if hex.is_empty() || hex.len() > 20 {
                return Err(format!(
                    "'{s}': up to 20 hex digits, the register's 80 bits"
                ));
            }
            let st = u128::from_str_radix(hex, 16).map_err(|_| format!("'{s}': not hex"))?;
            Ok(F80 { st })
        }
        _ => Err("a value is 20 hex digits (80 bits) or a JSON number".into()),
    }
}

fn word(v: &Value, name: &str) -> Result<u16, String> {
    let n = match v {
        Value::Number(n) => n
            .as_u64()
            .ok_or_else(|| format!("{name}: not an unsigned integer"))?,
        Value::String(s) => parse_hex(s)? as u64,
        _ => return Err(format!("{name}: a number or a hex string")),
    };
    u16::try_from(n).map_err(|_| format!("{name}: more than 16 bits"))
}

impl FpuWrite {
    pub fn parse(v: &Value) -> Result<FpuWrite, String> {
        let Value::Object(map) = v else {
            return Err("expected a JSON object".into());
        };
        let mut w = FpuWrite::default();
        for (k, v) in map {
            match k.as_str() {
                "control" => w.control = Some(word(v, k)?),
                "status" => w.status = Some(word(v, k)?),
                "tag" => w.tag = Some(word(v, k)?),
                "top" => {
                    let top = v.as_u64().filter(|&t| t < 8).ok_or("top: 0 to 7")?;
                    w.top = Some(top as usize);
                }
                "pop" => w.pop = v.as_u64().filter(|&n| n <= 8).ok_or("pop: 0 to 8")? as usize,
                "push" => {
                    let items = v.as_array().ok_or("push: a list of values")?;
                    if items.len() > 8 {
                        return Err("push: 8 values at most".into());
                    }
                    w.push = items.iter().map(f80_value).collect::<Result<_, _>>()?;
                }
                "st" => {
                    let regs = v.as_object().ok_or(r#"st: an object such as {"0": 1.5}"#)?;
                    for (i, v) in regs {
                        let i: usize =
                            i.parse().ok().filter(|&i| i < 8).ok_or("st: keys 0 to 7")?;
                        w.st.push((i, f80_value(v)?));
                    }
                }
                _ => {
                    return Err(format!(
                        "unknown field '{k}' (control, status, tag, top, pop, push, st)"
                    ));
                }
            }
        }
        Ok(w)
    }

    pub fn apply(&self, cpu: &mut Cpu) {
        if let Some(cw) = self.control {
            cpu.fpu_control = cw;
        }
        // As FLDENV loads them.
        if let Some(sw) = self.status {
            control::set_status_word(cpu, sw);
        }
        if let Some(tw) = self.tag {
            control::set_tag_word(cpu, tw);
        }
        if let Some(top) = self.top {
            cpu.fpu_top = top;
        }
        for _ in 0..self.pop {
            cpu.fpu_drop();
        }
        for &v in &self.push {
            cpu.fpu_push(v);
        }
        for &(i, v) in &self.st {
            cpu.fpu_set_valid(i, v);
        }
    }
}

fn code32(cpu: &Cpu) -> bool {
    cpu.seg_cache(Seg::CS).attr & ATTR_DB != 0
}

fn stack32(cpu: &Cpu) -> bool {
    cpu.seg_cache(Seg::SS).attr & ATTR_DB != 0
}

/// The bits of ESP that the stack's size uses.
pub(super) fn sp_mask(cpu: &Cpu) -> u32 {
    if stack32(cpu) { u32::MAX } else { 0xFFFF }
}

/// The stack pointer the stack's size uses: ESP, or SP.
fn sp(cpu: &Cpu) -> u32 {
    cpu.esp() & sp_mask(cpu)
}

fn set_sp(cpu: &mut Cpu, v: u32) {
    if stack32(cpu) {
        cpu.set_esp(v);
    } else {
        cpu.set_esp(cpu.esp() & 0xFFFF_0000 | v & 0xFFFF);
    }
}

/// `n` bytes at the stack offset `offset`, if they are mapped.
fn read_stack(cpu: &Cpu, offset: u32, n: usize) -> Result<Vec<u8>, String> {
    let lin = cpu.seg_cache(Seg::SS).base.wrapping_add(offset);
    let a = pm::DebugAddr::linear(cpu, lin);
    a.places(cpu, n)
        .map_err(|_| format!("the stack at SS:{offset:X} isn't mapped"))?;
    Ok(a.read(cpu, n))
}

/// Push `bytes` the way PUSH does.
fn push(cpu: &mut Cpu, bytes: &[u8]) -> Result<(), String> {
    let mask = if stack32(cpu) { u32::MAX } else { 0xFFFF };
    let at = sp(cpu).wrapping_sub(bytes.len() as u32) & mask;
    let lin = cpu.seg_cache(Seg::SS).base.wrapping_add(at);
    pm::DebugAddr::linear(cpu, lin)
        .write(cpu, bytes)
        .map_err(|e| format!("pushing at SS:{at:X}: {}", e.message()))?;
    set_sp(cpu, at);
    Ok(())
}

/// Load CS:EIP as a far jump does in the mode the machine is in. In
/// protected mode only a code segment at the current privilege level:
/// a jump through a gate or to a task is refused, as a task switch
/// writes the TSS and loads TR, which `Undo` can't take back.
fn far_jump(cpu: &mut Cpu, selector: u16, offset: u32) -> Result<(), String> {
    if !cpu.pm() {
        cpu.set_cs(selector);
        cpu.set_eip(offset);
        return Ok(());
    }
    if (selector & 3) as u8 != cpu.cpl {
        return Err(format!(
            "{selector:04X}:{offset:X} is at another privilege level, which isn't supported"
        ));
    }
    let raises = |f: crate::cpu::Fault| {
        format!(
            "loading {selector:04X}:{offset:X} raises exception {:02X}h",
            f.vector
        )
    };
    if !cpu.fetch_descriptor(selector, 0).map_err(raises)?.is_code() {
        return Err(format!(
            "{selector:04X} isn't a code segment: a gate or a task isn't supported"
        ));
    }
    cpu.jmp_far_pm(selector, offset).map_err(raises)
}

/// Load CS:EIP as RETF does at the same privilege level: in protected
/// mode with its checks of the code segment (a conforming segment's
/// DPL, present, the limit), which a far jump's differ from.
fn far_return(cpu: &mut Cpu, selector: u16, offset: u32) -> Result<(), String> {
    if !cpu.pm() {
        cpu.set_cs(selector);
        cpu.set_eip(offset);
        return Ok(());
    }
    match cpu.ret_far_same_level(selector, offset) {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!(
            "{selector:04X}:{offset:X} is at another privilege level, which isn't supported"
        )),
        Err(f) => Err(format!(
            "returning to {selector:04X}:{offset:X} raises exception {:02X}h",
            f.vector
        )),
    }
}

/// A little-endian number from `bytes`.
fn le(bytes: &[u8]) -> u32 {
    bytes.iter().rev().fold(0, |v, &b| v << 8 | b as u32)
}

/// Pop the return address as RET or RETF would, then `pop` bytes more.
fn pop_return(cpu: &mut Cpu, far: bool, pop: u32) -> Result<(), String> {
    let size = if code32(cpu) { 4 } else { 2 };
    let at = sp(cpu);
    let bytes = read_stack(cpu, at, size * if far { 2 } else { 1 })?;
    let offset = le(&bytes[..size]);
    set_sp(cpu, at.wrapping_add((bytes.len() as u32).wrapping_add(pop)));
    if far {
        far_return(cpu, le(&bytes[size..]) as u16, offset)
    } else {
        cpu.set_eip(offset);
        Ok(())
    }
}

const CS_EIP_NOT_LOADED: &str = "CS and the instruction pointer are set by the return, or by \
                                 the registers of an answer with \"ret\":\"none\"; a call \
                                 sets them to its target";

/// The registers a completion or a call loads: the segment registers
/// as a MOV loads them in the mode the machine is in. CS and the
/// instruction pointer only with `jump`, as a far jump.
fn load_registers(cpu: &mut Cpu, regs: &[(String, u32)], jump: bool) -> Result<(), String> {
    let mut target = (None, None);
    for (k, v) in regs {
        let seg = match k.as_str() {
            "ds" => Some(Seg::DS),
            "es" => Some(Seg::ES),
            "ss" => Some(Seg::SS),
            "fs" => Some(Seg::FS),
            "gs" => Some(Seg::GS),
            "cs" => {
                target.0 = Some(*v as u16);
                continue;
            }
            "ip" | "eip" => {
                target.1 = Some(*v);
                continue;
            }
            _ => None,
        };
        match seg {
            Some(seg) => {
                cpu.load_segment(seg, *v as u16).map_err(|f| {
                    format!("loading {k}={v:04X} raises exception {:02X}h", f.vector)
                })?;
            }
            None => set_reg(cpu, k, *v),
        }
    }
    match target {
        (None, None) => Ok(()),
        _ if !jump => Err(CS_EIP_NOT_LOADED.into()),
        (Some(cs), Some(eip)) => far_jump(cpu, cs, eip),
        (None, Some(eip)) => {
            cpu.set_eip(eip);
            Ok(())
        }
        (Some(_), None) => Err("cs needs eip (or ip) too".into()),
    }
}

/// What a change to the machine needs to be taken back: the registers,
/// the interrupt shadow a load of SS starts, the FPU and the bytes it
/// replaced.
struct Undo {
    regs: crate::cpu::CpuSnapshot,
    irq_shadow: bool,
    fpu: [u8; 108],
    memory: Vec<(pm::DebugAddr, Vec<u8>)>,
}

impl Undo {
    fn take(cpu: &Cpu) -> Undo {
        Undo {
            regs: cpu.snapshot(),
            irq_shadow: cpu.irq_shadow,
            fpu: control::save_image(cpu),
            memory: Vec::new(),
        }
    }

    fn undo(self, cpu: &mut Cpu) {
        for (a, old) in self.memory.into_iter().rev() {
            let _ = a.write(cpu, &old);
        }
        cpu.restore(&self.regs);
        cpu.irq_shadow = self.irq_shadow;
        control::load_image(cpu, &self.fpu);
    }
}

impl DebugHub {
    /// The override armed at the instruction about to run at `phys_ip`,
    /// if it fires: the machine stops there. Called by the hook, before
    /// the breakpoints.
    pub(super) fn override_fires(&mut self, cpu: &Cpu, phys_ip: usize) -> bool {
        let here = [Spot::running(cpu), Some(Spot::Phys(phys_ip))];
        let Some(spot) = here
            .into_iter()
            .flatten()
            .find(|s| self.overrides.armed.contains_key(s))
        else {
            return false;
        };
        let Some(o) = self.overrides.armed.get_mut(&spot) else {
            return false;
        };
        // The code as the CPU fetches it, through the page tables: on a
        // paged machine the bytes after the entry can be on another page,
        // anywhere in physical memory. Unmapped bytes read as FFh, so
        // a guard over a page that isn't present doesn't match.
        if let Some(code) = &o.code {
            let lin = cpu.seg_cache(Seg::CS).base.wrapping_add(cpu.eip());
            let at = pm::DebugAddr::linear(cpu, lin);
            if at.read(cpu, code.len()) != *code {
                return false;
            }
        }
        o.hits += 1;
        let depth = self.overrides.calls.len();
        self.overrides.activations.push(Activation {
            spot,
            cs: cpu.cs(),
            eip: cpu.eip(),
            ss: cpu.ss(),
            sp: sp(cpu),
            depth,
            ret: o.ret,
            pop: o.pop,
        });
        self.overrides.stop = Some(json!({
            "override": {
                "addr": spot.name(),
                "name": o.name,
                "ret": o.ret.name(),
                "pop": o.pop,
                "depth": depth,
            },
            "clock": cpu.bus.clock.icount,
        }));
        true
    }

    /// Whether the latest call back just returned: the machine is back
    /// where it was made, with the stack above its return address.
    pub(super) fn call_returned(&mut self, cpu: &Cpu) -> bool {
        let Some(f) = self.overrides.calls.last() else {
            return false;
        };
        if cpu.cs() != f.cs || cpu.eip() != f.eip || cpu.ss() != f.ss || sp(cpu) <= f.slot {
            return false;
        }
        let f = self.overrides.calls.pop().expect("a call");
        self.overrides.stop = Some(json!({
            "call": {"id": f.id, "depth": self.overrides.calls.len()},
            "clock": cpu.bus.clock.icount,
        }));
        self.overrides.returned = Some(f);
        true
    }

    /// A call back returned in the batch: put its ESP back as the caller
    /// of a C function does (the arguments go), then tell the stop. The
    /// hook can't change the machine, so this waits for the next poll.
    pub(super) fn settle_call_return(&mut self, cpu: &mut Cpu) {
        if self.pause_hit != Some(PauseReason::CallReturn) {
            return;
        }
        if let Some(f) = self.overrides.returned.take() {
            cpu.set_esp(f.esp);
            if f.halted == Some(cpu.interrupts_taken) {
                cpu.state = CpuState::Halted;
            }
        }
        self.flush_stop(cpu);
    }

    /// A control request other than `complete` and `call` takes over the
    /// machine: the override it stopped at, if it waits for an answer
    /// with no call back under way, runs the original. Activations of
    /// calls back that are gone go too.
    pub(super) fn forget_unanswered(&mut self) {
        let depth = self.overrides.calls.len();
        self.overrides.activations.retain(|a| a.depth < depth);
    }

    pub(super) fn overrides_json(&self) -> Value {
        let mut list: Vec<(&Spot, &Override)> = self.overrides.armed.iter().collect();
        list.sort_by_key(|(s, _)| **s);
        let list: Vec<Value> = list
            .into_iter()
            .map(|(spot, o)| {
                json!({
                    "addr": spot.name(),
                    "name": o.name,
                    "ret": o.ret.name(),
                    "pop": o.pop,
                    "code": o.code.as_deref().map(super::trace::hex_bytes),
                    "hits": o.hits,
                    "completed": o.completed,
                    "originals": o.originals,
                })
            })
            .collect();
        let waiting: Vec<Value> = self
            .overrides
            .activations
            .iter()
            .map(|a| json!({"addr": a.spot.name(), "depth": a.depth}))
            .collect();
        let calls: Vec<Value> = self
            .overrides
            .calls
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let returns_to = format!("{:04X}:{:X}", f.cs, f.eip);
                json!({"id": f.id, "depth": i + 1, "returns_to": returns_to})
            })
            .collect();
        json!({"overrides": list, "waiting": waiting, "calls": calls})
    }

    pub(super) fn add_override(
        &mut self,
        cpu: &Cpu,
        spot: Spot,
        ret: Ret,
        pop: u32,
        code: Option<Vec<u8>>,
        name: Option<String>,
    ) -> Reply {
        if pop > 0xFFFF {
            return Reply::bad("pop: RET n pops 0 to FFFFh bytes");
        }
        let fields = json!({
            "addr": spot.name(),
            "name": name,
            "ret": ret.name(),
            "pop": pop,
            "code": code.as_deref().map(super::trace::hex_bytes),
        });
        let o = Override {
            ret,
            pop,
            code,
            name,
            hits: 0,
            completed: 0,
            originals: 0,
        };
        if self.overrides.armed.insert(spot, o).is_none() {
            self.stop_added(cpu, spot);
        }
        self.record(cpu, Kind::OverrideSet, fields);
        Reply::Json(self.overrides_json())
    }

    pub(super) fn remove_override(&mut self, cpu: &Cpu, addr: Option<String>) -> Reply {
        let Some(addr) = addr else {
            let n = self.overrides.armed.len();
            self.overrides.armed.clear();
            self.record(cpu, Kind::OverrideRemoved, json!({"all": true, "count": n}));
            return Reply::Json(self.overrides_json());
        };
        let a = match parse_addr(cpu, &addr) {
            Ok(a) => a,
            Err(e) => return Reply::bad(e),
        };
        match Spot::find(cpu, &a, || self.overrides.armed.keys().copied()) {
            Some(spot) => {
                self.overrides.armed.remove(&spot);
                self.record(cpu, Kind::OverrideRemoved, json!({"addr": spot.name()}));
                Reply::Json(self.overrides_json())
            }
            None => Reply::Error(404, format!("no override at {addr}")),
        }
    }

    /// Disarm the overrides kept by linear address in an address space
    /// whose process ended (`drop_ended_spots`).
    pub(super) fn drop_ended_overrides(&mut self, cpu: &Cpu) {
        let ended: Vec<Spot> = self.overrides.spots().filter(|s| s.ended(cpu)).collect();
        for spot in ended {
            self.overrides.armed.remove(&spot);
            let fields = json!({"addr": spot.name(), "process_ended": true});
            self.record(cpu, Kind::OverrideRemoved, fields);
        }
    }

    /// The debugger's own writes don't stop the machine.
    fn rewatch(&mut self, cpu: &Cpu) {
        for w in &mut self.watchpoints {
            w.value = w.read(cpu);
        }
    }

    /// Answer the override the machine is stopped at.
    pub(super) fn complete(&mut self, cpu: &mut Cpu, c: Complete) -> Reply {
        if !self.paused {
            return Reply::Error(
                409,
                "the machine runs: complete answers an override's stop".into(),
            );
        }
        let Some(act) = self.overrides.activations.last() else {
            return Reply::Error(409, "no override waits for an answer".into());
        };
        let (spot, depth) = (act.spot, act.depth);
        if self.overrides.calls.len() != depth {
            return Reply::Error(
                409,
                format!(
                    "the override at {} waits for a call back to return",
                    spot.name()
                ),
            );
        }
        if (cpu.cs(), cpu.eip(), cpu.ss(), sp(cpu)) != (act.cs, act.eip, act.ss, act.sp) {
            let error = format!(
                "the machine isn't at the entry of the override at {} \
                 ({:04X}:{:X} with SS:SP {:04X}:{:X})",
                spot.name(),
                act.cs,
                act.eip,
                act.ss,
                act.sp
            );
            return Reply::Error(409, error);
        }
        let (ret, pop) = (c.ret.unwrap_or(act.ret), c.pop.unwrap_or(act.pop));
        if c.original {
            self.overrides.activations.pop();
            if let Some(o) = self.overrides.armed.get_mut(&spot) {
                o.originals += 1;
            }
            // Resuming skips the hook at this instruction once, as it
            // skips a breakpoint the machine stopped at.
            self.start_op(
                cpu,
                OpKind::Complete,
                json!({"addr": spot.name(), "original": true}),
            );
            return Reply::Json(json!({"ok": true, "original": true, "paused": false}));
        }

        // Everything is checked before anything is changed.
        let mut writes = Vec::new();
        for (addr, data) in &c.memory {
            let a = match parse_addr(cpu, addr) {
                Ok(a) => a,
                Err(e) => return Reply::bad(format!("memory {addr}: {e}")),
            };
            if let Err(e) = a.places(cpu, data.len()) {
                return Reply::bad(format!("memory {addr}: {}", e.message()));
            }
            writes.push((a, data.as_slice()));
        }
        let regs = match parse_regs(&c.registers) {
            Ok(regs) => regs,
            Err(e) => return Reply::bad(e),
        };
        // Without an instruction pointer the machine would go on at the
        // entry, running the function after its answer.
        if ret == Ret::None && !regs.iter().any(|(k, _)| k == "eip" || k == "ip") {
            return Reply::bad(
                "\"ret\":\"none\" takes CS:EIP from the registers: eip (or ip) is missing",
            );
        }
        if pop > 0xFFFF {
            return Reply::bad("pop: RET n pops 0 to FFFFh bytes");
        }
        let clock = &cpu.bus.clock;
        if clock.icount.checked_add(c.charge).is_none()
            || clock.stalled.checked_add(c.charge).is_none()
        {
            return Reply::bad(format!("charge {} runs the clock past its end", c.charge));
        }

        let mut undo = Undo::take(cpu);
        let applied = (|| -> Result<(), String> {
            for (a, data) in &writes {
                undo.memory.push((*a, a.read(cpu, data.len())));
                a.write(cpu, data).map_err(|e| e.message().to_string())?;
            }
            load_registers(cpu, &regs, ret == Ret::None)?;
            if let Some(fpu) = &c.fpu {
                fpu.apply(cpu);
            }
            match ret {
                Ret::Near => pop_return(cpu, false, pop),
                Ret::Far => pop_return(cpu, true, pop),
                Ret::None => Ok(()),
            }
        })();
        if let Err(e) = applied {
            undo.undo(cpu);
            self.rewatch(cpu);
            return Reply::bad(format!("{e}; nothing was changed"));
        }
        self.rewatch(cpu);
        // The function's time passes as if its instructions ran, but
        // none is counted as run (`Clock::run_count`).
        cpu.bus.clock.icount += c.charge;
        cpu.bus.clock.stalled += c.charge;

        self.overrides.activations.pop();
        if let Some(o) = self.overrides.armed.get_mut(&spot) {
            o.completed += 1;
        }
        let memory: Vec<Value> = writes
            .iter()
            .map(|(a, data)| {
                let addr = a.lin.map_or_else(
                    || format!("{:05X}", a.phys.unwrap_or(0)),
                    |l| format!("lin:{l:08X}"),
                );
                json!({"addr": addr, "len": data.len(), "new": bytes_record(data)})
            })
            .collect();
        let changed: Map<String, Value> = regs
            .iter()
            .map(|(k, v)| (k.clone(), json!(format!("{v:X}"))))
            .collect();
        let returned_to = cs_ip(cpu);
        let fields = json!({
            "addr": spot.name(),
            "memory": memory,
            "registers": changed,
            "fpu": c.fpu.is_some(),
            "ret": ret.name(),
            "pop": pop,
            "charge": c.charge,
            "returned_to": returned_to,
        });
        self.record(cpu, Kind::OverrideCompleted, fields);
        if c.resume {
            self.start_op(cpu, OpKind::Complete, json!({"addr": spot.name()}));
            // The machine left the stop: an override or a breakpoint at
            // the return address stops it there.
            self.stop_here(cpu);
        }
        Reply::Json(json!({
            "ok": true,
            "returned_to": returned_to,
            "paused": !c.resume,
            "registers": regs_json(cpu),
        }))
    }

    /// Call a guest function from the stop the machine is in.
    pub(super) fn call(&mut self, cpu: &mut Cpu, c: Call) -> Reply {
        if !self.paused {
            return Reply::Error(409, "the machine runs: a call is made from a stop".into());
        }
        if c.bits.is_some_and(|b| b != 16 && b != 32) {
            return Reply::bad("bits: 16 or 32");
        }
        let target = match parse_addr(cpu, &c.addr) {
            Ok(a) => a,
            Err(e) => return Reply::bad(e),
        };
        let cs = cpu.seg_cache(Seg::CS);
        let (selector, offset) = match (target.segoff, target.lin) {
            (Some(so), _) => so,
            (None, Some(lin)) if !c.far => (cpu.cs(), lin.wrapping_sub(cs.base)),
            _ => {
                return Reply::bad(
                    "the target is SEG:OFF (a near call's may be lin: in the code segment)",
                );
            }
        };
        if !c.far && selector != cpu.cs() {
            let error = format!(
                "a near call stays in the code segment ({:04X}); this is a far call",
                cpu.cs()
            );
            return Reply::bad(error);
        }
        // Past the limit the guest's first fetch would fault, raising
        // #GP in the guest for the debugger's request. (A far call's
        // target the far jump checks.)
        if !c.far && offset > cs.limit {
            let error = format!(
                "{:04X}:{offset:X} is past the code segment's limit ({:X})",
                cpu.cs(),
                cs.limit
            );
            return Reply::bad(error);
        }
        let regs = match parse_regs(&c.registers) {
            Ok(regs) => regs,
            Err(e) => return Reply::bad(e),
        };
        let (from_cs, from_eip) = (cpu.cs(), cpu.eip());
        let mut undo = Undo::take(cpu);
        let made = (|| -> Result<CallFrame, String> {
            load_registers(cpu, &regs, false)?;
            let esp = cpu.esp();
            if c.far {
                far_jump(cpu, selector, offset)?;
            } else {
                cpu.set_eip(offset);
            }
            // The target's code decides the width of the return address
            // it pops.
            let width = match c.bits {
                Some(bits) => bits as usize / 8,
                None if code32(cpu) => 4,
                None => 2,
            };
            // A push that doesn't hold the value would call with another
            // argument, or return somewhere else.
            if width == 2 {
                if let Some(arg) = c.args.iter().find(|&&a| a > 0xFFFF) {
                    return Err(format!("argument {arg:X} is wider than 16 bits"));
                }
                if from_eip > 0xFFFF {
                    return Err(format!(
                        "the return address {from_cs:04X}:{from_eip:X} is wider than 16 bits"
                    ));
                }
            }
            let mask = if stack32(cpu) { u32::MAX } else { 0xFFFF };
            let mut stack = |v: u32, undo: &mut Undo| {
                let at = sp(cpu).wrapping_sub(width as u32) & mask;
                let lin = cpu.seg_cache(Seg::SS).base.wrapping_add(at);
                let a = pm::DebugAddr::linear(cpu, lin);
                undo.memory.push((a, a.read(cpu, width)));
                push(cpu, &v.to_le_bytes()[..width])
            };
            for &arg in c.args.iter().rev() {
                stack(arg, &mut undo)?;
            }
            if c.far {
                stack(from_cs as u32, &mut undo)?;
            }
            stack(from_eip, &mut undo)?;
            Ok(CallFrame {
                id: 0,
                cs: from_cs,
                eip: from_eip,
                ss: cpu.ss(),
                slot: sp(cpu),
                esp,
                halted: (cpu.state == CpuState::Halted).then_some(cpu.interrupts_taken),
            })
        })();
        let mut frame = match made {
            Ok(frame) => frame,
            Err(e) => {
                undo.undo(cpu);
                self.rewatch(cpu);
                return Reply::bad(format!("{e}; nothing was changed"));
            }
        };
        self.rewatch(cpu);
        // A halted machine runs the function at once.
        wake(cpu);
        frame.id = self.cur.as_ref().map_or(0, |ctx| ctx.req);
        self.overrides.calls.push(frame);
        let fields = json!({
            "addr": c.addr,
            "far": c.far,
            "args": c.args.len(),
            "depth": self.overrides.calls.len(),
            "target": cs_ip(cpu),
        });
        self.start_op(cpu, OpKind::Call, fields);
        // The machine is at the target, not at the stop: an override or a
        // breakpoint at the target's entry stops it there.
        self.stop_here(cpu);
        Reply::Json(json!({"ok": true, "paused": false, "depth": self.overrides.calls.len()}))
    }
}
