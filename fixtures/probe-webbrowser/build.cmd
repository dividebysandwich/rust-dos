@echo off
rem Builds the WebBrowser control probes WBEV.EXE, WBCLICK.EXE, WBFAIL.EXE,
rem WBPROPS.EXE and WBJS.EXE in this folder, from an x86 developer command
rem prompt of Visual Studio 2019 (cl, link, INCLUDE and LIB set), without
rem the C runtime, and sets their subsystem version to 4.0, which Windows
rem 98 needs, with the script of probe-kernel32-win98. Python runs it.
for %%p in (wbev wbclick wbfail wbprops wbjs) do (
  cl /nologo /Od /GS- /W3 %%p.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib advapi32.lib ole32.lib oleaut32.lib uuid.lib /OUT:%%p.exe || exit /b 1
  python ..\probe-kernel32-win98\subsys.py %%p.exe || exit /b 1
)
