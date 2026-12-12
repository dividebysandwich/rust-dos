# MSXML's DOM on Windows 98 SE

This probe was for Etherlords (2001), which reads its effects from
`Resources\Effects.xml` through the XML DOM document that
`Microsoft.XMLDOM` makes. Windows 98 SE has it in MSXML.DLL, the MSXML
2 of its Internet Explorer 5. The built-in Windows had no MSXML, so
CLSIDFromProgID failed and the game ended with "abnormal program
termination". The probe asks what Windows 98 SE's MSXML.DLL gives a
program that uses the DOM through its vtables, as the game does.

`msxprobe.c` is a Win32 program. It logs to `MSX.TXT` in its folder:

- the CLSIDs of MSXML's ProgIDs, and the registry keys of the classes,
  ProgIDs and type library that MSXML.DLL registers;
- the interfaces a document gives to QueryInterface, the DISPIDs that
  GetIDsOfNames gives for the members of each interface, and what
  Invoke gives for some;
- a new document's properties (async, validateOnParse,
  resolveExternals, preserveWhiteSpace, readyState, url, xml, text,
  documentElement, parseError);
- loadXML of a document shaped as Effects.xml is, walked with
  preserveWhiteSpace off and on: every node's name, type, value, text
  and type string, child lists and their items in and out of range,
  nextNode and reset, attributes there and missing, the xml of the
  document and of the root, getElementsByTagName and selectNodes and
  selectSingleNode with patterns that match and don't;
- a document built with createElement, setAttribute, appendChild and
  the other create methods, its xml, and save to a file;
- loadXML of XML that isn't a document (empty, unclosed, mismatched
  tags, an unquoted attribute, an undefined entity, text at the top,
  two roots, an attribute twice, a bad name, `<` in an attribute, a
  document type with no declarations), with each case's HRESULT and
  parse error fields;
- load of a file there, by its path and a relative one, of a file with
  an error, of a missing file and folder, an empty name and a number.

When its folder holds a file named `REG3`, the probe instead registers
MSXML 3 (`C:\WINDOWS\SYSTEM\MSXML3.DLL`, put there for the run) with
`regsvr32 /s`, as a game's setup does, and logs the registrations and
which DLL makes `Microsoft.XMLDOM`'s document.

`build.sh` builds `MSXPROBE.EXE` with Open Watcom 2.0 (`WATCOM` names
its folder).

## The runs

Windows 98 SE ran in 86Box with `tools/guest_probe.py` (its standard
Windows machine), the program from the `run=` line of `WIN.INI`:
`results-win98se-86box.txt`, and with MSXML 3 put in and `REG3` made,
`results-win98se-msxml3-86box.txt`. The MSXML 3 was the one Etherlords
II's setup installs.

The built-in Windows 98 SE of rust-dos ran it through the same script
on main at 6e0e7a8fb, `results-rust-dos-main.txt`, and on this branch,
`results-rust-dos-branch.txt`.

## Results

- **The classes.** MSXML.DLL registers `Microsoft.XMLDOM`,
  `Microsoft.XMLDOM.1.0` and `MSXML.DOMDocument` for the document
  class {2933BF90-7B36-11D2-B20E-00C04F983E60}, and
  `Microsoft.FreeThreadedXMLDOM` for {2933BF91-...}, with
  `InProcServer32` naming `C:\WINDOWS\SYSTEM\MSXML.DLL`.
  `Msxml2.DOMDocument` isn't registered. Main has none of them.
- **MSXML 3 takes over.** After `regsvr32` of MSXML3.DLL, the same
  ProgIDs give the same CLSIDs, `InProcServer32` names MSXML3.DLL, and
  CoCreateInstance of the document loads MSXML3.DLL, not MSXML.DLL.
- **A new document** has async, validateOnParse and resolveExternals
  on, preserveWhiteSpace off and readyState 4. url and
  documentElement give S_FALSE and NULL, xml and text "". Its parse
  error's getters give S_FALSE with 0 or NULL.
- **Loading.** loadXML and load give S_OK and true, or S_FALSE and
  false with the document emptied. load of a file is done before it
  returns, even with async on. The XML declaration becomes a
  processing instruction named `xml`.
- **White space.** With preserveWhiteSpace off, text nodes of white
  space alone aren't children, but where they were, the text of an
  element has one space and its xml a line break and a tab for each
  level. A text node's value keeps its spaces; the text of a node is
  trimmed. So Effects.xml's `<point> 0.000000 0.000000 0.000000
  </point>` gives "0.000000 0.000000 0.000000". With it on, the text
  nodes are children and the text is as written.
- **What isn't there** gives S_FALSE and NULL (a missing attribute's
  VARIANT is VT_NULL), an item past a list's end too. selectNodes
  that finds nothing gives S_OK and an empty list; selectSingleNode
  gives S_FALSE and leaves its out pointer as it was. A pattern MSXML
  can't read gives E_FAIL. Names match with case.
- **Comparing with a number.** A filter's value may be a number
  without quotes, as in Etherlords' mission files (`player[@id=1]`):
  an optional `-`, digits, then `.` and digits if any. `[@id=2]`,
  `[@id = 2]`, `[@id=2.0]`, `[@id=02]` and `[@id=2.]` all select the
  node whose id is "2". A pattern number that starts with `+` or `.`
  (`+2`, `.5`), `-` alone and `1.2.3` give E_FAIL. The text compared
  with it reads as a number more loosely, between white space, with a
  sign and an exponent: "02", " 2 ", "2.0", "+2", "2e0", "2." and a
  tab and a newline around "2" all equal 2, and "-.5" equals -0.5. A
  text that isn't a number, such as "x", is neither equal nor unequal:
  `[@id!=2]` doesn't select it. `[@id=.]` and `[@id=inf]` read the
  right side as a path (the node itself, a child named inf) and select
  nothing here. The number cases came after the runs of rust-dos, so
  `results-rust-dos-*.txt` don't have them; the unit tests in
  `src/win32/msxml/pattern.rs` check them.
- **Parse errors.** The codes, the reasons (each ending with CRLF) and
  the places (line and linepos from 1, filepos from 0, srcText the
  line) are in the log for each case. A missing top-level element and
  unclosed tags have no place. A missing file gives 0x800C0006, a
  missing folder 0x80070003.

The branch gives the same as Windows 98 SE for what Etherlords uses and
what the probe reaches, apart from these:

- QueryInterface of the document for IPersistStreamInit,
  IPersistStream and IObjectSafety gives E_NOINTERFACE, and
  GetTypeInfoCount gives 0: the built-in DLL has none of these, nor
  a type library.
- An object asked for twice is the same object, where Windows 98 SE
  gives a new one each time; ownerDocument of a node is the document's
  own object.
- The cases that load `GOOD.XML` and `5` by a relative name have
  `C:\` in their URLs, and the first fails: rust-dos starts the probe
  with the root folder current, where Windows 98 SE had `C:\MSX`, the
  probe's folder. The branch takes the name relative to the current
  folder.
- The registry has no keys for MSXML's other classes (the XML parser,
  the data source object, XMLHTTP and the others), which no game has
  needed.
