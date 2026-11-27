# Shaxmat Yechimi Laboratoriyasi — Yakuniy Sintez Hisoboti (`EXP-000`–`EXP-017`, `36/36` Element)

**Tadqiqot doirasi:** `c:\Shaxmat yechimi` — sof Rust tilida (`0` tashqi bog'lanishlar, `8` ta crate, `24` ta avtomatik unit test) qurilgan shaxmat nazariyalari, gipotezalari, algoritmlari va fanlararo metodlar eksperimental laboratoriyasi.  
**Xavfsizlik va Halollik Kafolati (`M8`):** Barcha `18` ta eksperiment (`EXP-000`..`EXP-017`) davomida barcha isbot sertifikatlari mustaqil [verifier.rs](file:///c:/Shaxmat%20yechimi/crates/proof-core/src/verifier.rs) (`M8`) tomonidan tekshirildi: **jami `0` ta `SOUNDNESS_BUG` va `0` ta lossless xato (`EXP-011`) qayd etildi.**

---

## 1. Bosh Natija: Nima Kashf Qilindi va Nimasi Rad Etildi?

### A. Eng Yuqori Yutuqlar (`BREAKTHROUGH` va `STRONG_PASS`)
1. **`CEGAR-Fortress` + `G2` Qal'a Orakuli ([EXP-008](file:///c:/Shaxmat%20yechimi/docs/experiments/EXP-008_cegar_fortress_ic3.md)) — `BREAKTHROUGH`:**
   - Formal apparat verifikatsiyasidan ko'chirilgan **IC3/PDR (`M1`)** + **koinduktiv qal'a nazariyasi (`N3`)** `8/8` cheksiz qal'ani (va inkor nazoratlarini) xatosiz ajratdi, bazaviy `df-pn` da **`36,872` tugun talab qilgan qal'a qidiruvini `6` tugunga (`6,145.3x` tez!)** tushirdi.
2. **Standart `8×8 KRvsK` ning `15.5 KB` ga Lossless Siqilishi (`EXP-011` [hisobot](file:///c:/Shaxmat%20yechimi/docs/experiments/EXP-011_tn_retro_bdd_compression.md)):**
   - **`399,112`** ta qonuniy holatni (xom 2-bit: `99,778 B`; Shannon $H_0$: `62,420 B`) **`ROBDD` `15,505 B` (`6.44x` vs xom, $H_0$ dan `4.03x` kichik)** ga, **`TT-SVD + Exception Hash` (`A6`/`M6`)** esa `47,348 B` (`2.11x`) ga **`0` ta xato** bilan siqdi (`31.38 ns/holat`).
3. **Kichik Voronka Masshtab Qonuni (`N2, N5, G1, G10` — `EXP-001`):**
   - `KRK` da minimal Proof DAG hajmi holatlar sonining kubildiziga yaqin o'sadi (`|DAG_reuse| ~ |V|^0.314`; `8×8 KRK` da `402,676` holat ichidan `41` tugun!).
4. **`SCC-Cascade` va GHI-Xavfsiz Tropik Paritet (`N1, N7, A5, M5` — `EXP-002`, `EXP-010`):**
   - Material+piyoda stratifikatsiyasida **0 ta qatlam sikli (`8/8` graf)**; `337,685` holatda global retrograd bilan **`0` farq**, **`0` GHI skip**, va **`2.31x–3.53x`** xotira siqilishi.
5. **`Proof-Patcher` va Bisimulyatsiya (`N8, G8, A7` — `EXP-006`, `EXP-016`):**
   - Relevans zonasidan tashqari (`inside_rz_diff == 0`) o'zgartirilgan qo'shni pozitsiyalarda tayyor DAG ni **`0` qidiruv tugunida** (`16x–52x` tezroq) tikladi (`r(d_B, log_patch) = 0.3928`).
6. **`Tropical-SP` Spin-Shisha Survey Propagation (`A8, M7` — `EXP-015`):**
   - Hech qanday retrograd yorliqsiz `7–21` iteratsiyada barqarorlashib, `8` ta graf (`49,182` holat) bo'ylab **`99.94%` WDL aniqligi** (`7/8` grafda `100%`) va **`931/931` (`100.00%`) muzlagan majburiy yurish aniqligi**ni berdi.
7. **`EXP-016` va `EXP-017` Yakuniy Marralar (`STRONG_PASS`):**
   - **`UnifiedProver` (`EXP-016`):** `20/20` masalani hal qildi (oddiy `df-pn` `18/20`), jami tugunlarni **`119,590 → 10,301` (`11.61x`)** qisqartirdi (`0` bug).
   - **`Mini 4×4` To'liq Kuchsiz Yechildi (`EXP-017`):** `rqkr/pppp/PPPP/RQKR` da Oqlar `<= 8` yarim-yurishda majburiy yutadi (**`7` DAG tugun**, `549 B`, `0.24 ms`, `M8 OK`).
   - **`Standard 8×8` Debyut Voronkasi (`EXP-017 Part B`):** Hech qanday shaxmat evristikasisiz sof OR/AND voronka hajmi **`1. e2e4` (`314`)**, `1. e2e3` (`315`), `1. c2c4` (`366`), `1. d2d4` (`419`) ni eng tor (`1–5`), passiv chekka yurishlarni (`a3, b3, f3, g3, h3 = 435`) esa eng keng sifatida ajratdi.

### B. Foydali Rad Etilgan va Rejim Chegarasi Topilgan Yo'nalishlar (`REFUTED_USEFUL` / `REGIME_SPECIFIC`)
- **`POR` (`M3`, `EXP-005`) — `REFUTED_USEFUL` (`0.99x`):** Transpozitsiya jadvali (TT) allaqachon kommutativ almashinishlarning katta qismini ushlaydi; qo'shimcha sleep-set tekshiruvi tugun tejamaydi.
- **`RZ-CDLL` (`A1`, `M2`, `G5`, `EXP-004`) — `REFUTED_USEFUL` (`1.09x`):** Faqat ko'p donali zich o'rtapioyinda (`Irrel = 83–90%`) `1.33x–1.79x` foyda beradi; oddiy pozitsiyalarda ortiqcha hisob.
- **`SyGuS` (`G4`, `M9`, `EXP-012`):** `<= 4×5` da `11–20 B` dasturlar bilan `102.5x` Kolmogorov siqilishi (`5/9` `M8 OK`), lekin `>= 5×5` da tekis chiziqli DSL "rux kutish yurishi" (`tempo`) paritetini bura olmaydi (`if-else` shoxlanishi kerak).
- **`PS-dfpn` (`G6`, `A3`, `EXP-013`):** Zero-shot OOD `R² = 0.745` va `Proven` endshpilda `3.5x–4.6x` tugun tejalishi, biroq `dn` priorni muvozanatsiz berish `Disproven` daraxtlarni shishirdi (bu nuqson `EXP-016` dagi asimmetrik `pn`-only tuzatish bilan `1.62x` ga o'nglandi).

---

## 2. Shaxmatni To'liq Yechish (`8×8`) Yo'lidagi Fundamental Xulosalar

1. **Tizimli Arxitektura Qonuni:** Shaxmatni bitta yakka algoritm (`alpha-beta` yoki yakka `df-pn`) bilan emas, balki **rejim-moslashtirilgan gibrid verifikator** bilan yechish samarali:
   - *Yuqori debyut qatlami:* `e2e4 / c2c4 / d2d4` tor voronkalari (`G9`) + `Tropical-SP` muzlagan yurishlar filtratsiyasi (`M7`, offlayn/stack);
   - *O'rta o'yin taktikasi & qo'shni novdalar:* `df-pn` + `Proof-Patcher` (`A7`, `0`-tugun ko'chirish);
   - *Siklik durang va qal'alar:* `CEGAR-Fortress` (`A2`/`M1`, `6,145x` sakrash) va `SCC-Cascade` (`A5`);
   - *Endshpil barglari:* `ROBDD` (`G7`, `8×8 KRK` da `15.5 KB` lossless) + asimmetrik `PS-MLP`.
2. **Qolgan muhandislik marralari (keyingi kengayish uchun):**
   - `SyGuS` ni `Decision List (if-then-else)` + 2-ply lookahead bilan boyitish;
   - `LocalSpPrior` ni stack-only (`clone()/HashMap` siz) versiyaga o'tkazib `2.37x` tugun yutug'ini devor-soati tezligiga aylantirish;
   - `4–5` siyli `8×8` endshpillarga (`KQKQ`, `KRKP`) 8-simmetriya + ZDD/ROBDD qo'llash va GPU (RTX 4050) da `PyTorch` bilan keng miqyosli `PS-Net` o'qitish.

---

## 3. Loyiha Xaritasi va Hujjatlar

- **Katalog (36/36 element):** [THEORY_CATALOG.md](file:///c:/Shaxmat%20yechimi/docs/THEORY_CATALOG.md)
- **Eksperimentlar Jurnali (`EXP-000`..`EXP-017`):** [EXPERIMENTS.md](file:///c:/Shaxmat%20yechimi/docs/EXPERIMENTS.md)
- **Yo'l Xaritasi (`0–6`-bosqichlar):** [ROADMAP.md](file:///c:/Shaxmat%20yechimi/docs/ROADMAP.md)
- **Mashina-o'qiladigan natijalar:** [experiments.jsonl](file:///c:/Shaxmat%20yechimi/data/experiments.jsonl)
- **Asosiy Rust Crate lar:** [board-core](file:///c:/Shaxmat%20yechimi/crates/board-core/src/lib.rs), [proof-core](file:///c:/Shaxmat%20yechimi/crates/proof-core/src/lib.rs), [anatomy](file:///c:/Shaxmat%20yechimi/crates/anatomy/src/lib.rs), [solvers](file:///c:/Shaxmat%20yechimi/crates/solvers/src/lib.rs), [invariants](file:///c:/Shaxmat%20yechimi/crates/invariants/src/lib.rs), [retro](file:///c:/Shaxmat%20yechimi/crates/retro/src/lib.rs), [neuro-sp](file:///c:/Shaxmat%20yechimi/crates/neuro-sp/src/lib.rs), [unified-prover](file:///c:/Shaxmat%20yechimi/crates/unified-prover/src/lib.rs), [bench-lab](file:///c:/Shaxmat%20yechimi/crates/bench-lab/src/main.rs).
