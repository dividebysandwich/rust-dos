#include <windows.h>
static HANDLE file;
static HMODULE mfc;
static DWORD app[256], av[41];
static char supplied[] = "Custom name";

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
static DWORD fn(WORD ord) {
  return (DWORD)GetProcAddress(mfc, (LPCSTR)(DWORD)ord);
}
static DWORD invoke(WORD ord, char *name) {
  DWORD target = fn(ord), result;
  __asm {
    cmp ord, 561
    jne go
    push name
  go:
    lea ecx, app
    call target
    mov result, eax
  }
  return result;
}
static void check(char *step) {
  DWORD *s = (DWORD *)invoke(1168, NULL);
  char *name = (char *)s[4];
  DWORD i;
  line("%s app=%d name=%s input=%d", step, s[1] == (DWORD)app,
       name ? name : "(none)", name == supplied);
  line("field124=%s input=%d", app[31] ? (char *)app[31] : "(none)",
       app[31] == (DWORD)supplied);
  if (name)
    for (i = 0; i < 48; ++i)
      if (app[i] == (DWORD)name) line("shared at %u", i * 4);
}
static DWORD __fastcall init_app(DWORD *self) {
  check("init app");
  return invoke(3922, NULL);
}
static DWORD __fastcall init_instance(DWORD *self) {
  check("init instance");
  return FALSE;
}
static void child(char *cmd) {
  STARTUPINFOA si;
  PROCESS_INFORMATION pi;
  DWORD i;
  for (i = 0; i < sizeof(si); ++i) ((BYTE *)&si)[i] = 0;
  si.cb = sizeof(si);
  if (!CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi))
    ExitProcess(3);
  if (WaitForSingleObject(pi.hProcess, 30000) != WAIT_OBJECT_0)
    ExitProcess(4);
  CloseHandle(pi.hProcess);
  CloseHandle(pi.hThread);
}
void start(void) {
  DWORD i;
  char *cmd = GetCommandLineA();
  char explicit_cmd[] = "C:\\PRB.EXE explicit";
  char title_cmd[] = "C:\\TITLE.EXE title";
  char both_cmd[] = "C:\\TITLE.EXE explicit";
  while (*cmd && *cmd != ' ') ++cmd;
  while (*cmd == ' ') ++cmd;
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_WRITE, NULL,
                     OPEN_ALWAYS, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(1);
  if (!*cmd) {
    child(explicit_cmd);
    child(title_cmd);
    child(both_cmd);
  }
  SetFilePointer(file, 0, NULL, FILE_END);
  mfc = LoadLibraryA("MFC42.DLL");
  if (!mfc) ExitProcess(2);
  line("title=%d option=%s", !!FindResourceA(NULL, MAKEINTRESOURCE(3585),
                                            RT_STRING), cmd);
  check("before");
  invoke(561, !lstrcmpA(cmd, "explicit") ? supplied : NULL);
  check("ctor");
  for (i = 0; i < 41; ++i) av[i] = ((DWORD *)app[0])[i];
  av[35] = (DWORD)init_app;
  av[22] = (DWORD)init_instance;
  app[0] = (DWORD)av;
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(
      GetModuleHandleA(NULL), 0, "", 1);
  check("return");
  invoke(815, NULL);
  line("after dtor app cleared=%d name cleared=%d",
       !((DWORD *)invoke(1168, NULL))[1], !((DWORD *)invoke(1168, NULL))[4]);
  line("app field cleared=%d", !app[31]);
  if (!*cmd) line("done");
  CloseHandle(file);
  ExitProcess(0);
}
