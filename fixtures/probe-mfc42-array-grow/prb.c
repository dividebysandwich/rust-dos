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
    if (ord==5859) names_found++;
  }
  line("names for 5859=%u",names_found);
}
static DWORD invoke(DWORD proc, DWORD *obj) {
  DWORD result, saved, after;
  __asm {
    mov saved, esp
    mov ecx, obj
    call proc
    mov result, eax
    mov after, esp
    mov esp, saved
  }
  if (saved!=after) line("unbalanced");
  return result;
}
static DWORD array[5], item[3][5], expected[160], table, changes;

static void assign(int index, DWORD *element) {
  DWORD proc=fn(5859), saved, after, prev=array[1], i, errors=0;
  DWORD old=array[2], *data;
  __asm {
    mov saved,esp
    push element
    push index
    lea ecx,array
    call proc
    mov after,esp
    mov esp,saved
  }
  if (saved!=after || array[2]>160 || !array[1]) ExitProcess(3);
  data=(DWORD *)array[1];
  expected[index]=(DWORD)element;
  if (array[0]!=table) changes++;
  for (i=0;i<3;i++) {
    DWORD *p=item[i];
    if (p[0]!=table || p[1] || p[2] || p[3] || p[4]) changes++;
  }
  for (i=0;i<array[2];i++) if (data[i]!=expected[i]) errors++;
  line("index=%d old=%u size=%u capacity=%u step=%u same=%d errors=%u",
       index,old,array[2],array[3],array[4],prev==array[1],errors);
}

static void resize(int count, int grow) {
  DWORD proc=fn(6141), i;
  __asm {
    push grow
    push count
    lea ecx,array
    call proc
  }
  if (array[2]!=count) ExitProcess(4);
  for (i=count;i<160;i++) expected[i]=0;
}

void start(void) {
  char path[MAX_PATH];
  int i;
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc || !fn(414) || !fn(713) || !fn(6141) || !fn(5859)) ExitProcess(1);
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(2);
  if (!GetModuleFileNameA(mfc,path,MAX_PATH)) ExitProcess(5);
  line("%s",path);
  check_names();
  for (i=0;i<3;i++) invoke(fn(414),item[i]);
  invoke(fn(414),array);
  table=array[0];
  assign(0,item[0]);
  assign(1,item[1]);
  assign(2,item[2]);
  assign(1,item[0]);
  assign(1,NULL);
  assign(4,item[1]);
  resize(1,-1);
  assign(4,item[2]);
  assign(6,item[1]);
  assign(25,item[2]);
  resize(0,7);
  assign(3,item[0]);
  assign(4,item[1]);
  assign(15,NULL);
  assign(15,item[2]);
  resize(0,0);
  assign(79,item[0]);
  assign(80,item[1]);
  resize(0,0);
  resize(100,0);
  assign(0,item[0]);
  assign(1,item[1]);
  assign(2,item[2]);
  assign(99,item[0]);
  resize(3,-1);
  assign(100,item[2]);
  line("array table or element field changes=%u",changes);
  invoke(fn(713),array);
  for (i=0;i<3;i++) invoke(fn(713),item[i]);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
