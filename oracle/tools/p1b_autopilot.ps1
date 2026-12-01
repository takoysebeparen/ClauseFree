<#
.SYNOPSIS
  Autopilot for oracle scenario P1b (milestone M4.5): types the yearly console commands into the running game so the
  long run needs nobody at the computer. Windows PowerShell 5.1 or later.

.DESCRIPTION
  Black box only: the script presses keys in the game window, exactly as a person would, and reads files the game
  writes (autosave timestamps, logs/timer_dump_*.txt, logs/profiler.log, logs/gametimer_*.tsv). Nothing is injected
  into the game process.

  The in-game month is counted from rewrites of the monthly autosave (settings.txt: autosave="MONTHLY"); the run must
  start on 1 January 1936. Every timer_dump the script asks for has the in-game date on each row, so after each one the
  count is checked against the game's own date and corrected if needed.

  Plan (real run):
    1 February 1936          profile            (stops the profiler the person started, writes logs/profiler.log)
    every 1 January after    gamespeed 0, timer_dump, timer_restart, profile, gamespeed 5
                             (yearly timing file without a gap; profiler on for January)
    the 1 February after     profile            (profiler off, file written)
    1 January of -EndYear    gamespeed 0, timer_dump, gamestate_timer off, then no more keys
  With -Test the four kinds of step run on four consecutive autosaves (four in-game months, a few minutes).

  Safety rules:
    - Keys are sent only while the foreground window belongs to the game process. If the game is not in front, the
      script brings its largest visible window forward (for about a minute); if that fails, the step is tried again
      on the next autosave (a late January step leaves the profiler off).
    - After each step the expected file must appear (timer_dump_*.txt, profiler.log, gametimer_*.tsv). If it does
      not, the script stops pressing keys for the rest of the run (it keeps logging), so it never keeps typing into a
      game whose console did not open.
    - While it runs it asks Windows not to sleep or turn off the display (SetThreadExecutionState).

  Output: <OutDir>\autopilot.log (UTC time, every autosave seen, every step, every check).

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File oracle\tools\p1b_autopilot.ps1 -OutDir profile_P1b
  powershell -ExecutionPolicy Bypass -File oracle\tools\p1b_autopilot.ps1 -OutDir profile_P1b_test -Test
#>
param(
    [string]$ProcessName = "hoi4",
    [int]$ProcessId = 0,
    [string]$OutDir = "profile_P1b",
    [int]$EndYear = 1946,
    [switch]$Test,
    [string]$SaveDir = (Join-Path ([Environment]::GetFolderPath("MyDocuments")) "Paradox Interactive\Hearts of Iron IV\save games"),
    [string]$LogDir = (Join-Path ([Environment]::GetFolderPath("MyDocuments")) "Paradox Interactive\Hearts of Iron IV\logs"),
    [int]$KeyDelayMs = 40,
    [int]$FileTimeoutSeconds = 90,
    [int]$WaitForProcessSeconds = 1800
)

$ErrorActionPreference = "Stop"
$StartYear = 1936

Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;

