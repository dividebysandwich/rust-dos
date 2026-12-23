//! OLESVR.DLL, the OLE 1 server library, for 16-bit programs, with no
//! client. The results are the ones fixtures/probe-win16-olesvr shows on
//! Windows 98 SE, but for a revoked server's handle, which gives
//! OLE_ERROR_HANDLE by our choice. The programs end with the number of the
//! first check that failed, 0 when all held.

use crate::win16;
use win16::{CODE, Code, program, run};

const REGISTER_SERVER: u16 = 2;
const REVOKE_SERVER: u16 = 3;
const BLOCK_SERVER: u16 = 4;
const UNBLOCK_SERVER: u16 = 5;
const REGISTER_DOC: u16 = 6;
const REVOKE_DOC: u16 = 7;
/// SHELL's RegSetValue.
const REG_SET_VALUE: u16 = 5;

const OLE_ERROR_HANDLE: u16 = 18;
const OLE_ERROR_CLASS: u16 = 20;
const OLE_ERROR_SERVER_BLOCKED: u16 = 47;

/// The data segment: the callbacks' table, the server's and a document's
/// object (the table's address, then a letter), their handles, a flag,
/// and the letters of the objects whose Release was called.
const TABLE: u16 = 0x10;
const SERVER: u16 = 0x40;
const DOCUMENT: u16 = 0x48;
const HANDLE: u16 = 0x50;
const DOC_HANDLE: u16 = 0x54;
const FLAG: u16 = 0x58;
const COUNT: u16 = 0x5A;
const LOG: u16 = 0x60;

struct Test {
    code: Code,
    checks: u8,
}

impl Test {
    /// A program that starts with its Release callback, which logs its
    /// object's letter and gives an error, and points both objects at a
    /// table with it.
    fn new() -> Test {
        let mut code = Code::new();
        code.emit(&[0xEB, 0x00]); // jmp short over the callback
        let release = code.here();
        code.emit(&[0x55, 0x8B, 0xEC, 0x56]) // push bp; mov bp,sp; push si
            .emit(&[0xC4, 0x5E, 0x06]) // les bx,[bp+6]
            .emit(&[0x26, 0x8A, 0x47, 0x04]) // mov al,es:[bx+4]
            .emit(&[0x26, 0x8B, 0x36, COUNT as u8, 0]) // mov si,es:[COUNT]
            .emit(&[0x26, 0x88, 0x44, LOG as u8]) // mov es:[si+LOG],al
            .emit(&[0x26, 0xFF, 0x06, COUNT as u8, 0]) // inc word es:[COUNT]
            .emit(&[0xB8, 19, 0]) // mov ax,OLE_ERROR_GENERIC
            .emit(&[0x5E, 0x5D, 0xCA, 0x04, 0x00]); // pop si; pop bp; retf 4
        code.bytes[1] = (code.here() - release) as u8;
        let mut test = Test { code, checks: 0 };
        test.set(TABLE + 20, release);
        let at = (TABLE + 22) as u8;
        test.code.emit(&[0x8C, 0x0E, at, 0]); // mov [TABLE+22],cs
        for (object, letter) in [(SERVER, b'S'), (DOCUMENT, b'D')] {
            test.set(object, TABLE);
            test.code.emit(&[0x8C, 0x1E, object as u8 + 2, 0]); // mov [object+2],ds
            test.set(object + 4, letter as u16);
        }
        test
    }

    /// mov word [at],value.
    fn set(&mut self, at: u16, value: u16) {
        let ([a, b], [c, d]) = (at.to_le_bytes(), value.to_le_bytes());
        self.code.emit(&[0xC7, 0x06, a, b, c, d]);
    }

    /// push ds; push at.
    fn push_data(&mut self, at: u16) {
        self.code.emit(&[0x1E]).push(at);
    }

    /// push dword [at].
    fn push_dword(&mut self, at: u16) {
        self.code
            .emit(&[0xFF, 0x36, at as u8 + 2, 0, 0xFF, 0x36, at as u8, 0]);
    }

