# EXP-015 — `Tropical-SP` Survey Propagation va "Muzlagan Yurishlar" (`A8`, `M7`)

**Sana:** 2026-11-26  
**Bosqich:** 5 (*Neyron-Simvolik Intuitsiya va Statistik Fizika*)  
**Bog'liq nazariyalar/gipotezalar/metodlar:** `A8` (`Tropical-SP`), `M7` (`Survey Propagation` — spin shishalari statistik fizikasi), `M8` (`verify_certificate`)  
**Manba kod:** [tropical_sp.rs](file:///c:/Shaxmat%20yechimi/crates/neuro-sp/src/tropical_sp.rs), [phase5.rs](file:///c:/Shaxmat%20yechimi/crates/bench-lab/src/phase5.rs)  
**Ma'lumot:** [results.csv](file:///c:/Shaxmat%20yechimi/data/runs/EXP-015_tropical_sp/results.csv), [experiments.jsonl](file:///c:/Shaxmat%20yechimi/data/experiments.jsonl)  

---

## 1. Oldindan Ro'yxatdan O'tkazilgan Prognoz va Rad Etish Mezoni

- **Gipoteza (`A8`, `M7`):** Shaxmat holat grafigida 3-holatli kavitiya so'rovi $(\eta_W, \eta_L, \eta_*)$ (bunda `*` — "Joker" siklik durang fazasi) va tropik masofa potensiali $(h_W, h_L)$ birgalikda iterativ tarqatilganda, hech qanday retrograd yorliqlarni ko'rmasdan WDL ni tiklaydi, majburiy ("muzlagan") yurishlarni ajratadi (`precision >= 95%`), va lokal `LocalSpPrior` jonli `df-pn` tugunlarini kamaytiradi.
- **Rad etish mezoni:** Agar SP WDL aniqligi `< 90%`, muzlagan yurishlar aniqligi `< 95%` chiqsa yoki `M8` bitta xato topsa — metod rad etiladi.

---

## 2. Natijalar Jadvali (Verbatim `results.csv` dan)

### Part A: `Tropical-SP` Faza Diagrammasi va Muzlagan Yurishlar Aniqligi (`8` ta to'liq graf)

| ID | Variant | Holatlar | Iteratsiya | Barqaror (`Conv`) | `WDL Acc` | `Joker %` | `Frozen N` | `Frozen Prec` | Vaqt (ms) |
| :--- | :--- | ---: | :---: | :---: | ---: | ---: | ---: | ---: | ---: |
| `SP1_3x3_KRK` | `Micro3x3` | 356 | 7 | YES | **100.00%** | 32.58% | 8 | **100.00%** | 0.04 |
| `SP2_3x4_KRK` | `Micro3x4` | 1,204 | 11 | YES | **100.00%** | 26.41% | 8 | **100.00%** | 0.19 |
| `SP3_4x4_KRK` | `Mini4x4` | 3,636 | 15 | YES | **100.00%** | 21.12% | 0 | 100.00% | 0.85 |
| `SP4_4x4_KQK` | `Mini4x4` | 3,152 | 9 | YES | **100.00%** | 28.55% | 0 | 100.00% | 0.39 |
| `SP5_4x5_KRK` | `Mini4x5` | 8,200 | 19 | YES | **100.00%** | 17.78% | 0 | 100.00% | 3.09 |
| `SP6_5x5_KRK` | `Gardner5x5` | 17,960 | 21 | YES | **100.00%** | 14.81% | 0 | 100.00% | 11.32 |
| `SP7_4x4_KPK_Win` | `Mini4x4` | 7,337 | 21 | YES | **100.00%** | 25.45% | 29 | **100.00%** | 3.70 |
| `SP8_4x4_KPK_Draw` | `Mini4x4` | 7,337 | 21 | YES | **99.50%** | 0.50% | **886** | **100.00%** | 5.69 |
| **Umumiy** | — | **49,182** | 7–21 | **8/8 YES** | **99.94%** | — | **931** | **100.00% (`931/931`)** | — |

### Part B: Jonli `LocalSpPrior df-pn` vs `Baseline df-pn`

| ID | Variant | Base St | SP St | Base Nodes | SP Nodes | `Node Speedup` | Base (ms) | SP (ms) | `M8` |
| :--- | :--- | :--- | :--- | ---: | ---: | ---: | ---: | ---: | :---: |
| `L1_8x8_M2_backrank` | `Standard8x8` | Proven | Proven | 17 | **3** | **5.67x** | 0.36 | 4.09 | `OK` |
| `L2_8x8_M2_smother` | `Standard8x8` | Proven | Proven | 22 | **3** | **7.33x** | 0.34 | 3.52 | `OK` |
| `L3_8x8_M3_efile` | `Standard8x8` | Proven | Proven | 18 | **5** | **3.60x** | 0.73 | 6.25 | `OK` |
| `L4_8x8_M4_efile` | `Standard8x8` | Proven | Proven | 26 | **7** | **3.71x** | 0.80 | 13.01 | `OK` |
| `L5_8x8_KQK_m2` | `Standard8x8` | Proven | Proven | 10 | **3** | **3.33x** | 0.05 | 0.84 | `OK` |
| `L6_8x8_KRK_m2` | `Standard8x8` | Proven | Proven | 11 | **3** | **3.67x** | 0.04 | 0.80 | `OK` |
| `L7_8x8_KPK_win` | `Standard8x8` | Proven | Proven | 46 | **4** | **11.50x** | 0.14 | 0.20 | `OK` |
| `L8_4x4_KRK_exact` | `Mini4x4` | Proven | Proven | 61 | 61 | 1.00x | 0.15 | 0.38 | `OK` |
| **Umumiy** | — | 8/8 | 8/8 | 211 | **89** | **2.37x** | 2.61 | 29.09 | **0 bug** |

---

## 3. 5 Nuqtali Post-Mortem Tahlili

1. **Tarixiy muvaffaqiyat (Part A — Graf darajasida `Tropical-SP`):**
   - Faqat terminal barglarga qarab, **hech qanday retrograd natija ko'rmasdan**, `Tropical-SP` 8 ta grafning barchasida **7–21 iteratsiyada (`0.04–11.3 ms`)** barqarorlashib, **49,182 holatda `99.94%` o'rtacha WDL aniqligini** (7/8 grafda **100.00%**) berdi!
   - **Spin-shisha Joker (`*`) va Durang aynan mosligi:** Siklik duranglar tabiiy ravishda $\eta_* \approx 1.0$ **Joker fazasiga** yig'ildi (`KRK` da `14.8%–32.6%`), va **931 ta** ajratilgan majburiy ("muzlagan") yurishdan **931 tasi (`100.00%`)** retrograd etalon bilan 100% mos chiqdi!
   - *Kalit kashfiyot:* Dastlab `Draw` barglari ($\text{stalemate}/\text{insufficient}$) noto'g'ri $\eta_L = 1$ ga qo'yilganda aniqlik `78.9%` ga tushgan edi; `ForceWin` ostida terminal `Draw` ni haqiqiy **Joker `(0, 0, 1)`** ga o'tkazish aniqlikni bir zarbada **`100.00%`** ga ko'tardi!

2. **Nima uchun Jonli `LocalSpPrior` vaqt bo'yicha sekin (`2.37x` tugun vs `0.09x` vaqt)?**
   - Part B da **`LocalSpPrior`** barcha `8×8` taktik/endshpil masalalarida tugunlarni **`3.33x–11.50x`** (umumiy **`2.37x`**) qisqartirdi (`46 → 4`, `22 → 3`, `17 → 3`), biroq har bir `init_pn_dn` chaqirig'ida `depth=2` gacha `48` ta `Board` klonlash va `HashMap` ajratish CPU vaqtini (`2.61 ms → 29.09 ms`) `11x` oshirdi — ya'ni klassik **`ALGO_PASS_IMPL_SLOW`** manzarasi!

3. **Nazariy xulosa (`M7` va `A8`):**
   - Statistik fizikadagi Survey Propagation shaxmat siklik AND/OR graflarida ishlaydi — ayniqsa **muzlagan himoya yurishlarini (`SP8_4x4_KPK_Draw`: `886/886 = 100%`)** aniqlashda beqiyos.

4. **Verifikatsiya va Halollik Auditi:**
   - Barcha 8 ta jonli qidiruv sertifikati `M8` (`verify_certificate`) dan `OK` o'tdi (`soundness_bugs = 0`).

5. **Keyingi Amaliy Upgrade (6-bosqich):**
   - `Tropical-SP` ni offlayn/kvantlangan graf old-qayta ishlovi (pre-solver) sifatida saqlab, jonli `LocalSpPrior` ni `clone()`+`HashMap` siz stack-based `make_move`/`unmake_move` + `top_plies <= 2` ga cheklash orqali **`2.37x` tugun yutug'ini haqiqiy devor-soati tezlanishiga** aylantirish.

---

## 4. Yakuniy Hukm

**Hukm:** **`REGIME_SPECIFIC`** *(To'liq grafda `M7`/`A8` **`99.94%` WDL aniqligi va `100.00%` (`931/931`) muzlagan yurish aniqligi** bilan yorqin ishladi; jonli `df-pn` da tugunlarni **`2.37x` (`11.50x` gacha)** kesdi, lekin `Board` klonlash tufayli CPU vaqti `0.09x` (`ALGO_PASS_IMPL_SLOW` xarakterli); `0` `SOUNDNESS_BUG`).*
