# Embedded in DustMew. The worker runs off the WPF dispatcher.
$driverEngine = {
    $ErrorActionPreference = 'Stop'

    function Get-Hardware {
        $pc = Get-CimInstance Win32_ComputerSystem -Property Manufacturer,Model,PCSystemType
        $board = Get-CimInstance Win32_BaseBoard -Property Product,Manufacturer | Select-Object -First 1
        $cpu = Get-CimInstance Win32_Processor -Property Name,Architecture | Select-Object -First 1
        $os = Get-CimInstance Win32_OperatingSystem -Property Caption,BuildNumber,ProductType
        $signed = @{}
        foreach ($d in Get-CimInstance Win32_PnPSignedDriver -Property DeviceID,DriverVersion,DriverDate,InfName) {
            if ($d.DeviceID) { $signed[$d.DeviceID] = $d }
        }
        $devices = foreach ($p in Get-CimInstance Win32_PnPEntity -Filter 'Present=True' -Property Name,PNPClass,HardwareID,DeviceID,ConfigManagerErrorCode) {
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
                Date = $d.DriverDate
            }
        }
        [pscustomobject]@{
            Maker = $pc.Manufacturer
            Model = $pc.Model
            Board = $board.Product
            BoardMaker = $board.Manufacturer
            Laptop = $pc.PCSystemType -eq 2
            Cpu = $cpu.Name.Trim()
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

    function Open-AsusResponse([uri]$uri) {
        if ($uri.Scheme -ne 'https' -or !$uri.IsDefaultPort -or $uri.UserInfo -or
            $uri.Host -notin 'www.asus.com','dlcdnets.asus.com') { throw 'Недопустимый источник.' }
        $request = [Net.HttpWebRequest]::Create($uri)
        $request.AllowAutoRedirect = $false
        $request.Timeout = 20000
        $request.ReadWriteTimeout = 30000
        $response = $request.GetResponse()
        if ($response.StatusCode -ne 200) { $response.Dispose(); throw 'Источник недоступен.' }
        return $response
    }

    function Read-AsusJson($url) {
        $response = Open-AsusResponse $url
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

    function Find-AsusDrivers($pc, $catalog) {
        $model = Get-AsusModel $pc
        if (!$model -or !$pc.X64 -or $catalog.Model -ne $model) { throw 'Модель или система не совпадает с каталогом ASUS.' }
        $index = @{}
        foreach ($device in $pc.Devices) {
            foreach ($id in $device.Ids) {
                if ($id -match '^(PCI|USB|ACPI|HID|HDAUDIO|INTELAUDIO|I2C)\\') { $index[$id] += @($device) }
            }
        }
        $best = @{}
        foreach ($group in $catalog.Obj) {
            if ($group.Name -notin 'Networking','Chipset','Graphics','Audio','Bluetooth','Pointing Device','Camera','Card Reader','Software and Utility') { continue }
            foreach ($file in $group.Files) {
                if (!(Test-AsusPackage $file $pc.Build)) { continue }
                if ($group.Name -eq 'Software and Utility' -and $file.ExeModule -notmatch '^(ASUSSystemControlInterface|ArmouryCrateControlInterface)') { continue }
                foreach ($inf in $file.HardwareInfoList) {
                    if (!$inf.hardwareid -or !$index.ContainsKey($inf.hardwareid)) { continue }
                    $next = $inf.version -as [version]
                    $date = [datetime]::MinValue
                    if (!$next -or $next.Revision -lt 0 -or ![datetime]::TryParseExact($inf.date,'MM-dd-yyyy',
                        [Globalization.CultureInfo]::InvariantCulture,[Globalization.DateTimeStyles]::None,[ref]$date)) { continue }
                    foreach ($device in $index[$inf.hardwareid]) {
                        if ($device.Code -notin 0,28 -or $device.Class -eq 'Firmware') { continue }
                        if (!$device.Missing) {
                            $old = $device.Version -as [version]
                            if (!$old -or !$device.Date -or $old -ge $next -or $device.Date.ToUniversalTime().Date -gt $date) { continue }
                        }
                        $prev = $best[$device.Key]
                        if ($prev -and ($prev.Date -gt $date -or ($prev.Date -eq $date -and $prev.Version -ge $next))) { continue }
                        $best[$device.Key] = [pscustomobject]@{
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

    function Get-DriverReport {
        $pc = Get-Hardware
        $model = Get-AsusModel $pc
        $updates = @()
        $note = 'Нет проверенного каталога для этой модели. Показаны устройства.'
        if ($model -and $pc.X64 -and $pc.Build -ge 19042) {
            try {
                $catalog = Get-AsusCatalog $pc $model
                $updates = @(Find-AsusDrivers $pc $catalog)
                $note = "ASUS  /  $model     •     Доступно обновлений: $($updates.Count)"
            } catch {
                $note = 'Не удалось проверить каталог ASUS для этой модели и версии Windows.'
            }
        }
        [pscustomobject]@{ Pc=$pc; Updates=$updates; Note=$note }
    }

    function Send-Status($queue, $item, $text, $percent = -1) {
        $queue.Enqueue([pscustomobject]@{ Hash=$item.Hash; Text=$text; Percent=$percent })
    }

    function Save-AsusDriver($item, $dest, $queue) {
        $response = Open-AsusResponse ('https://dlcdnets.asus.com' + $item.Path)
        try {
            $size = $response.ContentLength
            if ($size -le 0 -or $size -gt 3GB) { throw 'Не удалось проверить размер файла.' }
            $stream = $response.GetResponseStream()
            $buffer = [byte[]]::new(131072)
            $output = [IO.File]::Open($dest,'CreateNew','Write','None')
            try {
                $last = -1
                while (($n = $stream.Read($buffer,0,$buffer.Length)) -gt 0) {
                    $output.Write($buffer,0,$n)
                    $percent = [math]::Floor(100.0 * $output.Length / $size)
                    if ($last -ne $percent) {
                        Send-Status $queue $item "Загрузка  $percent%" $percent
                        $last = $percent
                    }
                }
                if ($output.Length -ne $size) { throw 'Загрузка прервана.' }
            } finally { $output.Dispose() }
        } finally { $response.Dispose() }
    }

    function Assert-AsusSignature($path, $hash) {
        if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $hash) { throw 'Не совпадает SHA-256.' }
        $signature = Get-AuthenticodeSignature -LiteralPath $path
        if ($signature.Status -ne 'Valid' -or
            $signature.SignerCertificate.GetNameInfo('SimpleName',$false) -ne 'ASUSTeK COMPUTER INC.') {
            throw 'Не подтверждена подпись ASUS.'
        }
    }

    function Confirm-DriverTarget($item, $pc) {
        $live = @($pc.Devices | Where-Object Key -eq $item.Device.Key)
        if (!$pc.X64 -or $pc.Build -ne $item.Build -or (Get-AsusModel $pc) -ne $item.Model -or
            $live.Count -ne 1 -or $live[0].Ids -notcontains $item.Hardware -or
            $live[0].Code -ne $item.Device.Code -or $live[0].Version -ne $item.Device.Version -or
            $live[0].Date -ne $item.Device.Date -or $live[0].Missing -ne $item.Device.Missing) {
            throw 'Устройство изменилось. Повторите проверку.'
        }
    }

    function Start-AsusPackage($path) {
        # Never pass catalog commands, paths or arbitrary switches to an elevated shell.
        $run = [Diagnostics.ProcessStartInfo]::new()
        $run.FileName = $path
        $run.WorkingDirectory = [IO.Path]::GetDirectoryName($path)
        $run.Arguments = '/SUPPRESSMSGBOXES /VERYSILENT /NORESTART'
        $run.UseShellExecute = $true
        $run.Verb = 'runas'
        $process = [Diagnostics.Process]::Start($run)
        try {
            $process.WaitForExit()
            return $process.ExitCode
        } finally { $process.Dispose() }
    }

    function Install-DriverSelection($selection, $queue) {
        $completed = 0
        $failures = 0
        foreach ($item in $selection | Sort-Object Hash -Unique) {
            $dir = [IO.Path]::Combine([IO.Path]::GetTempPath(), 'DustMew-' + [guid]::NewGuid().ToString('N'))
            $path = [IO.Path]::Combine($dir,'driver.exe')
            try {
                [void][IO.Directory]::CreateDirectory($dir)
                Send-Status $queue $item 'Подключение к ASUS'
                Save-AsusDriver $item $path $queue
                $lock = [IO.File]::Open($path,'Open','Read','Read')
                try {
                    Send-Status $queue $item 'Проверка подписи'
                    Assert-AsusSignature $path $item.Hash
                    Confirm-DriverTarget $item (Get-Hardware)
                    Send-Status $queue $item 'Установка'
                    $code = Start-AsusPackage $path
                    if ($code -notin 0,3010) { throw "Ошибка установки ($code)." }
                    $completed++
                    $status = 'Проверить после перезапуска'
                    $after = (Get-Hardware).Devices | Where-Object Key -eq $item.Device.Key
                    if ($code -eq 0 -and $after.Code -eq 0 -and ($after.Version -as [version]) -eq $item.Version) {
                        $status = 'Установлено'
                    }
                    Send-Status $queue $item $status 100
                } finally { $lock.Dispose() }
            } catch {
                $failures++
                $errorText = if ($_.Exception.GetBaseException().NativeErrorCode -eq 1223) {
                    'Установка отменена'
                } elseif ($_.Exception -is [Management.Automation.RuntimeException]) {
                    $_.Exception.Message
                } else { 'Ошибка. Повторите проверку.' }
                Send-Status $queue $item $errorText 0
            } finally {
                # Only discard our own staged installer. Never remove directory contents recursively.
                try { [IO.File]::Delete($path); [IO.Directory]::Delete($dir) } catch {}
            }
        }
        [pscustomobject]@{ Completed=$completed; Failed=$failures }
    }
}
