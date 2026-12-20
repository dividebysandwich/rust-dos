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

static void sample(char *tag, DWORD *a, DWORD ret) {
  DWORD *data=(DWORD *)*a;
  DWORD n=data[-2];
  line("%s returned=%d len=%d text=%s ends=%d",tag,ret==ptr(a),n,*a,
       !((char *)data)[n]);
}
typedef void (__cdecl *Format)(DWORD *,const char *,...);
static void labels(void) {
  DWORD first,second,old,after,before;
  Format format=(Format)fn(2818);
  one(537,&first,"seed");
  one(535,&second,&first);
  __asm mov before,esp
  format(&first,"%s %03d %c %%","test",7,'X');
  __asm mov after,esp
  line("format balanced=%d detached=%d original=%s",before==after,
       first!=second,second);
  line("format len=%u text=%s",((DWORD *)first)[-2],first);
  old=first;
  format(&first,"%d",-2);
  line("short len=%u text=%s reused=%d",((DWORD *)first)[-2],first,
       first==old);
  sample("text suffix",&first,one(941,&first,"more"));
  sample("empty suffix",&first,one(941,&first,""));
  sample("alias suffix",&first,one(941,&first,first));
  format(&first,"a%cb",0);
  line("zero len=%u text=%s",((DWORD *)first)[-2],first);
  format(&first,"%s","");
  line("empty len=%u",((DWORD *)first)[-2]);
  zero(800,&first);
  zero(800,&second);
}
static void nul_text(void) {
  DWORD a,b,c,d,e;
  unsigned char *p;
  two(536,&a,'A',1);
  call(923,NULL,3,ptr(&b),ptr(&a),0);
  call(925,NULL,3,ptr(&c),0,ptr(&a));
  call(922,NULL,3,ptr(&d),ptr(&b),ptr(&c));
  one(939,&d,&c);
  p=(unsigned char *)d;
  line("nul length=%u",((DWORD *)p)[-2]);
  if (((DWORD *)p)[-2]==6)
    line("nul bytes=%u,%u,%u,%u,%u,%u",p[0],p[1],p[2],p[3],p[4],p[5]);
  line("null suffix=%d",one(941,&a,NULL)==ptr(&a));
  line("suffix unchanged=%d",((DWORD *)a)[-2]==1 && *(char *)a=='A');
  two(536,&e,'N',-1);
  line("negative length=%u",((DWORD *)e)[-2]);
  zero(800,&a);
  zero(800,&b);
  zero(800,&c);
  zero(800,&d);
  zero(800,&e);
}
static void joins(void) {
  DWORD a,b,c,d,e,blank;
  sample("repeat",&a,two(536,&a,'R',3));
  sample("empty",&blank,two(536,&blank,'X',0));
  one(537,&b,"ab");
  sample("pair",&c,call(922,NULL,3,ptr(&c),ptr(&a),ptr(&b)));
  sample("end",&d,call(923,NULL,3,ptr(&d),ptr(&c),'Z'));
  sample("start",&e,call(925,NULL,3,ptr(&e),'Y',ptr(&d)));
  sample("append",&e,one(939,&e,&b));
  sample("self",&b,one(939,&b,&b));
  sample("blank",&b,one(939,&b,&blank));
  zero(800,&a);
  zero(800,&b);
  zero(800,&c);
  zero(800,&d);
  zero(800,&e);
  zero(800,&blank);
}

