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
static DWORD invoke(DWORD target, DWORD id, void *self, int argc,
                    DWORD a, DWORD b, DWORD c) {
  DWORD saved, result, after;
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
  if (after != saved) line("unbalanced %d", id);
  return result;
}
static DWORD call(WORD ord, void *self, int argc, DWORD a, DWORD b, DWORD c) {
  return invoke(fn(ord),ord,self,argc,a,b,c);
}
#define ptr(x) ((DWORD)(x))
#define zero(ord,obj) call(ord,obj,0,0,0,0)
#define one(ord,obj,x) call(ord,obj,1,ptr(x),0,0)
#define two(ord,obj,x,y) call(ord,obj,2,ptr(x),ptr(y),0)
static DWORD app[256], av[41], vt[8], sync[8], lock[8];
static DWORD can_lock, can_release, locked, unlocked, timeout;
static DWORD __fastcall acquire(DWORD *self, DWORD unused, DWORD ms) {
  if (self == sync) locked++;
  timeout = ms;
  return can_lock;
}
static DWORD __fastcall release(DWORD *self) {
  if (self == sync) unlocked++;
  return can_release;
}
static void locks(void) {
  DWORD i,r;
  for (i=0;i<8;i++) lock[i]=77;
  one(543,sync,0);
  for (i=0;i<8;i++) vt[i]=((DWORD *)sync[0])[i];
  vt[5]=ptr(acquire);
  vt[7]=ptr(release);
  sync[0]=ptr(vt);
  r=two(521,lock,sync,FALSE);
  line("ctor=%d object=%d handle=%u held=%u next=%u calls=%u",
       r==ptr(lock),lock[0]==ptr(sync),lock[1],lock[2],lock[3],locked);
  r=one(4167,lock,27);
  line("denied=%u held=%u calls=%u timeout=%u",r,lock[2],locked,timeout);
  can_lock=TRUE;
  r=one(4167,lock,31);
  line("granted=%u held=%u calls=%u timeout=%u",r,lock[2],locked,timeout);
  r=zero(6307,lock);
  line("refused=%u held=%u calls=%u",r,lock[2],unlocked);
  can_release=TRUE;
  r=zero(6307,lock);
  line("released=%u held=%u calls=%u",r,lock[2],unlocked);
  r=zero(6307,lock);
  line("again=%u held=%u calls=%u",r,lock[2],unlocked);
  two(521,lock,sync,TRUE);
  line("initial=%u calls=%u infinite=%d",lock[2],locked,timeout==INFINITE);
  zero(6307,lock);
  can_lock=0;
  two(521,lock,sync,TRUE);
  line("failed initial=%u calls=%u",lock[2],locked);
  can_lock=5;
  r=one(4167,lock,42);
  line("nonzero=%u held=%u calls=%u",r,lock[2],locked);
  r=one(4167,lock,43);
  line("twice=%u held=%u calls=%u",r,lock[2],locked);
  can_release=7;
  r=zero(6307,lock);
  line("nonzero release=%u held=%u",r,lock[2]);
  sync[1]=ptr(CreateEventA(NULL,TRUE,FALSE,NULL));
  r=sync[1];
  zero(803,sync);
  line("base closed=%d cleared=%d",
       WaitForSingleObject((HANDLE)r,0)==WAIT_FAILED,sync[1]==0);
}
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
static void events(void) {
  DWORD ev[8],second[8],r;
  HANDLE h;
  r=four(348,ev,TRUE,FALSE,0,0);
  h=(HANDLE)ev[1];
  line("event=%d handle=%d",r==ptr(ev),!!h);
  r=WaitForSingleObject(h,0);
  line("initial=%d reset=%d",r==0,WaitForSingleObject(h,0)==WAIT_TIMEOUT);
  SetEvent(h);
  two(521,lock,ev,FALSE);
  r=one(4167,lock,0);
  line("handle=%d lock=%u held=%u",lock[1]==ptr(h),r,lock[2]);
  r=zero(6307,lock);
  line("release=%u held=%u",r,lock[2]);
  line("after release signaled=%d",WaitForSingleObject(h,0)==0);
  line("timeout=%u",one(4167,lock,0));
  line("not held=%d",lock[2]==0);
  zero(663,ev);
  line("closed=%d cleared=%d",WaitForSingleObject(h,0)==WAIT_FAILED,
       ev[1]==0);
  four(348,ev,TRUE,TRUE,0,0);
  h=(HANDLE)ev[1];
  two(521,lock,ev,FALSE);
  line("manual lock=%u",one(4167,lock,0));
  line("manual release=%u",zero(6307,lock));
  line("manual signaled=%d",WaitForSingleObject(h,0)==0);
  ResetEvent(h);
  line("manual reset=%d",WaitForSingleObject(h,0)==WAIT_TIMEOUT);
  zero(663,ev);
  four(348,ev,FALSE,TRUE,ptr("PrbSync"),0);
  h=(HANDLE)ev[1];
  two(521,lock,ev,FALSE);
  line("named timeout=%d",one(4167,lock,12)==0);
  four(348,second,TRUE,FALSE,ptr("PrbSync"),0);
  line("reopen retained=%d",
       WaitForSingleObject((HANDLE)second[1],0)==WAIT_TIMEOUT);
  SetEvent((HANDLE)second[1]);
  line("shared=%d",one(4167,lock,12)==1);
  ResetEvent(h);
  zero(6307,lock);
  line("still reset=%d",WaitForSingleObject(h,0)==WAIT_TIMEOUT);
  ev[1]=0;
  line("empty handle=%d",one(4167,lock,0)==0);
  ev[1]=ptr(h);
  zero(663,second);
  zero(663,ev);
  one(543,sync,0);
  sync[1]=ptr(CreateEventA(NULL,TRUE,FALSE,NULL));
  if (!sync[1] || !CloseHandle((HANDLE)sync[1])) ExitProcess(3);
  zero(803,sync);
  line("base already closed cleared=%d",sync[1]==0);
  four(348,ev,FALSE,TRUE,0,0);
  if (!ev[1] || !CloseHandle((HANDLE)ev[1])) ExitProcess(4);
  zero(663,ev);
  line("event already closed cleared=%d",ev[1]==0);
}
static void entry(DWORD *self,HKEY key,DWORD type,char *bytes,DWORD size) {
  DWORD out,len;
  RegSetValueExA(key,"Test",0,type,(BYTE *)bytes,size);
  four(3522,self,ptr(&out),ptr("Example"),ptr("Test"),ptr("fallback"));
  len=((DWORD *)out)[-2];
  line("type=%u size=%u length=%u prefix=%u",type,size,len,
       len ? *(BYTE *)out : 0);
  zero(800,&out);
}
static void profile(DWORD *self) {
  HKEY key;
  DWORD out,r;
  char path[]="Software\\Historical Probe\\PRB\\Example";
  one(6117,self,"Historical Probe");
  r=four(3522,self,ptr(&out),ptr("Example"),ptr("Name"),ptr("fallback"));
  line("default=%s self=%d",out,r==ptr(&out));
  zero(800,&out);
  if (!RegOpenKeyA(HKEY_CURRENT_USER,path,&key)) {
    RegSetValueExA(key,"Name",0,REG_SZ,(BYTE *)"sample",7);
    entry(self,key,REG_SZ,"",1);
    entry(self,key,REG_SZ,"ab\0cd",6);
    entry(self,key,REG_BINARY,"xy",3);
    entry(self,key,REG_DWORD,"z\0\0",4);
    entry(self,key,REG_SZ,"abc",3);
    RegCloseKey(key);
    four(3522,self,ptr(&out),ptr("example"),ptr("name"),0);
    line("text=%s len=%u",out,((DWORD *)out)[-2]);
    zero(800,&out);
  } else line("missing key");
  four(3522,self,ptr(&out),ptr("Example"),ptr("Missing"),0);
  line("null len=%u",((DWORD *)out)[-2]);
  zero(800,&out);
}
static HANDLE started, finish;
static volatile DWORD worker_id,argument,priority;
static UINT __cdecl worker(void *param) {
  worker_id=GetCurrentThreadId();
  argument=param==&argument;
  priority=GetThreadPriority(GetCurrentThread());
  SetEvent(started);
  WaitForSingleObject(finish,10000);
  return 42;
}
static void threads(DWORD flags,DWORD stack,DWORD level) {
  DWORD target=fn(1105),saved,after,i,*thread;
  HANDLE copy=NULL,original=NULL;
  DWORD result;
  started=CreateEventA(NULL,TRUE,FALSE,NULL);
  finish=CreateEventA(NULL,TRUE,FALSE,NULL);
  __asm {
    mov saved,esp
    push 0
    push flags
    push stack
    push level
    push offset argument
    push offset worker
    call target
    mov thread,eax
    mov after,esp
    mov esp,saved
  }
  line("thread=%d balanced=%d",!!thread,saved==after);
  if (thread && flags==CREATE_SUSPENDED) {
    original=(HANDLE)thread[11];
    line("suspended=%d default auto=%d",
         WaitForSingleObject(started,0)==WAIT_TIMEOUT,thread[10]==1);
    line("before resume=%d",thread[12] && thread[20]==ptr(&argument)
         && thread[21]==ptr(worker));
    thread[10]=0;
    line("resume=%u",ResumeThread(original));
  }
  if (thread && WaitForSingleObject(started,5000)==0) {
    line("other=%d arg=%u priority=%d",worker_id!=GetCurrentThreadId(),argument,
         priority==level);
    original=(HANDLE)thread[11];
    line("handle priority=%d auto=%d",GetThreadPriority(original)==level,
         thread[10]==1);
    DuplicateHandle(GetCurrentProcess(),original,GetCurrentProcess(),&copy,
                    0,FALSE,DUPLICATE_SAME_ACCESS);
    for (i=0;i<26;i++) {
      if (thread[i]==worker_id) line("id offset=%u",4*i);
      if (thread[i]==ptr(&argument)) line("param offset=%u",4*i);
      if (thread[i]==ptr(worker)) line("fn offset=%u",4*i);
    }
  }
  SetEvent(finish);
  if (copy && WaitForSingleObject(copy,5000)==0) {
    GetExitCodeThread(copy,&result);
    line("exit=%u original closed=%d",result,
         WaitForSingleObject(original,0)==WAIT_FAILED);
    if (flags==CREATE_SUSPENDED) {
      if (WaitForSingleObject(original,0)==0) {
        line("retained=1");
        CloseHandle(original);
      }
    }
    CloseHandle(copy);
  } else Sleep(100);
  CloseHandle(started);
  CloseHandle(finish);
}
static void drop_dc(int detach, int destroy) {
  HDC h=CreateCompatibleDC(NULL);
  DWORD local[4], *dc=local, target, saved, after, result;
  if (destroy) dc=((DWORD *(__cdecl *)(DWORD))fn(823))(sizeof local);
  zero(323,dc);
  one(1640,dc,h);
  if (detach) zero(2450,dc);
  target=((DWORD *)dc[0])[1];
  __asm {
    mov saved,esp
    push destroy
    mov ecx,dc
    call target
    mov result,eax
    mov after,esp
    mov esp,saved
  }
  line("detach=%d free=%d balanced=%d self=%d live=%d",detach,destroy,
       after==saved,result==ptr(dc),GetObjectType(h)==OBJ_MEMDC);
  if (!destroy) line("fields=%d,%d",!!dc[1],!!dc[2]);
  if (detach) DeleteDC(h);
}
static DWORD method(DWORD *dc, DWORD slot, DWORD value) {
  return invoke(((DWORD *)dc[0])[slot],slot,dc,1,value,0,0);
}

