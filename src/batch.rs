//! Batch files as COMMAND.COM runs them: the lines of a .BAT file, of the
//! configuration's `[autoexec]` or of a game's commands, one at a time at
//! the prompt, with the file's parameters (`%0` to `%9`), the environment's
//! variables (`%NAME%`) and labels to GOTO.
//!
//! The batch files running are a stack of frames, the top one running. A
//! batch file started from a line of another takes its place, as DOS
//! chains to it and never comes back; CALL (and a batch file typed at the
//! prompt) puts it on top, and the one below goes on after it. Lines
//! handed over as a list ([autoexec], AUTOEXEC.BAT after it, a game's
//! commands) go to the bottom, to run once everything before them has.
//!
//! A command line with pipes (`A | B`) runs its first command and puts the
//! others on top as a frame of their own, each reading the file the one
//! before wrote; once they have all run, the files are deleted.
//!
//! Lines are kept as the file's bytes, code page 437, and come out as
//! strings of one char per byte (`dosstr`).

use crate::host_guard::Actor;
use crate::dosstr;
use crate::savestate::{Reader, Result, State, Writer};
use std::cell::RefCell;
use std::collections::HashSet;

/// Where a frame's lines come from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrameKind {
    /// A .BAT file.
    File,
    /// Lines handed over as a list: the configuration's [autoexec], a
    /// game's commands, the web page's.
    #[default]
    Lines,
    /// The commands a FOR line runs, one per member of its set, with its
    /// variable and the file's parameters already in them.
    For,
    /// The commands after the first of a line with pipes, with the files
    /// between them (the frame's parameters), which are deleted after the
    /// last has run.
    Pipe,
}

#[derive(Clone, Debug)]
struct Frame {
    kind: FrameKind,
    lines: Vec<Vec<u8>>,
    /// The next line to run.
    pc: usize,
    /// `%0`, the name the file was started by, and its parameters; a
    /// pipe's files.
    params: Vec<String>,
    /// A batch file's whole path, in capitals, when `Cpu::start_batch_file`
    /// started it. Not saved: empty in a state loaded.
    path: String,
    /// How far SHIFT has moved the parameters along.
    shift: usize,
    /// The debugger's mark on the lines it queued (`append_marked`), which
    /// `Batch::reached` takes once one of them is handed out.
    mark: Option<u64>,
    /// ECHO as it was when a batch file started on top of another frame
    /// (CALLed, or run by a pipe), which comes back when it ends.
    /// COMMAND.COM keeps it in the file's batch segment (`BatEchoFlag`,
    /// which BatCom sets and BatchOff restores in MS-DOS 4.0's
    /// TBATCH.ASM). A file chained to takes the one it replaces. None for
    /// a file started with no frame below it or queued (`append_file`),
    /// whose ECHO at the bottom is `Batch::echo_before`, and for frames
    /// that aren't batch files.
    echo_before: Option<bool>,
    /// Whose lines they are. Not saved: in a state loaded, the player's
    /// are those that they gave in this session too.
    by: Actor,
}

thread_local! {
    /// The lines that the player gave in this session: their
    /// configuration's, and what follows from them.
    static HOST_LINES: RefCell<HashSet<[u8; 32]>> = RefCell::default();
}

impl Frame {
    fn new(kind: FrameKind, lines: Vec<Vec<u8>>, params: Vec<String>) -> Self {
        Self {
            kind,
            lines,
            pc: 0,
            params,
            path: String::new(),
            shift: 0,
            mark: None,
            echo_before: None,
            by: Actor::Guest,
        }
    }

    fn by(self, by: Actor) -> Self {
        if by == Actor::Host {
            let own = self.own_text();
            HOST_LINES.with(|lines| lines.borrow_mut().insert(own));
        }
        Self { by, ..self }
    }

    /// The lines and their parameters, by which `HOST_LINES` knows them.
    fn own_text(&self) -> [u8; 32] {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        let params = self.params.iter().map(|param| param.as_bytes());
        for text in params.chain([&b"\0"[..]]).chain(self.lines.iter().map(Vec::as_slice)) {
            hash.update((text.len() as u64).to_le_bytes());
            hash.update(text);
        }
        hash.finalize().into()
    }
}

/// Another session's player gave none of this one's lines.
#[cfg(test)]
pub(crate) fn forget_host_lines() {
    HOST_LINES.with(|lines| lines.borrow_mut().clear());
}

/// A line to run, with its parameters and variables in place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchLine {
    pub text: String,
    /// Whether it is shown at the prompt before it runs: ECHO is on and
    /// it doesn't begin with '@'.
    pub echo: bool,
    /// The CR LFs COMMAND.COM prints before the line and its echo: one
    /// when a FOR has just ended in a batch file with ECHO on, and one
    /// before an echoed line unless the line before it was empty or CLS
    /// ran (`CrLf::null_line`).
    pub breaks: usize,
    /// One more CR LF after the line's echo: it is the empty line at the
    /// end of a batch file, and COMMAND.COM has reloaded its transient
    /// part since it last read a line (`CrLf::reloaded`).
    pub break_after: bool,
    /// Whose line it is.
    pub by: Actor,
}

/// The batch file that DOS runs as it starts.
pub const AUTOEXEC_BAT: &str = "C:\\AUTOEXEC.BAT";

