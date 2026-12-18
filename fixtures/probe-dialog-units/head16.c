/* Dialog units and a heading in a child window on Windows 98 SE. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

#pragma pack(push,1)
static struct {
    DWORD style;
    BYTE count;
    WORD x,y,w,h;
    BYTE menu,cls,caption;
    WORD size;
    char font[32];
} spec = {WS_POPUP|WS_CAPTION|DS_SETFONT,1,10,10,227,174,
          0,0,0,8,"Helv"};
static struct {
    WORD x,y,w,h,id;
    DWORD style;
    BYTE cls,text,extra;
} item = {65,5,158,25,9,WS_CHILD|WS_VISIBLE,0x82,0,0};
#pragma pack(pop)
static LOGFONT heading={-24,0,0,0,700,255,0,0,0,3,2,1,18,"Times New Roman"};
static FILE *out;
static char letters[]="ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
static char phrase[]="Choose a test folder here.";

BOOL FAR PASCAL __export dialog(HWND dlg,UINT msg,WPARAM wp,LPARAM lp)
{
    HWND w;
    HDC dc;
    RECT r,b;
    TEXTMETRIC m;
    HFONT f,old;
    LOGFONT lf;
    DWORD extent;
    char name[64];
    int h;
    if(msg!=WM_INITDIALOG) return FALSE;
    w=GetDlgItem(dlg,9);
    GetClientRect(w,&r);
    SetRect(&b,0,0,4,8);
    MapDialogRect(dlg,&b);
    dc=GetDC(w);
    f=(HFONT)SendMessage(dlg,WM_GETFONT,0,0);
    GetObject(f,sizeof(lf),&lf);
    old=SelectObject(dc,f);
    GetTextMetrics(dc,&m);
    GetTextFace(dc,sizeof(name),name);
    extent=GetTextExtent(dc,letters,52);
    fprintf(out,"%s %u units=%dx%d child=%dx%d face=%s lf=%d,%d,%u,%u,%u,%u,%u,%u avg=%d letters=%ux%u\n",
            spec.font,spec.size,b.right,b.bottom,r.right,r.bottom,name,
            lf.lfHeight,lf.lfWeight,lf.lfCharSet,lf.lfOutPrecision,
            lf.lfClipPrecision,lf.lfQuality,lf.lfPitchAndFamily,lf.lfItalic,
            m.tmAveCharWidth,
            LOWORD(extent),HIWORD(extent));
    if(spec.size==8 && !strcmp(spec.font,"Helv")) {
        f=CreateFontIndirect(&heading);
        SelectObject(dc,f);
        extent=GetTextExtent(dc,phrase,strlen(phrase));
        h=DrawText(dc,phrase,-1,&r,0x150);
        fprintf(out,"heading extent=%ux%u draw=%d\n",LOWORD(extent),HIWORD(extent),h);
        SelectObject(dc,old);
        DeleteObject(f);
    } else {
        SelectObject(dc,old);
    }
    ReleaseDC(w,dc);
    EndDialog(dlg,1);
    return TRUE;
}

int PASCAL WinMain(HINSTANCE inst,HINSTANCE prev,LPSTR cmd,int show)
{
    static char *names[]={"Helv","MS Sans Serif","Arial","Times New Roman",
                          "Courier New","System"};
    static int sizes[]={8,12};
    HGLOBAL data=GlobalAlloc(GMEM_MOVEABLE,sizeof(spec)+sizeof(item));
    DLGPROC proc=(DLGPROC)MakeProcInstance((FARPROC)dialog,inst);
    unsigned i,j;
    out=fopen("C:\\TYPE\\RESULT.TXT","wt");
    for(i=0;i<sizeof(names)/sizeof(names[0]);i++) {
        for(j=0;j<sizeof(sizes)/sizeof(sizes[0]);j++) {
            char FAR *p=GlobalLock(data);
            int n;
            spec.size=sizes[j];
            strcpy(spec.font,names[i]);
            n=sizeof(spec)-sizeof(spec.font)+strlen(spec.font)+1;
            _fmemcpy(p,&spec,n);
            _fmemcpy(p+n,&item,sizeof(item));
            GlobalUnlock(data);
            if(DialogBoxIndirect(inst,data,0,proc)!=1) fprintf(out,"failed\n");
        }
    }
    fprintf(out,"done\n");
    fclose(out);
    FreeProcInstance((FARPROC)proc);
    GlobalFree(data);
    return 0;
}
