/* What KERNEL32 converts to and from UTF-8 (65001) and UTF-7 (65000), and
   what the other code page functions say of the two. Writes
   C:\PRB\UTF8.TXT and ends. */
#include <windows.h>

static HANDLE out;
static char line[4096];
static int at;

static void text(const char *s) {
    while (*s) line[at++] = *s++;
}

static void hex(unsigned v, int digits) {
    while (digits--) line[at++] = "0123456789ABCDEF"[(v >> (4 * digits)) & 15];
}

static void number(int v) {
    char b[16];
    wsprintfA(b, "%d", v);
    text(b);
}

static void flush(void) {
    DWORD n;
    text("\r\n");
    WriteFile(out, line, at, &n, NULL);
    at = 0;
}

static void result(int r) {
    DWORD e = GetLastError();
    text(" = ");
    number(r);
    if (e != 77) {
        text(" error ");
        number(e);
    }
}

/* The units a line shows of a buffer: one past what the call can have
   written, to show that the next is untouched. */
static int shown(int size, int r) {
    if (size <= 0) return 0;
    return (size > 24 ? r : size) + 1;
}

/* The source in hex, its length, the flags and the buffer's size, then the
   result, the last error if the call set it, and the buffer, which held
   AAh bytes. */
static void wide(unsigned page, unsigned flags, const char *from, int len, int size) {
    WCHAR b[64];
    int i, r;
    int n = len < 0 ? lstrlenA(from) + 1 : len;
    FillMemory(b, sizeof b, 0xAA);
    text("M2W ");
    number(page);
    text(" f");
    hex(flags, 3);
    text(" [");
    for (i = 0; i < n; i++) hex((unsigned char)from[i], 2);
    text("] len ");
    number(len);
    text(" size ");
    number(size);
    SetLastError(77);
    r = MultiByteToWideChar(page, flags, from, len, size ? b : NULL, size);
    result(r);
    for (i = 0; i < shown(size, r); i++) {
        text(i ? " " : " -> ");
        hex(b[i], 4);
    }
    flush();
}

static void bytes(unsigned page, unsigned flags, const WCHAR *from, int len, int size,
                  const char *def, BOOL *used) {
    unsigned char b[128];
    int i, r;
    int n = len < 0 ? lstrlenW(from) + 1 : len;
    FillMemory(b, sizeof b, 0xAA);
    text("W2M ");
    number(page);
    text(" f");
    hex(flags, 3);
    text(" [");
    for (i = 0; i < n; i++) {
        if (i) text(" ");
        hex(from[i], 4);
    }
    text("] len ");
    number(len);
    text(" size ");
    number(size);
    if (def) text(" default");
    if (used) *used = 0x5555;
    SetLastError(77);
    r = WideCharToMultiByte(page, flags, from, len, size ? (char *)b : NULL, size, def, used);
    result(r);
    if (used) {
        text(" used ");
        hex(*used, 4);
    }
    for (i = 0; i < shown(size, r); i++) {
        text(i ? " " : " -> ");
        hex(b[i], 2);
    }
    flush();
}

static const char *const u8[] = {
    "A", "Az~\x7F", "\xC2\x80", "\xC3\xA9", "\xDF\xBF", "\xE0\xA0\x80", "\xE2\x82\xAC",
    "\xEF\xBB\xBF" "a", "\xEF\xBF\xBD", "\xEF\xBF\xBF", "\xF0\x90\x80\x80", "\xF0\x9F\x98\x80",
    "\xF4\x8F\xBF\xBF",
    /* not well formed */
    "\x80", "a\x80z", "a\xBFz", "\x80\x80\x80", "\xC3", "a\xC3", "\xC3z", "a\xC3zb",
    "\xC3\xC3\xA9", "\xE2\x82", "\xE2\x82z", "\xE2z", "\xE2", "\xE2zz", "\xE2\x82\xC3\xA9",
    "\xF0\x9F\x98", "\xF0\x9F\x98z", "\xF0\x9Fz", "\xF0z", "\xF0zzz", "\xF0", "\xC0\x80",
    "\xC1\xBF", "\xC0\xAF", "\xE0\x80\x80", "\xE0\x9F\xBF", "\xF0\x80\x80\x80",
    "\xF0\x8F\xBF\xBF", "\xED\xA0\x80", "\xED\xB0\x80", "\xED\xA0\xBD\xED\xB8\x80",
    "\xF4\x90\x80\x80", "\xF5\x80\x80\x80", "\xF7\xBF\xBF\xBF", "\xF8\x88\x80\x80\x80",
    "\xFC\x84\x80\x80\x80\x80", "\xFE", "\xFF", "a\xFFz", "a\xF8z",
};

