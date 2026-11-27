# Microchess 4×5 — Barcha 4 Ta Qoida Talqini Uchun Rasmiy Matematik Yechim va Mustaqil Sertifikat Hisoboti

**Qat'iy Yakuniy Xulosa:** `Microchess 4×5` (Dan Glimne, 1997) ning amalda uchraydigan **barcha 4 ta qoida talqini** (`rbnk` rokirovkasiz, `knbr` rokirovkasiz, `knbr` rokirovkali `w Qk`, `rbnk` rokirovkali `w Qq`) uchun o'yin-nazariy qiymat **aniq DURANG (`DRAW = 1/2 – 1/2`)** ekanligi konstruktiv `AND/OR` isbot DAG sertifikatlari va noldan alohida yozilgan zero-dependency Rust verifikatori ([crates/microchess-verify/src/main.rs](file:///c:/Shaxmat%20yechimi/crates/microchess-verify/src/main.rs)) orqali **100% isbotlandi va mustaqil tekshirildi (`INDEPENDENTLY_VERIFIED_ALL_VARIANTS_CLOSED (4 variants)`, `0` soundness xato)**.

---

## 1. Barcha 4 Ta Qoida Talqini Qiyosiy Jadvali

Har bir talqin uchun umumiy bazaviy qoidalar: `4×5` taxta, piyoda qo'sh-qadamisiz va *en passant* siz (`allow_double_push = false`), oxirgi qatorda barcha 4 ta figuraga farzinlash (`q, r, b, n`), yetarli bo'lmagan material (`K/KN/KB/bir xil rangdagi KBvsKB`), pat, 3-karra takrorlanish va 50-yurish qoidasi (`halfmove_clock >= 100`, mot bo'lmaganda). Rokirovkali talqinlarda (`Qk` / `Qq`) qirol 2 katak siljib (`d1b1`, `a5c5`, `d5b5`) ruh bilan joy almashadi, oraliq kataklar bo'sh va hujum ostida bo'lmasligi shart.

| № | Talqin slug | Boshlang'ich FEN | Rokirovka | `Perft(1..5)` | Qiymat | `WHITE_HOLDS_DRAW` (`.dag`, tugun, SHA-256) | `BLACK_HOLDS_DRAW` (`.dag`, tugun, SHA-256) |
| :---: | :--- | :--- | :---: | :--- | :---: | :--- | :--- |
| 1 | `rbnk_nocastle` *(Fairy-Stockfish / PyChess)* | `rbnk/p3/4/3P/RBNK w - - 0 1` | Yo'q | `[11, 70, 705, 5347, 51947]` (`d=6: 424,452`) | **`DRAW`** | `1. d2d3` · **`2,991`** (`64,939 B`) · `f23c5edbc5b9385fb4922d8fd4ca31b0c9564258406a35e3369347f34125c73f` | **`285,143`** (`7,548,074 B`) · `ed760f74f00b4247711b49df2283fa8c7bfd9948ea417145f1b9b928f7fc9671` |
| 2 | `knbr_nocastle` *(Green Chess / Glimne)* | `knbr/p3/4/3P/RBNK w - - 0 1` | Yo'q | `[11, 95, 805, 6877, 61255]` | **`DRAW`** | `1. c1b3` · **`5,393`** (`125,696 B`) · `321187b84ac56d8e28d6129e67e8a5443f2d6d1485f6f660f662689228149521` | **`199,399`** (`5,235,182 B`) · `f7df4cd28a6a599759b3c267abaf99b28b5d22c900afaf10c0910ce0e7219587` |
| 3 | `knbr_castle` *(1997 Wikipedia)* | `knbr/p3/4/3P/RBNK w Qk - 0 1` | Bor (`Qk`) | `[11, 95, 805, 6877, 61635]` | **`DRAW`** | `1. b1a2` · **`42,334`** (`1,063,713 B`) · `62f66a435c24d52088299f14d526ff7b8571edbe50003a3c4850c5bdffaacf61` | **`241,676`** (`6,418,817 B`) · `9cf33b0452593146eb971d3965f729f86d745c8696893cc552dc6422a1737d02` |
| 4 | `rbnk_castle` *(Simmetrik rokirovka)* | `rbnk/p3/4/3P/RBNK w Qq - 0 1` | Bor (`Qq`) | `[11, 70, 705, 5347, 52282]` | **`DRAW`** | `1. d2d3` · **`3,008`** (`65,712 B`) · `8715ad02c429613910c0b4134e66228f8de100487fd9efda5120eb337c96e7dc` | **`366,092`** (`9,790,006 B`) · `6eb78448f45087d06185775dec78e72a92e99bf7d8d13d9f78316cb1d5c7b0f9` |

---

## 2. Umumiy `<=5`-Donali Endshpil Bazasi (`108` Strata) va Rokirovka Monotonligi Lemmasi

### 2.1. `108`-Stratum `<=5`-Donali TB (`data/tb/micro4x5/*.tb`, `0` xato)
Barcha yetishiladigan `2`, `3`, `4` va `5`-donali holatlar barcha 4 ta talqin uchun **umumiy matematik tayanch** bo'lib xizmat qiladi:
- **`2–4`-donali to'liq baza (`35` kanonik strata):** **`2,866,548`** qonuniy holat (`9.23 MB`, `max_dtm = 58`, `consistency_errors = 0`). `microchess-verify` ushbu `2,866,548` holatning **`100%`** ini to'liq Bellman tenglamasi bo'yicha tekshirgan.
- **`5`-donali to'liq baza (`73` kanonik strata = `46` ta `0`-piyodali + `24` ta `1`-piyodali + `3` ta `2`-piyodali):** **`88,320,938`** qonuniy holat (`445.56 MB`, `max_dtm = 93`, `consistency_errors = 0`).
- **Jami:** **`108` strata, `91,187,486` qonuniy holat (`454.79 MB`)**.

### 2.2. Rokirovka Monotonligi Lemmasi (*Extra-Move Dominance*)
Rokirovkali talqinlarda (`knbr_castle`, `rbnk_castle`) `<=5`-donali endshpil bazasini mutlaqo xatosiz (`0`-bug) qo'llash uchun quyidagi aniq lemma isbotlangan va ham `dfpn_tb.rs`, ham `microchess-verify` da majburiy tekshiriladi:

> **Lemma (Rokirovka Monotonligi):** Berilgan `P` pozitsiyada strategiya guvohi (`Witness`) uchun maqsad (masalan, kamida Durang ushlash yoki majburiy g'alaba) rokirovkasiz shaxmatda allaqachon TB tomonidan ta'minlangan bo'lsin. Agar `P` da **guvohning raqibi (`WitnessOpponent`) rokirovka huquqiga ega bo'lmasa**, unda guvohning o'zida qo'shimcha rokirovka huquqi qolgan taqdirda ham `TB(P)` qiymati guvoh foydasiga o'z kuchida qoladi — chunki qo'shimcha qonuniy yurish faqat guvohning harakatlar to'plamini kengaytiradi va guvoh rokirovka qilmasdan ham TB strategiyasini to'liq ijro eta oladi. Aksincha, agar raqibda rokirovka huquqi mavjud bo'lsa, TB kesish qat'iyan taqiqlanadi (`opp_has_castle == false` sharti majburiy).

---

## 3. Mustaqil Qayta Tekshirish (`EXP-022`, `EXP-023` va `microchess-verify`)

```powershell
# 1. Barcha 11 ta crate testlari (40/40)
cargo test --workspace

# 2. (Ixtiyoriy) 1-talqin (.tb kesh + .dag) va qolgan 3 talqin (.dag) larni qayta yaratish
cargo run --release -p bench-lab -- exp022
cargo run --release -p bench-lab -- exp023

# 3. Barcha 4 ta talqinning barcha 8 ta .dag sertifikatini mustaqil audit qilish (~27.1 s)
$dags = (Get-ChildItem data\proofs\*.dag | ForEach-Object { $_.FullName })
cargo run --release -p microchess-verify -- --proofs @dags

# 4. (Ixtiyoriy) Barcha 88.32M ta 5-donali TB holatni to'liq Bellman auditidan o'tkazish
cargo run --release -p microchess-verify -- --full-tb-audit --proofs @dags
```

### Tasdiqlangan Yakuniy Audit Natijalari (`total_wall = 27,096.5 ms`)

- `Audit 1 (rbnk_nocastle Perft 1..5)` → `[11, 70, 705, 5347, 51947]` (`PASS`)
- `Audit 1b (knbr_nocastle Perft 1..4)` → `[11, 95, 805, 6877]` (`PASS`)
- `Audit 1b (knbr_castle Perft 1..4)` → `[11, 95, 805, 6877]` (`PASS`)
- `Audit 1b (rbnk_castle Perft 1..4)` → `[11, 70, 705, 5347]` (`PASS`)
- `Audit 2 (TB 108 strata)` → `2..4pc exhaustive=2,866,548`, `5pc stratified=49,932` (standart `27.1 s`), va **`5pc exhaustive=88,320,938` (`--full-tb-audit`: `263,949.3 ms`, jami `271,167.7 ms`, `0` xato)** ([FULL_TB_AUDIT.log](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_FULL_TB_AUDIT.log)) (`PASS`)
- `Audit 3` (barcha `8` ta `.dag` fayl va barcha uchragan noyob TB barglarning 100% Bellman tekshiruvi):
  - `rbnk/p3/4/3P/RBNK w - - 0 1`: **`DRAW_PROVEN`**
  - `knbr/p3/4/3P/RBNK w - - 0 1`: **`DRAW_PROVEN`**
  - `knbr/p3/4/3P/RBNK w Qk - 0 1`: **`DRAW_PROVEN`**
  - `rbnk/p3/4/3P/RBNK w Qq - 0 1`: **`DRAW_PROVEN`**
- **`VERDICT: INDEPENDENTLY_VERIFIED_ALL_VARIANTS_CLOSED (4 variants)`**

---

## 4. Barcha Sertifikat Fayllari va Jadvallar

- Bosh 4-talqinli xulosa: [microchess_4x5_ALL_VARIANTS_MASTER.txt](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_ALL_VARIANTS_MASTER.txt)
- 1-talqin (`rbnk_nocastle`): [white_holds_draw.dag](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_white_holds_draw.dag), [black_holds_draw.dag](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_black_holds_draw.dag), [EXP-022 results.csv](file:///c:/Shaxmat%20yechimi/data/runs/EXP-022_microchess_4x5_certified_export/results.csv)
- 2-talqin (`knbr_nocastle`): [knbr_nocastle_white_holds_draw.dag](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_knbr_nocastle_white_holds_draw.dag), [knbr_nocastle_black_holds_draw.dag](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_knbr_nocastle_black_holds_draw.dag), [knbr_nocastle_results.csv](file:///c:/Shaxmat%20yechimi/data/runs/EXP-023_microchess_all_variants/knbr_nocastle_results.csv)
- 3-talqin (`knbr_castle`): [knbr_castle_white_holds_draw.dag](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_knbr_castle_white_holds_draw.dag), [knbr_castle_black_holds_draw.dag](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_knbr_castle_black_holds_draw.dag), [knbr_castle_results.csv](file:///c:/Shaxmat%20yechimi/data/runs/EXP-023_microchess_all_variants/knbr_castle_results.csv)
- 4-talqin (`rbnk_castle`): [rbnk_castle_white_holds_draw.dag](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_rbnk_castle_white_holds_draw.dag), [rbnk_castle_black_holds_draw.dag](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_rbnk_castle_black_holds_draw.dag), [rbnk_castle_results.csv](file:///c:/Shaxmat%20yechimi/data/runs/EXP-023_microchess_all_variants/rbnk_castle_results.csv)
- Mashina jurnali: [experiments.jsonl](file:///c:/Shaxmat%20yechimi/data/experiments.jsonl)
- Nashr va rasman tan oldirish paketi: [paper/microchess_4x5_proof.tex](file:///c:/Shaxmat%20yechimi/paper/microchess_4x5_proof.tex), [README.md](file:///c:/Shaxmat%20yechimi/README.md), [CITATION.cff](file:///c:/Shaxmat%20yechimi/CITATION.cff), [LICENSE](file:///c:/Shaxmat%20yechimi/LICENSE), [PUBLICATION_AND_RECOGNITION_PLAYBOOK.md](file:///c:/Shaxmat%20yechimi/docs/PUBLICATION_AND_RECOGNITION_PLAYBOOK.md)
- `100%` to'liq Bellman audit logi: [microchess_4x5_FULL_TB_AUDIT.log](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_FULL_TB_AUDIT.log)
