/* What rasoff.c and rasmore.c leave open about RASAPI32.DLL on Windows 98
   SE with nothing set up: pages that can be read and not written, the last
   error of every function, RasDial's notifier, and which names and numbers
   the string functions take. Writes C:\RAS.TXT. */
#include <windows.h>
typedef DWORD(WINAPI *Fn)();
static HANDLE file;
static HMODULE ras;
static BYTE buf[4096];
static DWORD cb, count, dev, conn;
static BYTE *none, *ro, *edge;
static int notes, first_message, first_state, first_error;
static DWORD r;
static void *back[5];
static void resume(void) { __builtin_longjmp(back, 1); }
/* A call that faults goes on after it with the result FA017. */
static LONG WINAPI fault(EXCEPTION_POINTERS *p) {
  p->ContextRecord->Eip = (DWORD)resume;
  return EXCEPTION_CONTINUE_EXECUTION;
}
#define GUARD(call) (__builtin_setjmp(back) ? 0xFA017 : (call))
static void line(char *fmt, ...) {
  char text[1000];
  DWORD wrote;
  va_list ap;
  va_start(ap, fmt);
  wvsprintfA(text, fmt, ap);
  va_end(ap);
  lstrcatA(text, "\r\n");
  WriteFile(file, text, lstrlenA(text), &wrote, NULL);
  FlushFileBuffers(file);
}
static void fill(DWORD size, char *name) {
  int i;
  for (i = 0; i < sizeof buf; i++) buf[i] = 0xCC;
  *(DWORD *)buf = size;
  if (name) lstrcpyA(buf + 4, name);
  cb = 1768;
  count = 0x77;
  dev = 512;
  conn = 0x5555;
  SetLastError(0x1234);
}
static void after(char *what, char *name) {
  int i, changed = 0, last = -1;
  DWORD e = GetLastError();
  i = name ? 4 + lstrlenA(name) + 1 : 4;
  for (; i < sizeof buf; i++)
    if (buf[i] != 0xCC) changed++, last = i;
  line("%s: %lu error %lu cb %lu count %lx device cb %lu connection %lx size %lx changed %d last %d", what,
       r, e, cb, count, dev, conn, *(DWORD *)buf, changed, last);
}
#define T(what, size, name, call) \
  do {                            \
    fill(size, name);             \
    r = GUARD(call);              \
    after(what, name);            \
  } while (0)
/* A page that can be read only, with `size` as its first dword. */
static BYTE *read_only(DWORD size) {
  DWORD old;
  VirtualProtect(ro, 4096, PAGE_READWRITE, &old);
  *(DWORD *)ro = size;
  VirtualProtect(ro, 4096, PAGE_READONLY, &old);
  return ro;
}
static void note(int message, int state, int error) {
  if (!notes++) first_message = message, first_state = state, first_error = error;
}
static VOID WINAPI notify0(UINT message, DWORD state, DWORD error) { note(message, state, error); }
static VOID WINAPI notify1(HANDLE c, UINT message, DWORD state, DWORD error, DWORD more) {
  note(message, state, error);
}
static DWORD WINAPI notify2(DWORD id, DWORD sub, HANDLE c, UINT message, DWORD state, DWORD error,
                            DWORD more) {
  note(message, state, error);
  return 1;
}
static UINT dial_message;
static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l) {
  if (m == dial_message || m == 0xCCCD) note(m, w, l);
  return DefWindowProcA(h, m, w, l);
}
static void pump(DWORD ms) {
  MSG msg;
  DWORD start = GetTickCount();
  while (GetTickCount() - start < ms) {
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessageA(&msg);
    Sleep(20);
  }
}
static void dial(char *what, Fn f, void *ext, char *book, DWORD type, void *notifier) {
  char text[128];
  notes = 0;
  first_message = first_state = first_error = 0;
  fill(1052, "None");
  r = GUARD(f(ext, book, buf, type, notifier, &conn));
  wsprintfA(text, "dial %s", what);
  after(text, "None");
  pump(2000);
  line("  %d notifications, the first %x %d %d", notes, first_message, first_state, first_error);
}
/* The bytes whose names (the byte alone, or between two letters) give a
   result other than 0. */
