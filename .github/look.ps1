# Temporary: the real program on a real Windows, with made-up agents and a picture of the window.
$ErrorActionPreference = 'Continue'
$out = "$PWD\look"; New-Item -ItemType Directory -Force $out | Out-Null
$bin = "$env:LOCALAPPDATA\Programs\SynagyCode\bin"
$mesa = Start-Job { Set-Location $using:PWD; Invoke-WebRequest https://github.com/pal1000/mesa-dist-win/releases/download/26.3.3/mesa3d-26.3.3-release-msvc.7z -OutFile mesa.7z; 7z x mesa.7z -omesa -y }
python -m http.server 8123 --directory dist *> $null &
Start-Sleep 2
$env:SYNAGY_CODE_FROM = 'http://127.0.0.1:8123'
Get-Content site/public/install.ps1 -Raw | powershell -NoProfile -Command '$input | Out-String | iex' 2>&1 | Tee-Object "$out\install.txt"
"--- second time, over the first"; Get-Content site/public/install.ps1 -Raw | powershell -NoProfile -Command '$input | Out-String | iex' 2>&1 | Tee-Object "$out\install2.txt"
$mesa | Wait-Job | Out-Null
Copy-Item mesa\x64\opengl32.dll, mesa\x64\libgallium_wgl.dll $bin
$env:GALLIUM_DRIVER = 'llvmpipe'; $env:HERDR_ENV = ''
# A pretended release with a higher number, and an installed program that differs from it.
$rel = "$PWD\rel"; New-Item -ItemType Directory -Force $rel, "$PWD\fake" | Out-Null; Copy-Item dist\* $rel; Set-Content "$rel\version.txt" '9.9.9'; $env:LOOK_REL = $rel
rustc -O -o "$PWD\fake\curl.exe" .github\curl.rs; $env:Path = "$PWD\fake;$env:Path"
$new = (Get-FileHash "$bin\scode.exe").Hash; $f = [IO.File]::Open("$bin\scode.exe", 'Append'); $f.Write([Text.Encoding]::ASCII.GetBytes('old'), 0, 3); $f.Close()
$old = (Get-FileHash "$bin\scode.exe").Hash; "old $($old.Substring(0,8)), new $($new.Substring(0,8))"
$herdr = "$env:LOCALAPPDATA\Programs\Herdr\bin\herdr.exe"
$app = Start-Process "$bin\scode.exe" -PassThru -RedirectStandardError "$out\err.txt" -RedirectStandardOutput "$out\std.txt"
Start-Sleep 5
"scode alive: $(-not $app.HasExited)"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function Shot($n) { $b = [Windows.Forms.SystemInformation]::VirtualScreen; $i = New-Object Drawing.Bitmap $b.Width, $b.Height; $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size); $i.Save("$out\$n.png"); $g.Dispose() }
$texts = Get-Content .github/look.json -Raw | ConvertFrom-Json
$ids = @()
foreach ($t in $texts) {
  $d = "$env:TEMP\projects\$($t.dir)"; New-Item -ItemType Directory -Force $d | Out-Null
  $f = "$env:TEMP\$($t.dir).txt"; [IO.File]::WriteAllText($f, $t.text)
  $r = & $herdr workspace create --cwd $d --no-focus | Out-String | ConvertFrom-Json
  $id = $r.result.root_pane.pane_id; $ids += $id; Start-Sleep 2
  & $herdr pane run $id "python $PWD\.github\fake.py $f" | Out-Null
  & $herdr pane rename $id $t.name | Out-Null
  & $herdr pane report-agent $id --source look --agent $t.agent --state $t.state | Out-Null
}
Start-Sleep 4; Shot 1-agents
Add-Type @'
using System; using System.Runtime.InteropServices;
public class M { [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y); [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e); [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref P p); [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out R r); public struct P { public int X, Y; } public struct R { public int L, T, Rr, B; } public static R Win(IntPtr h) { R r; GetClientRect(h, out r); P p = new P(); ClientToScreen(h, ref p); r.L += p.X; r.Rr += p.X; r.T += p.Y; r.B += p.Y; return r; } public static void Click(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(150); mouse_event(2, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(80); mouse_event(4, 0, 0, 0, UIntPtr.Zero); } }
'@
$app.Refresh(); $r = [M]::Win($app.MainWindowHandle); "window: $($r.L) $($r.T) $($r.Rr) $($r.B), title '$($app.MainWindowTitle)'"
[M]::Click([int]($r.L + ($r.Rr - $r.L) / 4), $r.B - 50); Start-Sleep 1
"in front: $([M]::GetForegroundWindow() -eq $app.MainWindowHandle)"
[Windows.Forms.SendKeys]::SendWait('hello from windows'); Start-Sleep 1; Shot 2-typed; [Windows.Forms.SendKeys]::SendWait('{ENTER}'); Start-Sleep 2; Shot 3-sent
"typed:"; Get-ChildItem $env:TEMP\*.in | ForEach-Object { "$($_.Name): $(Get-Content $_ -Raw)" }
# A notification, while something else is in front.
function Toasts { powershell -NoProfile -Command '[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; $l = [Windows.UI.Notifications.ToastNotificationManager]::History.GetHistory("SynagyCode.App"); "toasts: $(@($l).Count)"; $l | ForEach-Object { $_.Content.GetXml() }' }
Toasts
$note = Start-Process notepad -PassThru; Start-Sleep 3
"in front before the question: $([M]::GetForegroundWindow() -eq $app.MainWindowHandle)"
[IO.File]::WriteAllText("$env:TEMP\$($texts[2].dir).txt", $texts[0].text); Start-Sleep 1; & $herdr pane report-agent $ids[2] --source look --agent codex --state blocked | Out-Null
Start-Sleep 3; Toasts; Shot 4-notification
Stop-Process $note -ErrorAction SilentlyContinue; Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process
[M]::Click([int]($r.L + ($r.Rr - $r.L) / 4), $r.B - 50); Start-Sleep 2; "back in the window:"; Toasts
# The update from inside the window.
[Windows.Forms.SendKeys]::SendWait('half a thought'); Start-Sleep 1
[M]::Click($r.Rr - 129, $r.B - 41); Start-Sleep 1; Shot 5-updating; Start-Sleep 9; Shot 6-updated
"asked for:"; Get-Content "$rel\curl.log"
"in front after the update: $(@(Get-Process scode)[0].MainWindowHandle -eq [M]::GetForegroundWindow())"
$now = @(Get-Process scode); "scode processes: $($now.Count), another one: $($now[0].Id -ne $app.Id), on the disk $((Get-FileHash "$bin\scode.exe").Hash.Substring(0,8)), window: $(($w = [M]::Win($now[0].MainWindowHandle)).L) $($w.T) $($w.Rr) $($w.B)"
foreach ($p in $now) { "  $($p.Id) started $($p.StartTime.ToString("HH:mm:ss")), title '$($p.MainWindowTitle)'" }
Get-ChildItem $bin | Out-String
Get-Content "$out\err.txt", "$out\std.txt"
"memory: $([int]($now[0].WorkingSet64 / 1MB)) MB"
"syc: $(cmd /c "$bin\syc.exe --version")"
Stop-Process $now; Start-Sleep 1; "agents live on:"; & $herdr pane list | Out-String | ForEach-Object { ($_ | ConvertFrom-Json).result.panes | ForEach-Object { "$($_.label) $($_.agent) $($_.agent_status)" } }

Get-Process python, scode -ErrorAction SilentlyContinue | Stop-Process -Force; & $herdr server stop
# The pictures small in the log too, in case the upload does not work.
foreach ($n in '1-agents', '4-notification', '5-updating', '6-updated') {
  $i = [Drawing.Image]::FromFile("$out\$n.png"); $m = New-Object IO.MemoryStream; $i.Save($m, [Drawing.Imaging.ImageFormat]::Jpeg); $b = [Convert]::ToBase64String($m.ToArray())
  "PIC $n"; for ($k = 0; $k -lt $b.Length; $k += 4000) { "B64 " + $b.Substring($k, [Math]::Min(4000, $b.Length - $k)) }
}
exit 0
