# Abre o app instalado de verdade, usa a bandeja e a janela e guarda fotos da
# tela. Roda no GitHub, em uma máquina Windows descartável.
param([string]$Exe, [string]$Out)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Out | Out-Null
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class U {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w, int c);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr w);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
'@
[U]::SetProcessDPIAware() | Out-Null
$log = "$env:LOCALAPPDATA\pomodoro\registro.log"
$socket = "$env:LOCALAPPDATA\pomodoro.sock"
$failures = @()
function Check($name, $ok) {
    Write-Host ("{0} {1}" -f $(if ($ok) { 'ok    ' } else { 'FALHOU' }), $name)
    if (-not $ok) { $script:failures += $name }
}
function Photo($name) {
    $area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = New-Object System.Drawing.Bitmap $area.Width, $area.Height
    $g = [System.Drawing.Graphics]::FromImage($image)
    $g.CopyFromScreen($area.Location, [System.Drawing.Point]::Empty, $area.Size)
    $image.Save("$Out\$name.png"); $g.Dispose(); $image.Dispose()
}
function Send($requests) {
    foreach ($r in $requests) {
        $s = [System.Net.Sockets.Socket]::new('Unix', 'Stream', 'Unspecified')
        $s.Connect([System.Net.Sockets.UnixDomainSocketEndPoint]::new($socket))
        [void]$s.Send([Text.Encoding]::UTF8.GetBytes((ConvertTo-Json $r -Compress -Depth 5) + "`n"))
        Start-Sleep -Milliseconds 400; $s.Dispose()
    }
}
function Tray($message) {
    [void][U]::PostMessage((TrayWindow), 0x8001, [IntPtr]::Zero, [IntPtr]$message)
}
# Em PowerShell, $null viraria um texto vazio.
function Window { [U]::FindWindow([NullString]::Value, 'Pomodoro') }
function TrayWindow { [U]::FindWindow('PomodoroTray', [NullString]::Value) }
function Windows { @(Get-CimInstance Win32_Process -Filter "Name='pomodoro.exe'" | Where-Object CommandLine -match '--janela').Count }

$version = (& $Exe --version | Out-String)
Check "--version: $($version.Trim())" ($version -match 'pomodoro \d')
Start-Process $Exe '--bandeja'; Start-Sleep 3
Check 'bandeja aberta' ((TrayWindow) -ne [IntPtr]::Zero)
$day = @('dom', 'seg', 'ter', 'qua', 'qui', 'sex', 'sáb')[[int](Get-Date).DayOfWeek]
$soon = (Get-Date).AddMinutes(2)
Send @(
    @{ AddSubject = 'Violão' }, @{ AddSubject = 'Canto' }, @{ AddGroup = 'Música' },
    @{ SetGroup = @('Violão', 'Música') }, @{ SetGroup = @('Canto', 'Música') },
    @{ SetNote = @('Violão', 'Escala de dó maior') },
    @{ AddSlots = @(@{ dia = $day; inicio = $soon.ToString('HH:mm'); minutos = 30; materia = 'Violão' }) }
)
$config = Get-Content -Raw -Encoding utf8 "$env:APPDATA\pomodoro\config.toml"
Check 'grupos gravados' ($config -match 'nome = "Música"\s+materias = \["Violão", "Canto"\]')
Check 'descrição gravada' ($config -match 'texto = "Escala de dó maior"')
Check 'horário gravado' ($config -match 'materia = "Violão"')

# Direto, para ver o código de saída se a janela cair.
$p = Start-Process $Exe '--janela timer' -PassThru; Start-Sleep 4
if ($p.HasExited) { Write-Host ('janela saiu com {0:x8}' -f $p.ExitCode) } else { Write-Host 'janela aberta' }
Photo '0-janela'
Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = 'Application Error' } -MaxEvents 2 -ErrorAction SilentlyContinue | ForEach-Object Message
[void][U]::PostMessage((Window), 0x10, [IntPtr]::Zero, [IntPtr]::Zero); Start-Sleep 2

Tray 0x400; Start-Sleep 5   # clique esquerdo
Check 'clique na bandeja abre a janela' ((Window) -ne [IntPtr]::Zero)
Photo '1-timer'
[void][U]::ShowWindow((Window), 6); Start-Sleep 1
Check 'janela minimizada' ([U]::IsIconic((Window)))
Tray 0x400; Start-Sleep 2
Check 'clique traz a janela de volta' (-not [U]::IsIconic((Window)))
Check 'uma janela só' ((Windows) -eq 1)
Start-Process $Exe; Start-Sleep 3
Check 'abrir de novo não duplica' ((Windows) -eq 1)

[void][U]::SetCursorPos(900, 500)
Tray 0x7b; Start-Sleep 2; Photo '2-menu'   # clique direito
[System.Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep 1

$wait = [int]($soon.AddSeconds(-$soon.Second) - (Get-Date)).TotalSeconds + 4
if ($wait -gt 0) { Start-Sleep $wait }
Photo '3-aviso'
Tray 0x208; Start-Sleep 3; Photo '4-foco'   # clique do meio
[void][U]::PostMessage((Window), 0x10, [IntPtr]::Zero, [IntPtr]::Zero); Start-Sleep 2
$i = 5
foreach ($tab in 'agenda', 'estatisticas', 'conquistas', 'ajustes') {
    $p = Start-Process $Exe "--janela $tab" -PassThru; Start-Sleep 3; Photo "$i-$tab"; $i++
    [void][U]::PostMessage((Window), 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
    Check "aba $tab fecha sem erro" ($p.WaitForExit(5000) -and $p.ExitCode -eq 0)
}
[void][U]::PostMessage((TrayWindow), 0x10, [IntPtr]::Zero, [IntPtr]::Zero); Start-Sleep 3
Check 'sai quando pedem' (-not (Get-Process pomodoro -ErrorAction SilentlyContinue))
Copy-Item $log "$Out\registro.log"
Get-Content -Encoding utf8 $log
# A máquina de teste não tem placa de som.
$bad = Select-String -Path $log -Pattern '\] (ERRO|ERROR|AVISO|WARN) ' | Where-Object Line -notmatch 'play the sound|tocar o som'
Check 'registro sem erros' (-not $bad)
if ($failures) { throw "Falharam: $($failures -join ', ')" }
