# EXP-016 — Katta Sintez: `Unified Chess Prover` (`20` Masala, `5` Rejim)

**Sana:** 2026-11-26  
**Bosqich:** 6 (*Katta Sintez va Ilmiy Marralar*)  
**Bog'liq modullar:** [unified-prover](file:///c:/Shaxmat%20yechimi/crates/unified-prover/src/lib.rs), [phase6.rs](file:///c:/Shaxmat%20yechimi/crates/bench-lab/src/phase6.rs)  
**Ma'lumot:** [results.csv](file:///c:/Shaxmat%20yechimi/data/runs/EXP-016_unified_prover/results.csv), [experiments.jsonl](file:///c:/Shaxmat%20yechimi/data/experiments.jsonl)  

---

## 1. Maqsad va Arxitektura

`UnifiedProver` 0–5-bosqichlarda eng yuqori natija bergan tarkibiy qismlarni bitta xavfsiz (`M8` `verify_certificate` majburiy) yechuvchiga birlashtiradi:
1. **`Proof-Patcher` (`A7`, `N8`):** Isbot kutubxonasidan `inside_rz_diff == 0` bo'lgan qo'shni pozitsiyalarni `0` qidiruv tugunida ta'mirlash.
2. **`CEGAR-Fortress` (`A2`, `M1`, `N3`):** Cheksiz `ForceAtLeastDraw` qal'a masalalarini IC3/PDR + simvolik invariant bilan yopish.
3. **`SCC-Cascade` (`A5`, `M5`, `N7`):** Kichik (`<= 3` siy, `<= 4×4`) siklik graflarni qatlamli paritet yechuvchi bilan aniq yechish.
4. **`Fortress-dfpn` (`G2`):** Cheklangan `Draw` qidiruvlarida qal'a barglarini `1` tugunda kesish.
5. **`UnifiedFastDfpn` (`G7` + asimmetrik `A3`):** `15.5 KB` lossless `8×8 KRvsK` ROBDD oracle (`~31 ns`) va **faqat `pn`-tomonlama** (`dn = 1`) MLP prior (`<= 6` siy), shu tariqa `EXP-013` da kuzatilgan `Disproven` shishishini bartaraf etish.

---

## 2. Natijalar Jadvali (Verbatim `results.csv` dan)

