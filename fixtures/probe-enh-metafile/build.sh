#!/bin/sh
# Builds EMFPRB.EXE in this folder with MinGW-w64's i686 compiler,
# without the C library, for Windows 95 and 98 (OS and subsystem
# version 4.0). In WSL or Linux:
#   sh build.sh
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRB.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPLAY.EXE, the player of a folder of metafiles (README, "Skipper &
# Skito's own pages"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPLAY.EXE emfplay.c -lkernel32 -luser32 -lgdi32
# EMF16.EXE, the limits of 16 bits and a palette in the background:
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMF16.EXE emf16.c -lkernel32 -luser32 -lgdi32
# EMFPRBP.EXE, the printer's cases alone (README, "The printer"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DPRINTER_ONLY \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBP.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPRBD.EXE, the cases at the desktop's other depths alone:
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DDEPTH_ONLY \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBD.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPRBK.EXE, `kept_more` alone (README, "EMFPRBK.EXE"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DKEPT_ONLY \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBK.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPRBN.EXE, the cases the evidence passes found no probe for alone
# (README, "EMFPRBN.EXE"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DKEPT_NEW \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBN.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPRBN3.EXE, their follow-ups alone (README, "EMFPRBN.EXE"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DKEPT_NEW3 \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBN3.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPRBN5.EXE, what decides the first stretch (README, "EMFPRBN.EXE"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DKEPT_NEW5 \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBN5.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPRBN6.EXE, what makes a blit count and picks growing by one (README, "EMFPRBN.EXE"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DKEPT_NEW6 \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBN6.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPRBN7.EXE, more of what makes a blit count (README, "EMFPRBN.EXE"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DKEPT_NEW7 \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBN7.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPRBN8.EXE, a bitmap of the screen's format into a monochrome one growing by one (README, "EMFPRBN.EXE"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DKEPT_NEW8 \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBN8.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPRBN9.EXE, the same at other places (README, "EMFPRBN.EXE"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DKEPT_NEW9 \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBN9.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPRBN10.EXE, what blits give back (README, "EMFPRBN.EXE"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DKEPT_NEW10 \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBN10.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPRBN11.EXE, more of what blits give back (README, "EMFPRBN.EXE"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DKEPT_NEW11 \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBN11.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPRBN12.EXE, which sizes make StretchBlt give back rows (README, "EMFPRBN.EXE"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DKEPT_NEW12 \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBN12.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPRBN13.EXE, where StretchBlt's other values come from (README, "EMFPRBN.EXE"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DKEPT_NEW13 \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBN13.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPRBN14.EXE, StretchBlt's values within one pixel (README, "EMFPRBN.EXE"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DKEPT_NEW14 \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBN14.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPRBN15.EXE, what blits of no size give back (README, "EMFPRBN.EXE"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DKEPT_NEW15 \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBN15.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# DELE16.EXE, Win16 blits from deleted DCs (README, "DELE16.EXE"), with
# Open Watcom 2.0 where it is installed:
# EXTPEN.EXE, the type and size of every pen of Wine's pen test (README,
# "Handles"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EXTPEN.EXE extpen.c -lkernel32 -luser32 -lgdi32
# PRNCOL.EXE, what blits into a colour printer give back (README,
# "PRNCOL.EXE"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o PRNCOL.EXE prncol.c -lkernel32 -luser32 -lgdi32 -lwinspool
# PASS.EXE, the cases evidence pass 27 found unprobed (README,
# "PASS.EXE"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o PASS.EXE pass.c -lkernel32 -luser32 -lgdi32 -lwinspool
if command -v wcl >/dev/null; then
    wcl -q -bt=windows -l=windows -zW dele16.c
    # PEN16.EXE, Win16's pens (README, "Handles"):
    wcl -q -bt=windows -l=windows -zW pen16.c
    # ROWS16.EXE, what Win16's blits give back (README, "DELE16.EXE"):
    wcl -q -bt=windows -l=windows -zW rows16.c
    # WINGR16.EXE and WINGR32.EXE, what WinG's blits give back (README,
    # "DELE16.EXE"); WINGR32.EXE with Open Watcom's Win32 headers:
    wcl -q -bt=windows -l=windows -zW -fe=WINGR16.EXE wingrows.c
    INCLUDE="$WATCOM/h:$WATCOM/h/nt" wcl386 -q -bt=nt -l=nt_win -fe=WINGR32.EXE wingrows.c
    # SRCROWS.EXE and PRNROWS.EXE, what blits from windows and the screen
    # and into the printer give back, and whether those into the printer
    # draw (README, "DELE16.EXE"):
    INCLUDE="$WATCOM/h:$WATCOM/h/nt" wcl386 -q -bt=nt -l=nt_win -fe=SRCROWS.EXE srcrows.c
    INCLUDE="$WATCOM/h:$WATCOM/h/nt" wcl386 -q -bt=nt -l=nt_win -fe=PRNROWS.EXE prnrows.c
    # EDGE.EXE with PRN16.EXE, WRAP2.EXE, PRNWIN.EXE, MIRR.EXE and
    # ERRS.EXE, the cases the evidence pass found unprobed (README,
    # "DELE16.EXE"):
    wcl -q -bt=windows -l=windows -zW -fe=PRN16.EXE prn16.c
    # MORE.EXE, the cases evidence pass 26 found unprobed (README,
    # "DELE16.EXE"), and GALA.EXE, Galapagos' stretch and caption icon
    # (README, "GALA.EXE"):
    for p in edge wrap2 prnwin mirr errs more gala; do
        INCLUDE="$WATCOM/h:$WATCOM/h/nt" wcl386 -q -bt=nt -l=nt_win \
            -fe="$(echo $p | tr a-z A-Z).EXE" $p.c
    done
fi
