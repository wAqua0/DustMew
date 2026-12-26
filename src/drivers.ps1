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
        if (!$model -or !$pc.X64 -or $pc.Build -lt 19042 -or $catalog.Model -ne $model) { throw 'Модель или система не совпадает с каталогом ASUS.' }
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

    function Send-Status($queue, $item, $text, $percent = -1, $activity = '', $detail = '') {
        foreach ($target in $item) {
            $queue.Enqueue([pscustomobject]@{
                Key=$target.Device.Key; Name=$target.Device.Name; Text=$text
                Percent=$percent; Activity=$activity; Detail=$detail
            })
        }
    }

    function Save-AsusDriver($item, $dest, $queue, $targets = $item) {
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
                    if ($output.Length + $n -gt $size) { throw 'Превышен размер файла ASUS.' }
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

    function Assert-AsusSignature($path, $hash) {
        if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $hash) { throw 'Не совпадает SHA-256.' }
        $signature = Get-AuthenticodeSignature -LiteralPath $path
        if ($signature.Status -ne 'Valid' -or
            $signature.SignerCertificate.GetNameInfo('SimpleName',$false) -ne 'ASUSTeK COMPUTER INC.') {
            throw 'Не подтверждена подпись ASUS.'
        }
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
        if (!$pc.X64 -or $pc.Build -ne $item.Build -or (Get-AsusModel $pc) -ne $item.Model -or
            $live.Count -ne 1 -or $live[0].Ids -notcontains $item.Hardware -or $live[0].Class -eq 'Firmware' -or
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
        # Inno Setup otherwise returns 0 even when it needs a restart.
        $run.Arguments = '/SUPPRESSMSGBOXES /VERYSILENT /NORESTART /RESTARTEXITCODE=3010'
        $run.UseShellExecute = $true
        $run.Verb = 'runas'
        $process = [Diagnostics.Process]::Start($run)
        if (!$process) { throw 'Windows не запустила установщик.' }
        try {
            $process.WaitForExit()
            return $process.ExitCode
        } finally { $process.Dispose() }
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
        elseif ($ex -is [Net.WebException]) { "Не удалось получить файл ASUS ($($ex.Status)). Проверьте сеть." }
        elseif ($ex -is [Net.Sockets.SocketException]) { 'Соединение с ASUS прервано. Проверьте сеть.' }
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
            $code = Start-AsusPackage $package.Path
            foreach ($target in $targets) { Write-DriverEvent $target "ExitCode=$code" }
            if ($code -notin 0,3010,1641) {
                if ($code -eq 8) { $result.Restart = $true }
                foreach ($target in $targets) {
                    Set-DriverResult $target Failed "$(Get-ExitReason $code) Код $code." ($code -in 1,2,4,5,1602,1603,1618)
                }
                return
            }
            if ($code -eq 1641) { $result.Restarting = $true }
            if ($code -eq 3010) { $result.Restart = $true }
            $stage = 'Проверка результата'
            Send-Status $queue $targets $stage -Activity 'busy'
            $after = Get-Hardware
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
            if ($device.Code -eq 0 -and !$device.Missing -and ($device.Version -as [version]) -eq $target.Version) {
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
            foreach ($group in $selection | Group-Object Hash) {
                $item = $group.Group[0]
                $dir = [IO.Path]::Combine([IO.Path]::GetTempPath(), 'DustMew-' + [guid]::NewGuid().ToString('N'))
                $path = [IO.Path]::Combine($dir,[IO.Path]::GetFileName($item.Path))
                $package = @{ Targets=$group.Group; Path=$path; Dir=$dir; Lock=$null; Ready=$false }
                $packages += $package
                $stage = 'Загрузка'
                try {
                    [void][IO.Directory]::CreateDirectory($dir)
                    foreach ($target in $group.Group) {
                        Write-DriverEvent $target "ASUS $($item.Path) SHA256=$($item.Hash)"
                        Send-Status $queue $target 'Подключение к ASUS' -Activity 'busy'
                    }
                    Save-AsusDriver $item $path $queue $group.Group
                    $stage = 'Проверка файла'
                    Send-Status $queue $group.Group $stage -Activity 'busy'
                    $package.Lock = [IO.File]::Open($path,'Open','Read','Read')
                    Assert-AsusSignature $path $item.Hash
                    foreach ($target in $group.Group) {
                        Write-DriverEvent $target "Подпись и SHA-256 проверены. Bytes=$($package.Lock.Length)"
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