/// The batch files running, and COMMAND.COM's ECHO.
#[derive(Clone, Debug)]
pub struct Batch {
    /// The top one runs.
    frames: Vec<Frame>,
    /// ECHO ON or OFF: whether batch lines are shown before they run.
    pub echo: bool,
    /// ECHO as it was before the batch files began, which comes back
    /// when they have all ended. A batch file started on top of others
    /// keeps the ECHO it began with in its frame (`Frame::echo_before`).
    echo_before: bool,
    /// Set while a batch line runs: a batch file it starts takes the
    /// place of the one running.
    pub dispatching: bool,
    /// The files of the pipes that have ended, to delete.
    expired: Vec<String>,
    /// The mark of the last line handed out from lines queued with
    /// `append_marked`.
    pub reached: Option<u64>,
    /// Where COMMAND.COM prints CR LF before a prompt or a line it echoes.
    pub crlf: CrLf,
}

/// The version of the CRLF section (savestate/machine.rs) that first
/// saved `CrLf::transient` and `CrLf::reloaded`.
pub const TRANSIENT_SAVED: u16 = 2;

/// What decides whether COMMAND.COM prints CR LF before its prompt or a
/// batch line it echoes. Saved in a section of its own (savestate/
/// machine.rs), which older states lack.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CrLf {
    /// A command line has run since the shell last read one: COMMAND.COM
    /// prints CR LF before its next prompt, when ECHO is on and no batch
    /// file or FOR runs (`shell::prompt`). A batch line taken clears it,
    /// and CLS does (MS-DOS 6.22 shows the prompt on the top line after
    /// it).
    pub command_ran: bool,
    /// The last batch or FOR line was empty, or CLS ran: COMMAND.COM leaves
    /// out the CR LF before the next line it echoes. Echoing a line, or
    /// the shell reading one at the prompt, clears it.
    pub null_line: bool,
    /// Where the shell put the stand-in for COMMAND.COM's transient part
    /// (`shell::TRANSIENT_PARAGRAPHS` up to the end of conventional
    /// memory's blocks) when it started the program that runs: its
    /// segment. The program ending checks it.
    pub transient: crate::savestate::Since<TRANSIENT_SAVED, Option<u16>>,
    /// COMMAND.COM has reloaded its transient part, which the last
    /// program wrote over or a secondary COMMAND.COM took the place of,
    /// since it last read a line. MS-DOS 6.22 then echoes the empty line
    /// at the end of a batch file with one more CR LF after it, until it
    /// reads another line: one of a batch file other than such an empty
    /// one, a label included, or one typed at the prompt.
    pub reloaded: crate::savestate::Since<TRANSIENT_SAVED, bool>,
}

crate::state_fields!(CrLf {
    command_ran,
    null_line,
    transient,
    reloaded
});

impl Default for Batch {
    fn default() -> Self {
        Self {
            frames: Vec::new(),
            echo: true,
            echo_before: true,
            dispatching: false,
            expired: Vec::new(),
            reached: None,
            crlf: CrLf::default(),
        }
    }
}

impl Batch {
    /// Whether batch lines are waiting to run.
    pub fn is_active(&self) -> bool {
        // A pipe's last command has only run once the line after it comes.
        self.frames.iter().any(|f| f.pc < f.lines.len() || f.kind == FrameKind::Pipe)
    }

    /// Whether a line queued with `append_marked` is still to be handed
    /// out.
    pub fn marked_line_waits(&self) -> bool {
        self.frames.iter().any(|f| f.mark.is_some() && f.pc < f.lines.len())
    }

    /// Forget the batch files once their last line has run, and turn ECHO
    /// back to what it was before them. (Until then a GOTO on their last
    /// line may still go back into them.)
    pub fn settle(&mut self) {
        if !self.is_active() {
            self.clear();
        }
    }

    /// End every batch file.
    pub fn clear(&mut self) {
        if !self.frames.is_empty() {
            while !self.frames.is_empty() {
                self.pop();
            }
            self.echo = self.echo_before;
        }
    }

