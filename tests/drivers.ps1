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
& {
    $calls=[Collections.Generic.List[string]]::new()
    function Install-DriverSelection { $calls.Add('install'); return @{} }
    function Export-DriverBackup { throw 'cancelled' }
    $result=Invoke-DriverUpdate @() $null $true
    Assert-Driver ($result.BackupError -and !$calls.Count) 'Installed after cancelled backup'
    function Export-DriverBackup { $calls.Add('export'); return 'fixture' }
    $result=Invoke-DriverUpdate @() $null $true
    Assert-Driver ($result.BackupPath -eq 'fixture' -and ($calls -join ',') -eq 'export,install') 'Backup order'
    $calls.Clear()
    $null=Invoke-DriverUpdate @() $null $false
    Assert-Driver (($calls -join ',') -eq 'install') 'Unexpected backup'
}
& {
    $devices = @(1..16 | ForEach-Object {
        [pscustomobject]@{Name='Ryzen   ';Key="cpu$_";Class='Processor';Ids=@('CPU');Version='1.0';Code=0}
    })
    $devices += @(
        [pscustomobject]@{Name='Ryzen';Key='other';Class='Processor';Ids=@('CPU');Version='2.0';Code=0}
        [pscustomobject]@{Name='Ryzen';Key='error';Class='Processor';Ids=@('CPU');Version='1.0';Code=10}
        [pscustomobject]@{Name='ACP HDA Node';Key='node';Code=0}
    )
    $state.Inventory=$true
    $state.Report=[pscustomobject]@{Pc=@{Devices=$devices;PhysicalProcessors=1};Updates=@();Note='Fixture'}
    Show-Report
    $rows=$ui.Rows.Children
    Assert-Driver ($rows.Count -eq 4 -and $devices.Count -eq 19) 'Only identical healthy devices should share a row'
    $statuses=@($rows | ForEach-Object { $_.Child.Children[0].Children[0].Text })
    Assert-Driver ($statuses -contains 'Логических процессоров: 16' -and $statuses -notcontains 'Нет предложения') 'Unclear inventory labels'
    Assert-Driver ($rows[0].Child.Children[1].Children.Count -eq 1) 'Unknown version placeholder shown'
    foreach ($class in 'Net','Display','USB','System') {
        $pair=@(1,2 | ForEach-Object {
            [pscustomobject]@{Name='Identical adapters';Key="port$_";Class=$class;Ids=@('SAME');Version='1.0';Code=0}
        })
        $state.Report.Pc.Devices=$pair
        Show-Report
        Assert-Driver ($rows.Count -eq 2) "Separate $class instances combined"
    }
    $pair[0].Ids=$pair[1].Ids=@()
    Show-Report
    Assert-Driver ($rows.Count -eq 2) 'Devices without hardware IDs combined'
    $state.Report.Pc.Devices=@($pair[0],$pair[0])
    Show-Report
    Assert-Driver ($rows.Count -eq 1) 'Repeated instance shown twice'
    $state.Report.Pc.Devices=$devices[0..1]
    foreach ($sockets in 2,$null) {
        $state.Report.Pc.PhysicalProcessors=$sockets
        Show-Report
        Assert-Driver ($rows.Count -eq 2) 'Ambiguous CPU topology combined'
    }
    $state.Report.Pc.PhysicalProcessors=1
    $devices[1].Ids=@('CPU','OTHER')
    Show-Report
    Assert-Driver ($rows.Count -eq 2) 'Different processor hardware IDs combined'
    $devices[1].Ids=$devices[0].Ids
    $devices[1] | Add-Member NoteProperty InfName 'other.inf'
    Show-Report
    Assert-Driver ($rows.Count -eq 2) 'Different processor driver packages combined'
    $state.Report.Pc.Devices=@($devices[0],$devices[0],$devices[2])
    Show-Report
    Assert-Driver ($rows.Count -eq 1 -and $rows[0].Child.Children[0].Children[0].Text -eq 'Логических процессоров: 2') 'Repeated CPU instance counted twice'
    $state.Inventory=$false
    $state.Report=$null
}
# Simulated Windows inventory through the same detection and rendering path as a live scan.
& {
    function Get-CimInstance($className,$Property,$Filter) {
        switch ($className) {
            Win32_ComputerSystem { @{ Manufacturer=$maker; Model='Fixture'; NumberOfProcessors=1 } }
            Win32_Processor { @{ Name=$name; Architecture=$arch } }
            Win32_OperatingSystem { @{ Caption='Windows'; BuildNumber=26100; ProductType=1 } }
            Win32_PnPSignedDriver {
                1..$threads | ForEach-Object { @{DeviceID="cpu$_"; DriverVersion='1.0'; InfName='fixture.inf'} }
            }
            Win32_PnPEntity {
                1..$threads | ForEach-Object {
                    @{DeviceID="cpu$_"; HardwareID=@('CPU',$name); Name=$name; PNPClass='Processor'; ConfigManagerErrorCode=0}
                }
            }
        }
    }
    $state.Inventory=$true
    foreach ($case in @(
        @('ASUS','AMD Ryzen',9,16), @('LENOVO','Intel Core',9,12), @('HP','AMD Ryzen',9,8),
        @('Dell','Intel Xeon',9,32), @('Acer','Qualcomm Snapdragon',12,8), @('MSI','Intel Core Ultra',9,20),
        @('Other','ARM processor',12,4)
    )) {
        $maker,$name,$arch,$threads=$case
        $snapshot=Get-Hardware
        $state.Report=[pscustomobject]@{Pc=$snapshot;Updates=@();Note='Fixture'}
        Show-Report
        $rows=$ui.Rows.Children
        Assert-Driver ($snapshot.Devices.Count -eq $threads -and $rows.Count -eq 1 -and
            $rows[0].Child.Children[0].Children[0].Text -eq "Логических процессоров: $threads") "CPU inventory for $maker / $name"
    }
    $state.Inventory=$false
    $state.Report=$null
}
& {
    $pc=[pscustomobject]@{Maker='Acer'; Model='Aspire A515-57'; Board='Test'; Laptop=$true; X64=$true; Build=26100
        Devices=@([pscustomobject]@{Name='Network';Key='net';Version='2.0';Code=0;Missing=$false})}
    function Get-Hardware { $pc }
    $state.PreviousDrivers=@{net=@{Version='1.0'}}
    $state.Report=Get-DriverReport
    Assert-Driver ($state.Report.Support.Url -eq 'https://www.acer.com/us-en/support/product-support/Aspire_A515-57/downloads') 'Acer product page'
    Show-Report
    Assert-Driver ($ui.Support.IsVisible -or $ui.Support.Visibility -eq 'Visible') 'Missing OEM support link'
    Assert-Driver (!$state.Checks.Count -and $ui.Install.Visibility -eq 'Collapsed' -and $ui.Rows.Children.Count -eq 1) 'Manual driver view'
    $pc.Model='Aspire ../test'
    $support=Get-DriverSupport $pc
    Assert-Driver ($support.Url -eq $support.Home) 'Untrusted model in URL'
    $pc.Maker='Micro-Star International Co., Ltd.'
    $pc.Model='Katana 15 B13VFK'
    $state.Report=Get-DriverReport
    Show-Report
    Assert-Driver ($state.Report.Support.Url -eq 'https://www.msi.com/support/download/' -and $ui.SupportHome.Visibility -eq 'Collapsed' -and
        $ui.Support.Content -eq 'Драйверы MSI' -and !$state.Report.Updates.Count) 'MSI notebook lookup'
    $pc.Laptop=$false
    $pc|Add-Member NoteProperty BoardMaker 'MSI'
    $pc.Board='MAG B650 TOMAHAWK WIFI (MS-7D75)'
    $support=Get-DriverSupport $pc
    Assert-Driver ($support.Url -eq 'https://www.msi.com/Motherboard/MAG-B650-TOMAHAWK-WIFI/support') 'MSI board page'
    $state.Report=$null
    $state.Inventory=$false
}
# Exercise the inventory path without querying the machine running the tests.
& {
    function Get-CimInstance($className,$Property,$Filter) {
        switch ($className) {
            Win32_ComputerSystem { @{ Manufacturer='ASUS'; Model='Laptop F000TX'; PCSystemType=2 } }
            Win32_BaseBoard { @{ Product='F000TX'; Manufacturer='ASUS' } }
            Win32_Processor { @{ Name='Test CPU'; Architecture=$arch } }
            Win32_OperatingSystem { @{ Caption='Windows'; BuildNumber=$build; ProductType=$type } }
            Win32_PnPSignedDriver { @{ DeviceID='graphics'; InfName='basicdisplay.inf' } }
            Win32_PnPEntity { @{ DeviceID='graphics'; HardwareID='PCI\TEST'; PNPClass='Display'; Name='GPU'; ConfigManagerErrorCode=0 } }
        }
    }
    foreach ($case in @(@(9,1,19045,$true),@(9,1,26200,$true),@(12,1,26100,$false),@(0,1,19045,$false),@(9,3,26100,$false))) {
        $arch,$type,$build,$supported=$case
        $snapshot=Get-Hardware
        Assert-Driver ($snapshot.X64 -eq $supported -and $snapshot.Build -eq $build -and $snapshot.Devices[0].Missing) 'CPU, OS or fallback graphics driver detection'
    }
}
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
& {
    $standard = $file.PSObject.Copy()
    $standard | Add-Member NoteProperty Title 'ASUS System Control Interface v3'
    $standard.Description += ' MyASUS https://www.microsoft.com/store/apps/9N7R5S6B0ZZH'
    $only = $standard.PSObject.Copy()
    $only.Title = 'Network Driver Only'
    $only.sha256 = 'D'*64
    $app = $standard.PSObject.Copy()
    $app.Title = 'MyASUS'
    $group = @{Name='Networking';Files=@($app)}
    $inputCatalog = @{Model=$pc.Board;Obj=@($group)}
    Assert-Driver (@(Find-AsusDrivers $pc $inputCatalog).Count -eq 0) 'Companion app offered as a driver'
    $group.Files = @($standard)
    Assert-Driver (@(Find-AsusDrivers $pc $inputCatalog).Count -eq 1) 'Optional Store link blocked a valid driver'
    foreach ($pair in @($standard,$only),@($only,$standard)) {
        $group.Files = $pair
        $chosen = @(Find-AsusDrivers $pc $inputCatalog)
        Assert-Driver ($chosen.Count -eq 1 -and $chosen[0].Hash -eq $only.sha256) 'Driver-only preference depended on order'
    }
    $only.comboPackage = $true
    Assert-Driver ((Find-AsusDrivers $pc $inputCatalog).Hash -eq $standard.sha256) 'Driver-only label bypassed combo filter'
}
Assert-Driver (!(Test-AsusPackage $file 22631)) 'Unsupported Windows build'
Assert-Driver (!(Test-AsusPackage $file 19045)) 'Wrong OS'
$win10 = $file.PSObject.Copy()
$win10.Description='Windows 10 64-bit 22H2'
Assert-Driver ((Test-AsusPackage $win10 19045) -and !(Test-AsusPackage $win10 19044) -and !(Test-AsusPackage $win10 26100)) 'Windows 10 build limits'
$desktop=$pc.PSObject.Copy()
$desktop.Laptop=$false
$desktop.Model='Desktop'
$desktop.Build=26200
Assert-Driver (@(Find-AsusDrivers $desktop $catalog).Count -eq 2) 'Windows 11 desktop'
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
foreach ($uri in 'http://www.asus.com/','https://dlcdnets.asus.com.invalid/','https://www.asus.com:444/',
    'https://download.lenovo.com.invalid/','http://download.lenovo.com/','https://download.lenovo.com@invalid.test/') {
    $rejected=$false
    try { Open-DriverResponse $uri } catch { $rejected=$_.Exception.Message -eq 'Недопустимый источник.' }
    Assert-Driver $rejected 'Unexpected driver source accepted'
}
$testFile = [IO.Path]::Combine([Environment]::SystemDirectory,'where.exe')
foreach ($hash in ('0'*64),(Get-FileHash -LiteralPath $testFile).Hash) {
    foreach ($vendor in 'ASUS','Lenovo','HP','Dell') {
        $rejected=$false
        try { Assert-DriverSignature $testFile $hash $vendor } catch { $rejected=$true }
        Assert-Driver $rejected "Bad checksum or non-$vendor signature accepted"
    }
}

