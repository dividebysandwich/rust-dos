#include <windows.h>

static HMODULE mfc, app;
static HANDLE file;
static DWORD object[256], methods[41], dlg[256], table[55];
static DWORD ordinal, answer, at_init, no_drain;
static HWND saved;

static void line(char *fmt, ...) {
  char text[512];
  va_list ap;
  DWORD n;
  va_start(ap,fmt);
  wvsprintfA(text,fmt,ap);
  va_end(ap);
  lstrcatA(text,"\r\n");
  WriteFile(file,text,lstrlenA(text),&n,NULL);
  FlushFileBuffers(file);
}

static DWORD fn(WORD n) {
  DWORD p=(DWORD)GetProcAddress(mfc,MAKEINTRESOURCEA(n));
  if (!p) ExitProcess(3);
  return p;
}

static void check_names(void) {
  BYTE *base=(BYTE *)mfc;
  IMAGE_NT_HEADERS *nt=(IMAGE_NT_HEADERS *)
      (base+((IMAGE_DOS_HEADER *)base)->e_lfanew);
  IMAGE_EXPORT_DIRECTORY *exports=(IMAGE_EXPORT_DIRECTORY *)
      (base+nt->OptionalHeader.DataDirectory[0].VirtualAddress);
  WORD *names=(WORD *)(base+exports->AddressOfNameOrdinals);
  DWORD i, names_found=0;
  for (i=0;i<exports->NumberOfNames;i++) {
    DWORD ord=exports->Base+names[i];
    if (ord==2645) names_found++;
  }
  line("names for 2645=%u",names_found);
}
static void finish(DWORD *self) {
  DWORD proc=fn((WORD)ordinal), before, after, code=answer, last;
  HWND h=(HWND)self[8];
  MSG msg;
  DWORD words[24],i;
  int posted, nulls=0;
  if (self!=dlg || !IsWindow(h)) ExitProcess(4);
  for (i=0;i<24;i++) words[i]=self[i];
  posted=!no_drain && PeekMessageA(&msg,h,0,0,PM_NOREMOVE);
  line("before flags=%x result=%d null=%u",self[10],self[12],
       posted && !msg.message && !msg.wParam && !msg.lParam);
  SetLastError(4242);
  __asm {
    mov before,esp
    cmp ordinal,2645
    jne no_arg
    push code
  no_arg:
    mov ecx,self
    call proc
    mov after,esp
  }
  last=GetLastError();
  if (before!=after) ExitProcess(5);
  if (no_drain) {
    saved=h;
    line("no drain inside live=%u attached=%u",!!IsWindow(h),(HWND)self[8]==h);
    return;
  }
  posted=PeekMessageA(&msg,h,0,0,PM_NOREMOVE);
  line("after live=%u attached=%u last=%u queued=%u null=%u",
       !!IsWindow(h),(HWND)self[8]==h,last,!!posted,
       posted && !msg.message && !msg.wParam && !msg.lParam);
  while (nulls<8 && PeekMessageA(&msg,h,0,0,PM_NOREMOVE)
         && !msg.message && !msg.wParam && !msg.lParam) {
    if (!PeekMessageA(&msg,h,0,0,PM_REMOVE)) ExitProcess(10);
    nulls++;
  }
  line("after flags=%x result=%d leading_nulls=%u",self[10],self[12],nulls);
  for (i=0;i<24;i++) if (i!=10 && i!=12 && words[i]!=self[i])
    line("other changed offset=%u",i*4);
}

static DWORD __fastcall cancel(DWORD *self) {
  finish(self);
  return 0;
}

static DWORD __fastcall on_init(DWORD *self) {
  if (at_init) finish(self);
  else if (!PostMessageA((HWND)self[8],WM_COMMAND,IDCANCEL,0)) ExitProcess(6);
  return FALSE;
}

static void check(DWORD which,DWORD value,DWORD during_init) {
  DWORD i,ctor=fn(324),modal=fn(2514),dtor=fn(641),result,before,after;
  ordinal=which;
  answer=value;
  at_init=during_init;
  line("ordinal=%u answer=%d at_init=%u",ordinal,answer,at_init);
  for (i=0;i<256;i++) dlg[i]=0;
  __asm {
    mov before,esp
    push 0
    push 101
    lea ecx,dlg
    call ctor
  }
  line("constructed flags=%x result=%d",dlg[10],dlg[12]);
  for (i=0;i<55;i++) table[i]=((DWORD *)dlg[0])[i];
  if (table[48]!=modal || table[49]!=fn(4710) || table[52]!=fn(4376)) ExitProcess(7);
  table[49]=(DWORD)on_init;
  table[52]=(DWORD)cancel;
  dlg[0]=(DWORD)table;
  object[8]=(DWORD)dlg;
  __asm {
    lea ecx,dlg
    call modal
    mov result,eax
  }
  if (no_drain) {
    if (!saved) ExitProcess(11);
    line("no drain returned live=%u",!!IsWindow(saved));
  }
  line("result=%d detached=%u flags=%x saved=%d",result,!dlg[8],dlg[10],dlg[12]);
  __asm {
    lea ecx,dlg
    call dtor
    mov after,esp
  }
  if (before!=after) ExitProcess(8);
  object[8]=0;
}

static DWORD __fastcall init(DWORD *self) {
  if (self!=object) ExitProcess(9);
  check(2645,0,1);
  check(2645,73,1);
  check(2645,73,0);
  check(2645,-12,0);
  check(4376,2,0);
  check(4853,1,0);
  no_drain=1;
  check(2645,73,0);
  line("done");
  return FALSE;
}

void start(void) {
  DWORD i,n,ctor;
  char cmd[]="prb",path[MAX_PATH];
  mfc=LoadLibraryA("MFC42.DLL");
  app=GetModuleHandleA(NULL);
  if (!mfc || !GetModuleFileNameA(mfc,path,MAX_PATH)) ExitProcess(1);
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(2);
  WriteFile(file,path,lstrlenA(path),&n,NULL);
  WriteFile(file,"\r\n",2,&n,NULL);
  FlushFileBuffers(file);
  check_names();
  ctor=fn(561);
  __asm {
    push 0
    lea ecx,object
    call ctor
  }
  for (i=0;i<41;i++) methods[i]=((DWORD *)object[0])[i];
  methods[22]=(DWORD)init;
  object[0]=(DWORD)methods;
  ((DWORD(WINAPI *)(HMODULE,DWORD,char *,DWORD))fn(1576))(app,0,cmd,7);
  CloseHandle(file);
  ExitProcess(0);
}
