<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/banner-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="assets/banner-light.svg" />
    <img src="assets/banner-dark.svg" alt="blood-orderbook — Integer-tick price-time CLOB matching engine (Limit, Market, IOC, FOK, PostOnly, STP)" width="100%" />
  </picture>
</div>

<p align="center">
  <strong>Integer-tick price-time CLOB matching engine (Limit, Market, IOC, FOK, PostOnly, STP).</strong>
</p>

<p align="center">
  <a href="https://github.com/anomalyco/blood"><img src="https://img.shields.io/badge/Blood-0.0.28-dc2626?style=flat-square" alt="Blood 0.0.28" /></a>
  <img src="https://img.shields.io/badge/caps-none%20%5B%5D-dc2626?style=flat-square" alt="caps: []" />
  <a href="https://github.com/jackrdye/blood-mutants"><img src="https://img.shields.io/badge/mutants-100.00%25-238636?style=flat-square" alt="Mutation kill rate 100.00%" /></a>
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-1f6feb?style=flat-square" alt="MIT OR Apache-2.0" /></a>
</p>

<p align="center">
  <a href="#worked-demo-atomic-fok-pre-check-26-rejected---25-two-level-fill">Demo</a> ·
  <a href="#install">Quickstart</a> ·
  <a href="#verification--performance-scorecard">Scorecard</a> ·
  <a href="https://github.com/blood-finance">Blood Finance Org</a>
</p>

> [!WARNING]
> **Pre-alpha / unaudited.** Built on pre-alpha `anomalyco/blood` (`v0.0.28`). Not audited and not intended for production real-money funds — use synthetic data only.

## Worked Demo: Atomic FOK Pre-Check (26 Rejected -> 25 Two-Level Fill)

With asks resting at `10 @ 100`, `15 @ 101`, and `20 @ 102`, a Fill-or-Kill bid for `26 @ 101` is short by 1 unit — so it returns `FokRejected` with **zero book, sequence, or `seen_ids` mutation**. Reusing the exact same `order_id: 10` for `25 @ 101` then fills cleanly across two price levels:

```blood
namespace demo

pub fn run_fok_demo() -> blood_orderbook.BookInvariants fails { blood_orderbook.Error } {
    let b: blood_orderbook.OrderBook = blood_orderbook.OrderBook.new()
    let _ = b.place_order(blood_orderbook.OrderRequest.limit(1, 1, blood_orderbook.Side.Ask, 100, 10, blood_orderbook.TimeInForce.Gtc, blood_orderbook.StpPolicy.None))?
    let _ = b.place_order(blood_orderbook.OrderRequest.limit(2, 1, blood_orderbook.Side.Ask, 101, 15, blood_orderbook.TimeInForce.Gtc, blood_orderbook.StpPolicy.None))?
    let _ = b.place_order(blood_orderbook.OrderRequest.limit(3, 1, blood_orderbook.Side.Ask, 102, 20, blood_orderbook.TimeInForce.Gtc, blood_orderbook.StpPolicy.None))?

    // Short by 1 at limit 101 (available = 25, requested = 26) -> atomic reject, zero mutation
    let rej: Vec<blood_orderbook.BookEvent> = b.place_order(
        blood_orderbook.OrderRequest.limit(10, 2, blood_orderbook.Side.Bid, 101, 26, blood_orderbook.TimeInForce.Fok, blood_orderbook.StpPolicy.None),
    )?
    assert rej == [blood_orderbook.BookEvent.FokRejected { order_id: 10 }]

    // Exact 25 at limit 101 succeeds (reusing order_id 10 proves rejected FOK didn't touch seen_ids)
    let fills: Vec<blood_orderbook.BookEvent> = b.place_order(
        blood_orderbook.OrderRequest.limit(10, 2, blood_orderbook.Side.Bid, 101, 25, blood_orderbook.TimeInForce.Fok, blood_orderbook.StpPolicy.None),
    )?
    // Emits 2 fills: 10 @ 100 (maker #1) and 15 @ 101 (maker #2); best ask is now 20 @ 102
    assert fills.len() == 2
    b.verify_invariants()?
}
```

## Install

```sh
blood pkg add github:blood-finance/blood-orderbook@v0.1.0 --name blood_orderbook
```

Or pin directly in `package.blood` with zero ambient capabilities:

```blood
deps: [
    Dep {
        name: "blood_orderbook"
        source: .Git {
            url: "https://github.com/blood-finance/blood-orderbook"
            tag: "v0.1.0"
        }
        caps: []
    }
]
```

```sh
blood pkg lock && blood map blood_orderbook
```

> Star `blood-orderbook` to keep a zero-float CLOB with atomic FOK/PostOnly pre-checks, STP, and 100% mutation kill coverage on hand.

## Verification & Performance Scorecard