& {
    $pc=[pscustomobject]@{Maker='HP'; Board='880D'; Model='HP Test'; Build=26100; X64=$true; Devices=@($missing,$unknown)}
    $hpXml = @'
<ImagePal>
 <SystemInfo><System><SystemID>880D</SystemID><ProductName>HP Other, HP Test</ProductName>
  <OSBuildNumber>26100</OSBuildNumber><OSArchitecture>64-bit</OSArchitecture></System></SystemInfo>
 <Devices><Device><DeviceId>ACPI\TEST1234</DeviceId><DriverVersion>1.2.3.4</DriverVersion><DriverDate>10/23/2025</DriverDate>
  <Solutions><UpdateInfo IdRef="sp123456"/></Solutions></Device></Devices>
 <Solutions><UpdateInfo><Id>sp123456</Id><Category>Driver - Chipset</Category><Version>1.2.3.4</Version>
  <Url>ftp.hp.com/pub/softpaq/sp123001-123500/sp123456.exe</Url><SHA256>HASH</SHA256><Size>42</Size></UpdateInfo></Solutions>
</ImagePal>
'@
    $hpXml=$hpXml.Replace('HASH','A'*64)
    function Get-Hardware { $pc }
    function Get-HpCatalog { [xml]$hpXml }
    $report=Get-DriverReport
    Assert-Driver ($report.Updates.Count -eq 1 -and $report.Updates[0].Vendor -eq 'HP' -and $report.Updates[0].Wizard) 'HP routing and missing driver'
    Confirm-DriverTarget $report.Updates[0] $pc
    $bundle = [xml]$hpXml.Replace('<Category>', '<Name>HP Support Assistant</Name><Category>')
    Assert-Driver (@(Find-HpDrivers $pc $bundle).Count -eq 0) 'HP companion offered'
    foreach ($pair in @('880D','880E'),@('HP Test','HP Test Plus'),@('26100','19045'),@('64-bit','32-bit'),
        @('ftp.hp.com','ftp.hp.com.invalid'),@('sp123456.exe','sp987654.exe'),@('Driver - Chipset','BIOS'),
        @('1.2.3.4</Version>','1.2.3.5</Version>'),@('TEST1234','TEST123')) {
        $count=0
        try { $count=@(Find-HpDrivers $pc ([xml]$hpXml.Replace($pair[0],$pair[1]))).Count }
        catch { if ($_.Exception.Message -ne 'Каталог HP не подходит.') { throw } }
        Assert-Driver (!$count) "Wrong HP offer $($pair[0])"
    }
}
$dell=[pscustomobject]@{Maker='Dell Inc.'; Sku='0ABC'; Model='Dell Test'; Build=26100; Edition=48; X64=$true; Devices=@($device,$unknown)}
$dellXml = @'
<Manifest baseLocation="downloads.dell.com">
 <SoftwareComponent path="FOLDER1234M/1/Sensor_WIN64_1.0.0.10_A00.EXE" size="42" packageType="LW64" vendorVersion="1.0.0.10" releaseDate="May 1, 2025">
  <Name><Display lang="en">Sensor,1.0.0.10,A00</Display></Name>
  <ComponentType value="DRVR"/>
  <SupportedSystems><Brand><Model systemID="0ABC"/></Brand></SupportedSystems>
  <SupportedOperatingSystems><OperatingSystem osCode="W21P4" osArch="x64"/></SupportedOperatingSystems>
  <SupportedDevices><Device><PCIInfo vendorID="1234" deviceID="5678" subVendorID="1111" subDeviceID="0000"/></Device></SupportedDevices>
 </SoftwareComponent>
