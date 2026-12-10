# Position only the top-level window owned by the process launched for this run.
Add-Type -AssemblyName System.Windows.Forms
if (-not ('CaptureWindowPlacement' -as [type])) {
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class CaptureWindowPlacement {
    delegate bool EnumCallback(IntPtr hwnd,IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumCallback callback,IntPtr data);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd,System.Text.StringBuilder text,int count);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd,out uint pid);
    public static IntPtr FindEditor(string workspace) {
        IntPtr found=IntPtr.Zero;
        IntPtr onlyCodeWindow=IntPtr.Zero;
        int codeWindows=0;
        EnumWindows(delegate(IntPtr h,IntPtr data) {
            if (!IsWindowVisible(h)) return true;
            var title=new System.Text.StringBuilder(1024);
            GetWindowText(h,title,title.Capacity);
            string value=title.ToString();
            if (value.IndexOf("Visual Studio Code",StringComparison.OrdinalIgnoreCase)<0) return true;
            uint pid; GetWindowThreadProcessId(h,out pid);
            try {
                using(var p=System.Diagnostics.Process.GetProcessById((int)pid)) {
                    if (!p.ProcessName.StartsWith("Code",StringComparison.OrdinalIgnoreCase)) return true;
                }
            } catch(ArgumentException) { return true; }
            onlyCodeWindow=h;
            codeWindows++;
            if (value.IndexOf(workspace,StringComparison.OrdinalIgnoreCase)<0) return true;
            found=h; return false;
        },IntPtr.Zero);
        if (found==IntPtr.Zero && codeWindows==1) return onlyCodeWindow;
        return found;
    }
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hwnd,IntPtr after,int x,int y,int w,int h,uint flags);
    [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr hwnd,int cmd);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd,uint msg,IntPtr key,IntPtr state);
}
'@
}
function Set-CaptureWindowPlacement($Process,[switch]$Minimize,[switch]$PassThru,[int]$WaitSeconds=15) {
    $deadline=[DateTime]::UtcNow.AddSeconds($WaitSeconds)
    do {
        $Process.Refresh()
        $handle=$Process.MainWindowHandle
        if ($handle -ne [IntPtr]::Zero -or $Process.HasExited -or $WaitSeconds -eq 0) { break }
        Start-Sleep -Milliseconds 100
    } while ([DateTime]::UtcNow -lt $deadline)
    if ($handle -eq [IntPtr]::Zero) { return }
    $workspace=Split-Path (Split-Path $PSScriptRoot -Parent) -Leaf
    $editor=[CaptureWindowPlacement]::FindEditor($workspace)
    if ($editor -ne [IntPtr]::Zero) {
        $screen=[Windows.Forms.Screen]::FromHandle($editor)
    } else {
        $screen=[Windows.Forms.Screen]::PrimaryScreen
    }
    # HWND_BOTTOM, NOSIZE, NOACTIVATE. Preserve viewport size and user focus.
    $ok=[CaptureWindowPlacement]::SetWindowPos($handle,[IntPtr]1,$screen.WorkingArea.Left,$screen.WorkingArea.Top,0,0,0x11)
    if (-not $ok) { throw 'Could not position the capture window.' }
    if ($Minimize) { $null=[CaptureWindowPlacement]::ShowWindowAsync($handle,7) }
    if ($PassThru) {
        [pscustomobject]@{
            requested=$screen.DeviceName
            actual=[Windows.Forms.Screen]::FromHandle($handle).DeviceName
            vscode_found=$editor -ne [IntPtr]::Zero
        }
    }
}
