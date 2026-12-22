# Hard cases, on real photos. Reuses the functions at the top of ui.ps1.
param([string]$Graphics = 'none')
$source = Get-Content "$PSScriptRoot\ui.ps1" -Raw -Encoding utf8
$start = $source.IndexOf('$ErrorActionPreference'); $end = $source.IndexOf('(Get-CimInstance Win32_OperatingSystem')
. ([scriptblock]::Create($source.Substring($start, $end - $start)))
try { Set-DisplayResolution -Width 1920 -Height 1080 -Force | Out-Null } catch { }
Get-Process wsl, CloudExperienceHost*, UserOOBEBroker, SearchHost, StartMenuExperienceHost, WWAHost -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep 2; (New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 1
Start-Process kit\Flick-Setup.exe '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/CURRENTUSER' -Wait
$app = "$env:LOCALAPPDATA\Programs\Flick"
if ($Graphics -eq 'opengl') { Copy-Item kit\mesa\*.dll $app }
$root = "$env:USERPROFILE\Pictures"; $kit = "$pwd\kit\photos"
function Stop-Flick { Get-Process flick -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1 }
function Open-Flick($folder) {
  Stop-Flick; $script:idle = Patch; $script:clock = [Diagnostics.Stopwatch]::StartNew()
  Start-Process "$app\flick.exe" -ArgumentList "`"$folder`""
  $script:p = WaitWindow
  while ((Patch) -eq $idle -and $clock.Elapsed.TotalSeconds -lt 15) { Start-Sleep -Milliseconds 15 }
  "  something on screen after $($clock.ElapsedMilliseconds) ms"; Start-Sleep 2; Focus $script:p
  Check ([W]::GetForegroundWindow() -eq [W]::Find($script:p.Id)) 'Flick has the keyboard'
}
function In-Bin($folder) { @((New-Object -ComObject Shell.Application).Namespace(10).Items() | Where-Object { $_.ExtendedProperty('System.Recycle.DeletedFrom') -eq $folder }) }

"== damaged, read-only, locked and changed files"
$d = "$root\difficile"; New-Item -ItemType Directory -Force $d | Out-Null
Copy-Item $kit\IMG_2.jpg $d\a_ok.jpg
Set-Content $d\b_empty.jpg $null -NoNewline
[IO.File]::WriteAllBytes("$d\c_truncated.jpg", [IO.File]::ReadAllBytes("$kit\IMG_3.jpg")[0..400000])
Set-Content $d\d_text.heic 'not a photo'
Copy-Item $kit\IMG_4.jpg $d\e_readonly.jpg; Set-ItemProperty $d\e_readonly.jpg IsReadOnly $true
Copy-Item $kit\IMG_5.jpg $d\f_locked.jpg; Copy-Item $kit\IMG_6.jpg $d\g_changed.jpg; Copy-Item $kit\IMG_1.jpg $d\h_undecided.jpg
Open-Flick $d; Shot 's1-first'
foreach ($n in 1..7) { Press 'X' 1200; Shot "s1-after-$n" }
$dec = Decisions; Check (@($dec.Values | Where-Object { $_ -eq 'X' }).Count -eq 7) 'every file can be rejected, even damaged'
$lock = [IO.File]::Open("$d\f_locked.jpg", 'Open', 'Read', 'None'); Add-Content $d\g_changed.jpg 'x'
Press 'Enter' 2500; Shot 's1-review'; Press 'Del' 1500; Shot 's1-confirm'; Press 'Enter' 7000; Shot 's1-done'
$lock.Close(); $left = (Get-ChildItem $d -File).Name; "  left: $($left -join ' ')"; "  in the bin: $((In-Bin $d).Name -join ' ')"
Check (($left -join ' ') -eq 'f_locked.jpg g_changed.jpg h_undecided.jpg') 'locked, changed and undecided files stay, the others leave'
Check ((In-Bin $d).Count -eq 5) 'the five others are in the Recycle Bin'

"== killed in the middle, then resumed"
$d = "$root\coupure"; New-Item -ItemType Directory -Force $d | Out-Null; Copy-Item $kit\IMG_*.jpg $d
Open-Flick $d; Press 'Space'; Press 'X'; Press 'X' 100; Stop-Flick
$dec = Decisions; Check ($dec['IMG_1.jpg'] -eq 'K' -and $dec['IMG_2.jpg'] -eq 'X' -and $dec['IMG_3.jpg'] -eq 'X') 'the last decision survives'
Open-Flick $d; Shot 's2-resumed'

"== French keyboard"
[void][W]::PostMessage([W]::Find($p.Id), 0x50, [IntPtr]0, [W]::LoadKeyboardLayout('0000040c', 1)); Start-Sleep 1
Press 'Left' 800; Press 'Left' 800; Press 'C' 5000; Shot 's3-compare'; Press '2' 2500; Shot 's3-choice'
$after = Decisions; "  decisions: $(($after.GetEnumerator() | Where-Object Name -like 'IMG_*.jpg' | Sort-Object Name | ForEach-Object { "$($_.Name)=$($_.Value)" }) -join ' ')"
Check (@($after.GetEnumerator() | Where-Object { $_.Name -like 'IMG_[2-5].jpg' -and $_.Value -eq 'K' }).Count -eq 1) 'the digit keys choose without Shift'

"== network folder, without a Recycle Bin"
$d = "$root\reseau"; New-Item -ItemType Directory -Force $d | Out-Null; Copy-Item $kit\IMG_[2-4].jpg $d
$hash = @{}; Get-ChildItem $d | ForEach-Object { $hash[$_.Name] = (Get-FileHash $_).Hash }
$unc = '\\localhost\' + $d.Replace(':', '$')
Check (Test-Path $unc) "$unc exists"
Open-Flick $unc; Press 'X'; Press 'X'; Press 'Enter' 2500; Press 'Del' 1500; Press 'Enter' 7000; Shot 's4-refused'
Check ((Get-ChildItem $d -File).Count -eq 3) 'without a Recycle Bin, no photo is deleted'
Press 'Enter' 5000; Shot 's4-moved'
Get-ChildItem $d -Recurse | ForEach-Object { "  $($_.FullName.Substring($d.Length))" }
$moved = @(Get-ChildItem $d\_Flick_a_supprimer -File -ErrorAction SilentlyContinue)
Check ($moved.Count -eq 2 -and -not ($moved | Where-Object { (Get-FileHash $_).Hash -ne $hash[$_.Name] })) 'they move to the separate folder, identical'

"== very long path"
$d = "$root\" + ((1..6 | ForEach-Object { "un dossier avec un nom vraiment très long numéro $_" }) -join '\')
[void][IO.Directory]::CreateDirectory($d); Get-ChildItem $kit\IMG_[2-4].jpg | ForEach-Object { [IO.File]::Copy($_, "$d\$($_.Name)") }
"  length: $($d.Length)"
Open-Flick $d; Shot 's5-first'; Press 'X'; Press 'X'; Press 'Enter' 2500; Press 'Del' 1500; Press 'Enter' 7000; Shot 's5-done'
$n = [IO.Directory]::GetFiles($d).Count; $b = (In-Bin $d).Count; "  in the folder: $n, in the bin: $b"
Check ($n + $b -eq 3) 'no photo is lost'
if ($n -eq 3) { Press 'Enter' 5000; Shot 's5-moved'; Check ([IO.Directory]::GetFiles($d, '*', 'AllDirectories').Count -eq 3) 'no photo is lost by the move' }

"== 600 photos"
$d = "$root\beaucoup"; New-Item -ItemType Directory -Force $d | Out-Null
foreach ($n in 1..120) { foreach ($k in 2..6) { [IO.File]::Copy("$kit\IMG_$k.jpg", "$d\P$(($n * 5 + $k).ToString('0000')).jpg") } }
"  $((Get-ChildItem $d).Count) photos, $([int]((Get-ChildItem $d | Measure-Object Length -Sum).Sum / 1MB)) MB"
Open-Flick $d; Shot 's6-first'
$t = foreach ($n in 1..15) { $old = Patch; $clock.Restart(); [W]::Down(0x27,$true); [W]::Up(0x27,$true); while ((Patch) -eq $old -and $clock.ElapsedMilliseconds -lt 5000) { }; $clock.ElapsedMilliseconds; Start-Sleep -Milliseconds 600 }
"  key to new photo: $($t -join ' ') ms"
Check (($t | Measure-Object -Maximum).Maximum -lt 5000) 'every arrow changes the photo'
$clock.Restart(); foreach ($n in 1..300) { [W]::Down(0x27,$true); Start-Sleep -Milliseconds 5; [W]::Up(0x27,$true); Start-Sleep -Milliseconds 15 }
"  300 fast arrows took $($clock.ElapsedMilliseconds) ms"; Start-Sleep 3; Shot 's6-after-300'
foreach ($n in 1..100) { Press 'X' 40 }; Start-Sleep 3; Shot 's6-rejected-100'
$x = @((Decisions).GetEnumerator() | Where-Object { $_.Name -like 'P0*' -and $_.Value -eq 'X' }).Count
Check ($x -eq 100) "100 fast rejections are all saved ($x)"
$mem = [int]((Flick).PeakWorkingSet64 / 1MB); Check ($mem -le 500) "peak memory is $mem MB"
Press 'Enter' 4000; Shot 's6-review'; Press 'Del' 2000; $clock.Restart(); Press 'Enter' 100
while ((Get-ChildItem $d -File).Count -gt 500 -and $clock.Elapsed.TotalSeconds -lt 90) { Start-Sleep -Milliseconds 100 }
"  100 photos sent to the bin in $($clock.ElapsedMilliseconds) ms"; Start-Sleep 3; Shot 's6-done'
Check ((Get-ChildItem $d -File).Count -eq 500 -and (In-Bin $d).Count -eq 100) '100 photos are in the Recycle Bin, 500 stay'
Check ($null -ne (Flick)) 'Flick is still running'
"failures: $script:failed"; exit $script:failed
