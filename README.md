# Independently Machine-Checked Weak Solutions for All Four Rulesets of 4×5 Microchess

**Exact Game-Theoretic Value across all 4 published ruleset variants: `DRAW` (`1/2 – 1/2`)**  
**Independent Verification Status:** `INDEPENDENTLY_VERIFIED_ALL_VARIANTS_CLOSED (4 variants)` · `40/40` workspace tests passing · `91,187,486` (`2,866,548` + `88,320,938`) TB states 100% exhaustively Bellman-audited (`263.95 s`, `0` errors)  
**Author:** Mukhammad Sadiev ([ORCID: 0009-0003-0959-567X](https://orcid.org/0009-0003-0959-567X)) · **DOI:** [10.5281/zenodo.24579901](https://doi.org/10.5281/zenodo.24579901) · Contact: `turunju8899@gmail.com`

---

## Summary of Results

4×5 Microchess (invented by Dan Glimne in 1997) appears across engines, websites, and literature in four ruleset variants differing in initial corner placement (`rbnk` vs `knbr`) and castling legality. Using a shared **108-stratum complete reachable $\le 5$-piece retrograde tablebase** (`91,187,486` legal states), a cycle-conditioned `df-pn(1+ε)` solver with 6-core ply-decomposed `AND/OR` opening refutation, and an exact **Castling Monotonicity Lemma**, we weakly solved and exported constructive strategy-DAG proof certificates for **all four variants**:

| # | Variant ID | Starting FEN | Castling | Perft(1..5) | Value | `WHITE_HOLDS_DRAW` (nodes, bytes) | `BLACK_HOLDS_DRAW` (nodes, bytes) |
| :-: | :--- | :--- | :---: | :--- | :---: | :--- | :--- |
| 1 | `rbnk_nocastle` *(Fairy-Stockfish / PyChess)* | `rbnk/p3/4/3P/RBNK w - - 0 1` | No | `[11, 70, 705, 5347, 51947]` | **Draw** | `1. d2d3` · `2,991` (`64,939 B`) | `285,143` (`7,548,074 B`) |
| 2 | `knbr_nocastle` *(Green Chess / Glimne)* | `knbr/p3/4/3P/RBNK w - - 0 1` | No | `[11, 95, 805, 6877, 61255]` | **Draw** | `1. c1b3` · `5,393` (`125,696 B`) | `199,399` (`5,235,182 B`) |
| 3 | `knbr_castle` *(1997 Wikipedia)* | `knbr/p3/4/3P/RBNK w Qk - 0 1` | Yes (`Qk`) | `[11, 95, 805, 6877, 61635]` | **Draw** | `1. b1a2` · `42,334` (`1,063,713 B`) | `241,676` (`6,418,817 B`) |
| 4 | `rbnk_castle` *(Symmetric castling)* | `rbnk/p3/4/3P/RBNK w Qq - 0 1` | Yes (`Qq`) | `[11, 70, 705, 5347, 52282]` | **Draw** | `1. d2d3` · `3,008` (`65,712 B`) | `366,092` (`9,790,006 B`) |

---

## Proof Certificate SHA-256 Digests (`data/proofs/*.dag`)

| Proof File | Theorem | Nodes | Edges | TB Leaves (Unique) | SHA-256 Digest |
| :--- | :--- | ---: | ---: | ---: | :--- |
| `microchess_4x5_white_holds_draw.dag` | `WHITE_HOLDS_DRAW` | 2,991 | 4,691 | 1,172 (1,080) | `f23c5edbc5b9385fb4922d8fd4ca31b0c9564258406a35e3369347f34125c73f` |
| `microchess_4x5_black_holds_draw.dag` | `BLACK_HOLDS_DRAW` | 285,143 | 458,861 | 108,055 (46,099) | `ed760f74f00b4247711b49df2283fa8c7bfd9948ea417145f1b9b928f7fc9671` |
| `microchess_4x5_knbr_nocastle_white_holds_draw.dag` | `WHITE_HOLDS_DRAW` | 5,393 | 9,153 | 2,437 (2,167) | `321187b84ac56d8e28d6129e67e8a5443f2d6d1485f6f660f662689228149521` |
| `microchess_4x5_knbr_nocastle_black_holds_draw.dag` | `BLACK_HOLDS_DRAW` | 199,399 | 323,151 | 78,446 (35,099) | `f7df4cd28a6a599759b3c267abaf99b28b5d22c900afaf10c0910ce0e7219587` |
| `microchess_4x5_knbr_castle_white_holds_draw.dag` | `WHITE_HOLDS_DRAW` | 42,334 | 69,955 | 16,015 (13,804) | `62f66a435c24d52088299f14d526ff7b8571edbe50003a3c4850c5bdffaacf61` |
| `microchess_4x5_knbr_castle_black_holds_draw.dag` | `BLACK_HOLDS_DRAW` | 241,676 | 393,038 | 93,975 (53,251) | `9cf33b0452593146eb971d3965f729f86d745c8696893cc552dc6422a1737d02` |
| `microchess_4x5_rbnk_castle_white_holds_draw.dag` | `WHITE_HOLDS_DRAW` | 3,008 | 4,767 | 1,225 (1,128) | `8715ad02c429613910c0b4134e66228f8de100487fd9efda5120eb337c96e7dc` |
| `microchess_4x5_rbnk_castle_black_holds_draw.dag` | `BLACK_HOLDS_DRAW` | 366,092 | 591,249 | 139,185 (67,337) | `6eb78448f45087d06185775dec78e72a92e99bf7d8d13d9f78316cb1d5c7b0f9` |

---

## Zero-Trust Independent Verification

You do **not** have to trust the primary chess engine (`board-core`) or the `df-pn` solver (`microchess-solver`).  
[`crates/microchess-verify`](crates/microchess-verify/src/main.rs) is a completely standalone binary with **empty `[dependencies]`** implementing an independent 2D board (`[[Option<(Color, Piece)>; 4]; 5]`), collision-free `[u8; 22]` exact state keys (no Zobrist hashing), pure-Rust FIPS 180-4 SHA-256, and retro Bellman checkers.

### Quick Reproduction (Rust toolchain required, no external crates)

```powershell
# 1. Run all 40 unit tests across all 11 workspace crates
cargo test --workspace

# 2. Build/cache all 108 <=5-piece tablebase strata (454.79 MB in data/tb/micro4x5/)
#    and export Variant 1 proofs (~82s on 6+ cores)
cargo run --release -p bench-lab -- exp022

# 3. Verify all 4 variants (~27s) using the standalone zero-dependency auditor
$dags = (Get-ChildItem data\proofs\*.dag | ForEach-Object { $_.FullName })
cargo run --release -p microchess-verify -- --proofs @dags

# 4. (Optional) Exhaustively Bellman-audit 100% of all 91,187,486 tablebase states
cargo run --release -p microchess-verify -- --full-tb-audit --proofs @dags
```

> Note: Because the `108` binary `.tb` tablebase files total `454.79 MB`, `data/tb/` is excluded from Git via `.gitignore`. They can either be generated deterministically in ~2 minutes using `cargo run --release -p bench-lab -- exp022` (or downloaded from the Zenodo dataset archive once published).

---

## Repository Layout

- `crates/microchess-verify/` — Standalone zero-dependency verifier (Audit 1: independent Perft; Audit 2: retro Bellman checks on `.tb` files; Audit 3: complete `.dag` strategy replay + SHA-256 verification).
- `crates/microchess-solver/` — Generalized 2–5pc canonical retrograde tablebase generator (`108` strata, `MTB1` format) and GHI-safe `df-pn(1+ε)` solver with Castling Monotonicity Lemma & DAG export.
- `crates/board-core/` — Bitboard engine supporting all `4×5` Microchess layouts (`rbnk`, `knbr`, with/without castling).
- `crates/proof-core/` & `crates/bench-lab/` — Formal proof infrastructure and experiment runner (`exp018..exp023`).
- `paper/microchess_4x5_proof.tex` — Publication-ready English LaTeX manuscript (arXiv / ICGA Journal).
- `data/proofs/` — All 8 SHA-256-sealed `.dag` proof certificates and master verification logs.

---

## Citation

If you use these proofs, tablebases, or the independent verifier in academic or engine research, please cite:

```bibtex
@misc{microchess4x5_2026,
  title  = {Independently Machine-Checked Weak Solutions for All Four Rulesets of 4x5 Microchess},
  author = {Mukhammad Sadiev},
  year   = {2026},
  note   = {ORCID: 0009-0003-0959-567X. Software and proof certificates archived on Zenodo, DOI: 10.5281/zenodo.24579901},
  url    = {https://github.com/MuhammadSadiyev/microchess-4x5-solved}
}
```

## License

Released under the [MIT License](LICENSE).
