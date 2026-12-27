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
  lstrcatA(text, "\n");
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
static DWORD create_child(DWORD ord, DWORD style, DWORD id) {
  DWORD target=fn((WORD)ord),saved,after,result,ctx=ptr(&token);
  char title[]="Test";
  RECT box={10,6,56,40};
  DWORD *parent=top,*self=child;
  DWORD owner=top[8];
  HWND h;
  char name[96];
  WNDCLASSA wc;
  __asm {
    mov saved,esp
    push ctx
    push id
    cmp ord,2152
    jne byrect
    push owner
    push 34
    push 46
    push 6
    push 10
    jmp common
  byrect:
    push parent
    lea eax,box
    push eax
  common:
    push style
    lea eax,title
    push eax
    push 0
    cmp ord,2124
    je go
    push 0
  go:
    mov ecx,self
    call target
    mov result,eax
    mov after,esp
    mov esp,saved
  }
  h=(HWND)child[8];
  line("create %u result=%d valid=%d balanced=%d",ord,result,
       !!IsWindow(h),saved==after);
  if (!IsWindow(h)) return 0;
  GetClassNameA(h,name,sizeof name);
  line("class=%s style=%x ex=%x parent=%d id=%d",name,
       GetWindowLongA(h,GWL_STYLE),GetWindowLongA(h,GWL_EXSTYLE),
       GetParent(h)==(HWND)top[8],GetDlgCtrlID(h)==id);
  if (GetClassInfoA(GetModuleHandleA(NULL),name,&wc))
    line("wc style=%x extra=%u,%u icon=%d cursor=%d background=%d",
         wc.style,wc.cbClsExtra,wc.cbWndExtra,!!wc.hIcon,
         wc.hCursor==LoadCursorA(NULL,IDC_ARROW),!!wc.hbrBackground);
  DestroyWindow(h);
  return result;
}
static DWORD __fastcall init(DWORD *self) {
  HWND parent=CreateWindowA("STATIC","Owner",WS_POPUP,10,10,90,90,NULL,NULL,
                            GetModuleHandleA(NULL),NULL);
  zero(567,top);
  zero(567,child);
  line("subclass=%d",one(6242,top,parent));
  create_child(2124,WS_CHILD,200);
  create_child(2124,WS_CHILD|WS_VISIBLE,201);
  create_child(6442,WS_CHILD,202);
  create_child(2152,WS_CHILD,203);
  zero(6320,top);
  DestroyWindow(parent);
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
