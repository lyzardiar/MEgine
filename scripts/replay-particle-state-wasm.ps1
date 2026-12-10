param(
    [string]$Bindgen = 'wasm-bindgen',
    [string]$Output = 'tmp/docs-artifacts/task_f1cc7f3b/task_03335691'
)

$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Path $Output -Force | Out-Null
$messages = Join-Path $Output 'wasm-build.jsonl'
cargo test --locked --no-run -p me-script --test particle_state_wasm --target wasm32-unknown-unknown --message-format=json-render-diagnostics > $messages
$buildCode = $LASTEXITCODE
Set-Content (Join-Path $Output 'wasm-build.exit') $buildCode
if ($buildCode -ne 0) { exit $buildCode }

$wasm = Get-Content -LiteralPath $messages | ForEach-Object {
    $message = ConvertFrom-Json -InputObject $_
    if ($message.reason -eq 'compiler-artifact' -and $message.target.name -eq 'particle_state_wasm') {
        $message.executable
    }
} | Select-Object -Last 1
if (!$wasm) { throw 'Cargo did not report the particle_state_wasm executable.' }

$bindings = Join-Path $Output 'wasm-node'
crew-build -- $Bindgen --target nodejs --out-name particle_state_wasm --out-dir $bindings $wasm
$bindgenCode = $LASTEXITCODE
Set-Content (Join-Path $Output 'wasm-bindgen.exit') $bindgenCode
if ($bindgenCode -ne 0) { exit $bindgenCode }

$glue = Join-Path $bindings 'particle_state_wasm.js'
node -e 'const p = require("node:path"); require(p.resolve(process.argv[1])).run_particle_state_replay(); console.log("Web WASM PST replay passed");' $glue
$replayCode = $LASTEXITCODE
Set-Content (Join-Path $Output 'wasm-replay.exit') $replayCode
exit $replayCode
