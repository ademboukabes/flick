# Installs then uninstalls Flick silently, and checks what each step leaves behind.
# Meant for CI: it removes any copy of Flick installed for the current user.
$ErrorActionPreference = 'Stop'

$app = "$env:LOCALAPPDATA\Programs\Flick"
$menu = 'HKCU:\Software\Classes\Directory\shell\Flick'
$openWith = 'HKCU:\Software\Classes\Applications\flick.exe'
$shortcut = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Flick.lnk"
$silent = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'

function Assert($condition, $message) {
    if (-not $condition) { throw "Failed: $message" }
    Write-Output "ok: $message"
}

$setup = Start-Process target\package\Flick-Setup.exe $silent -Wait -PassThru
Assert ($setup.ExitCode -eq 0) 'the installer succeeds'
foreach ($file in 'flick.exe', 'LICENSE.txt', 'THIRD-PARTY-LICENSES.txt') {
    Assert (Test-Path "$app\$file") "$file is installed for the current user"
}
Assert (Test-Path $shortcut) 'the Start menu has a shortcut'
$command = Get-ItemPropertyValue "$menu\command" '(default)'
Assert ($command -eq "`"$app\flick.exe`" `"%1`"") 'folders have a menu entry'
Assert (Test-Path "$openWith\SupportedTypes") 'photos can be opened with Flick'

$uninstall = Start-Process "$app\unins000.exe" $silent -Wait -PassThru
Assert ($uninstall.ExitCode -eq 0) 'the uninstaller succeeds'
# The uninstaller finishes from a copy of itself, shortly after it returns.
for ($i = 0; (Test-Path $app) -and $i -lt 50; $i++) { Start-Sleep -Milliseconds 200 }
foreach ($path in $app, $shortcut, $menu, $openWith) {
    Assert (-not (Test-Path $path)) "$path is removed"
}
