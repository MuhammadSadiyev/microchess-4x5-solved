# EXP-018, EXP-019 & EXP-020 — 1-Nishon: `Microchess 4×5` (Dan Glimne, 1997) Yechish Fronti

**Sana:** 2026-11-26  
**Variant:** `Microchess 4×5` (`rbnk/p3/4/3P/RBNK w - - 0 1`, rokirovkasiz, qo'sh-qadamsiz, barcha 4 ta farzinlash)  
**Manba kod:** [variant.rs](file:///c:/Shaxmat%20yechimi/crates/board-core/src/variant.rs), [tablebase.rs](file:///c:/Shaxmat%20yechimi/crates/microchess-solver/src/tablebase.rs), [scout.rs](file:///c:/Shaxmat%20yechimi/crates/microchess-solver/src/scout.rs), [dfpn_tb.rs](file:///c:/Shaxmat%20yechimi/crates/microchess-solver/src/dfpn_tb.rs), [target1_microchess.rs](file:///c:/Shaxmat%20yechimi/crates/bench-lab/src/target1_microchess.rs)  
**Ma'lumot:** [EXP-018 opening_scout.csv](file:///c:/Shaxmat%20yechimi/data/runs/EXP-018_microchess_4x5/opening_scout.csv), [EXP-019 results.csv](file:///c:/Shaxmat%20yechimi/data/runs/EXP-019_microchess_4x5_pass2/results.csv), [EXP-020 results.csv](file:///c:/Shaxmat%20yechimi/data/runs/EXP-020_microchess_4x5_pass4/results.csv), [microchess_4x5_white_holds_draw.txt](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_white_holds_draw.txt), [microchess_4x5_open_c1b3.txt](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_open_c1b3.txt), [experiments.jsonl](file:///c:/Shaxmat%20yechimi/data/experiments.jsonl)  

---

## 1. Perft Integriteti (`EXP-018 Part A`)

| Chuqurlik (`d`) | Tugunlar (`Nodes`) | Vaqt (ms) |
| :---: | ---: | ---: |
| 1 | 11 | 0.01 |
| 2 | 70 | 0.01 |
| 3 | 705 | 0.05 |
| 4 | 5,347 | 0.44 |
| 5 | 51,947 | 3.34 |
| 6 | 424,452 | 29.68 |

---

## 2. Endshpil Bazasi (`2–4` va Yadroviy `5`-Donali `MicroTablebase`, `0` Xato)

- **`2–4`-donali to'liq baza:** `35` ta kanonik qatlam (`w >= b`, rang+qator simmetriyasi), **`2,866,548`** qonuniy holat, `9.23 MB`, `max_dtm = 58`, **`consistency_errors = 0`** (`650.1 ms`).
- **Yadroviy `5`-donali piyodasiz baza (`10` qatlam):** `KRBvsKR`, `KRNvsKR`, `KBNvsKR`, `KRBvsKB`, `KRNvsKB`, `KBNvsKB`, `KRBvsKN`, `KRNvsKN`, `KBNvsKN`, `KRBNvsK` — **`18,176,488`** qonuniy holat, `61.04 MB`, `max_dtm = 87`, **`consistency_errors = 0`** (`16,795.2 ms`).
- **Jami aniq endshpil xotirasi:** **`21,043,036`** qonuniy holat (`70.27 MB`), `100%` o'zaro muvofiqlik tekshiruvidan `0` xato bilan o'tgan.

---

## 3. TB-Yordamchi Alpha-Beta `Scout` (Barcha `11` Debyut Yurishi)

| Yurish | `EXP-018` Baho (`D=14–15`) | `EXP-019` Chuqur Baho | PV (Asosiy Chiziq) |
| :--- | ---: | ---: | :--- |
| `1. a1a3` | `+122` (`D=14`) | **`+42` (`D=16`, `7.72M` tugun)** | `a1a3 d5c4 c1a2 c4d4` |
| `1. d1c2` | `+22` (`D=15`) | **`+22` (`D=15`, `4.76M`), `0` (`D=17` 4pc)** | `d1c2 d5d4 a1a3 b5c4` |
| `1. d2d3` | `0` (`D=15`) | — | `d2d3 a4a3 b1c2 a3a2 c1a2 d5d4` |
| `1. c1a2` | `0` (`D=14`) | — | `c1a2 b5c4 a2c3 d5d4 a1a3` |
| `1. b1a2` | `0` (`D=14`) | — | `b1a2 d5d4 a1b1` |
| `1. b1c2` | `0` (`D=15`) | — | `b1c2 a4a3 d2d3 a3a2` |
| `1. a1a2` | `0` (`D=15`) | — | `a1a2 a4a3 d2d3 d5d4 d1d2` |
| `1. c1d3` | `-332` (`D=15`) | — | `c1d3 b5d3 b1d3 c5d3` |
| `1. b1d3` | `-352` (`D=15`) | — | `b1d3 c5d3 a1a3 d3c1` |
| `1. c1b3` | `-454` (`D=15`) | — | `c1b3 c5b3 a1a2 a4a3` |
| `1. a1a4` | `-525` (`D=15`) | — | `a1a4 b5a4 b1c2 a5b5` |

---

## 4. Rasmiy Matematik Isbotlar (`EXP-019`, `results.csv` Verbatim)

### Teorema 1 (`EXP-019 Part B` — Qoralar Yuta Olmaydi, Oqlar Kamida Durangni Saqlaydi!):
- **`1. d2d3` → `ForceWin(Black)` = `Disproven`!**
  - Qidiruv tugunlari: `1,724,915` (`214,319` ta TB kesish, `16.10 s`).
  - **Mustaqil Tekshirilgan `TB-DAG` Sertifikati:** **`5,655` tugun**, **`tb_dag_ok = true` (`0` xato)** ([microchess_4x5_white_holds_draw.txt](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_white_holds_draw.txt)).
  - **Xulosa:** `Microchess 4×5` ning o'yin-nazariy qiymati endi qat'iy ravishda **$\text{Value} \in \{\text{Draw}, \text{White Wins}\}$** ga toraytirildi (`Black Wins` imkonsiz!).

### Teorema 2 (`EXP-019 Part C` — Oqlar Yuta Olmaydigan Ochilishlar, `ForceWin(W) = Disproven`):

| Yurish | Maqsad | Holat (`Status`) | Tugunlar | `TB Cutoffs` | `TB-DAG Nodes` | `TB-DAG OK` | Vaqt (ms) |
| :--- | :--- | :--- | ---: | ---: | ---: | :---: | ---: |
| `1. a1a4` | `ForceWin(W)` | **`Disproven`** | 1,331 | 151 | **77** | `true` | 2,599.8 |
| `1. b1d3` | `ForceWin(W)` | **`Disproven`** | 716,065 | 21,137 | **2,889** | `true` | 10,364.6 |
| `1. c1d3` | `ForceWin(W)` | **`Disproven`** | 724,085 | 44,233 | **3,283** | `true` | 11,106.6 |
| Qolgan 8 yurish | `ForceWin(W)` | `Timeout` (`25s`) | 2.19M–3.22M | 36k–365k | — | — | ~25,005 |

---

## 5. `EXP-020` — `31`-Qatlamli `5`-Donali TB + Evristik Prior `df-pn` (`results.csv` Verbatim)

- **`2–4`-donali baza:** `35` qatlam, **`2,866,548`** qonuniy holat (`9.23 MB`), `max_dtm = 58`, **`consistency_errors = 0`** (`714.0 ms`).
- **`5`-donali `31`-qatlamli yopilish (disk-kesh `data/tb/micro4x5/`):** `Layer A` (`23` ta piyodasiz/farzinlash nishoni, `dup01`/`dup12` qo'llab-quvvatlash bilan) + `Layer B` (`8` ta `1`-piyodali qatlam) = **`42,889,184`** qonuniy holat (`189.21 MB`), `max_dtm = 87`, **`consistency_errors = 0`** (`52,235.5 ms`).
- **8-Oqimli Ochilish Tekshiruvi (`ForceWin(W)`, `45 s`, `tt_bits = 20`, `use_heuristic_prior = true`):**

| Yurish | Holat (`Status`) | Tugunlar | `MN/s` | `TB Cutoffs` | `TB-DAG Nodes` | `TB-DAG OK` | Vaqt (ms) |
| :--- | :--- | ---: | ---: | ---: | ---: | :---: | ---: |
| `1. c1b3` | **`Disproven`** | 4,942,455 | 0.1601 | 489,914 | **6,011** | `true` | 30,872.73 |
| `1. b1a2` | `Timeout` | 8,660,992 | 0.1925 | 456,256 | 0 | `false` | 45,000.13 |
| `1. c1a2` | `Timeout` | 7,342,080 | 0.1631 | 996,686 | 0 | `false` | 45,006.68 |
| `1. d2d3` | `Timeout` | 8,927,232 | 0.1983 | 2,074,903 | 0 | `false` | 45,007.53 |
| `1. a1a2` | `Timeout` | 8,060,928 | 0.1791 | 424,560 | 0 | `false` | 45,002.35 |
| `1. b1c2` | `Timeout` | 7,532,544 | 0.1674 | 877,912 | 0 | `false` | 45,001.94 |
| `1. d1c2` | `Timeout` | 7,405,568 | 0.1646 | 338,739 | 0 | `false` | 45,002.38 |
| `1. a1a3` | `Timeout` | 8,847,360 | 0.1966 | 439,464 | 0 | `false` | 45,006.52 |

- **Sertifikat:** [microchess_4x5_open_c1b3.txt](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_open_c1b3.txt) (`0` soundness bug).
- **Jami yopilgan debyutlar (`EXP-019` + `EXP-020`):** **`4/11`** (`1. a1a4`, `1. b1d3`, `1. c1d3`, `1. c1b3` — barcha 4 ta qo'pol xato `ForceWin(W) = Disproven`), **`Value >= Draw`** (`1. d2d3`).

---

## 6. `EXP-021` — To'liq `73`-Qatlamli `5`-Donali TB + `df-pn(1+ε)` + 6-Oqimli Qatlamli `AND/OR` Yechim (`DRAW_PROVEN`)

- **To'liq yetishiladigan `<=5`-donali endshpil bazasi (`0` xato):**
  - `2–4`-donali: `35` qatlam, **`2,866,548`** qonuniy holat (`9.23 MB`), `max_dtm = 58`, **`consistency_errors = 0`** (`678.9 ms`).
  - `5`-donali (`46` ta `0`-piyodali + `24` ta `1`-piyodali + `3` ta `2`-piyodali): **`73` qatlam**, **`88,320,938`** qonuniy holat (`445.56 MB`), `max_dtm = 93`, **`consistency_errors = 0`** (disk-keshdan `302.6 ms` da yuklandi).
  - **Jami aniq baza:** **`108` qatlam, `91,187,486` holat (`454.79 MB`), `0` xato**.
- **Sanity benchmark (`1. c1b3 c5b3`, `df-pn(1+ε)` + `FxHash`):** **`Disproven`** in **`79,589` tugun (`241.5 ms`, `0.33 MN/s`, `10,773` TB kesish, `2,716` `TB-DAG` tugun `OK`)**.
- **Qolgan `7/7` muvozanatli debyut yopilishi (`results.csv` Verbatim):**

| Oqlar yurishi | Maqsad | Qora rad javobi | Holat (`Status`) | Batafsil | Tugunlar | `MN/s` | `TB Cutoffs` | `Sum TB-DAG` | `TB-DAG OK` | Vaqt (ms) |
| :--- | :--- | :--- | :--- | :--- | ---: | ---: | ---: | ---: | :---: | ---: |
| `1. d2d3` | `ForceWin(W)` | `1... a4a3` | **`Disproven`** | `all_9_disproven` | 1,180,790 | 1.0632 | 158,333 | **30,175** | `true` | 1,110.60 |
| `1. c1a2` | `ForceWin(W)` | `1... a4a3` | **`Disproven`** | `all_8_disproven_split` | 2,853,076 | 0.2343 | 278,458 | **57,349** | `true` | 12,176.40 |
| `1. b1a2` | `ForceWin(W)` | `1... b5c4` | **`Disproven`** | `all_8_disproven_split` | 1,095,148 | 0.1163 | 200,280 | **27,157** | `true` | 9,419.28 |
| `1. b1c2` | `ForceWin(W)` | `1... a4a3` | **`Disproven`** | `all_11_disproven` | 1,878,077 | 0.2477 | 202,398 | **40,549** | `true` | 7,580.89 |
| `1. a1a2` | `ForceWin(W)` | `1... a4a3` | **`Disproven`** | `all_10_disproven` | 567,108 | 0.1590 | 64,797 | **14,625** | `true` | 3,567.33 |
| `1. d1c2` | `ForceWin(W)` | `1... d5d4` | **`Disproven`** | `all_10_disproven_split` | 2,087,376 | 0.2921 | 260,791 | **39,678** | `true` | 7,147.13 |
| `1. a1a3` | `ForceWin(W)` | `1... b5c4` | **`Disproven`** | `all_14_disproven_split` | 4,696,067 | 0.2449 | 880,487 | **67,093** | `true` | 19,171.91 |

### Rasmiy Yakuniy Hukm (`1-Nishon`)
- **O'yin-nazariy qiymat:** **`Microchess 4×5` (`rbnk/p3/4/3P/RBNK w - - 0 1`) = `DRAW` (`1/2 – 1/2`, `BREAKTHROUGH`)!**
  - **Quyi chegara ($\text{Value} \ge \text{Draw}$):** `1. d2d3` → `ForceWin(Black) = Disproven` ([microchess_4x5_white_holds_draw.txt](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_white_holds_draw.txt)).
  - **Yuqori chegara ($\text{Value} \le \text{Draw}$):** Barcha **`11/11`** qonuniy Oq debyut yurishida `ForceWin(White) = Disproven` (`0` soundness xato).
- **Bosh yakuniy sertifikat:** [microchess_4x5_MASTER_SOLVE.txt](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_MASTER_SOLVE.txt), shuningdek [EXP-021 results.csv](file:///c:/Shaxmat%20yechimi/data/runs/EXP-021_microchess_4x5_pass5/results.csv) va [EXP-018..022 jsonl](file:///c:/Shaxmat%20yechimi/data/experiments.jsonl).

---

## 7. `EXP-022` — To'liq `.dag` Sertifikat Eksporti va Mustaqil `microchess-verify` Auditi

- **To'liq maqola va barcha jadvallar:** [MICROCHESS_4X5_PROOF_PAPER.md](file:///c:/Shaxmat%20yechimi/docs/MICROCHESS_4X5_PROOF_PAPER.md)
- **Disk kesh (`108` `.tb` fayl):** `2–4`-donali `35` ta + `5`-donali `73` ta = **`108` ta `.tb`** (`data/tb/micro4x5/`).
- **Eksport qilingan sertifikatlar:**
  - `WHITE_HOLDS_DRAW` (`1. d2d3`): `2,991` tugun (`64,939 B`), `sha256=f23c5edbc5b9385fb4922d8fd4ca31b0c9564258406a35e3369347f34125c73f`.
  - `BLACK_HOLDS_DRAW` (barcha `11/11` Oq debyutlar): `285,143` tugun (`7,548,074 B`), `sha256=ed760f74f00b4247711b49df2283fa8c7bfd9948ea417145f1b9b928f7fc9671`.
- **Mustaqil verifikator (`cargo run --release -p microchess-verify`):** **`INDEPENDENTLY_VERIFIED_DRAW_PROVEN`** (`18,720.9 ms`, `0` xato).
- **Workspace verifikatsiyasi (`cargo test --workspace`):** **`35/35` test o'tgan (`0` xato, `0` ogohlantirish)**.
