#Requires -RunAsAdministrator
# Installs the release build and a task that runs it only while AirPods are connected.
# -Uninstall removes both.
# -Resident (testing only) keeps the process waiting, so it is ready before the audio is.
param([switch]$Uninstall, [switch]$Resident)
$ErrorActionPreference = 'Stop'
$name = 'AirPodsTray'
# Program Files on purpose: the task runs elevated, so nobody but admins may replace the exe.
$dir = Join-Path $env:ProgramFiles $name
Unregister-ScheduledTask -TaskName $name -Confirm:$false -ErrorAction SilentlyContinue
Get-Process airpods-tray -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Run -Name $name -ErrorAction SilentlyContinue
if ($Uninstall) { if (Test-Path $dir) { Remove-Item $dir -Recurse }; return }

New-Item -ItemType Directory -Force $dir | Out-Null
Start-Sleep 1
Copy-Item "$PSScriptRoot\target\release\airpods-tray.exe" $dir -Force

$user = [Security.Principal.WindowsIdentity]::GetCurrent().Name
$connect = New-CimInstance -ClientOnly -CimClass (Get-CimClass MSFT_TaskEventTrigger root/Microsoft/Windows/TaskScheduler)
$connect.Enabled = $true
# Any audio device becoming active; the app quits by itself when it was not AirPods.
$connect.Subscription = @'
<QueryList><Query Id="0" Path="Microsoft-Windows-Audio/Operational"><Select Path="Microsoft-Windows-Audio/Operational">*[System[EventID=65]] and *[EventData[Data[@Name='NewState']='1']]</Select></Query></QueryList>
'@
$action = New-ScheduledTaskAction -Execute "$dir\airpods-tray.exe"
if ($Resident) { $action.Arguments = '--resident' }
$task = @{
    TaskName  = $name
    Action    = $action
    Trigger   = $connect, (New-ScheduledTaskTrigger -AtLogOn -User $user)
    Principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Highest
    Settings  = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit 0 -MultipleInstances IgnoreNew
}
Register-ScheduledTask @task | Out-Null
Start-ScheduledTask -TaskName $name
