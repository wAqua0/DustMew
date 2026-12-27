$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationFramework, PresentationCore, WindowsBase
$markup = @'
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
 xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml" Title="RustMew · Драйверы"
 Width="706" Height="544" WindowStyle="None" ResizeMode="NoResize" AllowsTransparency="True"
 Background="Transparent" WindowStartupLocation="CenterScreen" FontFamily="Segoe UI" Foreground="#F6F5FB"
 UseLayoutRounding="True" TextOptions.TextFormattingMode="Display">
 <Window.Resources>
  <DataTemplate x:Key="DriverMeter">
   <Border Width="156" Height="5" Margin="0,6,0,0" Background="#41404E" CornerRadius="2.5"
           HorizontalAlignment="Right" Visibility="Collapsed">
    <Border CornerRadius="2.5" HorizontalAlignment="Left">
     <Border.Background>
      <LinearGradientBrush StartPoint="0,0" EndPoint="1,0">
       <GradientStop Color="#9489F5" Offset="0"/>
       <GradientStop Color="#BDB6FF" Offset="0.76"/>
       <GradientStop Color="#E1DDFF" Offset="1"/>
      </LinearGradientBrush>
     </Border.Background>
    </Border>
   </Border>
  </DataTemplate>
  <Style TargetType="CheckBox">
   <Setter Property="Cursor" Value="Hand"/>
   <Setter Property="Width" Value="22"/>
   <Setter Property="Height" Value="22"/>
   <Setter Property="Margin" Value="0,0,12,0"/>
   <Setter Property="VerticalAlignment" Value="Center"/>
   <Setter Property="Template">
    <Setter.Value><ControlTemplate TargetType="CheckBox">
     <Grid>
      <Border Name="Box" CornerRadius="6" Background="#18181A" BorderThickness="2" BorderBrush="#A2A2A9"/>
      <Grid Name="Selection" Opacity="0">
       <Border CornerRadius="6" Background="#B9BAFF"/>
       <Path Name="Tick" Data="M 5,11 L 9,15 17,7" Stroke="#18181A" StrokeThickness="2.4"
         StrokeStartLineCap="Round" StrokeEndLineCap="Round" StrokeLineJoin="Round" RenderTransformOrigin="0.5,0.5"/>
      </Grid>
     </Grid>
     <ControlTemplate.Triggers>
      <Trigger Property="IsMouseOver" Value="True"><Setter TargetName="Box" Property="BorderBrush" Value="#F2F1FF"/></Trigger>
      <Trigger Property="IsChecked" Value="True">
       <Setter TargetName="Selection" Property="Opacity" Value="1"/>
      </Trigger>
     </ControlTemplate.Triggers>
    </ControlTemplate></Setter.Value>
   </Setter>
  </Style>
  <Style TargetType="Button">
   <Setter Property="Background" Value="#303039"/><Setter Property="Foreground" Value="#F6F5FB"/>
   <Setter Property="FontWeight" Value="SemiBold"/><Setter Property="FontSize" Value="14"/>
   <Setter Property="Height" Value="38"/><Setter Property="Padding" Value="15,0"/>
   <Setter Property="Cursor" Value="Hand"/>
   <Setter Property="Template">
    <Setter.Value><ControlTemplate TargetType="Button">
     <Border Name="Surface" CornerRadius="10" Background="{TemplateBinding Background}" Padding="{TemplateBinding Padding}">
      <ContentPresenter HorizontalAlignment="Center" VerticalAlignment="Center"/>
     </Border>
     <ControlTemplate.Triggers>
      <Trigger Property="IsMouseOver" Value="True"><Setter TargetName="Surface" Property="Opacity" Value="0.82"/></Trigger>
      <Trigger Property="IsPressed" Value="True"><Setter TargetName="Surface" Property="Opacity" Value="0.65"/></Trigger>
      <Trigger Property="IsEnabled" Value="False"><Setter TargetName="Surface" Property="Opacity" Value="0.42"/></Trigger>
     </ControlTemplate.Triggers>
    </ControlTemplate></Setter.Value>
   </Setter>
  </Style>
  <Style x:Key="primary" TargetType="Button" BasedOn="{StaticResource {x:Type Button}}">
   <Setter Property="Background" Value="#BDB6FF"/><Setter Property="Foreground" Value="#201D31"/>
  </Style>
 </Window.Resources>
 <Border CornerRadius="20" Background="#19191D" BorderBrush="#464551" BorderThickness="1" Padding="23,18">
  <Grid>
   <DockPanel Name="Main">
    <Grid Name="Heading" DockPanel.Dock="Top" Background="Transparent" Height="42">
     <StackPanel Orientation="Horizontal" VerticalAlignment="Center">
      <TextBlock Text="RustMew" FontWeight="Bold" FontSize="24"/>
      <TextBlock Text="  /  Драйверы" Foreground="#BBB4FB" FontSize="24" FontWeight="SemiBold"/>
     </StackPanel>
     <StackPanel Orientation="Horizontal" HorizontalAlignment="Right">
      <Button Name="Refresh" Content="Проверить снова"/>
      <Button Name="Dismiss" Margin="8,0,0,0" Padding="0" Width="38" Content="×" FontSize="22" AutomationProperties.Name="Закрыть"/>
     </StackPanel>
    </Grid>
    <Border DockPanel.Dock="Top" Background="#252532" CornerRadius="12" Margin="0,14,0,12" Padding="15,11">
     <StackPanel>
      <TextBlock Name="Model" FontWeight="SemiBold" FontSize="16" TextWrapping="Wrap" Text="Определяем модель компьютера…"/>
      <TextBlock Name="Specs" Foreground="#D0CFDC" FontSize="13" TextWrapping="Wrap" Margin="0,4,0,0"/>
      <TextBlock Name="System" Foreground="#ACAABC" FontSize="13" TextWrapping="Wrap" Margin="0,2,0,0"/>
     </StackPanel>
    </Border>
    <DockPanel DockPanel.Dock="Top" Margin="0,0,0,10">
     <Button DockPanel.Dock="Right" Name="Inventory" FontSize="13" Height="31" Content="Все устройства"/>
     <TextBlock Name="Source" VerticalAlignment="Center" Foreground="#CBC5FF" FontSize="14" TextWrapping="Wrap" Margin="2,0,8,0"/>
    </DockPanel>
    <StackPanel DockPanel.Dock="Bottom">
     <ProgressBar Height="4" Name="Progress" Background="#393841" Foreground="#BAB1FF" BorderThickness="0" Margin="0,12,0,10"/>
     <TextBlock Name="Status" TextWrapping="Wrap" FontSize="13" Foreground="#CAC8D3" Margin="1,0,0,12"/>
     <DockPanel>
      <Button DockPanel.Dock="Right" Name="Support" Style="{StaticResource primary}" Visibility="Collapsed"/>
      <Button DockPanel.Dock="Right" Name="SupportHome" Margin="0,0,9,0" Content="Поиск по модели" Visibility="Collapsed"/>
      <Button DockPanel.Dock="Right" Name="CopyModel" Margin="0,0,9,0" Content="Копировать модель" Visibility="Collapsed"/>
      <Button DockPanel.Dock="Right" Name="Install" Style="{StaticResource primary}" Content="Установить выбранные"/>
      <Button DockPanel.Dock="Right" Name="All" Margin="0,0,9,0" Content="Установить все"/>
      <TextBlock Name="Count" FontSize="14" VerticalAlignment="Center" FontWeight="SemiBold"/>
     </DockPanel>
    </StackPanel>
    <ScrollViewer Name="Scroll" VerticalScrollBarVisibility="Auto" HorizontalScrollBarVisibility="Disabled">
     <StackPanel Name="Rows"/>
    </ScrollViewer>
   </DockPanel>
   <Grid Name="Prompt" Visibility="Collapsed" Background="#6419191D">
    <Border Name="QuestionCard" Width="382" Padding="23" CornerRadius="16" Background="#282831" BorderBrush="#575566" BorderThickness="1" VerticalAlignment="Center">
     <StackPanel>
      <TextBlock Name="Question" FontSize="20" FontWeight="SemiBold" TextWrapping="Wrap"/>
      <TextBlock Name="Notice" Margin="0,10,0,21" Foreground="#D5D4DF" FontSize="14" TextWrapping="Wrap"/>
      <StackPanel Name="BackupRow" Orientation="Horizontal" Margin="0,0,0,18">
       <CheckBox Name="Backup" AutomationProperties.Name="Сохранить копию драйверов"/>
       <TextBlock Width="298" TextWrapping="Wrap" Text="Сохранить копию сторонних драйверов перед установкой"/>
      </StackPanel>
      <StackPanel Orientation="Horizontal" HorizontalAlignment="Right">
       <Button Name="Cancel" Margin="0,0,9,0"/>
       <Button Name="Accept" Style="{StaticResource primary}"/>
      </StackPanel>
     </StackPanel>
    </Border>
   </Grid>
  </Grid>
 </Border>
