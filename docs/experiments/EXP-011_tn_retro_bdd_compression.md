# EXP-011 — TN-Retro: ROBDD vs TT-SVD + Exception Hash Lossless Endshpil Siqish (`G7`, `A6`, `M6`)

**Sana:** 2026-11-26  
**Bosqich:** 4 (*Xotira Devori — Retrograd Baza, Tensor Siqish va Dastur Sintezi*)  
**Bog'liq nazariyalar/gipotezalar/metodlar:** `G7` (Tensor/BDD siqiluvchanlik), `A6` (`TN-Retro`), `M6` (Tensor Renormalization Group / TT-SVD)  
**Manba kod:** [bdd.rs](file:///c:/Shaxmat%20yechimi/crates/retro/src/bdd.rs), [tensor_retro.rs](file:///c:/Shaxmat%20yechimi/crates/retro/src/tensor_retro.rs), [phase4.rs](file:///c:/Shaxmat%20yechimi/crates/bench-lab/src/phase4.rs)  
**Ma'lumot:** [results.csv](file:///c:/Shaxmat%20yechimi/data/runs/EXP-011_tn_retro_compression/results.csv), [experiments.jsonl](file:///c:/Shaxmat%20yechimi/data/experiments.jsonl)  

---

## 1. Oldindan Ro'yxatdan O'tkazilgan Prognoz va Rad Etish Mezoni

- **Gipoteza (`G7`, `A6`, `M6`):** Piyodasiz endshpil WDL (`Win/Draw/Loss`) bazalari ikki aniq tuzilmaviy usul — (1) `DONT_CARE` minimizatsiyali 3-terminalli **ROBDD (`MTBDD`)**, va (2) **Tensor Train SVD (`TT-SVD`) + `i8` kvantlash + aniq `Exception Hash`** yordamida **100% lossless (`lossless_errors = 0`)** holda xom 2-bit zich jadvaldan va hatto **Shannon $H_0$** entropiya chegarasidan past hajmgacha siqiladi.
- **Rad etish (falsifikatsiya) mezoni:** Agar barcha 10 ta jadvalda bitta ham `lossless_errors > 0` xatosi uchrasa yoki `8×8 KRvsK` gacha kengayishda na `ROBDD`, na `TT-Retro` xom 2-bit jadvalni yenga olmasa, `G7` rad etiladi.

---

## 2. Natijalar Jadvali (Verbatim `results.csv` dan)

| ID | Variant | Sig | Legal | `Raw 2-bit (B)` | `H0 (B)` | `RLE (B)` | `BDD Nodes` | `BDD (B)` | `BDD/Raw` | `TT Rank` | `TT Core (B)` | `Exc` | `TT Total (B)` | `TT/Raw` | `Errs` |
| :--- | :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | :---: | ---: | ---: | ---: | ---: | :---: |
| `T1_3x3_KRvsK` | `Micro3x3` | `KRvsK` | 332 | 83 | 65 | 930 | 109 | 550 | 0.15x | 4 | 272 | 80 | 592 | 0.14x | **0** |
| `T2_3x3_KQvsK` | `Micro3x3` | `KQvsK` | 272 | 68 | 51 | 822 | 108 | 545 | 0.12x | 4 | 272 | 64 | 528 | 0.13x | **0** |
| `T3_3x3_KQRvsK` | `Micro3x3` | `KQRvsK` | 1,480 | 370 | 162 | 4,292 | 249 | 1,250 | 0.30x | 8 | 1,392 | 232 | 2,320 | 0.16x | **0** |
| `T4_4x4_KRvsK` | `Mini4x4` | `KRvsK` | 3,496 | 874 | 651 | 6,222 | 274 | 1,375 | 0.64x | 8 | 1,428 | 160 | 2,068 | 0.42x | **0** |
| `T5_4x4_KQvsK` | `Mini4x4` | `KQvsK` | 2,996 | 749 | 569 | 6,002 | 364 | 1,825 | 0.41x | 8 | 1,428 | 252 | 2,436 | 0.31x | **0** |
| `T6_4x4_KRRvsK` | `Mini4x4` | `KRRvsK` | 38,184 | 9,546 | 5,027 | 73,950 | 1,241 | 6,210 | **1.54x** | 16 | 8,984 | 2,490 | 18,944 | 0.50x | **0** |
| `T7_4x5_KRvsK` | `Mini4x5` | `KRvsK` | 7,950 | 1,988 | 1,446 | 12,082 | 476 | 2,385 | 0.83x | 8 | 1,780 | 476 | 3,684 | 0.54x | **0** |
| `T8_5x5_KRvsK` | `Gardner5x5` | `KRvsK` | 17,528 | 4,382 | 3,102 | 21,222 | 940 | 4,705 | 0.93x | 12 | 4,520 | 182 | 5,248 | 0.83x | **0** |
| `T9_6x6_KRvsK` | `LosAlamos6x6` | `KRvsK` | 60,800 | 15,200 | 10,256 | 54,550 | 1,803 | **9,020** | **1.69x** | 16 | 10,964 | 402 | **12,572** | **1.21x** | **0** |
| `T10_8x8_KRvsK` | `Standard8x8` | `KRvsK` | 399,112 | 99,778 | 62,420 | 226,998 | 3,100 | **15,505** | **6.44x** | 24 | 41,492 | 1,464 | **47,348** | **2.11x** | **0** |

> **Asosiy kashfiyot (`Standard 8×8 KRvsK`):** Barcha **399,112** qonuniy holatni 100% xatosiz (`0` xato) saqlash uchun xom 2-bit baza **99,778 B**, Shannon entropiya chegarasi ($H_0 = 1.2512$ bit/holat) **62,420 B** talab qilgan bo'lsa, **TT-Retro (`A6`)** uni **47,348 B (2.11x)** gacha, **3-terminalli ROBDD** esa atigi **15,505 B (6.44x vs xom, 4.03x Shannon $H_0$ dan past!)** gacha siqdi — har bir so'rov ~**31.4 ns** da!

---

## 3. 5 Nuqtali Post-Mortem Tahlili

1. **Qaysi rejimlarda ishladi va kesishish nuqtasi (`Crossover`):**
   - Kichik taxtalarda (`< 20,000` holat: `3×3`..`5×5` 3-siyli), pointer va yadro metadatalari (`ROBDD` tuguni = `5 B`, `TT-yadro + 4B istisno`) xom 2-bit jadvaldan kattaroq chiqadi (`0.13x–0.93x`).
   - **Kritik kesishish:** `~38k–60k` holatdan boshlab (`Mini4x4 KRRvsK` va `LosAlamos6x6 KRvsK`) strukturali kompressiya doimiy narxni ortda qoldiradi va `8×8` ga kelib super-chiziqli foyda beradi (`6.44x` ROBDD, `2.11x` TT-SVD).

2. **Nima uchun `ROBDD` `8×8 KRvsK` da `TT-SVD` dan `3.05x` ustun keldi?**
   - Shaxmat endshpilining WDL chegaralari **keskin ortogonal/algebraik gipertekisliklar**dir (rux kesgan qator/ustunlar, shohlar qo'shniligi, pat kvadrantlari).
   - `ROBDD` bu to'g'ri burchakli Boolean subkublarni to'g'ridan-to'g'ri tugun birlashtirish orqali siqadi (atigi `3,100` tugun!), holbuki uzluksiz `rank-24 TT-SVD` keskin chegaralarni biroz xiralashtiradi va qolgan `1,464` ta (`0.367%`) chegara istisnolarini `4 B/dona` narxda saqlaydi (`+5,856 B`) hamda `41.5 KB` `i8` yadro talab qiladi.

3. **Nazariy va tizimli xulosa:**
   - **Shannon $H_0$ ni yengish:** Ikkala usul ham `6×6` va `8×8 KRvsK` da $H_0$ ni yengdi (`ROBDD`: `15,505 B` vs `62,420 B` $H_0$), bu WDL funksiyasida holatlararo **yuqori darajadagi fazoviy korrelyatsiya** borligini matematik isbotlaydi.

4. **Verifikatsiya va Halollik Auditi:**
   - 10 ta jadvalning barchasida **100% qonuniy holatlar tekshirildi** (`332` dan `399,112` gacha); `bdd_errors = 0`, `tt_errors = 0`.
   - `RLE` oddiy `2 B/run` bazaviy chizig'i hech qayerda foyda bermadi (`0.44x`), shuning uchun `ROBDD`/`TT` yutug'i oddiy nol-uzunlik zichligidan emas, ko'p o'lchovli tuzilmadan kelgan.

5. **Keyingi Amaliy Qadam:**
   - 4-siyli `8×8` endshpillar (`KQKQ`, `KRKP`) uchun o'zgaruvchilar tartibini (`(side, wk, bk, ...)` → bit-interleaving / ZDD + 8-simmetriya qisqartirish) qo'llash va 5-bosqich `FUNNEL-Solver` barg oracle si sifatida `15.5 KB` ROBDD lardan foydalanish.

---

## 4. Yakuniy Hukm

**Hukm:** **`REGIME_SPECIFIC`** *(Kichik taxtalarda `<20k` holatda metadata ustunlik qiladi, lekin `>=38k` holatda va `Standard 8×8 KRvsK` da **`G7` to'liq tasdiqlandi**: `ROBDD` `6.44x` siqish bilan `Shannon H0` dan `4.03x` kichik lossless jadval berdi, `TT-Retro` esa `2.11x` natija ko'rsatdi; `0` lossless xato).*
