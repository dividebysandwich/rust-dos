//! The built-in Windows' MSXML (MSXML.DLL): a Win32 program makes
//! Microsoft.XMLDOM's document, as Etherlords does, loads the probe's
//! document with loadXML, and reads what Windows 98 SE gives for it
//! (fixtures/probe-msxml-dom): an element's text with the white space
//! around it, attributes there and missing, selectNodes and
//! selectSingleNode, a node list's items, the xml of the root, and after
//! XML that isn't a document the parse error and the emptied document.
//! The program is made as in win32_d3d_tests.rs, whose helpers it uses.

use super::win32_d3d_tests::{
    Arg, Calls, DONE, finish, machine_toadforce_on, peek, program, put, put32, results,
    run_until_done,
};
use iced_x86::code_asm::*;
use rust_dos::config::WindowsVersion;
use rust_dos::cpu::Cpu;

// The data's layout. DONE and the results' place are the helpers'.
const DOC: u32 = 0x00;
const ROOT: u32 = 0x04;
const POINT: u32 = 0x08;
const LIST: u32 = 0x0C;
const NONE: u32 = 0x10;
const ERROR: u32 = 0x14;
const EMPTY: u32 = 0x18;
const ASYNC: u32 = 0x1C;
const LOADED: u32 = 0x20;
const FAILED: u32 = 0x24;
const TEXT: u32 = 0x28;
const LENGTH: u32 = 0x2C;
const XML: u32 = 0x30;
const CODE: u32 = 0x34;
const REASON: u32 = 0x38;
const LINEPOS: u32 = 0x3C;
const FILEPOS: u32 = 0x40;
const MISSING_NODE: u32 = 0x44;
const SRC_TEXT: u32 = 0x48;
const CALLS: u32 = 0x4C;
const CLSID: u32 = 0x100;
const IID_DOCUMENT: u32 = 0x110;
const NAME_VALUE: u32 = 0x120;
const MISSING_VALUE: u32 = 0x130;
const PROG_ID: u32 = 0x200;
// BSTRs: the length in bytes, then the characters, the pointer to them.
const GOOD: u32 = 0x400;
const BAD: u32 = 0x800;
const S_POINT: u32 = 0x880;
const S_NAME: u32 = 0x8C0;
const S_NOSUCH: u32 = 0x900;
const S_NODES: u32 = 0x940;
const S_NOWHERE: u32 = 0x980;
const DATA_SIZE: usize = 0x2000;

// Methods' places in their vtables.
const NODE_GET_TEXT: u32 = 26;
const NODE_GET_XML: u32 = 34;
const NODE_SELECT_NODES: u32 = 36;
const NODE_SELECT_SINGLE_NODE: u32 = 37;
const DOC_GET_DOCUMENT_ELEMENT: u32 = 45;
const DOC_GET_PARSE_ERROR: u32 = 60;
const DOC_GET_ASYNC: u32 = 62;
const DOC_LOAD_XML: u32 = 65;
const ELEMENT_GET_ATTRIBUTE: u32 = 44;
const LIST_GET_ITEM: u32 = 7;
const LIST_GET_LENGTH: u32 = 8;
const ERROR_GET_ERROR_CODE: u32 = 7;
const ERROR_GET_REASON: u32 = 9;
const ERROR_GET_SRC_TEXT: u32 = 10;
const ERROR_GET_LINEPOS: u32 = 12;
const ERROR_GET_FILEPOS: u32 = 13;

const OLE32: (&str, &[&str]) = (
    "OLE32.DLL",
    &["CoInitialize", "CLSIDFromProgID", "CoCreateInstance"],
);
const CO_INITIALIZE: usize = 0;
const CLSID_FROM_PROG_ID: usize = 1;
const CO_CREATE_INSTANCE: usize = 2;

const S_FALSE: u32 = 1;
const VT_NULL: u32 = 1;
const VT_BSTR: u32 = 8;

/// The probe's document (msxprobe.c's GOOD).
const GOOD_XML: &str = "<?xml version=\"1.0\"?>\r\n\
    <root a=\"1\" b='x &amp; y'>\r\n  \
    <point name=\"Target\" teg_name=\"\"> 0.000000 0.000000 0.000000 </point>\r\n  \
    <e/>\r\n  \
    <t>  hi  <b>there</b>  x </t>\r\n  \
    <nodes><node id=\"1\"/><node id=\"2\"><b/></node></nodes>\r\n  \
    <x>&lt;&#65;&#x42;&gt;&quot;&apos;</x>\r\n\
    </root>\r\n";

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// A BSTR of `text` at `offset`: its characters are at `offset + 4`.
fn bstr(data: &mut [u8], offset: u32, text: &str) {
    put32(data, offset, 2 * text.encode_utf16().count() as u32);
    put(data, offset + 4, &wide(text));
}

