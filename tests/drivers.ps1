# Executed by the Rust test build with the same embedded scripts as the app.
function Assert-Driver($condition, $why) {
    if (!$condition) { throw $why }
}
function Click-Button($button) {
    Assert-Driver $button.IsEnabled 'Button unexpectedly disabled'
    $button.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
}
function Finish-Work {
    $timer.Stop()
    Assert-Driver ($state.Job.AsyncWaitHandle.WaitOne(12000)) 'Worker timed out'
    Update-DriverWork
    Assert-Driver ($ui.Source.Text -ne 'Операция не завершена') 'Worker failed'
}

. $driverEngine
$id = 'PCI\VEN_1234&DEV_5678&SUBSYS_00001111'
$device = [pscustomobject]@{
    Key='one'; Ids=@($id); Name='Fixture Wi-Fi'; Code=0; Version='1.0.0.9'
    Date=[datetime]'2025-01-01'; Missing=$false; Class='Net'
}
$missing = [pscustomobject]@{
    Key='two'; Ids=@('ACPI\TEST1234'); Name='Fixture sensor'; Code=28; Missing=$true
}
$unknown = [pscustomobject]@{
    Key='three'; Ids=@('USB\VID_0001&PID_1234'); Name='Unmatched'; Code=28; Missing=$true
}
$pc = [pscustomobject]@{
    Maker='ASUS'; Model='Fixture F000TX'; Board='F000TX'; BoardMaker='ASUS'; Laptop=$true
    X64=$true; Build=26100; Devices=@($device,$missing,$unknown)
}
$file = [pscustomobject]@{
    DownloadUrl=@{Global='/pub/ASUS/Driver/test.exe'}; IsRelease='1'; sha256=('A'*64)
    Description='Minimum OS Version :<br/>Windows 11 64-bit 24H2'
    ExeModule='test.exe%%/SUPPRESSMSGBOXES /VERYSILENT /NORESTART'; Ac_power='False'; comboPackage=$false
    HardwareInfoList=@(@{hardwareid=$id;date='05-01-2025';version='1.0.0.10'})
}
$other = $file.PSObject.Copy()
$other.sha256 = 'B'*64
$other.HardwareInfoList = @(@{hardwareid=$missing.Ids[0];date='05-02-2025';version='2.3.4.5'})
$catalog = @{ Model=$pc.Board; Obj=@(@{Name='Networking';Files=@($file,$other,$file)}) }
$offers = @(Find-AsusDrivers $pc $catalog)
Assert-Driver ($offers.Count -eq 2 -and $offers[0].Device.Missing) 'Missing or duplicate match'
Assert-Driver ($offers[1].Version -eq [version]'1.0.0.10') 'Numeric version comparison'
Assert-Driver (!(Test-AsusPackage $file 22631)) 'Unsupported Windows build'
Assert-Driver (!(Test-AsusPackage $file 19045)) 'Wrong OS'
$pc.Model='Fixture F000TXS'
Assert-Driver (!(Get-AsusModel $pc)) 'Partial laptop model'
$pc.Model='Fixture F000TX'
$pc.X64=$false
$rejected=$false
try { Find-AsusDrivers $pc $catalog } catch { $rejected=$true }
Assert-Driver $rejected 'Wrong architecture'
$pc.X64=$true
foreach ($bad in '/pub/ASUS/../test.exe','//elsewhere/test.exe','/pub/ASUS/Bios/test.exe','/pub/ASUS/Driver/test.exe?x') {
    $file.DownloadUrl.Global=$bad
    Assert-Driver (!(Test-AsusPackage $file 26100)) 'Unexpected package path'
}
$file.DownloadUrl.Global='/pub/ASUS/Driver/test.exe'
$file.ExeModule += ' /OTHER'
Assert-Driver (!(Test-AsusPackage $file 26100)) 'Untrusted installer arguments'
$file.ExeModule=$other.ExeModule
$file.HardwareInfoList[0].date='04-01-2024'
Assert-Driver (@(Find-AsusDrivers $pc $catalog).Count -eq 1) 'Older driver date'
$file.HardwareInfoList[0].date='04-01-2025'
$device.Ids=@($id+'1')
Assert-Driver (@(Find-AsusDrivers $pc $catalog).Count -eq 1) 'Partial hardware ID'
$device.Ids=@($id)
$device.Version='1.0.0.10'
Assert-Driver (@(Find-AsusDrivers $pc $catalog).Count -eq 1) 'Already installed'
$device.Version='1.0.0.9'
$pc.Maker='Other'
Assert-Driver (!(Get-AsusModel $pc)) 'Unrelated manufacturer'
$pc.Maker='ASUS'
$stale = $device.PSObject.Copy()
$stale.Version='1.0.0.11'
$pc.Devices=@($stale)
$rejected=$false
try { Confirm-DriverTarget $offers[1] $pc } catch { $rejected=$true }
Assert-Driver $rejected 'Hardware changed after scanning'
$pc.Devices=@($device,$missing,$unknown)
foreach ($uri in 'http://www.asus.com/','https://dlcdnets.asus.com.invalid/','https://www.asus.com:444/') {
    $rejected=$false
    try { Open-AsusResponse $uri } catch { $rejected=$_.Exception.Message -eq 'Недопустимый источник.' }
    Assert-Driver $rejected 'Non-ASUS URL accepted'
}
$testFile = [IO.Path]::Combine([Environment]::SystemDirectory,'where.exe')
foreach ($hash in ('0'*64),(Get-FileHash -LiteralPath $testFile).Hash) {
    $rejected=$false
    try { Assert-AsusSignature $testFile $hash } catch { $rejected=$true }
    Assert-Driver $rejected 'Bad checksum or non-ASUS signature accepted'
}

