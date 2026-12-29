# Security Policy (`blood-orderbook`)

> **Pre-Alpha / Unaudited:** `blood-orderbook` is experimental and has not undergone an independent security audit.

## Security Scope

High-priority issues for `blood-orderbook` include:
- Crossed-book states (`best_bid >= best_ask`), price-time priority inversions, or FIFO violations
- Quantity conservation violations (`total_placed != total_filled + total_cancelled + total_resting`) or integer overflow/underflow in price, quantity, or notional arithmetic
- Partial mutation leaks on rejected `Fok`, `PostOnly`, or invalid-input orders
- Self-Trade Prevention (`CancelNewest`, `CancelOldest`, `CancelBoth`) bypasses
- Any accidental capability creep out of `caps: []`

## Private Disclosure

Do **not** file public issues for security bugs. Report privately via **GitHub Security Advisories** ("Security" → "Report a vulnerability") with a minimal reproducer or seeded test case.