    /// Run these lines once everything queued before them has run. They
    /// are the host's text (a configuration's `[autoexec]`), which runs
    /// as the code page 437 bytes that show it (`dosstr::encode_cp437`).
    /// `by` says whose they are.
    pub fn append_lines<I, S>(&mut self, lines: I, by: Actor)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let lines = lines
            .into_iter()
            .map(|l| dosstr::encode_cp437(l.as_ref()))
            .collect();
        self.insert_bottom(Frame::new(FrameKind::Lines, lines, vec![String::new()]).by(by));
    }

    /// Run the command line `line` once everything queued before it has
    /// run, and set `reached` to `mark` when it is handed out.
    pub fn append_marked(&mut self, line: &str, mark: u64) {
        let mut frame = Frame::new(
            FrameKind::Lines,
            vec![dosstr::encode_cp437(line)],
            vec![String::new()],
        )
        .by(Actor::Host);
        frame.mark = Some(mark);
        self.insert_bottom(frame);
    }

    /// Run the batch file `name`, holding `bytes`, with the parameters
    /// `args` once everything queued before it has run.
    pub fn append_file(&mut self, name: &str, bytes: &[u8], args: &str) {
        self.insert_bottom(Frame::new(FrameKind::File, file_lines(bytes), params(name, args)));
    }

    /// Start the batch file `name`, holding `bytes`, with the parameters
    /// `args`: in place of the one running when a batch line starts it
    /// (DOS chains to it), else, and always with `call`, on top of the
    /// ones running.
    pub fn start_file(&mut self, name: &str, bytes: &[u8], args: &str, call: bool) {
        // One a pipe runs is CALLed, and the pipe goes on after it.
        let piped = self.frames.last().is_some_and(|f| f.kind == FrameKind::Pipe);
        let mut frame = Frame::new(FrameKind::File, file_lines(bytes), params(name, args));
        if self.dispatching && !call && !piped && !self.frames.is_empty() {
            // The chained file takes the place of the one running, and the
            // ECHO that one began with stays what comes back when it ends,
            // not the ECHO OFF it may have set. It starts with the ECHO
            // the one running has now (BatCom ends the old batch segment,
            // which restores its ECHO, keeps that in the new one and puts
            // the ECHO from before back).
            self.drop_for_frames();
            let echo = self.echo;
            frame.echo_before = self.frames.last().and_then(|f| f.echo_before);
            self.pop();
            self.echo = echo;
            self.frames.push(frame);
        } else {
            if !self.frames.is_empty() {
                frame.echo_before = Some(self.echo);
            }
            self.push(frame);
        }
    }

    /// The whole path of the batch file `start_file` just started.
    pub fn started_from(&mut self, path: String) {
        if let Some(frame) = self.frames.last_mut() {
            frame.path = path;
        }
    }

    /// Whether the batch file with the whole path `path` runs. A file has
    /// its frame while its last line runs.
    pub fn runs(&self, path: &str) -> bool {
        self.frames.iter().any(|f| f.path == path)
    }

    /// Whether C:\AUTOEXEC.BAT runs, or a batch file that it started.
    pub fn runs_autoexec_bat(&self) -> bool {
        let named = |f: &Frame| {
            f.params
                .first()
                .is_some_and(|p| p.eq_ignore_ascii_case(AUTOEXEC_BAT))
        };
        self.frames.iter().any(named)
    }

    /// Run these lines next, before the rest of what is queued.
    pub fn push_lines(&mut self, lines: &[String]) {
        let lines = lines.iter().map(|l| dosstr::to_bytes(l)).collect();
        self.push(Frame::new(FrameKind::Lines, lines, vec![String::new()]));
    }

    /// Run these commands, a FOR line's, next. `by` says whose line it is.
    pub fn push_for(&mut self, lines: Vec<String>, by: Actor) {
        let lines = lines.iter().map(|l| dosstr::to_bytes(l)).collect();
        self.push(Frame::new(FrameKind::For, lines, Vec::new()).by(by));
    }

    /// Run the commands after the first of a line with pipes next, with
    /// `files` between them, which `take_expired` hands back once they have
    /// run. `by` says whose line it is.
    pub fn push_pipe(&mut self, lines: Vec<String>, files: Vec<String>, by: Actor) {
        let lines = lines.iter().map(|l| dosstr::to_bytes(&format!("@{}", l))).collect();
        self.push(Frame::new(FrameKind::Pipe, lines, files).by(by));
    }

    /// The files of the pipes that have ended, to delete.
    pub fn take_expired(&mut self) -> Vec<String> {
        std::mem::take(&mut self.expired)
    }

    /// The next line to run, if there is one, with the parameters and
    /// variables of `env` put in. Labels are skipped; a blank line comes
    /// out empty, as COMMAND.COM reads it: echoed as a prompt alone, and
    /// running nothing.
    pub fn next_line(&mut self, env: &[(String, String)]) -> Option<BatchLine> {
        let mut breaks = 0;
        loop {
            let depth = self.frames.len();
            let frame = self.frames.last_mut()?;
            let kind = frame.kind;
            let by = frame.by;
            let Some(raw) = frame.lines.get(frame.pc) else {
                self.pop();
                if self.frames.is_empty() {
                    self.echo = self.echo_before;
                }
                // An empty line, for the pipe's files to be deleted once
                // its last command has run.
                if kind == FrameKind::Pipe {
                    return Some(BatchLine {
                        text: String::new(),
                        echo: false,
                        breaks,
                        break_after: false,
                        by,
                    });
                }
                // COMMAND.COM prints CR LF when a FOR ends in a batch file
                // that goes on, with ECHO on (FORTERM in MS-DOS 4.0's
                // TFOR.ASM).
                if kind == FrameKind::For && self.echo && self.is_active() {
                    breaks += 1;
                }
                continue;
            };
            // The empty line after a batch file's last CR LF: COMMAND.COM
            // reads on to the end of the file and finds nothing. (A file
            // that ends with an empty line and a CR alone ends the same
            // way here, where COMMAND.COM reads that line.)
            let end_of_file =
                kind == FrameKind::File && frame.pc + 1 == frame.lines.len() && raw.is_empty();
            frame.pc += 1;
            // A batch file ends as COMMAND.COM reads its last line: it
            // echoes it only if ECHO is on in the file and also where it
            // goes back to, the prompt or the file that CALLed it
            // (BatchOff, which sets `suppress` when ECHO is off and then
            // restores the ECHO from before the file, and Found_EOL in
            // TBATCH.ASM).
            let echo_after = match frame.echo_before {
                Some(echo) => Some(echo),
                None if depth == 1 => Some(self.echo_before),
                None => None,
            };
            let last = frame.pc == frame.lines.len() && echo_after.is_some();
            let echo_after = echo_after.unwrap_or(true);
            let mark = frame.mark;
            let text = match frame.kind {
                FrameKind::For | FrameKind::Pipe => dosstr::from_bytes(raw),
                _ => expand(raw, &frame.params[frame.shift.min(frame.params.len())..], env),
            };
            let text = text.trim_start_matches([' ', '\t']);
            // A line taken from a batch file or a FOR: COMMAND.COM prints
            // no CR LF before the prompt after the line before it.
            if kind != FrameKind::Pipe {
                self.crlf.command_ran = false;
            }
            // A line read, a label too, ends what a reload of COMMAND.COM's
            // transient part does to the end of a batch file
            // (`CrLf::reloaded`).
            if !end_of_file {
                *self.crlf.reloaded = false;
            }
            // A marked line that comes out blank or as a label has still
            // been taken, and runs nothing.
            if mark.is_some() {
                self.reached = mark;
                // Run as at the prompt the batch files before it went back
                // to: with their ECHO OFF undone.
                if self.frames.len() == 1 {
                    self.echo = self.echo_before;
                }
            }
            if text.starts_with(':') {
                continue;
            }
            let (text, echo) = match text.strip_prefix('@') {
                Some(rest) => (rest.trim_start(), false),
                None => (text, self.echo && (!last || echo_after)),
            };
            if echo && !std::mem::take(&mut self.crlf.null_line) {
                breaks += 1;
            }
            if text.trim_end().is_empty() {
                self.crlf.null_line = true;
            }
            return Some(BatchLine {
                text: text.to_string(),
                echo,
                breaks,
                break_after: echo && end_of_file && *self.crlf.reloaded,
                by,
            });
        }
    }

    /// GOTO: go on after the label `label` in the batch file running
    /// (ending the FOR it runs from). Labels are compared by their first
    /// eight characters, in any case. False if it has no such label.
    pub fn goto(&mut self, label: &str) -> bool {
        self.drop_for_frames();
        let want = label_key(label.as_bytes());
        let Some(frame) = self.frames.last_mut() else {
            return false;
        };
        let found = frame.lines.iter().position(|line| {
            let line = trim_start(line);
            line.first() == Some(&b':') && label_key(&line[1..]) == want
        });
        match found {
            Some(i) => {
                frame.pc = i + 1;
                true
            }
            None => false,
        }
    }

    /// End the batch file running, as a GOTO to a label it hasn't does.
    pub fn end_file(&mut self) {
        self.drop_for_frames();
        self.pop();
        if self.frames.is_empty() {
            self.echo = self.echo_before;
        }
    }

    /// SHIFT: `%1` becomes `%0`, `%2` `%1` and so on, in the batch file
    /// running.
    pub fn shift(&mut self) {
        if let Some(frame) = self.frames.iter_mut().rev().find(|f| !matches!(f.kind, FrameKind::For | FrameKind::Pipe)) {
            frame.shift += 1;
        }
    }

    /// Whether a batch file (or a list of lines) runs, for the commands
    /// that only mean something in one, such as GOTO.
    pub fn running(&self) -> bool {
        !self.frames.is_empty()
    }

    /// The lines waiting to run, in the order they will (as they are in
    /// their files, blank lines left out).
    pub fn pending_lines(&self) -> Vec<String> {
        self.frames
            .iter()
            .rev()
            .flat_map(|f| f.lines[f.pc.min(f.lines.len())..].iter())
            .filter(|l| !trim_start(l).is_empty())
            .map(|l| dosstr::from_bytes(l))
            .collect()
    }

    fn push(&mut self, frame: Frame) {
        if self.frames.is_empty() {
            self.echo_before = self.echo;
        }
        self.frames.push(frame);
    }

    /// Take the top frame off, with the ECHO it began with back if it has
    /// one, and a pipe's files to delete.
    fn pop(&mut self) {
        let Some(frame) = self.frames.pop() else {
            return;
        };
        if let Some(echo) = frame.echo_before {
            self.echo = echo;
        }
        if frame.kind == FrameKind::Pipe {
            self.expired.extend(frame.params);
        }
    }

    fn insert_bottom(&mut self, frame: Frame) {
        if self.frames.is_empty() {
            self.echo_before = self.echo;
        }
        self.frames.insert(0, frame);
    }

    fn drop_for_frames(&mut self) {
        while self.frames.last().is_some_and(|f| f.kind == FrameKind::For) {
            self.frames.pop();
        }
    }
}