static void describe(DWORD ord) {
  DWORD *info=(DWORD *)fn((WORD)ord);
  DWORD *base=info[4] ? ((DWORD *(__cdecl *)(void))info[4])() : NULL;
  line("class %u name=%s size=%u schema=%u create=%d base=%d parent=%s",
       ord,info[0],info[1],info[2],!!info[3],!!info[4],
       base ? (char *)base[0] : "none");
}
static void chain(char *tag, DWORD *obj) {
  DWORD *table=(DWORD *)obj[0],*info,target,n,depth;
  target=table[0];
  if (!target) {
    line("no class %s",tag);
    return;
  }
  __asm {
    mov ecx,obj
    call target
    mov info,eax
  }
  for (depth=0;info && depth<6;depth++) {
    for (n=1790;n<=1960;n++) if (fn((WORD)n)==ptr(info)) break;
    line("%s %d %s id=%u size=%u schema=%u create=%d kind=%d",tag,depth,
         info[0],n>1960?0:n,info[1],info[2],!!info[3],one(4083,obj,info));
    info=info[4] ? ((DWORD *(__cdecl *)(void))info[4])() : NULL;
  }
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
static void make_wrapper(DWORD *info) {
  DWORD *made=(DWORD *)zero(2233,info);
  DWORD *seen=NULL,target;
  if (made) {
    target=((DWORD *)made[0])[0];
    __asm {
      mov ecx,made
      call target
      mov seen,eax
    }
  }
  line("make %s created=%d same=%d empty=%d",info[0],!!made,
       info==seen,made && !made[1]);
  if (made) ((void (__cdecl *)(void *))fn(825))(made);
}
static void branches(void) {
  DWORD dialog[128],dc[64],list[16],mem[64],cli[64];
  DWORD *wrapper;
  HDC handle=CreateCompatibleDC(NULL);
  HPEN pen=CreatePen(PS_SOLID,1,0);
  HMENU menu=CreatePopupMenu();
  chain("app",app);
  wrapper=(DWORD *)one(2863,NULL,menu);
  if (wrapper) chain("menu",wrapper);
  make_wrapper((DWORD *)fn(1862));
  make_wrapper((DWORD *)fn(1843));
  if (wrapper) {
    DWORD target=((DWORD *)wrapper[0])[0],*info;
    __asm {
      mov ecx,wrapper
      call target
      mov info,eax
    }
    if (ptr(info)!=fn(1862)) make_wrapper(info);
  }
  DestroyMenu(menu);
  zero(296,cli);
  chain("command",cli);
  zero(617,cli);
  describe(1899);
  one(543,cli,0);
  chain("sync",cli);
  zero(803,cli);
  four(348,cli,0,0,0,0);
  chain("event",cli);
  zero(663,cli);
  two(324,dialog,1,0);
  chain("dialog",dialog);
  zero(641,dialog);
  zero(323,dc);
  chain("dc",dc);
  one(289,cli,0);
  chain("client",cli);
  zero(613,cli);
  wrapper=(DWORD *)one(2859,NULL,handle);
  chain("borrowed",wrapper);
  wrapper=(DWORD *)one(2860,NULL,pen);
  chain("pen",wrapper);
  DeleteObject(pen);
  DeleteDC(handle);
  one(501,list,3);
  chain("ptr",list);
  zero(773,list);
  one(403,mem,128);
  chain("file",mem);
  zero(703,mem);
}
static DWORD __fastcall init(DWORD *self) {
  DWORD *vt, list[16], *a,*b;
  zero(567,top);
  zero(567,child);
  vt=(DWORD *)top[0];
  line("slot=%d direct=%d",vt[0]==fn(3742),zero(3742,top)==fn(1949));
  describe(1795);
  describe(1949);
  describe(1799);
  describe(1871);
  line("types wnd=%d target=%d object=%d button=%d",
       one(4083,top,fn(1949)),one(4083,top,fn(1799)),
       one(4083,top,fn(1871)),one(4083,top,fn(1795)));
  {
    DWORD *obj=(DWORD *)zero(2233,(DWORD *)fn(1949));
    line("factory created=%d wnd=%d detached=%d",!!obj,
         obj && obj[0]==top[0],obj && !obj[8]);
    if (obj) {
      zero(692,obj);
      ((void (__cdecl *)(void *))fn(825))(obj);
    }
  }
  branches();
  one(415,list,3);
  chain("list",list);
  {
    DWORD *made=(DWORD *)zero(2233,(DWORD *)fn(1872));
    line("empty list=%d size=%u",made && !made[3],made?made[6]:0);
    if (made) {
      zero(715,made);
      ((void (__cdecl *)(void *))fn(825))(made);
    }
  }
  a=(DWORD *)one(996,list,top);
  b=(DWORD *)one(996,list,child);
  line("count=%d head=%d tail=%d forward=%d back=%d payload=%d",
       list[3],list[1]==ptr(b),list[2]==ptr(a),b[0]==ptr(a),
       a[1]==ptr(b),a[2]==ptr(top)&&b[2]==ptr(child));
  zero(5597,list);
  line("clear=%d links=%d size=%u",!list[3],!(list[1]|list[2]|list[4]|list[5]),
       list[6]);
  zero(5597,list);
  a=(DWORD *)one(996,list,top);
  line("reuse=%d object=%d",list[3]==1,a[2]==ptr(top));
  {
    DWORD other[16],original=list[0],before;
    one(501,other,3);
    one(998,other,top);
    line("ptr populated=%d",other[3]==1 && other[1] && other[2] && other[5]);
    before=other[0];
    zero(715,list);
    line("after dtor original=%d ptr=%d clear=%d size=%u",
         list[0]==original,list[0]==other[0],
         !(list[1]|list[2]|list[3]|list[4]|list[5]),list[6]);
    zero(773,other);
    line("final nonzero=%d ptr changed=%d same=%d",
         !!list[0],before!=other[0],other[0]==list[0]);
    line("ptr final clear=%d size=%u",
         !(other[1]|other[2]|other[3]|other[4]|other[5]),other[6]);
  }
  joins();
  nul_text();
  labels();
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
