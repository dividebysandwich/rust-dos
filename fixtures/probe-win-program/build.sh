#!/bin/sh
# Builds GAME.EXE and WX.EXE with Open Watcom (WATCOM set, its tools on
# PATH).
cd "$(dirname "$0")" && export INCLUDE="$WATCOM/h;$WATCOM/h/win" &&
  wcl -q -ml -2 -bt=windows -l=windows -zW -fe=GAME.EXE game.c &&
  wcl -q -ml -2 -bt=windows -l=windows -zW -fe=WX.EXE wx.c
