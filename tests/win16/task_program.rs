//! A builder for Windows 3.1 programs that start others, find their
//! windows and send them messages. The programs are made byte by byte
//! (tests/common/win16).

use crate::win16;

use win16::{CODE, Code, program, program_named};

/// KERNEL's ordinals.
pub const YIELD: u16 = 29;
pub const DIRECTED_YIELD: u16 = 150;
const WIN_EXEC: u16 = 166;

/// USER's ordinals.
const CREATE_WINDOW: u16 = 41;
const FIND_WINDOW: u16 = 50;
pub const SEND_MESSAGE: u16 = 111;
const CALL_WINDOW_PROC: u16 = 122;
const GET_CLASS_LONG: u16 = 131;
const SET_WINDOW_LONG: u16 = 136;
pub const GET_WINDOW_TASK: u16 = 224;

const GWL_WNDPROC: u16 = 0xFFFC;
const GCL_WNDPROC: u16 = 0xFFE8;

/// A program's code, and the strings that go after it.
#[derive(Default)]
pub struct Program {
    pub code: Code,
    /// Where the code pushes a string's offset, and the string.
    strings: Vec<(u16, &'static [u8])>,
}

impl Program {
    /// Push the far pointer to `text` (NUL-terminated).
    pub fn push_string(&mut self, text: &'static [u8]) {
        self.strings.push((self.code.here() + 2, text));
        self.code.push_far(0);
    }

    /// A hidden STATIC window titled `title`, in AX.
    pub fn create_window(&mut self, title: &'static [u8]) {
        self.push_string(b"STATIC\0");
        self.push_string(title);
        self.code
            .push(0x8000) // WS_POPUP
            .push(0);
        for v in [0, 0, 10, 10] {
            self.code.push(v);
        }
        self.code
            .push(0) // no parent
            .push(0) // no menu
            .push(0) // instance
            .push(0)
            .push(0) // no parameter
            .call("USER", CREATE_WINDOW);
    }

    /// FindWindow("STATIC", `title`), in AX.
    pub fn find_window(&mut self, title: &'static [u8]) {
        self.push_string(b"STATIC\0");
        self.push_string(title);
        self.code.call("USER", FIND_WINDOW);
    }

    /// `find_window`, which ends the program with exit code F1h when the
    /// window isn't there. A send that follows finds its receiver alive.
    pub fn need_window(&mut self, title: &'static [u8]) {
        self.find_window(title);
        self.code
            .emit(&[
                0x0B, 0xC0, // or ax,ax
                0x75, 0x06, // jnz found
                0xB0, 0xF1, // mov al,0F1h
            ])
            .exit_al();
    }

    /// Room for a MSG on the stack, its offset in DI.
    pub fn msg_space(&mut self) {
        self.code.emit(&[
            0x83, 0xEC, 0x12, // sub sp,18
            0x8B, 0xFC, // mov di,sp
        ]);
    }

    /// Push the far pointer to the MSG at SS:DI.
    pub fn push_msg(&mut self) {
        self.code.emit(&[0x16, 0x57]); // push ss; push di
    }

    /// WinExec(`path`), then Yield until the window titled `title` is
    /// there, which is in AX then.
    pub fn start_and_wait(&mut self, path: &'static [u8], title: &'static [u8]) {
        self.push_string(path);
        self.code.push(1).call("KERNEL", WIN_EXEC);
        let wait = self.code.here();
        self.find_window(title);
        self.code.emit(&[
            0x0B, 0xC0, // or ax,ax
            0x75, 0x07, // jnz found
        ]);
        self.code.call("KERNEL", YIELD);
        let back = wait.wrapping_sub(self.code.here() + 2) as u8;
        self.code.emit(&[0xEB, back]); // jmp wait
    }

    /// DirectedYield to the task of the window titled `title`.
    pub fn yield_to_window(&mut self, title: &'static [u8]) {
        self.find_window(title);
        self.code
            .emit(&[0x50]) // push ax
            .call("USER", GET_WINDOW_TASK)
            .emit(&[0x50]) // push ax
            .call("KERNEL", DIRECTED_YIELD);
    }

