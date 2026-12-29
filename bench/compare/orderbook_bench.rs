use std::collections::{HashMap, HashSet};
use std::hint::black_box;
use std::time::Instant;

const NO_NODE: usize = usize::MAX;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Bid,
    Ask,
}

#[derive(Clone, Copy)]
struct RestingOrder {
    order_id: u64,
    owner_id: u64,
    side: Side,
    price_ticks: u64,
    remaining_qty: u64,
    original_qty: u64,
    seq: u64,
}

#[derive(Clone, Copy)]
struct PriceLevel {
    price_ticks: u64,
    total_qty: u64,
    order_count: u64,
    head: usize,
    tail: usize,
}

#[derive(Clone, Copy)]
struct OrderNode {
    order: RestingOrder,
    prev: usize,
    next: usize,
    alive: bool,
}

#[allow(dead_code)]
#[derive(Clone, Copy)]
enum BookEvent {
    Accepted { order_id: u64, side: Side, price_ticks: u64, qty: u64, seq: u64 },
    Filled { maker_order_id: u64, taker_order_id: u64, price_ticks: u64, qty: u64, seq: u64 },
    Cancelled { order_id: u64, remaining_qty: u64 },
}

struct OrderBook {
    bids: Vec<PriceLevel>,
    asks: Vec<PriceLevel>,
    nodes: Vec<OrderNode>,
    free_list: Vec<usize>,
    order_index: HashMap<u64, usize>,
    seen_ids: HashSet<u64>,
    next_seq: u64,
    total_placed: u128,
    total_filled: u128,
    total_traded: u128,
    total_cancelled: u128,
    total_resting: u128,
}

impl OrderBook {
    fn new() -> Self {
        Self {
            bids: Vec::new(),
            asks: Vec::new(),
            nodes: Vec::new(),
            free_list: Vec::new(),
            order_index: HashMap::new(),
            seen_ids: HashSet::new(),
            next_seq: 0,
            total_placed: 0,
            total_filled: 0,
            total_traded: 0,
            total_cancelled: 0,
            total_resting: 0,
        }
    }

