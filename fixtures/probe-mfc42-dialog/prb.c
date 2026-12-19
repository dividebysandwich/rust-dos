#include <windows.h>
static HANDLE file;
static HMODULE mfc;
static int cancel;
static DWORD app[256], dlg[64], list[64], av[41], dv[55];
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
static void copy_words(DWORD *dest, DWORD *source, DWORD size) {
  while (size) {
    *dest++ = *source++;
    size -= 4;
  }
}
static DWORD fn(WORD ord) {
  return (DWORD)GetProcAddress(mfc, (LPCSTR)(DWORD)ord);
}
static DWORD invoke(DWORD target, void *self, DWORD a, DWORD b, DWORD c) {
  DWORD saved, result;
  __asm {
        mov saved, esp
        push c
        push b
        push a
        mov ecx, self
        call target
        mov result, eax
        mov esp, saved
  }
  return result;
}
static DWORD __fastcall exchange(DWORD *self, DWORD unused, DWORD *dx) {
  line("DDX owner=%d save=%u", dx[1] == (DWORD)self, dx[0]);
  invoke(fn(2302), NULL, (DWORD)dx, 1000, (DWORD)list);
  line("control attached=%d", !!IsWindow((HWND)list[8]));
  return 0;
}
static RECT before;
static void check_position(DWORD *self) {
  RECT r, work;
  LONG x, y;
  GetWindowRect((HWND)self[8], &r);
  SystemParametersInfoA(SPI_GETWORKAREA, 0, &work, 0);
  x = work.left + (work.right - work.left) / 2 - (r.right - r.left) / 2;
  y = work.top + (work.bottom - work.top) / 2 - (r.bottom - r.top) / 2;
  line("init origin=%d unchanged=%d work center=%d",
       !before.left && !before.top,
       before.left == r.left && before.top == r.top,
       r.left == x && r.top == y);
}
static DWORD __fastcall click_ok(DWORD *self) {
  check_position(self);
  line("ok callback");
  return invoke(fn(4853), self, 0, 0, 0);
}
static DWORD __fastcall click_cancel(DWORD *self) {
  check_position(self);
  line("cancel callback");
  return invoke(fn(4376), self, 0, 0, 0);
}
static DWORD __fastcall init_dialog(DWORD *self) {
  DWORD r, text = 0, menu, wrapper;
  line("init has hwnd=%d", !!IsWindow((HWND)self[8]));
  GetWindowRect((HWND)self[8], &before);
  r = invoke(fn(4710), self, 0, 0, 0);
  line("base init=%u", r);
  menu = (DWORD)GetSystemMenu((HWND)self[8], 0);
  wrapper = invoke(fn(2863), NULL, menu, 0, 0);
  line("menu=%d attached=%d same=%d", !!menu,
       wrapper && *(DWORD *)(wrapper + 4) == menu,
       wrapper == invoke(fn(2863), NULL, menu, 0, 0));
  if (cancel)
    SendMessage((HWND)list[8], LB_ADDSTRING, 0, 0x00434241);
  else
    SendMessage((HWND)list[8], LB_ADDSTRING, 0, (LPARAM) "alpha");
  invoke(fn(540), &text, 0, 0, 0);
  invoke(fn(3803), list, 0, (DWORD)&text, 0);
  if (cancel)
    line("binary item=%d len=%d", *(DWORD *)text == 0x00434241,
         *((int *)text - 2));
  else
    line("list match=%d len=%d", !lstrcmpA((char *)text, "alpha"),
         *((int *)text - 2));
  invoke(fn(3803), list, 99, (DWORD)&text, 0);
  line("invalid len=%d", *((int *)text - 2));
  invoke(fn(800), &text, 0, 0, 0);
  PostMessage((HWND)self[8], WM_COMMAND, cancel ? IDCANCEL : IDOK, 0);
  return TRUE;
}
static DWORD __fastcall init_instance(DWORD *self) {
  HMODULE other;
  DWORD r, i, *s = (DWORD *)invoke(fn(1168), 0, 0, 0, 0);
  line("instance self=%d", self == app);
  for (i = 0; i < 32; i++) {
    if (s[i] == (DWORD)app)
      line("app=%u", i * 4);
    if (s[i] == (DWORD)GetModuleHandleA(NULL))
      line("exe=%u", i * 4);
  }
  line("enable=%u", invoke(fn(2621), app, 0, 0, 0));
  line("resource=%d missing=%d",
       invoke(fn(1146), 0, 102, 5, 0) == (DWORD)GetModuleHandleA(NULL),
       invoke(fn(1146), 0, 999, 5, 0) == (DWORD)GetModuleHandleA(NULL));
  invoke(fn(324), dlg, 102, (DWORD)list, 0);
  for (i = 0; i < 24; i++)
    if (dlg[i] == (DWORD)list)
      line("parent=%u", i * 4);
  invoke(fn(641), dlg, 0, 0, 0);
  invoke(fn(324), dlg, 102, 0, 0);
  invoke(fn(567), list, 0, 0, 0);
  for (i = 0; i < 24; i++)
    if (dlg[i] == 102)
      line("template=%u", i * 4);
  copy_words(dv, (void *)dlg[0], sizeof dv);
  line("dialog slots modal=%d init=%d ok=%d cancel=%d", dv[48] == fn(2514),
       dv[49] == fn(4710), dv[51] == fn(4853), dv[52] == fn(4376));
  dv[35] = (DWORD)exchange;
  dv[49] = (DWORD)init_dialog;
  dv[51] = (DWORD)click_ok;
  dv[52] = (DWORD)click_cancel;
  dlg[0] = (DWORD)dv;
  app[8] = (DWORD)dlg;
  r = invoke(fn(2514), dlg, 0, 0, 0);
  line("modal=%u detached=%d list detached=%d", r, dlg[8] == 0, list[8] == 0);
  cancel = 1;
  invoke(fn(641), dlg, 0, 0, 0);
  other = LoadLibraryA("OTHER.DLL");
  if (!other) ExitProcess(3);
  s[3] = (DWORD)other;
  line("resource DLL=%d", invoke(fn(1146), 0, 103, 5, 0) == (DWORD)other);
  invoke(fn(324), dlg, 103, 0, 0);
  dlg[0] = (DWORD)dv;
  app[8] = (DWORD)dlg;
  r = invoke(fn(2514), dlg, 0, 0, 0);
  line("cancel result=%u", r);
  s[3] = (DWORD)GetModuleHandleA(NULL);
  FreeLibrary(other);
  invoke(fn(692), list, 0, 0, 0);
  invoke(fn(641), dlg, 0, 0, 0);
  return FALSE;
}
void start(void) {
  DWORD r;
  HMODULE exe = GetModuleHandleA(NULL);
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0,
                     NULL);
  mfc = LoadLibraryA("MFC42.DLL");
  if (!mfc) {
    line("missing");
    ExitProcess(1);
  }
  line("module=%d ordinal only=%d", fn(1168) != 0,
       !GetProcAddress(mfc, "AfxGetModuleState"));
  r = invoke(fn(561), app, 0, 0, 0);
  line("app self=%d", r == (DWORD)app);
  copy_words(av, (void *)app[0], sizeof av);
  av[22] = (DWORD)init_instance;
  app[0] = (DWORD)av;
  r = ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(exe, 0, "", 1);
  line("winmain=%u", r);
  invoke(fn(815), app, 0, 0, 0);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
