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
  an error, of a missing file and folder, an empty name and a number;
- filters that compare with a number, a string or another node, on
  documents made for them, each logging its elements' ids and texts and
  what each pattern selects: texts that read as numbers or don't, white
  space around them, numbers in the pattern, how close a number has to
  be to be equal, which of several nodes a comparison takes, strings
  that CompareString finds equal, each of XSL Patterns' operators (`=`,
  `!=`, `<`, `<=`, `>`, `>=` and `$eq$` to `$ige$`), comparisons joined
  by `and`, `or`, `$and$`, `$or$`, `$not$` and `not()` with and without
  parentheses, other shapes (a constant on the left, paths with filters
  and `//`, `node()` and `..`), an index and a condition in both orders,
  constants on the left with the margin, paths after a constant and with
  `.` and `//` steps, deep parentheses and filters, and strings with
  combining marks and letters outside code page 1252;
- what OLE Automation's VarR8FromStr, VarR4FromStr, VarParseNumFromStr,
  VarNumFromParseNum and VariantChangeType to VT_R8, VT_R4 and VT_BOOL
  make of some of those texts, of fractions, negative zeros, subnormals
  and long exponents, and of hexadecimal digits past the room, and the
  order CompareStringA and lstrcmpA give some strings.

selectNodes and selectSingleNode log the name of each node they give,
and an element's id after it.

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

The built-in Windows 98 SE of rust-dos ran the same program through
the same script on main at bc83f6175, `results-rust-dos-main.txt`, and
on this branch at 4d34529b9, `results-rust-dos-branch.txt`.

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
- **Comparing in a filter.** A filter compares what a relative path
  takes with a quoted string, a number or what another path takes. The
  path's steps are those of a pattern, with filters and `//` (`s/t`,
  `s[0]`, `.//t`, `node()`, `.`, `..`, `text()`, `@id`). On the left,
  one child step, with or without a `.` step, takes only its first node
  (`sets`, `paths4`: `*[v=3]` and `*[./v=3]` don't select
  `<b><v>2</v><v>3</v></b>`), and a longer path or a `//` step every
  node, the comparison holding if it holds for one (`paths3`, `paths4`:
  `*[s/t='z']` and `*[.//t='z']` select
  `<c><s><t>y</t><t>z</t></s></c>`). On the right, only a path's first
  node in document order counts (`paths3`: `*[@id=s/t]` doesn't select
  id "z" there; `paths4`: `*[@id=.//t]` selects `<x
  id='1'><u><t>1</t></u><t>2</t></x>`; `paths`, `paths2`, `shapes`,
  `shapes2`, `parent`). A string or a number may stand on the left of
  any operator, and is then compared with the first node of the path
  after it, as one on the right is (`shapes2`, `margin2`: `[2<@id]`
  selects id "3"; `paths4`: `[2=s/t]` doesn't select
  `<c><s><t>1</t><t>2</t></s></c>`); a number there takes the margin
  below from itself, so `[1=@id]` doesn't select "1e400" where `[@id=1]`
  does. The node's text is trimmed of spaces, tabs and line ends,
  whether preserveWhiteSpace is on or off, an attribute's too, on the
  right as on the left; the quoted string isn't (`strings`: `[@id='2']`
  selects id " 2 ", `[@id=' 2 ']` selects nothing; `equal`: `[@id=inf]`
  selects id "2" with `<inf> 2 </inf>`; `marks`). With a string or a
  node, the texts compare in the ANSI code page as CompareStringA orders
  them (the probe ran only under code page 1252), lower case before
  upper case and "co-op" after "coop" (`order`, `allops`, `pathorder`;
  the CompareStringA lines give the same order), and are equal where it
  finds them equal: "æ" equals "ae" and "ß" equals "ss" (`equal`), and
  two Cyrillic words of three letters, which code page 1252 lacks, are
  equal, where "α" and "β" aren't and "e" with a combining acute and "é"
  aren't (`marks`). `$i..$` operators compare without case; `$EQ$` makes
  selectNodes fail. A node with nothing there compares as nothing:
  `[@id!=2]` doesn't select an element without an id. A filter of a path
  alone selects where the path takes a node: `[.]` selects every
  element, `[text()]` those with a text child, which with
  preserveWhiteSpace off a text of spaces alone isn't (`equal`,
  `paths2`, `shapes2`, `parent`).
- **Filters in the order written.** Each filter of a step applies to
  what the ones before it kept: `*[0][@id=2]` selects nothing where the
  first element's id is "1", and `*[@id=2][1]` selects the second
  element with id "2" (`mixed`).
