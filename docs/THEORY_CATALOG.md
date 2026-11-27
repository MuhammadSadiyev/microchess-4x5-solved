# Nazariyalar, Gipotezalar, Algoritmlar va Boshqa Fan Metodlari Katalogi (36 ta element)

Holat belgilari: `[PLANNED]`, `[IN_PROGRESS]`, `[DONE]` (yoki eksperiment natijasiga ko'ra `BREAKTHROUGH` / `STRONG_PASS` / `REGIME_SPECIFIC` / `ALGO_PASS_IMPL_SLOW` / `INCONCLUSIVE` / `REFUTED_USEFUL`).

---

## I. Nazariyalar (`N1–N8`)

| ID | Nomi | Qisqa mazmuni | Bosqich | Holat |
| :--- | :--- | :--- | :---: | :--- |
| `N1` | Qatlamli SCC-DAG va Kaskadli Qulash | Urish va piyoda surishi qaytmas; graf material+piyoda SCC qatlamlaridan iborat DAG. | 1 | `STRONG_PASS` (`EXP-002`) |
| `N2` | Isbot-Hajmi O'yinlar Nazariyasi | Har bir holat `(V(s), C_min(s))` juftligi — qiymat va eng kichik Proof DAG hajmi. | 1 | `STRONG_PASS` (`EXP-001`) |
| `N3` | Koinduktiv Qal'a va To'siq Nazariyasi | Induktiv invariant `F`: raqibning barcha yurishiga qarshi `F` ichida qoluvchi javob mavjud. | 3 | `BREAKTHROUGH` (`EXP-008`) |
| `N4` | Sababiy Ta'sir Konusi (Assume-Guarantee) | Taxtani interfeys shartlari orqali bog'langan lokal qism-o'yinlarga ajratish. | 2 | `REGIME_SPECIFIC` (`EXP-007`) |
| `N5` | Qat'iy `8×8` Sxema va Kolmogorov Murakkabligi | Chekli `n=8` taxtada minimal kuchsiz yechim sxemasi o'sish qonuni. | 1 | `STRONG_PASS` (`EXP-001`) |
| `N6` | Shaxmat Daraxtlarining Faza O'tishi | Donalar zichligi `ρ = N / (W·H)` oshganda murakkablik rejimining sinishi. | 1 | `STRONG_PASS` (`EXP-003`) |
| `N7` | GHI-Xavfsiz Tropik Isbot Yarim-Halqasi | Qiymat, isbot hajmi, 50-yurish va sikl tarixini bitta tropik operatorga birlashtirish. | 3 | `STRONG_PASS` (`EXP-010`) |
| `N8` | Miqdoriy Bisimulyatsiya Metrikasi | Pozitsiyalar orasidagi strategik masofa `d_B(s₁, s₂)` va isbotni ko'chirish. | 2 | `STRONG_PASS` (`EXP-006`) |

---

## II. Gipotezalar (`G1–G10`)

| ID | Nomi | Tekshiriladigan da'vo | Bosqich | Holat |
| :--- | :--- | :--- | :---: | :--- |
| `G1` | Kichik Voronka | Eng kichik kuchsiz yechim DAG hajmi kuchli yechimdan ko'plab tartib kichik. | 1 | `STRONG_PASS` (`EXP-001`) |
| `G2` | Qal'a Qamrovi | Durang isboti barglarining katta qismi yuqori materialda qal'a shablonlari bilan yopiladi. | 3 | `BREAKTHROUGH` (`EXP-008`: `6,145x`) |
| `G3` | Zichlik Faza O'tishi | Zichlik kritik nuqtadan oshganda maksimal majburiy mat uzunligi qisqaradi. | 1 | `STRONG_PASS` (`EXP-003`) |
| `G4` | Past Kolmogorov Strategiyasi | Kuchsiz durang strategiyasi uchun qisqa formal dastur/qoida to'plami mavjud. | 4 | `REGIME_SPECIFIC` (`EXP-012`: `<=4×5` da `102.5x`, `M8 OK`) |
| `G5` | Relevans Zonasi Kesishi | Raqib yurishlarining 50–70% qismi joriy lokal isbot bitmaskasiga (`R_mask`) tegmaydi. | 2 | `REGIME_SPECIFIC` (`EXP-004`: zichda `83–90%`) |
| `G6` | Isbot-Hajmi Neyron Tarmog'i | `log|Proof_DAG|` ni bashorat qilish `df-pn` ni 100x+ tezlashtiradi. | 5 | `REGIME_SPECIFIC` (`EXP-013`: OOD `R²=0.745`, `KPK/KRK` `3.5–4.6x` tugun, umumiy `0.49x`) |
| `G7` | Tensor Siqiluvchanlik | Endshpil WDL bazalari Tensor/BDD + istisno jadvali bilan 100% lossless siqiladi. | 4 | `REGIME_SPECIFIC` (`EXP-011`: `8×8 KRK` da `ROBDD 6.44x`, `TT 2.11x`) |
| `G8` | Isbotni Ta'mirlash | Qo'shni pozitsiyada eski Proof DAG ni ta'mirlash noldan qidirishdan tez. | 2 | `STRONG_PASS` (`EXP-006`: `InRZ=0` da) |
| `G9` | Debyut Bo'g'izi | Boshlang'ich yurishlarda eng kam transpozitsiya markazlariga olib boruvchi tor yo'lak bor. | 5 | `REGIME_SPECIFIC` (`EXP-014`: `4×4` `27x`, `8×8` da `e2e4` #1 tor `1.39x`) |
| `G10` | Masshtab Qonuni | `4×4 → 5×5 → 6×6` o'lchovlari `8×8` minimal isbot hajmini baholashga imkon beradi. | 1 | `STRONG_PASS` (`EXP-001`) |

---

## III. Yangi Algoritmlar (`A1–A8`)

| ID | Nomi | Mohiyati | Bosqich | Holat |
| :--- | :--- | :--- | :---: | :--- |
| `A1` | `RZ-CDLL + df-pn` | Relevans bitmaskasi + Conflict-Driven Lemma Learning bilan xatosiz kesish. | 2 | `REFUTED_USEFUL` (`EXP-004`: zichda `1.33–1.79x`) |
| `A2` | `CEGAR-Fortress` | Counterexample-Guided Abstraction Refinement orqali avtomatik qal'a isbotlovchi. | 3 | `BREAKTHROUGH` (`EXP-008`) |
| `A3` | `PS-dfpn` | Proof-Size bashoratli neyron tarmoq + GHI-xavfsiz `df-pn`. | 5 | `REGIME_SPECIFIC` (`EXP-013`: `Proven` endshpilda `3.5–4.6x`, `0` bug) |
| `A4` | `FUNNEL-Solver` | Yuqori qatlamda eng tor strategik voronka, quyi qatlamda aniq yopuvchi gibrid. | 5 | `REGIME_SPECIFIC` (`EXP-014`: `Proven` da `1.7–7.3x`, `Disproven` da `0.95x`) |
| `A5` | `SCC-Cascade` | Qatlamli DAG va sikl/parity yechuvchi bilan GHI-xavfsiz kaskad. | 3 | `STRONG_PASS` (`EXP-010`) |
| `A6` | `TN-Retro` | Tensor Train / BDD + aniq Exception Hash orqali siqilgan retrograd tahlil. | 4 | `REGIME_SPECIFIC` (`EXP-011`: `0` xato, `>38k` holatda yutadi) |
| `A7` | `Proof-Patcher` | Bisimulyatsiya asosida tayyor Proof DAG ni yaqin pozitsiyaga ko'chirib ta'mirlash. | 2 | `STRONG_PASS` (`EXP-006`) |
| `A8` | `Tropical-SP` | Survey Propagation bilan majburiy ("muzlagan") yurishlarni ajratish. | 5 | `REGIME_SPECIFIC` (`EXP-015`: grafda `99.94%` WDL & `100%` muzlagan, jonli `2.37x` tugun / `0.09x` vaqt) |

---

## IV. Boshqa Fanlardan Ko'chirilgan Metodlar (`M1–M10`)

| ID | Metod | Asl sohasi | Bosqich | Holat |
| :--- | :--- | :--- | :---: | :--- |
| `M1` | IC3 / PDR | Formal apparat/dastur verifikatsiyasi | 3 | `BREAKTHROUGH` (`EXP-008`) |
| `M2` | CDCL (Conflict-Driven Clause Learning) | SAT / QBF yechuvchilar | 2 | `REFUTED_USEFUL` (`EXP-004`) |
| `M3` | Partial Order Reduction (POR) | Parallel tizimlar model-checking (SPIN) | 2 | `REFUTED_USEFUL` (`EXP-005`) |
| `M4` | Discrete Control Barrier Functions (DCBF) | Robototexnika & boshqaruv nazariyasi | 3 | `REGIME_SPECIFIC` (`EXP-009`) |
| `M5` | Quasi-Polynomial Parity Solvers | Modal `μ`-hisob | 3 | `STRONG_PASS` (`EXP-010`) |
| `M6` | Tensor Renormalization Group / TT-SVD | Kvant fizikasi | 4 | `REGIME_SPECIFIC` (`EXP-011`: `2.11x` on `8×8 KRK`, `H0` dan past) |
| `M7` | Survey Propagation (SP) | Spin shishalari statistik fizikasi | 5 | `REGIME_SPECIFIC` (`EXP-015`: `49k` holatda `99.94%` WDL, `931/931` muzlagan aniqlik) |
| `M8` | DRAT/LRAT uslubidagi Proof Verifier & Trimmer | Formal teorema isbotlash | 0 | `STRONG_PASS` (`EXP-000`) |
| `M9` | SyGuS (Syntax-Guided Program Synthesis) | Kompilyatorlar va dastur sintezi | 4 | `REGIME_SPECIFIC` (`EXP-012`: `5/9` `weak_solved`, chiziqli DSL chegarasi) |
| `M10` | Persistent Homology & Min-Cut / Cheeger | Algebraik topologiya & spektral graflar | 1 | `STRONG_PASS` (`EXP-002`) |
