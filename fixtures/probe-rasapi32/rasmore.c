/* More of RASAPI32.DLL on Windows 98 SE with nothing set up: pointers to
   an address that is always invalid, buffers of 1 to 3 bytes with the
   right dwSize, RasGetEntryProperties, and the DLLs that it imports. Writes C:\RAS.TXT. */
#include <windows.h>
typedef DWORD(WINAPI *Fn)();
static HANDLE file;
static HMODULE ras;
static BYTE buf[4096];
static DWORD cb, count, dev;
static void *back[5];
static void resume(void) { __builtin_longjmp(back, 1); }
/* A call that faults goes on after it with the result FA017. */
static LONG WINAPI fault(EXCEPTION_POINTERS *p) {
  p->ContextRecord->Eip = (DWORD)resume;
  return EXCEPTION_CONTINUE_EXECUTION;
}
#define GUARD(call) (__builtin_setjmp(back) ? 0xFA017 : (call))
static void line(char *fmt, ...) {
  char text[600];
  DWORD wrote;
  va_list ap;
  va_start(ap, fmt);
  wvsprintfA(text, fmt, ap);
  va_end(ap);
  lstrcatA(text, "\r\n");
  WriteFile(file, text, lstrlenA(text), &wrote, NULL);
  FlushFileBuffers(file);
}
static DWORD r;
#define T(what, size, bytes, call)                                        \
  do {                                                                    \
    fill(size, bytes);                                                    \
    r = GUARD(call);                                                      \
    after(what);                                                          \
  } while (0)
