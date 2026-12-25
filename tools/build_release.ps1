#requires -Version 5.1
# Windows 向け配布物を作る（br-server.exe・br_gdext.dll・設定例・README・zip・SHA256）。
# 使い方: powershell -NoProfile -ExecutionPolicy Bypass -File tools\build_release.ps1
# 環境変数（すべて任意。署名は BR_SIGN_PFX_PATH が指定された時のみ行う）:
#   BR_SIGN_PFX_PATH      Authenticode 署名に使う .pfx の場所。
#   BR_SIGN_PFX_PASSWORD  .pfx のパスワード。BR_SIGN_PFX_PATH と同時に必要。
#   BR_TIMESTAMP_URL      RFC 3161 タイムスタンプサーバー。未指定なら http://timestamp.digicert.com。
#   BR_RELEASE            "1" なら正式ビルド。署名が無いときは未署名で作らず非0で終了する（release.yml が設定）。
# 署名が失敗したら非0で終了し、未署名の成果物を残さない。
# 鍵・証明書・パスワードはリポジトリに置かず、環境変数からだけ読む。

$ErrorActionPreference = 'Stop'

<#
{
  "責務": { "Invoke-Checked": "外部コマンドを実行し、終了コードが0以外なら例外にする" },
  "処理": [
    "引数を指定してコマンドを実行する",
    "終了コードが0以外なら例外を投げる"
  ],
  "引数": {
    "Command": "実行するコマンド名（例: cargo）",
    "Arguments": "コマンドに渡す引数の配列"
  },
  "戻り値": [],
  "副作用": { "標準出力": "コマンドの出力をそのまま表示する" },
  "エラー": { "コマンド失敗": "終了コードが0以外のとき例外を投げる" },
  "補足": [ "$LASTEXITCODE を使うため、直後に別の外部コマンドを挟まない" ]
}
#>
function Invoke-Checked {
    param(
        [Parameter(Mandatory = $true)][string]$Command,
        [string[]]$Arguments = @()
    )

    & $Command @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "コマンドが失敗しました（終了コード $LASTEXITCODE）: $Command $($Arguments -join ' ')"
    }
}

<#
{
  "責務": { "Invoke-Authenticode": "指定ファイルを .pfx の証明書で Authenticode 署名し、RFC 3161 タイムスタンプを付ける" },
  "処理": [
    "pfx を読み込み、秘密鍵が使えることを確かめる",
    "各ファイルを SHA256 で署名し、タイムスタンプサーバーを指定する",
    "署名者の証明書とタイムスタンプの証明書が付いたかを確かめる",
    "どれか1つでも失敗したら例外を投げる"
  ],
  "引数": {
    "Files": "署名するファイルのフルパスの配列",
    "PfxPath": ".pfx ファイルのフルパス",
    "Password": ".pfx のパスワード",
    "TimestampUrl": "RFC 3161 タイムスタンプサーバーの URL"
  },
  "戻り値": [],
  "副作用": { "署名対象ファイル": "Authenticode の署名とタイムスタンプが埋め込まれる" },
  "エラー": {
    "pfx 読み込み失敗": "パスワード違い・ファイル破損などで例外",
    "秘密鍵なし": "証明書に秘密鍵が無いとき例外",
    "署名失敗": "署名者の証明書が付かなかったとき例外",
    "タイムスタンプ失敗": "タイムスタンプの証明書が付かなかったとき例外"
  },
  "補足": [
    "Set-AuthenticodeSignature の -TimestampServer は RFC 3161 サーバーを指定する想定",
    "EphemeralKeySet を使い、秘密鍵をディスクに残さない"
  ]
}
#>
function Invoke-Authenticode {
    param(
        [Parameter(Mandatory = $true)][string[]]$Files,
        [Parameter(Mandatory = $true)][string]$PfxPath,
        [Parameter(Mandatory = $true)][string]$Password,
        [Parameter(Mandatory = $true)][string]$TimestampUrl
    )

    # 秘密鍵を一時的にメモリだけで使う
    $flags = [System.Security.Cryptography.X509Certificates.X509KeyStorageFlags]::EphemeralKeySet
    $cert = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2 -ArgumentList @($PfxPath, $Password, $flags)
    if (-not $cert.HasPrivateKey) {
        throw "証明書に秘密鍵がありません: $PfxPath"
    }

    foreach ($file in $Files) {
        $sig = Set-AuthenticodeSignature -FilePath $file -Certificate $cert -HashAlgorithm SHA256 -TimestampServer $TimestampUrl
        # 署名者の証明書が付かなければ失敗扱いにする
        if ($null -eq $sig.SignerCertificate) {
            throw "署名に失敗しました: $file（状態: $($sig.Status) $($sig.StatusMessage)）"
        }
        # タイムスタンプが付かなければ失敗扱いにする（署名と同じ条件）
        if ($null -eq $sig.TimeStamperCertificate) {
            throw "タイムスタンプの付与に失敗しました: $file（TimestampUrl: $TimestampUrl）"
        }
        Write-Host "署名しました: $file"
    }
}

