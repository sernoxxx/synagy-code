# Installs Synagy Code for the current user. No Rust, no administrator.
#   irm https://code.synagy.org/install.ps1 | iex
# To build it yourself instead: https://github.com/sernoxxx/synagy-code
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $from = if ($env:SYNAGY_CODE_FROM) { $env:SYNAGY_CODE_FROM } else { 'https://github.com/sernoxxx/synagy-code/releases/latest/download' }
    $name = 'synagy-code-windows-x86_64.zip'
    $bin = Join-Path $env:LOCALAPPDATA 'Programs\SynagyCode\bin'
    $dir = Join-Path ([IO.Path]::GetTempPath()) ('synagy-code-' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force $dir, $bin | Out-Null
    try {
        Write-Host 'Downloading Synagy Code'
        $zip = Join-Path $dir $name
        Invoke-WebRequest -UseBasicParsing "$from/$name" -OutFile $zip
        Invoke-WebRequest -UseBasicParsing "$from/$name.sha256" -OutFile "$zip.sha256"
        $sum = ((Get-Content "$zip.sha256" -Raw).Trim() -split '\s+')[0]
        if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $sum) { throw 'The download is damaged. Please try it again.' }
        Expand-Archive $zip $dir

        foreach ($f in 'synagy-talk.exe', 'syc.exe', 'scode.exe') {
            # Versions up to 0.5.1 have no synagy-talk.
            if (-not (Test-Path (Join-Path $dir "synagy-code\$f"))) { continue }
            $to = Join-Path $bin $f
            if (Test-Path $to) {
                # A running program cannot be written over, but it can be moved out of the way. Synagy Code removes it later.
                $old = [IO.Path]::ChangeExtension($to, 'old')
                Remove-Item $old -Force -ErrorAction SilentlyContinue
                if (Test-Path $old) { $old = [IO.Path]::ChangeExtension($to, 'old' + (Get-Random -Minimum 100)) }
                Move-Item $to $old
            }
            Copy-Item (Join-Path $dir "synagy-code\$f") $to
        }

        $path = [string][Environment]::GetEnvironmentVariable('Path', 'User')
        if (($path -split ';') -notcontains $bin) {
            [Environment]::SetEnvironmentVariable('Path', ($path.TrimEnd(';') + ';' + $bin).TrimStart(';'), 'User')
        }
        if (($env:Path -split ';') -notcontains $bin) { $env:Path += ";$bin" }

        $link = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'Synagy Code.lnk'))
        $link.TargetPath = Join-Path $bin 'scode.exe'
        $link.WorkingDirectory = $env:USERPROFILE
        $link.Description = 'One calm window for all your coding agents'
        $link.Save()

        Write-Host ''
        Write-Host "$(& (Join-Path $bin 'scode.exe') --version | Out-String)".Trim() 'is installed.'
        Write-Host 'Start it from the Start menu, or in a new terminal with: scode'
    }
    finally { Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue }
}
