# Contributing to `blood-orderbook`

`blood-orderbook` is a pure, deterministic, zero-capability (`caps: []`) integer-tick price-time priority CLOB matching engine.

## Non-Negotiable Invariants

- **`caps: []` stays empty:** Never add `.Fs`, `.Net`, `.Clock`, `.Env`, or `.Process` to `package.blood` or add host-service `needs` to production functions.
- **Zero floats:** All prices are strictly positive integer ticks (`u64`), all quantities are strictly positive integers (`u64`), and all notional / cumulative totals use checked `u64` or exact 128-bit (`U128`) arithmetic with zero overflow traps.
- **Price-time priority & conservation:** Every operation preserves an uncrossed book (`best_bid < best_ask`), FIFO time priority within every price level, zero empty price levels, and exact quantity conservation (`total_placed == total_filled + total_cancelled + total_resting`).
- **Atomic pre-checks:** `Fok` and `PostOnly` rejections must never mutate order book state.

## Local Verification

```sh
blood check --all-errors
blood lint
blood test
blood test --release --engine native
blood test --release --guard=underflow
blood test --release --asan
blood test --fuzz 5s
blood bench --samples 10 --min-ms 150
blood-mutants --repo . --fail-under 85
```

Keep benchmarks in `bench_tests.blood` so downstream `caps: []` consumers pass `blood check`. Contributions are dual-licensed under **`MIT OR Apache-2.0`**.