</Window>
'@
if ($whiteTheme) {
    $markup = $markup -replace '#(B9BAFF|BDB6FF|BBB4FB|CBC5FF|BAB1FF|F2F1FF)', '#FFFFFF'
    $markup = $markup.Replace('#9489F5','#A9A9AF').Replace('#E1DDFF','#E6E6E9')
    $markup = $markup.Replace('#252532','#28282C').Replace('#201D31','#18181A')
    $markup = $markup.Replace('#282831','#29292C').Replace('#575566','#58585C')
}
$win = [Windows.Markup.XamlReader]::Parse($markup)
$win.MaxHeight = [System.Windows.SystemParameters]::WorkArea.Height
$win.MaxWidth = [System.Windows.SystemParameters]::WorkArea.Width
$ui = @{}
foreach ($name in [regex]::Matches($markup, ' Name="(\w+)"')) {
    $key = $name.Groups[1].Value
    $ui[$key] = $win.FindName($key)
}
$state = @{ Busy=$false; Inventory=$false; Report=$null; Checks=@(); Labels=@{}; Phase=''; Pending=@(); Done=$false }
$timer = [Windows.Threading.DispatcherTimer]::new()
$timer.Interval = [timespan]::FromMilliseconds(70)

function Show-Entrance($control) {
    if ([System.Windows.SystemParameters]::ClientAreaAnimation) {
        $fade = [Windows.Media.Animation.DoubleAnimation]::new(0,1,[timespan]::FromMilliseconds(180))
        $control.BeginAnimation([Windows.UIElement]::OpacityProperty,$fade)
    }
}

