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
static void inspect(char *name, DWORD *s, DWORD ret) {
  DWORD *data = (DWORD *)*s;
  line("%s self=%d refs=%d len=%d cap=%d <%s>", name, ret==ptr(s),
       data[-3], data[-2], data[-1], data);
}
static DWORD app[256], av[41];
static DWORD __fastcall init(DWORD *self) {
  DWORD a,r,i;
  for (i=117;i<=118;i++) {
    r=one(537,&a,i);
    inspect("resource",&a,r);
    zero(800,&a);
  }
  return FALSE;
}
void start(void) {
  DWORD list[32], sync[32], a, b, r, t, i;
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(6);
  mfc = LoadLibraryA("MFC42.DLL");
  if (!mfc) ExitProcess(1);
  for (i=0;i<32;++i) list[i]=sync[i]=77;
  r = one(501,list,13);
  line("list self=%d table=%d fields=%u,%u,%u,%u,%u,%u next=%u",
       r==ptr(list), !!list[0], list[1], list[2], list[3], list[4],
       list[5], list[6], list[7]);
  zero(773,list);
  r = one(543,sync,0);
  line("sync self=%d table=%d handle=%u next=%u",
       r==ptr(sync), !!sync[0], sync[1], sync[2]);
  zero(803,sync);
  r = one(537,&a,"aBcDe");
  inspect("initial",&a,r);
  r = one(535,&b,&a);
  inspect("copy",&b,r);
  line("shares=%d", a==b);
  zero(4202,&a);
  inspect("case",&a,ptr(&a));
  inspect("original",&b,ptr(&b));
  line("find hit=%d miss=%d empty=%d", one(2764,&a,"bc"),
       one(2764,&a,"Z"), one(2764,&a,""));
  r = one(858,&b,&a);
  inspect("assign",&b,r);
  line("shared=%d", a==b);
  one(858,&b,&b);
  inspect("self assign",&b,ptr(&b));
  zero(800,&b);
  for (i=0;i<4;i++) {
    int index = i==0 ? -1 : i==1 ? 0 : i==2 ? 2 : 8;
    r = two(4129,&a,&b,index);
    inspect("left",&b,r);
    zero(800,&b);
    r = two(4277,&a,&b,index);
    inspect("mid",&b,r);
    zero(800,&b);
  }
  r = call(924,NULL,3,ptr(&b),ptr(&a),ptr(".txt"));
  inspect("concat",&b,r);
  zero(800,&b);
  zero(800,&a);
  r = one(537,&a,NULL);
  inspect("null",&a,r);
  zero(800,&a);
  {
    unsigned char *buf;
    HMODULE crt=GetModuleHandleA("MSVCRT.DLL");
    long (__cdecl *now)(long *)=(void *)GetProcAddress(crt,"time");
    long *(__cdecl *local)(long *)=(void *)GetProcAddress(crt,"localtime");
    long before=now(NULL),after;
    long fixed=946688400, *tm;
    r=one(3811,NULL,&t);
    after=now(NULL);
    line("time self=%d bracket=%d",r==ptr(&t),before<=(long)t && (long)t<=after);
    tm=local(&fixed);
    r=two(2820,&fixed,&b,"%d %H");
    line("local day=%d hour=%d format=%s",tm[3],tm[2],(char *)b);
    zero(800,&b);
    one(537,&a,"\xC4Z");
    zero(4202,&a);
    line("ansi=%u lower=%x,%x",GetACP(),*(BYTE *)a,((BYTE *)a)[1]);
    buf=(unsigned char *)one(2915,&a,8);
    buf[0]='A'; buf[1]=0; buf[2]='B'; buf[3]='C';
    one(5572,&a,3);
    line("explicit len=%d last=%d end=%d",((DWORD *)a)[-2],buf[2],buf[3]);
    zero(800,&a);
  }
  t = 946728000;
  r = two(2820,&t,&b,"%Y %B %A");
  inspect("format",&b,r);
  zero(800,&b);
  one(561,app,0);
  for (i=0;i<41;i++) av[i]=((DWORD *)app[0])[i];
  av[22]=ptr(init);
  app[0]=ptr(av);
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(
      GetModuleHandleA(NULL),0,"",1);
  zero(815,app);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