</Manifest>
'@
$dellOffers=@(Find-DellDrivers $dell ([xml]$dellXml))
Assert-Driver ($dellOffers.Count -eq 1 -and $dellOffers[0].Vendor -eq 'Dell') 'Dell PCI subsystem match'
Confirm-DriverTarget $dellOffers[0] $dell
Assert-Driver (@(Find-DellDrivers $dell ([xml]$dellXml.Replace('Sensor,','Sensor Driver and Applications,'))).Count -eq 0) 'Dell application bundle offered'
foreach ($pair in @('0ABC','0DEF'),@('W21P4','W10P4'),@('W21P4','W21H4'),@('x64','arm64'),@('1111','2222'),
    @('DRVR','BIOS'),@('FOLDER1234M','../other'),@('1.0.0.10','1.0.0.8'),@('</Device>','<Dependency/></Device>')) {
    Assert-Driver (@(Find-DellDrivers $dell ([xml]$dellXml.Replace($pair[0],$pair[1]))).Count -eq 0) "Invalid Dell package $($pair[0])"
}
$lenovo = [pscustomobject]@{
    Maker='LENOVO'; Model='20W0CTO1WW'; Bios='N34ET01W'; X64=$true; Build=26100
    Devices=@($device,$missing,$unknown)
}
$xml = @'
<Package hide="False">
  <Vendor>Lenovo</Vendor><PackageType type="2"/><Reboot type="3"/><DetectVersion type="Inf"/>
  <Install type="cmd" rc="0,259,3010"><Cmdline id="EN">%PACKAGEPATH%\test.exe /verysilent /DIR=%PACKAGEPATH%\tmp</Cmdline></Install>
  <DetectInstall><_Driver><HardwareID><![CDATA[PCI\VEN_1234&DEV_5678&SUBSYS_00001111]]></HardwareID>
    <HardwareID>ACPI\TEST1234</HardwareID><Date>2025-05-01</Date><Version>1.0.0.10^</Version></_Driver></DetectInstall>
  <Dependencies><And><_Bios><Level>*</Level><Level>N34ET*</Level></_Bios>
    <Or><_PnPID><![CDATA[PCI\VEN_1234&DEV_5678&SUBSYS_00001111]]></_PnPID><_PnPID>ACPI\TEST1234</_PnPID></Or>
    <Or><_OS><OS>WIN11</OS></_OS><And><_OS><OS>WIN10</OS></_OS><_WindowsBuildVersion><Version>19045^</Version></_WindowsBuildVersion>
    <_CPUAddressWidth><AddressWidth>64</AddressWidth></_CPUAddressWidth></And></Or>
  </And></Dependencies>
  <Files><Installer><File><Name>test.exe</Name><CRC>HASH</CRC><Size>42</Size></File></Installer></Files>
