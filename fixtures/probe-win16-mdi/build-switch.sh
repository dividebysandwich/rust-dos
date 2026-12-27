#!/bin/sh
set -eu
cd "$(dirname "$0")"
wcl -bt=windows -l=windows -zW mdisw.c
wcl -bt=windows -l=windows -zW -dPROBE_DESTROY '-fe=mdidel.exe' mdisw.c