    fn find_level(levels: &[PriceLevel], side: Side, price: u64) -> (usize, bool) {
        let mut lo = 0usize;
        let mut hi = levels.len();
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let go_right = match side {
                Side::Bid => levels[mid].price_ticks < price,
                Side::Ask => levels[mid].price_ticks > price,
            };
            if go_right {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let found = lo < levels.len() && levels[lo].price_ticks == price;
        (lo, found)
    }

    fn alloc_node(&mut self, node: OrderNode) -> usize {
        if let Some(idx) = self.free_list.pop() {
            self.nodes[idx] = node;
            idx
        } else {
            let idx = self.nodes.len();
            self.nodes.push(node);
            idx
        }
    }

    fn recycle_node(&mut self, idx: usize) {
        self.nodes[idx].alive = false;
        self.nodes[idx].prev = NO_NODE;
        self.nodes[idx].next = NO_NODE;
        self.free_list.push(idx);
    }

    fn insert_resting(&mut self, order: RestingOrder) {
        let idx = self.alloc_node(OrderNode {
            order,
            prev: NO_NODE,
            next: NO_NODE,
            alive: true,
        });
        let (lvl_idx, found) = match order.side {
            Side::Bid => Self::find_level(&self.bids, Side::Bid, order.price_ticks),
            Side::Ask => Self::find_level(&self.asks, Side::Ask, order.price_ticks),
        };
        if found {
            let lvl = match order.side {
                Side::Bid => &mut self.bids[lvl_idx],
                Side::Ask => &mut self.asks[lvl_idx],
            };
            let old_tail = lvl.tail;
            self.nodes[idx].prev = old_tail;
            self.nodes[old_tail].next = idx;
            lvl.total_qty = lvl.total_qty.checked_add(order.remaining_qty).unwrap();
            lvl.order_count += 1;
            lvl.tail = idx;
        } else {
            let fresh = PriceLevel {
                price_ticks: order.price_ticks,
                total_qty: order.remaining_qty,
                order_count: 1,
                head: idx,
                tail: idx,
            };
            match order.side {
                Side::Bid => self.bids.insert(lvl_idx, fresh),
                Side::Ask => self.asks.insert(lvl_idx, fresh),
            }
        }
        self.order_index.insert(order.order_id, idx);
        self.total_resting += order.remaining_qty as u128;
    }

    fn unlink_node(&mut self, idx: usize) {
        let order = self.nodes[idx].order;
        let prev = self.nodes[idx].prev;
        let next = self.nodes[idx].next;
        let (lvl_idx, found) = match order.side {
            Side::Bid => Self::find_level(&self.bids, Side::Bid, order.price_ticks),
            Side::Ask => Self::find_level(&self.asks, Side::Ask, order.price_ticks),
        };
        assert!(found);
        if prev != NO_NODE {
            self.nodes[prev].next = next;
        }
        if next != NO_NODE {
            self.nodes[next].prev = prev;
        }
        let levels = match order.side {
            Side::Bid => &mut self.bids,
            Side::Ask => &mut self.asks,
        };
        let lvl = &mut levels[lvl_idx];
        if lvl.head == idx {
            lvl.head = next;
        }
        if lvl.tail == idx {
            lvl.tail = prev;
        }
        lvl.total_qty -= order.remaining_qty;
        lvl.order_count -= 1;
        if lvl.order_count == 0 {
            levels.remove(lvl_idx);
        }
        self.order_index.remove(&order.order_id);
        self.recycle_node(idx);
    }

    fn pop_best_head(&mut self, opp: Side) -> RestingOrder {
        let levels = match opp {
            Side::Bid => &mut self.bids,
            Side::Ask => &mut self.asks,
        };
        let lvl_idx = levels.len() - 1;
        let head_idx = levels[lvl_idx].head;
        let order = self.nodes[head_idx].order;
        let next_idx = self.nodes[head_idx].next;
        if next_idx != NO_NODE {
            self.nodes[next_idx].prev = NO_NODE;
        }
        levels[lvl_idx].order_count -= 1;
        levels[lvl_idx].total_qty -= order.remaining_qty;
        if levels[lvl_idx].order_count == 0 {
            levels.pop();
        } else {
            levels[lvl_idx].head = next_idx;
        }
        self.order_index.remove(&order.order_id);
        self.recycle_node(head_idx);
        order
    }

    fn execute_limit_gtc(
        &mut self,
        order_id: u64,
        owner_id: u64,
        side: Side,
        price_ticks: u64,
        qty: u64,
        register_seen: bool,
        events: &mut Vec<BookEvent>,
    ) {
        if register_seen {
            assert!(self.seen_ids.insert(order_id));
        }
        self.total_placed += qty as u128;
        let opp = match side {
            Side::Bid => Side::Ask,
            Side::Ask => Side::Bid,
        };
        let mut remaining = qty;
        while remaining > 0 {
            let lvl = match opp {
                Side::Bid => self.bids.last().copied(),
                Side::Ask => self.asks.last().copied(),
            };
            let Some(lvl) = lvl else { break };
            let crosses = match side {
                Side::Bid => price_ticks >= lvl.price_ticks,
                Side::Ask => price_ticks <= lvl.price_ticks,
            };
            if !crosses {
                break;
            }
            let head_idx = lvl.head;
            let maker = self.nodes[head_idx].order;
            let fill_qty = remaining.min(maker.remaining_qty);
            self.next_seq += 1;
            let fill_seq = self.next_seq;
            self.total_traded += fill_qty as u128;
            self.total_filled += (fill_qty as u128) * 2;
            self.total_resting -= fill_qty as u128;
            events.push(BookEvent::Filled {
                maker_order_id: maker.order_id,
                taker_order_id: order_id,
                price_ticks: maker.price_ticks,
                qty: fill_qty,
                seq: fill_seq,
            });
            if fill_qty == maker.remaining_qty {
                let _ = self.pop_best_head(opp);
            } else {
                self.nodes[head_idx].order.remaining_qty -= fill_qty;
                match opp {
                    Side::Bid => self.bids.last_mut().unwrap().total_qty -= fill_qty,
                    Side::Ask => self.asks.last_mut().unwrap().total_qty -= fill_qty,
                }
            }
            remaining -= fill_qty;
        }
        if remaining > 0 {
            self.next_seq += 1;
            let seq = self.next_seq;
            self.insert_resting(RestingOrder {
                order_id,
                owner_id,
                side,
                price_ticks,
                remaining_qty: remaining,
                original_qty: qty,
                seq,
            });
            events.push(BookEvent::Accepted {
                order_id,
                side,
                price_ticks,
                qty: remaining,
                seq,
            });
        }
    }

    fn place_limit_gtc(&mut self, order_id: u64, owner_id: u64, side: Side, price_ticks: u64, qty: u64) -> Vec<BookEvent> {
        assert!(order_id != 0 && price_ticks != 0 && qty != 0);
        let mut events = Vec::with_capacity(4);
        self.execute_limit_gtc(order_id, owner_id, side, price_ticks, qty, true, &mut events);
        events
    }

    fn cancel_order(&mut self, order_id: u64) -> BookEvent {
        let idx = *self.order_index.get(&order_id).unwrap();
        let rem = self.nodes[idx].order.remaining_qty;
        self.unlink_node(idx);
        self.total_resting -= rem as u128;
        self.total_cancelled += rem as u128;
        BookEvent::Cancelled { order_id, remaining_qty: rem }
    }

    fn modify_order(&mut self, order_id: u64, new_price: u64, new_qty: u64) -> Vec<BookEvent> {
        let idx = *self.order_index.get(&order_id).unwrap();
        let existing = self.nodes[idx].order;
        if new_price == existing.price_ticks && new_qty == existing.remaining_qty {
            return Vec::new();
        }
        if new_price == existing.price_ticks && new_qty < existing.remaining_qty {
            let delta = existing.remaining_qty - new_qty;
            let (lvl_idx, found) = match existing.side {
                Side::Bid => Self::find_level(&self.bids, Side::Bid, existing.price_ticks),
                Side::Ask => Self::find_level(&self.asks, Side::Ask, existing.price_ticks),
            };
            assert!(found);
            match existing.side {
                Side::Bid => self.bids[lvl_idx].total_qty -= delta,
                Side::Ask => self.asks[lvl_idx].total_qty -= delta,
            }
            self.nodes[idx].order.remaining_qty = new_qty;
            self.total_resting -= delta as u128;
            self.total_cancelled += delta as u128;
            return vec![BookEvent::Cancelled { order_id, remaining_qty: delta }];
        }
        self.unlink_node(idx);
        self.total_resting -= existing.remaining_qty as u128;
        self.total_cancelled += existing.remaining_qty as u128;
        let mut events = Vec::with_capacity(4);
        events.push(BookEvent::Cancelled { order_id, remaining_qty: existing.remaining_qty });
        self.execute_limit_gtc(order_id, existing.owner_id, existing.side, new_price, new_qty, false, &mut events);
        events
    }

    fn verify_side(&self, levels: &[PriceLevel], side: Side) -> (u64, u128) {
        let mut seen = 0u64;
        let mut side_qty = 0u128;
        let mut prev_price = 0u64;
        for (i, lvl) in levels.iter().enumerate() {
            assert!(lvl.price_ticks > 0 && lvl.order_count > 0 && lvl.total_qty > 0);
            assert!(lvl.head != NO_NODE && lvl.tail != NO_NODE);
            if i > 0 {
                match side {
                    Side::Bid => assert!(lvl.price_ticks > prev_price),
                    Side::Ask => assert!(lvl.price_ticks < prev_price),
                }
            }
            prev_price = lvl.price_ticks;
            let mut cur = lvl.head;
            let mut prev_node = NO_NODE;
            let mut prev_seq = 0u64;
            let mut walked = 0u64;
            let mut walked_qty = 0u64;
            while cur != NO_NODE {
                let n = &self.nodes[cur];
                assert!(n.alive && n.prev == prev_node);
                let o = n.order;
                assert!(o.side == side && o.price_ticks == lvl.price_ticks);
                assert!(o.remaining_qty > 0 && o.remaining_qty <= o.original_qty && o.seq > 0);
                if walked > 0 {
                    assert!(o.seq > prev_seq);
                }
                assert_eq!(self.order_index.get(&o.order_id), Some(&cur));
                walked_qty = walked_qty.checked_add(o.remaining_qty).unwrap();
                walked += 1;
                prev_seq = o.seq;
                prev_node = cur;
                cur = n.next;
            }
            assert_eq!(prev_node, lvl.tail);
            assert_eq!(walked, lvl.order_count);
            assert_eq!(walked_qty, lvl.total_qty);
            seen += walked;
            side_qty += walked_qty as u128;
        }
        (seen, side_qty)
    }

    fn verify_invariants(&self) -> (u64, u64, u64) {
        if let (Some(b), Some(a)) = (self.bids.last(), self.asks.last()) {
            assert!(b.price_ticks < a.price_ticks);
        }
        let (bc, bq) = self.verify_side(&self.bids, Side::Bid);
        let (ac, aq) = self.verify_side(&self.asks, Side::Ask);
        let active = bc + ac;
        assert_eq!(active as usize, self.order_index.len());
        assert_eq!(bq + aq, self.total_resting);
        assert_eq!(self.total_traded * 2, self.total_filled);
        assert_eq!(self.total_filled + self.total_cancelled + self.total_resting, self.total_placed);
        (active, self.total_traded as u64, self.total_cancelled as u64)
    }
}

fn run_match_100() -> u64 {
    let mut book = OrderBook::new();
    let mut oid = 1u64;
    for i in 0..25u64 {
        let _ = black_box(book.place_limit_gtc(oid, (i % 4) + 1, Side::Bid, 990 + (i % 10), 10 + (i % 5) * 5));
        oid += 1;
    }
    for i in 0..25u64 {
        let _ = black_box(book.place_limit_gtc(oid, (i % 4) + 1, Side::Ask, 1001 + (i % 10), 10 + (i % 5) * 5));
        oid += 1;
    }
    for k in 0..50u64 {
        let qty = 15 + (k % 4) * 5;
        let ev = if (k % 2) == 0 {
            book.place_limit_gtc(oid, ((k + 1) % 4) + 1, Side::Bid, 1001 + (k % 6), qty)
        } else {
            book.place_limit_gtc(oid, ((k + 2) % 4) + 1, Side::Ask, 994 + (k % 6), qty)
        };
        let _ = black_box(ev);
        oid += 1;
    }
    let (resting, traded, _) = book.verify_invariants();
    traded + resting
}

fn run_cancel_replace_100() -> u64 {
    let mut book = OrderBook::new();
    let mut next_id = 1u64;
    let mut active_bids = Vec::with_capacity(25);
    let mut active_asks = Vec::with_capacity(25);
    for i in 0..25u64 {
        let _ = black_box(book.place_limit_gtc(next_id, (i % 4) + 1, Side::Bid, 980 + (i % 10), 40));
        active_bids.push(next_id);
        next_id += 1;
    }
    for i in 0..25u64 {
        let _ = black_box(book.place_limit_gtc(next_id, (i % 4) + 1, Side::Ask, 1011 + (i % 10), 40));
        active_asks.push(next_id);
        next_id += 1;
    }
    for k in 0..100u64 {
        let slot = (k % 25) as usize;
        let mode = k % 3;
        if mode == 0 {
            let oid = active_bids[slot];
            let new_qty = 35 - (k % 10);
            let _ = black_box(book.modify_order(oid, 980 + ((slot as u64) % 10), new_qty));
        } else if mode == 1 {
            let oid = active_asks[slot];
            let new_price = 1011 + (((slot as u64) + k) % 10);
            let _ = black_box(book.modify_order(oid, new_price, 40));
        } else {
            let old_id = active_bids[slot];
            let _ = black_box(book.cancel_order(old_id));
            let _ = black_box(book.place_limit_gtc(next_id, (k % 4) + 1, Side::Bid, 980 + ((slot as u64) % 10), 40));
            active_bids[slot] = next_id;
            next_id += 1;
        }
    }
    let (resting, _, cancelled) = book.verify_invariants();
    resting + cancelled
}

fn bench<F: FnMut() -> u64>(name: &str, iters: usize, samples: usize, mut f: F) {
    let checksum = f();
    for _ in 0..100 {
        black_box(f());
    }
    let mut ns_per_iter = Vec::with_capacity(samples);
    let mut acc = 0u64;
    for _ in 0..samples {
        let t0 = Instant::now();
        for _ in 0..iters {
            acc = acc.wrapping_add(f());
        }
        ns_per_iter.push(t0.elapsed().as_nanos() as f64 / iters as f64);
    }
    black_box(acc);
    ns_per_iter.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let med = ns_per_iter[samples / 2];
    println!("{name}: median={med:.1} ns/iter (checksum={checksum})");
}

fn main() {
    bench("rust_match_100_orders", 4_000, 10, run_match_100);
    bench("rust_cancel_replace_100", 4_000, 10, run_cancel_replace_100);
}