<#
{
  "責務": { "Remove-Outputs": "配布物の出力先（staging・zip・SHA256）を消す" },
  "処理": [
    "存在する出力先を順に削除する"
  ],
  "引数": { "Paths": "削除するパスの配列" },
  "戻り値": [],
  "副作用": { "ファイルシステム": "存在するパスを再帰的に削除する" },
  "エラー": {},
  "補足": [ "実行前の古い成果物と、失敗時の未署名成果物の両方を消すために使う" ]
}
#>
function Remove-Outputs {
    param(
        [Parameter(Mandatory = $true)][string[]]$Paths
    )

    foreach ($p in $Paths) {
        if (Test-Path -LiteralPath $p) {
            Remove-Item -LiteralPath $p -Recurse -Force
        }
    }
}

# プロジェクトのルート（このスクリプトの1つ上）
$root = Split-Path -Parent $PSScriptRoot
$dist = Join-Path $root 'dist'
$stage = Join-Path $dist 'windows'
$zipPath = Join-Path $dist 'br-windows-x64.zip'
$shaPath = "$zipPath.sha256"
$outputs = @($stage, $zipPath, $shaPath)

$exitCode = 0
try {
    Set-Location -LiteralPath $root

    # 前回の成果物を消し、古い zip を完成品として残さない
    Remove-Outputs -Paths $outputs
    New-Item -ItemType Directory -Force -Path $stage | Out-Null

    # release でビルドする（cargo build --release -p br_server / cargo build --release -p br_gdext）
    Write-Host 'cargo build --release -p br_server'
    Invoke-Checked -Command 'cargo' -Arguments @('build', '--release', '-p', 'br_server')
    Invoke-Checked -Command 'cargo' -Arguments @('build', '--release', '-p', 'br_gdext')

    # 出力ファイル名: バイナリ名は br_server.exe なので br-server.exe に改名してコピーする
    $serverSrc = Join-Path $root 'target\release\br_server.exe'
    $gdextSrc = Join-Path $root 'target\release\br_gdext.dll'
    $exampleSrc = Join-Path $root 'deploy\server.example.toml'
    foreach ($src in @($serverSrc, $gdextSrc, $exampleSrc)) {
        if (-not (Test-Path -LiteralPath $src -PathType Leaf)) {
            throw "見つかりません: $src"
        }
    }

    $serverDst = Join-Path $stage 'br-server.exe'
    $gdextDst = Join-Path $stage 'br_gdext.dll'
    Copy-Item -LiteralPath $serverSrc -Destination $serverDst
    Copy-Item -LiteralPath $gdextSrc -Destination $gdextDst
    Copy-Item -LiteralPath $exampleSrc -Destination (Join-Path $stage 'server.example.toml')

    # 署名は BR_SIGN_PFX_PATH が指定された時だけ行う（失敗したら例外で非0終了）
    $signed = $false
    $pfxPath = $env:BR_SIGN_PFX_PATH
    if (-not [string]::IsNullOrEmpty($pfxPath)) {
        if (-not (Test-Path -LiteralPath $pfxPath -PathType Leaf)) {
            throw "署名用の .pfx が見つかりません: $pfxPath"
        }
        $pfxPassword = $env:BR_SIGN_PFX_PASSWORD
        if ([string]::IsNullOrEmpty($pfxPassword)) {
            throw "BR_SIGN_PFX_PASSWORD が未設定です（署名には必須）"
        }
        $tsUrl = $env:BR_TIMESTAMP_URL
        if ([string]::IsNullOrEmpty($tsUrl)) {
            $tsUrl = 'http://timestamp.digicert.com'
        }
        Invoke-Authenticode -Files @($serverDst, $gdextDst) -PfxPath $pfxPath -Password $pfxPassword -TimestampUrl $tsUrl
        $signed = $true
    }
    else {
        # 正式ビルド（BR_RELEASE=1。release.yml が設定）では未署名を許さず、例外で非0終了する
        if ($env:BR_RELEASE -eq '1') {
            throw '正式ビルド（BR_RELEASE=1）では署名が必須です。BR_SIGN_PFX_PATH を指定してください。'
        }
        # 開発モードでは警告だけ出し、未署名の zip を作る
        Write-Warning '署名しません（BR_SIGN_PFX_PATH 未設定）。この zip は未署名です。'
    }

    # 同梱 README（署名の状態を書き込む）
    if ($signed) {
        $signState = 'br-server.exe と br_gdext.dll は Authenticode 署名と RFC 3161 タイムスタンプ付きです。'
    }
    else {
        $signState = '未署名です。公開配布する前に、BR_SIGN_PFX_PATH を指定して作り直し、署名済みを確認してください。'
    }
    $readme = @'
# br-windows-x64 配布物

## 中身
- br-server.exe: 専用サーバー（UDP）
- br_gdext.dll: クライアント（Godot）から読み込む拡張ライブラリ
- server.example.toml: 設定例。server.toml にコピーして編集する
- 外部ファイル br-windows-x64.zip.sha256: この zip の SHA256 を記録する（zip の外に置く）

## サーバーの使い方
1. server.example.toml を server.toml という名前でコピーし、必要な項目を編集する
2. 受信の規則で UDP のポート（既定 7777）を許可する
3. br-server.exe を起動する（Ctrl+C で停止する）

## 署名の状態
{{SIGN_STATE}}

## 検証
PowerShell で zip の SHA256 を計算し、br-windows-x64.zip.sha256 の値と一致するか確認する。

    Get-FileHash .\br-windows-x64.zip -Algorithm SHA256

## 注意
- BR_SIGN_PFX_PATH を指定して作ったのに署名が失敗した場合、zip と SHA256 は作られず、ビルドは非0で終了する。
- 未署名の配布物は完成品として扱わない。
'@
    $readme = $readme.Replace('{{SIGN_STATE}}', $signState)
    # UTF-8（BOM 付き）で書き、メモ帳などでも日本語が崩れないようにする
    Set-Content -LiteralPath (Join-Path $stage 'README.md') -Value $readme -Encoding UTF8

    # zip を作り、SHA256 を別ファイルに書く（sha256sum 形式: "<hash>  <file>"）
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zipPath -Force
    $hash = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    Set-Content -LiteralPath $shaPath -Value "$hash  br-windows-x64.zip" -Encoding ASCII

    Write-Host "作成しました: $zipPath"
    Write-Host "SHA256: $hash"
}
catch {
    $exitCode = 1
    [Console]::Error.WriteLine("配布物の作成に失敗しました: $($_.Exception.Message)")
    # 未署名・途中の成果物を残さない
    Remove-Outputs -Paths $outputs
}

exit $exitCode
