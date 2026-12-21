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
  DWORD result=(DWORD)GetProcAddress(mfc,MAKEINTRESOURCEA(ord));
  if (!result) ExitProcess(3);
  return result;
}
static DWORD last;
static DWORD call(DWORD proc,void *obj,int count,DWORD arg) {
  DWORD before,after,result;
  SetLastError(4242);
  __asm {
    mov before,esp
    cmp count,0
    je invoke_method
    push arg
  invoke_method:
    mov ecx,obj
    call proc
    mov result,eax
    mov after,esp
  }
  last=GetLastError();
  if (before!=after) ExitProcess(4);
  return result;
}
#define zero(n,x) call(fn(n),x,0,0)
#define one(n,x,a) call(fn(n),x,1,(DWORD)(a))

static DWORD *wrapper(HGDIOBJ h) {
  return ((DWORD *(WINAPI *)(HGDIOBJ))fn(2860))(h);
}
static DWORD *choose(DWORD *dc,DWORD *pal,BOOL back) {
  DWORD proc=fn(5791),before,after;
  DWORD *previous;
  SetLastError(4242);
  __asm {
    mov before,esp
    push back
    push pal
    mov ecx,dc
    call proc
    mov previous,eax
    mov after,esp
  }
  last=GetLastError();
  if (before!=after) ExitProcess(5);
  return previous;
}
static void detach(DWORD kind,HGDIOBJ h) {
  DWORD bound[2]={0,0},*first,*later,result,err;
  if (!h || !(first=wrapper(h))) ExitProcess(6);
  if (!one(1641,bound,h) || wrapper(h)!=bound) ExitProcess(7);
  result=zero(2452,bound);
  err=last;
  later=wrapper(h);
  line("kind=%u handle=%d clear=%d temp=%d live=%d last=%u",kind,
       result==(DWORD)h,!bound[1],later==first,GetObjectType(h)==kind,err);
  result=zero(2452,bound);
  line("empty=%d last=%u",!result,last);
  if (!one(1641,bound,h) || !zero(2414,bound)) ExitProcess(8);
}
static HPALETTE color(BYTE r) {
  LOGPALETTE p={0x300,1,{{0,22,33,0}}};
  p.palPalEntry[0].peRed=r;
  return CreatePalette(&p);
}
static void palette(int mode) {
  HDC a=CreateCompatibleDC(NULL),b=CreateCompatibleDC(NULL);
  HPALETTE chosen=color(40),other=color(50),stock;
  DWORD dc[4],bound[2]={0,0},*first,*prev,*again,err;
  if (!a || !b || !chosen || !other) ExitProcess(9);
  stock=SelectPalette(b,other,TRUE);
  if (!stock || !one(1641,bound,chosen) || !zero(323,dc) || !one(1640,dc,a))
    ExitProcess(10);
  if (mode==1) dc[2]=(DWORD)b;
  if (mode==2) dc[2]=0;
  if (mode==3) dc[1]=0;
  first=choose(dc,bound,FALSE);
  err=last;
  line("mode=%d fgStock=%d fgOther=%d draw=%d attr=%d last=%u",mode,
       first==wrapper(stock),first==wrapper(other),
       GetCurrentObject(a,OBJ_PAL)==chosen,GetCurrentObject(b,OBJ_PAL)==chosen,err);
  if (first) {
    prev=choose(dc,first,TRUE);
    err=last;
    line("bgBound=%d drawStock=%d attrOther=%d last=%u",prev==bound,
         GetCurrentObject(a,OBJ_PAL)==stock,GetCurrentObject(b,OBJ_PAL)==other,err);
    again=choose(dc,bound,FALSE);
    line("repeat=%d last=%u",again==first,last);
  }
  dc[1]=dc[2]=(DWORD)a;
  zero(2450,dc);
  zero(640,dc);
  DeleteDC(a);
  DeleteDC(b);
  if (zero(2452,bound)!=(DWORD)chosen) ExitProcess(11);
  DeleteObject(chosen);
  DeleteObject(other);
}
void start(void) {
  char path[MAX_PATH];
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc || !GetModuleFileNameA(mfc,path,MAX_PATH)) ExitProcess(1);
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(2);
  line("loaded=%s",path);
  detach(OBJ_BITMAP,CreateBitmap(4,4,1,1,NULL));
  detach(OBJ_PAL,color(11));
  palette(0);
  palette(1);
  palette(2);
  palette(3);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
