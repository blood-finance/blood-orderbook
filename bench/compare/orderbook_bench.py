#!/usr/bin/env python3
"""Idiomatic Python stdlib baseline matching blood_orderbook.bench_match_100_orders & bench_cancel_replace_100."""

import bisect
from collections import deque
import statistics
import time


class Order:
    __slots__ = ("order_id", "owner_id", "side", "price_ticks", "remaining_qty", "original_qty", "seq")

    def __init__(self, order_id: int, owner_id: int, side: int, price_ticks: int, qty: int, seq: int) -> None:
        self.order_id = order_id
        self.owner_id = owner_id
        self.side = side  # 0 = Bid, 1 = Ask
        self.price_ticks = price_ticks
        self.remaining_qty = qty
        self.original_qty = qty
        self.seq = seq


class OrderBook:
    def __init__(self) -> None:
        # bids: sorted ascending price list (best bid at back)
        self.bid_prices: list[int] = []
        self.bid_levels: dict[int, tuple[deque[Order], int]] = {}
        # asks: sorted descending price list (best ask at back)
        self.ask_prices: list[int] = []
        self.ask_levels: dict[int, tuple[deque[Order], int]] = {}
        self.order_index: dict[int, Order] = {}
        self.seen_ids: set[int] = set()
        self.next_seq = 0
        self.total_placed = 0
        self.total_filled = 0
        self.total_traded = 0
        self.total_cancelled = 0
        self.total_resting = 0

    def _insert_resting(self, order: Order) -> None:
        p = order.price_ticks
        if order.side == 0:
            lvl = self.bid_levels.get(p)
            if lvl is None:
                bisect.insort(self.bid_prices, p)
                self.bid_levels[p] = (deque([order]), order.remaining_qty)
            else:
                q, tot = lvl
                q.append(order)
                self.bid_levels[p] = (q, tot + order.remaining_qty)
        else:
            lvl = self.ask_levels.get(p)
            if lvl is None:
                # keep ask_prices descending via negated binary search or insort on -p
                idx = bisect.bisect_left(self.ask_prices, -p)
                self.ask_prices.insert(idx, -p)
                self.ask_levels[p] = (deque([order]), order.remaining_qty)
            else:
                q, tot = lvl
                q.append(order)
                self.ask_levels[p] = (q, tot + order.remaining_qty)
        self.order_index[order.order_id] = order
        self.total_resting += order.remaining_qty

    def _unlink(self, order: Order) -> None:
        p = order.price_ticks
        if order.side == 0:
            q, tot = self.bid_levels[p]
            q.remove(order)
            if not q:
                del self.bid_levels[p]
                idx = bisect.bisect_left(self.bid_prices, p)
                self.bid_prices.pop(idx)
            else:
                self.bid_levels[p] = (q, tot - order.remaining_qty)
        else:
            q, tot = self.ask_levels[p]
            q.remove(order)
            if not q:
                del self.ask_levels[p]
                idx = bisect.bisect_left(self.ask_prices, -p)
                self.ask_prices.pop(idx)
            else:
                self.ask_levels[p] = (q, tot - order.remaining_qty)
        del self.order_index[order.order_id]

    def _execute_limit_gtc(
        self, order_id: int, owner_id: int, side: int, price_ticks: int, qty: int, register_seen: bool
    ) -> list:
        if register_seen:
            assert order_id not in self.seen_ids
            self.seen_ids.add(order_id)
        self.total_placed += qty
        remaining = qty
        events = []
        while remaining > 0:
            if side == 0:
                if not self.ask_prices:
                    break
                best_p = -self.ask_prices[-1]
                if price_ticks < best_p:
                    break
                q, tot = self.ask_levels[best_p]
                maker = q[0]
                fill_qty = remaining if remaining < maker.remaining_qty else maker.remaining_qty
                self.next_seq += 1
                self.total_traded += fill_qty
                self.total_filled += fill_qty * 2
                self.total_resting -= fill_qty
                events.append((1, maker.order_id, order_id, best_p, fill_qty, self.next_seq))
                if fill_qty == maker.remaining_qty:
                    q.popleft()
                    del self.order_index[maker.order_id]
                    if not q:
                        del self.ask_levels[best_p]
                        self.ask_prices.pop()
                    else:
                        self.ask_levels[best_p] = (q, tot - fill_qty)
                else:
                    maker.remaining_qty -= fill_qty
                    self.ask_levels[best_p] = (q, tot - fill_qty)
                remaining -= fill_qty
            else:
                if not self.bid_prices:
                    break
                best_p = self.bid_prices[-1]
                if price_ticks > best_p:
                    break
                q, tot = self.bid_levels[best_p]
                maker = q[0]
                fill_qty = remaining if remaining < maker.remaining_qty else maker.remaining_qty
                self.next_seq += 1
                self.total_traded += fill_qty
                self.total_filled += fill_qty * 2
                self.total_resting -= fill_qty
                events.append((1, maker.order_id, order_id, best_p, fill_qty, self.next_seq))
                if fill_qty == maker.remaining_qty:
                    q.popleft()
                    del self.order_index[maker.order_id]
                    if not q:
                        del self.bid_levels[best_p]
                        self.bid_prices.pop()
                    else:
                        self.bid_levels[best_p] = (q, tot - fill_qty)
                else:
                    maker.remaining_qty -= fill_qty
                    self.bid_levels[best_p] = (q, tot - fill_qty)
                remaining -= fill_qty
        if remaining > 0:
            self.next_seq += 1
            o = Order(order_id, owner_id, side, price_ticks, remaining, self.next_seq)
            o.original_qty = qty
            self._insert_resting(o)
            events.append((0, order_id, side, price_ticks, remaining, self.next_seq))
        return events

    def place_limit_gtc(self, order_id: int, owner_id: int, side: int, price_ticks: int, qty: int) -> list:
        return self._execute_limit_gtc(order_id, owner_id, side, price_ticks, qty, True)

    def cancel_order(self, order_id: int):
        o = self.order_index[order_id]
        rem = o.remaining_qty
        self._unlink(o)
        self.total_resting -= rem
        self.total_cancelled += rem
        return (2, order_id, rem)

    def modify_order(self, order_id: int, new_price: int, new_qty: int) -> list:
        o = self.order_index[order_id]
        if new_price == o.price_ticks and new_qty == o.remaining_qty:
            return []
        if new_price == o.price_ticks and new_qty < o.remaining_qty:
            delta = o.remaining_qty - new_qty
            if o.side == 0:
                q, tot = self.bid_levels[o.price_ticks]
                self.bid_levels[o.price_ticks] = (q, tot - delta)
            else:
                q, tot = self.ask_levels[o.price_ticks]
                self.ask_levels[o.price_ticks] = (q, tot - delta)
            o.remaining_qty = new_qty
            self.total_resting -= delta
            self.total_cancelled += delta
            return [(2, order_id, delta)]
        old_rem = o.remaining_qty
        owner_id = o.owner_id
        side = o.side
        self._unlink(o)
        self.total_resting -= old_rem
        self.total_cancelled += old_rem
        events = [(2, order_id, old_rem)]
        events.extend(self._execute_limit_gtc(order_id, owner_id, side, new_price, new_qty, False))
        return events

    def verify_invariants(self) -> tuple[int, int, int]:
        if self.bid_prices and self.ask_prices:
            assert self.bid_prices[-1] < -self.ask_prices[-1]
        active = 0
        summed = 0
        prev_p = 0
        for i, p in enumerate(self.bid_prices):
            assert p > 0
            if i > 0:
                assert p > prev_p
            prev_p = p
            q, tot = self.bid_levels[p]
            assert q and tot > 0
            prev_seq = 0
            wqty = 0
            for j, o in enumerate(q):
                assert o.side == 0 and o.price_ticks == p and 0 < o.remaining_qty <= o.original_qty
                if j > 0:
                    assert o.seq > prev_seq
                assert self.order_index[o.order_id] is o
                prev_seq = o.seq
                wqty += o.remaining_qty
                active += 1
            assert wqty == tot
            summed += wqty
        prev_p = 0
        for i, neg_p in enumerate(self.ask_prices):
            p = -neg_p
            assert p > 0
            if i > 0:
                assert p < prev_p
            prev_p = p
            q, tot = self.ask_levels[p]
            assert q and tot > 0
            prev_seq = 0
            wqty = 0
            for j, o in enumerate(q):
                assert o.side == 1 and o.price_ticks == p and 0 < o.remaining_qty <= o.original_qty
                if j > 0:
                    assert o.seq > prev_seq
                assert self.order_index[o.order_id] is o
                prev_seq = o.seq
                wqty += o.remaining_qty
                active += 1
            assert wqty == tot
            summed += wqty
        assert active == len(self.order_index)
        assert summed == self.total_resting
        assert self.total_traded * 2 == self.total_filled
        assert self.total_filled + self.total_cancelled + self.total_resting == self.total_placed
        return active, self.total_traded, self.total_cancelled


