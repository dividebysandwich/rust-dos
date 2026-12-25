/* More of which font a LOGFONT gets: italic ones of no name Windows has,
   Terminal's sizes and widths, wide Courier and Fixedsys, and the fonts of
   dialogs that name a face Windows has. See README.md. Built with faces.c
   beside it. Writes C:\PRB\FACES.TXT, whose last line is "done". */
#define WinMain faces_main
#include "faces.c"
#undef WinMain

static void row(const char *face, int italic, int weight, int charset, int pitch, const int *h, int n)
{
    int i;
    part("  \"%s\" italic %d weight %d set %d pitch %02X:", face, italic, weight, charset, pitch);
    for (i = 0; i < n; i++) {
        HFONT f = make(face, h[i], 0, weight, italic, charset, 0, pitch);
        HGDIOBJ old = SelectObject(dc, f);
        TEXTMETRICA t;
        char name[40] = "";
        GetTextMetricsA(dc, &t);
        GetTextFaceA(dc, sizeof name, name);
        part(" %d %s %ld/%ld/%ld/%ld/%d%s;", h[i], name, t.tmHeight, t.tmAscent, t.tmInternalLeading,
            t.tmAveCharWidth, t.tmCharSet, t.tmItalic ? "i" : "");
        SelectObject(dc, old);
        DeleteObject(f);
    }
    part("\r\n");
}

int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d)
{
    static const int h[] = {-8, -9, -11, -12, -13, -16, -18, -24, 0, 10, 12, 13, 16, 19, 20, 24};
    static const int pitches[] = {0, 1, 0x10, 0x20};
    static const int tall[] = {-48, -36, -32, -24, -22, -20, -18, -16, -14, -13, -12, -11, -10, -9, -8, -7, -6, -5,
        -4, 0, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 20, 22, 24, 28, 30, 32, 36, 40, 48};
    static const int terminal[][2] = {{12, 8}, {18, 10}, {6, 4}, {-12, 8}, {8, 6}, {16, 12}, {16, 8}, {12, 7},
        {8, 8}, {12, 4}, {12, 5}, {12, 6}, {8, 4}, {8, 12}, {16, 16}, {14, 8}, {24, 12}};
    static const int wide[][2] = {{16, 12}, {16, 13}, {16, 14}, {16, 17}, {16, 18}, {16, 26}, {16, 27}, {16, 45},
        {26, 8}, {26, 12}, {26, 16}, {26, 24}, {32, 9}, {32, 13}, {32, 18}, {32, 27}, {40, 12}, {40, 24}, {40, 36}, {40, 60}};
    static const char *names[] = {"Tahoma", "Verdana", "Lucida Console", "Helvetica", "Times", "Tms Rmn", "Helv",
        "Arial", "Times New Roman", "Courier New", "Courier", "MS Serif", "Fixedsys", "Terminal", "Wingdings", "Symbol",
        "Arial Bold", "No Such Font"};
    static const int sets[] = {0, 1, 204};
    int i, j, k;
    CreateDirectoryA("C:\\PRB", NULL);
    out = CreateFileA("C:\\PRB\\FACES.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    dc = CreateCompatibleDC(NULL);
    part("italic\r\n");
    for (i = 0; i < 2; i++)
        for (j = 0; j < 4; j++)
            for (k = 0; k < 2; k++)
                row("No Such Font", 1, i ? 700 : 400, k, pitches[j], h, COUNT(h));
    part("Terminal\r\n");
    for (i = 0; i < 3; i++)
        row("Terminal", 0, 400, i == 2 ? 255 : i, 1, tall, COUNT(tall));
    for (i = 0; i < COUNT(terminal); i++) {
        part("  %d by %d:", terminal[i][0], terminal[i][1]);
        got("Terminal", terminal[i][0], terminal[i][1], 400, 255, 0, 1);
        got("No Such Font", terminal[i][0], terminal[i][1], 400, 1, 0, 1);
        part("\r\n");
    }
    part("no name, fixed pitch, character set 0\r\n");
    row("", 0, 400, 0, 1, h, COUNT(h));
    row("Terminal", 0, 400, 0, 0x31, h, COUNT(h));
    part("Courier and Fixedsys, by width\r\n");
    for (i = 0; i < COUNT(wide); i++) {
        part("  %d by %d:", wide[i][0], wide[i][1]);
        got("Courier", wide[i][0], wide[i][1], 400, 0, 0, 0);
        got("Fixedsys", wide[i][0], wide[i][1], 400, 0, 0, 0);
        part("\r\n");
    }
    part("dialogs of 8 points\r\n");
    for (i = 0; i < COUNT(names); i++)
        for (j = 0; j < 3; j++)
            extended(names[i], 8, sets[j]);
    part("done\r\n");
    CloseHandle(out);
    return 0;
}