public static class CfKeys {
    [StructLayout(LayoutKind.Sequential)]
    public struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Sequential)]
    public struct MOUSEINPUT { public int dx; public int dy; public uint mouseData; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Explicit)]
    public struct InputUnion { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
    [StructLayout(LayoutKind.Sequential)]
    public struct INPUT { public uint type; public InputUnion u; }

    [DllImport("user32.dll", SetLastError = true)]
    static extern uint SendInput(uint n, INPUT[] inputs, int size);
    [DllImport("user32.dll")]
    public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("kernel32.dll")]
    public static extern uint SetThreadExecutionState(uint flags);
    [DllImport("user32.dll")]
    static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")]
    static extern bool BringWindowToTop(IntPtr h);
    [DllImport("user32.dll")]
    static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")]
    static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")]
    static extern bool AttachThreadInput(uint a, uint b, bool attach);
    [DllImport("kernel32.dll")]
    static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")]
    static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")]
    static extern bool GetWindowRect(IntPtr h, out RECT r);
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
    delegate bool EnumProc(IntPtr h, IntPtr p);
    [DllImport("user32.dll")]
    static extern bool EnumWindows(EnumProc cb, IntPtr p);

    // The largest visible top-level window of a process (Process.MainWindowHandle can be zero or another window).
    public static IntPtr FindWindowOf(uint pid) {
        IntPtr best = IntPtr.Zero;
        long bestArea = -1;
        EnumWindows(delegate (IntPtr h, IntPtr p) {
            uint wpid;
            GetWindowThreadProcessId(h, out wpid);
            if (wpid == pid && IsWindowVisible(h)) {
                RECT r;
                if (GetWindowRect(h, out r)) {
                    long area = (long)(r.Right - r.Left) * (long)(r.Bottom - r.Top);
                    if (area > bestArea) { bestArea = area; best = h; }
                }
            }
            return true;
        }, IntPtr.Zero);
        return best;
    }

    // Windows lets a background process take the foreground only in some cases. Joining the input queue of the
    // window that is in front is the usual way to be allowed; a bare Alt press (no other key) is the fallback.
    public static void Activate(IntPtr h, bool withAlt) {
        if (h == IntPtr.Zero) return;
        if (IsIconic(h)) ShowWindow(h, 9);   // SW_RESTORE
        uint dummy;
        uint fgThread = GetWindowThreadProcessId(GetForegroundWindow(), out dummy);
        uint me = GetCurrentThreadId();
        bool attached = fgThread != 0 && fgThread != me && AttachThreadInput(me, fgThread, true);
        if (withAlt) { Send(0x12, 0, 0); Send(0x12, 0, KEYEVENTF_KEYUP); }   // VK_MENU
        BringWindowToTop(h);
        SetForegroundWindow(h);
        if (attached) AttachThreadInput(me, fgThread, false);
    }

    const uint INPUT_KEYBOARD = 1;
    const uint KEYEVENTF_KEYUP = 0x0002;
    const uint KEYEVENTF_UNICODE = 0x0004;
    const uint KEYEVENTF_SCANCODE = 0x0008;

    static bool Send(ushort vk, ushort scan, uint flags) {
        INPUT[] a = new INPUT[1];
        a[0].type = INPUT_KEYBOARD;
        a[0].u.ki.wVk = vk;
        a[0].u.ki.wScan = scan;
        a[0].u.ki.dwFlags = flags;
        return SendInput(1, a, Marshal.SizeOf(typeof(INPUT))) == 1;
    }
    // A physical key by its scan code (layout independent): down, then up.
    public static bool Scan(ushort scan) {
        return Send(0, scan, KEYEVENTF_SCANCODE) && Send(0, scan, KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP);
    }
    // One character as text input (layout independent).
    public static bool Char(char c) {
        return Send(0, (ushort)c, KEYEVENTF_UNICODE) && Send(0, (ushort)c, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
    }
    public static uint ForegroundPid() {
        uint pid;
        GetWindowThreadProcessId(GetForegroundWindow(), out pid);
        return pid;
    }
}
"@

# Scan codes (set 1): the key left of 1 (` / ~ / ё) toggles the console; Enter; Backspace.
$ScanConsole = 0x29
$ScanEnter = 0x1C
$ScanBackspace = 0x0E

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$logPath = Join-Path $OutDir "autopilot.log"

function Write-Log([string]$msg) {
    $line = "$((Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')) $msg"
    Add-Content -Encoding utf8 -Path $logPath -Value $line
    Write-Host $line
}

# ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED: no sleep, display stays on, while this script runs.
[void][CfKeys]::SetThreadExecutionState([uint32]2147483651)

# --- the game process -------------------------------------------------------------------------------------------
$proc = $null
$waited = 0
while ($null -eq $proc) {
    if ($ProcessId -gt 0) {
        $proc = Get-Process -Id $ProcessId -ErrorAction SilentlyContinue
    } else {
        $proc = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Select-Object -First 1
    }
    if ($null -ne $proc) { break }
    if ($waited -ge $WaitForProcessSeconds) { Write-Log "ERROR: process '$ProcessName' not found after $WaitForProcessSeconds s"; exit 1 }
    if ($waited -eq 0) { Write-Host "waiting for process '$ProcessName' ..." }
    Start-Sleep -Seconds 2
    $waited += 2
}
$gamePid = [uint32]$proc.Id
Write-Log "start: pid $gamePid, test=$($Test.IsPresent), end year $EndYear, save dir '$SaveDir', log dir '$LogDir'"

$keysEnabled = $true

function Test-GameInFront { return ([CfKeys]::ForegroundPid() -eq $gamePid) }

