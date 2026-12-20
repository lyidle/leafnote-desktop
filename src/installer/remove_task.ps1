$ErrorActionPreference = 'Stop'
$name = $env:LEAFNOTE_TASK_ID
$exe = $env:LEAFNOTE_PROGRAM
if ($name -notmatch '^dev\.leafnote\.login\.[0-9a-f]{16}$' -or [IO.Path]::GetFileName($exe) -ne 'LeafNote.exe') { throw 'Invalid installation' }
$scheduler = New-Object -ComObject 'Schedule.Service'
$scheduler.Connect()
$root = $scheduler.GetFolder('\')
$task = $root.GetTasks(1) | Where-Object { $_.Name -eq $name }
if ($task) {
    $definition = $task.Definition
    $principal = $definition.Principal.UserId
    $user = [Security.Principal.WindowsIdentity]::GetCurrent()
    if ($principal -ne $user.User.Value -and $principal -ne $user.Name) { throw 'Different user' }
    if ($definition.Actions.Count -ne 1 -or $definition.Actions.Item(1).Path -ne $exe -or $definition.Actions.Item(1).Arguments -ne '--login-early') { throw 'Different action' }
    $root.DeleteTask($name, 0)
}
