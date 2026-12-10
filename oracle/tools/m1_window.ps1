# Drives the original game's window for oracle scenario M1 (reference screenshots of the map), one action per call.
#
#   powershell -ExecutionPolicy Bypass -File oracle\tools\m1_window.ps1 <action> [arguments]
#
# Actions (coordinates are inside the game window's client area, in physical pixels):
#   info                      print the client area's position and size
#   shot <file.png>           save the client area as PNG (copied from the screen: windows on top show up)
#   wshot <file.png>          save the client area as PNG from the window itself (PrintWindow), even when covered
#   sshot <file.png> [width]  wshot scaled down to <width> pixels wide (default 960)
#   crop <file.png> x y w h   wshot of one part of the client area at full size
#   click <x> <y>             left click
#   rclick <x> <y>            right click (on open sea it clears the province selection; on land it opens diplomacy)
#   move <x> <y>              move the mouse there
#   wheel <steps> [<x> <y>]   mouse wheel steps (positive = towards the screen / zoom in), one notch at a time
#   hold <scan> <ms>          hold a key (scan code, e.g. 0x1E = A, 0x20 = D) for <ms> milliseconds
#   press <scan>              press and release a key
#   console "<cmd>" ...       open the console, type each command with Enter, close the console
#
# The game must be running; its window is brought to the front first. Only input to the game's own window is sent:
# every key and click is preceded by a check that the game is in front, and the call stops if it is not.

param(
    [Parameter(Mandatory = $true, Position = 0)][string]$Action,
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$Rest
)

$ErrorActionPreference = "Stop"

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class CfWin {
    [StructLayout(LayoutKind.Sequential)]
    public struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Sequential)]
    public struct MOUSEINPUT { public int dx; public int dy; public uint mouseData; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Explicit)]
    public struct InputUnion { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
    [StructLayout(LayoutKind.Sequential)]
    public struct INPUT { public uint type; public InputUnion u; }
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
    [StructLayout(LayoutKind.Sequential)]
    public struct POINT { public int X; public int Y; }

    [DllImport("user32.dll")] static extern uint SendInput(uint n, INPUT[] inputs, int size);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] static extern bool BringWindowToTop(IntPtr h);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a, uint b, bool attach);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref POINT p);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    delegate bool EnumProc(IntPtr h, IntPtr p);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr p);

    public static IntPtr FindWindowOf(uint pid) {
        IntPtr best = IntPtr.Zero; long bestArea = -1;
        EnumWindows(delegate (IntPtr h, IntPtr p) {
            uint wpid; GetWindowThreadProcessId(h, out wpid);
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

    public static void Activate(IntPtr h, bool withAlt) {
        if (h == IntPtr.Zero) return;
        if (IsIconic(h)) ShowWindow(h, 9);
        uint dummy;
        uint fg = GetWindowThreadProcessId(GetForegroundWindow(), out dummy);
        uint me = GetCurrentThreadId();
        bool attached = fg != 0 && fg != me && AttachThreadInput(me, fg, true);
        if (withAlt) { Key(0x12, 0, 0); Key(0x12, 0, 2); }
        BringWindowToTop(h); SetForegroundWindow(h);
        if (attached) AttachThreadInput(me, fg, false);
    }

    public static uint ForegroundPid() { uint pid; GetWindowThreadProcessId(GetForegroundWindow(), out pid); return pid; }

    // Client area in screen coordinates: left, top, width, height.
    public static int[] Client(IntPtr h) {
        RECT r; GetClientRect(h, out r);
        POINT p = new POINT(); ClientToScreen(h, ref p);
        return new int[] { p.X, p.Y, r.Right - r.Left, r.Bottom - r.Top };
    }

    public static void Shot(IntPtr h, string path) {
        int[] c = Client(h);
        using (Bitmap bmp = new Bitmap(c[2], c[3], PixelFormat.Format24bppRgb)) {
            using (Graphics g = Graphics.FromImage(bmp)) { g.CopyFromScreen(c[0], c[1], 0, 0, new Size(c[2], c[3])); }
            bmp.Save(path, ImageFormat.Png);
        }
    }

    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);

    // The window's own content (PW_RENDERFULLCONTENT), unaffected by other windows lying on top of it.
    // Cropped to the client area.
    public static bool WindowShot(IntPtr h, string path) {
        RECT w; GetWindowRect(h, out w);
        int[] c = Client(h);
        int ww = w.Right - w.Left, wh = w.Bottom - w.Top;
        using (Bitmap full = new Bitmap(ww, wh, PixelFormat.Format32bppArgb)) {
            bool ok;
            using (Graphics g = Graphics.FromImage(full)) {
                IntPtr dc = g.GetHdc();
                ok = PrintWindow(h, dc, 2);
                g.ReleaseHdc(dc);
            }
            if (!ok) return false;
            Rectangle crop = new Rectangle(c[0] - w.Left, c[1] - w.Top, c[2], c[3]);
            using (Bitmap client = full.Clone(crop, PixelFormat.Format24bppRgb)) { client.Save(path, ImageFormat.Png); }
        }
        return true;
    }

    static bool Key(ushort vk, ushort scan, uint flags) {
        INPUT[] a = new INPUT[1]; a[0].type = 1;
        a[0].u.ki.wVk = vk; a[0].u.ki.wScan = scan; a[0].u.ki.dwFlags = flags;
        return SendInput(1, a, Marshal.SizeOf(typeof(INPUT))) == 1;
    }
    public static bool ScanDown(ushort scan) { return Key(0, scan, 0x8); }
    public static bool ScanUp(ushort scan) { return Key(0, scan, 0x8 | 0x2); }
    public static bool Char(char ch) { return Key(0, (ushort)ch, 0x4) && Key(0, (ushort)ch, 0x4 | 0x2); }

    static bool Mouse(uint flags, uint data) {
        INPUT[] a = new INPUT[1]; a[0].type = 0;
        a[0].u.mi.dwFlags = flags; a[0].u.mi.mouseData = data;
        return SendInput(1, a, Marshal.SizeOf(typeof(INPUT))) == 1;
    }
    public static void MoveTo(IntPtr h, int x, int y) { int[] c = Client(h); SetCursorPos(c[0] + x, c[1] + y); }
    public static bool LeftClick() { return Mouse(0x2, 0) && Mouse(0x4, 0); }
    public static bool RightClick() { return Mouse(0x8, 0) && Mouse(0x10, 0); }
    public static bool WheelNotch(bool towards) { return Mouse(0x800, unchecked((uint)(towards ? 120 : -120))); }
}
"@

[void][CfWin]::SetProcessDPIAware()

$proc = Get-Process -Name hoi4 -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $proc) { Write-Error "hoi4 is not running"; exit 3 }
$gamePid = [uint32]$proc.Id