function Update-Buttons {
    $manual = $state.Report.Support
    $ui.Support.Visibility = if ($manual) { 'Visible' } else { 'Collapsed' }
    $ui.SupportHome.Visibility = if ($manual -and $manual.Home -ne $manual.Url) { 'Visible' } else { 'Collapsed' }
    $ui.CopyModel.Visibility = if ($manual.Model) { 'Visible' } else { 'Collapsed' }
    $ui.Count.Visibility = if ($manual) { 'Collapsed' } else { 'Visible' }
    $ui.Inventory.Visibility = if ($manual) { 'Collapsed' } else { 'Visible' }
    $n = @($state.Checks | Where-Object IsChecked).Count
    $ui.Count.Text = "Выбрано: $n"
    $can = !$state.Busy -and !$state.Done
    $ui.Install.Content = if ($state.Done) { 'Повторить установку' } else { 'Установить выбранные' }
    $ui.Install.Visibility = if ($manual -or ($state.Done -and !$state.Retry.Count)) { 'Collapsed' } else { 'Visible' }
    $ui.Install.IsEnabled = ($can -and $n -gt 0) -or (!$state.Busy -and $state.Done -and $state.Retry.Count -gt 0)
    $ui.All.Visibility = if ($manual -or $state.Done) { 'Collapsed' } else { 'Visible' }
    $ui.All.IsEnabled = $can -and $state.Checks.Count -gt 0
    $ui.Refresh.IsEnabled = !$state.Busy
    $ui.Rows.IsEnabled = !$state.Busy -and !$state.Done
    $ui.Inventory.IsEnabled = !$state.Busy -and $null -ne $state.Report -and !$state.Done
    $ui.Dismiss.IsEnabled = $state.Phase -ne 'installing'
}