fn guid(data: &mut [u8], offset: u32, d1: u32, d2: u16, d3: u16, d4: [u8; 8]) {
    put32(data, offset, d1);
    put(data, offset + 4, &d2.to_le_bytes());
    put(data, offset + 6, &d3.to_le_bytes());
    put(data, offset + 8, &d4);
}

fn data() -> Vec<u8> {
    let mut d = vec![0u8; DATA_SIZE];
    let tail = [0xB2, 0x0E, 0x00, 0xC0, 0x4F, 0x98, 0x3E, 0x60];
    guid(&mut d, IID_DOCUMENT, 0x2933_BF81, 0x7B36, 0x11D2, tail);
    put(&mut d, PROG_ID, &wide("Microsoft.XMLDOM"));
    bstr(&mut d, GOOD, GOOD_XML);
    bstr(&mut d, BAD, "<a></b>");
    bstr(&mut d, S_POINT, "point");
    bstr(&mut d, S_NAME, "name");
    bstr(&mut d, S_NOSUCH, "nosuch");
    bstr(&mut d, S_NODES, "nodes/node");
    bstr(&mut d, S_NOWHERE, "nowhere");
    // What the calls that find nothing have to leave.
    put32(&mut d, MISSING_NODE, 0x1234);
    d
}

fn msxml_program() -> (Vec<u8>, u32) {
    program(&[OLE32], &data(), |a, l| {
        let mut c = Calls { next: 0 };
        let s = |offset: u32| Arg::At(offset + 4);
        c.api(a, l, CO_INITIALIZE, &[Arg::I(0)])?;
        c.api(
            a,
            l,
            CLSID_FROM_PROG_ID,
            &[Arg::At(PROG_ID), Arg::At(CLSID)],
        )?;
        let create = [
            Arg::At(CLSID),
            Arg::I(0),
            Arg::I(1),
            Arg::At(IID_DOCUMENT),
            Arg::At(DOC),
        ];
        c.api(a, l, CO_CREATE_INSTANCE, &create)?;
        // 3: a new document loads before load returns, but says async.
        c.com(a, l, DOC, DOC_GET_ASYNC, &[Arg::At(ASYNC)])?;
        c.com(a, l, DOC, DOC_LOAD_XML, &[s(GOOD), Arg::At(LOADED)])?;
        c.com(a, l, DOC, DOC_GET_DOCUMENT_ELEMENT, &[Arg::At(ROOT)])?;
        // 6: Etherlords' point, its text and its attributes.
        let select = [s(S_POINT), Arg::At(POINT)];
        c.com(a, l, ROOT, NODE_SELECT_SINGLE_NODE, &select)?;
        c.com(a, l, POINT, NODE_GET_TEXT, &[Arg::At(TEXT)])?;
        let get = [s(S_NAME), Arg::At(NAME_VALUE)];
        c.com(a, l, POINT, ELEMENT_GET_ATTRIBUTE, &get)?;
        let get = [s(S_NOSUCH), Arg::At(MISSING_VALUE)];
        c.com(a, l, POINT, ELEMENT_GET_ATTRIBUTE, &get)?;
        // 10: a list, an item past its end, a pattern with no match.
        c.com(a, l, ROOT, NODE_SELECT_NODES, &[s(S_NODES), Arg::At(LIST)])?;
        c.com(a, l, LIST, LIST_GET_LENGTH, &[Arg::At(LENGTH)])?;
        c.com(a, l, LIST, LIST_GET_ITEM, &[Arg::I(2), Arg::At(NONE)])?;
        let select = [s(S_NOWHERE), Arg::At(MISSING_NODE)];
        c.com(a, l, ROOT, NODE_SELECT_SINGLE_NODE, &select)?;
        c.com(a, l, ROOT, NODE_GET_XML, &[Arg::At(XML)])?;
        // 15: XML that isn't a document.
        c.com(a, l, DOC, DOC_LOAD_XML, &[s(BAD), Arg::At(FAILED)])?;
        c.com(a, l, DOC, DOC_GET_PARSE_ERROR, &[Arg::At(ERROR)])?;
        c.com(a, l, ERROR, ERROR_GET_ERROR_CODE, &[Arg::At(CODE)])?;
        c.com(a, l, ERROR, ERROR_GET_REASON, &[Arg::At(REASON)])?;
        c.com(a, l, ERROR, ERROR_GET_LINEPOS, &[Arg::At(LINEPOS)])?;
        c.com(a, l, ERROR, ERROR_GET_FILEPOS, &[Arg::At(FILEPOS)])?;
        c.com(a, l, ERROR, ERROR_GET_SRC_TEXT, &[Arg::At(SRC_TEXT)])?;
        c.com(a, l, DOC, DOC_GET_DOCUMENT_ELEMENT, &[Arg::At(EMPTY)])?;
        a.mov(dword_ptr(l.at(CALLS)), c.next as i32)?;
        finish(a, l)
    })
}