</Package>
'@
$xml=$xml.Replace('HASH','C'*64)
$bytes=[Text.Encoding]::UTF8.GetBytes($xml)
$entry=@{Location='https://download.lenovo.com/pccbbs/mobiles/test_2_.xml';Package=(Read-LenovoXml $bytes).Package}
$lc=@{Model='20W0';OS='Win11';Packages=@($entry,$entry)}
& {
    $withApp = ([xml]$xml.Replace('<Vendor>', '<Title><Desc id="EN">Lenovo Vantage</Desc></Title><Vendor>')).Package
    $inputCatalog = @{Model='20W0';OS='Win11';Packages=@(@{Location=$entry.Location;Package=$withApp})}
    Assert-Driver (@(Find-LenovoDrivers $lenovo $inputCatalog).Count -eq 0) 'Lenovo utility offered'
}
$lo=@(Find-LenovoDrivers $lenovo $lc)
Assert-Driver ($lo.Count -eq 2 -and $lo[0].Device.Missing -and $lo[1].Vendor -eq 'Lenovo' -and !$lo[1].Wizard -and
    $lo[1].Path -eq '/pccbbs/mobiles/test.exe' -and $lo[1].Version -eq [version]'1.0.0.10') 'Lenovo matching or deduplication'
Confirm-DriverTarget $lo[1] $lenovo
& {
    function Get-Hardware { $lenovo }
    function Get-LenovoCatalog { $lc }
    $report=Get-DriverReport
    Assert-Driver ($report.Note -match 'Lenovo.+20W0' -and $report.Updates.Count -eq 2) 'Lenovo catalog routing'
}
foreach ($case in @('Maker','Other'),@('Model','20W0OTHER'),@('Bios','OTHER'),@('X64',$false),@('Build',19045)) {
    $changed=$lenovo.PSObject.Copy()
    $changed.($case[0])=$case[1]
    $rejected=$false
    try { Confirm-DriverTarget $lo[1] $changed } catch { $rejected=$true }
    Assert-Driver $rejected "Changed Lenovo target $($case[0])"
}
foreach ($case in @('N34ET','OTHER'),@('type="2"','type="4"'),@('type="3"','type="5"'),@('WIN11','WIN10'),
    @('test.exe /verysilent','other.exe /verysilent'),@('test.exe','../test.exe'),@('_Bios','_Unknown'),
    @('_PnPID','_Other'),@('<And>','<And><_Unknown/>'),@('1.0.0.10^','invalid')) {
    $entry.Package=([xml]$xml.Replace($case[0],$case[1])).Package
    Assert-Driver (@(Find-LenovoDrivers $lenovo $lc).Count -eq 0) "Invalid Lenovo metadata accepted $($case[0])"
}
$rejected=$false
try { Read-LenovoXml $bytes ('0'*64) } catch { $rejected=$true }
Assert-Driver $rejected 'Unverified Lenovo metadata accepted'
$rejected=$false
try { Read-LenovoXml ([Text.Encoding]::UTF8.GetBytes('<!DOCTYPE x><x/>')) } catch { $rejected=$true }
Assert-Driver $rejected 'DTD accepted'
$desktopXml=$xml.Replace('%PACKAGEPATH%\test.exe /verysilent /DIR=%PACKAGEPATH%\tmp','%PACKAGEPATH%\driversetup.exe /verysilent')
$entry.Package=([xml]$desktopXml.Replace('<Files>','<ManualInstall><Cmdline id="EN">%PACKAGEPATH%\driversetup.exe</Cmdline></ManualInstall><ExtractCommand>test.exe /VERYSILENT /DIR=%PACKAGEPATH% /EXTRACT="YES"</ExtractCommand><Files>')).Package
$lc.OS='Win10'
$lenovo.Build=19044
Assert-Driver (@(Find-LenovoDrivers $lenovo $lc).Count -eq 0) 'Lenovo minimum Windows build'
$lenovo.Build=19045
$wizardOffers=@(Find-LenovoDrivers $lenovo $lc)
Assert-Driver ($wizardOffers.Count -eq 2 -and $wizardOffers[0].Wizard) 'Lenovo desktop wizard'
$lenovo.Build=26100