# The worker sees only fixture devices and a fake installer. No network, elevation or restart.
$driverEngine = [scriptblock]::Create($driverEngine.ToString() + [Environment]::NewLine + {
    function Get-Hardware {
        [pscustomobject]@{
            Maker='ASUS'; Model='Fixture F000TX'; Board='F000TX'; BoardMaker='ASUS'; Laptop=$true
            X64=$true; Build=26100; Devices=@($selection | ForEach-Object { $_.Device })
        }
    }
    function Save-AsusDriver($item,$dest,$queue) {
        [IO.File]::WriteAllText($dest,'fixture')
        Send-Status $queue $item 'Half' 50
    }
    function Assert-AsusSignature($path,$hash) {
        if ($hash -eq ('B'*64)) { throw 'Signature rejected' }
    }
    function Start-AsusPackage($path) { return 3010 }
}.ToString())
$state.Report=[pscustomobject]@{Pc=$pc;Updates=$offers;Note='Fixture'}
Show-Report
Assert-Driver ($ui.Rows.Children.Count -eq 3 -and $state.Checks.Count -eq 2) 'Unmatched device selectable'
Assert-Driver (!$ui.Install.IsEnabled) 'Empty selection allowed'
$state.Checks[1].IsChecked=$true
Update-Buttons
Click-Button $ui.Inventory
Assert-Driver ($state.Checks[1].IsChecked -and $ui.Install.IsEnabled) 'Inventory lost selection'
Click-Button $ui.Install
Assert-Driver ($state.Pending.Count -eq 1 -and $state.Phase -eq 'confirm') 'Selection changed'
Dismiss-DriverPopup
Assert-Driver (!$state.Busy -and $ui.Main.IsEnabled -and $state.Checks[1].IsChecked) 'Click outside lost driver selection or started work'
Click-Button $ui.Install
Click-Button $ui.Cancel
Assert-Driver (!$state.Busy -and $ui.Main.IsEnabled) 'Cancel started work'
Click-Button $ui.All
Assert-Driver ($state.Pending.Count -eq 2) 'Install all'
Click-Button $ui.Accept
Finish-Work
Assert-Driver ($state.Phase -eq 'restart' -and $ui.Status.Text -match '1.*1') 'Partial failure or restart prompt'
Dismiss-DriverPopup
Assert-Driver ($ui.Prompt.Visibility -eq 'Collapsed' -and !$ui.Install.IsEnabled) 'Postpone or stale state'
$state.Done=$false
Show-Report
$state.Checks[0].IsChecked=$true
Update-Buttons
Click-Button $ui.Install
Click-Button $ui.Accept
Finish-Work
Assert-Driver ($state.Phase -eq '' -and $ui.Status.Text -match '0.*1') 'Restart offered after failure'