/// The 16-bit characters at `lin` up to their 0.
fn peek_wide(cpu: &Cpu, lin: u32) -> String {
    let mut units = Vec::new();
    for i in 0.. {
        let at = lin + 2 * i;
        let unit = (peek(cpu, at & !3) >> (8 * (at & 3))) as u16;
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    String::from_utf16_lossy(&units)
}

#[test]
fn the_xml_dom_reads_a_document_as_windows_98_se_does() {
    let (exe, data) = msxml_program();
    let mut cpu = machine_toadforce_on("msxml_dom", exe, WindowsVersion::Win98Se);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + DONE), 1);
    let r = results(&cpu, data, peek(&cpu, data + CALLS));
    let at = |offset| data + offset;
    let text = |offset| peek_wide(&cpu, peek(&cpu, data + offset));
    for i in [
        0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 14, 16, 17, 18, 19, 20, 21,
    ] {
        assert_eq!(r[i], 0, "call {i}: {r:X?}");
    }
    // CLSID_DOMDocument, {2933BF90-7B36-11D2-B20E-00C04F983E60}.
    assert_eq!(peek(&cpu, at(CLSID)), 0x2933_BF90);
    assert_eq!(peek(&cpu, at(ASYNC)) & 0xFFFF, 0xFFFF);
    assert_eq!(peek(&cpu, at(LOADED)) & 0xFFFF, 0xFFFF);
    // The text has the white space around it cut off.
    assert_eq!(text(TEXT), "0.000000 0.000000 0.000000");
    assert_eq!(peek(&cpu, at(NAME_VALUE)) & 0xFFFF, VT_BSTR);
    assert_eq!(text(NAME_VALUE + 8), "Target");
    assert_eq!(r[9], S_FALSE, "an attribute it doesn't have");
    assert_eq!(peek(&cpu, at(MISSING_VALUE)) & 0xFFFF, VT_NULL);
    assert_eq!(peek(&cpu, at(LENGTH)), 2);
    assert_eq!(r[12], S_FALSE, "an item past the end");
    assert_eq!(peek(&cpu, at(NONE)), 0);
    assert_eq!(r[13], S_FALSE, "a pattern that finds nothing");
    assert_eq!(peek(&cpu, at(MISSING_NODE)), 0x1234, "left as it was");
    assert_eq!(
        text(XML),
        "<root a=\"1\" b=\"x &amp; y\">\r\n\t<point name=\"Target\" teg_name=\"\"> \
         0.000000 0.000000 0.000000 </point>\r\n\t<e/>\r\n\t<t>  hi  <b>there</b>  x </t>\
         \r\n\t<nodes><node id=\"1\"/><node id=\"2\"><b/></node></nodes>\r\n\t\
         <x>&lt;AB&gt;\"'</x>\r\n</root>"
    );
    assert_eq!(r[15], S_FALSE, "XML that isn't a document");
    assert_eq!(peek(&cpu, at(FAILED)) & 0xFFFF, 0);
    assert_eq!(peek(&cpu, at(CODE)), 0xC00C_E56D);
    assert_eq!(
        text(REASON),
        "End tag 'b' does not match the start tag 'a'.\r\n"
    );
    assert_eq!(peek(&cpu, at(LINEPOS)), 6);
    assert_eq!(peek(&cpu, at(FILEPOS)), 5);
    assert_eq!(text(SRC_TEXT), "<a></b>");
    assert_eq!(r[22], S_FALSE, "the document is empty after it");
    assert_eq!(peek(&cpu, at(EMPTY)), 0);
}
