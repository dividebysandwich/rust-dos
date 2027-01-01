@echo off
set PRBVAR=box
CHC k6 0 0 /v /b /x C:\WS\Q.BAT K6
CHC k7 0 0 /v /new /x C:\WS\Q.BAT K7
CHC k8 0 0 /v /det /x C:\WS\Q.BAT K8
CHC k9 0 0 /v /2 /x C:\WS\QP.BAT K9
