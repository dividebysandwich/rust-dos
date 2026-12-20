#include <windows.h>
static HANDLE file;
static HMODULE mfc;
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
static DWORD call(WORD ord, void *self, int argc, DWORD a, DWORD b, DWORD c) {
  DWORD target = fn(ord), saved, result, after;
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
  if (after != saved) line("unbalanced %d", ord);
  return result;
}
#define ptr(x) ((DWORD)(x))
#define zero(ord,obj) call(ord,obj,0,0,0,0)
#define one(ord,obj,x) call(ord,obj,1,ptr(x),0,0)
static DWORD app[256], av[41], custom[8], other[8];
static char command[] = "probe";
static int balanced = 1, same = 1, custom_first;
static DWORD *state;

static void enable(void *manager) {
  DWORD target = fn(1134), saved, after;
  __asm {
    mov saved, esp
    push manager
    call target
    add esp, 4
    mov after, esp
    mov esp, saved
  }
  if (saved != after) balanced = 0;
  if (state[1] != ptr(app)) same = 0;
}

// Check just manager identity. Create no controls while either of
// the helper's two custom identities is selected.
static DWORD __fastcall init(DWORD *self) {
  DWORD first, *manager;
  state = ((DWORD *(WINAPI *)(void))fn(1168))();
  manager = state + 4180/4;
  line("custom first=%d offset=4180 initially null=%d app=%d",
       custom_first, !*manager, self == app && state[1] == ptr(app));
  if (custom_first) {
    enable(custom);
    line("first custom=%d", *manager == ptr(custom));
    enable(other);
    line("replacement=%d", *manager == ptr(other));
  }
  enable(NULL);
  first = *manager;
  enable(NULL);
  line("default distinct=%d repeated same=%d",
       first && first != ptr(custom) && first != ptr(other), first == *manager);
  enable(custom);
  line("custom=%d", *manager == ptr(custom));
  enable(other);
  line("other=%d", *manager == ptr(other));
  enable(NULL);
  line("restored=%d caller balanced=%d app unchanged=%d",
       *manager == first, balanced, same);
  return FALSE;
}

void start(void) {
  DWORD i;
  char path[MAX_PATH], next[] = "C:\\PRB.EXE custom";
  HMODULE exe = GetModuleHandleA(NULL);
  static STARTUPINFOA si;
  PROCESS_INFORMATION pi;
  custom_first = !lstrcmpiA(GetCommandLineA(), next);
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL,
                     custom_first ? OPEN_EXISTING : CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(6);
  SetFilePointer(file, 0, NULL, FILE_END);
  mfc = LoadLibraryA("MFC42.DLL");
  if (!mfc || !GetModuleFileNameA(mfc, path, MAX_PATH)) ExitProcess(1);
  line("loaded=%s", path);
  one(561,app,0);
  for (i=0;i<41;i++) av[i]=((DWORD *)app[0])[i];
  av[22]=ptr(init);
  app[0]=ptr(av);
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(exe, 0, command, 7);
  zero(815,app);
  if (custom_first) line("done");
  CloseHandle(file);
  if (!custom_first) {
    si.cb = sizeof(si);
    if (!CreateProcessA(NULL, next, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi))
      ExitProcess(2);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
  }
  ExitProcess(0);
}