static void dc_text(int separate) {
  HDC draw=CreateCompatibleDC(NULL);
  HDC attr=separate ? CreateCompatibleDC(NULL) : draw;
  DWORD dc[4],r,old,font;
  HFONT original=GetCurrentObject(draw,OBJ_FONT);
  HFONT next=GetStockObject(ANSI_FIXED_FONT);
  HFONT other=GetStockObject(ANSI_VAR_FONT);
  zero(323,dc);
  one(1640,dc,draw);
  dc[2]=ptr(attr);
  SetTextColor(draw,0x112233);
  SetBkColor(draw,0x445566);
  if (separate) {
    SelectObject(attr,other);
    SetTextColor(attr,0x778899);
    SetBkColor(attr,0xabcdef);
  }
  r=method(dc,14,0x123456);
  line("separate=%d text old=%x draw=%x attr=%x",separate,r,
       GetTextColor(draw),GetTextColor(attr));
  r=method(dc,13,0x345678);
  line("background old=%x draw=%x attr=%x",r,
       GetBkColor(draw),GetBkColor(attr));
  font=((DWORD (WINAPI *)(HFONT))fn(2860))(next);
  old=method(dc,12,font);
  line("font old draw=%d attr=%d new=%d,%d",
       old && ((DWORD *)old)[1]==ptr(original),
       old && ((DWORD *)old)[1]==ptr(separate ? other : original),
       GetCurrentObject(draw,OBJ_FONT)==next,
       GetCurrentObject(attr,OBJ_FONT)==next);
  if (old) line("restore=%d",method(dc,12,old)==font);
  dc[2]=dc[1];
  zero(2450,dc);
  method(dc,1,0);
  if (separate) DeleteDC(attr);
  DeleteDC(draw);
}