def run_match_100() -> int:
    book = OrderBook()
    oid = 1
    for i in range(25):
        book.place_limit_gtc(oid, (i % 4) + 1, 0, 990 + (i % 10), 10 + (i % 5) * 5)
        oid += 1
    for i in range(25):
        book.place_limit_gtc(oid, (i % 4) + 1, 1, 1001 + (i % 10), 10 + (i % 5) * 5)
        oid += 1
    for k in range(50):
        qty = 15 + (k % 4) * 5
        if (k % 2) == 0:
            book.place_limit_gtc(oid, ((k + 1) % 4) + 1, 0, 1001 + (k % 6), qty)
        else:
            book.place_limit_gtc(oid, ((k + 2) % 4) + 1, 1, 994 + (k % 6), qty)
        oid += 1
    resting, traded, _ = book.verify_invariants()
    return traded + resting


def run_cancel_replace_100() -> int:
    book = OrderBook()
    next_id = 1
    active_bids = []
    active_asks = []
    for i in range(25):
        book.place_limit_gtc(next_id, (i % 4) + 1, 0, 980 + (i % 10), 40)
        active_bids.append(next_id)
        next_id += 1
    for i in range(25):
        book.place_limit_gtc(next_id, (i % 4) + 1, 1, 1011 + (i % 10), 40)
        active_asks.append(next_id)
        next_id += 1
    for k in range(100):
        slot = k % 25
        mode = k % 3
        if mode == 0:
            oid = active_bids[slot]
            book.modify_order(oid, 980 + (slot % 10), 35 - (k % 10))
        elif mode == 1:
            oid = active_asks[slot]
            book.modify_order(oid, 1011 + ((slot + k) % 10), 40)
        else:
            old_id = active_bids[slot]
            book.cancel_order(old_id)
            book.place_limit_gtc(next_id, (k % 4) + 1, 0, 980 + (slot % 10), 40)
            active_bids[slot] = next_id
            next_id += 1
    resting, _, cancelled = book.verify_invariants()
    return resting + cancelled


def bench(name: str, iters: int, samples: int, fn) -> None:
    checksum = fn()
    for _ in range(20):
        fn()
    vals = []
    for _ in range(samples):
        t0 = time.perf_counter_ns()
        for _ in range(iters):
            fn()
        vals.append((time.perf_counter_ns() - t0) / iters)
    print(f"{name}: median={statistics.median(vals):.1f} ns/iter (checksum={checksum})")


if __name__ == "__main__":
    bench("python_match_100_orders", 250, 10, run_match_100)
    bench("python_cancel_replace_100", 250, 10, run_cancel_replace_100)
