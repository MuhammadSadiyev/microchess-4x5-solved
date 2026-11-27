# EXP-013 — `PS-dfpn`: Neyron Isbot-Hajmi Bashoratchisi va GHI-xavfsiz `df-pn` (`G6`, `A3`)

**Sana:** 2026-11-26  
**Bosqich:** 5 (*Neyron-Simvolik Intuitsiya va Statistik Fizika*)  
**Bog'liq nazariyalar/gipotezalar/metodlar:** `G6` (Isbot-hajmi neyron tarmog'i), `A3` (`PS-dfpn`), `M8` (`verify_certificate`)  
**Manba kod:** [ps_mlp.rs](file:///c:/Shaxmat%20yechimi/crates/neuro-sp/src/ps_mlp.rs), [dfpn.rs](file:///c:/Shaxmat%20yechimi/crates/proof-core/src/dfpn.rs), [phase5.rs](file:///c:/Shaxmat%20yechimi/crates/bench-lab/src/phase5.rs)  
**Ma'lumot:** [results.csv](file:///c:/Shaxmat%20yechimi/data/runs/EXP-013_ps_dfpn/results.csv), [experiments.jsonl](file:///c:/Shaxmat%20yechimi/data/experiments.jsonl)  

---

## 1. Oldindan Ro'yxatdan O'tkazilgan Prognoz va Rad Etish Mezoni

- **Gipoteza (`G6`, `A3`):** Sof bitboard xususiyatlari (`FEAT_DIM = 24`, `generate_legal_moves` siz) ustida o'qitilgan ixcham `24 → 48 → 24 → 2` MLP (`ProofSizeMlp`) kichik taxtalardagi (`3×3..4×5`) minimal isbot daraxti log-hajmi $\log_2(1 + C_{\text{tree}})$ ni o'rganib, noma'lum katta taxtalarga (`Gardner 5×5`, `Standard 8×8`) umumlashtira oladi va `ProofPrior` (`[1..=16]`) orqali `df-pn` qidiruv tugunlarini qisqartiradi.
- **Rad etish mezoni:** Agar birorta sertifikat `M8` dan o'tmasa (`SOUNDNESS_BUG > 0`) — darhol xato; agar umumlashtirish yoki tezlanish faqat o'xshash endshpil rejimida ishlab, taktik/rad etish masalalarida ishlamasa — bu rejim chegarasi (`REGIME_SPECIFIC`) deb qayd etiladi.

---

## 2. Natijalar (Verbatim)

### Model Umumlashtirishi va Kechikish (`MLP Eval`):
- **Validatsiya (`Mini 3×3..4×5`, 20% ajratma):** `val_MSE = 1.1532`, $R^2_{\text{pn}} = \mathbf{0.7406}$
- **Noma'lum o'lchamga Zero-Shot OOD (`Gardner 5×5 KRvsK`):** `ood_MSE = 0.5366`, $R^2_{\text{pn}} = \mathbf{0.7451}$
- **Inference tezligi:** `703.50 ns / call` (stack-allocated forward pass, `0` heap alloc)

### `Baseline df-pn` vs `PS-dfpn` Benchmark (`results.csv`):

| ID | Variant | Base St | PS St | Base Nodes | PS Nodes | `Node Speedup` | Base (ms) | PS (ms) | `Time Speedup` | `M8` |
| :--- | :--- | :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | :---: |
| `P01_8x8_M2_backrank` | `Standard8x8` | Proven | Proven | 17 | 32 | 0.53x | 0.37 | 1.28 | 0.29x | `OK` |
| `P02_8x8_M2_smother` | `Standard8x8` | Proven | Proven | 22 | 22 | 1.00x | 0.34 | 0.59 | 0.57x | `OK` |
| `P03_8x8_M3_efile` | `Standard8x8` | Proven | Proven | 18 | 22 | 0.82x | 0.48 | 1.00 | 0.48x | `OK` |
| `P04_8x8_M4_efile` | `Standard8x8` | Proven | Proven | 26 | 26 | 1.00x | 1.09 | 1.40 | 0.78x | `OK` |
| `P05_8x8_KQK_m2` | `Standard8x8` | Proven | Proven | 10 | 7 | **1.43x** | 0.04 | 0.12 | 0.34x | `OK` |
| `P06_8x8_KRK_m2` | `Standard8x8` | Proven | Proven | 11 | 39 | 0.28x | 0.04 | 0.20 | 0.19x | `OK` |
| `P07_8x8_KPK_win` | `Standard8x8` | Proven | Proven | 46 | **10** | **4.60x** | 0.12 | **0.10** | **1.30x** | `OK` |
| `P08_8x8_KPK_draw_dis` | `Standard8x8` | Disproven | Disproven | 3,936 | 7,061 | 0.56x | 7.86 | 38.59 | 0.20x | `OK` |
| `P09_8x8_KPK_draw_def` | `Standard8x8` | Proven | Proven | 3,936 | 14,683 | 0.27x | 7.59 | 53.33 | 0.14x | `OK` |
| `P10_4x4_KRK_exact` | `Mini4x4` | Proven | Proven | 61 | **17** | **3.59x** | 0.17 | **0.11** | **1.61x** | `OK` |
| `P11_4x5_KRK_m8` | `Mini4x5` | Proven | Proven | 289 | **83** | **3.48x** | 0.58 | **0.48** | **1.21x** | `OK` |
| `P12_5x5_KRK_m8` | `Gardner5x5` | Disproven | Disproven | 9,139 | 13,999 | 0.65x | 18.31 | 63.40 | 0.29x | `OK` |
| **Jami / Umumiy** | — | 12/12 | 12/12 | 17,511 | 36,001 | **0.49x** | 36.99 | 160.60 | **0.23x** | **0 bug** |

---

## 3. 5 Nuqtali Post-Mortem Tahlili

1. **Nima muvaffaqiyatli ishladi?**
   - **Zero-Shot OOD Transfer:** Kichik taxtalarda o'qitilgan MLP noma'lum **`Gardner 5×5 KRvsK`** ga hech qanday qayta o'qitishsiz **`R² = 0.7451` (`MSE = 0.5366`)** bilan umumlashdi!
   - **Sof Yutuq Endshpillarida Tezlanish:** O'qitilgan distribuciyaga yaqin `Proven` endshpillarda `PS-dfpn` tugunlarni keskin qisqartirdi va vaqt bo'yicha ham yutdi: `P07_8x8_KPK_win` (**4.60x** tugun, `1.30x` vaqt), `P10_4x4_KRK_exact` (**3.59x** tugun, `1.61x` vaqt), `P11_4x5_KRK_m8` (**3.48x** tugun, `1.21x` vaqt).

2. **Nega umumiy ball `0.49x` ga tushdi (`Disproven` va Taktikada)?**
   - **Muvozanatsiz `pn/dn` prior qutblanishi:** MLP asosan `Win` qiymati kichik `C_tree` pozitsiyalarda o'qitilgani sababli `Disproven` / `Draw` (`P08, P09, P12`) barglarida `pn` ni haddan tashqari katta (`~12–16`) baholab, `df-pn` ning muvozanatli `1/1` kengayishini buzdi (`3,936 → 14,683` tugun).
   - **Inference narxi (`703.5 ns` vs `~180 ns` baseline):** Har bir bolada `24×48` + `is_square_attacked` hisoblash oddiy `df-pn` tugun narxidan ~`3–4x` og'irroq bo'ldi.

3. **Tizimli xulosa:**
   - `G6` da neyron tarmoq isbot hajmini taxmin qilishni **o'rganadi** (`R² ≈ 0.745` OOD), lekin uni `df-pn` ga bevosita `init_pn_dn` sifatida berish faqat **yutiladigan endshpillarda (`Proven` `KPK`/`KRK`/`KQK`)** yordam beradi; katta `Disproven` daraxtlarda noto'g'ri `dn` shishi xavfli.

4. **Verifikatsiya va Halollik Auditi:**
   - `12/12` masalada `Baseline` va `PS-dfpn` maqomi 100% mos keldi, barcha sertifikatlar `M8` (`verify_certificate`) dan `OK` o'tdi (`soundness_bugs = 0`).

5. **Keyingi Amaliy Upgrade:**
   - Neyron priorni faqat **`pn` ga (yoki tartiblashga)** qo'llash (`dn = 1` saqlab, `Disproven` shishini yo'qotish) va faqat `pieces <= 6` rejimida faollashtirish.

---

## 4. Yakuniy Hukm

**Hukm:** **`REGIME_SPECIFIC`** *(Zero-shot `R² = 0.745` va `KPK`/`KRK` yutuqlarida `3.48x–4.60x` tugun tejalishi kuzatildi, biroq katta `Disproven` holatlarda va taktika sohasida `dn` priordan shishish sabab umumiy natija `0.49x`; `0` `SOUNDNESS_BUG`).*
