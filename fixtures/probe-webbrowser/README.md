# Probes of the WebBrowser control on Windows 98 SE

These probes ask Windows 98 SE's own WebBrowser control (`SHDOCVW.DLL`
5.0.2614, Internet Explorer 5.0) what it does, for the built-in
`SHDOCVW.DLL` of #4437. `wbprobe.c` is the first probe (DllGetVersion,
QueryInterface, defaults, two navigations and some layout values); its
log is `results-win98se-86box.txt`.

The later probes share `wbcom.h`: a log written without the C runtime,
an event sink that logs every argument of every event (each VARIANT's
vt, followed through VT_BYREF, with VT_EMPTY, VT_NULL, a NULL BSTR and
an empty one told apart), a host window and client site that log what
the control asks of them, and a watchdog thread that logs any dialog
box's class, title and number of controls, closes it, and ends the run
at a deadline. A page's text that the probe didn't write, such as that
of Windows' error page, is logged as its length in UTF-16 units and the
FNV-1a hash (32 bits) of those units, each low byte first.
Out-parameters are preset to 0xCCCCCCCC (0xCCCC for a VARIANT_BOOL or a
VARIANT's vt), logged as `unwritten` when Windows left them. In the
logs, `{sync}` marks a call made while the probe was inside a call to
the control and `{msg}` one made while it dispatched a message.
`disp(self)` is the control itself and `disp(other)` another object,
such as a frame or the document.

- `wbev.c`, log `events-*.txt`: events of navigations. BeforeNavigate2's
  arguments for Navigate with its optional arguments VT_EMPTY, as
  VT_ERROR(DISP_E_PARAMNOTFOUND), with Flags, TargetFrameName, PostData
  and Headers; the state right after Navigate returns, before any message
  is pumped; pages with and without a `<title>`; a DWebBrowserEvents (v1)
  sink and an IPropertyNotifySink beside the v2 sink; two v2 sinks;
  navNoHistory and GoBack; a frameset, a frame as the target, a target
  that names no frame, `_blank`, navOpenInNewWindow; an http URL with
  Headers whose BeforeNavigate2 the sink cancels; fragment jumps, Refresh
  and Refresh2.
- `wbclick.c`, log `click-*.txt`: what the control asks of its site and
  calls on it in in-place activation and a navigation, with and without
  IDocHostUIHandler; the windows it makes; link clicks posted to its
  innermost window (a link to a file, to `#anchor`, with
  `target="_blank"`).
- `wbfail.c`, log `fail-*.txt`: get_Document before and after a
  navigation; LocationURL for file names with a space and with bytes
  80h, 8Ch, 9Fh and E9h of code page 1252, and a navigation back to it;
  `%C3%A9` against `%E9`; http with no network, online and offline; a
  file that doesn't exist; GoHome; GoSearch.
- `wbprops.c`, log `props-*.txt`: DllGetVersion with four sizes; the
  registry keys of the two classes and their ProgIDs; every IWebBrowser2
  property get on a control with no site, on an activated one before and
  after a navigation; each put followed by a get; the same through
  IDispatch; QueryInterface for more interfaces; type information;
  IProvideClassInfo2; the connection points; IViewObject::Draw;
  GetUserType; IPersistStreamInit and IPersistPropertyBag. Each
  persistence case runs in a child process of the probe, as on Windows
  98 SE the stream cases end the program with an illegal operation.
- `wbjs.c`, log `jscript-*.txt`: a page whose script writes the cases
  of `jscript-dates.js`, `String()` of a date, navigator's fields,
  document.title before and after the `<title>` element and
  document.location, read back through the DOM; then `jscript-dates.js`
  run with `cscript.exe`.

## Running them

`build.cmd` builds them from an x86 developer command prompt of Visual
Studio 2019. Each runs on the standard Windows 98 SE machine of
`tools/guest_probe.py` (no `--set`), and with `--rust-dos` on the
built-in Windows, for example:

```
rust-dos-lock shared --name guest-probe-webbrowser -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-webbrowser/wbev.exe='C:\WBEV\WBEV.EXE' \
    --run 'C:\WBEV\WBEV.EXE' --log 'C:\WBEV\WBEV.TXT' --done done \
    --out fixtures/probe-webbrowser/events-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-webbrowser/events-rust-dos.txt
```

The others are the same with WBCLICK, WBFAIL, WBPROPS and WBJS, and
for WBJS also `--put fixtures/probe-webbrowser/jscript-dates.js='C:\WBJS\JSDATES.JS'`.
The `-rust-dos.txt` logs come from a build of the pull request at the
commit its description names.

Values that change between runs: the cookie numbers of Advise, the
window rectangles of new Internet Explorer windows, which Windows
cascades, and the exit codes of the persistence children that the
watchdog ends.
