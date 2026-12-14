/* Standard and extended dialog templates in a Win32 program. */
#include <windows.h>
static HANDLE out;
static char buf[400];
static void line(int n) {
    DWORD written;
    WriteFile(out, buf, n, &written, NULL);
}
static BOOL CALLBACK dialog(HWND w, UINT msg, WPARAM wp, LPARAM lp) {
    return FALSE;
}
#pragma pack(push, 2)
static struct {
    DLGTEMPLATE header;
    WORD menu, cls, title, size;
    WCHAR face[5];
} spec = {{WS_POPUP|WS_CAPTION|DS_SETFONT,0,0,10,10,227,174},
          0,0,0,8,L"Helv"};
static struct {
    WORD ver,mark;
    DWORD help,ex,style;
    WORD count,x,y,w,h,menu,cls,title,size,weight;
    BYTE italic,charset;
    WCHAR face[5];
} ext = {1,65535,0,0,WS_POPUP|WS_CAPTION|DS_SETFONT,0,10,10,227,174,
         0,0,0,8,300,0,1,L"Helv"};
#pragma pack(pop)
static void measure(const char *label,const void *spec) {
    HWND dlg;
    HFONT font;
    LOGFONTA lf;
    RECT r;
    dlg=CreateDialogIndirectParamA(GetModuleHandleA(NULL),spec,0,dialog,0);
    SetRect(&r,0,0,158,25);
    MapDialogRect(dlg,&r);
    font=(HFONT)SendMessageA(dlg,WM_GETFONT,0,0);
    if(GetObjectA(font,sizeof(lf),&lf))
        line(wsprintfA(buf,"%s mapped=%dx%d lf=%d,%d,%u,%u,%u,%u,%u,%u\r\n",
                   label,r.right,r.bottom,lf.lfHeight,lf.lfWeight,
                   lf.lfCharSet,lf.lfOutPrecision,lf.lfClipPrecision,
                   lf.lfQuality,lf.lfPitchAndFamily,lf.lfItalic));
    else line(wsprintfA(buf,"%s failed\r\n",label));
    if (dlg) DestroyWindow(dlg);
}
void start(void) {
    out=CreateFileA("C:\\TYPE\\RESULT.TXT",GENERIC_WRITE,0,0,CREATE_ALWAYS,0,0);
    measure("standard",&spec);
    measure("extended",&ext);
    ext.weight=0;
    measure("extended default",&ext);
    line(wsprintfA(buf,"done\r\n"));
    CloseHandle(out);
    ExitProcess(0);
}
