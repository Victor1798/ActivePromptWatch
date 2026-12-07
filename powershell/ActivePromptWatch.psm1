$script:AgentPath = Join-Path $PSScriptRoot 'activepromptwatch.exe'
$script:StateDirectory = Join-Path $env:LOCALAPPDATA 'ActivePromptWatch\sessions'
$script:IdleSeconds = 120
$script:PromptGraceSeconds = 5
$script:MinimumAlertDurationSeconds = 15
$script:PreviousValidationHandler = $null

function Start-ActivePromptWatchCommand {
    param([System.Management.Automation.Language.CommandAst] $CommandAst)

    if ($null -eq $CommandAst -or [string]::IsNullOrWhiteSpace($CommandAst.Extent.Text)) {
        return
    }
    if (-not (Test-Path -LiteralPath $script:AgentPath -PathType Leaf)) {
        return
    }

    $statePath = $null
    try {
        New-Item -ItemType Directory -Path $script:StateDirectory -Force | Out-Null
        $statePath = Join-Path $script:StateDirectory ("{0}-{1}.state" -f $PID, [guid]::NewGuid().ToString('N'))
        [System.IO.File]::WriteAllText($statePath, "RUNNING`n", [System.Text.Encoding]::ASCII)

        $arguments = '--agent-state "{0}" --shell-pid {1} --idle {2} --prompt-grace {3} --min-duration {4}' -f `
            $statePath, $PID, $script:IdleSeconds, $script:PromptGraceSeconds, $script:MinimumAlertDurationSeconds

        Start-Process -FilePath $script:AgentPath -ArgumentList $arguments -NoNewWindow | Out-Null
        $global:__ActivePromptWatchStatePath = $statePath
    }
    catch {
        if ($statePath) {
            Remove-Item -LiteralPath $statePath -Force -ErrorAction SilentlyContinue
        }
        Write-Warning ("ActivePromptWatch: no se pudo iniciar el monitor: {0}" -f $_.Exception.Message)
    }
}

function Complete-ActivePromptWatchCommand {
    param([bool] $Succeeded)

    $statePath = $global:__ActivePromptWatchStatePath
    $global:__ActivePromptWatchStatePath = $null
    if (-not $statePath) {
        return
    }

    $exitCode = if ($Succeeded) { 0 } else { 1 }
    try {
        [System.IO.File]::WriteAllText(
            $statePath,
            "DONE`t$exitCode`n",
            [System.Text.Encoding]::ASCII
        )
    }
    catch {
        # A failed notification must not interfere with the user's command.
    }
}

if (-not $global:__ActivePromptWatchInstalled) {
    Import-Module PSReadLine -ErrorAction SilentlyContinue
    $psReadLineAvailable = Get-Command Get-PSReadLineOption -ErrorAction SilentlyContinue
    $script:CommandHookInstalled = $false

    if ($psReadLineAvailable) {
        try {
            $options = Get-PSReadLineOption -ErrorAction Stop
            $script:PreviousValidationHandler = $options.CommandValidationHandler

            Set-PSReadLineOption -CommandValidationHandler {
                param($commandAst)

                if ($script:PreviousValidationHandler) {
                    & $script:PreviousValidationHandler $commandAst
                }
                Start-ActivePromptWatchCommand -CommandAst $commandAst
            }
            $script:CommandHookInstalled = $true
        }
        catch {
            Write-Warning ("ActivePromptWatch: no se pudo conectar con PSReadLine: {0}" -f $_.Exception.Message)
        }
    }

    if ($script:CommandHookInstalled) {
        $promptCommand = Get-Command prompt -CommandType Function -ErrorAction SilentlyContinue
        if ($promptCommand) {
            $global:__ActivePromptWatchOriginalPrompt = $promptCommand.ScriptBlock
        }

        $promptHandler = {
            $lastCommandSucceeded = $?
            try {
                ActivePromptWatch\Complete-ActivePromptWatchCommand -Succeeded $lastCommandSucceeded
            }
            catch {
                # Do not change the shell's normal prompt behavior.
            }

            if ($global:__ActivePromptWatchOriginalPrompt) {
                & $global:__ActivePromptWatchOriginalPrompt
            }
            else {
                "PS $($executionContext.SessionState.Path.CurrentLocation)> "
            }
        }.GetNewClosure()

        Set-Item -Path Function:\global:prompt -Value $promptHandler
    }

    $global:__ActivePromptWatchInstalled = $true
}

Export-ModuleMember -Function Start-ActivePromptWatchCommand, Complete-ActivePromptWatchCommand
