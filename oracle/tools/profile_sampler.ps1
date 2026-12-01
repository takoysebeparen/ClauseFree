<#
.SYNOPSIS
  Black-box sampler for milestone M4.5 (profile the original). Windows PowerShell 5.1 or later.

.DESCRIPTION
  Every -IntervalSeconds it reads the operating system's counters for one running process (by default hoi4.exe):
  total CPU time, CPU time of each thread, memory, thread and handle counts. It also watches the save folder and
  records every time a file whose name starts with "autosave" is rewritten. Nothing is injected into the game and
  nothing of the game is read except file timestamps: this is the "process counters" half of M4.5.

  It also keeps copies of the timing files the game writes on console commands (see oracle/README.md, P1):
  logs/profiler.log (rewritten by every `profile` stop), logs/timer_dump_*.txt and logs/gametimer_*.tsv. A file is
  copied once its time and size stayed the same over two samples, so a file still being written is not copied.

  Output, in -OutDir (created if missing):
    samples.csv   one row per sample: seconds since start, CPU seconds used in the interval, cores busy
                  (CPU seconds / wall seconds), share of the busiest thread, memory, threads, handles
    threads.csv   one row per (sample, thread) with non-zero CPU in the interval: thread id, CPU seconds
    autosaves.csv one row per autosave rewrite: seconds since start, file name, size
    game_logs\   copies of the game's timing files, named <seconds since start>_<original name>
    meta.txt      what was measured, on which machine

  Stop with Ctrl+C or by closing the game; the script ends when the process exits.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File oracle\tools\profile_sampler.ps1 -OutDir profile_P1
  (-ProcessId <id> picks one process when several share a name.)

.NOTES
  Windows counts CPU time in steps of about 15.6 ms and reads thread and process times at slightly different moments,
  so a share can come out a little above 1.0. Over minutes these errors average out.
#>
param(
    [string]$ProcessName = "hoi4",
    [int]$ProcessId = 0,
    [double]$IntervalSeconds = 5,
    [string]$OutDir = "profile_out",
    [string]$SaveDir = (Join-Path ([Environment]::GetFolderPath("MyDocuments")) "Paradox Interactive\Hearts of Iron IV\save games"),
    [string]$LogDir = (Join-Path ([Environment]::GetFolderPath("MyDocuments")) "Paradox Interactive\Hearts of Iron IV\logs"),
    [int]$WaitForProcessSeconds = 600
)

$ErrorActionPreference = "Stop"
$inv = [System.Globalization.CultureInfo]::InvariantCulture

function Format-Num([double]$x, [int]$digits = 3) { return $x.ToString("F$digits", $inv) }

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$samplesPath = Join-Path $OutDir "samples.csv"
$threadsPath = Join-Path $OutDir "threads.csv"
$savesPath = Join-Path $OutDir "autosaves.csv"
$copyDir = Join-Path $OutDir "game_logs"
New-Item -ItemType Directory -Force -Path $copyDir | Out-Null

# Wait for the process.
$proc = $null
$waited = 0
while ($null -eq $proc) {
    if ($ProcessId -gt 0) {
        $proc = Get-Process -Id $ProcessId -ErrorAction SilentlyContinue
    } else {
        $proc = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Select-Object -First 1
    }
    if ($null -ne $proc) { break }
    if ($waited -ge $WaitForProcessSeconds) { Write-Error "process '$ProcessName' (id $ProcessId) not found after $WaitForProcessSeconds s"; exit 1 }
    if ($waited -eq 0) { Write-Host "waiting for process '$ProcessName' ..." }
    Start-Sleep -Seconds 2
    $waited += 2
}

$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
$meta = @(
    "process=$($proc.ProcessName)",
    "pid=$($proc.Id)",
    "interval_seconds=$IntervalSeconds",
    "save_dir=$SaveDir",
    "log_dir=$LogDir",
    "started_utc=$((Get-Date).ToUniversalTime().ToString('o'))",
    "cpu=$($cpu.Name.Trim())",
    "physical_cores=$($cpu.NumberOfCores)",
    "logical_processors=$($cpu.NumberOfLogicalProcessors)",
    "ram_gb=$(Format-Num ((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB) 1)"
)
$meta | Set-Content -Encoding utf8 (Join-Path $OutDir "meta.txt")

"t_s,cpu_s,cores_busy,top_thread_share,top_thread_id,working_set_mb,private_mb,threads,handles" | Set-Content -Encoding utf8 $samplesPath
"t_s,thread_id,cpu_s" | Set-Content -Encoding utf8 $threadsPath
"t_s,file,size_bytes" | Set-Content -Encoding utf8 $savesPath

function Get-ThreadTimes($p) {
    $times = @{}
    foreach ($t in $p.Threads) {
        try { $times[[int]$t.Id] = $t.TotalProcessorTime.TotalSeconds } catch { }  # the thread may have exited
    }
    return $times
}