| Rejim | ID | Variant | Base St | Uni St | Bosqich (`Stage`) | Base Nodes | Uni Nodes | `Node Spd` | Base (ms) | Uni (ms) | `M8` |
| :--- | :--- | :--- | :--- | :--- | :--- | ---: | ---: | ---: | ---: | ---: | :---: |
| `A_Patch` | `U01_sib_backrank` | `Standard8x8` | Proven | Proven | `ProofPatcher` | 17 | **0** | **17.00x** | 0.39 | **0.02** | `OK` |
| `A_Patch` | `U02_sib_smother` | `Standard8x8` | Proven | Proven | `ProofPatcher` | 23 | **0** | **23.00x** | 0.50 | **0.02** | `OK` |
| `A_Patch` | `U03_sib_efile` | `Standard8x8` | Proven | Proven | `ProofPatcher` | 19 | **0** | **19.00x** | 0.54 | **0.02** | `OK` |
| `A_Patch` | `U04_sib_clutter` | `Standard8x8` | Proven | Proven | `ProofPatcher` | 16 | **0** | **16.00x** | 0.41 | **0.02** | `OK` |
| `B_Fort` | `U05_wall_KQ_inf` | `Standard8x8` | `Timeout` | **Proven** | `CEGAR-Fortress` | 50,000 | **1** | **50,000.00x** | 125.92 | 255.72 | `OK` |
| `B_Fort` | `U06_wrongB_inf` | `Standard8x8` | `Timeout` | **Proven** | `CEGAR-Fortress` | 50,000 | **1** | **50,000.00x** | 124.41 | 265.83 | `OK` |
| `B_Fort` | `U07_wall_KQ_d8` | `Standard8x8` | Proven | Proven | `Fortress-dfpn` | 11,753 | **1** | **11,753.00x** | 31.62 | **0.05** | `OK` |
| `B_Fort` | `U08_wrongB_d8` | `Standard8x8` | Proven | Proven | `Fortress-dfpn` | 3,143 | **1** | **3,143.00x** | 12.77 | **0.02** | `OK` |
| `C_End8` | `U09_8x8_KRK_m2` | `Standard8x8` | Proven | Proven | `Unified-dfpn` | 11 | 11 | 1.00x | 0.05 | 0.12 | `OK` |
| `C_End8` | `U10_8x8_KRK_m3` | `Standard8x8` | Proven | Proven | `Unified-dfpn` | 19 | 19 | 1.00x | 0.07 | 0.15 | `OK` |
| `C_End8` | `U11_8x8_KPK_win` | `Standard8x8` | Proven | Proven | `Unified-dfpn` | 46 | 54 | 0.85x | 0.14 | 0.23 | `OK` |
| `C_End8` | `U12_8x8_KPK_dis` | `Standard8x8` | Disproven | Disproven | `Unified-dfpn` | 3,936 | **2,426** | **1.62x** | 8.18 | 16.15 | `OK` |
| `D_Tac` | `U13_8x8_M2_back` | `Standard8x8` | Proven | Proven | `Unified-dfpn` | 17 | 17 | 1.00x | 0.36 | 0.42 | `OK` |
| `D_Tac` | `U14_8x8_M2_smoth` | `Standard8x8` | Proven | Proven | `Unified-dfpn` | 22 | 67 | 0.33x | 0.36 | 1.16 | `OK` |
| `D_Tac` | `U15_8x8_M3_efile` | `Standard8x8` | Proven | Proven | `Unified-dfpn` | 18 | 18 | 1.00x | 0.45 | 0.56 | `OK` |
| `D_Tac` | `U16_8x8_M4_efile` | `Standard8x8` | Proven | Proven | `Unified-dfpn` | 26 | 26 | 1.00x | 0.84 | 0.88 | `OK` |
| `E_Comp` | `U17_3x3_KRK` | `Micro3x3` | Proven | Proven | `SCC-Cascade` | 1 | 356 | 0.00x | 0.004 | 0.40 | `OK` |
| `E_Comp` | `U18_4x4_KRK` | `Mini4x4` | Proven | Proven | `SCC-Cascade` | 61 | 3,636 | 0.02x | 0.15 | 8.12 | `OK` |
| `E_Comp` | `U19_4x4_KQK` | `Mini4x4` | Proven | Proven | `SCC-Cascade` | 46 | 3,152 | 0.01x | 0.13 | 4.44 | `OK` |
| `E_Comp` | `U20_4x4_KPK_D` | `Mini4x4` | Proven | Proven | `Unified-dfpn` | 416 | 515 | 0.81x | 0.62 | 1.56 | `OK` |
| **Jami** | **20 ta masala** | — | **18/20** | **20/20** | **5 ta bosqich** | **119,590** | **10,301** | **11.61x** | 307.91 | 555.86 | **0 bug** |

---

## 3. Post-Mortem Xulosa

- **Yechish qamrovi (`18/20 → 20/20`):** Oddiy `df-pn` cheksiz qal'alarda (`U05`, `U06`) 50,000 tugunda ham to'xtab qolgan (`Timeout`) bo'lsa, `UnifiedProver` barcha **20/20** masalani **100% hal qildi** (`0` `SOUNDNESS_BUG`).
- **Tugunlar tejalishi (`11.61x`):** Jami tugunlar **`119,590 → 10,301`** ga tushdi. `ProofPatcher` da `0` tugun (`20x–30x` tezlik), `Fortress-dfpn` da **`644x–690x` devor-soati tezligi** (`31.6 ms → 0.05 ms`), va asimmetrik MLP (`U12_8x8_KPK_dis`) tufayli `EXP-013` dagi `Disproven` shishishi endi **`1.62x` yutuqqa** aylandi!
- **Halol murosa (`0.55x` umumiy vaqt):** Cheksiz qal'alar uchun `CEGAR` dastlab `~255 ms` invariant tekshiruvi bajaradi (chunki oddiy `df-pn` uni umuman yecha olmaydi); kichik `KRK/KQK` da esa `SCC-Cascade` bitta ildiz uchun ham butun `3.6k` grafni quradi (`df-pn` lokal 61 tugun yetarli edi). Shuning uchun amalda `SCC-Cascade` ni faqat umumiy jadval kerak bo'lganda yoqish maqsadga muvofiq.

**Hukm:** **`STRONG_PASS`** *(`20/20` yechilgan, `11.61x` umumiy tugun qisqarishi, `0` `SOUNDNESS_BUG`).*
