# Runs the pet on a real Windows and checks that it notices everything it should and does what it must.
#   live.ps1 PROGRAM [-older OLDER_PROGRAM] [-only "startup mouse keys own screen media claude"]
# It takes over the mouse and the keyboard, closes browsers, players and terminals without asking, changes
# settings and installs things: it is for a machine that is thrown away afterwards, as those of GitHub.
param([Parameter(Mandatory)][string]$exe, [string]$older, [string]$only)
if (-not $env:CI) { 'Not here: this is for a machine that is thrown away afterwards.'; exit 2 }
$ErrorActionPreference = 'Continue'
$here = $PSScriptRoot; $shots = "$here\shots"; New-Item -ItemType Directory -Force $shots | Out-Null
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Path "$here\Desk.cs"
[Desk]::SeePixels()
$exe = (Get-Item $exe).FullName
$folder = "$env:APPDATA\DeskBuddy"; $log = "$folder\log.txt"; $own = "$env:LOCALAPPDATA\DeskBuddy\desk-buddy.exe"
$script:failed = @(); $script:mark = 0
$env:DESK_BUDDY_TRACE = '1'
New-Item -ItemType Directory -Force $folder | Out-Null

# -- Looking ------------------------------------------------------------------------------------------

function Wants($section) { (-not $only) -or ($only -split '[ ,]+' -contains $section) }
function Shot($name) {
  $image = New-Object System.Drawing.Bitmap ([Desk]::Width()), ([Desk]::Height())
  [System.Drawing.Graphics]::FromImage($image).CopyFromScreen(0, 0, 0, 0, $image.Size)
  $image.Save("$shots\$name.png"); $image.Dispose()
}
function ColorAt($x, $y) {
  $image = New-Object System.Drawing.Bitmap 1, 1
  [System.Drawing.Graphics]::FromImage($image).CopyFromScreen($x, $y, 0, 0, $image.Size)
  $image.GetPixel(0, 0).Name
}
function Lines { @(Get-Content $log -Encoding UTF8 -ErrorAction SilentlyContinue | Select-Object -Skip $script:mark) }
function Mark { $script:mark = @(Get-Content $log -ErrorAction SilentlyContinue).Count }
function Did { (Lines | Where-Object { $_ -match ' doing (\S+)' } | ForEach-Object { ($_ -split ' ')[2] }) -join ' ' }
function Say($isGood, $label, $detail) {
  if (-not $isGood) { $script:failed += $label }
  "{0}  {1}   {2}" -f $(if ($isGood) { 'ok  ' } else { 'FAIL' }), $label, $detail
}
# Waits until something happens, or until something is written that looks like that.
function Until($seconds, $test) {
  $until = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $until) { if (& $test) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function Await($pattern, $seconds) { Until $seconds { Lines | Where-Object { $_ -match $pattern } } }
function Expect($label, $pattern, $seconds) { Say (Await $pattern $seconds) $label (Did) }
function Settle { [void](Until 45 { @(Get-Content $log | Where-Object { $_ -match ' doing ' })[-1] -match 'doing stand' }) }
function Weigh($name) {
  $p = Get-Process desk-buddy; $before = $p.TotalProcessorTime.TotalSeconds; Start-Sleep 6; $p.Refresh()
  "      {0}: {1:n1} MB in use, {2:n1} MB private, {3:n1} % of a core" -f $name, ($p.WorkingSet64 / 1MB), ($p.PrivateMemorySize64 / 1MB), (($p.TotalProcessorTime.TotalSeconds - $before) / 6 * 100)
}

# -- Doing --------------------------------------------------------------------------------------------

# Runs something and waits for it. Not for what it starts, as Start-Process would, and not forever.
function Run($program, $words) {
  $how = New-Object Diagnostics.ProcessStartInfo $program, $words; $how.UseShellExecute = $false; $how.CreateNoWindow = $true
  $p = [Diagnostics.Process]::Start($how)
  if (-not $p.WaitForExit(15000)) { $p.Kill(); Say $false "it is done with '$words' in time" $program }
}
# This script is an administrator, and neither the pet nor what you use it with are. Leaves the number in $id.
function Launch($program, $words, $folder = $env:TEMP) {
  $script:id = [Desk]::StartPlain("`"$program`" $words", $folder)
  if ($script:id -le 0) { Say $false "$program starts as a plain user" "error $(-$script:id)" }
}
# The taskbar of these machines belongs to an administrator, and takes nothing from the icon of anybody else.
# In a real one it is as plain as the rest. The first one to come after that of an administrator trips over what
# is left of it, and is gone in two seconds.
function Taskbar {
  Stop-Process -Name explorer -Force -ErrorAction SilentlyContinue; Start-Sleep 2
  foreach ($try in 1..4) { Launch "$env:SystemRoot\explorer.exe" ''; Start-Sleep 7; if ([Desk]::Open('Shell_TrayWnd')) { break } }
}
function Order($words) { Run $exe $words }
function Leave { if (Get-Process desk-buddy -ErrorAction SilentlyContinue) { Order 'quit'; Start-Sleep 2 } }
function Fresh {
  Leave; Remove-Item $log -ErrorAction SilentlyContinue; $script:mark = 0
  '{"pace":"minimal","roams":false,"is_settled":true}' | Set-Content "$folder\settings.json" -Encoding ascii
  Launch $exe 'start'; Start-Sleep 4
  Settle
}
function Keys($keys) { [System.Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep -Milliseconds 800 }
function Click { [Desk]::Button(2); Start-Sleep -Milliseconds 60; [Desk]::Button(4) }
function OnPet { $at = [Desk]::Where(2); [Desk]::Point(($at.Left + $at.Right) / 2, ($at.Top + $at.Bottom) / 2); Start-Sleep -Milliseconds 150 }
# Clicks on its menu, in the pixels that it has at 100 %.
function OnMenu($x, $y) {
  $at = [Desk]::Where(3); $scale = ($at.Right - $at.Left) / 384
  [Desk]::Point($at.Left + $x * $scale, $at.Top + $y * $scale); Start-Sleep -Milliseconds 150; Click; Start-Sleep -Milliseconds 700
}
function Drag($x, $y, $steps, $pause) {
  $at = [Desk]::Where(2); $x0 = ($at.Left + $at.Right) / 2; $y0 = ($at.Top + $at.Bottom) / 2
  OnPet; [Desk]::Button(2)
  for ($i = 1; $i -le $steps; $i++) { Start-Sleep -Milliseconds $pause; [Desk]::Point($x0 + ($x - $x0) * $i / $steps, $y0 + ($y - $y0) * $i / $steps) }
}
function Out($label, $x, $y, $steps, $pause, $wait, $pattern) {
  $w = [Desk]::Width(); $h = [Desk]::Height()
  Settle; Drag ($w / 2) ($h * 0.7) 20 15; Start-Sleep -Milliseconds 200; [Desk]::Button(4); Settle
  Mark; Drag $x $y $steps $pause; Start-Sleep -Milliseconds $wait; [Desk]::Button(4); Start-Sleep -Milliseconds 500; Shot "out-$($label -replace '\W', '-')"
  $isBack = Await $pattern 30; Settle; Say ($isBack -and (IsIn)) $label (Did)
}
# Does something and waits until it shows. How long that takes, in milliseconds, is left in $took.
function Shows($do, $test) {
  $watch = [Diagnostics.Stopwatch]::StartNew(); & $do | Out-Host
  while (-not (& $test) -and $watch.ElapsedMilliseconds -lt 9000) { Start-Sleep -Milliseconds 10 }
  $script:took = $watch.ElapsedMilliseconds; Start-Sleep 1; & $test
}
function MenuIn($open) { Shows $open { [Desk]::Seen(3) }; Start-Sleep 1 }
function IsIn { $at = [Desk]::Where(2); $at.Left -ge 0 -and $at.Right -le [Desk]::Width() -and $at.Bottom -le [Desk]::Height() -and [Desk]::Seen(2) }

Set-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon' AutoRestartShell 0 -Type DWord; Taskbar
Say ([Desk]::Open('Shell_TrayWnd') -and [Desk]::Rights($id) -eq 8192) 'the taskbar is a plain one' ([Desk]::Open('Shell_TrayWnd'))

# -- Starting -----------------------------------------------------------------------------------------

if (Wants 'startup') {
  '== starting'
  if ($older) {
    Launch $older ''; Start-Sleep 8; "      $((Get-Process desk-buddy).Path)"
    Launch $exe ''; Start-Sleep 6; $now = @(Get-Process desk-buddy)
    Say ($now.Count -eq 1 -and $now[0].Path -eq $exe) 'a newer version takes the place of an older one' ($now.Path -join ', ')
    Say ((Get-FileHash $own).Hash -eq (Get-FileHash $exe).Hash) 'also as the one that starts with Windows' (Get-Item $own).VersionInfo.FileVersion
  }
  Leave; 1..3 | ForEach-Object { Launch $exe 'start' }; Start-Sleep 8
  Say (@(Get-Process desk-buddy).Count -eq 1) 'three at once are one' ''

  # The first time, straight from a download.
  Leave; Remove-Item $own, "$folder\settings.json" -ErrorAction SilentlyContinue
  $run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'; Remove-ItemProperty $run DeskBuddy -ErrorAction SilentlyContinue
  $download = 'C:\download\desk-buddy.exe'; New-Item -ItemType Directory -Force 'C:\download' | Out-Null; Copy-Item $exe $download
  Set-Content $download -Stream Zone.Identifier -Value "[ZoneTransfer]`r`nZoneId=3"
  # Anybody can leave something with the name of a library among your downloads.
  $names = 'd2d1', 'dwrite', 'dwmapi', 'version', 'comdlg32', 'uxtheme'; $names | ForEach-Object { Copy-Item "$env:SystemRoot\System32\$_.dll" 'C:\download' }
  Launch $download ''; Start-Sleep 5
  Say ((Get-ItemProperty $run).DeskBuddy -eq "`"$own`" start" -and (Test-Path $own)) 'from the first time, it starts with Windows' (Get-ItemProperty $run).DeskBuddy
  Say (-not (Get-Item $own -Stream Zone.Identifier -ErrorAction SilentlyContinue)) 'without the mark of what is downloaded' ''
  $loaded = (Get-Process desk-buddy).Modules.FileName; $planted = $loaded | Where-Object { $_ -like 'C:\download\*.dll' }
  Say ($loaded.Count -gt 10 -and -not $planted) 'none of its libraries come from the downloads' "$($loaded.Count) of them. $planted"
  $defender = "$env:ProgramFiles\Windows Defender\MpCmdRun.exe"
  if (Test-Path $defender) { "      Defender: $(& $defender -Scan -ScanType 3 -File $exe -DisableRemediation | Select-Object -Last 2)" }
  Leave; Remove-Item $download; Launch "$env:SystemRoot\System32\cmd.exe" "/c start `"`" $((Get-ItemProperty $run).DeskBuddy)"; Start-Sleep 6
  Say ((Get-Process desk-buddy -ErrorAction SilentlyContinue).Path -eq $own) 'signing in starts it, even without the download' ''

  # Turned off in the Task Manager, where it can be turned on as well. Then on and off again in its own menu.
  $approved = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'
  if (-not (Test-Path $approved)) { New-Item $approved -Force | Out-Null }
  Leave; Set-ItemProperty $approved DeskBuddy ([byte[]](3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)) -Type Binary
  if ($older) { Copy-Item $older $own -Force } else { Remove-Item $own }
  Fresh; $veto = (Get-ItemProperty $approved).DeskBuddy
  Say ($veto -and $veto[0] -eq 3) 'turned off in the Task Manager, it stays off' "$veto"
  Say ((Get-FileHash $own).Hash -eq (Get-FileHash $exe).Hash) 'and up to date, for when you turn it on there' ''
  Say (MenuIn { Order 'menu' }) 'opened again, the program shows its menu' "in $took ms"
  OnMenu 320 221; [Desk]::Wheel(-30); Start-Sleep 1; Shot 'startup-off'; OnMenu 192 603; Shot 'startup-on'
  $veto = (Get-ItemProperty $approved).DeskBuddy
  Say ((Test-Path $own) -and -not $veto) 'its own switch turns it on again' "$veto"
  OnMenu 192 603; Say (-not (Get-ItemProperty $run).DeskBuddy) 'and off' ''
  Keys '{ESC}'; Leave

  # Settings that somebody has touched, and not well.
  '{"size":"huge",}' | Set-Content "$folder\settings.json" -Encoding ascii; Remove-Item $log -ErrorAction SilentlyContinue
  Launch $exe 'start'; Start-Sleep 6
  Say ((Get-Process desk-buddy -ErrorAction SilentlyContinue) -and (Test-Path "$folder\settings.bad.json")) 'broken settings are kept aside' "$(Get-Content $log | Select-String 'no sense')"
  Say (-not (Get-ItemProperty $run).DeskBuddy) 'and it does not take it for the first time' ''
}
Fresh; Weigh 'resting'
Say ([Desk]::Rights((Get-Process desk-buddy).Id) -eq 8192) 'it runs as a plain user' ([Desk]::Rights((Get-Process desk-buddy).Id))

# -- The mouse ----------------------------------------------------------------------------------------

if (Wants 'mouse') {
  '== the mouse'
  $w = [Desk]::Width(); $h = [Desk]::Height()
  Out 'pushed out through the top' ($w / 2) 0 20 15 200 'doing (away|landing)'
  Out 'pushed out through the bottom' ($w / 2) ($h - 1) 20 15 200 'doing resurfacing'
  Out 'pushed out through the left' 0 ($h / 2) 20 15 200 'doing peeking'
  Out 'pushed out through the right' ($w - 1) ($h / 2) 20 15 200 'doing peeking'
  Out 'thrown up' ($w / 2) 60 4 12 0 'doing away'
  Out 'thrown to the left' 60 ($h * 0.6) 4 12 0 'doing away'
  Out 'thrown to the right' ($w - 60) ($h * 0.6) 4 12 0 'doing away'
  Settle; Mark; Drag ($w / 2) ($h / 2) 10 15
  for ($i = 0; $i -lt 150; $i++) { [Desk]::Point($w / 2 + 170 * [Math]::Cos($i / 5), $h / 2 + 170 * [Math]::Sin($i / 5)); Start-Sleep -Milliseconds 12 }
  [Desk]::Button(4); Expect 'spun around it lands dizzy' 'doing reel' 20
  Settle; Mark; OnPet; 1..5 | ForEach-Object { Click; Start-Sleep -Milliseconds 200 }
  Expect 'five clicks make it dizzy' 'doing dizzy' 5
  Settle; Mark; $at = [Desk]::Where(2)
  for ($i = 0; $i -lt 16; $i++) { [Desk]::Point(($at.Left + $at.Right) / 2 + 15 * (1 - 2 * ($i % 2)), ($at.Top + $at.Bottom) / 2); Start-Sleep -Milliseconds 90 }
  Expect 'stroked it is happy' 'doing love' 5
  Settle; [Desk]::Point(5, 5)
  '{"walls":true,"pace":"minimal","roams":false,"is_settled":true}' | Set-Content "$folder\settings.json" -Encoding ascii
  Leave; Launch $exe 'start'; Start-Sleep 4; Settle; Mark; Drag ($w - 60) ($h * 0.6) 4 12; [Desk]::Button(4); Start-Sleep 2; Settle
  Say (-not (Lines | Where-Object { $_ -match 'doing (away|peeking)' }) -and (IsIn)) 'with walls it bounces and does not leave' (Did)
  Fresh
}

# -- The keyboard -------------------------------------------------------------------------------------

if (Wants 'keys') {
  '== the keyboard'
  # Windows tells nobody what is typed into the window of an administrator.
  Launch "$env:SystemRoot\System32\notepad.exe" ''; Start-Sleep 3; Settle; Mark
  1..15 | ForEach-Object { [System.Windows.Forms.SendKeys]::SendWait('^1'); Start-Sleep -Milliseconds 120; [System.Windows.Forms.SendKeys]::SendWait('^2'); Start-Sleep -Milliseconds 120 }
  Say (-not (Await 'doing typing' 2)) 'shortcuts are not writing' (Did)
  Mark; 1..40 | ForEach-Object { [System.Windows.Forms.SendKeys]::SendWait('a'); Start-Sleep -Milliseconds 110 }
  Expect 'you write and it takes out its laptop' 'doing typing' 3; Shot 'typing'
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
  Expect 'and puts it away when you are done' 'doing stand' 20
}

# -- What is its own ----------------------------------------------------------------------------------

if (Wants 'own') {
  '== its menu, its dialog and its icon'
  OnPet; Say (MenuIn { [Desk]::Button(8); [Desk]::Button(16) }) 'the right button opens the menu' "in $took ms"; Shot 'menu'
  Mark; OnMenu 64 221; OnMenu 192 270; Expect 'a surprise is something to see' 'doing (?!stand)' 5; Settle
  OnMenu 192 221; OnMenu 348 383; Start-Sleep 2; Say ([Desk]::Open('#32770')) 'the last colour opens the dialog' ([Desk]::Open('#32770')); Shot 'colour'
  Mark; Order 'trick wave'; Expect 'the pet goes on with its life meanwhile' 'doing wave' 5
  $isOver = Shows { [System.Windows.Forms.SendKeys]::SendWait('{ESC}') } { -not [Desk]::Open('#32770') }
  Say ($isOver -and [Desk]::Seen(3)) 'Esc closes it and leaves the menu' "in $took ms $([Desk]::Open('#32770'))"
  $personal = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'; $at = [Desk]::Where(3)
  $seen = foreach ($isLight in 1, 0, 1) {
    Set-ItemProperty $personal AppsUseLightTheme $isLight; [Desk]::Announce('ImmersiveColorSet'); Start-Sleep 2
    ColorAt ($at.Left + 200) ($at.Top + 24); Shot "menu-light-$isLight"
  }
  Say ($seen[0] -eq $seen[2] -and $seen[0] -ne $seen[1]) 'it follows the light and the dark of Windows' "$seen"
  Keys '{ESC}'; Say (-not [Desk]::Seen(3)) 'Esc closes the menu' ''
  Start-Sleep 1; Order 'menu'; Start-Sleep 2; Say ([Desk]::Front() -match 'DeskBuddy') 'opened again, its menu gets the keyboard' ([Desk]::Front())
  [Desk]::Point(5, 5); Click; Start-Sleep 1; Say (-not [Desk]::Seen(3)) 'which closes by clicking elsewhere' ''

  Say (Until 10 { [Desk]::HasIcon() }) 'it has its icon by the clock' ''
  # In sight, and not among the hidden ones.
  Get-ChildItem 'HKCU:\Control Panel\NotifyIconSettings' | Where-Object { (Get-ItemProperty $_.PSPath).ExecutablePath -like '*desk-buddy*' } |
    ForEach-Object { Set-ItemProperty $_.PSPath IsPromoted 1 }
  Taskbar; Say (Until 30 { [Desk]::HasIcon() }) 'which comes back with a new taskbar' ''; Start-Sleep 5
  $at = [Desk]::Icon(); [Desk]::Point(($at.Left + $at.Right) / 2, ($at.Top + $at.Bottom) / 2); Start-Sleep 1
  [Desk]::Button(8); [Desk]::Button(16); Start-Sleep 1; Shot 'icon-menu'
  Say ([Desk]::Open('#32768')) 'the right button on it opens its menu' "$([Desk]::Open('#32768')) by $($at.Left),$($at.Top)"
  Mark; Order 'trick love'; Expect 'the pet goes on with its life meanwhile' 'doing love' 5
  Keys '{ESC}'; Say (-not [Desk]::Open('#32768')) 'Esc closes it' ([Desk]::Open('#32768'))
  [Desk]::Point(($at.Left + $at.Right) / 2, ($at.Top + $at.Bottom) / 2); Start-Sleep 1
  Click; Start-Sleep 2; Say ([Desk]::Seen(3)) 'a click on it opens the menu of the pet' ''; Shot 'icon-click'
  Click; Start-Sleep 2; Say (-not [Desk]::Seen(3)) 'and another one closes it' ''
  Mark; Keys '^%+m'; Say (Until 8 { -not [Desk]::Seen(2) }) 'Ctrl + Alt + Shift + M hides it' (Did)
  Keys '^%+m'; Say (Until 12 { [Desk]::Seen(2) }) 'and brings it back' (Did); Settle
}

# -- The screen ---------------------------------------------------------------------------------------

function Seen($label, $isWanted) { Start-Sleep 3; Say ([Desk]::Seen(2) -eq $isWanted) $label ([Desk]::Front()) }
if (Wants 'screen') {
  '== windows that cover everything'
  [Desk]::HideTaskbar($true); Start-Sleep 2; Start-Process notepad -WindowStyle Maximized
  Seen 'a maximized window without a taskbar does not hide it' $true; Shot 'maximized'
  Keys '^{ESC}'; Seen 'nor does the start menu' $true; Shot 'start-menu'; Keys '{ESC}'
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force; [Desk]::HideTaskbar($false); Start-Sleep 2

  '== another resolution and another scale'
  $was = "$([Desk]::Width())x$([Desk]::Height())"; $modes = [Desk]::Modes(); "      $was, of $modes"
  $wanted = '1920x1080', '1600x900', '1280x1024', '1280x800', '1280x720' | Where-Object { $modes -contains $_ -and $_ -ne $was } | Select-Object -First 1
  if ($wanted) {
    Mark; $side = $wanted -split 'x'; $code = [Desk]::Resize($side[0], $side[1]); Start-Sleep 5; Settle; Shot 'resolution'
    Say ($code -eq 0 -and [Desk]::Width() -eq $side[0] -and (IsIn) -and [Desk]::Where(2).Bottom -gt $side[1] - 100) "at $wanted it stands on the new floor" "$([Desk]::Where(2).Left),$([Desk]::Where(2).Bottom)"
    [void][Desk]::Rescale(2); Start-Sleep 6; Settle; $at = [Desk]::Where(2); $size = $at.Right - $at.Left; Shot 'scale'
    Say ($size -gt 108 -and (IsIn)) 'with a larger scale it is larger' "$size pixels wide, instead of 108"
    if ($size -gt 108) {
      Out 'there too it goes out through the bottom' ([Desk]::Width() / 2) ([Desk]::Height() - 1) 20 15 200 'doing resurfacing'
      Out 'and to the right' ([Desk]::Width() - 1) ([Desk]::Height() / 2) 20 15 200 'doing peeking'
      OnPet; [Desk]::Button(8); [Desk]::Button(16); Start-Sleep 2; $at = [Desk]::Where(3); Shot 'scale-menu'
      Say ([Desk]::Seen(3) -and ($at.Right - $at.Left) -gt 384 -and $at.Bottom -le [Desk]::Height()) 'and its menu is larger and fits' "$($at.Right - $at.Left)x$($at.Bottom - $at.Top)"
      Keys '{ESC}'; Weigh 'resting, with a larger scale'
    }
    [void][Desk]::Rescale(0); Start-Sleep 4; $side = $was -split 'x'; [void][Desk]::Resize($side[0], $side[1]); Start-Sleep 5; Settle
    $at = [Desk]::Where(2); Say (($at.Right - $at.Left) -eq 108 -and (IsIn)) 'and back as it was' "$([Desk]::Width())x$([Desk]::Height())"
  } else { Say $false 'there is another resolution to try' "$modes" }
}

# -- Music and videos ---------------------------------------------------------------------------------

function Url($tab, $title, $artist, $album) {
  $e = { param($x) [uri]::EscapeDataString($x) }
  "http://localhost:8000/page.html?tab=$(& $e $tab)&title=$(& $e $title)&artist=$(& $e $artist)&album=$(& $e $album)"
}
# The beats it hears, against the 128 a minute that are playing.
function Tempo {
  Mark; Start-Sleep 12
  $at = @(Lines | Where-Object { $_ -match ' beat$' } | ForEach-Object { [double]($_ -split ' ')[0] })
  $gaps = @(for ($i = 1; $i -lt $at.Count; $i++) { $at[$i] - $at[$i - 1] })
  $middle = ($gaps | Sort-Object)[[int]($gaps.Count / 2)]
  Say ($gaps.Count -gt 8 -and [Math]::Abs($middle - 0.469) -lt 0.03) 'follows its beat' ("{0} beats, one every {1:n3} s: {2:n0} a minute" -f $at.Count, $middle, (60 / [Math]::Max($middle, 0.001)))
}
function Play($label, $program, $words, $mood, $extra) {
  Settle; Mark; Launch $program $words
  Expect "$label -> $mood" "doing $mood" 30; Shot "play-$($label -replace '\W', '-')"
  "      $((Lines | Where-Object { $_ -match ' media ' }) -join ' | ')"
  if ($extra) { & $extra }
  Get-Process chrome, msedge, firefox, vlc, mpv -ErrorAction SilentlyContinue | Stop-Process -Force
  Mark; Say (Await 'media None' 12) "$label, over" (Did)
}
if (Wants 'media') {
  '== music and videos'
  $props = "$here\props"; python "$props\beat.py" "$props\beat.wav" 128
  $web = Start-Process python "-m http.server 8000 --bind 127.0.0.1 --directory `"$props`"" -PassThru -WindowStyle Hidden; Start-Sleep 2
  $video = Url '(3) How to build a shed - YouTube' 'How to build a shed' 'Some channel' ''
  $clip = Url 'Somebody - Track (Official Video) - YouTube' 'Somebody - Track (Official Video)' 'Somebody' ''
  $song = Url 'Track - YouTube Music' 'Track' 'Somebody' ''
  $film = Url 'Film | Netflix' '' '' ''
  $chrome = "$env:ProgramFiles\Google\Chrome\Application\chrome.exe"; $edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
  $quiet = '--no-first-run --no-default-browser-check --autoplay-policy=no-user-gesture-required --disable-features=Translate --hide-crash-restore-bubble'
  Play 'a video of YouTube in Chrome' $chrome "$quiet --user-data-dir=$env:TEMP\ch `"$video`"" 'watch' {
    Mark; Launch $chrome "$quiet --user-data-dir=$env:TEMP\ch about:blank"; Start-Sleep 7
    Say (-not (Lines | Where-Object { $_ -match 'media|doing (?!watch)' })) 'and still, from another tab' "$(Did) $((Lines | Where-Object { $_ -match ' media ' }) -join ' | ')"
  }
  Play 'a music video of YouTube in Chrome' $chrome "$quiet --user-data-dir=$env:TEMP\ch `"$clip`"" 'dance' { Start-Sleep 6; Tempo; Weigh 'dancing' }
  Play 'a page without titles in Chrome' $chrome "$quiet --user-data-dir=$env:TEMP\ch `"$film`"" 'watch'
  Play 'a song of YouTube Music in Edge' $edge "$quiet --user-data-dir=$env:TEMP\ed `"$song`"" 'dance'
  Play 'a video of YouTube in Edge' $edge "$quiet --user-data-dir=$env:TEMP\ed `"$video`"" 'watch' {
    Mark; Get-Process msedge -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1
    Launch $edge "$quiet --user-data-dir=$env:TEMP\ed2 --start-fullscreen `"$video`""; Start-Sleep 9
    Seen 'in fullscreen it makes way' $false; Shot 'fullscreen'
  }
  New-Item -ItemType Directory -Force "$env:TEMP\ff" | Out-Null
  Set-Content "$env:TEMP\ff\user.js" @'
user_pref("media.autoplay.default", 0);
user_pref("media.autoplay.blocking_policy", 0);
user_pref("browser.startup.homepage_override.mstone", "ignore");
user_pref("browser.aboutwelcome.enabled", false);
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("datareporting.policy.dataSubmissionEnabled", false);
user_pref("termsofuse.bypassNotification", true);
'@
  $firefox = "$env:ProgramFiles\Mozilla Firefox\firefox.exe"
  Play 'a video of YouTube in Firefox' $firefox "-profile $env:TEMP\ff -no-remote `"$video`"" 'watch'
  Play 'a song of YouTube Music in Firefox' $firefox "-profile $env:TEMP\ff -no-remote `"$song`"" 'dance'
  choco install vlc mpv -y --no-progress 2>&1 | Select-String 'installed \d|fail' | Select-Object -Last 2
  $vlc = "$env:ProgramFiles\VideoLAN\VLC\vlc.exe"; $first = '--no-qt-privacy-ask --no-qt-updates-notif --loop'
  Play 'a song in VLC' $vlc "$first `"$props\beat.wav`"" 'dance' { Start-Sleep 6; Tempo }
  Play 'a film in VLC' $vlc "$first `"$props\film.mp4`"" 'watch'
  $mpv = (Get-ChildItem 'C:\ProgramData\chocolatey\lib' -Recurse -Filter mpv.exe -ErrorAction SilentlyContinue | Select-Object -First 1).FullName
  if ($mpv) {
    Play 'a song in mpv' $mpv "--loop `"$props\beat.wav`"" 'dance'
    Play 'a film in mpv' $mpv "--loop `"$props\film.mp4`"" 'watch'
  } else { Say $false 'there is an mpv to try' '' }
  Stop-Process $web
}

# -- Claude Code --------------------------------------------------------------------------------------

function Work($label, $program, $words, $isAsking) {
  Settle; Mark; Launch $program $words $work
  Expect "$label, it works along" 'agent working' 20; Start-Sleep 4; Shot "claude-$($label -replace '\W', '-')"
  $did = Did; Say ($did -and $did -notmatch '^(stand ?)*$') "$label, it is busy" $did
  if ($isAsking) { Expect "$label, it holds up a sign when it needs you" 'doing sign' 30; Shot 'claude-sign' }
  else { Expect "$label, it cheers at the end" 'doing cheer' 30; Shot "claude-cheer-$($label -replace '\W', '-')" }
  Mark; taskkill /PID $script:id /T /F | Out-Null; Get-Process claude -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 5
  if ($isAsking) { Say (Await 'agent idle' 5) "$label, closed without an answer it lowers it" (Did) }
}
if (Wants 'claude') {
  '== Claude Code'
  # The real one, talking to a pretend API: see props\api.py.
  powershell -NoProfile -Command "Invoke-RestMethod https://claude.ai/install.ps1 | Invoke-Expression" | Select-String 'Version|complete|rror'
  $env:Path = "$env:USERPROFILE\.local\bin;$env:Path"; claude --version
  $work = 'C:\work'; New-Item -ItemType Directory -Force $work, "$env:USERPROFILE\.claude" | Out-Null
  $key = 'pretend-' + ('x' * 80); $trusted = @{ hasTrustDialogAccepted = $true; hasCompletedProjectOnboarding = $true }
  @{ hasCompletedOnboarding = $true; theme = 'dark'; customApiKeyResponses = @{ approved = @($key.Substring($key.Length - 20)); rejected = @() }
     projects = @{ $work = $trusted; 'C:/work' = $trusted } } | ConvertTo-Json -Depth 6 | Set-Content "$env:USERPROFILE\.claude.json" -Encoding ascii
  $env:ANTHROPIC_API_KEY = $key; $env:ANTHROPIC_BASE_URL = 'http://127.0.0.1:8099'
  $env:CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC = '1'; $env:DISABLE_AUTOUPDATER = '1'
  $api = Start-Process python "`"$here\props\api.py`" 8099 14" -PassThru -WindowStyle Hidden
  $cmd = "$env:SystemRoot\System32\cmd.exe"
  Work 'cmd' $cmd '/k claude "hola"'
  Work 'PowerShell' "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" '-NoExit -Command claude hola'
  Work 'a permission' $cmd '/k claude --permission-mode default "pide permiso"' $true
  Stop-Process $api
}

# -- The end ------------------------------------------------------------------------------------------

'== the end'
Say ($null -ne (Get-Process desk-buddy -ErrorAction SilentlyContinue)) 'it is still alive' ''
Weigh 'after all that'; Order 'quit'; Start-Sleep 2; Say (-not (Get-Process desk-buddy -ErrorAction SilentlyContinue)) 'it leaves when told' ''
'      what went wrong, according to itself:'; Get-Content $log -Encoding UTF8 | Where-Object { $_ -notmatch '^\d+\.\d+ ' }
Copy-Item $log "$shots\log.txt"
"$($script:failed.Count) failed"; $script:failed | ForEach-Object { "      $_" }; exit [int]($script:failed.Count -gt 0)
