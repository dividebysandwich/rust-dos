#include <windows.h>
/* CWinApp's WriteProfileInt and WriteProfileString, to the registry and
   to an .INI file. See README.md. */
static HANDLE file;
static HMODULE mfc;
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
static DWORD fn(WORD ord) {
  return (DWORD)GetProcAddress(mfc, (LPCSTR)(DWORD)ord);
}
/* A thiscall method, with last error 4242 before it. `last` has the one
   after it. */
static DWORD last;
static DWORD call(WORD ord, void *self, int argc, DWORD a, DWORD b, DWORD c,
                  DWORD d) {
  DWORD target = fn(ord), v[4], saved, after, result;
  v[0] = a; v[1] = b; v[2] = c; v[3] = d;
  SetLastError(4242);
  __asm {
    mov saved, esp
    mov ecx, argc
  next:
    test ecx, ecx
    jz go
    dec ecx
    push dword ptr v[ecx * 4]
    jmp next
  go:
    mov ecx, self
    call target
    mov result, eax
    mov after, esp
    mov esp, saved
  }
  last = GetLastError();
  if (after != saved) line("unbalanced %d", ord);
  return result;
}
#define ptr(x) ((DWORD)(x))
#define APP_NAME 31
#define REGISTRY_KEY 32
#define PROFILE_NAME 37
static DWORD app[256], av[41];
static char longer[5001];

static char *shown(DWORD text) { return text ? (char *)text : "(null)"; }
static void names(void) {
  line("names: application=%s key=%s profile=%s", shown(app[APP_NAME]),
       shown(app[REGISTRY_KEY]), shown(app[PROFILE_NAME]));
}

/* MFC42's own calls of MSVCRT's free, seen through its import table. The
   built-in MFC42 has none. */