function Show-CheckMotion($check) {
    if (!$check.IsLoaded -or ![Windows.SystemParameters]::ClientAreaAnimation) { return }
    $selection = $check.Template.FindName('Selection',$check)
    $to = [double]$check.IsChecked
    $from = if ($selection.HasAnimatedProperties) { $selection.Opacity } else { 1 - $to }
    $fade = [Windows.Media.Animation.DoubleAnimation]::new($from,$to,[timespan]::FromMilliseconds(140))
    $fade.FillBehavior = 'Stop'
    $selection.BeginAnimation([Windows.UIElement]::OpacityProperty,$fade)
    $tick = $check.Template.FindName('Tick',$check)
    if ($tick.RenderTransform.IsFrozen) { $tick.RenderTransform = [Windows.Media.ScaleTransform]::new() }
    $scale = $tick.RenderTransform
    $pop = if ($check.IsChecked) {
        $anim = [Windows.Media.Animation.DoubleAnimation]::new(0.65,1,[timespan]::FromMilliseconds(240))
        $anim.EasingFunction = [Windows.Media.Animation.BackEase]@{ EasingMode='EaseOut'; Amplitude=0.72 }
        $anim.FillBehavior = 'Stop'
        $anim
    } else { $null }
    $scale.BeginAnimation([Windows.Media.ScaleTransform]::ScaleXProperty,$pop)
    $scale.BeginAnimation([Windows.Media.ScaleTransform]::ScaleYProperty,$pop)
}

function Set-DriverProgress($eventItem) {
    $label = $state.Labels[$eventItem.Key]
    $label.Text = $eventItem.Text
    $track = $label.Tag
    $fill = $track.Child
    if ($fill.RenderTransform -is [Windows.Media.TranslateTransform]) {
        if ($eventItem.Activity -eq 'busy') { return }
        $fill.RenderTransform.BeginAnimation([Windows.Media.TranslateTransform]::XProperty,$null)
    }
    if (!$eventItem.Activity) {
        $track.Visibility = 'Collapsed'
        $fill.RenderTransform = [Windows.Media.Transform]::Identity
        return
    }
    $track.Visibility = 'Visible'
    $motion = [Windows.SystemParameters]::ClientAreaAnimation
    if ($eventItem.Activity -eq 'busy') {
        $fill.Width = 48
        $fill.RenderTransform = [Windows.Media.TranslateTransform]::new()
        if ($motion) {
            $slide = [Windows.Media.Animation.DoubleAnimation]::new(0,($track.Width-$fill.Width),[timespan]::FromMilliseconds(740))
            $slide.EasingFunction = [Windows.Media.Animation.SineEase]@{ EasingMode='EaseInOut' }
            $slide.AutoReverse = $true
            $slide.RepeatBehavior = [Windows.Media.Animation.RepeatBehavior]::Forever
            $fill.RenderTransform.BeginAnimation([Windows.Media.TranslateTransform]::XProperty,$slide)
        }
        return
    }
    if ($fill.RenderTransform -isnot [Windows.Media.ScaleTransform]) {
        $fill.Width = $track.Width
        $fill.RenderTransform = [Windows.Media.ScaleTransform]::new(0,1)
    }
    $scale = $fill.RenderTransform
    $from = $scale.ScaleX
    $to = $eventItem.Percent / 100.0
    $scale.ScaleX = $to
    if ($motion) {
        $grow = [Windows.Media.Animation.DoubleAnimation]::new($from,$to,[timespan]::FromMilliseconds(110))
        $grow.FillBehavior = 'Stop'
        $scale.BeginAnimation([Windows.Media.ScaleTransform]::ScaleXProperty,$grow)
    }
}

