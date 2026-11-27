# Master Tadqiqot Roadmap (0–6-bosqichlar, 36/36 element)

Ushbu hujjat `c:\Shaxmat yechimi` laboratoriyasining to'liq yo'l xaritasini va barcha 36 ta element (`N1–N8`, `G1–G10`, `A1–A8`, `M1–M10`) holatini belgilaydi.

## Apparat va Muhit
- **CPU:** Intel Core i5-13420H (8 yadro / 12 oqim)
- **RAM:** 15.8 GB (16 GB)
- **GPU:** NVIDIA GeForce RTX 4050 Laptop GPU (6141 MiB VRAM)
- **Toolchain:** Rust `1.98.1` (`cargo` / `rustc`), Git, LLVM-MinGW (`clang++`/`g++`), CMake

## Arxitektura
```text
c:\Shaxmat yechimi\
├── docs/                  # Roadmap, nazariya katalogi, ilmiy protokol va jurnallar
├── data/                  # Mashina-o'qiladigan natijalar (experiments.jsonl, runs/*.csv)
├── crates/
│   ├── board-core/        # Umumiy W×H Bitboard (4×4, 5×5 Gardner, 6×6 Los Alamos, 8×8)
│   ├── proof-core/        # GHI-xavfsiz df-pn, Proof DAG eksporti va mustaqil Verifier (M8)
│   └── bench-lab/         # Avtomatik benchmark, telemetriya, CSV/JSONL eksporti
└── py-lab/                # (3–5-bosqichlar) PyTorch CUDA, Z3/IC3, TensorLy, SP
```

## Bosqichlar Holati

- [x] **0-bosqich: Poydevor, Poligonlar va Mustaqil Verifikator (`M8`)** — *Yakunlandi (`EXP-000`: `STRONG_PASS`, 21/21 `VERIFIED_OK`)*
  - `board-core`: 4×4 Mini, 5×5 Gardner, 6×6 Los Alamos, 8×8 Standart + Perft
  - `proof-core`: GHI-xavfsiz `df-pn`, `ProofCertificate` trim + mustaqil `verify_certificate` (`M8`)
  - `bench-lab`: `EXP-000` etalon telemetriyasi (`data/runs/EXP-000_phase0_baseline/positions.csv`)
- [x] **1-bosqich: Shaxmat Grafigi Anatomiyasi va Masshtab Qonuni** (`N1, N2, N5, N6`, `G1, G3, G10`, `M10`) — *Yakunlandi (`EXP-001..003`: barchasi `STRONG_PASS`)*
- [x] **2-bosqich: Mantiqiy Kesish Inqilobi — `RZ-CDLL`, `POR`, `Proof-Patcher`** (`N4, N8`, `G5, G8`, `A1, A7`, `M2, M3`) — *Yakunlandi (`EXP-004..007`: `EXP-006` `STRONG_PASS`, `EXP-007` `REGIME_SPECIFIC`, `EXP-004/005` `REFUTED_USEFUL`)*
- [x] **3-bosqich: Cheksiz Chuqurlik — Qal'alar, Invariantlar va Sikllar** (`N3, N7`, `G2`, `A2, A5`, `M1, M4, M5`) — *Yakunlandi (`EXP-008` **`BREAKTHROUGH` (`6,145x`)**, `EXP-010` `STRONG_PASS`, `EXP-009` `REGIME_SPECIFIC`)*
- [x] **4-bosqich: Xotira Devori — Retrograd Baza, Tensor Siqish va Dastur Sintezi** (`G4, G7`, `A6`, `M6, M9`) — *Yakunlandi (`EXP-011` `REGIME_SPECIFIC`: `0` xato, `8×8 KRK` da `ROBDD 6.44x` & `TT 2.11x`; `EXP-012` `REGIME_SPECIFIC`: 5/9 `M8 OK`, `102.5x` Kolmogorov)*
- [x] **5-bosqich: Neyron-Simvolik Intuitsiya va Statistik Fizika** (`G6, G9`, `A3, A4, A8`, `M7`) — *Yakunlandi (`EXP-013..015`: `REGIME_SPECIFIC`, `0` bug; `Tropical-SP` grafda **`99.94%` WDL & `100%` (`931/931`) muzlagan yurishlar**; `8×8` debyutda `e2e4` eng tor voronka)*
- [x] **6-bosqich: Katta Sintez (`Unified Chess Prover`) va Ilmiy Marralar** (Gardner 5×5 sertifikati, Los Alamos 6×6 fronti, 8×8 qal'alar & voronka) — *Yakunlandi (`EXP-016`: `20/20` yechilgan, `11.61x` tugun; `EXP-017`: `13/13` front `M8 OK`, `Mini4x4` `8`-ply `Proven`!)* — Yakuniy tahlil: [FINAL_SYNTHESIS_REPORT.md](file:///c:/Shaxmat%20yechimi/docs/FINAL_SYNTHESIS_REPORT.md)
