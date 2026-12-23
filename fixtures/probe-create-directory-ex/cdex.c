/* What CreateDirectoryExA does on Windows 98 SE: the last error, the
   attributes of the new directory, and which of two errors comes first. */
#include <windows.h>
static HANDLE file;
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
static char *show(char *s) { return !s ? "NULL" : s == (char *)1 ? "1" : s; }
static void copy(char *from, char *to) {
  DWORD r, e, a;
  SetLastError(0x1234);
  r = CreateDirectoryExA(from, to, NULL);
  e = GetLastError();
  a = to && to != (char *)1 ? GetFileAttributesA(to) : 0;
  line("ex %s -> %s: %d error %lu attributes %lx", show(from), show(to), r, e, a);
}
static void plain(char *to) {
  DWORD r, e;
  SetLastError(0x1234);
  r = CreateDirectoryA(to, NULL);
  e = GetLastError();
  line("plain %s: %d error %lu", show(to), r, e);
}
static void make(char *name, DWORD attributes) {
  CreateDirectoryA(name, NULL);
  SetFileAttributesA(name, attributes);
  line("%s attributes %lx", name, GetFileAttributesA(name));
}
static void put(char *name) {
  CloseHandle(CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL));
}
/* MSVCRT's _mkdir: its result, errno, _doserrno and the last error. */
static void crt(char *to) {
  static int(__cdecl *mkdir)(char *);
  static int *(__cdecl *error)(void);
  static DWORD *(__cdecl *dos)(void);
  int r;
  DWORD e;
  if (!mkdir) {
    HMODULE m = LoadLibraryA("MSVCRT.DLL");
    mkdir = (void *)GetProcAddress(m, "_mkdir");
    error = (void *)GetProcAddress(m, "_errno");
    dos = (void *)GetProcAddress(m, "__doserrno");
  }
  *error() = 0;
  *dos() = 0;
  SetLastError(0x1234);
  r = mkdir(to);
  e = GetLastError();
  line("_mkdir %s: %d error %lu errno %d doserrno %lu", show(to), r, e, *error(), *dos());
}
static void secured(char *what, char *from, char *to) {
  int r;
  SetLastError(0x1234);
  r = from ? CreateDirectoryExA(from, to, (void *)1) : CreateDirectoryA(to, (void *)1);
  line("%s: %d error %lu", what, r, GetLastError());
}
void start(void) {
  static char *bad[] = {"C:\\CDX\\T",   "C:\\CDX\\F",  "C:\\CDX\\NONE\\X",
                        "C:\\CDX\\A*B", "",            NULL,
                        "C:\\",         "C:\\CDX\\.",  "Q:\\X",
                        "C:\\CDX\\A|B", "NUL",         (char *)1};
  static char *more[] = {"C:",           "Q:",           "Q:\\",
                         "C:\\CDX\\F\\X", "C:\\CDX\\N?",  "C:\\CDX\\*",
                         "C:\\CDX\\A<B",  "C:\\CDX\\A\"B", "C:\\CDX\\A:B",
                         "C:\\CDX\\CON",  "C:\\CDX\\...",  "C:\\CDX\\ ",
                         "C:\\CDX\\N\\.."};
  static char *from[] = {"C:\\CDX\\T", "C:\\CDX\\MISSING", NULL};
  WIN32_FIND_DATAA found;
  HANDLE h;
  int i, j;
  char name[64];
  file = CreateFileA("C:\\CDX.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
  CreateDirectoryA("C:\\CDX", NULL);
  SetCurrentDirectoryA("C:\\CDX");
  make("C:\\CDX\\T", FILE_ATTRIBUTE_NORMAL);
  make("C:\\CDX\\TR", FILE_ATTRIBUTE_READONLY);
  make("C:\\CDX\\TH", FILE_ATTRIBUTE_HIDDEN);
  make("C:\\CDX\\TS", FILE_ATTRIBUTE_SYSTEM);
  make("C:\\CDX\\TA", FILE_ATTRIBUTE_ARCHIVE);
  make("C:\\CDX\\TALL", 0x27);
  put("C:\\CDX\\F");
  put("C:\\CDX\\FH");
  SetFileAttributesA("C:\\CDX\\FH", FILE_ATTRIBUTE_HIDDEN);
  put("C:\\CDX\\T\\INSIDE.TXT");
  CreateDirectoryA("C:\\CDX\\T\\SUB", NULL);
  line("== the template");
  copy("C:\\CDX\\T", "C:\\CDX\\N1");
  copy("C:\\CDX\\TR", "C:\\CDX\\N2");
  copy("C:\\CDX\\TH", "C:\\CDX\\N3");
  copy("C:\\CDX\\TS", "C:\\CDX\\N4");
  copy("C:\\CDX\\TA", "C:\\CDX\\N5");
  copy("C:\\CDX\\TALL", "C:\\CDX\\N6");
  copy("C:\\CDX\\F", "C:\\CDX\\N7");
  copy("C:\\CDX\\FH", "C:\\CDX\\N8");
  copy("C:\\CDX\\MISSING", "C:\\CDX\\N9");
  copy("C:\\CDX\\NONE\\X", "C:\\CDX\\N10");
  copy("", "C:\\CDX\\N11");
  copy(NULL, "C:\\CDX\\N12");
  copy("C:\\", "C:\\CDX\\N13");
  copy("C:\\CDX\\TH\\", "C:\\CDX\\N14");
  copy("C:\\CDX\\TH*", "C:\\CDX\\N15");
  copy("TH", "N16");
  copy(".", "C:\\CDX\\N17");
  copy("Q:\\X", "C:\\CDX\\N18");
  copy("C:/CDX/TH", "C:/CDX/N19");
  copy("C:\\CDX\\TH", "C:\\CDX\\N20\\");
  copy("C:\\CDX\\TH", "C:\\CDX\\A long name");
  copy("NUL", "C:\\CDX\\N21");
  copy((char *)1, "C:\\CDX\\N22");
  copy("C:\\CDX\\T", "C:\\CDX\\T\\N23");
  h = FindFirstFileA("C:\\CDX\\N1\\*.*", &found);
  while (h != INVALID_HANDLE_VALUE) {
    line("in N1: %s", found.cFileName);
    if (!FindNextFileA(h, &found)) break;
  }
  FindClose(h);
  line("== the new name");
  for (j = 0; j < 12; j++) plain(bad[j]);
  for (j = 0; j < 13; j++) plain(more[j]);
  for (j = 0; j < 13; j++) copy(from[0], more[j]);
  for (j = 0; j < 13; j++) {
    wsprintfA(name, "C:\\CDX\\M%d", j);
    copy(more[j], name);
  }
  {
    static char deep[320];
    lstrcpyA(deep, "C:\\CDX\\");
    for (i = 7; i < 300; i++) deep[i] = 'L';
    plain(deep);
    deep[200] = 0;
    plain(deep);
    SetLastError(0x1234);
    i = CreateDirectoryA("C:\\CDX\\N40", (void *)1);
    line("plain bad security: %d error %lu", i, GetLastError());
  }
  for (i = 0; i < 3; i++)
    for (j = 0; j < 12; j++) copy(from[i], bad[j]);
  line("== the wide one");
  SetLastError(0x1234);
  i = CreateDirectoryExW(L"C:\\CDX\\T", L"C:\\CDX\\W", NULL);
  line("wide: %d error %lu", i, GetLastError());
  /* A security descriptor and the one more argument's place. */
  {
    SECURITY_ATTRIBUTES sa = {sizeof sa, NULL, TRUE};
    SetLastError(0x1234);
    wsprintfA(name, "C:\\CDX\\N30");
    i = CreateDirectoryExA("C:\\CDX\\TH", name, &sa);
    line("security: %d error %lu attributes %lx", i, GetLastError(), GetFileAttributesA(name));
    SetLastError(0x1234);
    i = CreateDirectoryExA("C:\\CDX\\TH", "C:\\CDX\\N31", (void *)1);
    line("bad security: %d error %lu", i, GetLastError());
  }
  secured("bad security, no template", "C:\\CDX\\MISSING", "C:\\CDX\\N32");
  secured("bad security, a name that is there", "C:\\CDX\\TH", "C:\\CDX\\T");
  secured("plain bad security, a name that is there", NULL, "C:\\CDX\\T");
  secured("plain bad security, an empty name", NULL, "");
  line("== relative names of dots and spaces");
  plain("...");
  plain(" ");
  plain("... ");
  copy("...", "C:\\CDX\\N50");
  copy(" ", "C:\\CDX\\N51");
  h = CreateFileA("C:\\CDX\\TR\\NEW.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
  line("a file in the read-only directory: %s", h == INVALID_HANDLE_VALUE ? "not made" : "made");
  CloseHandle(h);
  line("== _mkdir");
  crt("C:\\CDX\\K1");
  crt("C:\\CDX\\K2\\");
  for (j = 0; j < 12; j++) crt(bad[j]);
  for (j = 0; j < 13; j++) crt(more[j]);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
