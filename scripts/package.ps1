#requires -Version 7.0
<#
.SYNOPSIS
  검사와 테스트를 거쳐 배포할 exe 와 체크섬을 publish 폴더에 만든다.
.DESCRIPTION
  배포 스크립트(release.ps1)와 GitHub Actions(release.yml)가 함께 쓴다.
.PARAMETER Tag
  v0.1.0 같은 태그. 주면 Cargo.toml 의 버전과 같은지 확인한다.
#>
param([string]$Tag)

$ErrorActionPreference = 'Stop'

function Invoke-Checked([string]$Name, [scriptblock]$Command) {
    Write-Host "== $Name"
    & $Command
    if ($LASTEXITCODE) { throw "$Name 실패 (종료 코드 $LASTEXITCODE)" }
}

Push-Location (Split-Path $PSScriptRoot)
try {
    $metadata = cargo metadata --no-deps --format-version 1 --locked
    if ($LASTEXITCODE) { throw 'Cargo.toml 이나 Cargo.lock 을 읽지 못했습니다.' }
    $version = ($metadata | ConvertFrom-Json).packages[0].version
    if ($Tag -and $Tag -ne "v$version") { throw "태그 $Tag 와 Cargo.toml 의 버전 $version 이 다릅니다." }

    Invoke-Checked '형식 검사' { cargo fmt --check }
    Invoke-Checked '정적 검사' { cargo clippy --locked --all-targets -- -D warnings }
    Invoke-Checked '테스트' { cargo test --locked }

    # APP_VERSION 이 남아 있으면 build.rs 가 그 값을 쓰므로 여기서 정한다
    $env:APP_VERSION = $version
    try { Invoke-Checked '릴리즈 빌드' { cargo build --release --locked --target-dir target } }
    finally { Remove-Item Env:APP_VERSION }

    # 지난번 파일이 섞이지 않게 두 파일만 새로 만든다
    New-Item -ItemType Directory -Force publish | Out-Null
    Copy-Item target/release/AIAccountSwitcher.exe publish/ -Force
    $built = (Get-Item publish/AIAccountSwitcher.exe).VersionInfo.ProductVersion
    if ($built -ne $version) { throw "exe 의 버전이 $built 입니다. $version 이어야 합니다." }
    $hash = (Get-FileHash publish/AIAccountSwitcher.exe -Algorithm SHA256).Hash.ToLower()
    Set-Content publish/SHA256SUMS.txt "$hash  AIAccountSwitcher.exe" -Encoding ascii
    Write-Host "== 완료 v$version  $hash"
}
finally { Pop-Location }
