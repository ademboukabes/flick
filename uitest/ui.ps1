param([string]$Graphics = 'none')
$ErrorActionPreference = 'Stop'
$script:failed = 0
New-Item -ItemType Directory -Force shots | Out-Null
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public struct RECT { public int L, T, R, B; }
public static class W {
 [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
 [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint f, UIntPtr e);
 [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint c, uint t);
 public delegate bool Each(IntPtr h, IntPtr l);
 [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
 [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, Each e, IntPtr l);
 [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
 static string One(IntPtr h) { var t = new StringBuilder(600); var c = new StringBuilder(200); GetWindowText(h, t, 600); GetClassName(h, c, 200); uint p; GetWindowThreadProcessId(h, out p); RECT r; GetWindowRect(h, out r);
  return "pid " + p + " [" + c + "] '" + t + "' " + r.L + "," + r.T + " " + (r.R - r.L) + "x" + (r.B - r.T); }
 public static string List(uint only) { var o = new StringBuilder(); EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (IsWindowVisible(h) && (only == 0 || p == only)) { o.AppendLine("  " + One(h)); if (only != 0) EnumChildWindows(h, (k, m) => { o.AppendLine("    " + One(k)); return true; }, IntPtr.Zero); } return true; }, IntPtr.Zero); return o + "  foreground: " + One(GetForegroundWindow()); }
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
 public static IntPtr Find(uint only) { IntPtr f = IntPtr.Zero; EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); var c = new StringBuilder(200); GetClassName(h, c, 200); if (p == only && IsWindowVisible(h) && c.ToString() == "Window Class") { f = h; return false; } return true; }, IntPtr.Zero); return f; }
 public static int[] Rect(IntPtr h) { RECT r; GetWindowRect(h, out r); return new[] { r.L, r.T, r.R, r.B }; }
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
 [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
 [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT p);
 public struct POINT { public int X, Y; }
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr LoadKeyboardLayout(string id, uint flags);
 public static string Under() { POINT p; GetCursorPos(out p); return p.X + "," + p.Y + " over " + One(WindowFromPoint(p)); }
 public static void Down(byte vk, bool ext) { keybd_event(vk, (byte)MapVirtualKey(vk, 0), ext ? 1u : 0u, UIntPtr.Zero); }
 public static void Up(byte vk, bool ext) { keybd_event(vk, (byte)MapVirtualKey(vk, 0), (ext ? 1u : 0u) | 2u, UIntPtr.Zero); }
 public static void Click(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(80); mouse_event(2,0,0,0,UIntPtr.Zero); System.Threading.Thread.Sleep(40); mouse_event(4,0,0,0,UIntPtr.Zero); }
}
'@
[void][W]::SetProcessDPIAware()
$vk = @{ Space=0x20; Enter=0x0D; Esc=0x1B; Del=0x2E; Right=0x27; Left=0x25; Ctrl=0x11 }
function Press($k, $wait = 1500) {
  $c = if ($vk.ContainsKey($k)) { $vk[$k] } else { [int][char]$k }
  $ext = $k -in 'Del','Right','Left'
  [W]::Down($c, $ext); Start-Sleep -Milliseconds 40; [W]::Up($c, $ext); Start-Sleep -Milliseconds $wait
}
function CtrlZ { [W]::Down(0x11,$false); Press 'Z' 60; [W]::Up(0x11,$false); Start-Sleep 1 }
function Shot($name) {
  $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $i = [Drawing.Bitmap]::new($b.Width, $b.Height); $g = [Drawing.Graphics]::FromImage($i)
  $g.CopyFromScreen(0, 0, 0, 0, $i.Size); $i.Save("$pwd\shots\$name.jpg", [Drawing.Imaging.ImageFormat]::Jpeg); $g.Dispose(); $i.Dispose()
}
function Check($ok, $what) { if ($ok) { "ok: $what" } else { $script:failed++; "FAILED: $what" } }
function Flick { Get-Process flick -ErrorAction SilentlyContinue | Select-Object -First 1 }
function WaitWindow($seconds = 30) {
  for ($i = 0; $i -lt $seconds * 20; $i++) { $p = Flick; if ($p -and [W]::Find($p.Id) -ne [IntPtr]::Zero) { return $p }; Start-Sleep -Milliseconds 50 }
}
function Focus($p) {
  $h = [W]::Find($p.Id); "  has the keyboard when it opens: $([W]::GetForegroundWindow() -eq $h)"
  for ($n = 1; $n -le 6 -and [W]::GetForegroundWindow() -ne $h; $n++) {
    if ($n -gt 1) { [void][W]::ShowWindow($h, 6); Start-Sleep -Milliseconds 700; [void][W]::ShowWindow($h, 3); Start-Sleep -Milliseconds 900 }
    [W]::Down(0x12,$false); $set = [W]::SetForegroundWindow($h); [W]::Up(0x12,$false); Start-Sleep -Milliseconds 300
    if ([W]::GetForegroundWindow() -ne $h) { $r = [W]::Rect($h); [W]::Click([Math]::Max($r[0], 0) + 250, [Math]::Max($r[1], 0) + 14); Start-Sleep -Milliseconds 700 }
    "  attempt $n, allowed: $set, mouse at $([W]::Under())"
  }
}
# A small patch in the middle of the window, as a string that changes with the photo.
function Patch {
  $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $i = [Drawing.Bitmap]::new(24, 24); $g = [Drawing.Graphics]::FromImage($i)
  $g.CopyFromScreen($b.Width / 2 - 12, $b.Height / 2 - 12, 0, 0, $i.Size)
  $s = foreach ($n in 0..23) { $i.GetPixel($n, $n).ToArgb() }; $g.Dispose(); $i.Dispose(); $s -join ','
}
function Decisions {
  $d = @{}; Get-ChildItem "$env:LOCALAPPDATA\Flick" -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object {
    Get-Content $_ -Encoding utf8 | ForEach-Object { $f = $_ -split "`t"; if ($f.Count -ge 4) { $d[$f[-1]] = $f[0] } } }
  $d
}