function Invoke-BringGameForward {
    # Returns $true when the game's window is in front. Tries for about a minute, so autosaves are not missed for
    # long; a step that could not run is tried again on the next autosave.
    if (Test-GameInFront) { return $true }
    Write-Log "game window is not in front; bringing it forward"
    for ($i = 0; $i -lt 6; $i++) {
        $proc.Refresh()
        if ($proc.HasExited) { return $false }
        $hwnd = [CfKeys]::FindWindowOf($gamePid)
        if ($hwnd -eq [IntPtr]::Zero) { Write-Log "no visible window of the game found (attempt $($i + 1))" }
        [CfKeys]::Activate($hwnd, ($i -ge 1))
        Start-Sleep -Milliseconds 800
        if (Test-GameInFront) { Write-Log "game window is in front again (attempt $($i + 1))"; return $true }
        Start-Sleep -Seconds 9
    }
    return $false
}

function Send-ConsoleCommands([string[]]$commands) {
    # Opens the console, types each command with Enter, closes the console. Returns $true if every key was accepted
    # by Windows and the game stayed in front the whole time.
    if (-not (Invoke-BringGameForward)) { Write-Log "SKIP: game window could not be brought to front"; return $false }
    Start-Sleep -Milliseconds 500
    if (-not (Test-GameInFront)) { return $false }
    if (-not [CfKeys]::Scan($ScanConsole)) { return $false }
    Start-Sleep -Milliseconds 800
    foreach ($cmd in $commands) {
        # Clear anything on the input line (the key that opened the console may have typed a character).
        for ($b = 0; $b -lt 3; $b++) {
            if (-not (Test-GameInFront)) { return $false }
            if (-not [CfKeys]::Scan($ScanBackspace)) { return $false }
            Start-Sleep -Milliseconds $KeyDelayMs
        }
        foreach ($c in $cmd.ToCharArray()) {
            if (-not (Test-GameInFront)) { Write-Log "ABORT: game lost focus while typing '$cmd'"; return $false }
            if (-not [CfKeys]::Char($c)) { return $false }
            Start-Sleep -Milliseconds $KeyDelayMs
        }
        if (-not [CfKeys]::Scan($ScanEnter)) { return $false }
        Write-Log "typed: $cmd"
        Start-Sleep -Milliseconds 700
    }
    if (Test-GameInFront) { [void][CfKeys]::Scan($ScanConsole) }
    Start-Sleep -Milliseconds 300
    return $true
}

# --- files the game writes ---------------------------------------------------------------------------------------
function Get-FileStamp([string]$path) {
    if (Test-Path -LiteralPath $path) { $f = Get-Item -LiteralPath $path; return "$($f.LastWriteTimeUtc.Ticks)/$($f.Length)" }
    return ""
}

function Get-StampsLike([string]$filter) {
    # Name -> "ticks/size" of every file in the log folder matching $filter.
    $set = @{}
    if (Test-Path -LiteralPath $LogDir) {
        foreach ($f in Get-ChildItem -LiteralPath $LogDir -File -Filter $filter) {
            $set[$f.Name] = "$($f.LastWriteTimeUtc.Ticks)/$($f.Length)"
        }
    }
    return $set
}

function Wait-NewFile([string]$filter, $before) {
    # Waits until a file matching $filter is new or rewritten compared with $before (whether the game names each
    # dump anew or reuses a name is not known) and its size stays the same for 3 s. Returns its full path or $null.
    $deadline = (Get-Date).AddSeconds($FileTimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        foreach ($f in Get-ChildItem -LiteralPath $LogDir -File -Filter $filter -ErrorAction SilentlyContinue) {
            $stamp = "$($f.LastWriteTimeUtc.Ticks)/$($f.Length)"
            if ((-not $before.ContainsKey($f.Name)) -or ($before[$f.Name] -ne $stamp)) {
                $len = $f.Length
                Start-Sleep -Seconds 3
                $f.Refresh()
                if ($f.Length -eq $len -and $len -gt 0) { return $f.FullName }
            }
        }
        Start-Sleep -Seconds 2
    }
    return $null
}

function Wait-Rewritten([string]$path, [string]$stampBefore) {
    $deadline = (Get-Date).AddSeconds($FileTimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        $s1 = Get-FileStamp $path
        if ($s1 -ne "" -and $s1 -ne $stampBefore) {
            Start-Sleep -Seconds 3
            if ((Get-FileStamp $path) -eq $s1) { return $true }
        }
        Start-Sleep -Seconds 2
    }
    return $false
}

