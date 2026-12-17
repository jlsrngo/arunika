param()

$code = @'
using System;
using System.Runtime.InteropServices;

public class ShellRefresh {
    [DllImport("shell32.dll", SetLastError = true)]
    public static extern void SHChangeNotify(int wEventId, int uFlags, IntPtr dwItem1, IntPtr dwItem2);
}
'@

Add-Type -TypeDefinition $code -ErrorAction SilentlyContinue
[ShellRefresh]::SHChangeNotify(0x08000000, 0x0000, [IntPtr]::Zero, [IntPtr]::Zero)

$now = Get-Date
Get-Item "E:\JS\Arunika\dist-portable\*.exe" | ForEach-Object {
    try { $_.LastWriteTime = $now } catch {}
}

Start-Process -FilePath "ie4uinit.exe" -ArgumentList "-show" -Wait -ErrorAction SilentlyContinue

Write-Host "[refresh-icon] Windows Shell notification sent and timestamps updated!"