/// The lines of a batch file: up to its end of file mark (^Z), split at
/// CR LF, LF or CR.
fn file_lines(bytes: &[u8]) -> Vec<Vec<u8>> {
    let end = bytes.iter().position(|&b| b == 0x1A).unwrap_or(bytes.len());
    let mut lines = Vec::new();
    let mut line = Vec::new();
    let mut after_cr = false;
    for &b in &bytes[..end] {
        match b {
            b'\n' if after_cr => {}
            b'\r' | b'\n' => lines.push(std::mem::take(&mut line)),
            _ => line.push(b),
        }
        after_cr = b == b'\r';
    }
    // A file whose last line ends with a line break has one more, empty
    // line after it: COMMAND.COM reads on to the end of the file and finds
    // it, and with ECHO on shows a prompt for it (as an empty file has).
    // One whose last line runs to the end of the file has no such line.
    if !line.is_empty() || matches!(bytes[..end].last(), None | Some(b'\n')) {
        lines.push(line);
    }
    lines
}

/// `%0` (`name`) and the parameters in `args`, which spaces, tabs, commas,
/// semicolons and equals signs separate. Double quotes keep what they hold
/// together, the quotes included.
pub fn params(name: &str, args: &str) -> Vec<String> {
    let mut params = vec![name.to_string()];
    let mut param = String::new();
    let mut quoted = false;
    for c in args.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                param.push(c);
            }
            ' ' | '\t' | ',' | ';' | '=' if !quoted => {
                if !param.is_empty() {
                    params.push(std::mem::take(&mut param));
                }
            }
            _ => param.push(c),
        }
    }
    if !param.is_empty() {
        params.push(param);
    }
    params
}