function Get-AutosaveTimes {
    $times = @{}
    if (Test-Path -LiteralPath $SaveDir) {
        foreach ($f in Get-ChildItem -LiteralPath $SaveDir -File -Filter "autosave*") {
            $times[$f.Name] = @($f.LastWriteTimeUtc.Ticks, $f.Length)
        }
    }
    return $times
}

function Get-TimingFiles {
    $files = @{}
    if (Test-Path -LiteralPath $LogDir) {
        foreach ($pattern in @("profiler.log", "timer_dump_*.txt", "gametimer_*.tsv")) {
            foreach ($f in Get-ChildItem -LiteralPath $LogDir -File -Filter $pattern) {
                $files[$f.Name] = "$($f.LastWriteTimeUtc.Ticks)/$($f.Length)"
            }
        }
    }
    return $files
}

# Name -> "ticks/size" already copied (files present at start count as copied: they belong to earlier runs),
# and name -> "ticks/size" seen in the previous sample (to wait until a file stops changing).
$copiedLogs = Get-TimingFiles
$seenLogs = @{} + $copiedLogs

$clock = [System.Diagnostics.Stopwatch]::StartNew()
$proc.Refresh()
$prevT = $clock.Elapsed.TotalSeconds
$prevCpu = $proc.TotalProcessorTime.TotalSeconds
$prevThreads = Get-ThreadTimes $proc
$prevSaves = Get-AutosaveTimes
Write-Host "sampling pid $($proc.Id) every $IntervalSeconds s into $OutDir (Ctrl+C to stop)"

while ($true) {
    Start-Sleep -Milliseconds ([int]($IntervalSeconds * 1000))
    try { $proc.Refresh() } catch { break }
    if ($proc.HasExited) { break }

    $t = $clock.Elapsed.TotalSeconds
    $dt = $t - $prevT
    $cpuNow = $proc.TotalProcessorTime.TotalSeconds
    $dCpu = $cpuNow - $prevCpu
    $threadsNow = Get-ThreadTimes $proc

    $rows = New-Object System.Collections.Generic.List[string]
    $topId = 0
    $topCpu = 0.0
    foreach ($id in ($threadsNow.Keys | Sort-Object)) {
        $before = 0.0
        if ($prevThreads.ContainsKey($id)) { $before = $prevThreads[$id] }
        $d = $threadsNow[$id] - $before
        if ($d -gt 0) {
            $rows.Add("$(Format-Num $t 1),$id,$(Format-Num $d)")
            if ($d -gt $topCpu) { $topCpu = $d; $topId = $id }
        }
    }
    if ($rows.Count -gt 0) { Add-Content -Encoding utf8 -Path $threadsPath -Value $rows }

    $share = 0.0
    if ($dCpu -gt 0) { $share = $topCpu / $dCpu }
    $line = @(
        (Format-Num $t 1), (Format-Num $dCpu), (Format-Num ($dCpu / $dt)), (Format-Num $share), $topId,
        (Format-Num ($proc.WorkingSet64 / 1MB) 1), (Format-Num ($proc.PrivateMemorySize64 / 1MB) 1),
        $proc.Threads.Count, $proc.HandleCount
    ) -join ","
    Add-Content -Encoding utf8 -Path $samplesPath -Value $line

    $savesNow = Get-AutosaveTimes
    foreach ($name in ($savesNow.Keys | Sort-Object)) {
        $changed = (-not $prevSaves.ContainsKey($name)) -or ($prevSaves[$name][0] -ne $savesNow[$name][0])
        if ($changed) {
            Add-Content -Encoding utf8 -Path $savesPath -Value "$(Format-Num $t 1),$name,$($savesNow[$name][1])"
            Write-Host "$(Format-Num $t 0) s: $name rewritten"
        }
    }

    $logsNow = Get-TimingFiles
    foreach ($name in ($logsNow.Keys | Sort-Object)) {
        $stamp = $logsNow[$name]
        $stable = $seenLogs.ContainsKey($name) -and ($seenLogs[$name] -eq $stamp)
        $new = (-not $copiedLogs.ContainsKey($name)) -or ($copiedLogs[$name] -ne $stamp)
        if ($stable -and $new) {
            $target = Join-Path $copyDir "$(Format-Num $t 0)_$name"
            try {
                Copy-Item -LiteralPath (Join-Path $LogDir $name) -Destination $target
                $copiedLogs[$name] = $stamp
                Write-Host "$(Format-Num $t 0) s: copied $name"
            } catch {
                Write-Host "$(Format-Num $t 0) s: $name busy, will retry"
            }
        }
    }
    $seenLogs = $logsNow

    $prevT = $t
    $prevCpu = $cpuNow
    $prevThreads = $threadsNow
    $prevSaves = $savesNow
}
Write-Host "process exited; data in $OutDir"
