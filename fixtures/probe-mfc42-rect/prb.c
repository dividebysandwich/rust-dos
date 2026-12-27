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
static DWORD four(WORD ord, void *self, DWORD a, DWORD b, DWORD c, DWORD d) {
  DWORD target=fn(ord),saved,after,result;
  __asm {
    mov saved,esp
    push d
    push c
    push b
    push a
    mov ecx,self
    call target
    mov after,esp
    mov result,eax
    mov esp,saved
  }
  if (saved!=after) line("unbalanced %d",ord);
  return result;
}


static void version(void) {
  HRSRC res=FindResourceA(mfc,MAKEINTRESOURCE(1),RT_VERSION);
  DWORD size, i, *data;
  if (!res) return;
  size=SizeofResource(mfc,res);
  data=(DWORD *)LockResource(LoadResource(mfc,res));
  if (!data) return;
  for (i=0;i+sizeof(VS_FIXEDFILEINFO)/4<=size/4;i++) {
    VS_FIXEDFILEINFO *v=(VS_FIXEDFILEINFO *)&data[i];
    if (v->dwSignature==VS_FFI_SIGNATURE) {
      line("version=%u.%u.%u.%u",HIWORD(v->dwFileVersionMS),
           LOWORD(v->dwFileVersionMS),HIWORD(v->dwFileVersionLS),
           LOWORD(v->dwFileVersionLS));
      return;
    }
  }
}
static void rect(int l, int t, int r, int b) {
  RECT box={10,20,110,120};
  four(2380,&box,l,t,r,b);
  line("rectangle=%d,%d,%d,%d",box.left,box.top,box.right,box.bottom);
}
void start(void) {
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(6);
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc) ExitProcess(1);
  version();
  rect(45,30,15,60);
  rect(-5,-4,-1,-3);
  rect(60,70,80,90);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
