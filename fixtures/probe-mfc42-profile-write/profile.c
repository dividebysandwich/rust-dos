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

static void names(void) {
  line("names: application=%s key=%s profile=%s", (char *)app[APP_NAME],
       app[REGISTRY_KEY] ? (char *)app[REGISTRY_KEY] : "(null)",
       (char *)app[PROFILE_NAME]);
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
  line("  GetProfileInt=%d", r);
}
static void read_text(char *section, char *entry, char *missing) {
  DWORD word;
  char *p;
  DWORD r = call(3522, app, 4, ptr(&word), ptr(section), ptr(entry),
                 ptr(missing));
  p = (char *)word;
  line("  GetProfileString length=%d text=%.40s returned=%d", lstrlenA(p), p,
       r == ptr(&word));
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

static void to_registry(void) {
  char vendor[] = "Historical Writer";
  call(6117, app, 1, ptr(vendor), 0, 0, 0);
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
static DWORD __fastcall init(DWORD *self) {
  int i;
  DWORD own;
  for (i = 0; i < 5000; i++) longer[i] = 'a' + i % 26;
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
  call(6117, app, 1, ptr("Historical Writer\\Second"), 0, 0, 0);
  names();
  write_int("under a second key", "Example", "Score", 7);
  tree(vendor_key, 0);
  write_text("empty section, no entry", "", NULL, NULL);
  tree(vendor_key, 0);
  return FALSE;
}

void start(void) {
  HMODULE exe = GetModuleHandleA(NULL);
  char path[MAX_PATH], *p;
  int i, titled;
  DWORD n;
  STARTUPINFOA si;
  PROCESS_INFORMATION pi;
  titled = FindResourceA(exe, MAKEINTRESOURCEA(0xe01), RT_STRING) != NULL;
  file = CreateFileA("C:\\PROFILE.TXT", GENERIC_WRITE,
                     FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                     titled ? OPEN_EXISTING : CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(6);
  SetFilePointer(file, 0, NULL, FILE_END);
  mfc = LoadLibraryA("MFC42.DLL");
  if (!mfc) ExitProcess(1);
  line("title resource=%d", titled);
  call(561, app, 1, 0, 0, 0, 0);
  for (i = 0; i < 41; i++) av[i] = ((DWORD *)app[0])[i];
  av[22] = ptr(init);
  app[0] = ptr(av);
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(exe, 0, "", 1);
  call(815, app, 0, 0, 0, 0, 0);
  RegDeleteKeyA(HKEY_CURRENT_USER, vendor_key);
  if (!titled) {
    for (n = 0; n < sizeof si; n++) ((BYTE *)&si)[n] = 0;
    si.cb = sizeof si;
    if (CreateProcessA("C:\\TITLED.EXE", NULL, NULL, NULL, FALSE, 0, NULL,
                       "C:\\", &si, &pi))
      WaitForSingleObject(pi.hProcess, INFINITE);
    else
      SetLastError(0);
    SetFilePointer(file, 0, NULL, FILE_END);
    line("done");
  }
  CloseHandle(file);
  ExitProcess(0);
}