function Add-DeviceRow($device, $offer, $instances=1, $changed=$false) {
    $row = [Windows.Controls.Border]::new()
    $row.CornerRadius = 9
    $row.Background = '#242429'
    $row.Padding = '13,10'
    $row.Margin = '0,0,4,6'
    $panel = [Windows.Controls.DockPanel]::new()
    $row.Child = $panel
    if ($offer) {
        $check = [Windows.Controls.CheckBox]::new()
        $check.Add_Checked({ Show-CheckMotion $_.Source })
        $check.Add_Unchecked({ Show-CheckMotion $_.Source })
        $check.Tag = $offer
        [Windows.Automation.AutomationProperties]::SetName($check,$device.Name)
        $check.Add_Click({ Update-Buttons })
        $state.Checks += $check
        [void]$panel.Children.Add($check)
    }
    $status = [Windows.Controls.TextBlock]::new()
    $status.VerticalAlignment = 'Center'
    $status.Foreground = if ($whiteTheme) { '#FFFFFF' } else { '#C4BBFF' }
    $status.MaxWidth = 205
    $status.TextWrapping = 'Wrap'
    $status.Margin = '10,0,0,0'
    if ($device.Missing) { $status.Text = 'Нет драйвера'; $status.Foreground = '#F9C68E' }
    elseif ($offer) { $status.Text = 'Обновление' }
    elseif ($changed) { $status.Text = 'Версия изменилась' }
    elseif ($device.Code) { $status.Text = "Код Windows: $($device.Code)" }
    elseif ($instances -gt 1) { $status.Text = "Логических процессоров: $instances" }
    $activity = [Windows.Controls.StackPanel]::new()
    $activity.VerticalAlignment = 'Center'
    $status.HorizontalAlignment = 'Right'
    [void]$activity.Children.Add($status)
    if ($offer) {
        $status.Tag = $win.Resources['DriverMeter'].LoadContent()
        [void]$activity.Children.Add($status.Tag)
    }
    [Windows.Controls.DockPanel]::SetDock($activity,'Right')
    [void]$panel.Children.Add($activity)
    $info = [Windows.Controls.StackPanel]::new()
    $title = [Windows.Controls.TextBlock]::new()
    $title.FontWeight = 'SemiBold'
    $title.FontSize = 14
    $title.TextWrapping = 'Wrap'
    $title.Text = $device.Name.Trim()
    $detail = [Windows.Controls.TextBlock]::new()
    $detail.Foreground = '#BAB9C9'
    $detail.Margin = '0,3,0,0'
    $version = if ($device.Missing) { 'Отсутствует' } else { $device.Version }
    $detail.Text = $version
    if ($offer) {
        if (!$version) { $version = 'Версия неизвестна' }
        $detail.Text = "$version   →   $($offer.Version)     ·     $($offer.Vendor)"
        if ($offer.Wizard) { $detail.Text += ' (мастер установки)' }
        $state.Labels[$device.Key] = $status
    } elseif ($device.Missing) { $detail.Text = 'Нет подтверждённого пакета для установки' }
    [void]$info.Children.Add($title)
    if ($detail.Text) { [void]$info.Children.Add($detail) }
    [void]$panel.Children.Add($info)
    [void]$ui.Rows.Children.Add($row)
}

function Show-Report {
    $r = $state.Report
    $pc = $r.Pc
    $ui.Model.Text = "$($pc.Model)  ·  $($pc.Maker)"
    if ($r.Support) {
        $state.Inventory = $true
        $ui.Model.Text = "$($r.Support.Model)  ·  $($r.Support.Vendor)"
        $ui.Support.Content = "Драйверы $($r.Support.Vendor)"
    }
    $ui.Specs.Text = (@($pc.Cpu,$pc.Gpu) | Where-Object { $_ }) -join '   /   '
    $ui.System.Text = "$($pc.Windows)  ·  $($pc.Build)     /     Устройств: $($pc.Devices.Count)"
    $ui.Source.Text = $r.Note
    $ui.Rows.Children.Clear()
    $ui.Scroll.ScrollToHome()
    $state.Checks = @()
    $state.Labels = @{}
    $byDevice = @{}
    foreach ($offer in $r.Updates) {
        $byDevice[$offer.Device.Key] = $offer
        Add-DeviceRow $offer.Device $offer
    }
    # Group only display rows. Offers and manual version checks use the original device keys.
    $seen = @{}
    $processors = @{}
    $rows = [Collections.Generic.List[object]]::new()
    foreach ($device in $pc.Devices | Sort-Object @{Expression='Missing';Descending=$true}, Name) {
        if ($byDevice[$device.Key] -or (!$device.Missing -and !$state.Inventory)) { continue }
        $previous = if ($r.Support) { $state.PreviousDrivers[$device.Key] }
        $changed = $previous -and !$device.Missing -and $device.Code -eq 0 -and $device.Version -and
            ($previous.Missing -or $previous.Version -ne $device.Version)
        $row = [pscustomobject]@{ Device=$device; Instances=1; Changed=$changed }
        if (!$device.Missing -and $device.Code -eq 0 -and !$changed -and $device.Key) {
            $key = ($device.Name.Trim(), $device.Class, $device.Version, $device.InfName, ($device.Ids -join [char]0)) -join [char]0
            $instance = ($device.Key, $key) -join [char]0
            if ($seen.ContainsKey($instance)) { continue }
            $seen[$instance] = $true
            # Only logical processors on a single physical CPU can share a row across instance IDs.
            if ($device.Class -eq 'Processor' -and $pc.PhysicalProcessors -eq 1 -and @($device.Ids)[0]) {
                if ($processors.ContainsKey($key)) { $processors[$key].Instances++; continue }
                $processors[$key] = $row
            }
        }
        $rows.Add($row)
    }
    foreach ($row in $rows) { Add-DeviceRow $row.Device $null $row.Instances $row.Changed }
    $ui.Inventory.Content = if ($state.Inventory) { 'Только обновления' } else { 'Все устройства' }
    $ui.Status.Text = if ($r.Support) {
        'Сверьте модель и версию Windows на сайте производителя. После установки нажмите «Проверить снова», чтобы увидеть изменения.'
    } elseif (!$r.Updates.Count) {
        'Нет подтверждённых обновлений. Устройства без подходящих пакетов нельзя выбрать для установки.'
    } else { 'Установка доступна только для проверенных совпадений. Выберите нужные драйверы.' }
    Update-Buttons
    Show-Entrance $ui.Rows
}