static void fill(DWORD size, DWORD bytes) {
  int i;
  for (i = 0; i < sizeof buf; i++) buf[i] = 0xCC;
  *(DWORD *)buf = size;
  cb = bytes;
  count = 0x77;
  dev = 512;
  SetLastError(0x1234);
}
static void after(char *what) {
  int i, changed = 0, last = -1;
  DWORD e = GetLastError();
  for (i = 4; i < sizeof buf; i++)
    if (buf[i] != 0xCC) changed++, last = i;
  line("%s: %lu error %lu cb %lu count %lx device cb %lu size %lx changed %d last %d", what, r, e,
       cb, count, dev, *(DWORD *)buf, changed, last);
}
void start(void) {
  Fn conns, entries, devices, status, props, plain;
  BYTE *none;
  char what[96];
  int i, k;
  file = CreateFileA("C:\\RAS.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
  SetUnhandledExceptionFilter(fault);
  ras = LoadLibraryA("RASAPI32.DLL");
  line("module %s, Windows %lx", ras ? "loaded" : "missing", GetVersion());
  if (!ras) { line("done"); ExitProcess(0); }
  /* Reserved, never committed: no access is allowed. */
  none = VirtualAlloc(NULL, 0x10000, MEM_RESERVE, PAGE_NOACCESS);
  line("IsBadReadPtr of it %d", IsBadReadPtr(none, 4));
  {
    BYTE *base = (BYTE *)ras;
    IMAGE_NT_HEADERS *nt = (void *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
    IMAGE_IMPORT_DESCRIPTOR *d =
        (void *)(base + nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT].VirtualAddress);
    for (; d->Name; d++) line("imports %s", base + d->Name);
  }
  for (i = 500; i < 800; i++) {
    Fn f = (Fn)GetProcAddress(ras, (LPCSTR)i);
    if (f && i > 545) line("ordinal %d", i);
  }
  conns = (Fn)GetProcAddress(ras, "RasEnumConnectionsA");
  entries = (Fn)GetProcAddress(ras, "RasEnumEntriesA");
  devices = (Fn)GetProcAddress(ras, "RasEnumDevicesA");
  status = (Fn)GetProcAddress(ras, "RasGetConnectStatusA");
  props = (Fn)GetProcAddress(ras, "RasGetEntryPropertiesA");
  plain = (Fn)GetProcAddress(ras, "RasGetEntryProperties");
  for (k = 0; k < 2; k++) {
    line("== round %d", k + 1);
    if (conns) {
      T("connections no buffer", 412, 412, conns(none, &cb, &count));
      T("connections no cb", 412, 412, conns(buf, none, &count));
      T("connections no count", 412, 412, conns(buf, &cb, none));
      for (i = 1; i < 5; i++) {
        wsprintfA(what, "connections sized, cb %d", i);
        T(what, 412, i, conns(buf, &cb, &count));
      }
    }
    if (entries) {
      T("entries no buffer", 264, 264, entries(0, NULL, none, &cb, &count));
      T("entries no cb", 264, 264, entries(0, NULL, buf, none, &count));
      T("entries no count", 264, 264, entries(0, NULL, buf, &cb, none));
      T("entries no book", 264, 264, entries(0, none, buf, &cb, &count));
      for (i = 1; i < 5; i++) {
        wsprintfA(what, "entries sized, cb %d", i);
        T(what, 264, i, entries(0, NULL, buf, &cb, &count));
      }
    }
    if (devices) {
      T("devices no buffer", 152, 152, devices(none, &cb, &count));
      T("devices no cb", 152, 152, devices(buf, none, &count));
      T("devices no count", 152, 152, devices(buf, &cb, none));
      for (i = 1; i < 5; i++) {
        wsprintfA(what, "devices sized, cb %d", i);
        T(what, 152, i, devices(buf, &cb, &count));
      }
    }
    if (status) T("status no buffer", 160, 0, status(0x1234, none));
  }
  line("== RasGetEntryPropertiesA");
  if (props) {
    static DWORD sizes[] = {0, 4, 1764, 1768, 1772, 2088};
    static char *names[] = {NULL, "", "None", "a*b", "  "};
    for (k = 0; k < 5; k++) {
      char *n = names[k] ? names[k] : "NULL";
      wsprintfA(what, "properties '%s' ask", n); T(what, 0, 0, props(NULL, names[k], NULL, &cb, NULL, &dev));
      wsprintfA(what, "properties '%s' ask 4096", n); T(what, 0, 4096, props(NULL, names[k], NULL, &cb, NULL, &dev));
      wsprintfA(what, "properties '%s' cb 0", n); T(what, 1768, 0, props(NULL, names[k], buf, &cb, NULL, &dev));
      wsprintfA(what, "properties '%s' cb 1767", n); T(what, 1768, 1767, props(NULL, names[k], buf, &cb, NULL, &dev));
      wsprintfA(what, "properties '%s' cb 1768", n); T(what, 1768, 1768, props(NULL, names[k], buf, &cb, NULL, &dev));
      wsprintfA(what, "properties '%s' device buffer", n); T(what, 1768, 1768, props(NULL, names[k], buf, &cb, buf + 3000, &dev));
      wsprintfA(what, "properties '%s' no device cb", n); T(what, 1768, 1768, props(NULL, names[k], buf, &cb, NULL, NULL));
      wsprintfA(what, "properties '%s' NULL cb", n); T(what, 1768, 1768, props(NULL, names[k], buf, NULL, NULL, &dev));
      wsprintfA(what, "properties '%s' bad cb", n); T(what, 1768, 1768, props(NULL, names[k], buf, none, NULL, &dev));
      wsprintfA(what, "properties '%s' bad buffer", n); T(what, 1768, 1768, props(NULL, names[k], none, &cb, NULL, &dev));
      wsprintfA(what, "properties '%s' bad device cb", n); T(what, 1768, 1768, props(NULL, names[k], buf, &cb, NULL, none));
      for (i = 0; i < 6; i++) {
        wsprintfA(what, "properties '%s' dwSize %lu", n, sizes[i]);
        T(what, sizes[i], 4096, props(NULL, names[k], buf, &cb, NULL, &dev));
      }
    }
    T("properties bad name", 1768, 1768, props(NULL, none, buf, &cb, NULL, &dev));
    T("properties bad book", 1768, 1768, props(none, "", buf, &cb, NULL, &dev));
    T("properties named book", 1768, 1768, props("C:\\NONE.PBK", "", buf, &cb, NULL, &dev));
    fill(1768, 1768);
    dev = 0;
    r = GUARD(props(NULL, "", buf, &cb, NULL, &dev));
    after("properties '' no device buffer, 0 bytes");
    fill(1768, 1768);
    dev = 0;
    r = GUARD(props(NULL, "", buf, &cb, buf + 3000, &dev));
    after("properties '' device buffer, 0 bytes");
    T("properties '' cb 4096, no device cb", 1768, 4096, props(NULL, "", buf, &cb, NULL, NULL));
    T("properties '' cb 1767, no device cb", 1768, 1767, props(NULL, "", buf, &cb, NULL, NULL));
    T("properties '' dwSize 0 cb 1767", 0, 1767, props(NULL, "", buf, &cb, NULL, &dev));
    T("properties '' bad device buffer", 1768, 1768, props(NULL, "", buf, &cb, none, &dev));
    T("properties bad book, no device cb", 1768, 1768, props(none, "", buf, &cb, NULL, NULL));
    T("properties named book, no device cb", 1768, 1768, props("C:\\NONE.PBK", "", buf, &cb, NULL, NULL));
    /* What the defaults hold: each dword that isn't 0. */
    fill(1768, 1768);
    r = GUARD(props(NULL, "", buf, &cb, NULL, NULL));
    line("defaults: %lu", r);
    for (i = 0; i < 1768; i += 4)
      if (*(DWORD *)(buf + i)) line("  +%d %08lx", i, *(DWORD *)(buf + i));
  }
  if (plain) T("without the A, '' ask", 0, 0, plain(NULL, "", NULL, &cb, NULL, &dev));
  /* The newer names, 617 without the A and what a later RASAPI32 has. */
  {
    static char *later[] = {"RasEnumDevicesW", "RasGetEntryPropertiesW", "RasGetSubEntryHandleA",
      "RasGetAutodialParamA", "RasSetAutodialParamA", "RasConnectionNotificationA",
      "RasGetCredentialsA", "RasGetConnectionStatistics"};
    for (i = 0; i < 8; i++) line("%s %s", later[i], GetProcAddress(ras, later[i]) ? "yes" : "no");
  }
  line("done");
  ExitProcess(0);
}