# The worker sees only fixture devices and a fake installer. No network, elevation or restart.
$driverEngine = [scriptblock]::Create($driverEngine.ToString() + [Environment]::NewLine + {
    function New-DriverLog { [IO.StringWriter]::new() }
    function Start-Sleep($Milliseconds) {}
    function Get-Hardware {
        [pscustomobject]@{
            Maker='ASUS'; Model='Fixture F000TX'; Board='F000TX'; BoardMaker='ASUS'; Laptop=$true
            X64=$true; Build=26100; Devices=@($selection | ForEach-Object { $_.Device })
        }
    }
    function Save-Driver($item,$dest,$queue) {
        [IO.File]::WriteAllText($dest,'fixture')
        Send-Status $queue $item 'Half' 50 'download'
    }
    function Assert-DriverSignature($path,$hash) {
        if ($hash -eq ('B'*64)) { throw 'Signature rejected' }
    }
    function Start-DriverPackage($path) { return 3010 }
}.ToString())
$state.Report=[pscustomobject]@{Pc=$pc;Updates=$offers;Note='Fixture'}
Show-Report
Assert-Driver ($ui.Rows.Children.Count -eq 3 -and $state.Checks.Count -eq 2) 'Unmatched device selectable'
foreach ($box in $state.Checks) {
    $box.Measure([Windows.Size]::new(100,50))
    $box.Arrange([Windows.Rect]::new(0,0,$box.DesiredSize.Width,50))
    $tick=$box.Template.FindName('Tick',$box)
    $bounds=$tick.Data.Bounds
    Assert-Driver ($box.ActualWidth -eq 22 -and $box.ActualHeight -eq 22 -and $box.DesiredSize.Width -eq 34) 'Checkbox size or spacing changed'
    Assert-Driver ($bounds.Left+$bounds.Right -eq $tick.ActualWidth -and $bounds.Top+$bounds.Bottom -eq $tick.ActualHeight) 'Off-center checkmark'
}
Assert-Driver (!$ui.Install.IsEnabled) 'Empty selection allowed'
& {
    $state.Queue=[Collections.Concurrent.ConcurrentQueue[object]]::new()
    $state.Job=@{IsCompleted=$false}
    $meter=$state.Labels['one'].Tag
    Send-Status $state.Queue $offers 'Connecting' -Activity 'busy'
    Update-DriverWork
    Assert-Driver ($meter.Visibility -eq 'Visible' -and $meter.Child.RenderTransform -is [Windows.Media.TranslateTransform]) 'No activity indicator'
    Send-Status $state.Queue $offers '10%' 10 'download'
    Send-Status $state.Queue $offers '60%' 60 'download' '6 / 10 MB'
    Update-DriverWork
    $target=$meter.Child.RenderTransform.GetAnimationBaseValue([Windows.Media.ScaleTransform]::ScaleXProperty)
    Assert-Driver ($target -eq 0.6 -and $ui.Status.Text.EndsWith('6 / 10 MB') -and $state.Labels['two'].Text -eq '60%') 'Stale or incomplete shared download progress'
    Send-Status $state.Queue $offers 'Installing' -Activity 'busy'
    Update-DriverWork
    Send-Status $state.Queue $offers 'Failed'
    Update-DriverWork
    Assert-Driver ($meter.Visibility -eq 'Collapsed' -and !$meter.Child.RenderTransform.HasAnimatedProperties) 'Animation outlived its operation'
}
$state.Checks[1].IsChecked=$true
Update-Buttons
Click-Button $ui.Inventory
Assert-Driver ($state.Checks[1].IsChecked -and $ui.Install.IsEnabled) 'Inventory lost selection'
Click-Button $ui.Install
Assert-Driver ($state.Pending.Count -eq 1 -and $state.Phase -eq 'confirm') 'Selection changed'
Assert-Driver ($ui.BackupRow.Visibility -eq 'Visible' -and !$ui.Backup.IsChecked) 'Driver backup must be optional'
Assert-Driver ($ui.Notice.Text -match 'дополнительные приложения') 'Missing optional app guidance'
Dismiss-DriverPopup
Assert-Driver (!$state.Busy -and $ui.Main.IsEnabled -and $state.Checks[1].IsChecked) 'Click outside lost driver selection or started work'
Click-Button $ui.Install
Click-Button $ui.Cancel
Assert-Driver (!$state.Busy -and $ui.Main.IsEnabled) 'Cancel started work'
Click-Button $ui.All
Assert-Driver ($state.Pending.Count -eq 2) 'Install all'
Click-Button $ui.Accept
Finish-Work
Assert-Driver ($state.Phase -eq 'restart' -and $ui.Status.Text -match 'Установлено: 0. Ошибок: 1. Ожидают проверки: 1') 'Unverified version counted as installed'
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
Assert-Driver (!$ui.Install.IsEnabled -and $state.Labels['two'].Text -match 'Signature rejected') 'Unsafe retry or hidden failure'