function Show-Question($phase, $summary = '') {
    $ui.BackupRow.Visibility = if ($phase -eq 'confirm') { 'Visible' } else { 'Collapsed' }
    $state.Phase = $phase
    if ($phase -eq 'restart') {
        $ui.Question.Text = 'Перезагрузить компьютер?'
        $ui.Notice.Text = $summary + ' Установщик или Windows запросили перезагрузку. Сохраните документы и проверьте драйверы после перезагрузки.'
        $ui.Cancel.Content = 'Позже'
        $ui.Accept.Content = 'Перезагрузить'
    } else {
        $ui.Question.Text = if ($state.Done) { "Повторить установку ($($state.Pending.Count))?" } else { "Установить драйверы ($($state.Pending.Count))?" }
        $ui.Notice.Text = "Источник: $($state.Pending[0].Vendor). Windows запросит права администратора. Экран или сеть могут ненадолго отключиться."
        if ($state.Pending.Kind -contains 'Standard') {
            $ui.Notice.Text += ' Если установщик предложит дополнительные приложения, их можно пропустить.'
        }
        if ($state.Done) { $ui.Notice.Text = ($state.Pending.Device.Name -join ', ') + '. ' + $ui.Notice.Text }
        $ui.Cancel.Content = 'Отмена'
        $ui.Accept.Content = 'Установить'
    }
    $ui.Main.IsEnabled = $false
    $ui.Main.Effect = [Windows.Media.Effects.BlurEffect]::new()
    $ui.Main.Effect.Radius = 8
    $ui.Prompt.Visibility = 'Visible'
    Show-Entrance $ui.Prompt
    [void]$ui.Cancel.Focus()
}

function Hide-Question {
    $ui.Prompt.Visibility = 'Collapsed'
    $ui.Prompt.BeginAnimation([Windows.UIElement]::OpacityProperty,$null)
    $ui.Prompt.IsEnabled = $true
    $ui.Main.Effect = $null
    $ui.Main.IsEnabled = $true
    $state.Phase = ''
}

function Dismiss-DriverPopup {
    if ($state.Phase -eq 'installing' -or $state.Fading) { return }
    $prompt = $ui.Prompt.Visibility -eq 'Visible'
    if (!$win.IsVisible -or ![Windows.SystemParameters]::ClientAreaAnimation) {
        if ($prompt) { Hide-Question } else { $win.Close() }
        return
    }
    $state.Fading = $true
    $target = if ($prompt) { $ui.Prompt } else { $win }
    $target.IsEnabled = $false
    $fade = [Windows.Media.Animation.DoubleAnimation]::new($target.Opacity,0,[timespan]::FromMilliseconds(120))
    if ($prompt) {
        $fade.Add_Completed({ Hide-Question; $state.Fading = $false })
    } else {
        $fade.Add_Completed({ $win.Close() })
    }
    $target.BeginAnimation([Windows.UIElement]::OpacityProperty,$fade)
}