function Get-GameWindow {
    $h = [CfWin]::FindWindowOf($gamePid)
    if ($h -eq [IntPtr]::Zero) { Write-Error "no visible window of hoi4"; exit 3 }
    return $h
}

function Assert-Front([IntPtr]$h) {
    for ($i = 0; $i -lt 5; $i++) {
        if ([CfWin]::ForegroundPid() -eq $gamePid) { return }
        [CfWin]::Activate($h, ($i -ge 1))
        Start-Sleep -Milliseconds 500
    }
    if ([CfWin]::ForegroundPid() -ne $gamePid) { Write-Error "the game window could not be brought to the front"; exit 4 }
}

function Get-Int([string]$s) {
    if ($s -match '^0x[0-9a-fA-F]+$') { return [Convert]::ToInt32($s.Substring(2), 16) }
    return [int]$s
}

$h = Get-GameWindow
switch ($Action) {
    "info" {
        $c = [CfWin]::Client($h)
        Write-Output "client left=$($c[0]) top=$($c[1]) width=$($c[2]) height=$($c[3]) front=$([CfWin]::ForegroundPid() -eq $gamePid)"
    }
    "shot" {
        Assert-Front $h
        Start-Sleep -Milliseconds 300
        $path = [System.IO.Path]::GetFullPath($Rest[0])
        [CfWin]::Shot($h, $path)
        Write-Output "saved $path"
    }
    "wshot" {
        $path = [System.IO.Path]::GetFullPath($Rest[0])
        if (-not [CfWin]::WindowShot($h, $path)) { Write-Error "PrintWindow failed"; exit 6 }
        Write-Output "saved $path"
    }
    "sshot" {
        # wshot scaled down to <width> pixels (default 960), for reading by eye at lower cost.
        $path = [System.IO.Path]::GetFullPath($Rest[0])
        $width = if ($Rest.Count -ge 2) { Get-Int $Rest[1] } else { 960 }
        $full = "$path.full.png"
        if (-not [CfWin]::WindowShot($h, $full)) { Write-Error "PrintWindow failed"; exit 6 }
        $img = [System.Drawing.Image]::FromFile($full)
        $height = [int]($img.Height * $width / $img.Width)
        $bmp = New-Object System.Drawing.Bitmap $width, $height
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.DrawImage($img, 0, 0, $width, $height)
        $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
        $g.Dispose(); $bmp.Dispose(); $img.Dispose()
        Remove-Item $full
        Write-Output "saved $path"
    }
    "crop" {
        # Part of the window at full size: crop <file.png> <x> <y> <width> <height>.
        $path = [System.IO.Path]::GetFullPath($Rest[0])
        $full = "$path.full.png"
        if (-not [CfWin]::WindowShot($h, $full)) { Write-Error "PrintWindow failed"; exit 6 }
        $img = New-Object System.Drawing.Bitmap $full
        $rect = New-Object System.Drawing.Rectangle (Get-Int $Rest[1]), (Get-Int $Rest[2]), (Get-Int $Rest[3]), (Get-Int $Rest[4])
        $part = $img.Clone($rect, [System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
        $part.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
        $part.Dispose(); $img.Dispose()
        Remove-Item $full
        Write-Output "saved $path"
    }
    "move" {
        Assert-Front $h
        [CfWin]::MoveTo($h, (Get-Int $Rest[0]), (Get-Int $Rest[1]))
    }
    "click" {
        Assert-Front $h
        [CfWin]::MoveTo($h, (Get-Int $Rest[0]), (Get-Int $Rest[1]))
        Start-Sleep -Milliseconds 150
        if (-not [CfWin]::LeftClick()) { Write-Error "click was not accepted"; exit 5 }
    }
    "rclick" {
        Assert-Front $h
        [CfWin]::MoveTo($h, (Get-Int $Rest[0]), (Get-Int $Rest[1]))
        Start-Sleep -Milliseconds 150
        if (-not [CfWin]::RightClick()) { Write-Error "right click was not accepted"; exit 5 }
    }
    "wheel" {
        Assert-Front $h
        $steps = Get-Int $Rest[0]
        if ($Rest.Count -ge 3) { [CfWin]::MoveTo($h, (Get-Int $Rest[1]), (Get-Int $Rest[2])) }
        Start-Sleep -Milliseconds 150
        for ($i = 0; $i -lt [Math]::Abs($steps); $i++) {
            if ([CfWin]::ForegroundPid() -ne $gamePid) { Write-Error "game lost focus after $i wheel steps"; exit 4 }
            [void][CfWin]::WheelNotch($steps -gt 0)
            Start-Sleep -Milliseconds 250
        }
        Write-Output "wheel $steps"
    }
    "hold" {
        Assert-Front $h
        $scan = [uint16](Get-Int $Rest[0])
        [void][CfWin]::ScanDown($scan)
        Start-Sleep -Milliseconds (Get-Int $Rest[1])
        [void][CfWin]::ScanUp($scan)
    }
    "press" {
        Assert-Front $h
        $scan = [uint16](Get-Int $Rest[0])
        [void][CfWin]::ScanDown($scan); Start-Sleep -Milliseconds 60; [void][CfWin]::ScanUp($scan)
    }
    "console" {
        Assert-Front $h
        # The key left of 1 (scan 0x29) toggles the console.
        [void][CfWin]::ScanDown(0x29); Start-Sleep -Milliseconds 60; [void][CfWin]::ScanUp(0x29)
        Start-Sleep -Milliseconds 800
        foreach ($cmd in $Rest) {
            for ($b = 0; $b -lt 3; $b++) { [void][CfWin]::ScanDown(0x0E); [void][CfWin]::ScanUp(0x0E); Start-Sleep -Milliseconds 40 }
            foreach ($ch in $cmd.ToCharArray()) {
                if ([CfWin]::ForegroundPid() -ne $gamePid) { Write-Error "game lost focus while typing"; exit 4 }
                [void][CfWin]::Char($ch); Start-Sleep -Milliseconds 30
            }
            [void][CfWin]::ScanDown(0x1C); [void][CfWin]::ScanUp(0x1C)
            Write-Output "typed: $cmd"
            Start-Sleep -Milliseconds 700
        }
        [void][CfWin]::ScanDown(0x29); Start-Sleep -Milliseconds 60; [void][CfWin]::ScanUp(0x29)
    }
    default { Write-Error "unknown action $Action"; exit 2 }
}