static const char *const u7[] = {
    "A", "Hi Mom", "A+AGE-B", "A+AOk-B", "A+AOkB", "+AOk", "+AOk.", "+AOk-", "+-", "a+-b",
    "+IKw-", "+2D3eAA-", "+", "a+", "+A-", "+AO-", "+AOl-", "+ -", "~", "\\", "a~b", "\x80",
    "a\xE9z", "+AOkA6Q-", "+AOkA6QDq-", "+AGEAYg", "!\"#$%&*;<=>@[]^_`{|}", "+AOk-+AOk-",
    "+AOk--", "+AOk\xE9", "+AOk~",
    "+AOk\xE9" "AOk-", "+AOk\xE9" "b", "+\xE9" "b", "a+AOk\x80-b", "+AOk ", "+~", "+A+/-",
};

#define W(...) {__VA_ARGS__, 0}
static const WCHAR units[][9] = {
    W('A'), W('A', 'z', '~', 0x7F), W(0x80), W(0xE9), W(0x7FF), W(0x800), W(0x20AC),
    W(0xFEFF, 'a'), W(0xFFFD), W(0xFFFF), W(0xD800, 0xDC00), W(0xD83D, 0xDE00),
    W(0xDBFF, 0xDFFF), W('a', 0xE9, 'b'), W(0xD83D), W(0xDE00), W(0xD83D, 'a'), W('a', 0xD83D),
    W(0xDE00, 0xD83D), W(0xD83D, 0xD83D, 0xDE00), W('+'), W('a', '+', 'b'), W(0xE9, '-'),
    W(0xE9, 'a'), W(0xE9, ' '), W(0xE9, 0x3A9), W(0xE9, 0x3A9, 0x3B1), W('~'), W('\\'),
    W('!', '"', '#', '$', '%', '&', '*'), W(';', '<', '=', '>', '@', '[', ']'),
    W('^', '_', '`', '{', '|', '}'), W('\t', '\r', '\n', 1), W('\'', '(', ')', ',', '-', '.', '/'),
    W(':', '?', ' ', '0', '9'), W(0xE9, '+'), W(0xE9, '/'), W(0xE9, '!'), W(0xE9, '.'),
};
static const WCHAR composite[] = W('e', 0x301);
static const WCHAR mixed[] = W('a', 0xE9, 0x20AC, 0xD83D, 0xDE00);

#define COUNT(a) (sizeof(a) / sizeof *(a))

static void page_info(unsigned page) {
    CPINFO info;
    unsigned i;
    text("IsValidCodePage ");
    number(page);
    SetLastError(77);
    result(IsValidCodePage(page));
    flush();
    FillMemory(&info, sizeof info, 0xAA);
    text("GetCPInfo ");
    number(page);
    SetLastError(77);
    result(GetCPInfo(page, &info));
    text(" -> ");
    for (i = 0; i < sizeof info; i++) hex(((unsigned char *)&info)[i], 2);
    flush();
    text("IsDBCSLeadByteEx ");
    number(page);
    SetLastError(77);
    result(IsDBCSLeadByteEx(page, 0xC3));
    flush();
}

static void probe(unsigned page) {
    static const unsigned m2w[] = {0, 1, 2, 3, 4, 8, 9, 0x10};
    static const unsigned w2m[] = {0, 0x10, 0x20, 0x40, 0x200, 0x220, 0x400, 0x80};
    int seven = page == 65000;
    const char *const *list = seven ? u7 : u8;
    const char *s = seven ? "a+AOkgrNg93gA-" : "a\xC3\xA9\xE2\x82\xAC\xF0\x9F\x98\x80";
    unsigned i;
    int k;
    BOOL used;
    page_info(page);
    for (i = 0; i < (seven ? COUNT(u7) : COUNT(u8)); i++)
        wide(page, 0, list[i], lstrlenA(list[i]), 32);
    for (i = 0; i < COUNT(m2w); i++) {
        wide(page, m2w[i], s, -1, 32);
        wide(page, m2w[i], seven ? "a\x80" "b" : "a\xC3" "b", -1, 32);
    }
    wide(page, 0, s, -1, 0);
    for (k = 1; k < 8; k++) wide(page, 0, s, -1, k);
    wide(page, 0, s, 0, 32);
    wide(page, 0, "a\0b", 3, 32);
    wide(page, 0, s, -2, 32);
    wide(page, 0, s, -1, -1);
    for (i = 0; i < COUNT(units); i++)
        bytes(page, 0, units[i], lstrlenW(units[i]), 64, NULL, NULL);
    for (i = 0; i < COUNT(w2m); i++) bytes(page, w2m[i], mixed, -1, 64, NULL, NULL);
    bytes(page, 0x200, composite, 2, 64, NULL, NULL);
    bytes(page, 0, mixed, -1, 64, "?", NULL);
    bytes(page, 0, mixed, -1, 64, NULL, &used);
    bytes(page, 0, mixed, -1, 64, "?", &used);
    bytes(page, 0, mixed, -1, 0, NULL, NULL);
    for (k = 1; k < 20; k++) bytes(page, 0, mixed, -1, k, NULL, NULL);
    bytes(page, 0, mixed, 0, 64, NULL, NULL);
    bytes(page, 0, L"a\0b", 3, 64, NULL, NULL);
    bytes(page, 0, mixed, -1, -1, NULL, NULL);
}