    /// A far pointer to `text`, which is put in the code.
    fn push_text(&mut self, text: &[u8]) {
        self.code.emit(&[0xEB, text.len() as u8 + 1]);
        let at = self.code.here();
        self.code.emit(text).emit(&[0]).push_far(at);
    }

    /// Ends the program unless the word the last code left in AX is
    /// `value`.
    fn expect(&mut self, value: u16) {
        self.checks += 1;
        let [lo, hi] = value.to_le_bytes();
        self.code.emit(&[0x3D, lo, hi, 0x74, 0x06]); // cmp ax,value; je
        self.code.emit(&[0xB0, self.checks, 0xB4, 0x4C, 0xCD, 0x21]);
    }

    /// The same for the word at `at`.
    fn expect_at(&mut self, at: u16, value: u16) {
        self.code.emit(&[0xA1, at as u8, 0]); // mov ax,[at]
        self.expect(value);
    }

    /// RegSetValue(HKEY_CLASSES_ROOT, key, REG_SZ, "a.exe", 5).
    fn set_key(&mut self, key: &[u8]) {
        self.code.push(0).push(1);
        self.push_text(key);
        self.code.push(0).push(1);
        self.push_text(b"a.exe");
        self.code.push(0).push(5).call("SHELL", REG_SET_VALUE);
        self.expect(0);
    }

    fn register(&mut self, class: &[u8], result: u16) {
        self.push_text(class);
        self.push_data(SERVER);
        self.push_data(HANDLE);
        self.code.push(0).push(0).call("OLESVR", REGISTER_SERVER);
        self.expect(result);
    }

    /// The function `ordinal` of the handle at `at`.
    fn call(&mut self, ordinal: u16, at: u16, result: u16) {
        self.push_dword(at);
        self.code.call("OLESVR", ordinal);
        self.expect(result);
    }

    fn run(mut self, name: &str) {
        self.code.emit(&[0xB0, 0]).exit_al();
        let (exit, log) = run(name, program(&self.code, CODE));
        assert_eq!(exit, 0, "{log}");
    }
}

#[test]
fn a_server_registers_and_its_revoking_calls_release() {
    let mut t = Test::new();
    t.set_key(b"RdOle\\protocol\\StdFileEditing\\server");
    t.register(b"RdOle", 0);
    t.call(BLOCK_SERVER, HANDLE, 0);
    t.call(BLOCK_SERVER, HANDLE, OLE_ERROR_SERVER_BLOCKED);
    t.set(FLAG, 7);
    t.push_dword(HANDLE);
    t.push_data(FLAG);
    t.code.call("OLESVR", UNBLOCK_SERVER);
    t.expect(0);
    t.expect_at(FLAG, 0);

    for _ in 0..2 {
        t.push_dword(HANDLE);
        t.push_text(b"one.doc");
        t.push_data(DOCUMENT);
        t.push_data(DOC_HANDLE);
        t.code.call("OLESVR", REGISTER_DOC);
        t.expect(0);
    }
    // The second document's Release, its server's, then the first's and
    // the server's, inside the calls. Their results don't matter.
    t.call(REVOKE_DOC, DOC_HANDLE, 0);
    t.expect_at(LOG, u16::from_le_bytes(*b"DS"));
    t.call(REVOKE_DOC, DOC_HANDLE, OLE_ERROR_HANDLE);
    t.call(REVOKE_SERVER, HANDLE, 0);
    t.expect_at(LOG + 2, u16::from_le_bytes(*b"DS"));
    t.expect_at(COUNT, 4);
    t.call(REVOKE_SERVER, HANDLE, OLE_ERROR_HANDLE);
    t.run("olesvr_server");
}

#[test]
fn a_class_needs_the_command_line_of_its_server() {
    // A key of the class's own isn't enough for the 16-bit library, as it
    // is for OLESVR32. The handle is left alone.
    let mut t = Test::new();
    t.set_key(b"RdOleBare");
    t.set(HANDLE, 7);
    t.register(b"RdOleBare", OLE_ERROR_CLASS);
    t.expect_at(HANDLE, 7);
    t.set_key(b"RdOleOther\\protocol\\StdExecute\\server");
    t.register(b"RdOleOther", OLE_ERROR_CLASS);
    t.run("olesvr_class");
}