static void names(Fn f, int inside) {
  char text[900], one[8], name[4];
  int c, n = 0;
  DWORD other = 0;
  text[0] = 0;
  for (c = 1; c < 256; c++) {
    name[0] = inside ? 'a' : c;
    name[1] = inside ? c : 0;
    name[2] = 'b';
    name[3] = 0;
    r = GUARD(f(NULL, name));
    if (r) {
      if (r != 123) other = r;
      wsprintfA(one, " %02x", c);
      if (n++ < 200) lstrcatA(text, one);
    }
  }
  line("names %s fail:%s, a result other than 123: %lu", inside ? "aXb" : "X", text, other);
}
void start(void) {
  Fn devices, dialf, get, set, status, proj, props, str, valid, ren, del;
  static char *plain[][2] = {{"RasEnumDevices", "RasEnumDevicesA"},
    {"RasGetEntryProperties", "RasGetEntryPropertiesA"},
    {"RasValidateEntryName", "RasValidateEntryNameA"}, {"RasRenameEntry", "RasRenameEntryA"},
    {"RasDeleteEntry", "RasDeleteEntryA"}};
  static char *olds[] = {"", "a*b", "  ", "Other"};
  char what[128], big[300];
  WNDCLASSA wc;
  HWND wnd;
  OSVERSIONINFOA v;
  int i;
  file = CreateFileA("C:\\RAS.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
  SetUnhandledExceptionFilter(fault);
  v.dwOSVersionInfoSize = sizeof v;
  GetVersionExA(&v);
  line("Windows %lu.%lu build %lx '%s'", v.dwMajorVersion, v.dwMinorVersion, v.dwBuildNumber, v.szCSDVersion);
  ras = LoadLibraryA("RASAPI32.DLL");
  line("module %s", ras ? "loaded" : "missing");
  if (!ras) { line("done"); ExitProcess(0); }
  {
    HMODULE ver = LoadLibraryA("VERSION.DLL");
    static BYTE info[8192];
    VS_FIXEDFILEINFO *ffi;
    UINT n;
    char path[MAX_PATH];
    GetModuleFileNameA(ras, path, sizeof path);
    if (ver && GetProcAddress(ver, "GetFileVersionInfoA")(path, 0, sizeof info, info) &&
        GetProcAddress(ver, "VerQueryValueA")(info, "\\", &ffi, &n))
      line("RASAPI32.DLL %lu.%lu.%lu.%lu", ffi->dwFileVersionMS >> 16, ffi->dwFileVersionMS & 0xffff,
           ffi->dwFileVersionLS >> 16, ffi->dwFileVersionLS & 0xffff);
  }
  none = VirtualAlloc(NULL, 0x10000, MEM_RESERVE, PAGE_NOACCESS);
  ro = VirtualAlloc(NULL, 4096, MEM_COMMIT, PAGE_READWRITE);
  /* A page with nothing after it. */
  edge = VirtualAlloc(NULL, 0x10000, MEM_RESERVE, PAGE_NOACCESS);
  VirtualAlloc(edge, 4096, MEM_COMMIT, PAGE_READWRITE);
#define F(var, name) var = (Fn)GetProcAddress(ras, name); if (!var) line("%s isn't there", name)
  F(devices, "RasEnumDevicesA"); F(dialf, "RasDialA"); F(get, "RasGetEntryDialParamsA");
  F(set, "RasSetEntryDialParamsA"); F(status, "RasGetConnectStatusA"); F(proj, "RasGetProjectionInfoA");
  F(props, "RasGetEntryPropertiesA"); F(str, "RasGetErrorStringA"); F(valid, "RasValidateEntryNameA");
  F(ren, "RasRenameEntryA"); F(del, "RasDeleteEntryA");
  for (i = 0; i < 5; i++)
    line("%s: %s", plain[i][0],
         GetProcAddress(ras, plain[i][0]) == GetProcAddress(ras, plain[i][1]) ? "the A function's address" : "its own address");
  line("== RasEnumDevicesA");
  fill(0, NULL); cb = 0; r = GUARD(devices(NULL, &cb, &count)); after("devices, first, cb 0", NULL);
  T("devices, NULL cb", 152, NULL, devices(buf, NULL, &count));
  T("devices, bad size", 4, NULL, devices(buf, &cb, &count));
  T("devices, the first that lists", 152, NULL, devices(buf, &cb, &count));
  T("devices, the second", 152, NULL, devices(buf, &cb, &count));
  T("devices, cb read-only", 152, NULL, devices(buf, read_only(152), &count));
  T("devices, cb read-only and 0", 152, NULL, devices(buf, read_only(0), &count));
  T("devices, count read-only", 152, NULL, devices(buf, &cb, read_only(0)));
  T("devices, buffer read-only", 0, NULL, devices(read_only(152), &cb, &count));
  line("== RasGetEntryPropertiesA");
  T("properties, cb read-only", 1768, NULL, props(NULL, "", buf, read_only(1768), NULL, &dev));
  T("properties, cb read-only and 0", 1768, NULL, props(NULL, "", buf, read_only(0), NULL, &dev));
  T("properties, entry read-only", 1768, NULL, props(NULL, "", read_only(1768), &cb, buf + 3000, &dev));
  T("properties, device buffer read-only", 1768, NULL, props(NULL, "", buf, &cb, read_only(1), &dev));
  T("properties, device cb read-only", 1768, NULL, props(NULL, "", buf, &cb, buf + 3000, read_only(512)));
  *(DWORD *)(edge + 4096 - 1764) = 1768;
  T("properties, entry 4 bytes over the edge", 1768, NULL, props(NULL, "", edge + 4096 - 1764, &cb, buf + 3000, &dev));
  T("properties, device buffer 4 bytes over the edge", 1768, NULL, props(NULL, "", buf, &cb, edge + 4096 - 508, &dev));
  T("properties, device buffer 1 byte before the edge", 1768, NULL, props(NULL, "", buf, &cb, edge + 4095, &dev));
  line("== the others: errors and pointers");
  T("get params", 1052, "None", get(NULL, buf, &count));
  T("get params, no name", 1052, "", get(NULL, buf, &count));
  T("get params, dwSize 0", 0, "None", get(NULL, buf, &count));
  T("get params, NULL flag", 1052, "None", get(NULL, buf, NULL));
  T("get params, bad params", 1052, "None", get(NULL, none, &count));
  T("get params, params read-only", 1052, "None", get(NULL, read_only(1052), &count));
  T("get params, bad flag", 1052, "None", get(NULL, buf, none));
  T("get params, named book", 1052, "None", get("C:\\NONE.PBK", buf, &count));
  T("set params", 1052, "None", set(NULL, buf, 0));
  T("set params, remove", 1052, "None", set(NULL, buf, 1));
  T("set params, no name", 1052, "", set(NULL, buf, 0));
  T("set params, dwSize 0", 0, "None", set(NULL, buf, 0));
  T("set params, bad params", 1052, "None", set(NULL, none, 0));
  T("status, read-only", 0, NULL, status(0x1234, read_only(160)));
  T("status, right size", 160, NULL, status(0x1234, buf));
  T("projection", 40, NULL, proj(0x1234, 0x8021, buf, &cb));
  T("projection, bad buffer", 40, NULL, proj(0x1234, 0x8021, none, &cb));
  T("projection, bad cb", 40, NULL, proj(0x1234, 0x8021, buf, none));
  T("hang up", 0, NULL, ((Fn)GetProcAddress(ras, "RasHangUpA"))(0x1234));
  T("error string 623", 0, NULL, str(623, buf, 512));
  T("error string 623, 1 byte", 0, NULL, str(623, buf, 1));
  T("error string 5", 0, NULL, str(5, buf, 512));
  T("error string 751", 0, NULL, str(751, buf, 512));
  T("error string 5, bad buffer", 0, NULL, str(5, none, 512));
  T("validate None", 0, NULL, valid(NULL, "None"));
  T("validate a*b", 0, NULL, valid(NULL, "a*b"));
  T("validate, bad pointer", 0, NULL, valid(NULL, none));
  T("validate, named book", 0, NULL, valid("C:\\NONE.PBK", "None"));
  T("validate, bad book", 0, NULL, valid(none, "None"));
  T("rename None", 0, NULL, ren(NULL, "None", "Other"));
  T("rename None, named book", 0, NULL, ren("C:\\NONE.PBK", "None", "Other"));
  T("rename, bad old", 0, NULL, ren(NULL, none, "Other"));
  T("rename, bad new", 0, NULL, ren(NULL, "None", none));
  T("rename, NULL old", 0, NULL, ren(NULL, NULL, "Other"));
  T("rename, NULL new", 0, NULL, ren(NULL, "None", NULL));
  T("rename to a*b", 0, NULL, ren(NULL, "None", "a*b"));
  for (i = 0; i < 4; i++) {
    wsprintfA(what, "rename '%s'", olds[i]);
    T(what, 0, NULL, ren(NULL, olds[i], "Other"));
    wsprintfA(what, "delete '%s'", olds[i]);
    T(what, 0, NULL, del(NULL, olds[i]));
  }
  for (i = 0; i < 257; i++) big[i] = 'a';
  big[257] = 0;
  T("rename 257 characters", 0, NULL, ren(NULL, big, "Other"));
  big[256] = 0;
  T("rename 256 characters", 0, NULL, ren(NULL, big, "Other"));
  T("delete, named book", 0, NULL, del("C:\\NONE.PBK", "None"));
  T("delete, bad name", 0, NULL, del(NULL, none));
  T("delete, NULL", 0, NULL, del(NULL, NULL));
  names(valid, 0);
  names(valid, 1);
  /* Numbers from 751 that leave the buffer alone, and ones that don't. */
  for (i = 740; i < 1000; i++) {
    static int was = -1;
    int now;
    fill(0, NULL);
    r = GUARD(str(i, buf, 512));
    now = buf[0] == 0 && buf[1] == 0 && buf[4] == 0xCC ? r ? 1 : 2 : 3;
    /* fill() makes the first dword 0, so a text shows in it. */
    *(DWORD *)buf = 0xCCCCCCCC;
    GUARD(str(i, buf, 512));
    now = buf[0] == 0xCC ? 0 : buf[0] == 0 ? 1 : 2;
    now = now * 1000 + r;
    if (now != was) line("error string from %d: %lu, buffer %s", i, r,
                         now / 1000 == 0 ? "left alone" : now / 1000 == 1 ? "empty string" : "text");
    was = now;
  }
  line("== RasDialA");
  T("dial", 1052, "None", dialf(NULL, NULL, buf, 0, NULL, &conn));
  T("dial, dwSize 0", 0, "None", dialf(NULL, NULL, buf, 0, NULL, &conn));
  T("dial, NULL connection", 1052, "None", dialf(NULL, NULL, buf, 0, NULL, NULL));
  T("dial, bad params", 1052, "None", dialf(NULL, NULL, none, 0, NULL, &conn));
  T("dial, params read-only", 1052, "None", dialf(NULL, NULL, read_only(1052), 0, NULL, &conn));
  T("dial, bad connection", 1052, "None", dialf(NULL, NULL, buf, 0, NULL, none));
  T("dial, connection read-only", 1052, "None", dialf(NULL, NULL, buf, 0, NULL, read_only(0)));
  for (i = 0; i < sizeof wc; i++) ((BYTE *)&wc)[i] = 0;
  wc.lpfnWndProc = proc;
  wc.lpszClassName = "RasRest";
  RegisterClassA(&wc);
  wnd = CreateWindowA("RasRest", "RasRest", WS_OVERLAPPEDWINDOW, 0, 0, 100, 100, NULL, NULL, NULL, NULL);
  dial_message = RegisterWindowMessageA("RasDialEvent");
  dial("function 0", dialf, NULL, NULL, 0, notify0);
  dial("function 1", dialf, NULL, NULL, 1, notify1);
  dial("function 2", dialf, NULL, NULL, 2, notify2);
  dial("window", dialf, NULL, NULL, 0xFFFFFFFF, wnd);
  dial("type 5", dialf, NULL, NULL, 5, notify0);
  dial("named book", dialf, NULL, "C:\\NONE.PBK", 0, NULL);
  {
    static DWORD ext[4] = {16, 0, 0, 0};
    static DWORD bad[4] = {5, 0, 0, 0};
    dial("extensions", dialf, ext, NULL, 0, NULL);
    dial("extensions of a wrong size", dialf, bad, NULL, 0, NULL);
    dial("bad extensions", dialf, none, NULL, 0, NULL);
  }
  line("done");
  ExitProcess(0);
}