/// A batch line with its parameters and variables put in: `%0` to `%9`
/// from `params` (empty past the last), `%NAME%` from `env` (empty if it
/// isn't set), and `%%` as one `%`. A `%` without a closing one goes.
fn expand(line: &[u8], params: &[String], env: &[(String, String)]) -> String {
    let mut out = Vec::with_capacity(line.len());
    let mut i = 0;
    while i < line.len() {
        if line[i] != b'%' {
            out.push(line[i]);
            i += 1;
            continue;
        }
        match line.get(i + 1) {
            Some(b'%') => {
                out.push(b'%');
                i += 2;
            }
            Some(&d @ b'0'..=b'9') => {
                if let Some(param) = params.get((d - b'0') as usize) {
                    out.extend(dosstr::to_bytes(param));
                }
                i += 2;
            }
            Some(_) => match line[i + 1..].iter().position(|&b| b == b'%') {
                Some(len) => {
                    let name = dosstr::from_bytes(&line[i + 1..i + 1 + len]);
                    if let Some((_, value)) = env.iter().find(|(n, _)| n.eq_ignore_ascii_case(&name)) {
                        out.extend(dosstr::to_bytes(value));
                    }
                    i += len + 2;
                }
                None => i += 1,
            },
            None => i += 1,
        }
    }
    dosstr::from_bytes(&out)
}

fn trim_start(line: &[u8]) -> &[u8] {
    let start = line.iter().position(|b| !matches!(b, b' ' | b'\t')).unwrap_or(line.len());
    &line[start..]
}

/// What GOTO compares of a label: its first eight characters, up to a
/// space or separator, in upper case.
fn label_key(label: &[u8]) -> Vec<u8> {
    let label = trim_start(label);
    let label = label.strip_prefix(b":").unwrap_or(label);
    label
        .iter()
        .take_while(|b| !matches!(b, b' ' | b'\t' | b',' | b';' | b'=' | b'+'))
        .take(8)
        .map(u8::to_ascii_uppercase)
        .collect()
}

crate::state_enum!(FrameKind { FrameKind::File, FrameKind::Lines, FrameKind::For, FrameKind::Pipe });

/// The CPU section's version that first keeps `Frame::echo_before`
/// (savestate/machine.rs).
const ECHO_SAVED: u16 = 4;

// The debugger's marks and the files' whole paths are the session's: a
// frame loaded has none.
impl State for Frame {
    fn save(&self, w: &mut Writer) {
        let Self {
            kind,
            lines,
            pc,
            params,
            path: _,
            shift,
            mark: _,
            echo_before,
            by: _,
        } = self;
        kind.save(w);
        lines.save(w);
        pc.save(w);
        params.save(w);
        shift.save(w);
        echo_before.save(w);
    }
    fn load(&mut self, r: &mut Reader) -> Result<()> {
        let Self {
            kind,
            lines,
            pc,
            params,
            path,
            shift,
            mark,
            echo_before,
            by,
        } = self;
        kind.load(r)?;
        lines.load(r)?;
        pc.load(r)?;
        params.load(r)?;
        shift.load(r)?;
        *mark = None;
        path.clear();
        // An older CPU section has no ECHO in the frames: a batch file
        // CALLed in such a state leaves ECHO as it is when it ends, as
        // rust-dos did then. Bytes outside a section are in this
        // rust-dos's own layout.
        *echo_before = None;
        if r.version().is_none_or(|v| v >= ECHO_SAVED) {
            echo_before.load(r)?;
        }
        *by = Actor::Guest;
        let own = self.own_text();
        if HOST_LINES.with(|lines| lines.borrow().contains(&own)) {
            self.by = Actor::Host;
        }
        Ok(())
    }
}
// `dispatching` is only set while a line runs, never between; a state
// loaded leaves the files of the pipes that ended before it.
crate::state_fields!(Batch { frames, echo, echo_before } skip { dispatching, expired, reached, crlf });

