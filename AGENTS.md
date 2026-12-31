# `blood-orderbook` — Agent & Contributor Guide

Integer-tick price-time priority CLOB matching engine (`Limit`, `Market`, `IOC`, `FOK`, `PostOnly`, `STP`, `caps: []`). (Verified on Blood `0.0.28`.)

## 1. Fast Orientation
```sh
blood map .                  # Package modules & public symbols
blood show blood_orderbook.Error  # Inspect typed error / core definitions
```

## 2. File Map
- `types.blood` — Order, Fill, Side, TimeInForce, SelfTradePrevention, and Error types
- `book.blood` — Flat intrusive-arena price-time CLOB matching, cancel, and replace engine
- `orderbook_tests.blood / bench_tests.blood` — FIFO priority, conservation, fuzz, and benchmark suites

## 3. Hard Invariants
- Strict `caps: []` and zero floats (integer ticks and lots only).
- Never permit a crossed book; strictly enforce FIFO price-time priority and fill quantity conservation.
- Keep `bench_*` functions strictly in `bench_tests.blood` and `blood lint` at `0` findings.

## 4. Mandatory Verification Gate
```sh
blood check --all-errors && blood lint
blood test && blood test --release --engine native
blood test --release --guard=underflow && blood test --release --asan
blood test --fuzz 5s
blood-mutants --repo . --diff origin/main --fail-under 95
```
