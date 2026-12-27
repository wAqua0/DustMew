# Embedded in RustMew. The worker runs off the WPF dispatcher.
$driverEngine = {
    $ErrorActionPreference = 'Stop'

    function Get-Hardware([string[]]$verifyKeys) {
        $query = @{}
        if ($verifyKeys) {
            # Match the original device instances, not other devices with the same driver.
            $clauses = foreach ($key in $verifyKeys) {
                $escaped = $key.Replace('\','\\').Replace("'","\'")
                "DeviceID='$escaped'"
            }
            $query.Filter = '(' + ($clauses -join ' OR ') + ')'
            $query.OperationTimeoutSec = 5
        }
        $signed = @{}
        foreach ($d in Get-CimInstance Win32_PnPSignedDriver @query -Property DeviceID,DriverVersion,DriverDate,InfName) {
            if ($d.DeviceID) { $signed[$d.DeviceID] = $d }
        }
        $query.Filter = if ($verifyKeys) { "Present=True AND $($query.Filter)" } else { 'Present=True' }
        $devices = foreach ($p in Get-CimInstance Win32_PnPEntity @query -Property Name,PNPClass,HardwareID,DeviceID,ConfigManagerErrorCode) {
            $d = $signed[$p.DeviceID]
            $missing = $p.ConfigManagerErrorCode -eq 28
            if (!$missing -and $p.DeviceID -match '^(SWD|ROOT|HTREE)\\') { continue }
            $name = $p.Name
            if (!$name) { $name = @($p.HardwareID)[0] }
            if (!$name) { $name = 'Неизвестное устройство' }
            [pscustomobject]@{
                Key = $p.DeviceID
                Ids = @($p.HardwareID)
                Name = $name
                Class = $p.PNPClass
                Code = $p.ConfigManagerErrorCode
                Missing = $missing -or ($p.PNPClass -eq 'Display' -and $d.InfName -eq 'basicdisplay.inf')
                Version = $d.DriverVersion
                InfName = $d.InfName
                Date = $d.DriverDate
            }
        }
        if ($verifyKeys) { return [pscustomobject]@{ Devices=@($devices) } }
        $pc = Get-CimInstance Win32_ComputerSystem -Property Manufacturer,Model,PCSystemType,SystemSKUNumber,NumberOfProcessors
        $board = Get-CimInstance Win32_BaseBoard -Property Product,Manufacturer | Select-Object -First 1
        $cpu = Get-CimInstance Win32_Processor -Property Name,Architecture | Select-Object -First 1
        $os = Get-CimInstance Win32_OperatingSystem -Property Caption,BuildNumber,ProductType,OperatingSystemSKU
        [pscustomobject]@{
            Maker = $pc.Manufacturer
            Model = $pc.Model
            Sku = $pc.SystemSKUNumber
            Edition = $os.OperatingSystemSKU
            Bios = $(if ($pc.Manufacturer -eq 'LENOVO') {
                (Get-CimInstance Win32_BIOS -Property SMBIOSBIOSVersion -ErrorAction SilentlyContinue).SMBIOSBIOSVersion
            })
            Board = $board.Product
            BoardMaker = $board.Manufacturer
            Laptop = $pc.PCSystemType -eq 2
            Cpu = $cpu.Name.Trim()
            PhysicalProcessors = $pc.NumberOfProcessors
            Gpu = (@($devices | Where-Object Class -eq Display).Name -join ', ')
            Windows = $os.Caption
            Build = [int]$os.BuildNumber
            X64 = $cpu.Architecture -eq 9 -and $os.ProductType -eq 1 -and [Environment]::Is64BitOperatingSystem
            Devices = @($devices)
        }
    }

    function Get-AsusModel($pc) {
        if ($pc.Maker -notmatch '^(ASUSTeK COMPUTER INC\.?|ASUS)$' -or
            $pc.BoardMaker -notmatch '^(ASUSTeK COMPUTER INC\.?|ASUS)$' -or
            $pc.Board -notmatch '^[A-Za-z0-9][A-Za-z0-9._ -]{1,63}$') { return }
        # A board shared by unrelated laptop models is not sufficient.
        if ($pc.Laptop -and $pc.Model -notmatch ('(?<![A-Z0-9])' + [regex]::Escape($pc.Board) + '(?![A-Z0-9])')) { return }
        return $pc.Board
    }

    function Get-LenovoModel($pc) {
        if ($pc.Maker -eq 'LENOVO' -and $pc.Model -match '^([A-Z0-9]{4})[A-Z0-9]{0,8}\z' -and $pc.Bios) {
            return $Matches[1].ToUpperInvariant()
        }
    }

    function Open-DriverResponse([uri]$uri) {
        if ($uri.Scheme -ne 'https' -or !$uri.IsDefaultPort -or $uri.UserInfo -or
            $uri.Host -notin 'www.asus.com','dlcdnets.asus.com','download.lenovo.com','hpia.hpcloud.hp.com','ftp.hp.com','downloads.dell.com') { throw 'Недопустимый источник.' }
        $request = [Net.HttpWebRequest]::Create($uri)
        $request.AllowAutoRedirect = $false
        $request.Timeout = 20000
        $request.ReadWriteTimeout = 30000
        $response = $request.GetResponse()
        if ($response.StatusCode -ne 200) { $response.Dispose(); throw 'Источник недоступен.' }
        return $response
    }

    function Read-AsusJson($url) {
        $response = Open-DriverResponse $url
        try {
            $reader = [IO.StreamReader]::new($response.GetResponseStream(), [Text.Encoding]::UTF8)
            $json = $reader.ReadToEnd() | ConvertFrom-Json
            if ($json.Status -ne 'SUCCESS' -or !$json.Result.Obj) { throw 'Нет каталога для этой модели.' }
            return $json.Result
        } finally { $response.Dispose() }
    }

    function Get-AsusCatalog($pc, $model) {
        $edition = if ($pc.Build -ge 22000) { '11' } else { '10' }
        $query = 'website=ru&model=' + [uri]::EscapeDataString($model.ToLowerInvariant()) + '&pdhashedid=&pdid=99999&cpu='
        $os = Read-AsusJson "https://www.asus.com/support/api/product.asmx/GetPDOS?$query&siteID=www&sitelang="
        $ids = @($os.Obj | Where-Object { $_.Name -eq "Windows $edition 64-bit" -and $_.Id -match '^\d+$' })
        if ($ids.Count -ne 1) { throw 'ASUS не предлагает драйверы для этой версии Windows.' }
        $id = $ids[0].Id
        Read-AsusJson "https://www.asus.com/support/webapi/ProductV2/GetPDDrivers?$query&osid=$id&siteID=www&sitelang="
    }

    function Test-AsusPackage($file, $build) {
        $path = $file.DownloadUrl.Global
        if ($file.IsRelease -ne '1' -or $file.sha256 -notmatch '^[a-f0-9]{64}\z' -or
            $path -cnotmatch '^/pub/ASUS/(?:[A-Za-z0-9_-]+/)+[A-Za-z0-9_-][A-Za-z0-9_.-]*\.exe\z' -or
            $path -match 'bios|firmware|/raid_|/flash' -or
            [string]$file.Ac_power -ne 'False' -or [string]$file.comboPackage -ne 'False') { return $false }
        $leaf = [IO.Path]::GetFileName($path)
        if ($file.ExeModule -ne "$leaf%%/SUPPRESSMSGBOXES /VERYSILENT /NORESTART") { return $false }
        if ($file.Description -notmatch 'Windows (10|11) 64-bit (2\dH[12])\b') { return $false }
        $min = @{ '11-21H2'=22000; '11-22H2'=22621; '11-23H2'=22631; '11-24H2'=26100; '11-25H2'=26200
                  '10-20H2'=19042; '10-21H1'=19043; '10-21H2'=19044; '10-22H2'=19045 }["$($Matches[1])-$($Matches[2])"]
        return $min -and $build -ge $min -and (($build -ge 22000) -eq ($Matches[1] -eq '11'))
    }

    function Get-DeviceIndex($pc) {
        $index = @{}
        foreach ($device in $pc.Devices) {
            foreach ($id in $device.Ids) {
                if ($id -match '^(PCI|USB|ACPI|HID|HDAUDIO|INTELAUDIO|I2C)\\') { $index[$id] += @($device) }
            }
        }
        return $index
    }

    function Get-DriverPackageKind([string]$title, [string]$filename) {
        # Use the package identity only. Descriptions can link to optional Store apps.
        # These labels never grant trust or supply switches to an elevated process.
        $name = ("$title $filename" -replace '[_-]+',' ' -replace '\s+',' ').Trim()
        if ($name -match 'MyASUS|Lenovo ?(Commercial ?)?Vantage|HP ?Support ?Assistant|SupportAssist|Dell Command (Update|Configure)|Armoury Crate (&|Installer)|Microsoft Store' -or
            $name -match '\bdrivers? (and|with|\+|&|/) (applications?|apps?|software|utilities|utility|control panel|suite)\b' -or
            $name -match '\b(software|applications?|utilities) (and|&|\+) drivers?\b|драйвер\w* (и|с|\+) (приложени|утилит|ПО\b)') {
            return 'Companion'
        }
        if ($name -match '\bdrivers? only\b|\bonly drivers?\b|\bтолько драйвер\w*\b') { return 'DriverOnly' }
        return 'Standard'
    }

    function Test-DriverUpgrade($device, $next, $date, $prev, $kind) {
        if ($kind -eq 'Companion') { return $false }
        if ($device.Code -notin 0,28 -or $device.Class -eq 'Firmware') { return $false }
        if (!$device.Missing) {
            $old = $device.Version -as [version]
            if (!$old -or !$device.Date -or $old -ge $next -or $device.Date.ToUniversalTime().Date -gt $date) { return $false }
        }
        if ($prev -and $prev.Kind -ne $kind) { return $kind -eq 'DriverOnly' }
        return !$prev -or $prev.Date -lt $date -or ($prev.Date -eq $date -and $prev.Version -lt $next)
    }

    function Find-AsusDrivers($pc, $catalog) {
        $model = Get-AsusModel $pc
        if (!$model -or !$pc.X64 -or $pc.Build -lt 19042 -or $catalog.Model -ne $model) { throw 'Модель или система не совпадает с каталогом ASUS.' }
        $index = Get-DeviceIndex $pc
        $best = @{}
        foreach ($group in $catalog.Obj) {
            if ($group.Name -notin 'Networking','Chipset','Graphics','Audio','Bluetooth','Pointing Device','Camera','Card Reader','Software and Utility') { continue }
            foreach ($file in $group.Files) {
                if (!(Test-AsusPackage $file $pc.Build)) { continue }
                if ($group.Name -eq 'Software and Utility' -and $file.ExeModule -notmatch '^(ASUSSystemControlInterface|ArmouryCrateControlInterface)') { continue }
                $kind = Get-DriverPackageKind $file.Title ([IO.Path]::GetFileName($file.DownloadUrl.Global))
                foreach ($inf in $file.HardwareInfoList) {
                    if (!$inf.hardwareid -or !$index.ContainsKey($inf.hardwareid)) { continue }
                    $next = $inf.version -as [version]
                    $date = [datetime]::MinValue
                    if (!$next -or $next.Revision -lt 0 -or ![datetime]::TryParseExact($inf.date,'MM-dd-yyyy',
                        [Globalization.CultureInfo]::InvariantCulture,[Globalization.DateTimeStyles]::None,[ref]$date)) { continue }
                    foreach ($device in $index[$inf.hardwareid]) {
                        if (!(Test-DriverUpgrade $device $next $date $best[$device.Key] $kind)) { continue }
                        $best[$device.Key] = [pscustomobject]@{
                            Vendor = 'ASUS'
                            Kind = $kind
                            Device = $device
                            Hardware = $inf.hardwareid
                            Version = $next
                            Date = $date
                            Path = $file.DownloadUrl.Global
                            Hash = $file.sha256
                            Model = $model
                            Build = $pc.Build
                        }
                    }
                }
            }
        }
        $best.Values | Sort-Object @{Expression={$_.Device.Missing};Descending=$true}, @{Expression={$_.Device.Name}}
    }

    function Read-LenovoXml([byte[]]$bytes, $hash) {
        $stream = [IO.MemoryStream]::new($bytes,$false)
        try {
            if ($hash -and (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash -ne $hash) {
                throw 'Не совпадает SHA-256 описания драйвера.'
            }
            $stream.Position = 0
            $settings = [Xml.XmlReaderSettings]::new()
            $settings.DtdProcessing = 'Prohibit'
            $settings.XmlResolver = $null
            $settings.MaxCharactersInDocument = 1MB
            $reader = [Xml.XmlReader]::Create($stream,$settings)
            $doc = [Xml.XmlDocument]::new()
            $doc.XmlResolver = $null
            try { $doc.Load($reader) } finally { $reader.Dispose() }
            return $doc
        } finally { $stream.Dispose() }
    }

    function Get-LenovoCatalog($pc) {
        $model = Get-LenovoModel $pc
        if (!$model -or !$pc.X64 -or $pc.Build -lt 19042) { throw 'Неизвестная модель или система Lenovo.' }
        $os = if ($pc.Build -ge 22000) { 'Win11' } else { 'Win10' }
        Add-Type -AssemblyName System.Net.Http
        $handler = [Net.Http.HttpClientHandler]::new()
        $handler.AllowAutoRedirect = $false
        $client = [Net.Http.HttpClient]::new($handler)
        $client.Timeout = [timespan]::FromSeconds(12)
        $client.MaxResponseContentBufferSize = 1MB
        try {
            $uri = "https://download.lenovo.com/catalog/$($model)_$os.xml"
            $catalog = Read-LenovoXml $client.GetByteArrayAsync($uri).GetAwaiter().GetResult()
            $entries = $catalog.SelectNodes('/packages/package')
            if (!$entries.Count -or $entries.Count -gt 256) { throw 'Каталог Lenovo недоступен.' }
            $partial = $false
            # Fetch a few package descriptions at a time, never an installer during a scan.
            $packages = for ($i=0; $i -lt $entries.Count; $i+=6) {
                $batch = foreach ($entry in $entries[$i..([math]::Min($i+5,$entries.Count-1))]) {
                    if ($entry.category -match 'BIOS|Firmware|Software|RAID' -or $entry.SelectSingleNode('oslangs').InnerText) { continue }
                    if ($entry.location -cnotmatch '^https://download\.lenovo\.com/pccbbs/(?:[A-Za-z0-9_-]+/)+[A-Za-z0-9_-][A-Za-z0-9_.-]*\.xml\z' -or
                        $entry.checksum.type -ne 'sha256' -or $entry.checksum.InnerText -notmatch '^[a-f0-9]{64}\z') {
                        $partial = $true
                        continue
                    }
                    @{ Entry=$entry; Request=$client.GetByteArrayAsync($entry.location) }
                }
                foreach ($job in $batch) {
                    try {
                        $xml = Read-LenovoXml $job.Request.GetAwaiter().GetResult() $job.Entry.checksum.InnerText
                        if (!$xml.Package) { throw 'Нет описания пакета.' }
                        @{ Package=$xml.Package; Location=$job.Entry.location }
                    } catch { $partial = $true }
                }
            }
            return @{ Model=$model; OS=$os; Packages=@($packages); Partial=$partial }
        } finally { $client.Dispose() }
    }

    function Test-LenovoRule($rule, $pc, $device, $os, $depth=0) {
        if ($depth -gt 10 -or $rule.HasAttributes) { return $false }
        $children = $rule.SelectNodes('*')
        switch ($rule.LocalName) {
            'And' {
                foreach ($child in $children) {
                    if (!(Test-LenovoRule $child $pc $device $os ($depth+1))) { return $false }
                }
                return $children.Count -gt 0
            }
            'Or' {
                foreach ($child in $children) {
                    if (Test-LenovoRule $child $pc $device $os ($depth+1)) { return $true }
                }
                return $false
            }
            '_Bios' {
                foreach ($level in $rule.SelectNodes('Level')) {
                    if ($level.InnerText -match '^([A-Z0-9]{4,12})\*\z' -and $pc.Bios -like "$($Matches[1])*") { return $true }
                }
                return $false
            }
            '_PnPID' { return $device.Ids -contains $rule.InnerText }
            '_OS' { return $rule.SelectNodes('OS').InnerText -contains $os }
            '_CPUAddressWidth' { return $rule.AddressWidth -eq '64' -and $pc.X64 }
            '_WindowsBuildVersion' { return $rule.Version -match '^(\d{5})\^\z' -and $pc.Build -ge [int]$Matches[1] }
            default { return $false }
        }
    }

    function Find-LenovoDrivers($pc, $catalog) {
        $model = Get-LenovoModel $pc
        $os = if ($pc.Build -ge 22000) { 'Win11' } else { 'Win10' }
        if (!$model -or !$pc.X64 -or $pc.Build -lt 19042 -or $catalog.Model -ne $model -or $catalog.OS -ne $os) {
            throw 'Модель или система не совпадает с каталогом Lenovo.'
        }
        $index = Get-DeviceIndex $pc
        $best = @{}
        foreach ($entry in $catalog.Packages) {
            $p = $entry.Package
            if (!$p -or $p.Vendor -ne 'Lenovo' -or $p.hide -ne 'False' -or $p.PackageType.type -ne '2' -or
                $p.Reboot.type -notin '0','3' -or $p.DetectVersion.type -ne 'Inf' -or $p.Install.type -ne 'cmd' -or
                $p.SelectNodes('DetectInstall/*').Count -ne 1 -or !$p.DetectInstall._Driver -or
                $p.SelectNodes('Dependencies/*').Count -ne 1 -or !$p.Dependencies.And -or
                !$p.SelectSingleNode('Dependencies/And/_Bios') -or $p.SelectNodes('Dependencies//_OS/OS').InnerText -notcontains $os -or
                !$p.SelectSingleNode('Dependencies/And/Or[_PnPID and not(*[not(self::_PnPID)])]') -or
                $p.SelectNodes('Files/Installer/File').Count -ne 1 -or $p.SelectNodes('Install/Cmdline').Count -ne 1) { continue }
            $file = $p.Files.Installer.File
            if ($file.Name -notmatch '^[a-z0-9][a-z0-9_-]*\.exe\z' -or $file.CRC -notmatch '^[a-f0-9]{64}\z' -or
                $file.Size -notmatch '^\d{1,10}\z' -or [long]$file.Size -le 0 -or [long]$file.Size -gt 3GB) { continue }
            # Match known layouts only. Never execute commands from OEM XML or extracted helpers.
            $cmd = $p.Install.Cmdline.InnerText
            $direct = "%PACKAGEPATH%\$($file.Name)"
            $wizard = $cmd -eq '%PACKAGEPATH%\driversetup.exe /verysilent' -and
                $p.ManualInstall.Cmdline.InnerText -eq '%PACKAGEPATH%\driversetup.exe' -and
                $p.ExtractCommand -eq ($file.Name + ' /VERYSILENT /DIR=%PACKAGEPATH% /EXTRACT="YES"')
            if (!$wizard -and $cmd -notin "$direct /verysilent /DIR=%PACKAGEPATH%\tmp",
                "$direct /SP- /VERYSILENT /NORESTART /SUPPRESSMSGBOXES",
                "$direct /SP- /VERYSILENT /NORESTART /SUPPRESSMSGBOXES /DIR=%PACKAGEPATH%\tmp") { continue }
            $driver = $p.DetectInstall._Driver
            $kind = Get-DriverPackageKind ($p.SelectSingleNode('Title').InnerText) $file.Name
            if ($driver.Version -notmatch '^(\d+\.\d+\.\d+\.\d+)\^\z') { continue }
            $next = $Matches[1] -as [version]
            $date = [datetime]::MinValue
            if (!$next -or ![datetime]::TryParseExact($driver.Date,'yyyy-MM-dd',
                [Globalization.CultureInfo]::InvariantCulture,[Globalization.DateTimeStyles]::None,[ref]$date)) { continue }
            foreach ($id in $driver.SelectNodes('HardwareID')) {
                if (!$index.ContainsKey($id.InnerText)) { continue }
                foreach ($device in $index[$id.InnerText]) {
                    if (!(Test-DriverUpgrade $device $next $date $best[$device.Key] $kind) -or
                        !(Test-LenovoRule $p.Dependencies.And $pc $device $os)) { continue }
                    $best[$device.Key] = [pscustomobject]@{
                        Vendor='Lenovo'; Device=$device; Hardware=$id.InnerText; Version=$next; Date=$date; Kind=$kind
                        Model=$model; Machine=$pc.Model; Bios=$pc.Bios; Build=$pc.Build; Wizard=$wizard
                        Allow259=($p.Install.rc -split ',') -contains '259'
                        Path=[uri]::new([uri]$entry.Location,$file.Name).AbsolutePath; Hash=$file.CRC; Size=[long]$file.Size
                    }
                }
            }
        }
        $best.Values | Sort-Object @{Expression={$_.Device.Missing};Descending=$true}, @{Expression={$_.Device.Name}}
    }

    function Assert-Publisher($path, $publisher) {
        $signature = Get-AuthenticodeSignature -LiteralPath $path
        if (!$publisher -or $signature.Status -ne 'Valid' -or
            $signature.SignerCertificate.GetNameInfo('SimpleName',$false) -ne $publisher) {
            throw "Не подтверждена подпись $publisher."
        }
    }

    function Read-SignedCatalog($url, $name, $publisher) {
        $dir = [IO.Path]::Combine([IO.Path]::GetTempPath(), 'RustMew-' + [guid]::NewGuid().ToString('N'))
        $cab = [IO.Path]::Combine($dir,'catalog.cab')
        $xml = [IO.Path]::Combine($dir,'catalog.xml')
        [void][IO.Directory]::CreateDirectory($dir)
        try {
            $response = Open-DriverResponse $url
            try {
                $inputStream = $response.GetResponseStream()
                $output = [IO.File]::Open($cab,'CreateNew','Write','None')
                try {
                    $buffer = [byte[]]::new(65536)
                    while (($n = $inputStream.Read($buffer,0,$buffer.Length)) -gt 0) {
                        if ($output.Length + $n -gt 16MB) { throw 'Слишком большой каталог.' }
                        $output.Write($buffer,0,$n)
                    }
                } finally { $output.Dispose() }
            } finally { $response.Dispose() }
            $lock = [IO.File]::OpenRead($cab)
            try {
                Assert-Publisher $cab $publisher
                & ([IO.Path]::Combine([Environment]::SystemDirectory,'expand.exe')) $cab "-F:$name.xml" $xml | Out-Null
                if ($LASTEXITCODE -ne 0) { throw 'Не удалось прочитать каталог.' }
            } finally { $lock.Dispose() }
            $settings = [Xml.XmlReaderSettings]::new()
            $settings.DtdProcessing = 'Prohibit'
            $settings.XmlResolver = $null
            $settings.MaxCharactersInDocument = 64MB
            $reader = [Xml.XmlReader]::Create($xml,$settings)
            $doc = [Xml.XmlDocument]::new()
            $doc.XmlResolver = $null
            try { $doc.Load($reader) } finally { $reader.Dispose() }
            return $doc
        } finally {
            [IO.File]::Delete($cab)
            [IO.File]::Delete($xml)
            [IO.Directory]::Delete($dir)
        }
    }

    function Get-HpModel($pc) {
        if ($pc.Maker -in 'HP','Hewlett-Packard' -and $pc.Board -match '^[0-9A-F]{4}\z' -and $pc.Model) {
            return $pc.Board.ToLowerInvariant()
        }
    }

    function Get-HpCatalog($pc) {
        $model = Get-HpModel $pc
        $release = @{19042='10.0.2009';19043='10.0.21h1';19044='10.0.21h2';19045='10.0.22h2'
            22000='11.0.21h2';22621='11.0.22h2';22631='11.0.23h2';26100='11.0.24h2';26200='11.0.25h2'}[$pc.Build]
        if (!$model -or !$pc.X64 -or !$release) { throw 'Нет каталога для этой модели и версии Windows.' }
        $name = "$($model)_64_$release"
        Read-SignedCatalog "https://hpia.hpcloud.hp.com/ref/$model/$name.cab" $name 'HP Inc.'
    }

    function Find-HpDrivers($pc, $catalog) {
        $model = Get-HpModel $pc
        $system = $catalog.ImagePal.SystemInfo.System
        if (!$model -or !$pc.X64 -or $system.SystemID -ne $model -or ($system.ProductName -split ',\s*') -notcontains $pc.Model -or
            $system.OSArchitecture -ne '64-bit' -or $system.OSBuildNumber -ne [string]$pc.Build) { throw 'Каталог HP не подходит.' }
        $index = Get-DeviceIndex $pc
        $best = @{}
        $packages = @{}
        foreach ($p in $catalog.ImagePal.Solutions.UpdateInfo) {
            if ($p.Id -notmatch '^sp\d+\z' -or $p.Category -notmatch '^Driver - ' -or $p.Name -match 'BIOS|firmware|RAID|flash' -or
                $p.Url -notmatch '^ftp\.hp\.com/pub/softpaq/sp\d+-\d+/(sp\d+)\.exe\z' -or $Matches[1] -ne $p.Id -or
                $p.SHA256 -notmatch '^[a-f0-9]{64}\z' -or $p.Size -notmatch '^[1-9]\d{0,9}\z' -or [long]$p.Size -gt 3GB) { continue }
            $packages[$p.Id] = $p
        }
        foreach ($row in $catalog.ImagePal.Devices.Device) {
            $id = $row.DeviceId
            if (!$id -or !$index.ContainsKey($id) -or $row.ClassName -eq 'Firmware' -or
                $row.SelectNodes('Solutions/UpdateInfo').Count -ne 1 -or $row.Solutions.UpdateInfo.HasChildNodes) { continue }
            $p = $packages[[string]$row.Solutions.UpdateInfo.IdRef]
            $next = $row.DriverVersion -as [version]
            $date = [datetime]::MinValue
            if (!$p -or !$next -or $next.Revision -lt 0 -or $next -ne ($p.Version -as [version]) -or
                ![datetime]::TryParseExact($row.DriverDate,'MM/dd/yyyy',[Globalization.CultureInfo]::InvariantCulture,
                [Globalization.DateTimeStyles]::None,[ref]$date)) { continue }
            $kind = Get-DriverPackageKind $p.Name $p.Id
            foreach ($device in $index[$id]) {
                if (!(Test-DriverUpgrade $device $next $date $best[$device.Key] $kind)) { continue }
                $best[$device.Key] = [pscustomobject]@{
                    Vendor='HP'; Device=$device; Hardware=$id; Version=$next; Date=$date; Wizard=$true; Kind=$kind
                    Model=$model; Machine=$pc.Model; Build=$pc.Build; Path=([uri]("https://" + $p.Url)).AbsolutePath
                    Hash=$p.SHA256; Size=[long]$p.Size
                }
            }
        }
        $best.Values | Sort-Object @{Expression={$_.Device.Missing};Descending=$true}, @{Expression={$_.Device.Name}}
    }

    function Get-DellModel($pc) {
        if ($pc.Maker -in 'Dell Inc.','Dell','Dell Computer Corporation' -and $pc.Model -and $pc.Sku -match '^[A-F0-9]{4}\z') {
            return $pc.Sku.ToUpperInvariant()
        }
    }

    function Find-DellDrivers($pc, $catalog) {
        $model = Get-DellModel $pc
        $edition = if ($pc.Edition -in 48,49) { 'P4' } elseif ($pc.Edition -in 98,99,100,101) { 'H4' }
        if (!$model -or !$pc.X64 -or $pc.Build -lt 19042 -or !$edition -or $catalog.Manifest.baseLocation -ne 'downloads.dell.com') {
            throw 'Каталог Dell не подходит.'
        }
        $osCode = if ($pc.Build -ge 22000) { "W21$edition" } else { "W10$edition" }
        $best = @{}
        # Windows can include revision and subsystem suffixes even for a generic PCI match.
        $index = @{}
        foreach ($device in $pc.Devices) {
            foreach ($id in $device.Ids) {
                if ($id -match '^(PCI\\VEN_[A-F0-9]{4}&DEV_[A-F0-9]{4})(&SUBSYS_[A-F0-9]{8})?(?:&|$)') {
                    $pair = @{ Device=$device; Hardware=$id }
                    $index[$Matches[1]] += @($pair)
                    if ($Matches[2]) { $index[$Matches[1]+$Matches[2]] += @($pair) }
                }
            }
        }
        $query = "/Manifest/SoftwareComponent[ComponentType/@value='DRVR' and @packageType='LW64' and SupportedSystems/Brand/Model/@systemID='$model' and SupportedOperatingSystems/OperatingSystem[@osArch='x64' and @osCode='$osCode']]"
        foreach ($p in $catalog.SelectNodes($query)) {
            if ($p.path -notmatch '^FOLDER[A-Z0-9]+/\d+/[A-Z0-9_-][A-Z0-9_.-]*_WIN64_[A-Z0-9_.-]+\.exe\z' -or
                $p.path -match 'firmware|BIOS|RAID|flash' -or $p.size -notmatch '^[1-9]\d{0,9}\z' -or [long]$p.size -gt 3GB -or
                $p.SelectSingleNode('.//Dependency') -or !$p.Name.Display.InnerText) { continue }
            $next = $p.vendorVersion -as [version]
            $date = [datetime]::MinValue
            if (!$next -or $next.Revision -lt 0 -or ![datetime]::TryParseExact($p.releaseDate,'MMMM d, yyyy',
                [Globalization.CultureInfo]::InvariantCulture,[Globalization.DateTimeStyles]::None,[ref]$date)) { continue }
            $kind = Get-DriverPackageKind $p.Name.Display.InnerText ([IO.Path]::GetFileName($p.path))
            foreach ($pci in $p.SelectNodes('SupportedDevices/Device/PCIInfo')) {
                $id = "PCI\VEN_$($pci.vendorID)&DEV_$($pci.deviceID)"
                if ($pci.subDeviceID -or $pci.subVendorID) {
                    if ($pci.subDeviceID -notmatch '^[A-F0-9]{4}\z' -or $pci.subVendorID -notmatch '^[A-F0-9]{4}\z') { continue }
                    $id += "&SUBSYS_$($pci.subDeviceID)$($pci.subVendorID)"
                }
                foreach ($match in $index[$id]) {
                    $device = $match.Device
                    if (!(Test-DriverUpgrade $device $next $date $best[$device.Key] $kind)) { continue }
                    $best[$device.Key] = [pscustomobject]@{
                        Vendor='Dell'; Model=$model; Machine=$pc.Model; Edition=$pc.Edition; Build=$pc.Build
                        Device=$device; Hardware=$match.Hardware; Version=$next; Date=$date; Kind=$kind
                        Path='/'+$p.path; Size=[long]$p.size; Product=$p.Name.Display.InnerText
                    }
                }
            }
        }
        $best.Values | Sort-Object @{Expression={$_.Device.Missing};Descending=$true}, @{Expression={$_.Device.Name}}
    }

    function Get-DriverSupport($pc) {
        # A support page is not evidence that a specific package fits this PC.
        if ($pc.Maker -in 'Acer','Acer Inc.','Acer Incorporated') {
            $supportPage = 'https://www.acer.com/us-en/support/drivers-and-manuals'
            $url = $supportPage
            if ($pc.Model -match '^(Aspire|Nitro|Swift|TravelMate|Predator|Veriton|Extensa) [A-Z0-9][A-Z0-9 -]{1,48}\z') {
                $slug = $pc.Model -replace ' +','_'
                $url = "https://www.acer.com/us-en/support/product-support/$slug/downloads"
            }
            return @{ Vendor='Acer'; Url=$url; Home=$supportPage; Model=$pc.Model }
        }
        $makers = 'MSI','Micro-Star International Co., Ltd.','Micro-Star International Co., Ltd'
        if ($pc.Maker -in $makers -or (!$pc.Laptop -and $pc.BoardMaker -in $makers)) {
            $supportPage = 'https://www.msi.com/support/download/'
            $url = $supportPage
            $product = $pc.Model
            if (!$pc.Laptop -and $pc.BoardMaker -in $makers -and $pc.Board -match '^(.+?) \(MS-[A-Z0-9]{4}\)\z') {
                $product = $Matches[1]
                if ($product -match '^[A-Z0-9][A-Z0-9 -]{2,64}\z') {
                    $slug = $product -replace ' +','-'
                    $url = "https://www.msi.com/Motherboard/$slug/support"
                }
            }
            return @{ Vendor='MSI'; Url=$url; Home=$supportPage; Model=$product }
        }
    }

    function Get-DriverReport {
        $pc = Get-Hardware
        $model = Get-AsusModel $pc
        $updates = @()
        $note = 'Нет проверенного каталога для этой модели. Показаны устройства.'
        $vendor = 'ASUS'
        if (!$model) {
            $vendor = 'Lenovo'
            $model = Get-LenovoModel $pc
        }
        if (!$model) {
            $vendor = 'HP'
            $model = Get-HpModel $pc
        }
        if (!$model) {
            $vendor = 'Dell'
            $model = Get-DellModel $pc
        }
        if ($model -and $pc.X64 -and $pc.Build -ge 19042) {
            try {
                if ($vendor -eq 'Dell') {
                    $catalog = Read-SignedCatalog 'https://downloads.dell.com/catalog/CatalogPC.cab' 'CatalogPC' 'Dell Technologies Inc.'
                    $updates = @(Find-DellDrivers $pc $catalog)
                } elseif ($vendor -eq 'HP') {
                    $catalog = Get-HpCatalog $pc
                    $updates = @(Find-HpDrivers $pc $catalog)
                } elseif ($vendor -eq 'Lenovo') {
                    $catalog = Get-LenovoCatalog $pc
                    $updates = @(Find-LenovoDrivers $pc $catalog)
                } else {
                    $catalog = Get-AsusCatalog $pc $model
                    $updates = @(Find-AsusDrivers $pc $catalog)
                }
                $note = "$vendor  /  $model     •     Доступно обновлений: $($updates.Count)"
                if ($vendor -eq 'Lenovo' -and $catalog.Partial) { $note += ' (проверена часть каталога)' }
            } catch {
                $note = "Не удалось проверить каталог $vendor для этой модели и версии Windows."
            }
        }
        $support = if (!$model) { Get-DriverSupport $pc }
        if ($support) {
            $note = "$($support.Vendor)  /  Ручная проверка драйверов"
        }
        [pscustomobject]@{ Pc=$pc; Updates=$updates; Note=$note; Support=$support }
    }

    function Send-Status($queue, $item, $text, $percent = -1, $activity = '', $detail = '') {
        foreach ($target in $item) {
            $queue.Enqueue([pscustomobject]@{
                Key=$target.Device.Key; Name=$target.Device.Name; Text=$text
                Percent=$percent; Activity=$activity; Detail=$detail
            })
        }
    }

    function Save-Driver($item, $dest, $queue, $targets = $item) {
        $origin = switch ($item.Vendor) {
            'ASUS' { 'https://dlcdnets.asus.com' }
            'Lenovo' { 'https://download.lenovo.com' }
            'HP' { 'https://ftp.hp.com' }
            'Dell' { 'https://downloads.dell.com' }
            default { throw 'Недопустимый источник.' }
        }
        $response = Open-DriverResponse ($origin + $item.Path)
        try {
            $size = $response.ContentLength
            if ($size -le 0 -or $size -gt 3GB -or ($item.Size -and $size -ne $item.Size)) { throw 'Не удалось проверить размер файла.' }
            $stream = $response.GetResponseStream()
            $buffer = [byte[]]::new(131072)
            $output = [IO.File]::Open($dest,'CreateNew','Write','None')
            try {
                $last = -1
                while (($n = $stream.Read($buffer,0,$buffer.Length)) -gt 0) {
                    if ($output.Length + $n -gt $size) { throw 'Превышен размер файла драйвера.' }
                    $output.Write($buffer,0,$n)
                    $percent = [math]::Floor(100.0 * $output.Length / $size)
                    if ($last -ne $percent) {
                        $detail = '{0:N1} из {1:N1} МБ' -f ($output.Length / 1MB),($size / 1MB)
                        Send-Status $queue $targets "Загрузка   $percent%" $percent 'download' $detail
                        $last = $percent
                    }
                }
                if ($output.Length -ne $size) { throw 'Загрузка прервана.' }
            } finally { $output.Dispose() }
        } finally { $response.Dispose() }
    }

    function Assert-DriverSignature($path, $hash, $vendor, $item) {
        $publisher = @{ ASUS='ASUSTeK COMPUTER INC.'; Lenovo='Lenovo'; HP='HP Inc.'; Dell='Dell Technologies Inc.' }[$vendor]
        Assert-Publisher $path $publisher
        if ($vendor -eq 'Dell') {
            # CatalogPC has no SHA-256. Bind the signed DUP's identity to the signed catalog.
            $info = [Diagnostics.FileVersionInfo]::GetVersionInfo($path)
            if ($info.OriginalFilename.Trim() -ne 'DUPFramework.exe' -or ($info.ProductVersion.Trim() -as [version]) -ne $item.Version -or
                ($info.ProductName -replace '\s','') -ne ($item.Product -replace '\s','') -or
                [IO.FileInfo]::new($path).Length -ne $item.Size) { throw 'Пакет Dell не совпадает с каталогом.' }
        } elseif ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $hash) { throw 'Не совпадает SHA-256.' }
        # A signed Windows installer may itself be x86 on an x64 system.
        $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($path))
        try {
            if ($reader.ReadUInt16() -ne 0x5A4D) { throw 'Повреждён заголовок установщика.' }
            $reader.BaseStream.Position = 60
            $reader.BaseStream.Position = $reader.ReadUInt32()
            if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -notin 0x8664,0x14c) {
                throw 'Формат установщика не подходит для Windows x64.'
            }
        } finally { $reader.Dispose() }
    }

    function Confirm-DriverTarget($item, $pc) {
        $live = @($pc.Devices | Where-Object Key -eq $item.Device.Key)
        $match = switch ($item.Vendor) {
            'ASUS' { (Get-AsusModel $pc) -eq $item.Model }
            'Lenovo' { (Get-LenovoModel $pc) -eq $item.Model -and $pc.Model -eq $item.Machine -and $pc.Bios -eq $item.Bios }
            'HP' { (Get-HpModel $pc) -eq $item.Model -and $pc.Model -eq $item.Machine }
            'Dell' { (Get-DellModel $pc) -eq $item.Model -and $pc.Model -eq $item.Machine -and $pc.Edition -eq $item.Edition }
            default { $false }
        }
        if (!$match -or !$pc.X64 -or $pc.Build -ne $item.Build -or
            $live.Count -ne 1 -or $live[0].Ids -notcontains $item.Hardware -or $live[0].Class -eq 'Firmware' -or
            $live[0].Code -ne $item.Device.Code -or $live[0].Version -ne $item.Device.Version -or
            $live[0].Date -ne $item.Device.Date -or $live[0].Missing -ne $item.Device.Missing) {
            throw 'Устройство изменилось. Повторите проверку.'
        }
    }

    function Start-DriverPackage($path, $wizard, $vendor) {
        # Never pass catalog commands, paths or arbitrary switches to an elevated shell.
        $run = [Diagnostics.ProcessStartInfo]::new()
        $run.FileName = $path
        $run.WorkingDirectory = [IO.Path]::GetDirectoryName($path)
        # Inno Setup otherwise returns 0 even when it needs a restart.
        if ($vendor -eq 'Dell') {
            $run.Arguments = '/s'
        } elseif ($vendor -in 'ASUS','Lenovo') {
            $run.Arguments = '/NORESTART /RESTARTEXITCODE=3010'
            if (!$wizard) { $run.Arguments += ' /SUPPRESSMSGBOXES /VERYSILENT' }
        }
        $run.UseShellExecute = $true
        $run.Verb = 'runas'
        $process = [Diagnostics.Process]::Start($run)
        if (!$process) { throw 'Windows не запустила установщик.' }
        try {
            $process.WaitForExit()
            return $process.ExitCode
        } finally { $process.Dispose() }
    }

    function Export-DriverBackup {
        $root = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Slate\DriverBackups'
        $name = (Get-Date -Format 'yyyyMMdd-HHmmss') + '-' + [guid]::NewGuid().ToString('N').Substring(0,8)
        $path = Join-Path $root $name
        [void][IO.Directory]::CreateDirectory($path)
        $run = [Diagnostics.ProcessStartInfo]::new()
        $run.FileName = [IO.Path]::Combine([Environment]::SystemDirectory,'pnputil.exe')
        $run.WorkingDirectory = [Environment]::SystemDirectory
        $run.Arguments = '/export-driver * "' + $path + '"'
        $run.UseShellExecute = $true
        $run.Verb = 'runas'
        $run.WindowStyle = 'Hidden'
        $process = [Diagnostics.Process]::Start($run)
        if (!$process) { throw 'PnPUtil' }
        try {
            $process.WaitForExit()
            if ($process.ExitCode -ne 0) { throw "PnPUtil: $($process.ExitCode)" }
        } finally { $process.Dispose() }
        if (!(Get-ChildItem -LiteralPath $path -Recurse -File -Filter '*.inf' | Where-Object Length -gt 0 | Select-Object -First 1)) {
            throw 'INF'
        }
        return $path
    }

    function Invoke-DriverUpdate($selection, $queue, $backup) {
        if ($backup) {
            try { $path = Export-DriverBackup }
            catch { return @{ BackupError=$true } }
        }
        $result = Install-DriverSelection $selection $queue
        if ($backup) { $result.BackupPath = $path }
        return $result
    }

    function New-DriverLog {
        $root = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Slate\DriverLogs'
        [void][IO.Directory]::CreateDirectory($root)
        $name = (Get-Date -Format 'yyyyMMdd-HHmmss') + '-' + [guid]::NewGuid().ToString('N') + '.log'
        $stream = [IO.File]::Open((Join-Path $root $name),'CreateNew','Write','Read')
        $writer = [IO.StreamWriter]::new($stream,[Text.Encoding]::UTF8)
        $writer.AutoFlush = $true
        return $writer
    }

    function Write-DriverEvent($item, $message) {
        if (!$log) { return }
        $line = "$(Get-Date -Format o) $($item.Model) Windows=$($item.Build) x64 $($item.Hardware) $($item.Device.Version) -> $($item.Version) $message"
        try { $log.WriteLine(($line -replace '[\r\n]+',' ')) } catch { $result.Logged = $false }
    }

    function Set-DriverResult($item, $kind, $message, $retry = $false) {
        $result[$kind]++
        if ($retry) { $result.Retry += $item }
        Write-DriverEvent $item "$kind $message"
        Send-Status $queue $item $message
    }

    function Set-DriverError($targets, $stage, $failure) {
        $ex = $failure.Exception.GetBaseException()
        $native = $ex.NativeErrorCode
        $retry = $stage -in 'Загрузка','Запуск'
        $reason = if ($native -eq 1223) { 'Запрос прав администратора отменён.' }
        elseif ($native -eq 5 -or $native -eq 740 -or $ex -is [UnauthorizedAccessException]) {
            if ($stage -eq 'Запуск') { 'Windows отказала в запуске с правами администратора.' }
            else { 'Нет доступа к файлу установщика.' }
        } elseif ($native -in 193,216) { $retry = $false; 'Неподходящий формат или архитектура файла.' }
        elseif ($ex -is [Net.WebException]) { "Не удалось получить драйвер ($($ex.Status)). Проверьте сеть." }
        elseif ($ex -is [Net.Sockets.SocketException]) { 'Соединение прервано. Проверьте сеть.' }
        elseif ($ex.HResult -eq -2147024784) { 'Недостаточно места на диске.' }
        else { $ex.Message }
        foreach ($target in $targets) {
            Write-DriverEvent $target "$stage $($ex.GetType().Name) HRESULT=$($ex.HResult) Win32=$native $($ex.Message)"
            Set-DriverResult $target Failed "$stage. $reason" $retry
        }
    }

    function Get-ExitReason($code) {
        switch ($code) {
            1 { 'Установщик не смог запуститься.' }
            2 { 'Установка отменена до запуска.' }
            4 { 'Ошибка при установке драйвера.' }
            5 { 'Установка прервана.' }
            7 { 'Установщик не прошёл предварительную проверку.' }
            8 { 'Перед новой попыткой нужна перезагрузка.' }
            1602 { 'Установка отменена.' }
            1603 { 'Установщик сообщил о критической ошибке.' }
            1618 { 'Дождитесь завершения другой установки.' }
            1633 { 'Пакет не поддерживает эту платформу.' }
            default { 'Установщик завершился с ошибкой.' }
        }
    }

    function Test-RegisteredDriver($device, $target) {
        return $device.Code -eq 0 -and !$device.Missing -and ($device.Version -as [version]) -eq $target.Version
    }

    function Wait-DriverRegistration($targets, $exitCode) {
        # Installer exit can precede PnP registration. Only retry the read, never the installer.
        $timer = [Diagnostics.Stopwatch]::StartNew()
        $delays = @(0, 2000, 3000, 5000, 5000, 5000, 5000, 5000)
        $keys = @($targets | ForEach-Object { $_.Device.Key })
        for ($i=0; $i -lt $delays.Count; $i++) {
            if ($i) {
                Send-Status $queue $targets 'Ждём обновления данных Windows…' -Activity 'busy'
                $delay = [Math]::Min([long]$delays[$i], 30000L - $timer.ElapsedMilliseconds)
                if ($delay -gt 0) { Start-Sleep -Milliseconds $delay }
            }
            try {
                $after = Get-Hardware -verifyKeys $keys
            } catch {
                foreach ($target in $targets) { Write-DriverEvent $target "Проверка $($i+1): $($_.Exception.Message)" }
                if ($exitCode -in 3010,1641 -or $i -eq ($delays.Count - 1) -or $timer.ElapsedMilliseconds -ge 30000) { throw }
                continue
            }
            $waiting = $false
            foreach ($target in $targets) {
                $found = @($after.Devices | Where-Object Key -eq $target.Device.Key)
                if (!$found.Count) {
                    $waiting = $true
                    Write-DriverEvent $target "Проверка $($i+1): устройство временно недоступно"
                } elseif ($found.Count -eq 1 -and $found[0].Ids -contains $target.Hardware -and
                    $found[0].Code -in 0,28 -and !(Test-RegisteredDriver $found[0] $target)) {
                    $waiting = $true
                    Write-DriverEvent $target "Проверка $($i+1): PnP=$($found[0].Code) Version=$($found[0].Version)"
                }
            }
            if (!$waiting -or $exitCode -in 3010,1641 -or $timer.ElapsedMilliseconds -ge 30000) { break }
        }
        return $after
    }

    function Invoke-DriverPackage($package) {
        $targets = $package.Targets
        $stage = 'Совместимость'
        try {
            $before = Get-Hardware
            foreach ($target in $targets) {
                Confirm-DriverTarget $target $before
                Write-DriverEvent $target "Совместимость проверена. PnP=$($target.Device.Code)"
            }
            $stage = 'Запуск'
            foreach ($target in $targets) {
                Send-Status $queue $target 'Установка' -Activity 'busy'
                Write-DriverEvent $target 'Запуск с запросом прав администратора (runas)'
            }
            $code = Start-DriverPackage $package.Path $targets[0].Wizard $targets[0].Vendor
            foreach ($target in $targets) { Write-DriverEvent $target "ExitCode=$code" }
            if ($targets[0].Vendor -eq 'Dell') {
                # Translate only documented Dell Update Package results.
                if ($code -eq 2) { $code = 3010 }
                elseif ($code -eq 6) { $code = 1641 }
                elseif ($code -ne 0) {
                    $reason = switch ($code) {
                        3 { 'Версия уже установлена или новее.' }
                        4 { 'Не выполнены условия установки драйвера.' }
                        5 { 'Пакет не подходит для этой системы.' }
                        default { 'Установка не подтверждена.' }
                    }
                    foreach ($target in $targets) { Set-DriverResult $target Failed "Dell: $reason Код $code." ($code -eq 1) }
                    return
                }
            }
            $accepted = $code -in 0,3010,1641 -or ($code -eq 259 -and $targets[0].Allow259)
            if (!$accepted) {
                if ($code -eq 8 -and $targets[0].Vendor -in 'ASUS','Lenovo') { $result.Restart = $true }
                foreach ($target in $targets) {
                    Set-DriverResult $target Failed "$(Get-ExitReason $code) Код $code." ($code -in 1,2,4,5,1602,1603,1618)
                }
                return
            }
            if ($code -eq 1641) { $result.Restarting = $true }
            if ($code -eq 3010) { $result.Restart = $true }
            $stage = 'Проверка результата'
            Send-Status $queue $targets $stage -Activity 'busy'
            $after = Wait-DriverRegistration $targets $code
        } catch {
            Set-DriverError $targets $stage $_
            return
        }
        foreach ($target in $targets) {
            $device = @($after.Devices | Where-Object Key -eq $target.Device.Key)
            if ($device.Count -ne 1 -or $device[0].Ids -notcontains $target.Hardware) {
                Set-DriverResult $target Failed 'Устройство не найдено. Повторите проверку.'
                continue
            }
            $device = $device[0]
            Write-DriverEvent $target "PnP=$($device.Code) Version=$($device.Version) Missing=$($device.Missing)"
            if ($device.Code -eq 14) { $result.Restart = $true }
            if (Test-RegisteredDriver $device $target) {
                Set-DriverResult $target Completed 'Установлено'
            } elseif ($device.Code -eq 14 -or ($code -in 3010,1641 -and $device.Code -in 0,28)) {
                Set-DriverResult $target Pending 'Проверьте версию после перезагрузки.'
            } elseif ($device.Code -notin 0,28) {
                Set-DriverResult $target Failed "Ошибка устройства Windows. Код $($device.Code)."
            } else {
                $same = $device.Version -eq $target.Device.Version -and $device.Code -eq $target.Device.Code -and
                    $device.Date -eq $target.Device.Date -and $device.Missing -eq $target.Device.Missing
                $text = if ($same) { 'Драйвер не изменился. Можно повторить установку.' }
                        else { "Версия не подтверждена ($($device.Version)). Повторите проверку." }
                Set-DriverResult $target Failed $text $same
            }
        }
    }

    function Install-DriverSelection($selection, $queue) {
        $result = @{ Completed=0; Pending=0; Failed=0; Retry=@(); Restart=$false; Restarting=$false; Logged=$true }
        $log = $null
        try { $log = New-DriverLog } catch { $result.Logged = $false }
        $packages = @()
        try {
            # Finish network I/O before any driver can disconnect the adapter.
            foreach ($group in $selection | Group-Object { if ($_.Vendor -eq 'Dell') { $_.Path } else { $_.Hash } }) {
                $item = $group.Group[0]
                $dir = [IO.Path]::Combine([IO.Path]::GetTempPath(), 'RustMew-' + [guid]::NewGuid().ToString('N'))
                $path = [IO.Path]::Combine($dir,[IO.Path]::GetFileName($item.Path))
                $package = @{ Targets=$group.Group; Path=$path; Dir=$dir; Lock=$null; Ready=$false }
                $packages += $package
                $stage = 'Загрузка'
                try {
                    [void][IO.Directory]::CreateDirectory($dir)
                    foreach ($target in $group.Group) {
                        Write-DriverEvent $target "$($item.Vendor) $($item.Path) Package=$($item.Kind)"
                        Send-Status $queue $target "Подключение к $($item.Vendor)" -Activity 'busy'
                    }
                    Save-Driver $item $path $queue $group.Group
                    $stage = 'Проверка файла'
                    Send-Status $queue $group.Group $stage -Activity 'busy'
                    $package.Lock = [IO.File]::Open($path,'Open','Read','Read')
                    Assert-DriverSignature $path $item.Hash $item.Vendor $item
                    $digest = if ($item.Hash) { $item.Hash } else { (Get-FileHash -LiteralPath $path).Hash }
                    foreach ($target in $group.Group) {
                        Write-DriverEvent $target "Подпись проверена. SHA256=$digest Bytes=$($package.Lock.Length)"
                        Send-Status $queue $target 'Файл проверен'
                    }
                    $package.Ready = $true
                } catch { Set-DriverError $group.Group $stage $_ }
            }
            foreach ($package in $packages) {
                if (!$package.Ready) { continue }
                if ($result.Restarting) {
                    foreach ($target in $package.Targets) { Set-DriverResult $target Failed 'Пропущено. Началась перезагрузка.' }
                } else { Invoke-DriverPackage $package }
            }
        } finally {
            foreach ($package in $packages) {
                if ($package.Lock) { $package.Lock.Dispose() }
                try { [IO.File]::Delete($package.Path); [IO.Directory]::Delete($package.Dir) }
                catch { Write-DriverEvent $package.Targets[0] "Очистка временного файла. $($_.Exception.Message)" }
            }
            if ($log) { try { $log.Dispose() } catch { $result.Logged = $false } }
        }
        [pscustomobject]$result
    }
}
