#!/bin/sh
# Builds EM16.EXE with Open Watcom: WATCOM is its folder, with wcl,
# wasm and wlink on PATH.
set -e
cd "$(dirname "$0")"
wasm -q -fpi87 -fo=fp.obj fp.asm
wcl -q -bt=windows -l=windows -zW -ms -fe=em16.exe em.c fp.obj
