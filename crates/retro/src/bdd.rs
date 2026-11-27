use std::collections::HashMap;

/// Terminal values in the 3-terminal + DontCare MTBDD for endgame WDL compression.
/// Encoding: 0 = Loss, 1 = Draw, 2 = Win, 3 (DONT_CARE) = unreachable / illegal.
pub const WDL_LOSS: u8 = 0;
pub const WDL_DRAW: u8 = 1;
pub const WDL_WIN: u8 = 2;
pub const WDL_DONT_CARE: u8 = 3;

const TERM_LOSS: u32 = 0;
const TERM_DRAW: u32 = 1;
const TERM_WIN: u32 = 2;
const TERM_DC: u32 = u32::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BddNode {
    pub var: u8,
    pub lo: u32,
    pub hi: u32,
}

#[derive(Debug, Clone)]
pub struct MtbddWdl {
    pub num_bits: u8,
    pub root: u32,
    /// Non-terminal internal nodes. Leaf IDs 0, 1, 2 represent Loss, Draw, Win.
    /// Internal node `i` is addressed as `3 + i`.
    pub nodes: Vec<BddNode>,
}

#[derive(Debug, Clone)]
pub struct BddCompressionReport {
    pub num_bits: u8,
    pub node_count: usize,
    pub serialized_bytes: usize,
    pub legal_states_checked: usize,
    pub lossless_errors: usize,
    pub eval_ns_per_state: f64,
}

struct MtbddBuilder {
    nodes: Vec<BddNode>,
    unique: HashMap<(u8, u32, u32), u32>,
}

impl MtbddBuilder {
    fn new() -> Self {
        Self {
            nodes: Vec::new(),
            unique: HashMap::new(),
        }
    }

    fn mk(&mut self, var: u8, lo: u32, hi: u32) -> u32 {
        if lo == TERM_DC {
            return hi;
        }
        if hi == TERM_DC {
            return lo;
        }
        if lo == hi {
            return lo;
        }
        let key = (var, lo, hi);
        if let Some(&id) = self.unique.get(&key) {
            return id;
        }
        let id = 3 + self.nodes.len() as u32;
        self.nodes.push(BddNode { var, lo, hi });
        self.unique.insert(key, id);
        id
    }

    fn build_slice(&mut self, dense_wdl: &[u8], lo: usize, hi: usize, level: i16) -> u32 {
        // Fast uniform-slice scan with DONT_CARE absorption.
        let mut seen: Option<u8> = None;
        let mut mixed = false;
        for &v in &dense_wdl[lo..hi] {
            if v == WDL_DONT_CARE {
                continue;
            }
            match seen {
                None => seen = Some(v),
                Some(prev) if prev == v => {}
                Some(_) => {
                    mixed = true;
                    break;
                }
            }
        }
        if !mixed {
            return match seen {
                None => TERM_DC,
                Some(WDL_LOSS) => TERM_LOSS,
                Some(WDL_DRAW) => TERM_DRAW,
                Some(WDL_WIN) => TERM_WIN,
                Some(other) => other as u32,
            };
        }
        debug_assert!(level >= 0, "Leaf level reached with mixed WDL values");
        let mid = lo + (hi - lo) / 2;
        let lo_child = self.build_slice(dense_wdl, lo, mid, level - 1);
        let hi_child = self.build_slice(dense_wdl, mid, hi, level - 1);
        self.mk(level as u8, lo_child, hi_child)
    }
}

impl MtbddWdl {
    #[inline]
    pub fn eval(&self, addr: usize) -> u8 {
        let mut cur = self.root;
        while cur >= 3 {
            let node = &self.nodes[(cur - 3) as usize];
            cur = if ((addr >> node.var) & 1) == 0 {
                node.lo
            } else {
                node.hi
            };
        }
        cur as u8
    }

    /// Compact reachable nodes starting from `root` and return exact serialized byte footprint.
    pub fn serialized_bytes(&self) -> usize {
        if self.root < 3 {
            return 1;
        }
        // 16-bit child pointers if < 65536 total IDs (5 bytes/node), else 32-bit (9 bytes/node).
        let bytes_per_node = if self.nodes.len() + 3 <= 65_535 { 5 } else { 9 };
        1 + 4 + self.nodes.len() * bytes_per_node
    }
}

/// Build an exact don't-care-minimized 3-terminal ROBDD (MTBDD) over `dense_wdl`
/// (`len == 1 << num_bits`), verifying 100% of legal (`!= WDL_DONT_CARE`) entries.
pub fn compress_wdl_bdd(num_bits: u8, dense_wdl: &[u8]) -> (MtbddWdl, BddCompressionReport) {
    assert_eq!(
        dense_wdl.len(),
        1usize << num_bits,
        "dense_wdl length must equal 2^num_bits"
    );
    let mut builder = MtbddBuilder::new();
    let raw_root = builder.build_slice(dense_wdl, 0, dense_wdl.len(), (num_bits as i16) - 1);
    let root = if raw_root == TERM_DC { TERM_DRAW } else { raw_root };
    let bdd = MtbddWdl {
        num_bits,
        root,
        nodes: builder.nodes,
    };

    let t0 = std::time::Instant::now();
    let mut legal_checked = 0usize;
    let mut lossless_errors = 0usize;
    for (addr, &expected) in dense_wdl.iter().enumerate() {
        if expected == WDL_DONT_CARE {
            continue;
        }
        legal_checked += 1;
        if bdd.eval(addr) != expected {
            lossless_errors += 1;
        }
    }
    let elapsed_ns = t0.elapsed().as_nanos() as f64;
    let eval_ns_per_state = if legal_checked > 0 {
        elapsed_ns / legal_checked as f64
    } else {
        0.0
    };

    let report = BddCompressionReport {
        num_bits,
        node_count: bdd.nodes.len(),
        serialized_bytes: bdd.serialized_bytes(),
        legal_states_checked: legal_checked,
        lossless_errors,
        eval_ns_per_state,
    };
    (bdd, report)
}
