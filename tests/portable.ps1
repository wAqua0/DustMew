param([int]$Files=4000)
$ErrorActionPreference='Stop'
if ((Get-Location).Path -ne (Split-Path $PSScriptRoot)) {throw 'Run from the RustMew project root'}
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class SlateTest {
    public delegate bool Callback(IntPtr h, IntPtr extra);
    [DllImport("user32.dll")] static extern bool EnumWindows(Callback callback,IntPtr extra);
    [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr h,out int pid);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h,StringBuilder s,int n);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h,int msg,IntPtr w,IntPtr l);
    [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h,int msg,IntPtr w,IntPtr l);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h,int id);
    [DllImport("user32.dll")] public static extern int GetMenuItemCount(IntPtr menu);
    [DllImport("user32.dll",CharSet=CharSet.Unicode,ExactSpelling=true)]
    public static extern int GetMenuStringW(IntPtr menu,uint item,StringBuilder text,int length,uint flags);
    [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="SendMessageW",ExactSpelling=true)]
    public static extern IntPtr SetText(IntPtr h,int msg,IntPtr w,string text);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h,IntPtr dc,uint flags);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h,out Rect rect);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int height,uint flags);
    public static bool MovePanel(IntPtr h,int x,int y){return SetWindowPos(h,IntPtr.Zero,x,y,0,0,1|4|16);}
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr dpi);
    [StructLayout(LayoutKind.Sequential)] public struct Rect{public int X,Y,R,B;}
    public static Rect Bounds(IntPtr h){ Rect r;GetWindowRect(h,out r);return r; }
    public static IntPtr Find(int owner,string prefix){
        IntPtr found=IntPtr.Zero;
        EnumWindows((h,k)=>{int pid;GetWindowThreadProcessId(h,out pid);if(pid==owner){
        var s=new StringBuilder(160);GetClassName(h,s,160);if(s.ToString().StartsWith(prefix)){found=h;return false;}}
        return true;},IntPtr.Zero);return found;
    }
}
"@
[void][SlateTest]::SetThreadDpiAwarenessContext(-4)
$root=(New-Item -ItemType Directory -Path ("tmp\portable-"+[guid]::NewGuid().ToString('N').Substring(0,6))).FullName
$dir=(New-Item -ItemType Directory -Path "$root\Only").FullName
$data=(New-Item -ItemType Directory -Path "$root\Data").FullName
Write-Output $root
function Add-FixtureFile([string]$name,[long]$bytes){
    $file=Join-Path $data $name
    [void][IO.Directory]::CreateDirectory((Split-Path $file))
    $stream=[IO.File]::Create($file)
    try{$stream.SetLength($bytes)}finally{$stream.Dispose()}
}
Add-FixtureFile '.slate-fixture' 0
Add-FixtureFile 'Local\Temp\recent.tmp' 32638138
Add-FixtureFile 'Local\CrashDumps\a.dmp' 117553125
Add-FixtureFile 'Local\D3DSCache\fx.bin' 25496497
Add-FixtureFile 'Roaming\Code\CachedExtensionVSIXs\publisher.package-1.0.0.vsix' 126357843
Add-FixtureFile '.gradle\caches\8.0\generated-gradle-jars\a.jar' 481283322
foreach($name in 'Google\Chrome','Microsoft\Edge'){
    $profile="Local\$name\User Data\Default"
    Add-FixtureFile "$profile\Preferences" 2
    Add-FixtureFile "$profile\Cache\Cache_Data\data_0" $(if($name -eq 'Google\Chrome'){240MB}else{80MB})
    Add-FixtureFile "$profile\Code Cache\js\0123456789abcdef_0" 31MB
    Add-FixtureFile "$profile\GPUCache\data_0" 4MB
}
Add-FixtureFile 'Portable\Cache\sample.tmp' 20480
Add-FixtureFile 'Portable\Cache\other.pdf' 26
Add-FixtureFile 'Portable\Outside\keep.tmp' 50
foreach($name in 'Atlas','Breeze','Canvas','Delta','Echo'){
    Add-FixtureFile "Local\$name\logs\sample.log" 1024
}
Add-FixtureFile 'Roaming\Luna\logs\trace.log.old' 8192
Add-FixtureFile 'Local\Breeze\logs\session.log.1' 4096
Copy-Item "$env:SystemRoot\System32\where.exe" "$data\Portable\Atlas.exe"
@(
    @{name='Atlas';id='atlas';exe="$data\Portable\Atlas.exe";icon='C:\Program Files\Git\git-bash.exe'},
    @{name='Google Chrome';id='chrome';icon='C:\Program Files\Google\Chrome\Application\chrome.exe'},
    @{name='Microsoft Edge';id='edge';icon='C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'},
    @{name='Visual Studio Code';id='vscode';icon="$HOME\AppData\Local\Programs\Microsoft VS Code\Code.exe"}
) | ConvertTo-Json | Set-Content "$data\apps.json" -Encoding utf8NoBOM
[void][IO.Directory]::CreateDirectory("$data\Local\Slate")
$config="$data\Local\Slate\settings.json"
@{selected=@('system.temp','vscode.vsix');notify=$true;confirm=$true} | ConvertTo-Json | Set-Content $config -Encoding utf8NoBOM
for($i=0;$i -lt $Files;$i++){Add-FixtureFile "Local\Temp\$i.tmp" 4096}
$exe="$dir\RustMew.exe"
Copy-Item 'dist\RustMew.exe' $exe
function Start-SlateTest {
    if(@(Get-ChildItem -Force $dir).Count -ne 1){throw 'Not a single-file launch'}
    Start-Process -FilePath $exe -ArgumentList ('--fixture "'+$data+'"') -WorkingDirectory $dir -WindowStyle Hidden -PassThru
}
function Wait-EventLog([string]$match){
    for($i=0;$i -lt 240;$i++){
        if((Test-Path $log) -and (Select-String -Path $log -Pattern $match -Quiet)){return}
        Start-Sleep -Milliseconds 50
    }
    throw "Timeout waiting for $match"
}
function Send-Slate([int]$msg,[int]$w,[int]$l){
    if(![SlateTest]::PostMessageW($hwnd,$msg,$w,$l)){throw 'Window closed'}
    # Allow for rendering both frames before the 140 ms page transition starts.
    Start-Sleep -Milliseconds 230
}
function Get-PanelPoint([int]$x,[int]$y){
    $bounds=[SlateTest]::Bounds($hwnd)
    $scale=($bounds.R-$bounds.X)/400
    return [int]($y*$scale)*65536+[int]($x*$scale)
}
function Invoke-Click([int]$x,[int]$y){Send-Slate 514 0 (Get-PanelPoint $x $y)}
function Assert-AnchoredClick([int]$x,[int]$y){
    $start=[SlateTest]::Bounds($hwnd)
    if(![SlateTest]::PostMessageW($hwnd,514,0,(Get-PanelPoint $x $y))){throw 'Window closed'}
    $clock=[Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 8
        $frame=[SlateTest]::Bounds($hwnd)
        if($frame.X -ne $start.X -or $frame.R -ne $start.R -or $frame.B -ne $start.B){
            throw "Panel moved during click ($x,$y): left $($start.X) to $($frame.X), bottom $($start.B) to $($frame.B)"
        }
    } while($clock.ElapsedMilliseconds -lt 300)
}
function Assert-NoRowTooltip([int]$x,[int]$y){
    $tip=[SlateTest]::Find($proc.Id,'tooltips_class32')
    if(!$tip){throw 'Missing panel tooltip control'}
    Send-Slate 512 0 (Get-PanelPoint $x $y)
    if([SlateTest]::SendMessageW($tip,1037,0,0) -ne [IntPtr]::Zero){throw "Row tooltip registered at $x,$y"}
}
function Save-Window([string]$name,[IntPtr]$handle=$hwnd){
    Start-Sleep -Milliseconds 200
    $bounds=[SlateTest]::Bounds($handle)
    $width=$bounds.R-$bounds.X
    $height=$bounds.B-$bounds.Y
    Write-Output "$name $width x $height"
    $bitmap=[Drawing.Bitmap]::new($width,$height)
    $g=[Drawing.Graphics]::FromImage($bitmap)
    $dc=$g.GetHdc()
    $success=[SlateTest]::PrintWindow($handle,$dc,2)
    $g.ReleaseHdc($dc)
    $g.Dispose()
    if(!$success){throw "PrintWindow failed: $name"}
    if($name -in 'settings','white-panel','white-restarted','purple-restored'){
        $white=$name.StartsWith('white-')
        $fur=if($white){0xffffff}else{0xbeb9ff}
        $accent=if($white){0xffffff}else{0xb9baff}
        $s=$width/400
        foreach($sample in @(30,25,$fur),@(26,183,$accent),@(359,65,$accent)){
            $x,$y,$expected=$sample
            if(($bitmap.GetPixel([int]($x*$s),[int]($y*$s)).ToArgb() -band 0xffffff) -ne $expected){throw "Wrong theme in $name at $x,$y"}
        }
    }
    # Check the outline, gap and center in both states at the current Windows scale.
    $scale=$width/400
    if($name -eq 'options'){
        # A fixture cannot open the hardware scanner. It must not advertise a clickable arrow.
        for($y=[int](137*$scale);$y -lt 152*$scale;$y++){
            for($x=[int](363*$scale);$x -lt 375*$scale;$x++){
                if($bitmap.GetPixel($x,$y).B -gt 140){throw 'Driver button looks enabled in test mode'}
            }
        }
    }
    $samples=@(switch($name){
        'settings'     { @(369,65,$true),@(369,96,$false) }
        'options'      { @(369,251,$true),@(369,317,$false) }
        'logs'         { ,@(369,89,$false) }
        'log-folders'  { ,@(358,177,$true) }
        'log-excluded' { ,@(358,177,$false) }
    })
    foreach($sample in $samples){
        $x,$y,$on=$sample
        foreach($offset in -10,-6,0){
            $pixel=$bitmap.GetPixel([int](($x+$offset)*$scale),[int]($y*$scale))
            $lilac=($pixel.ToArgb() -band 0xffffff) -eq 0xb9baff
            if($lilac -ne ($offset -eq -10 -or ($offset -eq 0 -and $on))){throw "Unexpected square toggle in $name at $x,$y offset $offset"}
        }
    }
    $bitmap.Save((Join-Path $PWD "screenshots\$name.png"),[Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
}
function Open-Panel{
    Send-Slate 32769 1 514
    Start-Sleep -Milliseconds 180
    if(![SlateTest]::IsWindowVisible($hwnd) -or [SlateTest]::IsWindowVisible([SlateTest]::Find($proc.Id,'#32768'))){throw 'Expected one Slate panel'}
}
function Invoke-Key([int]$k){Send-Slate 256 $k 0}
function Open-ExitMenu {
    Send-Slate 32769 1 517
    $popup=[SlateTest]::Find($proc.Id,'#32768')
    if([SlateTest]::IsWindowVisible($hwnd) -or ![SlateTest]::IsWindowVisible($popup)){throw 'Right-click must show only the tray menu'}
    $menu=[SlateTest]::SendMessageW($popup,481,0,0) # MN_GETHMENU
    $label=[Text.StringBuilder]::new(32)
    [void][SlateTest]::GetMenuStringW($menu,0,$label,$label.Capacity,1024)
    if([SlateTest]::GetMenuItemCount($menu) -ne 1 -or $label.ToString() -cne 'Выход'){throw 'Expected a single Exit item'}
}
function Assert-OutsideDismissal {
    # WM_ACTIVATE / WA_INACTIVE, without sending a click to another application.
    Send-Slate 6 0 0
    Start-Sleep -Milliseconds 150
    if([SlateTest]::IsWindowVisible($hwnd) -or $proc.HasExited){throw 'Outside click did not hide the tray panel'}
    Open-Panel
}
function Exit-Tray{
    Open-Panel
    Invoke-Click 325 29
    Start-Sleep -Milliseconds 180
    Invoke-Click 345 356
    if(!$proc.WaitForExit(3500)){throw 'Failed tray exit'}
    if($proc.ExitCode -ne 0){throw "Exit code $($proc.ExitCode)"}
}
$log="$data\events.log"
$lockedFile=$null
try{
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $proc=Start-SlateTest
    Wait-EventLog 'tray true'
    "Observed registration by $($timer.ElapsedMilliseconds) ms"
    $hwnd=[SlateTest]::Find($proc.Id,'Slate.')
    if(!$hwnd -or [SlateTest]::IsWindowVisible($hwnd)){throw 'Startup state invalid'}
    $peak=0
    while(!(Select-String -Path $log -Pattern '^scan' -Quiet)){
        $proc.Refresh();$peak=[Math]::Max([long]$peak,$proc.WorkingSet64)
        if($timer.ElapsedMilliseconds -gt 30000){throw 'scan timed out'}
        Start-Sleep -Milliseconds 10
    }
    $proc.Refresh()
    "Scan sample peak $peak bytes. OS peak $($proc.PeakWorkingSet64) bytes"
    $cpu=$proc.TotalProcessorTime
    Start-Sleep -Seconds 5
    $proc.Refresh()
    "Idle 5s CPU $(($proc.TotalProcessorTime-$cpu).TotalMilliseconds) ms, WS $($proc.WorkingSet64), private $($proc.PrivateMemorySize64)"
    Open-ExitMenu
    Invoke-Key 27
    if($proc.HasExited -or [SlateTest]::IsWindowVisible($hwnd) -or [SlateTest]::IsWindowVisible([SlateTest]::Find($proc.Id,'#32768'))){throw 'Tray menu cancellation failed'}
    # Simulate Explorer adding an item after the startup scan.
    Add-FixtureFile 'recycle-bin.fixture' 64MB
    $second=Start-SlateTest
    if(!$second.WaitForExit(3000)){throw 'Second instance stayed alive'}
    Start-Sleep -Milliseconds 350
    if(![SlateTest]::IsWindowVisible($hwnd)){throw 'Second launch failed'}
    Save-Window 'settings'
    Invoke-Click 283 28
    Save-Window 'updates'
    Invoke-Click 190 135
    Invoke-Click 325 29
    Start-Sleep -Milliseconds 200
    $compact=[SlateTest]::Bounds($hwnd)
    $width=$compact.R-$compact.X
    $height=$compact.B-$compact.Y
    if($width -le 0 -or [Math]::Abs($width*276/400-$height) -gt 1){throw 'Wrong compact panel proportions'}
    $auto=126357843+481283322+390MB
    Wait-EventLog "total=$($auto+32638138+4096*$Files) "
    Invoke-Click 174 158
    if(Select-String -Path $log -Pattern '^confirm' -Quiet){throw 'Disabled bin offered deletion'}
    Invoke-Click 355 158
    Assert-OutsideDismissal
    if((Get-Content $config -Raw | ConvertFrom-Json).selected -notcontains 'system.bin'){throw 'Dismissal lost the category switch'}
    Save-Window 'recycle-bin'
    Wait-EventLog "^indicator $($auto+32638138+4096*$Files+64MB) "
    Invoke-Click 308 237
    Wait-EventLog "confirm $($auto+32638138+4096*$Files+64MB)"
    Save-Window 'recycle-combined'
    Invoke-Key 27
    Invoke-Click 174 158
    Wait-EventLog "confirm $(64MB)"
    Save-Window 'recycle-confirm'
    $enabled=Get-Content $config -Raw
    Invoke-Click 355 65
    if((Get-Content $config -Raw) -ne $enabled -or !(Test-Path "$data\recycle-bin.fixture")){throw 'Bin backdrop click reached the panel or deleted files'}
    Invoke-Click 174 158
    Invoke-Key 13
    if(!(Test-Path "$data\recycle-bin.fixture")){throw 'Enter failed to cancel bin cleanup'}
    Invoke-Click 174 158
    # Simulate the open panel and the tray icon having different horizontal positions.
    $prompt=[SlateTest]::Bounds($hwnd)
    if(![SlateTest]::MovePanel($hwnd,($prompt.X-32),$prompt.Y)){throw 'Could not offset fixture'}
    Assert-AnchoredClick 105 271
    if(!(Test-Path "$data\recycle-bin.fixture")){throw 'Cancel emptied the bin'}
    Assert-AnchoredClick 174 158
    Add-FixtureFile 'fullscreen.fixture' 0
    Assert-AnchoredClick 271 271
    Wait-EventLog 'Удалено файлов: 1 \(64 МБ\)'
    $savedReport=(Get-Content $config -Raw | ConvertFrom-Json).last_cleanup
    if($savedReport -notmatch 'Удалено файлов: 1 \(64 МБ\)' -or $savedReport -match 'Пропущено'){throw 'Incorrect saved cleanup summary'}
    Wait-EventLog '^deferred notification'
    Send-Slate 275 11 0
    if(Select-String -Path $log -Pattern '^notification ready' -Quiet){throw 'Notification interrupted fullscreen'}
    Rename-Item "$data\fullscreen.fixture" 'windowed.fixture'
    Send-Slate 275 11 0
    Send-Slate 275 11 0
    if(@(Select-String -Path $log -Pattern '^notification ready').Count -ne 1){throw 'Expected one deferred notification'}
    $returned=[SlateTest]::Bounds($hwnd)
    if($returned.X -ne $prompt.X-32 -or $returned.Y -ne $compact.Y){throw 'Cleanup moved the panel'}
    if(![SlateTest]::MovePanel($hwnd,$compact.X,$compact.Y)){throw 'Could not restore fixture'}
    Save-Window 'recycle-empty'
    if((Test-Path "$data\recycle-bin.fixture") -or !(Test-Path "$data\Local\Temp\recent.tmp")){throw 'Bin-only cleanup failed'}
    if(@(Select-String -Path $log -Pattern "total=$($auto+32638138+4096*$Files) ").Count -lt 2){throw 'Missing post-bin rescan'}
    Invoke-Click 355 158
    $before=Get-Content $config -Raw
    Invoke-Click 308 230
    Wait-EventLog "confirm $($auto+32638138+4096*$Files)"
    Save-Window 'panel-confirm'
    $overlay=[SlateTest]::Bounds($hwnd)
    if($compact.X -ne $overlay.X -or $compact.R -ne $overlay.R -or $compact.B -ne $overlay.B -or [Math]::Abs($width*378/400-($overlay.B-$overlay.Y)) -gt 1){throw 'Confirmation did not grow above the tray'}
    Invoke-Click 360 71
    if((Get-Content $config -Raw) -ne $before){throw 'Clicked through confirmation'}
    Invoke-Key 13
    Start-Sleep -Milliseconds 180
    if(!(Test-Path "$data\Local\Temp\recent.tmp")){throw 'Default action did not cancel'}
    Invoke-Click 324 29
    Save-Window 'options'
    if(!$overlay.Equals([SlateTest]::Bounds($hwnd))){throw 'Settings did not use the full panel'}
    foreach($y in 251,284,317){Invoke-Click 355 $y}
    $changed=Get-Content $config -Raw | ConvertFrom-Json
    if($changed.notify -or $changed.confirm -or !$changed.startup){throw 'Settings switches did not update the fixture'}
    Invoke-Click 30 180
    Start-Sleep -Milliseconds 180
    if(!$compact.Equals([SlateTest]::Bounds($hwnd))){throw 'Closing settings did not restore the compact panel'}
    Invoke-Click 324 29
    Start-Sleep -Milliseconds 180
    foreach($y in 251,284,317){Invoke-Click 355 $y}
    $restored=Get-Content $config -Raw | ConvertFrom-Json
    if(!$restored.notify -or !$restored.confirm -or $restored.startup){throw 'Settings switches did not restore the fixture'}
    Invoke-Click 118 144
    # The fixture cannot launch the separate hardware scanner.
    if([SlateTest]::IsWindowVisible([SlateTest]::Find($proc.Id,'#32770'))){throw 'Unexpected driver dialog'}
    Invoke-Click 118 177
    Save-Window 'logs'
    Invoke-Click 351 89
    if(!(Get-Content $config -Raw | ConvertFrom-Json).log_alerts){throw 'Missing log switch'}
    Invoke-Click 351 89
    Invoke-Click 119 130
    Save-Window 'log-folders'
    if(!$overlay.Equals([SlateTest]::Bounds($hwnd)) -or [SlateTest]::IsWindowVisible([SlateTest]::Find($proc.Id,'#32768'))){throw 'Log list left the panel'}
    Invoke-Click 345 176
    Save-Window 'log-excluded'
    $off=(Get-Content $config -Raw | ConvertFrom-Json).disabled_logs
    if($off.Count -ne 1 -or $off[0] -ne "$data\Local\Atlas\logs"){throw 'Folder exclusion was not saved'}
    Invoke-Click 106 176
    Save-Window 'log-read-only'
    Invoke-Click 358 176
    Invoke-Click 80 38
    Invoke-Click 100 218
    Save-Window 'log-files'
    Invoke-Click 358 176
    Save-Window 'log-delete'
    Invoke-Click 88 60
    Save-Window 'log-dismissed'
    if(@(Get-ChildItem "$data\Local\Breeze\logs").Count -ne 2){throw 'Log backdrop click deleted a file'}
    Invoke-Click 358 176
    Invoke-Key 13
    if(@(Get-ChildItem "$data\Local\Breeze\logs").Count -ne 2){throw 'Enter failed to cancel log deletion'}
    Invoke-Click 358 176
    Invoke-Click 274 261
    if(@(Get-ChildItem "$data\Local\Breeze\logs").Count -ne 1 -or !(Test-Path "$data\Local\Atlas\logs\sample.log")){throw 'Wrong log deletion target'}
    Invoke-Key 27
    Send-Slate 522 (-120*65536) 0
    Save-Window 'log-scrolled'
    Invoke-Click 351 89
    if((Get-Content $config -Raw | ConvertFrom-Json).log_alerts){throw 'Folder backdrop click toggled notifications'}
    Invoke-Click 119 174
    Save-Window 'log-archives'
    Invoke-Click 345 218
    Invoke-Click 345 260
    Save-Window 'log-opt-in'
    Invoke-Click 35 48
    if((Get-Content $config -Raw | ConvertFrom-Json).archives."$data\Local\Breeze\logs"){throw 'Backdrop click opted into archive deletion'}
    Invoke-Click 345 260
    Invoke-Click 274 261
    if(!(Get-Content $config -Raw | ConvertFrom-Json).archives."$data\Local\Breeze\logs"){throw 'Wrong folder opted into archives'}
    Invoke-Key 27
    Invoke-Click 119 130
    Invoke-Click 345 218
    $saved=Get-Content $config -Raw | ConvertFrom-Json
    if($saved.disabled_logs.Count -ne 2 -or $saved.archives."$data\Local\Breeze\logs"){throw 'Exclusion did not revoke archive cleanup'}
    Invoke-Key 27
    Invoke-Click 369 29
    Start-Sleep -Milliseconds 180
    Invoke-Click 355 218
    if(!(Get-Content $config -Raw | ConvertFrom-Json).watch_hangs){throw 'Could not enable hang alerts'}
    Invoke-Click 355 218
    if((Get-Content $config -Raw | ConvertFrom-Json).watch_hangs){throw 'Could not disable hang alerts'}
    Open-Panel
    Save-Window 'tray'
    Assert-NoRowTooltip 174 79
    Invoke-Click 355 71
    Invoke-Click 355 106
    Invoke-Click 355 127
    Invoke-Click 308 230
    Wait-EventLog "confirm $($auto+117553125+25496497)"
    Invoke-Key 27
    Start-Sleep -Milliseconds 180
    Invoke-Click 174 189
    Save-Window 'apps'
    $collapsed=[SlateTest]::Bounds($hwnd)
    Assert-NoRowTooltip 174 159
    Assert-NoRowTooltip 33 159
    Invoke-Click 174 159
    Save-Window 'expanded'
    $expanded=[SlateTest]::Bounds($hwnd)
    if($expanded.B -ne $collapsed.B -or $expanded.X -ne $collapsed.X){throw 'Panel anchor moved'}
    if(!$expanded.Equals($overlay)){throw 'Category expansion resized the panel'}
    Assert-NoRowTooltip 174 192
    Invoke-Click 174 159
    if(([SlateTest]::Bounds($hwnd)).Y -ne $collapsed.Y){throw 'Collapsing moved the panel'}
    Invoke-Click 88 83
    Invoke-Click 110 89
    Invoke-Click 98 131
    Save-Window 'setup'
    Invoke-Click 96 128
    Start-Sleep -Milliseconds 300
    Invoke-Click 92 126
    $nameEdit=[SlateTest]::GetDlgItem($hwnd,21)
    if(!$nameEdit -or ![SlateTest]::SetText($nameEdit,12,0,'Fixture cache')){throw 'Could not edit rule name'}
    Save-Window 'setup-path'
    Assert-OutsideDismissal
    Save-Window 'setup-resumed'
    if((Get-Content $config -Raw | ConvertFrom-Json).pinned.Count){throw 'Dismissal saved an unreviewed rule'}
    Invoke-Click 99 341
    Start-Sleep -Milliseconds 300
    Save-Window 'preview'
    Invoke-Click 208 341
    Save-Window 'reviewed'
    Invoke-Click 310 341
    Start-Sleep -Milliseconds 550
    $prefs=Get-Content $config -Raw | ConvertFrom-Json
    if($prefs.pinned[0].name -ne 'Atlas'){throw 'Custom setup failed'}
    if(@(Get-Content "$data\Local\Slate\rules.json" -Raw | ConvertFrom-Json)[0].name -ne 'Fixture cache'){throw 'Draft name lost on dismissal'}
    if(!(Test-Path "$data\Portable\Cache\sample.tmp")){throw 'Deleted on add'}
    Invoke-Click 369 29
    Invoke-Click 325 29
    Invoke-Click 329 30
    Save-Window 'theme-menu'
    Invoke-Click 110 252
    $unchanged=Get-Content $config -Raw | ConvertFrom-Json
    if($unchanged.white_theme -or $unchanged.notify -ne $prefs.notify){throw 'Theme menu click reached settings'}
    Invoke-Click 296 30
    Invoke-Key 27
    Invoke-Click 296 30
    Invoke-Click 218 120
    Save-Window 'white-options'
    Invoke-Click 369 29
    Save-Window 'white-panel'
    $prefs=Get-Content $config -Raw | ConvertFrom-Json
    if(!$prefs.white_theme){throw 'White theme was not saved'}
    Invoke-Click 371 29
    if([SlateTest]::IsWindowVisible($hwnd) -or $proc.HasExited){throw 'Hide failed'}
    Open-ExitMenu
    Invoke-Key 40
    Invoke-Key 13
    if(!$proc.WaitForExit(3500) -or $proc.ExitCode -ne 0){throw 'Direct tray exit failed'}
    Wait-EventLog '^exit$'
    $dir=(New-Item -ItemType Directory -Path "$root\Moved").FullName
    Move-Item -LiteralPath $exe -Destination "$dir\RustMew.exe"
    $exe="$dir\RustMew.exe"
    $prefs.selected=@($prefs.selected | Where-Object {$_ -like 'custom.*'})
    # Isolate the custom-folder confirmation test from automatic built-in caches.
    $prefs.hidden=@('chrome','edge','vscode','gradle')
    $prefs.startup=$true
    $prefs.notify=$false
    $prefs.confirm=$false
    $prefs | ConvertTo-Json -Depth 6 | Set-Content $config -Encoding utf8NoBOM
    Rename-Item $log 'first.log'
    Add-FixtureFile 'Portable\Cache\locked.tmp' 4096
    $lockedFile=[IO.File]::Open("$data\Portable\Cache\locked.tmp",'Open','Read','None')
    $proc=Start-SlateTest
    Wait-EventLog 'total=20480'
    if(Select-String -Path $log -Pattern '^startup '){throw 'Moved copy rewrote the startup entry'}
    $hwnd=[SlateTest]::Find($proc.Id,'Slate.')
    Wait-EventLog '^indicator 20480 49df94'
    Rename-Item "$data\windowed.fixture" 'fullscreen.fixture'
    Send-Slate 275 1 0
    Wait-EventLog '^deferred scan'
    if(@(Select-String -Path $log -Pattern '^scan ').Count -ne 1){throw 'Scanned during fullscreen'}
    Rename-Item "$data\fullscreen.fixture" 'windowed.fixture'
    # Exercise WM_TIMER while hidden, without reserving gigabytes on disk.
    $sample="$data\Portable\Cache\sample.tmp"
    fsutil sparse setflag $sample
    if($LASTEXITCODE){throw 'Cannot create sparse tray fixture'}
    foreach($bytes in 1GB,5GB){
        $file=[IO.File]::OpenWrite($sample)
        try{$file.SetLength($bytes)}finally{$file.Dispose()}
        Send-Slate 275 1 0
        $color=if($bytes -eq 1GB){'ffd447'}else{'ff5366'}
        Wait-EventLog "^indicator $bytes $color"
        if([SlateTest]::IsWindowVisible($hwnd)){throw 'Tray scan opened the panel'}
    }
    Open-Panel
    Save-Window 'white-restarted'
    Invoke-Click 324 29
    Invoke-Click 296 30
    Save-Window 'theme-menu-white'
    Invoke-Key 40
    Invoke-Key 13
    Invoke-Click 369 29
    Save-Window 'purple-restored'
    if((Get-Content $config -Raw | ConvertFrom-Json).white_theme){throw 'Could not restore purple theme'}
    Invoke-Click 324 29
    Invoke-Click 118 177
    Invoke-Click 119 130
    Save-Window 'log-restarted'
    Invoke-Click 345 176
    $restored=Get-Content $config -Raw | ConvertFrom-Json
    if($restored.disabled_logs.Count -ne 1 -or $restored.disabled_logs[0] -ne "$data\Local\Breeze\logs"){throw 'Folder choices lost on restart'}
    Open-Panel
    Invoke-Click 308 230
    Start-Sleep -Milliseconds 180
    Wait-EventLog "confirm $(5GB)"
    Save-Window 'confirm'
    Invoke-Key 27
    if(!(Test-Path "$data\Portable\Cache\sample.tmp")){throw 'Escape failed'}
    Open-Panel
    Invoke-Click 308 230
    Start-Sleep -Milliseconds 180
    Invoke-Click 271 312
    Wait-EventLog 'total=0 '
    Wait-EventLog '^indicator 0 49df94'
    $report=Get-Content "$data\Local\Slate\cleanup.log" -Encoding utf8 -Raw
    if($report -notmatch 'Пропущено: 1' -or $report -notmatch 'Windows 32' -or $report -match 'locked.tmp'){throw 'Invalid skip diagnostics'}
    if(Select-String -LiteralPath $log -Pattern 'Пропущено|Windows 32' -Quiet){throw 'Skip details leaked into cleanup summary'}
    if(!(Test-Path "$data\Portable\Cache\locked.tmp")){throw 'Locked sample removed'}
    Open-Panel
    Invoke-Click 324 29
    Start-Sleep -Milliseconds 180
    Invoke-Click 118 111
    Save-Window 'cleanup-result'
    if((Test-Path "$data\Portable\Cache\sample.tmp") -or !(Test-Path "$data\Portable\Cache\other.pdf") -or !(Test-Path "$data\Portable\Outside\keep.tmp")){throw 'Wrong deletion'}
    Exit-Tray
    $lockedFile.Dispose()
    $lockedFile=$null
    $prefs.hidden=@()
    $prefs.pinned+=@(1..55|ForEach-Object {@{id="sample$_";name="Example $_";exe="$data\Portable\Atlas.exe";icon="$data\Portable\Atlas.exe"}})
    $prefs | ConvertTo-Json -Depth 6 | Set-Content $config -Encoding utf8NoBOM
    Rename-Item $log 'moved.log'
    $proc=Start-SlateTest
    Wait-EventLog 'apps=60 '
    $hwnd=[SlateTest]::Find($proc.Id,'Slate.')
    Send-Slate 32769 1 514
    $compact=[SlateTest]::Bounds($hwnd)
    if($compact.R-$compact.X -ne $width -or $compact.B-$compact.Y -ne $height){throw 'App count changed compact size'}
    Invoke-Click 174 189
    Send-Slate 522 (-120*65536) 0
    Save-Window 'many-apps'
    Exit-Tray
    'PASS'
}finally{
    if($lockedFile){$lockedFile.Dispose()}
    if($proc -and !$proc.HasExited){
        $hwnd=[SlateTest]::Find($proc.Id,'Slate.')
        if($hwnd){[void][SlateTest]::PostMessageW($hwnd,31,0,0);Start-Sleep -Milliseconds 100;[void][SlateTest]::PostMessageW($hwnd,2,0,0)}
    }
    Get-Content "$data\*.log" -ErrorAction SilentlyContinue
}