function Get-LastDumpDate([string]$path) {
    # Last row's DATE field, like 1937_01_01_00 (year, month, day, hour), or $null.
    $last = $null
    foreach ($line in [System.IO.File]::ReadLines($path)) {
        if ($line -match '^(\d{4})_(\d{2})_(\d{2})_(\d{2}),') { $last = $Matches }
    }
    if ($null -eq $last) { return $null }
    return @{ Year = [int]$last[1]; Month = [int]$last[2]; Day = [int]$last[3]; Hour = [int]$last[4];
              Text = "$($last[1])-$($last[2])-$($last[3]) $($last[4]):00" }
}

# --- steps --------------------------------------------------------------------------------------------------------
$profilerOn = $true      # the person typed `profile` at the start
$profilerLog = Join-Path $LogDir "profiler.log"

function Stop-Profiler {
    if (-not $script:profilerOn) { Write-Log "profiler already off; nothing to do"; return }
    for ($try = 1; $try -le 2; $try++) {
        $before = Get-FileStamp $profilerLog
        if (-not (Send-ConsoleCommands @("profile"))) { Write-Log "profile stop: keys not sent (try $try)"; return }
        if (Wait-Rewritten $profilerLog $before) {
            $script:profilerOn = $false
            Write-Log "check ok: profiler.log written ($(Get-FileStamp $profilerLog))"
            return
        }
        # No file: either the keys did not reach the console, or the profiler was not running and this started it.
        # A second `profile` ends both cases with the profiler off and a file written.
        Write-Log "check failed: no new profiler.log after try $try"
    }
    Write-Log "STOP KEYS: profiler.log never appeared; no more keys this run"
    $script:keysEnabled = $false
}

$lastDumpFile = $null

function Invoke-DumpCheck([string[]]$commands, [string]$what) {
    # Sends commands that start with timer_dump; returns the date of the dump's last row, or $null.
    # $script:lastDumpFile is the file written, or $null if none appeared (then the commands did not run).
    $script:lastDumpFile = $null
    $before = Get-StampsLike "timer_dump_*.txt"
    if (-not (Send-ConsoleCommands $commands)) { Write-Log "$($what): keys not sent"; return $null }
    $file = Wait-NewFile "timer_dump_*.txt" $before
    $script:lastDumpFile = $file
    if ($null -eq $file) {
        Write-Log "STOP KEYS: no new timer_dump file within $FileTimeoutSeconds s after $what; no more keys this run"
        $script:keysEnabled = $false
        return $null
    }
    $date = Get-LastDumpDate $file
    if ($null -eq $date) { Write-Log "check: $(Split-Path -Leaf $file) has no dated rows"; return $null }
    Write-Log "check ok: $(Split-Path -Leaf $file), last row $($date.Text)"
    return $date
}

function Invoke-YearStep {
    # Paused around dump and restart: on the game (test 2026-12-01) the 2 s between the two commands at speed 5 lost
    # about two in-game days of timer rows (one dump ended 1936-03-05 23:00, the next began 1936-03-08 02:00).
    $withProfile = -not $script:profilerOn
    # A late January step (retried after a skip): no profiler, it would run until next February.
    if (-not $Test -and $script:month -gt 1) { $withProfile = $false }
    $cmds = @("gamespeed 0", "timer_dump", "timer_restart")
    if ($withProfile) { $cmds += "profile" }
    $cmds += "gamespeed 5"
    $date = Invoke-DumpCheck $cmds "year step"
    # The dump file appeared, so the console took the commands, `profile` included.
    if ($null -ne $script:lastDumpFile -and ($cmds -contains "profile")) { $script:profilerOn = $true }
    return $date
}

function Invoke-EndStep {
    $before = Get-StampsLike "gametimer_*.tsv"
    $date = Invoke-DumpCheck @("gamespeed 0", "timer_dump", "gamestate_timer off") "end step"
    # No dump file: either the keys were not sent (tried again on the next autosave) or keys are already stopped.
    if ($null -eq $script:lastDumpFile) { return $date }
    $g = Wait-NewFile "gametimer_*.tsv" $before
    if ($null -ne $g) { Write-Log "check ok: $(Split-Path -Leaf $g) written" } else { Write-Log "check failed: no gametimer_*.tsv" }
    $script:keysEnabled = $false
    Write-Log "END: last step done; no more keys. The game is paused; close it to stop the sampler."
    return $date
}