function Start-DriverWork($install) {
    if ($state.Busy) { return }
    $state.Busy = $true
    $state.Queue = [Collections.Concurrent.ConcurrentQueue[object]]::new()
    $state.Worker = [powershell]::Create()
    $ui.Progress.Visibility = if ($install) { 'Hidden' } else { 'Visible' }
    $ui.Progress.IsIndeterminate = !$install
    $ui.Progress.Value = 0
    $state.Retry = @()
    $state.IsRetry = $install -and $state.Done
    if ($install) {
        foreach ($check in $state.Checks) {
            $check.IsChecked = $state.Pending.Device.Key -contains $check.Tag.Device.Key
            if ($check.IsChecked) { $state.Labels[$check.Tag.Device.Key].Text = 'В очереди' }
        }
        $state.Phase = 'installing'
        $ui.Status.Text = 'Подготовка к установке…'
        if ($ui.Backup.IsChecked) { $ui.Status.Text = 'Сохраняем копию драйверов…' }
        $command = 'Invoke-DriverUpdate $selection $queue $backup'
    } else {
        $state.Phase = 'scanning'
        $state.PreviousDrivers = @{}
        if ($state.Report.Support) {
            foreach ($device in $state.Report.Pc.Devices) { $state.PreviousDrivers[$device.Key] = $device }
        }
        $state.Done = $false
        $state.Inventory = $false
        $state.Report = $null
        $state.Checks = @()
        $ui.Rows.Children.Clear()
        $ui.Source.Text = 'Проверяем оборудование и каталог производителя…'
        $ui.Status.Text = 'Ничего не будет установлено без подтверждения.'
        $command = 'Get-DriverReport'
    }
    Update-Buttons
    $scriptText = 'param($selection,$queue,$backup)' + [Environment]::NewLine + $driverEngine.ToString() + [Environment]::NewLine + $command
    [void]$state.Worker.AddScript($scriptText).AddArgument($state.Pending).AddArgument($state.Queue).AddArgument($ui.Backup.IsChecked)
    $state.Job = $state.Worker.BeginInvoke()
    $timer.Start()
}

function Update-DriverWork {
    $finished = $state.Job.IsCompleted
    $eventItem = $null
    # A fast download can cross many percentages between two dispatcher ticks.
    $latest = @{}
    while ($state.Queue.TryDequeue([ref]$eventItem)) {
        $latest[$eventItem.Key] = $eventItem
        $lastEvent = $eventItem
    }
    if ($latest.Count) {
        foreach ($change in $latest.Values) { Set-DriverProgress $change }
        $detail = if ($lastEvent.Detail) { $lastEvent.Detail } else { $lastEvent.Text }
        $ui.Status.Text = "$($lastEvent.Name)   ·   $detail"
    }
    if (!$finished) { return }
    $timer.Stop()
    $ui.Progress.IsIndeterminate = $false
    $state.Busy = $false
    $state.Done = $state.Phase -eq 'installing'
    $state.Phase = ''
    try {
        $result = $state.Worker.EndInvoke($state.Job)[0]
        if ($state.Worker.HadErrors -or !$result) { throw 'Ошибка проверки.' }
        if ($result.BackupError) {
            $state.Retry = $state.Pending
            foreach ($item in $state.Pending) { $state.Labels[$item.Device.Key].Text = 'Не установлено' }
            $ui.Status.Text = 'Копия не создана. Установка отменена. Проверьте права и место на диске.'
            return
        }
        if ($state.Done) {
            if ($result.BackupPath) { $ui.Source.Text = "Копия: $($result.BackupPath)" }
            $ui.Status.Text = "Установлено: $($result.Completed). Ошибок: $($result.Failed)."
            if ($result.Pending) { $ui.Status.Text += " Ожидают проверки: $($result.Pending)." }
            if ($state.IsRetry) { $ui.Status.Text = 'Повторная попытка. ' + $ui.Status.Text }
            $summary = $ui.Status.Text
            $ui.Status.Text += if ($result.Logged) { "`nЖурнал: %LOCALAPPDATA%\Slate\DriverLogs" } else { ' Не удалось сохранить журнал.' }
            if ($result.Restarting) { $ui.Status.Text += ' Перезагрузка уже началась.' }
            elseif ($result.Restart) { Show-Question 'restart' $summary }
            else { $state.Retry = $result.Retry }
        } else {
            $state.Report = $result
            $state.Inventory = !$result.Updates.Count
            Show-Report
        }
    } catch {
        foreach ($check in $state.Checks) {
            if ($check.IsChecked) { Set-DriverProgress @{ Key=$check.Tag.Device.Key; Text='Проверьте версию снова' } }
        }
        $ui.Source.Text = 'Операция не завершена'
        $ui.Status.Text = 'Проверьте доступ к оборудованию и повторите проверку.'
    } finally { $state.Worker.Dispose(); Update-Buttons }
}

