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
static DWORD app[256], av[41], a[64], b[64];
static char command[] = "probe";
static HWND make(void) {
  return CreateWindowExA(0,"STATIC","probe",WS_POPUP,0,0,80,40,
                         NULL,NULL,GetModuleHandleA(NULL),NULL);
}
static void check_names(void) {
  BYTE *base=(BYTE *)mfc;
  IMAGE_NT_HEADERS *nt=(IMAGE_NT_HEADERS *)
      (base+((IMAGE_DOS_HEADER *)base)->e_lfanew);
  IMAGE_EXPORT_DIRECTORY *exports=(IMAGE_EXPORT_DIRECTORY *)
      (base+nt->OptionalHeader.DataDirectory[0].VirtualAddress);
  WORD *names=(WORD *)(base+exports->AddressOfNameOrdinals);
  DWORD i, attach=0, detach=0;
  for (i=0;i<exports->NumberOfNames;i++) {
    DWORD ord=exports->Base+names[i];
    if (ord==1651) attach++;
    if (ord==2463) detach++;
  }
  line("names attach=%u detach=%u",attach,detach);
}
static void more(void) {
  HWND w=make(), other=make();
  DWORD wrap[64], old, sub, result, again;
  DWORD *temp=(DWORD *)one(2864,NULL,w);
  result=one(1651,temp,other);
  line("reassigned attach=%u changed=%d",result,temp[8]==ptr(other));
  again=one(2864,NULL,w);
  line("lookup same=%d restored=%d other lookup=%d",again==ptr(temp),
       temp[8]==ptr(w),one(2864,NULL,other)==ptr(temp));
  zero(2463,temp);
  zero(567,wrap);
  old=GetWindowLongA(w,GWL_WNDPROC);
  result=one(6242,wrap,w);
  sub=GetWindowLongA(w,GWL_WNDPROC);
  line("subclass=%u changed=%d saved=%d",result,sub!=old,wrap[11]==old);
  result=zero(2463,wrap);
  line("sub detach=%d empty=%d saved=%d installed=%d temporary=%d",
       result==ptr(w),!wrap[8],wrap[11]==old,
       GetWindowLongA(w,GWL_WNDPROC)==sub,one(2864,NULL,w)==ptr(temp));
  SetWindowLongA(w,GWL_WNDPROC,old);
  zero(818,wrap);
  zero(567,wrap);
  one(1651,wrap,w);
  result=zero(6320,wrap);
  sub=GetWindowLongA(w,GWL_WNDPROC);
  line("plain unsub=%d empty=%d saved empty=%d old=%d null=%d temp=%d",
       result==ptr(w),!wrap[8],!wrap[11],sub==old,!sub,
       one(2864,NULL,w)==ptr(temp));
  SetWindowLongA(w,GWL_WNDPROC,old);
  zero(818,wrap);
  DestroyWindow(w);
  DestroyWindow(other);
}
static DWORD __fastcall init(DWORD *self) {
  HWND w=make(), other=make();
  DWORD result, old=GetWindowLongA(w,GWL_WNDPROC), temp;
  zero(567,a);
  zero(567,b);
  result=one(1651,a,NULL);
  line("null=%u empty=%d detach=%u",result,!a[8],zero(2463,a));
  temp=one(2864,NULL,w);
  result=one(1651,a,w);
  line("attach=%u handle=%d permanent=%d original proc=%d no super=%d",
       result,a[8]==ptr(w),one(2864,NULL,w)==ptr(a),
       old==GetWindowLongA(w,GWL_WNDPROC),!a[11]);
  result=zero(2463,a);
  line("detach=%d empty=%d alive=%d temporary=%d",
       result==ptr(w),!a[8],!!IsWindow(w),one(2864,NULL,w)==temp);
  one(1651,a,w);
  result=one(1651,b,w);
  line("duplicate=%u both=%d newer=%d",result,
       a[8]==ptr(w) && b[8]==ptr(w),one(2864,NULL,w)==ptr(b));
  zero(2463,a);
  line("remove older temporary=%d newer retains=%d",
       one(2864,NULL,w)==temp,b[8]==ptr(w));
  zero(2463,b);
  one(1651,a,w);
  result=one(1651,a,other);
  line("second=%u handle=%d first lookup=%d second lookup=%d",result,
       a[8]==ptr(other),one(2864,NULL,w)==ptr(a),
       one(2864,NULL,other)==ptr(a));
  zero(2463,a);
  one(1651,a,w);
  result=one(1651,a,NULL);
  line("null again=%u retains=%d lookup=%d",result,
       a[8]==ptr(w),one(2864,NULL,w)==ptr(a));
  zero(2463,a);
  one(1651,a,w);
  zero(2463,a);
  DestroyWindow(w);
  DestroyWindow(other);
  w=make();
  other=make();
  temp=one(2864,NULL,w);
  one(1651,a,w);
  result=zero(2446,a);
  line("destroy=%u gone=%d empty=%d temporary=%d",result,
       !IsWindow(w),!a[8],one(2864,NULL,w)==temp);
  line("destroy retains=%d lookup=%d",a[8]==ptr(w),
       one(2864,NULL,w)==ptr(a));
  line("detach after destroy=%d",zero(2463,a)==ptr(w));
  result=one(1651,a,w);
  line("closed attach=%u handle=%d permanent=%d",result,
       a[8]==ptr(w),one(2864,NULL,w)==ptr(a));
  line("closed detach=%d",zero(2463,a)==ptr(w));
  w=make();
  temp=one(2864,NULL,w);
  result=zero(2463,(void *)temp);
  line("temporary detach=%d empty=%d alive=%d",result==ptr(w),
       !((DWORD *)temp)[8],!!IsWindow(w));
  result=one(2864,NULL,w);
  line("temporary same=%d restored=%d",result==temp,
       ((DWORD *)result)[8]==ptr(w));
  DestroyWindow(w);
  one(1651,b,other);
  zero(818,b);
  line("destructor gone=%d lookup removed=%d",!IsWindow(other),
       one(2864,NULL,other)!=ptr(b));
  zero(818,a);
  check_names();
  more();
  return FALSE;
}
void start(void) {
  DWORD i;
  char path[MAX_PATH];
  HMODULE exe = GetModuleHandleA(NULL);
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(6);
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc || !GetModuleFileNameA(mfc,path,MAX_PATH)) ExitProcess(1);
  line("loaded=%s",path);
  one(561,app,0);
  for (i=0;i<41;i++) av[i]=((DWORD *)app[0])[i];
  av[22]=ptr(init);
  app[0]=ptr(av);
  ((DWORD(WINAPI *)(HMODULE,DWORD,char *,DWORD))fn(1576))(exe,0,command,7);
  zero(815,app);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
