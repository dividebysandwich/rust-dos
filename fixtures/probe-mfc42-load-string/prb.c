#include <windows.h>
/* Which module CString::LoadString takes a string from. */
static HMODULE mfc, app;
static HANDLE file;
static DWORD object[256], methods[41];

static void note(char *format, ...) {
  char text[400];
  DWORD n;
  va_list ap;
  va_start(ap, format);
  wvsprintfA(text, format, ap);
  va_end(ap);
  lstrcatA(text, "\r\n");
  WriteFile(file, text, lstrlenA(text), &n, NULL);
  FlushFileBuffers(file);
}
static DWORD call(WORD ordinal, void *self, int argc, DWORD a) {
  DWORD target = (DWORD)GetProcAddress(mfc, MAKEINTRESOURCEA(ordinal));
  DWORD before, after, result;
  if (!target) ExitProcess(3);
  __asm {
    mov before, esp
    cmp argc, 0
    je go
    push a
  go:
    mov ecx, self
    call target
    mov result, eax
    mov after, esp
    mov esp, before
  }
  if (before != after) note("unbalanced call");
  return result;
}
static BOOL __fastcall init(DWORD *self) {
  static WORD ids[] = {1600, 1601, 1616, 1632, 1648, 1664, 1680, 1696, 1697, 0};
  int i;
  for (i = 0; i < 10; i++) {
    DWORD text, made, r, last;
    call(540, &text, 0, 0);
    call(860, &text, 1, (DWORD) "before");
    SetLastError(4242);
    r = call(4160, &text, 1, ids[i]);
    last = GetLastError();
    note("load %d=%d [%s] length=%d last=%d", ids[i], r, (char *)text,
         ((int *)text)[-2], last);
    call(800, &text, 0, 0);
    /* The constructor takes an ID in place of a pointer. */
    SetLastError(4242);
    call(537, &made, 1, ids[i]);
    last = GetLastError();
    note("  constructor [%s] last=%d", (char *)made, last);
    call(800, &made, 0, 0);
  }
  note("done");
  return FALSE;
}
void start(void) {
  DWORD i;
  char cmd[] = "prb", path[MAX_PATH];
  mfc = LoadLibraryA("MFC42.DLL");
  app = GetModuleHandleA(NULL);
  if (!mfc || !GetModuleFileNameA(mfc, path, MAX_PATH)) ExitProcess(1);
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(2);
  note("%s", path);
  call(561, object, 1, 0);
  if (!LoadLibraryA("ONE.DLL") || !LoadLibraryA("TWO.DLL") ||
      !LoadLibraryA("SYS.DLL"))
    note("a library is missing");
  for (i = 0; i < 41; i++) methods[i] = ((DWORD *)object[0])[i];
  methods[22] = (DWORD)init;
  object[0] = (DWORD)methods;
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))GetProcAddress(
      mfc, MAKEINTRESOURCEA(1576)))(app, 0, cmd, 7);
  CloseHandle(file);
  ExitProcess(0);
}
