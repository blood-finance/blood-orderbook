# `blood-orderbook` — Cross-Language Comparison Harness

Reproducible apples-to-apples benchmarks comparing pre-alpha **Blood `0.0.26` (`-O3`)** against **Rust `1.100.1` (`-C opt-level=3`)** and **Python `3.9.6` (stdlib)** on the exact same machine and exact same CLOB workloads.

## How to Reproduce

```sh
./bench/compare/run.sh
```

## Measured Results (Apple M4 Max)

| Workload | Exact Checksum | Blood `0.0.26` (`-O3`) | Rust `1.100.1` (`-O3`, std `HashMap`) | Python `3.9.6` (stdlib) | Honest Takeaway |
| :--- | ---: | ---: | ---: | ---: | :--- |
| **`match_100_orders`** *(fresh book + 50 multi-level resting orders + 50 crossing orders + full `verify_invariants()`)* | `729` | **4.23 µs** *(4,230.7 ns, p95 4,331.4 ns, 1.9 MiB RSS)* | **5.68 µs** *(5,684.2 ns)* | 127.9 µs *(127,909.0 ns)* | Blood is **1.34x faster than Rust stdlib `HashMap`** and **30.2x faster than Python**. |
| **`cancel_replace_100`** *(50 resting orders + 100 in-place qty reductions, price shifts, and cancel+place cycles + full `verify_invariants()`)* | `2730` | **6.51 µs** *(6,510.0 ns, p95 6,617.6 ns, 1.9 MiB RSS)* | **8.76 µs** *(8,760.8 ns)* | 188.8 µs *(188,766.4 ns)* | Blood is **1.35x faster than Rust stdlib `HashMap`** and **29.0x faster than Python**. |

## Fairness & Caveats

- **Exact algorithmic & behavioral parity:** Both Blood (`book.blood`) and Rust (`orderbook_bench.rs`) implement the exact same flat arena doubly-linked FIFO queue + sorted `Vec<PriceLevel>` architecture (best bid/ask at the back for O(1) top-of-book pop) and run the complete `verify_invariants()` sweep on every iteration. All three implementations assert/produce the exact same deterministic per-iteration checksums (`729` and `2730`).
- **Hash function caveat (important):** Rust's standard `std::collections::HashMap` / `HashSet` uses SipHash 1-3 (DoS-resistant keyed hashing) by default, whereas Blood's prelude `Map` / `Set` uses an unseeded fast hash (`std.SecureMap` is available in Blood when hashing untrusted adversarial keys). A Rust baseline using a non-cryptographic hasher (such as `FxHashMap`) would close or reverse the ~1.34x gap on `order_index` / `seen_ids` lookups.
- **Production path vs. baseline:** `blood_orderbook` executes the full production `place_order` / `modify_order` / `cancel_order` paths (including validation, TIF/STP dispatch, and overflow pre-checks) on every call, while the Rust and Python baselines implement only the `Limit`/`Gtc` subset exercised by these two workloads.
- Timings are single-threaded in-memory measurements and vary with CPU model, thermal state, and background load.
