@echo off
cl /nologo /c /Od /GS- "%~dp0prb.c" || exit /b 1
cl /nologo /c /Od /GS- "%~dp0..\probe-mfc42-dynlink\res.c" || exit /b 1
for %%a in (APP ONE TWO SYS DATA SYSB) do (
  rc.exe /nologo /d %%a /fo %%a.res "%~dp0test.rc" || exit /b 1
)
link /nologo /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /SAFESEH:NO prb.obj app.res kernel32.lib user32.lib /OUT:prb.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" prb.exe || exit /b 1
for %%a in (ONE TWO SYS DATA SYSB) do (
  link /nologo /NODEFAULTLIB /ENTRY:entry /DLL /SUBSYSTEM:WINDOWS /SAFESEH:NO res.obj %%a.res kernel32.lib user32.lib /OUT:%%a.dll || exit /b 1
  python "%~dp0..\probe-kernel32-win98\subsys.py" %%a.dll || exit /b 1
)
