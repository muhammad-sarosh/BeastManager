# Run from repository root with x64 MSVC, QT_ROOT, cargo and Python on PATH.
# Python dependencies: PySide6 6.12.1, psutil, blake3.
# Place the original Windows 1.4.0 ZIP in .build and Rust ZIP in dist.
$ErrorActionPreference = 'Stop'
function Invoke-BenchmarkStep {
    param([string]$Program, [string[]]$Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE) { throw "Benchmark step failed $Program $Arguments" }
}
Invoke-BenchmarkStep python @('benchmarks/startup.py')
Invoke-BenchmarkStep python @('benchmarks/prepare.py')
$manifest = '.build/perf/lab/Cargo.toml'
Copy-Item benchmarks/state_probe.py .build/perf/lab/
foreach ($file in 'perf','network','state') {
    Get-Content "benchmarks/$file.rs" | Add-Content .build/perf/lab/native/src/tests.rs
}
$flags = @('--manifest-path',$manifest,'--release','--locked')
Invoke-BenchmarkStep cargo (@('build') + $flags)
Invoke-BenchmarkStep cargo (@('test') + $flags + @('tests::perf','--','--exact','--nocapture'))
Invoke-BenchmarkStep python @('benchmarks/ui.py')
Invoke-BenchmarkStep python @('benchmarks/perf.py')
Invoke-BenchmarkStep cargo (@('test') + $flags + @('tests::perf_network','--','--exact','--nocapture'))
Invoke-BenchmarkStep python @('benchmarks/network.py')
Invoke-BenchmarkStep cargo (@('test') + $flags + @('tests::paired_state','--','--exact'))
Invoke-BenchmarkStep python @('benchmarks/report.py')

Invoke-BenchmarkStep cargo (@('test') + $flags + @('tests::workflow','--','--exact','--ignored'))
