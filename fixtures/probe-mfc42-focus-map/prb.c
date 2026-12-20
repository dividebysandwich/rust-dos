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
#define two(ord,obj,x,y) call(ord,obj,2,ptr(x),ptr(y),0)
static DWORD app[256], av[41], top[64], child[64], vt[48];
static char token, command[] = "probe argument";
static DWORD create(DWORD *self, int parent) {
  RECT box = {20,30,260,190}, result;
  DWORD target = fn(parent ? 2152 : 6442), saved, value, after;
  char *cls = "FocusTest";
  char *title = "Probe";
  HWND owner = (HWND)top[8], hwnd;
  __asm {
    mov saved,esp
    push offset token
    cmp parent,0
    jne childWindow
    push 0
    push 0
    lea eax,box
    push eax
    push 80000000h
    jmp common
  childWindow:
    push 107
    push owner
    push 40
    push 60
    push 12
    push 11
    push 40000000h
  common:
    push title
    push cls
    push 0
    mov ecx,self
    call target
    mov value,eax
    mov after,esp
    mov esp,saved
  }
  hwnd = (HWND)self[8];
  line("create=%u valid=%d balanced=%d",value,!!IsWindow(hwnd),saved==after);
  if (!IsWindow(hwnd)) return 0;
  ShowWindow(hwnd,SW_SHOWNOACTIVATE);
  return 1;
}
static DWORD map[2],seen,receiver,argument,original;
static DWORD __fastcall get_map(DWORD *self) { return ptr(map); }
static DWORD WINAPI no_base(void) { return 0; }
static DWORD __fastcall focus(DWORD *self,DWORD unused,DWORD other) {
  seen++;
  receiver=ptr(self);
  argument=other;
  return 71;
}
static DWORD entries[][6]={
  {WM_SETFOCUS,0,0,0,23,ptr(focus)},
  {WM_KILLFOCUS,0,0,0,23,ptr(focus)},
  {0}};
static LRESULT CALLBACK base(HWND wnd,UINT msg,WPARAM wp,LPARAM lp) {
  if (msg==WM_SETFOCUS || msg==WM_KILLFOCUS) {
    original++;
    return 17;
  }
  return DefWindowProcA(wnd,msg,wp,lp);
}
static void check(UINT msg, HWND hwnd, DWORD expected) {
  LRESULT result;
  seen=receiver=argument=original=0;
  result=SendMessageA((HWND)top[8],msg,(WPARAM)hwnd,0);
  line("msg=%u seen=%u self=%d other=%d raw=%d result=%d base=%u",
       msg,seen,receiver==ptr(top),argument==expected,argument==ptr(hwnd),
       result,original);
}
static DWORD __fastcall init(DWORD *self) {
  DWORD i;
  HWND button;
  WNDCLASSA wc;
  for (i=0;i<sizeof wc;i++) ((BYTE *)&wc)[i]=0;
  wc.lpfnWndProc=base;
  wc.hInstance=GetModuleHandleA(NULL);
  wc.lpszClassName="FocusTest";
  RegisterClassA(&wc);
  zero(567,top);
  zero(567,child);
  map[0]=ptr(no_base);
  map[1]=ptr(entries);
  for (i=0;i<48;i++) vt[i]=((DWORD *)top[0])[i];
  vt[12]=ptr(get_map);
  top[0]=ptr(vt);
  if (!create(top,0) || !create(child,1)) return FALSE;
  button=CreateWindowA("BUTTON","OK",WS_CHILD,1,1,32,20,(HWND)top[8],
                       (HMENU)12,wc.hInstance,NULL);
  line("button=%d",!!button);
  for (i=WM_SETFOCUS;i<=WM_KILLFOCUS;i++) {
    DWORD wrapper;
    check(i,NULL,0);
    check(i,(HWND)child[8],ptr(child));
    wrapper=one(2864,NULL,button);
    check(i,button,wrapper);
    line("temporary=%d",wrapper!=0 && wrapper!=ptr(button));
  }
  DestroyWindow((HWND)top[8]);
  zero(818,child);
  zero(818,top);
  return FALSE;
}
void start(void) {
  DWORD i;
  HMODULE exe = GetModuleHandleA(NULL);
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(6);
  mfc = LoadLibraryA("MFC42.DLL");
  if (!mfc) ExitProcess(1);
  one(561,app,0);
  for (i=0;i<41;i++) av[i]=((DWORD *)app[0])[i];
  av[22]=ptr(init);
  app[0]=ptr(av);
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(exe, 0, command, 7);
  zero(815,app);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