# A zero exit without a changed version must allow a confirmed retry, never a reboot.
$driverEngine = [scriptblock]::Create($driverEngine.ToString() + [Environment]::NewLine + 'function Start-DriverPackage($path) { return 0 }')
$state.Done=$false
Show-Report
Click-Button $ui.All
Click-Button $ui.Accept
Finish-Work
Assert-Driver (!$state.Phase -and $state.Retry.Count -eq 1 -and $ui.Status.Text -match 'Установлено: 0. Ошибок: 2') 'False success or restart'
Click-Button $ui.Install
Assert-Driver ($state.Pending.Count -eq 1 -and $state.Pending[0].Device.Key -eq 'one' -and $state.Phase -eq 'confirm') 'Retry included an unsafe target'
Click-Button $ui.Cancel
Assert-Driver (!$state.Busy -and $ui.Install.IsEnabled) 'Cancelled retry started work'
Click-Button $ui.Install
Click-Button $ui.Accept
Finish-Work
Assert-Driver ($state.Labels['one'].Text -match 'не изменился' -and $ui.Status.Text -match 'Ошибок: 1') 'Retry did not report the new result'

# Simulate Wi-Fi disappearing on the first launch, as it can during a network update.
$sim = @{ Exit=0; Launches=0; Downloads=0; Denied=0; Code=0; FailDownload=$false }
function Start-Sleep($Milliseconds) { $sim.Waited += $Milliseconds }
function New-DriverLog {
    $sim.Log = [IO.StringWriter]::new()
    return $sim.Log
}
function Get-Hardware {
    $snapshot = $pc.PSObject.Copy()
    if ($sim.Launches) {
        $sim.Reads++
        if ($sim.Transient -and $sim.Reads -eq 1) { throw 'Temporary inventory error' }
        if ($sim.Absent -and $sim.Reads -eq 1) { $snapshot.Devices=@(); return $snapshot }
    }
    $snapshot.Devices = @(foreach ($entry in $pc.Devices) {
        $copy = $entry.PSObject.Copy()
        if ($sim.Updated -contains $entry.Key -and $sim.Reads -gt $sim.Delay) {
            $copy.Version = '1.0.0.10'
            $copy.Code = $sim.Code
            if ($sim.WrongId) { $copy.Ids=@('PCI\OTHER') }
        }
        $copy
    })
    return $snapshot
}
function Save-Driver($item,$dest,$queue) {
    if ($sim.Launches -or $sim.FailDownload) { throw [Net.WebException]::new('Offline') }
    $sim.Downloads++
    [IO.File]::WriteAllText($dest,'fixture')
}
function Assert-DriverSignature($path,$hash) {
    if ([IO.File]::ReadAllText($path) -ne 'fixture') { throw 'Fixture mismatch' }
}
function Start-DriverPackage($path) {
    if ($sim.Denied) { throw [ComponentModel.Win32Exception]::new($sim.Denied) }
    $sim.Launches++
    if ($targets.Device.Key -contains 'one') { $sim.Updated += @('one') }
    return $sim.Exit
}
function Invoke-Simulation($targets) {
    $sim.Reads=0
    $sim.Waited=0
    $sim.Updated=@()
    $sim.Launches=0
    $sim.Downloads=0
    $q=[Collections.Concurrent.ConcurrentQueue[object]]::new()
    Install-DriverSelection $targets $q
}
$sim.Delay=2
$run=Invoke-Simulation @($offers[1])
Assert-Driver ($run.Completed -eq 1 -and !$run.Failed -and !$run.Restart -and $sim.Launches -eq 1 -and
    $sim.Reads -eq 3 -and $sim.Waited -gt 0) 'Old version briefly visible after successful install'