static void(__cdecl *real_free)(void *);
static DWORD freed[64];
static int frees;
static void __cdecl seen_free(void *p) {
  if (frees < 64) freed[frees++] = ptr(p);
  real_free(p);
}
static void watch_frees(void) {
  BYTE *base = (BYTE *)mfc;
  IMAGE_NT_HEADERS *nt = (void *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
  DWORD at = nt->OptionalHeader.DataDirectory[1].VirtualAddress, old;
  DWORD hook = ptr(seen_free), *slot;
  IMAGE_IMPORT_DESCRIPTOR *d = (void *)(base + at);
  real_free = (void(__cdecl *)(void *))GetProcAddress(
      GetModuleHandleA("MSVCRT.DLL"), "free");
  if (!at || !real_free) return;
  for (; d->Name; d++)
    for (slot = (DWORD *)(base + d->FirstThunk); *slot; slot++)
      if (*slot == ptr(real_free)) {
        VirtualProtect(slot, 4, PAGE_READWRITE, &old);
        *slot = hook;
        line("watching free");
        return;
      }
}
static int was_freed(DWORD p) {
  int i;
  for (i = 0; i < frees; i++)
    if (freed[i] == p) return 1;
  return 0;
}
/* What a call does with the texts that the three fields had before it. */
static DWORD had[3];
static void before(void) {
  had[0] = app[APP_NAME];
  had[1] = app[REGISTRY_KEY];
  had[2] = app[PROFILE_NAME];
  frees = 0;
}
static void after(char *tag) {
  line("%s frees: application=%d key=%d profile=%d", tag, was_freed(had[0]),
       was_freed(had[1]), was_freed(had[2]));
  line("%s changes: application=%d key=%d profile=%d", tag,
       app[APP_NAME] != had[0], app[REGISTRY_KEY] != had[1],
       app[PROFILE_NAME] != had[2]);
}
static void set_key(char *key) {
  before();
  call(6117, app, 1, ptr(key), 0, 0, 0);
  line("SetRegistryKey last=%d", last);
  after("SetRegistryKey");
}
static void write_int(char *tag, char *section, char *entry, DWORD value) {
  DWORD r = call(6402, app, 3, ptr(section), ptr(entry), value, 0);
  line("int %s: returns=%d last=%d", tag, r, last);
}
static void write_text(char *tag, char *section, char *entry, char *value) {
  DWORD r = call(6403, app, 3, ptr(section), ptr(entry), ptr(value), 0);
  line("string %s: returns=%d last=%d", tag, r, last);
}
static void read_int(char *section, char *entry) {
  DWORD r = call(3521, app, 3, ptr(section), ptr(entry), 71, 0);
  line("  GetProfileInt=%d last=%d", r, last);
}
static void read_text(char *section, char *entry, char *missing) {
  DWORD word;
  char *p;
  DWORD r = call(3522, app, 4, ptr(&word), ptr(section), ptr(entry),
                 ptr(missing));
  p = (char *)word;
  line("  GetProfileString length=%d text=%.40s returned=%d last=%d",
       lstrlenA(p), p, r == ptr(&word), last);
  call(800, &word, 0, 0, 0, 0, 0);
}

/* The registry, as it is under the vendor's key. */
static char vendor_key[] = "Software\\Historical Writer";
static void value(char *path, char *name) {
  char full[200], text[80];
  static BYTE data[6000];
  DWORD type = 0, size = sizeof data, i, n = 0;
  HKEY key;
  LONG r;
  wsprintfA(full, "%s\\%s", vendor_key, path);
  r = RegOpenKeyExA(HKEY_CURRENT_USER, full, 0, KEY_READ, &key);
  if (r) {
    line("  key %s: error %d", path, r);
    return;
  }
  r = RegQueryValueExA(key, name, NULL, &type, data, &size);
  if (r) {
    line("  value %s: error %d", name ? name : "(default)", r);
  } else {
    text[0] = 0;
    for (i = 0; i < size && i < 12; i++)
      n += wsprintfA(text + n, "%02x ", data[i]);
    line("  value %s: type=%d size=%d %s", name ? name : "(default)", type,
         size, text);
  }
  RegCloseKey(key);
}
static void tree(char *path, int depth) {
  char full[200], name[80];
  DWORD i, size, type;
  HKEY key;
  if (RegOpenKeyExA(HKEY_CURRENT_USER, path, 0, KEY_READ, &key)) {
    line("  no key at depth %d", depth);
    return;
  }
  for (i = 0;; i++) {
    size = sizeof name;
    if (RegEnumValueA(key, i, name, &size, NULL, &type, NULL, NULL)) break;
    line("  %d value %s", depth, name[0] ? name : "(default)");
  }
  for (i = 0; !RegEnumKeyA(key, i, name, sizeof name); i++) {
    line("  %d key %s", depth, name);
    wsprintfA(full, "%s\\%s", path, name);
    tree(full, depth + 1);
  }
  RegCloseKey(key);
}

/* The .INI file, as USER's own call reads it. */
static void ini(char *section, char *entry) {
  static char text[6000];
  DWORD n = GetPrivateProfileStringA(section, entry, "(none)", text,
                                     sizeof text, (char *)app[PROFILE_NAME]);
  line("  file has length=%d %.40s", n, text);
}

static void to_file(void) {
  names();
  write_int("new", "Example", "Score", 42);
  ini("Example", "Score");
  read_int("Example", "Score");
  write_int("negative", "Example", "Score", (DWORD)-7);
  ini("Example", "Score");
  read_int("Example", "Score");
  write_int("lowest", "Example", "Score", 0x80000000);
  ini("Example", "Score");
  read_text("Example", "Score", "missing");
  write_text("new", "Example", "Name", "Ada");
  ini("Example", "Name");
  read_text("Example", "Name", "missing");
  read_int("Example", "Name");
  write_text("empty", "Example", "Name", "");
  ini("Example", "Name");
  read_text("Example", "Name", "missing");
  write_text("long", "Example", "Name", longer);
  ini("Example", "Name");
  read_text("Example", "Name", "missing");
  write_text("removed", "Example", "Name", NULL);
  ini("Example", "Name");
  read_text("Example", "Name", "missing");
  read_text("Example", "Name", NULL);
  read_int("Example", "Name");
  write_text("removed again", "Example", "Name", NULL);
  write_text("no section left", "Example", NULL, NULL);
  ini("Example", "Score");
  write_text("no section there", "Absent", NULL, NULL);
}
/* KERNEL32's own calls, for the last error of one that finds no file.
   Windows keeps the last files in memory for a while, so each case has a
   name of its own. */
static char *fresh(int titled) {
  static char name[40];
  static int n;
  wsprintfA(name, "C:\\PROF%c%d.INI", titled ? 'T' : 'P', n++);
  return name;
}
static void note(char *tag, DWORD r, char *name) {
  last = GetLastError();
  line("%s: returns=%d last=%d attributes=%x", tag, r, last,
       GetFileAttributesA(name));
}
static void made(char *tag, char *name, char *entry, char *text) {
  SetLastError(4242);
  note(tag, WritePrivateProfileStringA("Example", entry, text, name), name);
}
static void files(int titled) {
  char text[80], *name = fresh(titled);
  made("WritePrivateProfileString makes a file", name, "Name", "Ada");
  made("  changes it", name, "Name", "Bob");
  made("  changes nothing", name, "Name", "Bob");
  made("  adds an entry", name, "Other", "Ada");
  made("  removes an entry", name, "Other", NULL);
  DeleteFileA(name);
  name = fresh(titled);
  made("  removes an entry from no file", name, "Name", NULL);
  DeleteFileA(name);
  name = fresh(titled);
  made("  removes a section from no file", name, NULL, NULL);
  DeleteFileA(name);
  name = fresh(titled);
  SetLastError(4242);
  note("WritePrivateProfileSection makes a file",
       WritePrivateProfileSectionA("Example", "Name=Ada\0", name), name);
  DeleteFileA(name);
  name = fresh(titled);
  SetLastError(4242);
  note("  removes from no file",
       WritePrivateProfileSectionA("Example", NULL, name), name);
  DeleteFileA(name);
  name = fresh(titled);
  SetLastError(4242);
  note("WritePrivateProfileStruct makes a file",
       WritePrivateProfileStructA("Example", "Name", "Ada", 3, name), name);
  DeleteFileA(name);
  name = fresh(titled);
  SetLastError(4242);
  note("GetPrivateProfileInt without a file",
       GetPrivateProfileIntA("Example", "Name", 71, name), name);
  name = fresh(titled);
  SetLastError(4242);
  note("GetPrivateProfileString without a file",
       GetPrivateProfileStringA("Example", "Name", "missing", text,
                                sizeof text, name), name);
  name = fresh(titled);
  SetLastError(4242);
  note("GetPrivateProfileSection without a file",
       GetPrivateProfileSectionA("Example", text, sizeof text, name), name);
  name = fresh(titled);
  SetLastError(4242);
  note("GetPrivateProfileSectionNames without a file",
       GetPrivateProfileSectionNamesA(text, sizeof text, name), name);
}

static void to_registry(void) {
  char vendor[] = "Historical Writer";
  set_key(vendor);
  vendor[0] = 'X';
  names();
  write_text("no section there", "Absent", NULL, NULL);
  tree(vendor_key, 0);
  write_int("new", "Example", "Score", 42);
  tree(vendor_key, 0);
}
static void entries(char *name) {
  char path[100], sub[100];
  HKEY key;
  wsprintfA(path, "%s\\Example", name);
  value(path, "Score");
  read_int("Example", "Score");
  write_int("negative, other case", "EXAMPLE", "SCORE", (DWORD)-7);
  value(path, "Score");
  write_text("over a number", "Example", "Score", "Ada");
  value(path, "Score");
  read_text("Example", "Score", "missing");
  write_int("over a string", "Example", "Score", 9);
  value(path, "Score");
  write_text("empty", "Example", "Name", "");
  value(path, "Name");
  read_text("Example", "Name", "missing");
  write_text("long", "Example", "Name", longer);
  value(path, "Name");
  read_text("Example", "Name", "missing");
  write_int("no entry", "Example", NULL, 5);
  value(path, NULL);
  write_text("empty entry", "Example", "", "x");
  value(path, NULL);
  write_text("removed", "Example", "Name", NULL);
  value(path, "Name");
  write_text("removed again", "Example", "Name", NULL);
  write_text("removed without its section", "Other", "Name", NULL);
  wsprintfA(sub, "%s\\Other", name);
  value(sub, "Name");
  write_int("section with a backslash", "One\\Two", "Score", 1);
  wsprintfA(sub, "%s\\One\\Two", name);
  value(sub, "Score");
  write_int("empty section", "", "Score", 3);
  value(name, "Score");
  tree(vendor_key, 0);
  write_text("section with a key in it", "One", NULL, NULL);
  write_text("section with values", "Example", NULL, "ignored");
  write_text("section again", "Example", NULL, NULL);
  write_text("section after a backslash", "\\Other", NULL, NULL);
  write_text("no section, no entry", NULL, NULL, NULL);
  tree(vendor_key, 0);
}
/* ADVAPI32's own calls with such names, under a key of the probe's. */
static void keys(void) {
  static char *names[] = {"Plain", "Two\\\\Parts", "\\Lead", "Trail\\",
                          "\\\\Pair", "Pair\\\\", "\\\\", "\\", "", NULL};
  int i;
  HKEY base, key;
  for (i = 0; i < 10; i++) {
    LONG made, opened, gone;
    DWORD how = 0;
    RegCreateKeyA(HKEY_CURRENT_USER, "Software\\Historical Writer", &base);
    made = RegCreateKeyExA(base, names[i], 0, NULL, 0, KEY_ALL_ACCESS, NULL,
                           &key, &how);
    if (!made) RegCloseKey(key);
    opened = RegOpenKeyExA(base, names[i], 0, KEY_READ, &key);
    if (!opened) RegCloseKey(key);
    line("key %s: create=%d how=%d open=%d", names[i] ? names[i] : "(null)",
         made, how, opened);
    tree(vendor_key, 0);
    gone = RegDeleteKeyA(base, names[i]);
    line("  delete=%d", gone);
    tree(vendor_key, 0);
    RegCloseKey(base);
    RegDeleteKeyA(HKEY_CURRENT_USER, vendor_key);
  }
}

/* Sections without a name, and with a backslash at an end. */
static void odd_section(char *tag, char *section) {
  line("section %s", tag);
  write_int("number", section, "Score", 5);
  read_int(section, "Score");
  write_text("text", section, "Name", "Ada");
  read_text(section, "Name", "missing");
  tree(vendor_key, 0);
  write_text("entry removed", section, "Name", NULL);
  write_text("section removed", section, NULL, NULL);
  read_int(section, "Score");
  tree(vendor_key, 0);
}
static void odd_sections(void) {
  odd_section("NULL", NULL);
  odd_section("after a backslash", "\\Lead");
  odd_section("before a backslash", "Trail\\");
  odd_section("with two backslashes", "Up\\\\Down");
  odd_section("of a backslash", "\\");
  odd_section("after two backslashes", "\\\\Pair");
  odd_section("before two backslashes", "Pair\\\\");
  odd_section("of two backslashes", "\\\\");
}

/* Calls before AfxWinMain, which names the application. */
static void early(void) {
  names();
  set_key("Historical Writer");
  names();
  write_int("before AfxWinMain", "Early", "Score", 1);
  read_int("Early", "Score");
  tree(vendor_key, 0);
  write_text("section removed", "Early", NULL, NULL);
  tree(vendor_key, 0);
  write_text("empty section, no entry", "", NULL, NULL);
  tree(vendor_key, 0);
  write_int("again", "Early", "Score", 1);
}
static DWORD __fastcall init_early(DWORD *self) {
  names();
  read_int("Early", "Score");
  write_int("in InitInstance", "Later", "Score", 2);
  tree(vendor_key, 0);
  set_key("Historical Writer");
  names();
  write_int("after a second SetRegistryKey", "Last", "Score", 3);
  tree(vendor_key, 0);
  return FALSE;
}
static DWORD __fastcall init(DWORD *self) {
  int i;
  DWORD own;
  for (i = 0; i < 5000; i++) longer[i] = 'a' + i % 26;
  files(FindResourceA(NULL, MAKEINTRESOURCEA(0xe01), RT_STRING) != NULL);
  to_file();
  to_registry();
  entries((char *)app[PROFILE_NAME]);
  /* A program may set the profile's name itself. */
  own = app[PROFILE_NAME];
  app[PROFILE_NAME] = ptr("Changed");
  write_int("under another profile name", "Example", "Score", 6);
  read_int("Example", "Score");
  app[PROFILE_NAME] = own;
  tree(vendor_key, 0);
  set_key("Historical Writer\\Second");
  names();
  write_int("under a second key", "Example", "Score", 7);
  tree(vendor_key, 0);
  write_text("empty section, no entry", "", NULL, NULL);
  tree(vendor_key, 0);
  RegDeleteKeyA(HKEY_CURRENT_USER, vendor_key);
  odd_sections();
  RegDeleteKeyA(HKEY_CURRENT_USER, vendor_key);
  keys();
  return FALSE;
}

/* Run `command` to its end, which writes on in the same log. */
static void run(char *command) {
  static STARTUPINFOA si;
  PROCESS_INFORMATION pi;
  si.cb = sizeof si;
  if (CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, "C:\\", &si,
                     &pi))
    WaitForSingleObject(pi.hProcess, INFINITE);
  SetFilePointer(file, 0, NULL, FILE_END);
}
void start(void) {
  HMODULE exe = GetModuleHandleA(NULL);
  char *p = GetCommandLineA();
  int i, titled;
  char mode = 0;
  titled = FindResourceA(exe, MAKEINTRESOURCEA(0xe01), RT_STRING) != NULL;
  for (; *p; p++)
    if (*p == '/') mode = p[1];
  file = CreateFileA("C:\\PROFILE.TXT", GENERIC_WRITE,
                     FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                     titled || mode ? OPEN_EXISTING : CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(6);
  SetFilePointer(file, 0, NULL, FILE_END);
  mfc = LoadLibraryA("MFC42.DLL");
  if (!mfc) ExitProcess(1);
  line("title resource=%d mode=%c", titled, mode ? mode : '-');
  watch_frees();
  call(561, app, 1, mode == 'n' ? ptr("Named Application") : 0, 0, 0, 0);
  for (i = 0; i < 41; i++) av[i] = ((DWORD *)app[0])[i];
  av[22] = mode ? ptr(init_early) : ptr(init);
  app[0] = ptr(av);
  if (mode) early();
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(exe, 0, "", 1);
  before();
  call(815, app, 0, 0, 0, 0, 0);
  after("~CWinApp");
  RegDeleteKeyA(HKEY_CURRENT_USER, vendor_key);
  if (!titled && !mode) {
    run("C:\\TITLED.EXE");
    run("C:\\PROFILE.EXE /early");
    run("C:\\PROFILE.EXE /named");
    run("C:\\TITLED.EXE /early");
    line("done");
  }
  CloseHandle(file);
  ExitProcess(0);
}
