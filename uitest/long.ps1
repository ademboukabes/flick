param([string]$Graphics = 'none')
$source = Get-Content "$PSScriptRoot\stress.ps1" -Raw -Encoding utf8
$start = $source.IndexOf('$source ='); $end = $source.IndexOf('"== damaged')
. ([scriptblock]::Create($source.Substring($start, $end - $start).Replace('$PSScriptRoot', $PSScriptRoot)))
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
foreach ($parts in 1, 3, 4, 5, 6) {
  $d = "$root\essai $parts\" + ((1..$parts | ForEach-Object { "un dossier avec un nom vraiment très long numéro $_" }) -join '\')
  [void][IO.Directory]::CreateDirectory($d); $hash = @{}
  foreach ($n in 2..4) { [IO.File]::Copy("$kit\IMG_$n.jpg", "$d\IMG_$n.jpg"); [IO.File]::AppendAllText("$d\IMG_$n.jpg", [Guid]::NewGuid()); $hash["IMG_$n.jpg"] = (Get-FileHash -LiteralPath "$d\IMG_$n.jpg").Hash }
  "== folder of $($d.Length) characters"
  Open-Flick $d; Press 'X'; Press 'X'; Press 'Enter' 2500; Press 'Del' 1500; Press 'Enter' 6000; Shot "long-$parts"
  "  left: $(([IO.Directory]::GetFiles($d) | Split-Path -Leaf) -join ' ')"
  $raw = @(Get-ChildItem -LiteralPath "C:\`$Recycle.Bin\$sid" -Force -File | Where-Object Name -like '$R*'); $all = @{}; $raw | ForEach-Object { $all[(Get-FileHash -LiteralPath $_.FullName).Hash] = $_.Name }
  foreach ($name in 'IMG_2.jpg','IMG_3.jpg') {
    $here = [IO.File]::Exists("$d\$name"); $file = $all[$hash[$name]]
    Check ($here -or $file) "$name exists (in the folder: $here, in the bin: $file)"
    if ($file) { $info = [Text.Encoding]::Unicode.GetString([IO.File]::ReadAllBytes("C:\`$Recycle.Bin\$sid\" + $file.Replace('$R','$I'))[28..2000]).Trim([char]0); "  recorded origin is right: $($info -eq "$d\$name") ($($info.Length) characters)" }
  }
  $items = @((New-Object -ComObject Shell.Application).Namespace(10).Items()); $mine = @($items | Where-Object { $all[$hash['IMG_2.jpg']] -and $_.Path -like "*$($all[$hash['IMG_2.jpg']])" })
  "  listed by Explorer: $($mine.Count), origin: $($mine | ForEach-Object { $_.ExtendedProperty('System.Recycle.DeletedFrom') })"
  if ($mine) { $mine[0].InvokeVerb('undelete'); Start-Sleep 3; "  restored: $([IO.File]::Exists("$d\IMG_2.jpg"))"; Shot "long-$parts-restored" }
}
"failures: $script:failed"; exit $script:failed
