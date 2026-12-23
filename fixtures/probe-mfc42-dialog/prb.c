#include <windows.h>
static HANDLE file;
static HMODULE mfc;
static int cancel, attempts, imbalance, failing, invoked;
static int bare; /* 1: OnInitDialog posts Cancel, 2: it sends it */
static HWND bare_window;
static DWORD lv[48], spare[64];
static HWND spare_window;
static WNDPROC original;
static DWORD app[256], dlg[64], list[64], av[41], dv[55];
static void line(char *fmt, ...) {
  char text[512];
  DWORD wrote;
  va_list ap;
  if (failing) return;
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
  DWORD saved, result, after;
  int argc = target == fn(2302) || target == fn(6374) ? 3 :
             target == fn(1146) || target == fn(324) || target == fn(3803) ? 2 :
             target == fn(561) || target == fn(2863) ? 1 : 0;
  __asm {
        mov saved, esp
        cmp argc, 3
        jne two
        push c
  two:  cmp argc, 2
        jl one
        push b
  one:  cmp argc, 1
        jl go
        push a
  go:
        mov ecx, self
        call target
        mov result, eax
        mov after, esp
        mov esp, saved
  }
  if (after != saved) imbalance++;
  return result;
}
static DWORD __fastcall exchange(DWORD *self, DWORD unused, DWORD *dx) {
  if (bare) return 0;
  line("DDX owner=%d save=%u", dx[1] == (DWORD)self, dx[0]);
  invoke(fn(2302), NULL, (DWORD)dx, 1000, (DWORD)list);
  line("control attached=%d", !!IsWindow((HWND)list[8]));
  if (!cancel && !dx[0])
    invoke(fn(2302), NULL, (DWORD)dx, 1002, (DWORD)spare);
  if (dx[0]) {
    BOOL valid;
    ++attempts;
    GetDlgItemInt((HWND)self[8], 1001, &valid, FALSE);
    if (valid) return 0;
    line("reject");
    invoke(fn(2737), dx, 0, 0, 0);
    line("unexpected return");
  }
  return 0;
}
static LRESULT CALLBACK saved_proc(HWND window, UINT msg, WPARAM w, LPARAM l) {
  if (msg == WM_NCDESTROY)
    line("saved proc attached=%d", list[8] == (DWORD)window);
  return CallWindowProcA(original, window, msg, w, l);
}
static DWORD __fastcall list_proc(DWORD *self, DWORD unused, DWORD msg,
                                  DWORD w, DWORD l) {
  if (msg == WM_APP + 3) return self == list ? 77 : 0;
  if (msg == WM_NCDESTROY) {
    DWORD result;
    if (self == spare) {
      line("consume attached=%d", self[8] == (DWORD)spare_window);
      return 0;
    }
    line("before base attached=%d", !!self[8]);
    result = invoke(fn(6374), self, msg, w, l);
    line("after base detached=%d", !self[8]);
    return result;
  }
  return invoke(fn(6374), self, msg, w, l);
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
  invoke(fn(4853), self, 0, 0, 0);
  if (attempts == 1) {
    line("still open=%d", !!IsWindow((HWND)self[8]));
    SetDlgItemText((HWND)self[8], 1001, "7");
    PostMessage((HWND)self[8], WM_COMMAND, IDOK, 0);
  }
  return 0;
}
static DWORD __fastcall click_cancel(DWORD *self) {
  if (!bare) {
    check_position(self);
    line("cancel callback");
  }
  return invoke(fn(4376), self, 0, 0, 0);
}
static DWORD __fastcall init_dialog(DWORD *self) {
  DWORD i, r, text = 0, menu, wrapper;
  if (bare) {
    bare_window = (HWND)self[8];
    if (bare == 1)
      PostMessage(bare_window, WM_COMMAND, IDCANCEL, 0x1234);
    else
      SendMessage(bare_window, WM_COMMAND, IDCANCEL, 0x1234);
    return TRUE;
  }
  line("init has hwnd=%d", !!IsWindow((HWND)self[8]));
  GetWindowRect((HWND)self[8], &before);
  if (!cancel)
    original = (WNDPROC)SetWindowLongA(GetDlgItem((HWND)self[8], 1000),
                                      GWL_WNDPROC, (LONG)saved_proc);
  r = invoke(fn(4710), self, 0, 0, 0);
  for (i = 0; i < 16; ++i)
    if (list[i] == (DWORD)saved_proc)
      line("saved procedure offset=%d", i * 4);
  if (!cancel) {
    spare_window = (HWND)spare[8];
    DestroyWindow(spare_window);
    line("consumed retained=%d", spare[8] == (DWORD)spare_window);
  }
  line("base init=%u", r);
  line("derived=%d", SendMessage((HWND)list[8], WM_APP + 3, 0, 0));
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
  if (cancel) {
    SendMessage((HWND)list[8], LB_ADDSTRING, 0, 0x44434241);
    invoke(fn(3803), list, 1, (DWORD)&text, 0);
    line("full item=%d len=%d", *(DWORD *)text == 0x44434241,
         *((int *)text - 2));
  }
  invoke(fn(3803), list, 99, (DWORD)&text, 0);
  line("invalid len=%d", *((int *)text - 2));
  invoke(fn(800), &text, 0, 0, 0);
  if (cancel) {
    HWND h = (HWND)list[8];
    invoke(fn(692), list, 0, 0, 0);
    line("live dtor destroyed=%d", !IsWindow(h));
  }
  if (!cancel) SetDlgItemText((HWND)self[8], 1001, "no");
  PostMessage((HWND)self[8], WM_COMMAND, cancel ? IDCANCEL : IDOK, 0);
  return TRUE;
}
/* What a modal dialog leaves in the application's m_msgCur (bytes 52 to 79). */
static void last_message(char *name) {
  DWORD i, r;
  for (i = 13; i < 20; ++i) app[i] = 0x7700 + i;
  r = invoke(fn(2514), dlg, 0, 0, 0);
  line("%s: result=%u window=%d message=%x wParam=%x lParam=%x", name, r,
       app[13] == (DWORD)bare_window, app[14], app[15], app[16]);
  line("  window kept=%d time kept=%d point kept=%d,%d", app[13] == 0x770d,
       app[17] == 0x7711, app[18] == 0x7712, app[19] == 0x7713);
}
static DWORD __fastcall init_instance(DWORD *self) {
  HMODULE other;
  DWORD r, i, *s = (DWORD *)invoke(fn(1168), 0, 0, 0, 0);
  if (failing) {
    invoked |= 2;
    return FALSE;
  }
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
  copy_words(lv, (void *)list[0], sizeof lv);
  line("window slot=%d", lv[40] == fn(6374));
  lv[40] = (DWORD)list_proc;
  list[0] = (DWORD)lv;
  invoke(fn(567), spare, 0, 0, 0);
  spare[0] = (DWORD)lv;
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
  line("after modal retained=%d", spare[8] == (DWORD)spare_window);
  for (i = 0; i < 16; ++i)
    if (list[i] == (DWORD)saved_proc)
      line("after modal procedure offset=%d", i * 4);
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
  invoke(fn(641), dlg, 0, 0, 0);
  for (bare = 2; bare; --bare) {
    invoke(fn(324), dlg, 102, 0, 0);
    dlg[0] = (DWORD)dv;
    app[8] = (DWORD)dlg;
    last_message(bare == 1 ? "posted Cancel" : "sent Cancel");
    invoke(fn(641), dlg, 0, 0, 0);
  }
  return FALSE;
}
static DWORD __fastcall init_app(DWORD *self) {
  if (failing) {
    invoked |= 1;
    return FALSE;
  }
  line("init app=%d", self == app);
  line("init default=%u", invoke(fn(3922), self, 0, 0, 0));
  return TRUE;
}
static DWORD __fastcall exit_app(DWORD *self) {
  if (failing) {
    invoked |= 4;
    return 39;
  }
  line("exit app=%d base=%d", self == app, invoke(fn(2725), self, 0, 0, 0));
  return 73;
}
static void check_failure(void) {
  static STARTUPINFOA si;
  PROCESS_INFORMATION pi;
  DWORD result;
  char cmd[] = "PRB.EXE fail";
  si.cb = sizeof si;
  if (!CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi))
    ExitProcess(4);
  if (WaitForSingleObject(pi.hProcess, 30000) != WAIT_OBJECT_0)
    ExitProcess(5);
  GetExitCodeProcess(pi.hProcess, &result);
  line("failed init callbacks=%d minus one=%d", result & 7, !!(result & 8));
  CloseHandle(pi.hProcess);
  CloseHandle(pi.hThread);
}
void start(void) {
  DWORD r;
  HMODULE exe = GetModuleHandleA(NULL);
  char *cmd = GetCommandLineA();
  while (*cmd && *cmd != ' ') ++cmd;
  failing = *cmd && !lstrcmpA(cmd, " fail");
  if (!failing) {
    file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
    if (file == INVALID_HANDLE_VALUE) ExitProcess(6);
  }
  mfc = LoadLibraryA("MFC42.DLL");
  if (!mfc) {
    line("missing");
    ExitProcess(1);
  }
  if (!failing) check_failure();
  line("module=%d ordinal only=%d", fn(1168) != 0,
       !GetProcAddress(mfc, "AfxGetModuleState"));
  r = invoke(fn(561), app, 0, 0, 0);
  line("app self=%d", r == (DWORD)app);
  copy_words(av, (void *)app[0], sizeof av);
  line("app slots init=%d exit=%d", av[35] == fn(3922), av[28] == fn(2725));
  av[35] = (DWORD)init_app;
  av[28] = (DWORD)exit_app;
  av[22] = (DWORD)init_instance;
  app[0] = (DWORD)av;
  r = ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(exe, 0, "", 1);
  if (failing) ExitProcess(invoked | (r == (DWORD)-1 ? 8 : 0));
  line("winmain=%u", r);
  invoke(fn(815), app, 0, 0, 0);
  line("unbalanced=%d", imbalance);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
