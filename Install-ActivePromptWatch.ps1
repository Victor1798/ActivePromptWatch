$ErrorActionPreference = 'Stop'

$projectRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
$executable = Join-Path $projectRoot 'target\release\activepromptwatch.exe'
$moduleSource = Join-Path $projectRoot 'powershell\ActivePromptWatch.psm1'

if (-not (Test-Path -LiteralPath $executable -PathType Leaf)) {
    throw 'No encuentro target\release\activepromptwatch.exe. Ejecuta primero: cargo build --release'
}
if (-not (Test-Path -LiteralPath $moduleSource -PathType Leaf)) {
    throw 'No encuentro powershell\ActivePromptWatch.psm1 en la carpeta del proyecto.'
}

$profilePath = $PROFILE.CurrentUserAllHosts
$profileDirectory = Split-Path -Parent $profilePath
$moduleBase = Join-Path $profileDirectory 'Modules'

$moduleDirectory = Join-Path $moduleBase 'ActivePromptWatch'
New-Item -ItemType Directory -Path $moduleDirectory -Force | Out-Null
Copy-Item -LiteralPath $moduleSource -Destination (Join-Path $moduleDirectory 'ActivePromptWatch.psm1') -Force
Copy-Item -LiteralPath $executable -Destination (Join-Path $moduleDirectory 'activepromptwatch.exe') -Force

New-Item -ItemType Directory -Path $profileDirectory -Force | Out-Null

$startMarker = '# >>> ActivePromptWatch >>>'
$endMarker = '# <<< ActivePromptWatch <<<'
$profileText = if (Test-Path -LiteralPath $profilePath) {
    Get-Content -LiteralPath $profilePath -Raw
}
else {
    ''
}

if (-not $profileText.Contains($startMarker)) {
    if (Test-Path -LiteralPath $profilePath) {
        $backupPath = "$profilePath.activepromptwatch-backup-$(Get-Date -Format 'yyyyMMdd-HHmmss')"
        Copy-Item -LiteralPath $profilePath -Destination $backupPath
        Write-Output "Copia de seguridad del perfil: $backupPath"
    }

    $moduleFile = Join-Path $moduleDirectory 'ActivePromptWatch.psm1'
    $quotedModuleFile = $moduleFile.Replace("'", "''")
    $profileBlock = @(
        $startMarker
        "Import-Module '$quotedModuleFile'"
        $endMarker
    ) -join [Environment]::NewLine

    Add-Content -LiteralPath $profilePath -Value $profileBlock -Encoding UTF8
}

Write-Output 'ActivePromptWatch quedó instalado en este perfil de PowerShell.'
Write-Output 'Cierra y vuelve a abrir PowerShell para activar la integración.'
