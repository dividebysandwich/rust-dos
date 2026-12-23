/* What RASAPI32.DLL answers on Windows 98 SE with no dial-up connection,
   no phone-book entry and no modem. */
#include <windows.h>
typedef DWORD(WINAPI *Fn)();
static HANDLE file;
static HMODULE ras;
static BYTE buf[4096];
static DWORD cb, count;
static void *back[5];
static void resume(void) { __builtin_longjmp(back, 1); }
/* A call that faults goes on after it with the result FA017. */
static LONG WINAPI fault(EXCEPTION_POINTERS *p) {
  p->ContextRecord->Eip = (DWORD)resume;
  return EXCEPTION_CONTINUE_EXECUTION;
}
#define GUARD(call) (__builtin_setjmp(back) ? 0xFA017 : (call))
static void line(char *fmt, ...) {
  char text[512];
  DWORD wrote;
  va_list ap;
  va_start(ap, fmt);
  wvsprintfA(text, fmt, ap);
  va_end(ap);
  lstrcatA(text, "\r\n");
  WriteFile(file, text, lstrlenA(text), &wrote, NULL);
  FlushFileBuffers(file);
}
static Fn fn(char *name) {
  Fn f = (Fn)GetProcAddress(ras, name);
  if (!f) line("%s isn't there", name);
  return f;
}
/* Fill the buffer with CCh, and put `size` in the first structure's dwSize. */
static void fill(DWORD size, DWORD bytes) {
  int i;
  for (i = 0; i < sizeof buf; i++) buf[i] = 0xCC;
  *(DWORD *)buf = size;
  cb = bytes;
  count = 0x77;
  SetLastError(0x1234);
}
/* How many bytes of the buffer changed, and the last one that did. */
static void after(char *what, DWORD size, DWORD r) {
  int i, changed = 0, last = -1;
  DWORD e = GetLastError();
  for (i = 4; i < sizeof buf; i++)
    if (buf[i] != 0xCC) changed++, last = i;
  line("%s: %lu error %lu cb %lu count %lx size %lx changed %d last %d", what, r, e, cb, count,
       *(DWORD *)buf, changed, last);
}
/* The functions that list: (structures, bytes, count). */
static void list(char *name, DWORD want) {
  static DWORD sizes[] = {0, 4, 32, 0xffffffff};
  char what[128];
  Fn f = fn(name);
  int i;
  DWORD r;
  if (!f) return;
  for (i = 0; i < 6; i++) {
    DWORD size = i < 4 ? sizes[i] : i == 4 ? want : want + 4;
    fill(size, want * 2);
    r = GUARD(f(buf, &cb, &count));
    wsprintfA(what, "%s dwSize %ld", name, size);
    after(what, size, r);
  }
  for (i = 0; i < 3; i++) {
    DWORD bytes = i == 0 ? 0 : i == 1 ? want - 1 : want;
    fill(want, bytes);
    r = GUARD(f(buf, &cb, &count));
    wsprintfA(what, "%s cb %lu", name, bytes);
    after(what, want, r);
  }
  fill(want, want); r = GUARD(f(NULL, &cb, &count)); wsprintfA(what, "%s NULL buffer", name); after(what, 0, r);
  fill(want, 0); r = GUARD(f(NULL, &cb, &count)); wsprintfA(what, "%s NULL buffer cb 0", name); after(what, 0, r);
  fill(want, want); r = GUARD(f(buf, NULL, &count)); wsprintfA(what, "%s NULL cb", name); after(what, 0, r);
  fill(want, want); r = GUARD(f(buf, &cb, NULL)); wsprintfA(what, "%s NULL count", name); after(what, 0, r);
  fill(want, want); r = GUARD(f(1, &cb, &count)); wsprintfA(what, "%s bad buffer", name); after(what, 0, r);
  fill(want, want); r = GUARD(f(buf, 1, &count)); wsprintfA(what, "%s bad cb", name); after(what, 0, r);
  fill(want, want); r = GUARD(f(buf, &cb, 1)); wsprintfA(what, "%s bad count", name); after(what, 0, r);
}
static DWORD WINAPI entries(DWORD a, char *book, BYTE *b, DWORD *c, DWORD *n) {
  static Fn f;
  if (!f) f = fn("RasEnumEntriesA");
  return f(a, book, b, c, n);
}
#define T(what, call) (fill(size, bytes), r = GUARD(call), after(what, 0, r))
void start(void) {
  static char *names[] = {"RasEnumConnectionsA", "RasEnumEntriesA", "RasGetConnectStatusA",
    "RasGetErrorStringA", "RasGetProjectionInfoA", "RasHangUpA", "RasDialA",
    "RasGetEntryDialParamsA", "RasSetEntryDialParamsA", "RasValidateEntryNameA",
    "RasValidateEntryName", "RasEnumDevicesA", "RasEnumDevices", "RasGetEntryPropertiesA",
    "RasRenameEntryA", "RasDeleteEntryA", "RasGetCountryInfoA", "RasGetSubEntryPropertiesA",
    "RasEnumConnectionsW", "RasEnumEntriesW", "RasGetConnectStatusW", "RasHangUpW", "RasDialW",
    "RasGetProjectionInfoW", "RasGetErrorStringW", "RasSetEntryPropertiesA",
    "RasClearConnectionStatistics", "RasGetAutodialEnableA"};
  DWORD r, i, last, size, bytes, conn;
  char what[128];
  Fn f;
  file = CreateFileA("C:\\RAS.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
  SetUnhandledExceptionFilter(fault);
  ras = LoadLibraryA("RASAPI32.DLL");
  line("module %s", ras ? "loaded" : "missing");
  line("== names");
  for (i = 0; i < sizeof names / sizeof *names; i++)
    line("%s %s", names[i], GetProcAddress(ras, names[i]) ? "yes" : "no");
  line("== RasEnumConnectionsA");
  list("RasEnumConnectionsA", 412);
  line("== RasEnumDevicesA");
  list("RasEnumDevicesA", 152);
  line("== RasEnumEntriesA");
  size = 264; bytes = 528;
  T("entries", entries(0, NULL, buf, &cb, &count));
  T("entries phone book name", entries(0, "C:\\NONE.PBK", buf, &cb, &count));
  T("entries reserved", entries((DWORD) "x", NULL, buf, &cb, &count));
  T("entries NULL buffer", entries(0, NULL, NULL, &cb, &count));
  T("entries NULL cb", entries(0, NULL, buf, NULL, &count));
  T("entries NULL count", entries(0, NULL, buf, &cb, NULL));
  T("entries bad buffer", entries(0, NULL, (BYTE *)1, &cb, &count));
  bytes = 0; T("entries cb 0", entries(0, NULL, buf, &cb, &count));
  bytes = 263; T("entries cb 263", entries(0, NULL, buf, &cb, &count));
  bytes = 528;
  size = 0; T("entries dwSize 0", entries(0, NULL, buf, &cb, &count));
  size = 28; T("entries dwSize 28", entries(0, NULL, buf, &cb, &count));
  size = 268; T("entries dwSize 268", entries(0, NULL, buf, &cb, &count));
  line("== RasGetConnectStatusA");
  if ((f = fn("RasGetConnectStatusA"))) {
    size = 160; bytes = 0;
    T("status 0", f(0, buf));
    T("status 1234", f(0x1234, buf));
    T("status -1", f(-1, buf));
    T("status NULL", f(0x1234, NULL));
    T("status bad", f(0x1234, 1));
    size = 0; T("status dwSize 0", f(0x1234, buf));
  }
  line("== RasGetProjectionInfoA");
  if ((f = fn("RasGetProjectionInfoA"))) {
    size = 40; bytes = 40;
    T("projection IP 0", f(0, 0x8021, buf, &cb));
    T("projection IP 1234", f(0x1234, 0x8021, buf, &cb));
    T("projection NBF 1234", f(0x1234, 0x803F, buf, &cb));
    T("projection 0 1234", f(0x1234, 0, buf, &cb));
    T("projection NULL", f(0x1234, 0x8021, NULL, &cb));
    T("projection NULL cb", f(0x1234, 0x8021, buf, NULL));
    size = 0; T("projection dwSize 0", f(0x1234, 0x8021, buf, &cb));
    size = 40; bytes = 0; T("projection cb 0", f(0x1234, 0x8021, buf, &cb));
  }
  line("== RasHangUpA");
  if ((f = fn("RasHangUpA"))) {
    T("hang up 0", f(0)); T("hang up 1234", f(0x1234)); T("hang up -1", f(-1));
  }
  line("== RasGetErrorStringA");
  if ((f = fn("RasGetErrorStringA"))) {
    last = -1;
    for (i = 0; i < 1000; i++) {
      fill(0xCCCCCCCC, 0);
      r = GUARD(f(i, buf, 512));
      if (r != last) line("string from %lu: %lu", i, r);
      last = r;
    }
    fill(0xCCCCCCCC, 0); r = GUARD(f(600, buf, 0)); line("string cb 0: %lu first %x", r, buf[0]);
    fill(0xCCCCCCCC, 0); r = GUARD(f(600, buf, 1)); line("string cb 1: %lu first %x", r, buf[0]);
    fill(0xCCCCCCCC, 0); r = GUARD(f(600, buf, 5)); line("string cb 5: %lu zero at 4: %d", r, !buf[4]);
    fill(0xCCCCCCCC, 0); r = GUARD(f(600, NULL, 512)); line("string NULL: %lu", r);
    fill(0xCCCCCCCC, 0); r = GUARD(f(9999, buf, 512)); line("string 9999: %lu first %x", r, buf[0]);
    fill(0xCCCCCCCC, 0); r = GUARD(f(5, buf, 512)); line("string 5: %lu first %x", r, buf[0]);
  }
  line("== RasValidateEntryNameA");
  if ((f = fn("RasValidateEntryNameA"))) {
    static char *n[] = {"Home", "", " x", ".x", "a\\b", "a/b", "a:b", "a*b", "a?b", "a\"b", "a<b", "a>b", "a|b", "a.b", "a,b", "a b ", "  "};
    char longer[300];
    for (i = 0; i < sizeof n / sizeof *n; i++) line("validate '%s': %lu", n[i], GUARD(f(NULL, n[i])));
    line("validate NULL: %lu", GUARD(f(NULL, NULL)));
    line("validate with a phone book: %lu", GUARD(f("C:\\NONE.PBK", "Home")));
    for (i = 0; i < 299; i++) longer[i] = 'a';
    longer[299] = 0; line("validate 299: %lu", GUARD(f(NULL, longer)));
    longer[257] = 0; line("validate 257: %lu", GUARD(f(NULL, longer)));
    longer[256] = 0; line("validate 256: %lu", GUARD(f(NULL, longer)));
  }
  line("== RasGetEntryDialParamsA");
  if ((f = fn("RasGetEntryDialParamsA"))) {
    size = 1052; bytes = 0;
    fill(size, 0); lstrcpyA(buf + 4, "None"); r = GUARD(f(NULL, buf, &count)); line("get params: %lu count %lx", r, count);
    fill(size, 0); buf[4] = 0; r = GUARD(f(NULL, buf, &count)); line("get params no name: %lu count %lx", r, count);
    fill(0, 0); lstrcpyA(buf + 4, "None"); r = GUARD(f(NULL, buf, &count)); line("get params dwSize 0: %lu count %lx", r, count);
    fill(1060, 0); lstrcpyA(buf + 4, "None"); r = GUARD(f(NULL, buf, &count)); line("get params dwSize 1060: %lu count %lx", r, count);
    fill(size, 0); r = GUARD(f(NULL, NULL, &count)); line("get params NULL: %lu", r);
    fill(size, 0); lstrcpyA(buf + 4, "None"); r = GUARD(f(NULL, buf, NULL)); line("get params NULL flag: %lu", r);
  }
  line("== RasSetEntryDialParamsA");
  if ((f = fn("RasSetEntryDialParamsA"))) {
    for (i = 0; i < sizeof buf; i++) buf[i] = 0;
    *(DWORD *)buf = 1052; lstrcpyA(buf + 4, "None");
    line("set params: %lu", GUARD(f(NULL, buf, FALSE)));
    line("set params remove: %lu", GUARD(f(NULL, buf, TRUE)));
    *(DWORD *)buf = 0; line("set params dwSize 0: %lu", GUARD(f(NULL, buf, FALSE)));
    line("set params NULL: %lu", GUARD(f(NULL, NULL, FALSE)));
  }
  line("== RasGetEntryPropertiesA");
  if ((f = fn("RasGetEntryPropertiesA"))) {
    DWORD dev = 512;
    fill(0, 4096); r = GUARD(f(NULL, "None", buf, &cb, buf + 3000, &dev)); line("properties None: %lu cb %lu dev %lu", r, cb, dev);
    fill(0, 0); dev = 0; r = GUARD(f(NULL, "None", NULL, &cb, NULL, &dev)); line("properties None size: %lu cb %lu dev %lu", r, cb, dev);
    fill(0, 0); dev = 0; r = GUARD(f(NULL, "", NULL, &cb, NULL, &dev)); line("properties '' size: %lu cb %lu dev %lu", r, cb, dev);
    fill(0, 0); dev = 0; r = GUARD(f(NULL, NULL, NULL, &cb, NULL, &dev)); line("properties NULL size: %lu cb %lu dev %lu", r, cb, dev);
    fill(0, 0); r = GUARD(f(NULL, "", NULL, &cb, NULL, NULL)); line("properties '' no device: %lu cb %lu", r, cb);
  }
  line("== rename and delete");
  if ((f = fn("RasRenameEntryA"))) {
    line("rename: %lu", GUARD(f(NULL, "None", "Other"))); line("rename NULL: %lu", GUARD(f(NULL, NULL, "Other")));
    line("rename to NULL: %lu", GUARD(f(NULL, "None", NULL))); line("rename to '': %lu", GUARD(f(NULL, "None", "")));
  }
  if ((f = fn("RasDeleteEntryA"))) {
    line("delete: %lu", GUARD(f(NULL, "None"))); line("delete NULL: %lu", GUARD(f(NULL, NULL))); line("delete '': %lu", GUARD(f(NULL, "")));
  }
  line("== the W functions");
  size = 412; bytes = 824;
  if ((f = fn("RasEnumConnectionsW"))) T("RasEnumConnectionsW", f(buf, &cb, &count));
  if ((f = fn("RasEnumEntriesW"))) T("RasEnumEntriesW", f(NULL, NULL, buf, &cb, &count));
  if ((f = fn("RasGetConnectStatusW"))) T("RasGetConnectStatusW", f(0x1234, buf));
  if ((f = fn("RasGetProjectionInfoW"))) T("RasGetProjectionInfoW", f(0x1234, 0x8021, buf, &cb));
  if ((f = fn("RasGetErrorStringW"))) T("RasGetErrorStringW", f(600, buf, 512));
  if ((f = fn("RasHangUpW"))) T("RasHangUpW", f(0x1234));
  line("== RasDialA");
  if ((f = fn("RasDialA"))) {
    for (i = 0; i < 6; i++) {
      static char *dial[] = {"an entry that isn't there", "NULL params", "NULL connection", "dwSize 0", "connection not 0", "no entry, a number"};
      for (r = 0; r < sizeof buf; r++) buf[r] = 0;
      *(DWORD *)buf = i == 3 ? 0 : 1052;
      if (i != 5) lstrcpyA(buf + 4, "None"); else lstrcpyA(buf + 4 + 257, "5551234");
      conn = i == 4 ? 0x1234 : 0;
      line("dial %s", dial[i]);
      r = GUARD(f(NULL, NULL, i == 1 ? NULL : buf, 0, NULL, i == 2 ? NULL : &conn));
      line("dial %s: %lu connection %s", dial[i], r, conn ? conn == 0x1234 ? "kept" : "set" : "0");
      if (conn && conn != 0x1234) ((Fn)GetProcAddress(ras, "RasHangUpA"))(conn);
    }
  }
  line("== which dwSize each takes");
  {
    static char *fns[] = {"RasEnumConnectionsA", "RasEnumEntriesA", "RasEnumDevicesA", "RasEnumDevices",
      "RasGetConnectStatusA", "RasGetProjectionInfoA", "RasGetEntryDialParamsA", "RasSetEntryDialParamsA", "RasDialA"};
    static DWORD other[] = {610, 610, 1784, 1784, 632, 0, 610, 610, 610};
    for (i = 0; i < 9; i++) {
      char t[256];
      if (!(f = fn(fns[i]))) continue;
      lstrcpyA(t, "");
      for (size = 0; size < 2000; size += 4) {
        for (r = 0; r < sizeof buf; r++) buf[r] = 0;
        *(DWORD *)buf = size; cb = i == 5 ? size : 4096; count = 0; conn = 0;
        if (i > 5) lstrcpyA(buf + 4, "None");
        if (i == 1) r = GUARD(f(0, NULL, buf, &cb, &count));
        else if (i < 4) r = GUARD(f(buf, &cb, &count));
        else if (i == 4) r = GUARD(f(0x1234, buf));
        else if (i == 5) r = GUARD(f(0x1234, 0x8021, buf, &cb));
        else if (i == 6) r = GUARD(f(NULL, buf, &count));
        else if (i == 7) r = GUARD(f(NULL, buf, FALSE));
        else r = GUARD(f(NULL, NULL, buf, 0, NULL, &conn));
        if (r != other[i] && lstrlenA(t) < 100) wsprintfA(t + lstrlenA(t), " %lu:%lu", size, r);
      }
      line("%s, not %lu for:%s", fns[i], other[i], t);
    }
  }
  line("== more");
  size = 0;
  if ((f = fn("RasEnumConnectionsA"))) { bytes = 0; T("connections dwSize 0 cb 0", f(buf, &cb, &count)); T("connections bad buffer cb 0", f(1, &cb, &count)); bytes = 3; T("connections dwSize 0 cb 3", f(buf, &cb, &count)); bytes = 4; T("connections dwSize 0 cb 4", f(buf, &cb, &count)); bytes = 411; T("connections dwSize 0 cb 411", f(buf, &cb, &count));
    bytes = 412; T("connections dwSize 0 cb 412", f(buf, &cb, &count)); bytes = 3; T("connections bad buffer cb 3", f(1, &cb, &count)); }
  if ((f = fn("RasEnumEntriesA"))) { bytes = 0; T("entries dwSize 0 cb 0", f(0, NULL, buf, &cb, &count)); T("entries bad buffer cb 0", f(0, NULL, 1, &cb, &count)); bytes = 3; T("entries bad buffer cb 3", f(0, NULL, 1, &cb, &count)); T("entries dwSize 0 cb 3", f(0, NULL, buf, &cb, &count)); bytes = 263; T("entries dwSize 0 cb 263", f(0, NULL, buf, &cb, &count)); bytes = 0; T("entries NULL buffer cb 0", f(0, NULL, NULL, &cb, &count));
    size = 264; bytes = 528; T("entries bad book", f(0, 1, buf, &cb, &count)); T("entries bad cb", f(0, NULL, buf, 1, &count)); T("entries bad count", f(0, NULL, buf, &cb, 1)); size = 0; }
  if ((f = fn("RasEnumDevicesA"))) { bytes = 0; T("devices dwSize 0 cb 0", f(buf, &cb, &count)); T("devices bad buffer cb 0", f(1, &cb, &count)); bytes = 3; T("devices dwSize 0 cb 3", f(buf, &cb, &count)); bytes = 151; T("devices dwSize 0 cb 151", f(buf, &cb, &count)); bytes = 152; T("devices dwSize 0 cb 152", f(buf, &cb, &count)); bytes = 3; T("devices bad buffer cb 3", f(1, &cb, &count)); }
  if ((f = fn("RasValidateEntryName"))) line("RasValidateEntryName 'Home' %lu 'a*b' %lu", GUARD(f(NULL, "Home")), GUARD(f(NULL, "a*b")));
  if ((f = fn("RasValidateEntryNameA"))) line("validate tab %lu, 'a' tab %lu, bad pointer %lu", GUARD(f(NULL, "\t")), GUARD(f(NULL, "a\t")), GUARD(f(NULL, 1)));
  if ((f = fn("RasGetErrorStringA"))) line("string bad buffer %lu, of 9999 to NULL %lu, 600 to a bad one of 0 bytes %lu", GUARD(f(600, 1, 512)), GUARD(f(9999, NULL, 512)), GUARD(f(600, 1, 0)));
  if ((f = fn("RasGetErrorStringA"))) for (i = 0; i < 6; i++) {
    static DWORD codes[] = {0, 1, 5, 599, 751, 1784};
    fill(0xCCCCCCCC, 0); r = GUARD(f(codes[i], buf, 512)); line("string of %lu: %lu, %s", codes[i], r, buf[0] == 0xCC ? "nothing" : buf[0] ? "a text" : "empty");
  }
  if ((f = fn("RasGetProjectionInfoA"))) { size = 40; bytes = 40; T("projection bad buffer", f(0x1234, 0x8021, 1, &cb)); T("projection bad cb", f(0x1234, 0x8021, buf, 1)); }
  if ((f = fn("RasGetEntryDialParamsA"))) line("get params bad: %lu, bad flag %lu", GUARD(f(NULL, 1, &count)), (fill(1052, 0), buf[4] = 'N', buf[5] = 0, GUARD(f(NULL, buf, 1))));
  if ((f = fn("RasSetEntryDialParamsA"))) line("set params bad: %lu", GUARD(f(NULL, 1, FALSE)));
  if ((f = fn("RasRenameEntryA"))) line("rename to 'a*b': %lu, bad %lu", GUARD(f(NULL, "None", "a*b")), GUARD(f(NULL, 1, "Other")));
  if ((f = fn("RasDeleteEntryA"))) line("delete bad: %lu", GUARD(f(NULL, 1)));
  if ((f = fn("RasDialA"))) for (i = 0; i < 2; i++) {
    for (r = 0; r < sizeof buf; r++) buf[r] = 0;
    *(DWORD *)buf = i ? 1052 : 0; lstrcpyA(buf + 4, "None"); conn = 0x1234;
    r = GUARD(f(NULL, NULL, i == 1 ? NULL : buf, 0, NULL, &conn));
    line("dial, connection 1234, %s: %lu connection %lx", i == 0 ? "dwSize 0" : "NULL params", r, conn);
  }
  size = 1052; bytes = 0;
  if ((f = fn("RasDialW"))) T("RasDialW", f(NULL, NULL, buf, 0, NULL, &conn));
  if ((f = fn("RasGetEntryDialParamsW"))) T("RasGetEntryDialParamsW", f(NULL, buf, &count));
  if ((f = fn("RasSetEntryDialParamsW"))) T("RasSetEntryDialParamsW", f(NULL, buf, FALSE));
  if ((f = fn("RasValidateEntryNameW"))) T("RasValidateEntryNameW", f(NULL, L"Home"));
  if ((f = fn("RasEnumDevicesW"))) T("RasEnumDevicesW", f(buf, &cb, &count));
  if ((f = fn("RasRenameEntryW"))) T("RasRenameEntryW", f(NULL, L"None", L"Other"));
  if ((f = fn("RasDeleteEntryW"))) T("RasDeleteEntryW", f(NULL, L"None"));
  line("done");
  ExitProcess(0);
}
