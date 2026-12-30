#Requires -RunAsAdministrator
# Installs the release build and a task that runs it only while AirPods are connected.
# -Uninstall removes both.
param([switch]$Uninstall)
$ErrorActionPreference = 'Stop'
$name = 'AirPodsTray'
# Program Files on purpose: the task runs elevated, so nobody but admins may replace the exe.
$dir = Join-Path $env:ProgramFiles $name
Unregister-ScheduledTask -TaskName $name -Confirm:$false -ErrorAction SilentlyContinue
Get-Process airpods-tray -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Run -Name $name -ErrorAction SilentlyContinue
if ($Uninstall) {
    # Game mode disables the Hands-Free audio device; never leave it that way.
    Get-PnpDevice -InstanceId 'BTHHFENUM\*' -ErrorAction SilentlyContinue |
        Where-Object Problem -eq 'CM_PROB_DISABLED' |
        ForEach-Object { Enable-PnpDevice -InstanceId $_.InstanceId -Confirm:$false }
    Remove-Item HKCU:\Software\AirPodsTray -ErrorAction SilentlyContinue
    if (Test-Path $dir) { Remove-Item $dir -Recurse }
    return
}

New-Item -ItemType Directory -Force $dir | Out-Null
Start-Sleep 1
# Next to the script in a release zip, under target\ in a checkout.
$exe = "$PSScriptRoot\airpods-tray.exe"
if (-not (Test-Path $exe)) { $exe = "$PSScriptRoot\target\release\airpods-tray.exe" }
Copy-Item $exe $dir -Force

$user = [Security.Principal.WindowsIdentity]::GetCurrent().Name
$console = (Get-CimInstance Win32_ComputerSystem).UserName
if ($console -and $console -ne $user) {
    throw "Run this as $console. Elevating with another account would install the task for the wrong user."
}
# The connect trigger needs this log; it is on by default on most systems.
if (-not (Get-WinEvent -ListLog Microsoft-Windows-Audio/Operational).IsEnabled) {
    wevtutil set-log Microsoft-Windows-Audio/Operational /enabled:true
}
$connect = New-CimInstance -ClientOnly -CimClass (Get-CimClass MSFT_TaskEventTrigger root/Microsoft/Windows/TaskScheduler)
$connect.Enabled = $true
# Any audio device becoming active; the app quits by itself when it was not AirPods.
$connect.Subscription = @'
<QueryList><Query Id="0" Path="Microsoft-Windows-Audio/Operational"><Select Path="Microsoft-Windows-Audio/Operational">*[System[EventID=65]] and *[EventData[Data[@Name='NewState']='1']]</Select></Query></QueryList>
'@
$task = @{
    TaskName  = $name
    Action    = New-ScheduledTaskAction -Execute "$dir\airpods-tray.exe"
    Trigger   = $connect, (New-ScheduledTaskTrigger -AtLogOn -User $user)
    Principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Highest
    Settings  = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit 0 -MultipleInstances IgnoreNew
}
Register-ScheduledTask @task | Out-Null
Start-ScheduledTask -TaskName $name
