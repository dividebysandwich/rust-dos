/* What KERNEL32's path calls on Windows 98 SE do with a wildcard or
   another character that no name has in a part of the path that a ".."
   after it takes out ("C:\WP\*.*\..\DIR"), and with one that stays. */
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
static void calls(char *p, char *f, char *n, char *o) {
  static char out[600], *part;
  static WIN32_FIND_DATAA found;
  static WIN32_FILE_ATTRIBUTE_DATA data;
  static OFSTRUCT of;
  static BOOL(WINAPI *ex)(char *, int, void *);
  static DWORD(WINAPI *longer)(char *, char *, DWORD);
  HANDLE h;
  DWORD r, e;
  HFILE hf;
  char *N = "C:\\WP\\DIR\\N", *F = "C:\\WP\\DIR\\F.TXT", *O = "C:\\WP\\DIR\\OLD";
  if (!ex) {
    HMODULE k = GetModuleHandleA("KERNEL32.DLL");
    ex = (void *)GetProcAddress(k, "GetFileAttributesExA");
    longer = (void *)GetProcAddress(k, "GetLongPathNameA");
  }
  line("path %s", p);
  reset(); r = GetFileAttributesA(p); say("attributes", p, r, NULL);
  reset(); r = GetFileAttributesA(f); say("attributes", f, r, NULL);
  reset(); r = GetFileAttributesA(n); say("attributes", n, r, NULL);
  reset(); data.dwFileAttributes = 0x5555; r = ex(f, 0, &data);
  e = GetLastError(); line("  attributes_ex %s: %lx error %lu, %lx", f, r, e, data.dwFileAttributes);
  reset(); r = SetFileAttributesA(f, 1); say("set_attributes", f, r, F);
  reset(); r = CreateDirectoryA(p, NULL); say("mkdir", p, r, NULL);
  reset(); r = CreateDirectoryA(n, NULL); say("mkdir", n, r, N);
  reset(); r = CreateDirectoryExA("C:\\WP", n, NULL); say("mkdir_ex to", n, r, N);
  reset(); r = CreateDirectoryExA(p, N, NULL); say("mkdir_ex like", p, r, N);
  reset(); r = RemoveDirectoryA(o); say("rmdir", o, r, O);
  reset(); h = CreateFileA(f, GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL); opened("open", f, h, NULL);
  reset(); h = CreateFileA(n, GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL); opened("open", n, h, NULL);
  reset(); h = CreateFileA(n, GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL); opened("create_new", n, h, N);
  reset(); h = CreateFileA(n, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL); opened("create", n, h, N);
  reset(); of.szPathName[0] = 0; hf = OpenFile(f, &of, OF_READ); e = GetLastError(); if (hf != HFILE_ERROR) _lclose(hf);
  line("  OpenFile %s: %d error %lu, of %s", f, hf != HFILE_ERROR, e, of.szPathName);
  reset(); hf = _lcreat(n, 0); e = GetLastError(); if (hf != HFILE_ERROR) _lclose(hf);
  SetLastError(e); say("_lcreat", n, hf != HFILE_ERROR, N);
  reset(); hf = _lopen(f, 0); e = GetLastError(); if (hf != HFILE_ERROR) _lclose(hf);
  SetLastError(e); say("_lopen", f, hf != HFILE_ERROR, NULL);
  reset(); of.szPathName[0] = 0; r = OpenFile(f, &of, OF_PARSE); e = GetLastError();
  line("  OpenFile parse %s: %d error %lu, of %s", f, r, e, of.szPathName);
  reset(); r = OpenFile(f, &of, OF_DELETE); say("OpenFile delete", f, r, F);
  reset(); h = FindFirstChangeNotificationA(p, FALSE, FILE_NOTIFY_CHANGE_FILE_NAME); e = GetLastError();
  if (h != INVALID_HANDLE_VALUE) FindCloseChangeNotification(h);
  line("  watch %s: %d error %lu", p, h != INVALID_HANDLE_VALUE, e);
  reset(); r = DeleteFileA(f); say("delete", f, r, F);
  reset(); r = CopyFileA(f, N, FALSE); say("copy from", f, r, N);
  reset(); r = CopyFileA(F, n, FALSE); say("copy to", n, r, N);
  reset(); r = MoveFileA(f, N); say("move from", f, r, N);
  reset(); r = MoveFileA(F, n); say("move to", n, r, N);
  reset(); h = FindFirstFileA(f, &found); e = GetLastError();
  if (h != INVALID_HANDLE_VALUE) FindClose(h);
  line("  find %s: %d error %lu, %s", f, h != INVALID_HANDLE_VALUE, e, h != INVALID_HANDLE_VALUE ? found.cFileName : "");
  reset(); out[0] = 0; r = GetFullPathNameA(f, 300, out, &part); e = GetLastError();
  line("  full %s: %lu error %lu, %s", f, r, e, out);
  reset(); out[0] = 0; r = GetShortPathNameA(f, out, 300); e = GetLastError();
  line("  short %s: %lu error %lu, %s", f, r, e, out);
  reset(); out[0] = 0; r = longer(f, out, 300); e = GetLastError();
  line("  long %s: %lu error %lu, %s", f, r, e, out);
  reset(); out[0] = 0; r = SearchPathA("C:\\WP", f, NULL, 300, out, &part); e = GetLastError();
  line("  search %s: %lu error %lu, %s", f, r, e, out);
  reset(); r = SetCurrentDirectoryA(p); e = GetLastError(); out[0] = 0; GetCurrentDirectoryA(300, out);
  line("  chdir %s: %lu error %lu, %s", p, r, e, out);
}
/* DIR by the name `p`, and what is in it. */
static void paths(char *p) {
  static char f[300], n[300], o[300];
  wsprintfA(f, "%s\\F.TXT", p);
  wsprintfA(n, "%s\\N", p);
  wsprintfA(o, "%s\\OLD", p);
  calls(p, f, n, o);
}
void start(void) {
  /* The character in the last part. */
  static char *last[] = {
      "C:\\WP\\NONE\\F.TXT", "Q:\\F.TXT",
      "C:\\WP\\DIR\\F.*",   "C:\\WP\\DIR\\OL?",  "C:\\WP\\DIR\\N?",
      "C:\\WP\\DIR\\*.*",   "C:\\WP\\NONE\\F.*", "C:\\WP\\DIR\\*.*\\",
      "C:\\WP\\DIR\\N|X",   "C:\\WP\\DIR\\N>X",  "C:\\WP\\NONE\\N|X",
      "Q:\\N|X",             "Q:\\N*",
  };
  static char *names[] = {
      "C:\\WP\\DIR",
      "C:\\WP\\NONE\\..\\DIR",
      "C:\\WP\\DIR\\NONE\\...\\DIR",
      "C:\\WP\\*.*\\..\\DIR",
      "C:\\WP\\\\*.*\\..\\DIR",
      "C:\\WP\\*\\..\\DIR",
      "C:\\WP\\NON?\\..\\DIR",
      "C:\\WP\\D?R\\..\\DIR",
      "C:\\WP\\*.*\\.\\..\\DIR",
      "C:\\WP\\NONE\\*.*\\..\\..\\DIR",
      "C:\\WP\\DIR\\*.*\\...\\DIR",
      "C:\\WP\\DIR\\*.*\\..",
      "C:\\*.*\\..\\WP\\DIR",
      "*.*\\..\\DIR",
      "C:*.*\\..\\DIR",
      "C:/WP/*.*/../DIR",
      "C:\\WP\\A|B\\..\\DIR",
      "C:\\WP\\A<B\\..\\DIR",
      "C:\\WP\\A:B\\..\\DIR",
      "C:\\WP\\A\"B\\..\\DIR",
      "C:\\WP\\A\001B\\..\\DIR",
      "C:\\WP\\*.*\\DIR",
      "C:\\WP\\D?R",
      "C:\\WP\\*.*",
  };
  int i;
  file = CreateFileA("C:\\WILD.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
  line("version %lx", GetVersion());
  CreateDirectoryA("C:\\WP", NULL);
  for (i = 0; i < sizeof names / sizeof *names; i++) paths(names[i]);
  for (i = 0; i < sizeof last / sizeof *last; i++) calls(last[i], last[i], last[i], last[i]);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