function Get-MonthIndex($date) { return ($date.Year - $StartYear) * 12 + ($date.Month - 1) }

# --- main loop: watch the autosave ------------------------------------------------------------------------------
function Get-AutosaveStamp {
    $best = ""
    if (Test-Path -LiteralPath $SaveDir) {
        # The game writes autosave_temp.hoi4 first, then autosave.hoi4 (seen 2026-12-01); only the latter counts.
        $f = Get-ChildItem -LiteralPath $SaveDir -File -Filter "autosave*" | Where-Object { $_.Name -notmatch '_temp' } |
            Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
        if ($null -ne $f) { $best = "$($f.Name)/$($f.LastWriteTimeUtc.Ticks)/$($f.Length)" }
    }
    return $best
}

$monthIndex = 0          # months since January 1936 of the current in-game month
$autosaves = 0
$doneYears = @{}         # in-game years whose January step ran
$year = $StartYear
$month = 1

$pendingYear = $null     # a January step that could not run yet (game window not in front); tried on each autosave

function Invoke-Plan {
    # Runs the step due in the counted month ($script:year, $script:month; $script:autosaves in -Test).
    if ($Test) {
        switch ($script:autosaves) {
            1 { Stop-Profiler }
            2 { [void](Invoke-YearStep) }
            3 { Stop-Profiler }
            4 { [void](Invoke-EndStep) }
        }
        return
    }
    if ($script:month -eq 1 -and -not $script:doneYears.ContainsKey($script:year)) { $script:pendingYear = $script:year }
    if ($null -ne $script:pendingYear) {
        $py = $script:pendingYear
        if ($py -ge $EndYear) { $date = Invoke-EndStep } else { $date = Invoke-YearStep }
        if ($null -eq $script:lastDumpFile) {
            if ($script:keysEnabled) { Write-Log "January step for $py not done; trying again on the next autosave" }
            return
        }
        $script:pendingYear = $null
        $script:doneYears[$py] = $true
        if ($null -eq $date -or -not $script:keysEnabled) { return }
        $real = Get-MonthIndex $date
        if ($real -eq $script:monthIndex) { return }
        Write-Log "correction: the game says $($date.Text), the count said $($script:year)-$('{0:D2}' -f $script:month); count set to the game's month"
        $script:monthIndex = $real
        $script:year = $date.Year
        $script:month = $date.Month
        # A dump that came before 1 January of $py (the count ran ahead): the step runs again on the real 1 January
        # (`profile` is typed only while the profiler is off, so it is not toggled twice).
        if ($real -lt ($py - $StartYear) * 12) { $script:doneYears.Remove($py) }
        return
    }
    # February, or later if February's try could not run.
    if ($script:profilerOn -and $script:month -ne 1) { Stop-Profiler }
}

$lastCounted = Get-AutosaveStamp
$prevSeen = $lastCounted
$lastCountTime = (Get-Date).AddMinutes(-1)
Write-Log "waiting for autosaves (each rewrite = start of a new in-game month)"

while ($true) {
    Start-Sleep -Seconds 1
    $proc.Refresh()
    if ($proc.HasExited) { Write-Log "game exited; autopilot ends ($autosaves autosaves seen)"; break }

    try { $now = Get-AutosaveStamp } catch { Write-Log "warning: reading the save folder failed: $($_.Exception.Message)"; continue }
    $stable = ($now -ne "") -and ($now -eq $prevSeen)
    $prevSeen = $now
    # Count a rewrite once: the stamp must have stayed the same over two polls (the write is finished) and at least
    # 8 s must have passed since the last counted one (a slow write can show several intermediate stamps).
    if (-not $stable -or $now -eq $lastCounted -or ((Get-Date) - $lastCountTime).TotalSeconds -lt 8) { continue }
    $lastCounted = $now
    $lastCountTime = Get-Date
    $autosaves += 1
    $monthIndex += 1
    $year = [int]($StartYear + [math]::Floor($monthIndex / 12))
    $month = ($monthIndex % 12) + 1
    Write-Log "autosave #$autosaves -> counted month $year-$('{0:D2}' -f $month) ($now)"
    if (-not $keysEnabled) { continue }

    try {
        Invoke-Plan
    } catch {
        Write-Log "STOP KEYS: unexpected error in a step: $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))"
        $keysEnabled = $false
    }
}
[void][CfKeys]::SetThreadExecutionState([uint32]2147483648)