(Get-CimInstance Win32_OperatingSystem | ForEach-Object { "$($_.Caption) $($_.Version) $($_.OSArchitecture)" })
Get-CimInstance Win32_VideoController | ForEach-Object { "Graphics: $($_.Name)" }
try { Set-DisplayResolution -Width 1920 -Height 1080 -Force } catch { "resolution unchanged: $_" }
Start-Sleep 2
# The welcome screen of a new Windows account covers everything on Windows 11.
Get-Process wsl, CloudExperienceHost*, UserOOBEBroker, SystemPropertiesComputerName, StartMenuExperienceHost, SearchHost, WWAHost, WebExperienceHost* -ErrorAction SilentlyContinue | ForEach-Object { "closing $($_.Name)"; $_ | Stop-Process -Force }
# Windows 11 opens a WSL window at any moment, which takes the keyboard.
Start-Process pwsh -WindowStyle Hidden -ArgumentList '-NoProfile', '-Command', 'while ($true) { Get-Process wsl -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 200 }'
Start-Sleep 15; Press 'Esc' 500
Start-Sleep 1; (New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 1
"windows before Flick:"; [W]::List(0); Shot '000-desktop'
$photos = "$env:USERPROFILE\Pictures\Été 2026 à trier"
New-Item -ItemType Directory -Force $photos | Out-Null
Copy-Item kit\photos\* $photos
$before = @{}; Get-ChildItem $photos | ForEach-Object { $before[$_.Name] = (Get-FileHash $_).Hash }
"photos: $($before.Keys | Sort-Object)"

"== install"
$setup = Start-Process kit\Flick-Setup.exe '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/CURRENTUSER' -Wait -PassThru
$app = "$env:LOCALAPPDATA\Programs\Flick"
Check ($setup.ExitCode -eq 0 -and (Test-Path "$app\flick.exe")) 'Flick installs'

"== start from the menu of the folder"
"graphics: $Graphics"
if ($Graphics -eq 'opengl') { Copy-Item kit\mesa\*.dll $app }
$idle = Patch
$clock = [Diagnostics.Stopwatch]::StartNew()
$folder = (New-Object -ComObject Shell.Application).Namespace((Split-Path $photos)).ParseName((Split-Path $photos -Leaf))
$folder.InvokeVerb('Flick')
$p = WaitWindow
Check ($null -ne $p) "the menu opens Flick after $($clock.ElapsedMilliseconds) ms"
if ($null -eq $p) { Shot 'no-window'; exit 1 }
while ((Patch) -eq $idle -and $clock.Elapsed.TotalSeconds -lt 40) { Start-Sleep -Milliseconds 30 }
"first photo on screen after $($clock.ElapsedMilliseconds) ms"
Start-Sleep 2; Shot '00-opened'; Focus $p; Shot '01-first'
[W]::List(0)
Check ([W]::GetForegroundWindow() -eq [W]::Find($p.Id)) 'the window has the keyboard'
if ([W]::GetForegroundWindow() -ne [W]::Find($p.Id)) { exit 1 }

"== change photo"
$times = foreach ($n in 1..6) {
  $old = Patch; $clock.Restart(); [W]::Down(0x27, $true); [W]::Up(0x27, $true)
  while ((Patch) -eq $old -and $clock.ElapsedMilliseconds -lt 5000) { }
  $clock.ElapsedMilliseconds; Start-Sleep 2
}
"key to new photo on screen, in ms (software graphics): $($times -join ' ')"
Check (($times | Measure-Object -Maximum).Maximum -lt 5000) 'every arrow changes the photo'
Shot '02-heic'
Press 'Right'; Shot '03-webp'; Press 'Right'; Shot '04-png'
foreach ($n in 1..8) { Press 'Left' 500 }

"== decide"
Press 'Space'; Shot '05-kept-one'
Press 'C' 3500; Shot '06-compare'; "in front: $([W]::GetForegroundWindow() -eq [W]::Find((Flick).Id))"
Press '2' 2500; Shot '07-after-choice'
Press 'X'; Shot '08-rejected'
CtrlZ; Shot '09-undone'
Press 'X'
Press 'I'; Shot '10-details'; Press 'I' 500
Press 'Z'; Shot '11-zoom'; Press 'Z' 500
Press 'F' 2500; Shot '12-full-screen'; Press 'Esc' 2500; Shot '13-back'
$d = Decisions; "decisions: $(($d.GetEnumerator() | Sort-Object Name | ForEach-Object { "$($_.Name)=$($_.Value)" }) -join ', ')"
Check ($d.Values -contains 'K' -and $d.Values -contains 'X') 'decisions are saved'
Check ((Get-ChildItem $photos).Count -eq 9) 'no photo has moved yet'
$net = Get-NetTCPConnection -OwningProcess (Flick).Id -ErrorAction SilentlyContinue
Check ($null -eq $net) 'Flick opens no network connection'
"peak memory: $([int]((Flick).PeakWorkingSet64 / 1MB)) MB (with software graphics)"

"== close and resume"
[void][W]::PostMessage([W]::Find((Flick).Id), 0x10, 0, 0); Start-Sleep 3
Check ($null -eq (Flick)) 'Flick closes'
$clock.Restart(); $folder.InvokeVerb('Flick'); $p = WaitWindow
while ((Patch) -eq $idle -and $clock.Elapsed.TotalSeconds -lt 40) { Start-Sleep -Milliseconds 30 }
"second start: photo on screen after $($clock.ElapsedMilliseconds) ms"; Start-Sleep 2; Focus $p; Shot '14-resumed'

"== review and send to the Recycle Bin"
$d = Decisions
Press 'Enter' 2500; Shot '15-review'
Press 'Del' 1500; Shot '16-confirm'
Check ((Get-ChildItem $photos).Count -eq 9) 'nothing moves before the confirmation'
Press 'Enter' 5000; Shot '17-done'
$rejected = $d.Keys | Where-Object { $d[$_] -eq 'X' }
$left = Get-ChildItem $photos
Check ($rejected -and -not ($left.Name | Where-Object { $_ -in $rejected })) "the $(@($rejected).Count) rejected photos left the folder"
Check ($left.Count -eq 9 - @($rejected).Count) 'the other photos are still there'
Check (-not ($left | Where-Object { (Get-FileHash $_).Hash -ne $before[$_.Name] })) 'the other photos are identical'
$bin = (New-Object -ComObject Shell.Application).Namespace(10)
$items = @($bin.Items() | Where-Object { $_.ExtendedProperty('System.Recycle.DeletedFrom') -eq $photos })
"in the bin: $($items.Name -join ', ')"
Check ($items.Count -eq @($rejected).Count) 'they are in the Recycle Bin'
foreach ($i in $items) { $i.InvokeVerb('undelete') }; Start-Sleep 3
$back = Get-ChildItem $photos
Check ($back.Count -eq 9 -and -not ($back | Where-Object { (Get-FileHash $_).Hash -ne $before[$_.Name] })) 'they can be restored, identical'

"== choose a folder in the dialog"
Get-Process flick | Stop-Process; Start-Sleep 1
Start-Process "$app\flick.exe"; $p = WaitWindow; Start-Sleep 2; Focus $p; Shot '18-welcome'
$clock.Restart(); Press 'O' 500
while ([W]::List((Flick).Id) -notmatch '#32770' -and $clock.Elapsed.TotalSeconds -lt 60) { Start-Sleep -Milliseconds 200 }
"the dialog opens after $($clock.ElapsedMilliseconds) ms"; Start-Sleep 5; Shot '19-dialog'
Set-Clipboard $photos; [W]::Down(0x11,$false); Press 'V' 60; [W]::Up(0x11,$false); Start-Sleep 1; Shot '20-dialog-typed'
# The first Enter goes into the folder, the second one chooses it.
Press 'Enter' 3000; Shot '21-dialog-inside'; Press 'Enter' 4000; Shot '21-dialog-answer'
Check ([W]::List((Flick).Id) -notmatch '#32770') 'the dialog accepts the folder'
function Lines { (Get-ChildItem "$env:LOCALAPPDATA\Flick" -Recurse -File | Get-Content | Measure-Object).Count }
$n = Lines; Press 'Right'; Press 'X'; Shot '22-sorting'
Check ((Lines) -eq $n + 1 -and [W]::GetForegroundWindow() -eq [W]::Find((Flick).Id)) 'photos of that folder can be sorted'

"== uninstall"
Get-Process flick -ErrorAction SilentlyContinue | Stop-Process; Start-Sleep 1
Remove-Item "$app\opengl32.dll","$app\libgallium_wgl.dll","$app\dxil.dll" -ErrorAction SilentlyContinue
$u = Start-Process "$app\unins000.exe" '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART' -Wait -PassThru; Start-Sleep 5
Check ($u.ExitCode -eq 0 -and -not (Test-Path $app)) 'Flick uninstalls'
Check ((Get-ChildItem $photos).Count -eq 9) 'the photos stay'
"failures: $script:failed"
exit $script:failed
