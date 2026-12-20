# Invoked on an explicit change, never at login. Parameters are inherited data.
$ErrorActionPreference = 'Stop'
$name = $env:LEAFNOTE_TASK_ID
$exe = $env:LEAFNOTE_TASK_EXE
if ($name -notmatch '^dev\.leafnote\.login\.[0-9a-f]{16}$') { throw 'Invalid identity' }
$service = New-Object -ComObject 'Schedule.Service'
$service.Connect()
$root = $service.GetFolder('\')
$user = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
if ($env:LEAFNOTE_TASK_ON -eq '1') {
    $task = $service.NewTask(0)
    $task.RegistrationInfo.Description = 'LeafNote'
    $task.Principal.UserId = $user
    $task.Principal.LogonType = 3
    $task.Principal.RunLevel = 0
    $task.Settings.Priority = 3
    $task.Settings.ExecutionTimeLimit = 'PT0S'
    $task.Settings.StartWhenAvailable = $true
    $task.Settings.DisallowStartIfOnBatteries = $false
    $task.Settings.StopIfGoingOnBatteries = $false
    $task.Settings.MultipleInstances = 2
    $trigger = $task.Triggers.Create(9)
    $trigger.UserId = $user
    $action = $task.Actions.Create(0)
    $action.Path = $exe
    $action.Arguments = '--login-early'
    [void]$root.RegisterTaskDefinition($name, $task, 6, $user, $null, 3)
} else {
    $entry = $root.GetTasks(1) | Where-Object { $_.Name -eq $name }
    if ($entry) {
        if ($entry.Definition.Actions.Item(1).Path -ne $exe) { throw 'Different executable' }
        $root.DeleteTask($name, 0)
    }
}