static void attributes(DWORD *dc) {
  HDC h=(HDC)dc[1];
  DWORD font=((DWORD (WINAPI *)(HFONT))fn(2860))(GetStockObject(ANSI_FIXED_FONT));
  HFONT original=GetCurrentObject(h,OBJ_FONT);
  DWORD color=0x304050,bk=0x506070,returned,background,old;
  SetTextColor(h,color);
  SetBkColor(h,bk);
  returned=method(dc,14,0x102030);
  background=method(dc,13,0x405060);
  old=method(dc,12,font);
  line("attrs=%d,%d,%d updated=%d,%d,%d",returned==color,background==bk,
       old && ((DWORD *)old)[1]==ptr(original),
       GetTextColor(h)==0x102030,GetBkColor(h)==0x405060,
       GetCurrentObject(h,OBJ_FONT)==GetStockObject(ANSI_FIXED_FONT));
  if (old) method(dc,12,old);
  color=GetBkMode(h);
  returned=one(5875,dc,color==OPAQUE ? TRANSPARENT : OPAQUE);
  line("mode=%d changed=%d",returned==color,GetBkMode(h)!=color);
}
static LRESULT CALLBACK paint(HWND wnd,UINT msg,WPARAM wp,LPARAM lp) {
  if (msg==WM_PAINT) {
    DWORD dc[24];
    DWORD obj=((DWORD (WINAPI *)(HWND))fn(2864))(wnd);
    one(470,dc,obj);
    attributes(dc);
    zero(755,dc);
    return 0;
  }
  return DefWindowProcA(wnd,msg,wp,lp);
}
static void wrappers(void) {
  WNDCLASSA wc;
  HWND wnd;
  DWORD dc[8],obj,*temp,i;
  HDC h=CreateCompatibleDC(NULL);
  for (i=0;i<sizeof wc;i++) ((BYTE *)&wc)[i]=0;
  wc.lpfnWndProc=paint;
  wc.hInstance=GetModuleHandleA(NULL);
  wc.lpszClassName="TestDc";
  RegisterClassA(&wc);
  wnd=CreateWindowA("TestDc","test",WS_POPUP,10,10,80,80,
                    NULL,NULL,wc.hInstance,NULL);
  obj=((DWORD (WINAPI *)(HWND))fn(2864))(wnd);
  one(289,dc,obj);
  attributes(dc);
  zero(613,dc);
  ShowWindow(wnd,SW_SHOWNOACTIVATE);
  UpdateWindow(wnd);
  DestroyWindow(wnd);
  temp=((DWORD *(WINAPI *)(HDC))fn(2859))(h);
  attributes(temp);
  line("null font=%d",method(temp,12,0)==0);
  temp[2]=0;
  attributes(temp);
  temp[2]=temp[1];
  DeleteDC(h);
}
static DWORD __fastcall init(DWORD *self) {
  wrappers();
  dc_text(0);
  dc_text(1);
  drop_dc(1,1);
  drop_dc(0,1);
  drop_dc(1,0);
  drop_dc(0,0);
  locks();
  events();
  profile(self);
  threads(0,10000,1);
  threads(CREATE_SUSPENDED,10000,1);
  threads(0,0,0);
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
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(exe, 0, "", 1);
  zero(815,app);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