    /// Send `message` to the window titled `title`, its result in DX:AX.
    pub fn send_to_window(&mut self, title: &'static [u8], message: u16) {
        self.find_window(title);
        self.code
            .emit(&[0x50]) // push ax
            .push(message)
            .push(0)
            .push(0)
            .push(0)
            .call("USER", SEND_MESSAGE);
    }

    /// Set the word at SS:`at` to `value`.
    pub fn set_word(&mut self, at: u8, value: u16) {
        let [lo, hi] = value.to_le_bytes();
        self.code.emit(&[
            0x36, 0xC7, 0x06, at, 0x00, lo, hi, // mov word [ss:at],value
        ]);
    }

    /// Keep AX at SS:`at`.
    pub fn keep_ax(&mut self, at: u8) {
        self.code.emit(&[0x36, 0xA3, at, 0x00]); // mov [ss:at],ax
    }

    /// End the program with exit code 2 unless AX is nonzero, when
    /// `nonzero` is set, or 0, when it isn't.
    pub fn need_ax(&mut self, nonzero: bool) {
        let jump = if nonzero { 0x75 } else { 0x74 };
        self.code
            .emit(&[
                0x0B, 0xC0, // or ax,ax
                jump, 0x06, // jnz or jz on
                0xB0, 0x02, // mov al,2
            ])
            .exit_al();
    }

    /// `need_ax` for the word at SS:`at`.
    pub fn need_word(&mut self, at: u8, nonzero: bool) {
        self.code.emit(&[0x36, 0xA1, at, 0x00]); // mov ax,[ss:at]
        self.need_ax(nonzero);
    }

    /// Give the window titled `title` a 16-bit window procedure: for
    /// `message` it runs `body`, whose result is DX:AX, and other
    /// messages go on to the class's procedure.
    pub fn subclass(
        &mut self,
        title: &'static [u8],
        message: u16,
        body: impl FnOnce(&mut Program),
    ) {
        self.find_window(title);
        self.code.emit(&[0x50]).push(GWL_WNDPROC); // push ax
        let proc_at = self.code.here() + 2;
        self.code.push_far(0).call("USER", SET_WINDOW_LONG);
        let over = self.code.here();
        self.code.emit(&[0xE9, 0x00, 0x00]); // jmp near over the procedure
        let proc = self.code.here();
        let [lo, hi] = message.to_le_bytes();
        self.code.emit(&[
            0x55, // push bp
            0x8B, 0xEC, // mov bp,sp
            0x81, 0x7E, 0x0C, lo, hi, // cmp word [bp+0Ch],message
            0x74, 0x03, // je mine
            0xE9, 0x00, 0x00, // jmp near pass
        ]);
        let pass_at = self.code.here() - 2;
        body(self);
        self.code.emit(&[
            0x5D, // pop bp
            0xCA, 0x0A, 0x00, // retf 0Ah
        ]);
        let pass = self.code.here();
        self.code.patch(pass_at, pass - (pass_at + 2));
        // CallWindowProc(the class's procedure, hwnd, msg, wParam,
        // lParam).
        self.code
            .emit(&[0xFF, 0x76, 0x0E]) // push [bp+0Eh] (hwnd)
            .push(GCL_WNDPROC)
            .call("USER", GET_CLASS_LONG)
            .emit(&[
                0x52, // push dx
                0x50, // push ax
                0xFF, 0x76, 0x0E, // push [bp+0Eh] (hwnd)
                0xFF, 0x76, 0x0C, // push [bp+0Ch] (msg)
                0xFF, 0x76, 0x0A, // push [bp+0Ah] (wParam)
                0xFF, 0x76, 0x08, // push [bp+8] (lParam)
                0xFF, 0x76, 0x06, // push [bp+6]
            ])
            .call("USER", CALL_WINDOW_PROC)
            .emit(&[
                0x5D, // pop bp
                0xCA, 0x0A, 0x00, // retf 0Ah
            ]);
        let end = self.code.here();
        self.code.patch(over + 1, end - (over + 3));
        self.code.patch(proc_at, proc);
    }

    /// The program's file, named `name` when it is the second program.
    pub fn build(mut self, name: Option<&str>) -> Vec<u8> {
        for (at, text) in self.strings {
            let offset = self.code.here();
            self.code.emit(text);
            self.code.patch(at, offset);
        }
        match name {
            Some(name) => program_named(name, &self.code, CODE),
            None => program(&self.code, CODE),
        }
    }
}
