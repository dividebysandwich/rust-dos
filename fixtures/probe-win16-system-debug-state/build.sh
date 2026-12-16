#!/bin/sh
set -eu
cd "$(dirname "$0")"
wcl -bt=windows -l=windows -zW dbg231.c
