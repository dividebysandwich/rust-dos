@echo off
rem Builds GDF.EXE in this folder, from an x86 developer command prompt
rem of Visual Studio 2019 (cl, lib, link, INCLUDE and LIB set). msvcrt.def
rem makes an import library of Windows 98's MSVCRT.DLL. The subsystem
rem version is set to 4.0, which Windows 98 needs, with the script of
rem probe-kernel32-win98. Python runs it.
lib /nologo /def:msvcrt.def /machine:x86 /out:msvcrt_windows.lib
cl /nologo /Od /GS- /Zl gdf.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib msvcrt_windows.lib /OUT:gdf.exe
python ..\probe-kernel32-win98\subsys.py gdf.exe
