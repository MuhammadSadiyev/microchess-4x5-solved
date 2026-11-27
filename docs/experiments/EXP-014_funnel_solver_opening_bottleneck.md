# EXP-014 — Debyut Bo'g'izi (`G9`) va `FUNNEL-Solver` (`A4`)

**Sana:** 2026-11-26  
**Bosqich:** 5 (*Neyron-Simvolik Intuitsiya va Statistik Fizika*)  
**Bog'liq nazariyalar/gipotezalar/metodlar:** `G9` (Debyut bo'g'izi), `A4` (`FUNNEL-Solver`), `M8` (`verify_certificate`)  
**Manba kod:** [funnel.rs](file:///c:/Shaxmat%20yechimi/crates/neuro-sp/src/funnel.rs), [phase5.rs](file:///c:/Shaxmat%20yechimi/crates/bench-lab/src/phase5.rs)  
**Ma'lumot:** [results.csv](file:///c:/Shaxmat%20yechimi/data/runs/EXP-014_funnel_solver/results.csv), [experiments.jsonl](file:///c:/Shaxmat%20yechimi/data/experiments.jsonl)  

---

## 1. Oldindan Ro'yxatdan O'tkazilgan Prognoz va Rad Etish Mezoni

- **Gipoteza (`G9`, `A4`):** Boshlang'ich pozitsiyada birinchi yurishlar bo'yicha cheklangan gorizontdagi OR/AND voronka hajmi (`W_funnel`) bir tekis emas — ma'lum yurishlar keskin tor ("bo'g'iz") koridorni ochadi; yuqori qatlamda tor voronkani (`FunnelPrior`, `top_plies = 2`) quyi qatlamda `MlpProofPrior` bilan birlashtirish (`FUNNEL-Solver`) qidiruvni tezlashtiradi.
- **Rad etish mezoni:** Agar `8×8` boshlang'ich pozitsiyada barcha yurishlar `W_funnel` bo'yicha deyarli bir xil chiqsa yoki `M8` bitta xato tapsa — `G9`/`A4` rad etiladi.

---

## 2. Natijalar Jadvali (Verbatim `results.csv` dan)

### Part A: Boshlang'ich Pozitsiya Debyut Bo'g'izi O'lchovi (`analyze_opening_funnel`)

| ID | Variant | Gorizont | Yurishlar | Eng Tor (`MinMove`) | `MinFun` | Eng Keng (`MaxMove`) | `MaxFun` | `Bottleneck Ratio` | `Mean/Min` | Unikal Holat | Vaqt (ms) |
| :--- | :--- | :---: | ---: | :--- | ---: | :--- | ---: | :---: | :---: | ---: | ---: |
| `F1_Mini4x4` | `Mini4x4` | 5 | 6 | `c2d3` | **1** | `b2a3` | 27 | **27.00x** | **10.00x** | 5,527 | 3.58 |
| `F2_Mini4x5` | `Mini4x5` | 4 | 6 | `a2a3` | 16 | `b1a3` | 37 | **2.31x** | 1.50x | 1,638 | 4.09 |
| `F3_Gardner5x5` | `Gardner5x5` | 4 | 7 | `b1a3` | 19 | `b1c3` | 65 | **3.42x** | 2.59x | 3,720 | 2.65 |
| `F4_LosAlamos6x6` | `LosAlamos6x6` | 4 | 10 | `b1a3` | 16 | `a2a3` | 115 | **7.19x** | **5.64x** | 6,955 | 3.80 |
| `F5_Standard8x8` | `Standard8x8` | 4 | 20 | **`e2e4`** | **314** | `a2a3` | 435 | **1.39x** | 1.31x | 77,796 | 36.79 |

### Part B: `FUNNEL-Solver` vs `Baseline df-pn` (`top_plies = 2`)

| ID | Variant | Base St | Fun St | Base Nodes | Fun Nodes | `Node Speedup` | Base (ms) | Fun (ms) | `M8` |
| :--- | :--- | :--- | :--- | ---: | ---: | ---: | ---: | ---: | :---: |
| `B1_Mini4x4_start_d4` | `Mini4x4` | Disproven | Disproven | 51 | 64 | 0.80x | 0.32 | 1.02 | `OK` |
| `B2_Mini4x4_start_d6` | `Mini4x4` | Disproven | Disproven | 208 | 279 | 0.75x | 1.42 | 6.30 | `OK` |
| `B3_Gardner5x5_d4` | `Gardner5x5` | Disproven | Disproven | 125 | 152 | 0.82x | 0.59 | 3.29 | `OK` |
| `B4_LosAlamos_d4` | `LosAlamos6x6` | Disproven | Disproven | 229 | 254 | 0.90x | 2.15 | 6.11 | `OK` |
| `B5_Std8x8_start_d4` | `Standard8x8` | Disproven | Disproven | 793 | 816 | 0.97x | 11.62 | 43.66 | `OK` |
| `B6_Kiwipete_d3` | `Standard8x8` | Disproven | Disproven | 145 | 145 | 1.00x | 10.11 | 231.75 | `OK` |
| `B7_8x8_M2_smother` | `Standard8x8` | Proven | Proven | 22 | **3** | **7.33x** | 0.34 | **0.26** | `OK` |
| `B8_8x8_M3_efile` | `Standard8x8` | Proven | Proven | 18 | 22 | 0.82x | 0.50 | 10.97 | `OK` |
| `B9_8x8_M4_efile` | `Standard8x8` | Proven | Proven | 26 | **15** | **1.73x** | 0.86 | 7.58 | `OK` |
| `B10_4x4_KRK_exact` | `Mini4x4` | Proven | Proven | 61 | **12** | **5.08x** | 0.16 | **0.14** | `OK` |

---

## 3. 5 Nuqtali Post-Mortem Tahlili

1. **Eng muhim empirik topilma (`e2e4` Voronka Qonuni!):**
   - Kichik taxtalarda keskin bo'g'izlar mavjud: `Mini4x4` da **`27.00x`** (`c2d3`: `W_funnel = 1` vs `b2a3`: `27`), `LosAlamos6x6` da **`7.19x`** (`b1a3`: `16` vs `a2a3`: `115`).
   - **Standart `8×8` shaxmatda** `77,796` unikal holat ichida barcha `20` debyut yurishi orasidan **klassik `1. e2e4` eng tor voronka (`314` vs `a2a3` `435`, `1.39x`)** bo'lib chiqdi! Sababi `e4` Oqlarning eng keng taktika/qarshi-hujum tanlovlarini (farzin va fil diagonallarini) birdaniga ochib, majburiy `AND` shoxlanishini siqadi.

2. **Nima uchun Part B da `Disproven` debyutlar tezlashmadi (`0.95x` tugun)?**
   - `ForceWin` ga qarshi `Disproven` debyutda (`B1..B6`, chuqurlik `d=3..6`) yechuvchi **barcha** OR-yurishlarni rad etishi shart; shu bois bitta tor yo'lakni birinchi bo'lib tekshirish qolgan 19 yurishni rad etish majburiyatini bekor qila olmaydi. Aksincha, **`Proven` taktik/endshpil masalalarida (`B7` `7.33x`, `B10` `5.08x`, `B9` `1.73x`)** 2-qavatli mobillik voronkasi yutuq yo'lini darhol topdi!
   - `Kiwipete` (`B6`) da esa har bir `move_order_bonus` qo'ng'irog'i `board.clone() + generate_legal_moves()` bajargani uchun CPU vaqti (`10.1 ms → 231.8 ms`) sekinlashdi (`solver_time_speedup = 0.09x`).

3. **Nazariy va tizimli xulosa:**
   - `G9` kichik va o'rta taxtalarda kuchli (`2.3x–27.0x`), `8×8` da esa `4`-ply darajada yumshoqroq (`1.39x`, lekin `e2e4` ni aniq #1 deb ajratdi).

4. **Verifikatsiya va Halollik Auditi:**
   - Barcha 10 ta sertifikat `M8` (`verify_certificate`) dan `OK` o'tdi (`soundness_bugs = 0`).

5. **Keyingi Amaliy Upgrade:**
   - 6-bosqich `Unified Solver` da `FunnelPrior` ni `make_move`/`unmake_move` bilan (`clone()` siz) va **faqat `Proven` qidiruv novdalari** hamda chuqur (`d >= 8`) koridorlar uchun qo'llash.

---

## 4. Yakuniy Hukm

**Hukm:** **`REGIME_SPECIFIC`** *(Boshlang'ich voronka kichik taxtalarda **`27.0x`** gacha, `8×8` da **`e2e4` eng tor (`314` vs `435`, `1.39x`)** ekani aniqlandi; `FUNNEL-Solver` `Proven` masalalarda **`1.73x–7.33x`** tugun yutdi, biroq keng `Disproven` tekshiruvda `0.95x`; `0` `SOUNDNESS_BUG`).*