| Axis | Verified Status (`Blood 0.0.28 #43475fb3` check/lint/test/fuzz; baseline mutants/benches `0.0.26`, Apple M4 Max) |
| :--- | :--- |
| **Capability Isolation** | `caps: []` · zero production `needs {}` host services · zero IEEE-754 floats |
| **Checks & Sanitizers** | `blood check --all-errors` · `0` lint (`{"lexicon": true}`) · 15/15 VM & `-O3` · `--guard=underflow` · `--asan` |
| **Timed VM Fuzzing** | `blood test --fuzz 5s` — **0 failures** (**450 cases**, 48 corpus, **1,242 edges** observed; `verify_invariants()` after every op) |
| **Mutation Testing** | [`blood-mutants`](https://github.com/jackrdye/blood-mutants) unfiltered: **100.00%** (**126/126** killed, **0 unviable**, 0 timeouts) |
| **Native `-O3` Speed** | `match_100_orders`: **4.23 µs** (vs. Rust `-O3` std `HashMap` 5.68 µs, Python 127.9 µs — **30.2x faster than Python**) · `cancel_replace_100`: **6.51 µs** (vs. Rust `-O3` 8.76 µs, Python 188.8 µs — **29.0x faster than Python**) — *SipHash caveat: Rust's default `HashMap` uses keyed SipHash 1-3 whereas Blood's `Map` uses an unseeded fast hash; `FxHashMap` in Rust would close or reverse the ~1.34x gap* — see [bench/compare](bench/compare/README.md) |

## Features (`v0.1.0`)

- **Strict integer-tick price-time priority (`OrderBook`):** Highest bid / lowest ask matched first, strict FIFO within every price level via an O(1) intrusive doubly-linked arena + sorted price-level vectors (best bid/ask at the back for O(1) top-of-book access and level pop).
- **Zero floats & overflow-safe arithmetic:** Prices (`price_ticks: u64`) and quantities (`qty: u64`) are strictly positive integers; fill notionals (`Fill.notional() -> U128`) and book-wide conservation accumulators use exact 128-bit unsigned arithmetic (`U128`), with upfront checked overflow guards so failed calls never partially mutate state.
- **Full order types & TIF semantics:**
  - `OrderType.Limit` and `OrderType.Market`
  - `TimeInForce.Gtc`, `TimeInForce.Ioc`, `TimeInForce.Fok` (strict read-only pre-check — atomic `FokRejected` with zero book mutation on failure), and `TimeInForce.PostOnly` (atomic `PostOnlyRejected` with zero book mutation if the order would touch or cross the spread)
- **Self-Trade Prevention (`StpPolicy`):** `None`, `CancelNewest`, `CancelOldest`, and `CancelBoth` whenever `maker.owner_id == taker.owner_id`, including exact FOK+STP pre-check semantics.
- **Cancel & Modify priority rules:**
  - `cancel_order(order_id)` unlinks in O(1) and immediately removes empty price levels.
  - `modify_order(order_id, new_price_ticks, new_qty)` preserves exact FIFO time priority on same-price quantity reductions (and no-ops), while price changes or quantity increases cancel-replace at the back of priority and re-match if crossing.
- **Snapshots & runtime invariant checker:** `best_bid()`, `best_ask()`, `l2_snapshot(depth)`, and `verify_invariants()` verifying an uncrossed spread (`best_bid < best_ask`), strict price ordering, zero empty levels, FIFO sequence monotonicity, bijective `order_index`, and exact quantity conservation (`total_placed == total_filled + total_cancelled + total_resting` and `total_filled == 2 * total_traded`).

## Verification & Benchmarks

Verified on Apple M4 Max (`macos-arm64`, Blood `0.0.26` `#26b18274`; benchmark timings vary with CPU model and load):

```sh
blood check --all-errors
blood lint
blood test
blood test --release --engine native
blood test --release --guard=underflow
blood test --release --asan
blood test --fuzz 5s
blood bench --samples 10 --min-ms 150
./bench/compare/run.sh
```

| Benchmark | Sampled Median (`-O3`, Apple M4 Max) | p95 | Peak RSS | Notes |
| :--- | ---: | ---: | ---: | :--- |
| `blood_orderbook.bench_match_100_orders` | **4,230.7 ns/iter** | 4,331.4 ns | 1.9 MiB | Fresh book + 50 resting multi-level limits + 50 crossing orders + `verify_invariants()` (checksum `729`, ~23.6M orders/sec) |
| `blood_orderbook.bench_cancel_replace_100` | **6,510.0 ns/iter** | 6,617.6 ns | 1.9 MiB | 50 resting orders + 100 in-place qty reductions, price shifts, and cancel/replace cycles + `verify_invariants()` (checksum `2730`) |

**Fairness note (Rust `HashMap` SipHash vs. Blood `Map`):** In [bench/compare/README.md](bench/compare/README.md), Rust's standard `HashMap`/`HashSet` uses DoS-resistant SipHash 1-3 by default, whereas Blood's prelude `Map`/`Set` uses an unseeded fast hash (`std.SecureMap` is available in Blood for untrusted keys). A Rust baseline using `FxHashMap` would close or reverse the ~1.34x gap on `order_index` / `seen_ids` lookups.

## Contributing & Security

See [AGENTS.md](AGENTS.md) (for coding agents & fast repo orientation), [CONTRIBUTING.md](CONTRIBUTING.md), and [SECURITY.md](SECURITY.md).

## License

Dual-licensed under **`MIT OR Apache-2.0`** ([LICENSE-MIT](LICENSE-MIT) / [LICENSE-APACHE](LICENSE-APACHE)).
