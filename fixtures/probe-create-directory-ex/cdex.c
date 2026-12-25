/* What CreateDirectoryExA does on Windows 98 SE: the last error, the
   attributes of the new directory, and which of two errors comes first. */
#include <windows.h>
static HANDLE file;
static void line(char *fmt, ...) {
  char text[1024];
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
static void from_cd(char *what, char *from, char *to) {
  int r;
  SetLastError(0x1234);
  r = CreateDirectoryExA(from, to, NULL);
  line("like %s, %d error %lu, attributes %lx", what, r, GetLastError(), GetFileAttributesA(to));
}
/* A name of `length` characters: `start`, then `c` to the end. */
static void longer(char *name, char *start, int length, char c) {
  int i = lstrlenA(start);
  lstrcpyA(name, start);
  for (; i < length; i++) name[i] = c;
  name[length] = 0;
}
void start(void) {
  /* TH is hidden, and U and V in it have no attribute. */
  static char *names[] = {
      "C:\\CDX\\TH\\...",     "C:\\CDX\\TH\\ ",       "C:\\CDX\\TH\\U\\...",
      "C:\\CDX\\TH\\U\\ ",     "C:\\CDX\\TH\\U\\V\\...", "C:\\CDX\\TH\\U\\....",
      "C:\\CDX\\TH\\... ",    "C:\\CDX\\TH\\. ",      "C:\\CDX\\TH\\.. ",
      "C:\\CDX\\TH\\ .",      "C:\\CDX\\TH\\  ",      "... ",
      ". ",                     "C:\\...",               "C:\\ ",
      "C:\\CDX\\...\\X1",     "C:\\CDX\\ \\X2",       "C:\\A*B\\X",
      "C:\\A|B\\X",           "C:\\A:B\\X",           "C:\\A\"B\\X",
      "C:\\NONE\\A*B",        "C:\\NONE\\A|B",        "C:\\NONE\\A:B",
      "Q:\\A*B",              "Q:\\A|B",              "C:\\NONE\\NUL",
      "C:\\NONE\\CON",        "Q:\\NUL",              "C:\\CDX\\A>B",
      "C:\\CDX\\NUL.TXT",     "NUL.TXT",               "NUL:",
      "NUL\\",                "C:\\CDX\\NUL\\",       "CON",
      "PRN",                    "AUX",                    "COM1",
      "COM2",                   "COM4",                   "COM5",
      "LPT1",                   "LPT3",                   "LPT4",
      "CLOCK$",                 "C:\\CDX\\COM1.A",      "\\\\a",
      "\\\\",                 "\\\\server\\share\\X", "\\\\server",
      "C:\\CDX\\A\001B",     "C:\\CDX\\A\037B",     "C:\\CDX\\A\tB",
      "C:\\CDX\\A/B",         "C:\\CDX\\\\X3",        "C:\\CDX\\X4.",
      "C:\\CDX\\X5 ",         "C:\\CDX\\ X6",         "\\",
      "C:X7",                   "C:\\CDX\\T\\..\\X8",   "1:\\X",
      "CC:\\X"};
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
  line("== long names");
  {
    static char name[400], other[400];
    static int sizes[] = {244, 245, 246, 247, 248, 249, 255, 256, 257, 258, 259, 260, 261, 262};
    for (j = 0; j < 14; j++) {
      longer(name, "C:\\CDX\\", sizes[j], 'P');
      plain(name);
      longer(name, "C:\\CDX\\", sizes[j], 'E');
      copy("C:\\CDX\\T", name);
      longer(name, "C:\\CDX\\", sizes[j], 'M');
      crt(name);
    }
    /* A name relative to C:\CDX, and one with a backslash after it. */
    longer(name, "", 238, 'R');
    plain(name);
    longer(name, "", 241, 'R');
    plain(name);
    longer(name, "", 245, 'R');
    plain(name);
    longer(name, "", 252, 'R');
    plain(name);
    longer(name, "C:\\CDX\\", 246, 'B');
    lstrcatA(name, "\\");
    plain(name);
    longer(name, "C:\\CDX\\", 247, 'B');
    lstrcatA(name, "\\");
    plain(name);
    longer(name, "C:\\CDX\\", 300, 'M');
    crt(name);
    /* Long names that can't be made for another reason too. */
    longer(name, "C:\\NONE\\", 300, 'X');
    plain(name);
    longer(name, "Q:\\", 300, 'X');
    plain(name);
    longer(name, "C:\\CDX\\*", 300, 'X');
    plain(name);
    longer(name, "C:\\CDX\\|", 300, 'X');
    plain(name);
    /* Long templates. */
    longer(name, "C:\\CDX\\", 250, 'T');
    copy(name, "C:\\CDX\\L1");
    longer(name, "C:\\CDX\\", 259, 'T');
    copy(name, "C:\\CDX\\L2");
    longer(name, "C:\\CDX\\", 260, 'T');
    copy(name, "C:\\CDX\\L3");
    longer(name, "C:\\CDX\\", 300, 'T');
    copy(name, "C:\\CDX\\L4");
    longer(other, "C:\\CDX\\", 300, 'N');
    copy(name, other);
    copy("C:\\CDX\\MISSING", other);
  }
  line("== more names");
  CreateDirectoryA("C:\\CDX\\TH\\U", NULL);
  CreateDirectoryA("C:\\CDX\\TH\\U\\V", NULL);
  for (j = 0; j < sizeof names / sizeof *names; j++) {
    plain(names[j]);
    copy("C:\\CDX\\T", names[j]);
    wsprintfA(name, "C:\\CDX\\P%d", j);
    copy(names[j], name);
    crt(names[j]);
  }
  /* A CD's root, first folder and first file as templates. */
  if (GetDriveTypeA("D:\\") == DRIVE_CDROM && (h = FindFirstFileA("D:\\*.*", &found)) != INVALID_HANDLE_VALUE) {
    static char name[300];
    int dirs = 0, files = 0;
    line("== a CD");
    line("the CD's root has the attributes %lx", GetFileAttributesA("D:\\"));
    from_cd("its root", "D:\\", "C:\\CDX\\D0");
    do {
      int dir = (found.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) != 0;
      if (found.cFileName[0] == '.' || (dir ? dirs++ : files++)) continue;
      wsprintfA(name, "D:\\%s", found.cFileName);
      line("its first %s has the attributes %lx", dir ? "folder" : "file", GetFileAttributesA(name));
      from_cd(dir ? "its first folder" : "its first file", name, dir ? "C:\\CDX\\D1" : "C:\\CDX\\D2");
    } while (FindNextFileA(h, &found));
    FindClose(h);
    plain("D:\\NEW");
    copy("C:\\CDX\\T", "D:\\NEW");
    crt("D:\\NEW");
  }
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
