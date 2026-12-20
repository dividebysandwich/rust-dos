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
  one(415,list,3);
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
  zero(715,list);
  joins();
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