$timer.Add_Tick({ Update-DriverWork })
$ui.Heading.Add_MouseLeftButtonDown({ $win.DragMove() })
$ui.Dismiss.Add_Click({ Dismiss-DriverPopup })
$win.Add_PreviewMouseDown({
    if ($ui.Prompt.IsVisible -and !$ui.QuestionCard.IsMouseOver) {
        $_.Handled = $true
        Dismiss-DriverPopup
    }
})
$win.Add_Deactivated({
    if ([Windows.Input.Mouse]::LeftButton -eq 'Pressed' -or
        [Windows.Input.Mouse]::RightButton -eq 'Pressed' -or
        [Windows.Input.Mouse]::MiddleButton -eq 'Pressed') {
        Dismiss-DriverPopup
    }
})
$ui.Inventory.Add_Click({
    $picked = @($state.Checks | Where-Object IsChecked | ForEach-Object { $_.Tag.Device.Key })
    $state.Inventory = !$state.Inventory
    Show-Report
    foreach ($check in $state.Checks) { $check.IsChecked = $picked -contains $check.Tag.Device.Key }
    Update-Buttons
})
function Open-DriverSupport([uri]$url) {
    if ($url.Scheme -ne 'https' -or $url.Host -notin 'www.acer.com','www.msi.com' -or !$url.IsDefaultPort -or $url.UserInfo) { return }
    try { [void][Diagnostics.Process]::Start($url.AbsoluteUri) }
    catch { $ui.Status.Text = 'Не удалось открыть сайт производителя.' }
}
$ui.Support.Add_Click({ Open-DriverSupport $state.Report.Support.Url })
$ui.SupportHome.Add_Click({ Open-DriverSupport $state.Report.Support.Home })
$ui.CopyModel.Add_Click({
    try { [Windows.Clipboard]::SetText($state.Report.Support.Model); $ui.Status.Text = 'Модель скопирована.' }
    catch { $ui.Status.Text = 'Не удалось скопировать модель.' }
})
$ui.Refresh.Add_Click({ Start-DriverWork $false })
$ui.Install.Add_Click({
    if ($state.Done) { $state.Pending = @($state.Retry) }
    else { $state.Pending = @($state.Checks | Where-Object IsChecked | ForEach-Object { $_.Tag }) }
    if ($state.Pending.Count) { Show-Question 'confirm' }
})
$ui.All.Add_Click({
    $state.Pending = @($state.Report.Updates)
    if ($state.Pending.Count) { Show-Question 'confirm' }
})
$ui.Cancel.Add_Click({ Dismiss-DriverPopup })
$ui.Backup.Add_Checked({ Show-CheckMotion $ui.Backup })
$ui.Backup.Add_Unchecked({ Show-CheckMotion $ui.Backup })
$ui.Accept.Add_Click({
    $phase = $state.Phase
    Hide-Question
    if ($phase -eq 'confirm') { Start-DriverWork $true }
    if ($phase -eq 'restart') {
        & ([IO.Path]::Combine([Environment]::SystemDirectory,'shutdown.exe')) /r /t 0
        if ($LASTEXITCODE) { $ui.Status.Text = 'Перезагрузите компьютер вручную.' }
    }
})
$win.Add_KeyDown({
    if ($_.Key -eq 'Escape') {
        Dismiss-DriverPopup
    }
})
$win.Add_Closing({
    if ($state.Phase -eq 'installing') { $_.Cancel = $true; return }
    $timer.Stop()
    if ($state.Busy) { [void]$state.Worker.BeginStop($null,$null) }
})
$win.Add_Loaded({ Show-Entrance $ui.Main; Start-DriverWork $false })