impl Default for Frame {
    fn default() -> Self {
        Frame::new(FrameKind::Lines, Vec::new(), Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> Vec<(String, String)> {
        vec![("PATH".into(), "C:\\DOS".into()), ("GAME".into(), "KEEN".into())]
    }

    fn run_all(batch: &mut Batch) -> Vec<String> {
        std::iter::from_fn(|| batch.next_line(&env())).map(|l| l.text).collect()
    }

    #[test]
    fn parameters_and_variables_are_put_in() {
        let mut batch = Batch::default();
        batch.append_file("GO", b"echo %0 %1 %2 [%3]\r\necho %GAME% %path% %NONE%.\r\necho 100%% %\r\necho 50% off\r\n", "a b,c");
        // The last, empty line is the one after the file's last CR LF.
        assert_eq!(
            run_all(&mut batch),
            [
                "echo GO a b [c]",
                "echo KEEN C:\\DOS .",
                "echo 100% ",
                "echo 50 off",
                ""
            ]
        );
    }

    #[test]
    fn blank_lines_labels_and_the_end_of_file_mark() {
        let mut batch = Batch::default();
        batch.append_file(
            "X",
            b"\r\n  \r\n:start\r\n:: comment\r\n  echo one\nrem two\recho three\x1Aecho junk",
            "",
        );
        assert_eq!(
            run_all(&mut batch),
            ["", "", "echo one", "rem two", "echo three"]
        );
        assert!(!batch.is_active());
    }

    #[test]
    fn echoed_lines_come_after_a_cr_lf_unless_the_line_before_was_empty() {
        let mut batch = Batch::default();
        batch.append_file("X", b"echo a\r\n\r\necho b\r\n@echo c\r\necho d", "");
        let lines: Vec<(String, bool, usize)> = std::iter::from_fn(|| batch.next_line(&[]))
            .map(|l| (l.text, l.echo, l.breaks))
            .collect();
        let expected = [
            ("echo a", true, 1),
            ("", true, 1),
            ("echo b", true, 0),
            ("echo c", false, 0),
            ("echo d", true, 1),
        ];
        assert_eq!(lines, expected.map(|(t, e, b)| (t.to_string(), e, b)));
        // A file without CR LF after its last line has no empty line after it.
        assert!(!batch.is_active());
    }

    #[test]
    fn at_hides_a_line_and_echo_comes_back_when_the_batch_ends() {
        let mut batch = Batch::default();
        batch.append_lines(["@echo off", "dir"], Actor::Host);
        assert_eq!(
            batch.next_line(&[]),
            Some(BatchLine {
                text: "echo off".into(),
                echo: false,
                breaks: 0,
                break_after: false,
                by: Actor::Host,
            })
        );
        batch.echo = false;
        assert_eq!(
            batch.next_line(&[]),
            Some(BatchLine {
                text: "dir".into(),
                echo: false,
                breaks: 0,
                break_after: false,
                by: Actor::Host,
            })
        );
        assert_eq!(batch.next_line(&[]), None);
        assert!(batch.echo, "ECHO is on again at the prompt");
    }

    #[test]
    fn chaining_replaces_and_call_returns() {
        let mut batch = Batch::default();
        batch.append_lines(["first", "GO", "never"], Actor::Host);
        batch.append_lines(["later"], Actor::Host);
        assert_eq!(batch.next_line(&[]).unwrap().text, "first");
        assert_eq!(batch.next_line(&[]).unwrap().text, "GO");
        batch.dispatching = true;
        batch.start_file("GO", b"in go\r\nCALL SUB\r\nafter sub\r\n", "", false);
        batch.dispatching = false;
        assert_eq!(batch.next_line(&[]).unwrap().text, "in go");
        assert_eq!(batch.next_line(&[]).unwrap().text, "CALL SUB");
        batch.dispatching = true;
        batch.start_file("SUB", b"in sub %1\r\n", "x", true);
        batch.dispatching = false;
        assert_eq!(
            run_all(&mut batch),
            ["in sub x", "", "after sub", "", "later"]
        );
    }

    #[test]
    fn echo_comes_back_after_a_batch_file_with_echo_off_chains_to_another() {
        let mut batch = Batch::default();
        batch.append_lines(["T2"], Actor::Host);
        assert_eq!(batch.next_line(&[]).unwrap().text, "T2");
        batch.dispatching = true;
        batch.start_file("T2", b"echo off\r\nT3\r\n", "", false);
        batch.dispatching = false;
        assert_eq!(batch.next_line(&[]).unwrap().text, "echo off");
        batch.echo = false;
        assert_eq!(batch.next_line(&[]).unwrap().text, "T3");
        batch.dispatching = true;
        batch.start_file("T3", b"echo three\r\n", "", false);
        batch.dispatching = false;
        assert_eq!(run_all(&mut batch), ["echo three", ""]);
        assert!(batch.echo, "ECHO is on again at the prompt");
    }

    /// Start the batch file `name` from the line running, as COMMAND.COM
    /// does for `name` (`call` false) or `CALL name`.
    fn start(batch: &mut Batch, name: &str, bytes: &[u8], call: bool) {
        batch.dispatching = true;
        batch.start_file(name, bytes, "", call);
        batch.dispatching = false;
    }

    /// The next line, and whether it is echoed, running ECHO OFF and ECHO
    /// ON as the shell does.
    fn step(batch: &mut Batch) -> (String, bool) {
        let line = batch.next_line(&[]).unwrap();
        match line.text.to_ascii_lowercase().as_str() {
            "echo off" => batch.echo = false,
            "echo on" => batch.echo = true,
            _ => {}
        }
        (line.text, line.echo)
    }

    #[test]
    fn echo_comes_back_when_a_called_batch_file_with_echo_off_ends() {
        let mut batch = Batch::default();
        batch.append_file("T1", b"call t2\r\necho back in t1\r\n", "");
        assert_eq!(step(&mut batch), ("call t2".into(), true));
        start(&mut batch, "T2", b"@echo off\r\necho in t2\r\n", true);
        assert_eq!(step(&mut batch), ("echo off".into(), false));
        assert_eq!(step(&mut batch), ("echo in t2".into(), false));
        assert_eq!(step(&mut batch), ("".into(), false));
        assert_eq!(step(&mut batch), ("echo back in t1".into(), true));
        assert!(batch.echo);
    }

    #[test]
    fn each_called_batch_file_gives_back_the_echo_it_began_with() {
        let mut batch = Batch::default();
        batch.append_file("T1", b"call t2\r\necho t1\r\n", "");
        assert_eq!(step(&mut batch), ("call t2".into(), true));
        start(
            &mut batch,
            "T2",
            b"echo off\r\ncall t3\r\necho t2\r\n",
            true,
        );
        assert_eq!(step(&mut batch), ("echo off".into(), true));
        assert_eq!(step(&mut batch), ("call t3".into(), false));
        start(&mut batch, "T3", b"echo on\r\necho t3\r\n", true);
        assert_eq!(step(&mut batch), ("echo on".into(), false));
        assert_eq!(step(&mut batch), ("echo t3".into(), true));
        // The end of T3, echoed only if ECHO is on where it goes back to.
        assert_eq!(step(&mut batch), ("".into(), false));
        assert_eq!(step(&mut batch), ("echo t2".into(), false));
        assert_eq!(step(&mut batch), ("".into(), false));
        assert_eq!(step(&mut batch), ("echo t1".into(), true));
        assert_eq!(step(&mut batch), ("".into(), true));
        assert_eq!(batch.next_line(&[]), None);
        assert!(batch.echo);
    }

    #[test]
    fn a_batch_file_chained_from_a_called_one_gives_back_the_caller_s_echo() {
        let mut batch = Batch::default();
        let t1 = b"@echo off\r\ncall t2\r\necho t1\r\necho on\r\ncall t2\r\necho t1\r\n";
        batch.append_file("T1", t1, "");
        assert_eq!(step(&mut batch), ("echo off".into(), false));
        assert_eq!(step(&mut batch), ("call t2".into(), false));
        // T2 turns ECHO on and chains to T3, which starts with it on.
        start(&mut batch, "T2", b"echo on\r\nt3\r\n", true);
        assert_eq!(step(&mut batch), ("echo on".into(), false));
        assert_eq!(step(&mut batch), ("t3".into(), true));
        start(&mut batch, "T3", b"echo t3\r\n", false);
        assert_eq!(step(&mut batch), ("echo t3".into(), true));
        assert_eq!(step(&mut batch), ("".into(), false));
        assert_eq!(step(&mut batch), ("echo t1".into(), false));
        assert_eq!(step(&mut batch), ("echo on".into(), false));
        assert_eq!(step(&mut batch), ("call t2".into(), true));
        // Called with ECHO on, T2 turns it off and chains to T3.
        start(&mut batch, "T2", b"@echo off\r\nt3\r\n", true);
        assert_eq!(step(&mut batch), ("echo off".into(), false));
        assert_eq!(step(&mut batch), ("t3".into(), false));
        start(&mut batch, "T3", b"echo t3\r\n", false);
        assert_eq!(step(&mut batch), ("echo t3".into(), false));
        assert_eq!(step(&mut batch), ("".into(), false));
        assert_eq!(step(&mut batch), ("echo t1".into(), true));
    }

    #[test]
    fn the_last_line_of_a_called_batch_file_is_echoed_only_with_echo_on_in_the_caller() {
        let mut batch = Batch::default();
        batch.append_file("T1", b"@echo off\r\ncall t2\r\necho t1\r\n", "");
        assert_eq!(step(&mut batch), ("echo off".into(), false));
        assert_eq!(step(&mut batch), ("call t2".into(), false));
        // Its last line has no CR LF: BatchOff puts the caller's ECHO OFF
        // back before COMMAND.COM decides whether to echo it.
        start(&mut batch, "T2", b"echo on\r\necho t2\r\necho last", true);
        assert_eq!(step(&mut batch), ("echo on".into(), false));
        assert_eq!(step(&mut batch), ("echo t2".into(), true));
        assert_eq!(step(&mut batch), ("echo last".into(), false));
        assert_eq!(step(&mut batch), ("echo t1".into(), false));
        assert!(!batch.echo);
    }

    #[test]
    fn a_frame_keeps_the_echo_it_began_with_in_a_state() {
        let lines = vec![b"echo".to_vec()];
        let mut frame = Frame::new(FrameKind::File, lines, vec!["T2".into()]);
        frame.echo_before = Some(false);
        let mut w = Writer::new();
        w.section(b"CPU ", 4, |w| frame.save(w));
        let mut loaded = Frame::default();
        let mut r = Reader::new(&w.buf);
        loaded
            .load(&mut r.section_of(b"CPU ", &[3, 4]).unwrap())
            .unwrap();
        assert_eq!(loaded.echo_before, Some(false));
        assert_eq!(loaded.lines, frame.lines);
        // Version 3 has the frame without it.
        let mut w = Writer::new();
        w.section(b"CPU ", 3, |w| {
            frame.kind.save(w);
            frame.lines.save(w);
            frame.pc.save(w);
            frame.params.save(w);
            frame.shift.save(w);
        });
        let mut r = Reader::new(&w.buf);
        let mut section = r.section_of(b"CPU ", &[3, 4]).unwrap();
        loaded.load(&mut section).unwrap();
        assert!(section.is_empty());
        assert_eq!(loaded.echo_before, None);
        assert_eq!(loaded.params, frame.params);
    }

    #[test]
    fn a_marked_line_is_reached_after_the_batch_file_before_it() {
        let mut batch = Batch::default();
        batch.append_file("AUTOEXEC", b"echo one\r\nGO\r\n", "");
        batch.append_marked("PROBE.COM", 7);
        assert_eq!(batch.next_line(&[]).unwrap().text, "echo one");
        assert_eq!(batch.next_line(&[]).unwrap().text, "GO");
        // A batch file the last line chains to runs before the mark too.
        batch.dispatching = true;
        batch.start_file("GO", b"in go\r\n\r\n:end\r\n", "", false);
        batch.dispatching = false;
        assert_eq!(batch.next_line(&[]).unwrap().text, "in go");
        // Its empty line, and the one after its last CR LF.
        assert_eq!(batch.next_line(&[]).unwrap().text, "");
        assert_eq!(batch.next_line(&[]).unwrap().text, "");
        assert_eq!(batch.reached, None);
        assert_eq!(batch.next_line(&[]).unwrap().text, "PROBE.COM");
        assert_eq!(batch.reached, Some(7));
        assert!(!batch.is_active());
    }

    #[test]
    fn a_marked_line_is_echoed_as_at_the_prompt_after_the_batch_file() {
        let mut batch = Batch::default();
        batch.append_file("AUTOEXEC", b"@echo off
PROBE.COM
", "");
        batch.append_marked("TARGET.COM", 1);
        assert_eq!(batch.next_line(&[]).unwrap().text, "echo off");
        batch.echo = false;
        assert!(
            !batch.next_line(&[]).unwrap().echo,
            "PROBE.COM under ECHO OFF"
        );
        assert!(
            !batch.next_line(&[]).unwrap().echo,
            "the empty line after its last CR LF"
        );
        let line = batch.next_line(&[]).unwrap();
        assert_eq!((line.text.as_str(), line.echo), ("TARGET.COM", true));
    }

    #[test]
    fn a_marked_line_that_expands_to_nothing_is_still_reached() {
        let mut batch = Batch::default();
        batch.append_marked("%NONE%", 3);
        assert_eq!(batch.next_line(&[]).unwrap().text, "");
        assert_eq!(batch.reached, Some(3));
        assert!(batch.next_line(&[]).is_none());
    }

    #[test]
    fn goto_finds_labels_by_their_first_eight_characters() {
        let mut batch = Batch::default();
        batch.append_file("X", b"goto end\r\necho skipped\r\n:LOOP\r\n:endofthefile here\r\necho last\r\n", "");
        assert_eq!(batch.next_line(&[]).unwrap().text, "goto end");
        assert!(!batch.goto("nowhere"));
        assert!(batch.goto(":endofthe"));
        assert_eq!(run_all(&mut batch), ["echo last", ""]);
    }

    #[test]
    fn shift_moves_the_parameters_along() {
        let mut batch = Batch::default();
        batch.append_file("X", b"a %0 %1\r\nb %0 %1 %9\r\n", "one two");
        assert_eq!(batch.next_line(&[]).unwrap().text, "a X one");
        batch.shift();
        assert_eq!(batch.next_line(&[]).unwrap().text, "b one two ");
    }

    #[test]
    fn parameters_split_at_dos_separators_and_keep_quotes_together() {
        assert_eq!(params("X", " a,b;c=d  \"e f\" g"), ["X", "a", "b", "c", "d", "\"e f\"", "g"]);
    }

    #[test]
    fn code_page_437_bytes_come_through() {
        let mut batch = Batch::default();
        batch.append_file("X", b"echo \xC9\xCD\xBB %1\r\n", "\u{84}");
        assert_eq!(
            dosstr::to_bytes(&batch.next_line(&[]).unwrap().text),
            b"echo \xC9\xCD\xBB \x84"
        );
        // Lines from the host's text, as a configuration's [autoexec] has
        // them, run as the bytes that show them.
        let mut batch = Batch::default();
        batch.append_lines(["echo ╔═╗ ä"], Actor::Host);
        assert_eq!(
            dosstr::to_bytes(&batch.next_line(&[]).unwrap().text),
            b"echo \xC9\xCD\xBB \x84"
        );
    }

    #[test]
    fn a_pipe_runs_its_commands_unechoed_then_hands_its_files_back() {
        let mut batch = Batch::default();
        batch.append_lines(["first", "last"], Actor::Host);
        assert_eq!(batch.next_line(&env()).unwrap().text, "first");
        batch.push_pipe(
            vec!["SORT <A".into(), "MORE <B".into()],
            vec!["A".into(), "B".into()],
            Actor::Guest,
        );
        let line = batch.next_line(&env()).unwrap();
        assert_eq!((line.text.as_str(), line.echo), ("SORT <A", false));
        // A batch file the pipe runs comes back to it.
        batch.dispatching = true;
        batch.start_file("X.BAT", b"x", "", false);
        batch.dispatching = false;
        assert_eq!(run_all(&mut batch)[..2], ["x", "MORE <B"]);
        assert_eq!(batch.take_expired(), ["A", "B"]);
        assert!(!batch.is_active());

        batch.push_pipe(vec!["MORE <C".into()], vec!["C".into()], Actor::Guest);
        batch.clear();
        assert_eq!(batch.take_expired(), ["C"]);
    }
}
