@echo off
rc /nologo /fo title.res "%~dp0title.rc" || exit /b 1
rc /nologo /d EMPTY_TITLE /fo blank.res "%~dp0title.rc" || exit /b 1
rc /nologo /d ACCENT_TITLE /fo accent.res "%~dp0title.rc" || exit /b 1
cl /nologo /Od /GS- /c "%~dp0prb.c" || exit /b 1
for %%a in (prb title blank accent) do (
  if %%a==prb (
    link /nologo prb.obj /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib version.lib /OUT:prb.exe || exit /b 1
  ) else (
    link /nologo prb.obj %%a.res /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib version.lib /OUT:%%a.exe || exit /b 1
  )
  python "%~dp0..\probe-kernel32-win98\subsys.py" %%a.exe || exit /b 1
)
