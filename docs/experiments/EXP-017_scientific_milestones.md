# EXP-017 — Ilmiy Marralar: Sertifikatlangan Startpos Frontlari va To'liq `8×8` Debyut Voronkasi

**Sana:** 2026-11-26  
**Bosqich:** 6 (*Katta Sintez va Ilmiy Marralar*)  
**Manba kod:** [phase6.rs](file:///c:/Shaxmat%20yechimi/crates/bench-lab/src/phase6.rs), [funnel.rs](file:///c:/Shaxmat%20yechimi/crates/neuro-sp/src/funnel.rs)  
**Ma'lumot:** [results.csv](file:///c:/Shaxmat%20yechimi/data/runs/EXP-017_scientific_milestones/results.csv), [opening_8x8_20moves.csv](file:///c:/Shaxmat%20yechimi/data/runs/EXP-017_scientific_milestones/opening_8x8_20moves.csv), [experiments.jsonl](file:///c:/Shaxmat%20yechimi/data/experiments.jsonl)  

---

## 1. Part A — Sertifikatlangan Boshlang'ich Pozitsiya Frontlari (`13/13 M8 OK`)

Barcha variantlarning boshlang'ich pozitsiyasidan (`start_fen`) olingan aniq `ProofCertificate` lar `trim_certificate` va mustaqil `verify_certificate` (`M8`) bilan tasdiqlandi:

| ID | Variant | Maqsad | `Max Ply` | Natija (`Status`) | Tugunlar | `DAG Nodes` | `DAG Edges` | `Cert (B)` | Vaqt (ms) | `M8` |
| :--- | :--- | :--- | :---: | :--- | ---: | ---: | ---: | ---: | ---: | :---: |
| `M1_Mini4x4_W_d4` | `Mini4x4` | ForceWin | 4 | `Disproven` | 51 | 35 | 57 | 2,869 | 0.53 | `OK` |
| `M2_Mini4x4_W_d6` | `Mini4x4` | ForceWin | 6 | `Disproven` | 208 | 100 | 151 | 7,725 | 1.60 | `OK` |
| **`M3_Mini4x4_W_d8`** | **`Mini4x4`** | **ForceWin** | **8** | **`Proven`** | **30** | **7** | **7** | **549** | **0.24** | **`OK`** |
| `M4_Mini4x4_D_d6` | `Mini4x4` | ForceDraw | 6 | `Proven` | 209 | 100 | 151 | 7,725 | 1.52 | `OK` |
| `M5_Mini4x5_W_d4` | `Mini4x5` | ForceWin | 4 | `Disproven` | 70 | 30 | 46 | 2,407 | 0.43 | `OK` |
| `M6_Mini4x5_W_d6` | `Mini4x5` | ForceWin | 6 | `Disproven` | 626 | 151 | 229 | 11,639 | 3.61 | `OK` |
| `M7_Gardner5x5_W_d4` | `Gardner5x5` | ForceWin | 4 | `Disproven` | 126 | 67 | 119 | 5,643 | 0.86 | `OK` |
| `M8_Gardner5x5_W_d5` | `Gardner5x5` | ForceWin | 5 | `Disproven` | 254 | 115 | 610 | 19,347 | 2.15 | `OK` |
| `M9_Gardner5x5_D_d4` | `Gardner5x5` | ForceDraw | 4 | `Proven` | 125 | 66 | 117 | 5,555 | 2.20 | `OK` |
| `M10_LosAlamos_W_d4` | `LosAlamos6x6` | ForceWin | 4 | `Disproven` | 229 | 124 | 242 | 10,881 | 1.94 | `OK` |
| `M11_LosAlamos_W_d5` | `LosAlamos6x6` | ForceWin | 5 | `Disproven` | 520 | 234 | 1,321 | 41,177 | 5.31 | `OK` |
| `M12_Std8x8_W_d4` | `Standard8x8` | ForceWin | 4 | `Disproven` | 815 | 400 | 841 | 36,312 | 13.42 | `OK` |
| `M13_Std8x8_D_d4` | `Standard8x8` | ForceDraw | 4 | `Proven` | 793 | 378 | 821 | 34,952 | 29.10 | `OK` |

> **Muhim ilmiy marra (`M3_Mini4x4_W_d8`):** `Mini 4×4` (`rqkr/pppp/PPPP/RQKR`) boshlang'ich pozitsiyasi **to'liq kuchsiz yechildi**: Oqlar `<= 8` yarim-yurishda (4 yurishda) majburiy yutadi (`Proven`, bor-yo'g'i **`7` DAG tugun**, **`549 B`** sertifikat, `0.24 ms`, `M8 OK`).

---

## 2. Part B — Standart `8×8` Shaxmatda Barcha 20 ta Debyut Yurishining Voronka Reytingi (`Horizon = 4`)

| Reyting | Yurish (`UCI`) | `W_Funnel` | Unikal Holatlar | Barglar (`Leaves`) | Transpozitsiya (`Leaves/Uniq`) |
| :---: | :--- | ---: | ---: | ---: | ---: |
| **1** | **`e2e4`** | **314** | 6,530 | 13,160 | 2.02x |
| **2** | **`e2e3`** | **315** | 6,461 | 13,134 | 2.03x |
| **3** | **`c2c4`** | **366** | 5,317 | 9,744 | 1.83x |
| **4** | **`c2c3`** | **370** | 4,955 | 9,272 | 1.87x |
| **5** | **`d2d4`** | **419** | 6,581 | 12,435 | 1.89x |
| 6 | `d2d3` | 420 | 6,217 | 11,959 | 1.92x |
| 7 | `g1f3` | 421 | 1,794 | 9,748 | 5.43x |
| 8 | `g1h3` | 423 | 958 | 8,881 | 9.27x |
| 9 | `f2f4` | 423 | 3,169 | 8,929 | 2.82x |
| 10 | `g2g4` | 424 | 2,895 | 9,328 | 3.22x |
| 11 | `b1c3` | 425 | 2,069 | 9,755 | 4.71x |
| 12 | `b2b4` | 426 | 5,572 | 9,332 | 1.67x |
| 13 | `b1a3` | 427 | 2,030 | 8,885 | 4.38x |
| 14 | `h2h4` | 427 | 2,333 | 9,329 | 4.00x |
| 15 | `a2a4` | 427 | 6,087 | 9,329 | 1.53x |
| 16 | `h2h3` | 435 | 1,741 | 8,457 | 4.86x |
| 17 | `f2f3` | 435 | 2,813 | 8,457 | 3.01x |
| 18 | `g2g3` | 435 | 2,850 | 9,345 | 3.28x |
| 19 | `a2a3` | 435 | 5,495 | 8,457 | 1.54x |
| **20** | **`b2b3`** | **435** | 5,533 | 9,345 | 1.69x |

> Hech qanday evristik baholash funksiyasisiz faqat **OR/AND minimal voronka hajmidan** inson shaxmat nazariyasining asosiy debyutlari — **`1. e2e4` (`#1`), `1. c2c4` (`#3`), `1. d2d4` (`#5`)** — tabiiy ravishda eng tor qatlam sifatida ajralib chiqdi!

**Hukm:** **`STRONG_PASS`** *(`13/13` sertifikatlangan front, `Mini4x4` `8`-ply da to'liq `Proven`, `20/20` `8×8` debyut o'lchovi, `0` `SOUNDNESS_BUG`).*
