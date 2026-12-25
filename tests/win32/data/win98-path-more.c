/* What win98-path-wildcards.c leaves open: a missing source against a bad
   destination, a path with a wildcard and a bad character, what OpenFile
   leaves in its OFSTRUCT, "..." in the short and long name calls and past
   the root, notifications for network paths, "." names for SearchPathA,
   and list boxes that get a bad mask. */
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
static void put(char *name) {
  DWORD wrote;
  HANDLE h = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
  WriteFile(h, "text", 4, &wrote, NULL);
  CloseHandle(h);
}
/* C:\WP\DIR with F.TXT in it, C:\WP\DIR\OLD empty, and no N. */
static void reset(void) {
  SetCurrentDirectoryA("C:\\WP");
  CreateDirectoryA("C:\\WP\\DIR", NULL);
  SetFileAttributesA("C:\\WP\\DIR", 0);
  SetFileAttributesA("C:\\WP\\DIR\\F.TXT", 0);
  put("C:\\WP\\DIR\\F.TXT");
  CreateDirectoryA("C:\\WP\\DIR\\OLD", NULL);
  SetFileAttributesA("C:\\WP\\DIR\\N", 0);
  DeleteFileA("C:\\WP\\DIR\\N");
  RemoveDirectoryA("C:\\WP\\DIR\\N");
  SetLastError(0x1234);
}
/* The attributes of a plain name, to see what a call did. */
static DWORD at(char *name) { return GetFileAttributesA(name); }
static void say(char *call, char *path, DWORD r, char *after) {
  DWORD e = GetLastError();
  if (after)
    line("  %s %s: %lx error %lu, %s %lx", call, path, r, e, after, at(after));
  else
    line("  %s %s: %lx error %lu", call, path, r, e);
}
static void opened(char *call, char *path, HANDLE h, char *after) {
  DWORD e = GetLastError();
  if (h != INVALID_HANDLE_VALUE) CloseHandle(h);
  SetLastError(e);
  say(call, path, h != INVALID_HANDLE_VALUE, after);
}
static void field(char *call, char *path, UINT how) {
  static OFSTRUCT of;
  BYTE *b = (BYTE *)&of;
  HFILE h;
  DWORD e;
  int i;
  reset();
  for (i = 0; i < sizeof of; i++) b[i] = 0x5A;
  SetLastError(0x1234);
  h = OpenFile(path, &of, how);
  e = GetLastError();
  if (h != HFILE_ERROR && !(how & (OF_PARSE | OF_DELETE))) _lclose(h);
  of.szPathName[OFS_MAXPATHNAME - 1] = 0;
  line("  %s %s: %d error %lu, bytes %x fixed %x code %u reserved %x %x path %s", call, path, h != HFILE_ERROR, e,
       of.cBytes, of.fFixedDisk, of.nErrCode, of.Reserved1, of.Reserved2, of.szPathName);
}
static void names(char *f) {
  static char out[600], *part;
  static DWORD(WINAPI *longer)(char *, char *, DWORD);
  DWORD r, e;
  if (!longer) longer = (void *)GetProcAddress(GetModuleHandleA("KERNEL32.DLL"), "GetLongPathNameA");
  reset(); out[0] = 0; r = GetShortPathNameA(f, out, 300); e = GetLastError();
  line("  short %s: %lu error %lu, %s", f, r, e, out);
  reset(); out[0] = 0; r = longer(f, out, 300); e = GetLastError();
  line("  long %s: %lu error %lu, %s", f, r, e, out);
  reset(); out[0] = 0; r = GetFullPathNameA(f, 300, out, &part); e = GetLastError();
  line("  full %s: %lu error %lu, %s", f, r, e, out);
  reset(); r = SetCurrentDirectoryA(f); e = GetLastError(); out[0] = 0; GetCurrentDirectoryA(300, out);
  line("  chdir %s: %lu error %lu, %s", f, r, e, out);
  reset(); out[0] = 0; r = SearchPathA(NULL, f, NULL, 300, out, &part); e = GetLastError();
  line("  search %s: %lu error %lu, %s", f, r, e, out);
}
static void watch(char *p) {
  HANDLE h;
  DWORD e;
  reset();
  h = FindFirstChangeNotificationA(p, FALSE, FILE_NOTIFY_CHANGE_FILE_NAME);
  e = GetLastError();
  if (h != INVALID_HANDLE_VALUE) FindCloseChangeNotification(h);
  line("  watch %s: %d error %lu", p, h != INVALID_HANDLE_VALUE, e);
}
static void both(char *p) {
  static WIN32_FILE_ATTRIBUTE_DATA data;
  static WIN32_FIND_DATAA found;
  static BOOL(WINAPI *ex)(char *, int, void *);
  DWORD r, e;
  HANDLE h;
  if (!ex) ex = (void *)GetProcAddress(GetModuleHandleA("KERNEL32.DLL"), "GetFileAttributesExA");
  reset(); r = GetFileAttributesA(p); say("attributes", p, r, NULL);
  reset(); r = ex(p, 0, &data); say("attributes_ex", p, r, NULL);
  reset(); r = CreateDirectoryA(p, NULL); say("mkdir", p, r, NULL);
  reset(); r = RemoveDirectoryA(p); say("rmdir", p, r, NULL);
  reset(); r = DeleteFileA(p); say("delete", p, r, NULL);
  reset(); h = CreateFileA(p, GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL); opened("open", p, h, NULL);
  reset(); h = FindFirstFileA(p, &found); e = GetLastError();
  if (h != INVALID_HANDLE_VALUE) FindClose(h);
  line("  find %s: %d error %lu", p, h != INVALID_HANDLE_VALUE, e);
  names(p);
}
static void lists(HWND box, HWND dialog, char *p) {
  static char text[300];
  LRESULT r;
  LONG n;
  reset();
  SendMessageA(box, LB_RESETCONTENT, 0, 0);
  r = SendMessageA(box, LB_DIR, DDL_DIRECTORY | DDL_DRIVES, (LPARAM)p);
  n = SendMessageA(box, LB_GETCOUNT, 0, 0);
  line("  LB_DIR %s: %ld, %ld items", p, r, n);
  reset();
  lstrcpyA(text, p);
  r = DlgDirListA(dialog, text, 7, 0, DDL_DIRECTORY | DDL_DRIVES);
  n = SendMessageA(box, LB_GETCOUNT, 0, 0);
  line("  DlgDirListA %s: %ld, %ld items, %s", p, r, n, text);
}
void start(void) {
  static char *from[] = {"C:\\WP\\DIR\\F.TXT", "C:\\WP\\DIR\\MISSING", "C:\\WP\\NONE\\F.TXT", "Q:\\F.TXT", "C:\\WP\\DIR\\F*", "C:\\WP\\A|B"};
  static char *to[] = {"C:\\WP\\DIR\\N", "C:\\WP\\A|B", "C:\\WP\\DIR\\N*", "Q:\\N", "C:\\WP\\NONE\\N"};
  static char *mixed[] = {"C:\\WP\\*.*\\A|B", "C:\\WP\\A|B\\*.*", "C:\\WP\\*.*\\..\\A|B", "C:\\WP\\A|B\\X\\...\\DIR\\OLD",
                          "C:\\WP\\A|B\\X\\...\\DIR\\F.TXT"};
  static char *dots[] = {"C:\\WP\\DIR\\OLD\\...\\DIR\\F.TXT", "C:\\WP\\DIR\\OLD\\...\\DIR", "C:\\WP\\...\\...\\WP",
                         "C:\\...\\WP", "C:\\WP\\DIR\\MISSING", "C:\\WP\\DIR\\F.TXT", "", ".\\NONE\\F.TXT",
                         "..\\NONE\\F.TXT", ".\\NONE", "..\\NONE", ".\\DIR\\F.TXT"};
  static char *watched[] = {"C:\\WP\\DIR", "C:\\WP\\DIR\\F.TXT", "C:\\WP\\MISSING", "Q:\\", "Q:", "\\\\SERVER\\SHARE",
                            "\\\\SERVER\\SHARE\\DIR", "\\\\", ""};
  static char *masks[] = {"C:\\WP\\DIR\\*.*", "C:\\WP\\DIR\\NO*", "C:\\WP\\DIR\\A|*", "C:\\WP\\A|B\\*.*", "C:\\WP\\NONE\\*.*",
                          "C:\\WP\\DI*\\*.*", "Q:\\*.*"};
  static struct { char *tag; UINT how; } kinds[] = {{"read", OF_READ}, {"parse", OF_PARSE}, {"delete", OF_DELETE},
                                                   {"exist", OF_EXIST}, {"create", OF_CREATE}};
  HWND window, box;
  int i, k;
  file = CreateFileA("C:\\MORE.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
  line("version %lx", GetVersion());
  CreateDirectoryA("C:\\WP", NULL);
  for (i = 0; i < sizeof from / sizeof *from; i++)
    for (k = 0; k < sizeof to / sizeof *to; k++) {
      BOOL r;
      DWORD e;
      reset(); r = CopyFileA(from[i], to[k], FALSE); e = GetLastError();
      line("  copy %s to %s: %d error %lu", from[i], to[k], r, e);
      reset(); r = MoveFileA(from[i], to[k]); e = GetLastError();
      line("  move %s to %s: %d error %lu", from[i], to[k], r, e);
    }
  for (i = 0; i < sizeof mixed / sizeof *mixed; i++) both(mixed[i]);
  for (i = 0; i < sizeof dots / sizeof *dots; i++) names(dots[i]);
  for (i = 0; i < sizeof watched / sizeof *watched; i++) watch(watched[i]);
  for (k = 0; k < sizeof kinds / sizeof *kinds; k++)
    for (i = 0; i < sizeof from / sizeof *from; i++) field(kinds[k].tag, from[i], kinds[k].how);
  window = CreateWindowExA(0, "STATIC", "", WS_POPUP, 0, 0, 200, 200, NULL, NULL, NULL, NULL);
  box = CreateWindowExA(0, "LISTBOX", "", WS_CHILD, 0, 0, 200, 200, window, (HMENU)7, NULL, NULL);
  for (i = 0; i < sizeof masks / sizeof *masks; i++) lists(box, window, masks[i]);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