#define SAY(what, call) (text(what), SetLastError(77), result(call), flush())

/* Small buffers and sequences that end early, or that hold a byte which
   gives no character. */
static void small(void) {
    static const char *const list[] = {
        "a", "a\xC3", "a\x80", "a\xC3\xA9", "a\xE2\x82", "a\xC3z", "a\xC3\xC3\xA9", "a\xFF", "\xC3\xC3", "\xC3\xC3\xA9z",
        "\xE2\x82\xC3\xA9\xC3\xA9", "\xC3\xC3\xC3\xA9\xC3\xA9",
    };
    static const char *const list7[] = {"a+", "a+-", "a+AOk", "a+AOk-", "a+AOl-", "a+A", "a\x80"};
    static const WCHAR plus[] = W('a', '+', 'b'), shut[] = W(0xE9, 'a'), full[] = W(0xE9, 0x3A9, 0x3B1, 'a');
    static const WCHAR all[] = W(0xE9, 0x3A9, 0x3B1);
    unsigned i;
    int k;
    for (i = 0; i < COUNT(list); i++)
        for (k = 0; k < 4; k++) wide(65001, 0, list[i], lstrlenA(list[i]), k);
    for (i = 0; i < COUNT(list7); i++)
        for (k = 0; k < 3; k++) wide(65000, 0, list7[i], lstrlenA(list7[i]), k);
    for (k = 1; k < 5; k++) bytes(65000, 0, plus, 3, k, NULL, NULL);
    for (k = 1; k < 7; k++) bytes(65000, 0, shut, 2, k, NULL, NULL);
    for (k = 8; k < 12; k++) bytes(65000, 0, full, 4, k, NULL, NULL);
    for (k = 8; k < 11; k++) bytes(65000, 0, all, 3, k, NULL, NULL);
}

static int listed;
static BOOL CALLBACK found(LPSTR number_text) {
    if (!lstrcmpA(number_text, "65000")) listed |= 1;
    if (!lstrcmpA(number_text, "65001")) listed |= 2;
    if (!lstrcmpA(number_text, "1252")) listed |= 4;
    return TRUE;
}

int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
    BOOL (WINAPI *enumerate)(CODEPAGE_ENUMPROCA, DWORD) =
        (void *)GetProcAddress(GetModuleHandleA("KERNEL32.DLL"), "EnumSystemCodePagesA");
    out = CreateFileA("C:\\PRB\\UTF8.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS,
                      FILE_ATTRIBUTE_NORMAL, NULL);
    probe(65001);
    probe(65000);
    /* Which error comes first. */
    SAY("M2W no source", MultiByteToWideChar(65001, 0, NULL, 1, NULL, 0));
    SAY("M2W no source, bad flag", MultiByteToWideChar(65001, 0x10, NULL, 1, NULL, 0));
    SAY("M2W no buffer for a size", MultiByteToWideChar(65001, 0, "a", 1, NULL, 4));
    SAY("W2M no source", WideCharToMultiByte(65001, 0, NULL, 1, NULL, 0, NULL, NULL));
    SAY("W2M no source, default", WideCharToMultiByte(65001, 0, NULL, 1, NULL, 0, "?", NULL));
    SAY("W2M no buffer for a size", WideCharToMultiByte(65001, 0, L"a", 1, NULL, 4, NULL, NULL));
    SAY("W2M flag and default", WideCharToMultiByte(65001, 0x200, L"a", 1, NULL, 0, "?", NULL));
    SAY("M2W 65002", MultiByteToWideChar(65002, 0, "a", 1, NULL, 0));
    SAY("M2W 65002, no source", MultiByteToWideChar(65002, 0, NULL, 1, NULL, 0));
    SAY("M2W 1252 no source, bad flag", MultiByteToWideChar(1252, 0x10, NULL, 1, NULL, 0));
    SAY("M2W 1252 bad flag", MultiByteToWideChar(1252, 0x10, "a", 1, NULL, 0));
    SAY("W2M 1252 no source, bad flag", WideCharToMultiByte(1252, 0x80, NULL, 1, NULL, 0, NULL, NULL));
    SAY("W2M 1252 bad flag", WideCharToMultiByte(1252, 0x80, L"a", 1, NULL, 0, NULL, NULL));
    page_info(1252);
    small();
    for (at = 1; enumerate && at < 3; at++) {
        int flags = at;
        at = 0;
        listed = 0;
        enumerate(found, flags);
        text(flags == 1 ? "EnumSystemCodePages, installed:" : "EnumSystemCodePages, supported:");
        if (listed & 4) text(" 1252");
        if (listed & 1) text(" 65000");
        if (listed & 2) text(" 65001");
        flush();
        at = flags;
    }
    at = 0;
    text("done");
    flush();
    CloseHandle(out);
    return 0;
}
