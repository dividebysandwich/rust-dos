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

static void rect(int left,int top,int right,int bottom) {
  RECT r={left,top,right,bottom};
  zero(4317,&r);
  line("rect=%d,%d,%d,%d last=%u",r.left,r.top,r.right,r.bottom,last);
}

static void draw(int mode) {
  HDC a=CreateCompatibleDC(NULL), b=CreateCompatibleDC(NULL);
  DWORD font,prior;
  DWORD dc[4],brush[2],*table,ret,err,level,inner,klass;
  LOGBRUSH lb;
  HGDIOBJ original;
  if (!a || !b || zero(323,dc)!=(DWORD)dc || !one(1640,dc,a))
    ExitProcess(5);
  table=(DWORD *)dc[0];
  if (mode==1) dc[2]=(DWORD)b;
  if (mode==2) dc[2]=0;
  line("mode=%d saveSlot=%d restoreSlot=%d",mode,
       table[9]==fn(5736),table[10]==fn(5678));
  original=GetCurrentObject(a,OBJ_BRUSH);
  SetBkMode(a,OPAQUE);
  SetBkMode(b,OPAQUE);
  SetTextColor(a,RGB(1,2,3));
  SetTextColor(b,RGB(4,5,6));
  SetBkColor(a,RGB(9,8,7));
  SetBkColor(b,RGB(6,5,4));
  level=zero(5736,dc);
  line("save=%d last=%u",level,last);
  one(5875,dc,TRANSPARENT);
  ret=one(283,brush,RGB(17,34,51));
  err=last;
  if (!brush[1] || !GetObjectA((HGDIOBJ)brush[1],sizeof(lb),&lb))
    ExitProcess(6);
  klass=call(*(DWORD *)brush[0],brush,0,0);
  line("brush=self%d solid%d color%d map%d classGdi%d size%u last=%u",
       ret==(DWORD)brush,lb.lbStyle==BS_SOLID,lb.lbColor==RGB(17,34,51),
       ((DWORD (WINAPI *)(DWORD))fn(2860))(brush[1])==(DWORD)brush,
       klass==fn(1843),((DWORD *)klass)[1],err);
  line("class brush=%d schema=%u factory=%d base=%d",
       klass==fn(1794),((DWORD *)klass)[2],!!((DWORD *)klass)[3],
       ((DWORD (__cdecl *)(void))((DWORD *)klass)[4])()==fn(1843));
  if (!SelectObject(a,(HGDIOBJ)brush[1])) ExitProcess(7);
  font=((DWORD (WINAPI *)(DWORD))fn(2860))((DWORD)GetStockObject(ANSI_VAR_FONT));
  prior=call(table[12],dc,1,font);
  line("font=%d previous=%d",GetCurrentObject(a,OBJ_FONT)==GetStockObject(ANSI_VAR_FONT),!!prior);
  call(table[14],dc,1,RGB(22,33,44));
  call(table[13],dc,1,RGB(44,55,66));
  line("changed=%d,%d",GetTextColor(a)==RGB(22,33,44),
       GetTextColor(b)==RGB(22,33,44));
  inner=zero(5736,dc);
  line("inner=%d last=%u",inner,last);
  SetBkMode(a,OPAQUE);
  SetBkMode(b,OPAQUE);
  if (mode==2) {
    ret=zero(5736,dc);
    line("third=%d",ret);
    ret=one(5678,dc,-1);
    line("third pop=%d",ret);
  }
  ret=one(5678,dc,-1);
  line("pop=%d last=%u transparent=%d,%d",ret,last,
       GetBkMode(a)==TRANSPARENT,GetBkMode(b)==TRANSPARENT);
  ret=one(5678,dc,level);
  line("restore=%d last=%u brush=%d text=%d,%d bk=%d,%d opaque=%d,%d",
       ret,last,GetCurrentObject(a,OBJ_BRUSH)==original,
       GetTextColor(a)==RGB(1,2,3),GetTextColor(b)==RGB(4,5,6),
       GetBkColor(a)==RGB(9,8,7),GetBkColor(b)==RGB(6,5,4),
       GetBkMode(a)==OPAQUE,GetBkMode(b)==OPAQUE);
  SelectObject(a,original);
  ret=zero(2414,brush);
  line("delete=%d cleared=%d",ret,brush[1]==0);
  if (mode==2) {
    zero(5736,dc);
    zero(5736,dc);
    zero(5736,dc);
    ret=one(5678,dc,-2);
    line("output relative=%d",ret);
    one(5678,dc,-1);
  }
  dc[2]=dc[1];
  zero(2450,dc);
  zero(640,dc);
  if (!mode) {
    SaveDC(a);
    SaveDC(a);
    SaveDC(a);
    ret=RestoreDC(a,-1);
    line("direct pop=%d",ret);
    ret=RestoreDC(a,1);
    line("direct restore=%d",ret);
  }
  DeleteDC(b);
  DeleteDC(a);
}

void start(void) {
  char path[MAX_PATH];
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc || file==INVALID_HANDLE_VALUE) ExitProcess(1);
  GetModuleFileNameA(mfc,path,MAX_PATH);
  line("loaded=%s",path);
  rect(-7,-8,2,4);
  rect(4,-3,-5,2);
  rect(-2,9,1,-5);
  rect(3,12,-7,-9);
  rect(6,-2,6,-2);
  draw(0);
  draw(1);
  draw(2);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