$sim.Delay=0
foreach ($issue in 'Absent','Transient') {
    $sim[$issue]=$true
    $run=Invoke-Simulation @($offers[1])
    Assert-Driver ($run.Completed -eq 1 -and $sim.Reads -eq 2 -and $sim.Launches -eq 1) "Did not recover from $issue"
    $sim[$issue]=$false
}
$sim.Delay=99
$run=Invoke-Simulation @($offers[1])
Assert-Driver (!$run.Completed -and $run.Failed -eq 1 -and $run.Retry.Count -eq 1 -and !$run.Restart -and
    $sim.Waited -ge 25000 -and $sim.Waited -le 30000 -and $sim.Launches -eq 1) 'Unbounded wait or false success'
$sim.Exit=3010
$run=Invoke-Simulation @($offers[1])
Assert-Driver ($run.Pending -eq 1 -and $run.Restart -and !$run.Completed -and !$sim.Waited) 'Waited for a reboot-dependent driver'
$sim.Exit=1603
$run=Invoke-Simulation @($offers[1])
Assert-Driver ($run.Failed -eq 1 -and !$sim.Reads -and !$sim.Waited -and !$run.Restart) 'Polled after a failed installer'
$sim.Exit=0
$sim.Delay=0
$sim.WrongId=$true
$run=Invoke-Simulation @($offers[1])
Assert-Driver ($run.Failed -eq 1 -and !$run.Completed -and !$sim.Waited) 'Different hardware accepted'
$sim.WrongId=$false
$run=Invoke-Simulation @($offers[1])
Assert-Driver ($run.Completed -eq 1 -and !$sim.Waited) 'Already confirmed driver delayed'
& {
    $pc=$dell
    foreach ($code in 0,1,2,3,4,5,6,8,9999) {
        $sim.Exit=$code
        $run=Invoke-Simulation $dellOffers
        Assert-Driver ($run.Completed -eq [int]($code -in 0,2,6) -and $run.Restart -eq ($code -eq 2) -and
            $run.Restarting -eq ($code -eq 6)) "Dell exit code $code"
    }
    $pc=$lenovo
    $sim.Exit=259
    $run=Invoke-Simulation $lo
    Assert-Driver ($run.Completed -eq 1 -and $run.Failed -eq 1 -and !$run.Restart -and $sim.Launches -eq 1) 'Lenovo requires post-install version check'
    $sim.Exit=0
}
$run=Invoke-Simulation @($offers[1],$offers[0])
Assert-Driver ($sim.Downloads -eq 2 -and $sim.Launches -eq 2) 'Network needed after first installer launch'
Assert-Driver ($run.Completed -eq 1 -and $run.Failed -eq 1 -and !$run.Restart) 'Mixed result requested a restart'
Assert-Driver ($sim.Log.ToString() -match 'ExitCode=0' -and $sim.Log.ToString() -match 'PnP=0 Version=1.0.0.10') 'Missing verification log'
$shared=$offers[0].PSObject.Copy()
$shared.Hash=$offers[1].Hash
$run=Invoke-Simulation @($offers[1],$shared)
Assert-Driver ($sim.Downloads -eq 1 -and $sim.Launches -eq 1 -and $run.Completed -eq 1 -and $run.Failed -eq 1) 'Shared package must verify each device'
$pc.Devices=@($device)
$run=Invoke-Simulation @($offers[1],$shared)
Assert-Driver (!$sim.Launches -and $run.Failed -eq 2 -and !$run.Retry.Count) 'Unverified secondary device'
$pc.Devices=@($device,$missing,$unknown)
$sim.FailDownload=$true
$run=Invoke-Simulation $offers
Assert-Driver (!$sim.Launches -and $run.Retry.Count -eq 2 -and !$run.Restart -and $sim.Log.ToString() -match 'Offline') 'Disconnected download'
$sim.FailDownload=$false
foreach ($denied in 5,740,1223,193) {
    $sim.Denied=$denied
    $run=Invoke-Simulation @($offers[1])
    Assert-Driver (!$run.Completed -and $run.Failed -eq 1 -and !$run.Restart -and $sim.Log.ToString() -match "Win32=$denied") 'Elevation or invalid image'
    Assert-Driver ($run.Retry.Count -eq [int]($denied -ne 193)) 'Wrong retry policy'
}
$sim.Denied=0
foreach ($exitCode in 4,8,1618,1633,1641,3010,9999) {
    $sim.Exit=$exitCode
    $run=Invoke-Simulation @($offers[1])
    Assert-Driver ($run.Restart -eq ($exitCode -in 8,3010) -and $run.Restarting -eq ($exitCode -eq 1641)) "Restart code $exitCode"
    Assert-Driver ($run.Completed -eq [int]($exitCode -in 3010,1641) -and $run.Failed -eq [int]($exitCode -notin 3010,1641)) "Exit code $exitCode"
}
$sim.Exit=0
$sim.Code=14
$run=Invoke-Simulation @($offers[1])
Assert-Driver ($run.Restart -and $run.Pending -eq 1 -and !$run.Completed) 'Device requires restart'
$sim.Code=10
$run=Invoke-Simulation @($offers[1])
Assert-Driver (!$run.Restart -and !$run.Completed -and $run.Failed -eq 1) 'Faulted device reported installed'
