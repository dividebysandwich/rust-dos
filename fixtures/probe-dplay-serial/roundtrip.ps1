param([string]$Emulator,[string]$Work,[string]$Relay,[string]$Probe,[ValidateSet('serial','tcp')][string]$Provider='serial')
$ErrorActionPreference='Stop'
$Emulator=(Resolve-Path -LiteralPath $Emulator).Path
$Relay=(Resolve-Path -LiteralPath $Relay).Path
$Probe=(Resolve-Path -LiteralPath $Probe).Path
if(Test-Path -LiteralPath $Work){throw 'Use a fresh work directory'}
$m=Get-CimInstance Win32_PerfFormattedData_PerfOS_Memory
if($m.AvailableMBytes -lt 3200 -or ($m.CommitLimit-$m.CommittedBytes) -lt 4GB){throw 'Capacity constrained'}
New-Item -ItemType Directory -Path $Work | Out-Null
$Work=(Resolve-Path -LiteralPath $Work).Path.Replace('\','/')
$udp=[Net.Sockets.UdpClient]::new([Net.IPEndPoint]::new([Net.IPAddress]::Loopback,0))
$port=$udp.Client.LocalEndPoint.Port
$udp.Dispose()
$startedIds=[Collections.Generic.List[int]]::new()
function New-Guest([string]$Role) {
    $dir="$Work/$Role"
    New-Item -ItemType Directory -Path $dir | Out-Null
    Copy-Item -LiteralPath $Probe "$dir/TEST.EXE"
    $argument=if($Provider -eq 'tcp'){"tcp-$Role"}else{$Role}
    @"
[emulator]
win32=true
win32_version=98se
memsize=32
cycles=30000

[network]
online=false

[serial]
serial1=nullmodem
serial2=off

[drives]
C=$dir

[autoexec]
CLS
LAN JOIN 127.0.0.1:$port /ROOM:directplay-serial
TEST.EXE $argument
"@ | Set-Content "$dir/guest.conf" -Encoding ascii
    $args=@('--config',"$dir/guest.conf",'--log',"$dir/guest.log",'--debug-server','127.0.0.1:0','--mute')
    Start-Process -FilePath $Emulator -ArgumentList $args -WindowStyle Hidden -RedirectStandardOutput "$dir/guest.out" -RedirectStandardError "$dir/guest.err" -PassThru
}
function Wait-Line([string]$File,[string]$Pattern,[int]$Seconds){
    $end=[datetime]::UtcNow.AddSeconds($Seconds)
    while([datetime]::UtcNow -lt $end){
        if($env:RUST_DOS_QUIET_FLAG -and (Test-Path -LiteralPath $env:RUST_DOS_QUIET_FLAG)){return $false}
        if((Test-Path -LiteralPath $File) -and (Select-String -Path $File -Pattern $Pattern)){return $true}
        Start-Sleep -Milliseconds 250
    }
    return $false
}
try {
    $env:SDL_VIDEODRIVER='dummy'
    $relay=Start-Process -FilePath $Relay -ArgumentList @('--bind','127.0.0.1','--port',"$port") -WindowStyle Hidden -RedirectStandardOutput "$Work/relay.out" -RedirectStandardError "$Work/relay.err" -PassThru
    $startedIds.Add($relay.Id)
    Start-Sleep -Milliseconds 700
    if($relay.HasExited){throw 'Loopback relay failed to start'}
    $startedIds.Add((New-Guest host).Id)
    if(-not (Wait-Line "$Work/host/SERIAL.TXT" '^(open=00000000|done=0)$' 30)){throw 'Host did not report DirectPlay result'}
    if(Select-String -Path "$Work/host/SERIAL.TXT" -Pattern '^done=0$'){Get-Content "$Work/host/SERIAL.TXT";exit 1}
    $startedIds.Add((New-Guest join).Id)
    $hostDone=Wait-Line "$Work/host/SERIAL.TXT" '^done=[01]$' 35
    $joinDone=Wait-Line "$Work/join/SERIAL.TXT" '^done=[01]$' 15
    Get-Content "$Work/host/SERIAL.TXT","$Work/join/SERIAL.TXT"
    if(-not $hostDone -or -not $joinDone -or -not (Select-String -Path "$Work/host/SERIAL.TXT" -Pattern '^done=1$') -or -not (Select-String -Path "$Work/join/SERIAL.TXT" -Pattern '^done=1$')){exit 1}
}finally{
    foreach($startedId in $startedIds){Stop-Process -Id $startedId -ErrorAction SilentlyContinue}
}