- **Comparing with a number.** A filter's value may be a number without
  quotes, as in Etherlords' mission files (`player[@id=1]`): an optional
  `-` followed by spaces or tabs if any, digits, then `.` and digits if
  any, then an exponent if any (`e`, `E`, `d` or `D`, a sign if any,
  digits). `2`, `- 2`, `2.`, `2e-1`, `2D1`, `1e400` (infinity) and
  `1e-400` (0) are numbers; `+2`, `.5`, `-.5`, `-`, `1.2.3`, `--2`,
  `2x`, `2e`, `2,0` and `0x2` make selectNodes fail with E_FAIL
  (`numbers`, `patnum`, `precision`, `tokens`, `shapes`). The text it is
  compared with reads as VarR8FromStr reads it, which the `VarR8FromStr`
  lines show for the same texts: "02", " 2 ", "+2", "2e0", "2d0", "&H2",
  "$2", "(2)" (-2), "2-" (-2), "1,000" (1000), "&O7" (7, `equal`) and
  "\t2\n" are numbers, and "x", "2x", "2 3", "0x2", "inf", "nan",
  "1.#INF", "" and a no-break space before "2" aren't. A text that isn't
  a number compares as nothing, so no operator selects it. The two are
  equal when the text's number `t` is less than a millionth of |t| from
  the pattern's, and otherwise ordered as numbers (`margin`: 1.000001
  equals 1, 1.000002 and 0.999999 don't, which puts the factor between
  0.999999 and 1.000001 millionths; `paths4`: `[@id=1000000]` selects
  1000001 and not 999999, and `[1000000=@id]` neither, which makes the
  margin's bound exclusive; `precision`: 2147483649 equals 2147483648).
  "1e400" reads as infinity, which equals every number (`texts`,
  `margin`).
- **Attributes keep their white space.** getAttribute keeps a tab and
  a line end written literally in an attribute (`b` and `e` in
  `space`), where XML 1.0's section 3.3.3 turns them into spaces, and
  keeps a carriage return and line end written together (`e`) as two
  characters, where section 2.11 makes them one line end. Written as
  character references (`a`, `c`), they are kept, as section 3.3.3
  says.
- **Nesting.** 64 and 1000 parentheses are read, and 40 nested filters
  (`shapes3`, `depth`). rust-dos fails a filter nested past 128 groups
  and filters, its own limit (#4007).
- **Joining comparisons.** `and`, `or`, `$and$`, `$or$`, `$not$` and
  `not()` join conditions, `and` binding closer than `or`, and
  parentheses group (`operators`, `allops`, `join`). The logic has
  three values: a comparison with a node that isn't there, or of a text
  that isn't a number with a number, is neither true nor false, so
  `$not$` of it doesn't select the node either (`[$not$ @id=2]` selects
  ids "20" and "3", not "x" nor an element without an id), while
  `$not$` of a node alone does (`[$not$ @v]` selects every element
  without `v`). `AND`, a `$not$` or a `not(` right after a `$not$`,
  and an `and` with nothing after it make selectNodes fail; `not (`
  with a space is read, but not after a `$not$`, and `$not$ (not(...))`
  is (`join`, `shapes2`, `shapes3`).
- **OLE Automation.** VarParseNumFromStr reads "2d1" as 2 with the
  exponent 1; VarR8FromStr and VariantChangeType to VT_R8 make "1e400"
  infinity, where VarR4FromStr gives DISP_E_OVERFLOW. VarNumFromParseNum
  gives "1e400" as VT_R8 infinity when VTBIT_R8 is allowed, alone or
  with VTBIT_R4, VTBIT_I4 or VTBIT_DECIMAL, and DISP_E_OVERFLOW for
  VTBIT_R4 alone. VarR8FromStr, VarR4FromStr and VariantChangeType to
  VT_R8 and VT_R4 give -0 for "-0", "-0.0", "-1e-400", "(0)" and "0-"
  (the bytes lines), and "1e-310", "1e-320" and "4.9e-324" read as the
  nearest subnormal double. VariantChangeType to VT_BOOL takes "True",
  "false", "TRUE", "FALSE", "#TRUE#" and "#FALSE#", but not "#true#",
  "#false#", " TRUE " or a no-break space before "True", and reads
  anything else as a double: "0.4", "0.5", "-0.4", "1.5", "2d-1",
  "1e-320" and "1e400" are true, "1e-400" false. An exponent of
  999999999 or less is read ("1e999999999", "1e-999999999",
  "1.5e-214748364"), and one of 2000000000 or more isn't, whatever the
  power of ten before it ("1e99999999999", "1e2000000000",
  "1e2147483638", "1e-2147483639", "1.0e-2147483648", "10e2147483647"):
  VarParseNumFromStr stops before it and gives DISP_E_OVERFLOW, or
  DISP_E_TYPEMISMATCH with NUMPRS_USE_ALL, and VarR8FromStr and
  VariantChangeType give DISP_E_TYPEMISMATCH. Where between the two it
  starts isn't probed; rust-dos takes 10^9 (#4008). Hexadecimal digits
  past the room aren't read either: "&H123456" with room for two digits
  stops after "&H12", with DISP_E_OVERFLOW, or DISP_E_TYPEMISMATCH with
  NUMPRS_USE_ALL.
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
- In `marks`, "α" against "β" and "e" with a combining mark against
  another compare as equal: the built-in code page 1252 has no best
  fit for them, so each becomes `?` (#3982). `[@id='2']` doesn't
  select the id of a no-break space and "2" (#3987).
- In `depth`, the patterns of 128 parentheses or more fail with E_FAIL,
  rust-dos's own limit (#4007).
- The registry has no keys for MSXML's other classes (the XML parser,
  the data source object, XMLHTTP and the others), which no game has
  needed.
