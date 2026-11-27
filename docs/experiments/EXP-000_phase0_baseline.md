# `EXP-000`: Phase 0 Poydevor — `board-core` Perft, GHI-xavfsiz `df-pn` va Mustaqil Proof Verifier (`M8`) Etaloni

## 1. Reproduksion Sarlavha (Metadata)
- **`exp_id`:** `EXP-000`
- **`date`:** `2026-11-26T20:32:42+05:00`
- **`git_commit`:** `uncommitted` (initial Phase 0 workspace build)
- **`linked_ids`:** `M8` (Proof Verifier & Trimmer), `N2` (Proof DAG baseline metrics), Phase 0
- **`cli_command`:** `cargo test --workspace; cargo run --release -p bench-lab -- exp000`
- **`rule_profile`:** `FIDE-3fold-50move` + ixtiyoriy `Bounded-MaxPly`
- **`hardware`:** Intel Core i5-13420H (8C/12T), 15.8 GB RAM, RTX 4050 6 GB (CPU-only bosqich)
- **`raw_data`:** [positions.csv](file:///c:/Shaxmat%20yechimi/data/runs/EXP-000_phase0_baseline/positions.csv), [experiments.jsonl](file:///c:/Shaxmat%20yechimi/data/experiments.jsonl)

---

## 2. Oldindan Qo'yilgan Bashorat va Rad Etish Mezoni
- **Bashorat:** Umumiy `W×H` bitboard dvijogi (`4×4`, `5×5`, `6×6`, `8×8`) barcha ma'lum Perft qiymatlarini 100% aniq beradi; GHI-xavfsiz `df-pn` 21 ta test pozitsiyasining barchasini vaqt chegarasida yechadi va mustaqil `M8` verifikatori 0 ta soundness xatosi bilan `VERIFIED_OK` qaytaradi.
- **Rad etish mezoni:** Har qanday Perft nomuvofiqligi, `SOUNDNESS_BUG` yoki mate-in-1..4 / oddiy endshpillarda timeout chiqishi.

---

## 3. Perft Dvijog Tezligi va Aniqligi (`board-core`)
| Tekshiruv | Chuqurlik | Tugunlar soni | Vaqt (ms) | Tezlik (MN/s) | Holat |
| :--- | :---: | ---: | ---: | ---: | :---: |
| `Standard8x8_Startpos` | 4 | `197,281` | `13.50` | `14.62` | Exact PASS |
| `Standard8x8_Kiwipete` | 3 | `97,862` | `4.55` | `21.52` | Exact PASS |
| `Standard8x8_Pos3` (EP pins) | 4 | `43,238` | `1.82` | `23.73` | Exact PASS |
| `Gardner5x5_Startpos` | 4 | `4,775` | `0.28` | `16.87` | PASS |
| `LosAlamos6x6_Startpos` | 4 | `14,332` | `0.66` | `21.73` | PASS |
| `Mini4x4_Startpos` | 4 | `1,005` | `0.13` | `7.78` | PASS |

Shuningdek, `cargo test --workspace` da barcha 7 ta unit test (`board-core` 4/4, `proof-core` 3/3 — shu jumladan buzilgan sertifikatni rad etish testi) 0 xato bilan o'tdi.

---

## 4. `df-pn` + `M8` Verifier To'liq Telemetriya Natijalari (21 ta pozitsiya)

Yig'indi: **21/21 `VERIFIED_OK`**, `0` `SOUNDNESS_BUG`, `0` `TIMEOUT`, jami **`28,831` tugun**, **`62.25 ms`**, **`1,844` Proof DAG tuguni**, **`8,509` GHI skip**.

| ID | Rejim | Variant | Status | Nodes | Wall(ms) | ns/node | TT Hit% | GHI Skips | DAG_N | DAG_E | Cert(B) | CompR | Verifier |
| :--- | :--- | :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | :---: |
| `T01_M1_backrank` | `tactical_mate` | 8×8 | `Proven` | 1 | 0.047 | 47,000 | 0.0% | 0 | 1 | 1 | 173 | 1.00 | `VERIFIED_OK` |
| `T02_M2_backrank` | `tactical_mate` | 8×8 | `Proven` | 17 | 0.690 | 40,588 | 0.0% | 0 | 3 | 3 | 304 | 5.67 | `VERIFIED_OK` |
| `T03_M2_smothered` | `tactical_mate` | 8×8 | `Proven` | 22 | 0.364 | 16,550 | 0.0% | 0 | 3 | 3 | 299 | 7.33 | `VERIFIED_OK` |
| `T04_M3_efile` | `tactical_mate` | 8×8 | `Proven` | 18 | 0.472 | 26,244 | 0.0% | 0 | 5 | 5 | 435 | 3.60 | `VERIFIED_OK` |
| `T05_M4_efile` | `tactical_mate` | 8×8 | `Proven` | 26 | 0.841 | 32,354 | 0.0% | 0 | 7 | 7 | 566 | 3.71 | `VERIFIED_OK` |
| `T06_M2_not_m1_fail` | `tactical_mate` | 8×8 | `Disproven` | 33 | 0.125 | 3,785 | 0.0% | 0 | 33 | 64 | 2,968 | 1.00 | `VERIFIED_OK` |
| `E01_KQK_m2` | `endgame_exact` | 8×8 | `Proven` | 10 | 0.042 | 4,220 | 0.0% | 0 | 3 | 3 | 293 | 3.33 | `VERIFIED_OK` |
| `E02_KRK_m2` | `endgame_exact` | 8×8 | `Proven` | 11 | 0.040 | 3,609 | 0.0% | 0 | 3 | 3 | 294 | 3.67 | `VERIFIED_OK` |
| `E03_KPK_win_6th` | `endgame_exact` | 8×8 | `Proven` | 46 | 0.121 | 2,639 | 0.0% | 0 | 5 | 5 | 423 | 9.20 | `VERIFIED_OK` |
| `E04_KPK_opp_disproof` | `endgame_exact` | 8×8 | `Disproven` | 11,667 | 19.995 | 1,714 | 49.6% | 3,776 | 487 | 1,013 | 43,895 | 23.96 | `VERIFIED_OK` |
| `E05_KPK_opp_draw` | `endgame_exact` | 8×8 | `Proven` | 11,667 | 20.990 | 1,799 | 49.6% | 3,776 | 487 | 1,013 | 43,895 | 23.96 | `VERIFIED_OK` |
| `E06_stalemate_leaf` | `endgame_exact` | 8×8 | `Proven` | 1 | 0.003 | 3,000 | 0.0% | 0 | 0 | 0 | 102 | 1.00 | `VERIFIED_OK` |
| `C01_perpetual_check_draw` | `cyclic_ghi` | 8×8 | `Proven` | 444 | 6.254 | 14,087 | 4.2% | 12 | 15 | 52 | 1,956 | 29.60 | `VERIFIED_OK` |
| `C02_krk_d6_unbounded_draw_check` | `cyclic_ghi` | 8×8 | `Proven` | 3,936 | 7.640 | 1,941 | 40.1% | 927 | 328 | 728 | 30,695 | 12.00 | `VERIFIED_OK` |
| `M01_Mini4x4_KRK_exact` | `miniboard` | 4×4 | `Proven` | 61 | 0.164 | 2,685 | 0.0% | 17 | 25 | 25 | 1,693 | 2.44 | `VERIFIED_OK` |
| `M02_Mini4x4_start_d4` | `miniboard` | 4×4 | `Disproven` | 51 | 0.263 | 5,161 | 1.0% | 0 | 35 | 57 | 2,869 | 1.46 | `VERIFIED_OK` |
| `M03_Mini4x4_start_d6` | `miniboard` | 4×4 | `Disproven` | 208 | 1.078 | 5,185 | 8.8% | 0 | 100 | 151 | 7,725 | 2.08 | `VERIFIED_OK` |
| `M04_Gardner5x5_mate2` | `miniboard` | 5×5 | `Proven` | 1 | 0.007 | 7,400 | 0.0% | 0 | 1 | 1 | 160 | 1.00 | `VERIFIED_OK` |
| `M05_Gardner5x5_start_d4` | `miniboard` | 5×5 | `Disproven` | 125 | 0.659 | 5,275 | 1.7% | 0 | 66 | 117 | 5,555 | 1.89 | `VERIFIED_OK` |
| `M06_Gardner5x5_start_d5` | `miniboard` | 5×5 | `Disproven` | 257 | 1.256 | 4,888 | 14.8% | 0 | 113 | 592 | 18,835 | 2.27 | `VERIFIED_OK` |
| `M07_LosAlamos6x6_start_d4` | `miniboard` | 6×6 | `Disproven` | 229 | 1.199 | 5,236 | 1.5% | 1 | 124 | 242 | 10,881 | 1.85 | `VERIFIED_OK` |

---

## 5. Chuqur Sifatli Diagnostika (Post-Mortem)

1. **Qayerda zo'r ishladi?**
   - Taktik matlar (`T01–T05`) 1–26 tugun va <1 ms ichida hal bo'ldi; majburiy shox berish/olish ketma-ketliklarida Proof DAG atigi 1–7 tugunga siqildi.
   - `C01_perpetual_check_draw` 444 tugunni **15 ta Proof DAG tuguniga** (`29.60x` siqilish) tushirdi — abadiy shox siklini aniq tutdi.
   - Mustaqil `M8` verifikatori haqiqatan ham ishlaydigan nazoratchi ekanini **birinchi run'dayoq isbotladi**: ilk sinovda `M01_Mini4x4_KRK_exact` dagi `cycle_witnesses` + `path_counts` off-by-one xatosini darhol ushladi (`SOUNDNESS_BUG`), tuzatilgandan keyin barcha 21/21 holat `VERIFIED_OK` bo'ldi.

2. **Qayerda yutqazdi va nega? (Overhead & Bottleneck)**
   - **GHI himoya narxi:** `E04_KPK_opp_disproof` va `E05_KPK_opp_draw` da `11,667` tugun ichida **`3,776` ta `ghi_skips`** yuz berdi! Aktiv stekdagi pozitsiya qayta uchraganda global TT o'qilmagani uchun ko'p sub-daraxtlar qayta qidiriladi.
   - **Tugun boshiga vaqt (`ns_per_node`):** Endshpillarda `~1,714–1,941 ns/node` (~`550–583 kN/s`), o'rta taxta/ko'p donada esa `~5,000–47,000 ns/node`. Buning asosiy sababi — har bir `MID` kirishida bolalar holatini urug'lashda TT miss bo'lgan barcha bolalarda `generate_legal_moves` chaqirilishi.
   - **Telemetriya kuzatuvi:** `leaves` ustuni 20/21 holatda `0` chiqdi, chunki terminal barglar ota tugunning oldindan urug'lash siklida aniqlanib, `mid()` rekursiyasiga kirmaydi (kelajakda `child_terminal_hits` alohida hisoblanadi).

3. **Eng qiyin va anomal pozitsiyalar (Top-3):**
   - `E04_KPK_opp_disproof` / `E05_KPK_opp_draw` (`11,667` tugun, `3,776` GHI skip, `487` DAG tuguni) — 3 donali oddiy piyoda oppozitsiyasi `max_ply=12` da ham katta siklli qidiruv chaqirdi (`df-pn` qal'a/oppozitsiyani invariant sifatida bilmaydi!).
   - `C02_krk_d6_unbounded_draw_check` (`3,936` tugun, `927` GHI skip, `328` DAG tuguni).
   - `M06_Gardner5x5_start_d5` (`257` tugun, `592` DAG qirralari) — juftdan toq `max_ply` ga o'tganda universal tugunlar soni keskin oshishi ko'rindi.

4. **Boshqa metodlar bilan sinergiya:**
   - `E04/E05` dagi `11,667` tugunli oppozitsiya qidiruvi 2-bosqichdagi **`RZ-CDLL` (`A1`/`M2`)** va 3-bosqichdagi **`CEGAR-Fortress` (`A2`/`M1`)** uchun ideal o'lchov poligoni: invariant topilsa, bu `11,667` tugun bir necha o'n tugungacha tushishi kutiladi.
   - `3,776` GHI skip esa 3-bosqichdagi **`SCC-Cascade` (`A5`)** qanchalik zarurligini bevosita raqamlarda tasdiqlaydi.

5. **Tug'ilgan yangi kuzatuv:**
   - `M04_Gardner5x5_mate2` (`4k/4p/3K1/5/Q4`) aslida `1. Qa5#` (1 yurishda mat) ekani aniqlandi; keyingi bosqichlarda haqiqiy M2/M3 Gardner testlari alohida verifikatsiyadan o'tkaziladi.

---

## 6. Yakuniy Hukm
- **Verdict:** **`STRONG_PASS`**
- **Keyingi bosqich (1-bosqich):** `N1, N2, N5, N6`, `G1, G3, G10` va `M10` — kichik taxtalarda (`Mini4x4` to'liq, `Gardner5x5` kengaygan kesimlar) minimal Proof DAG masshtab qonuni (`C_min(s)`) va SCC-DAG qatlam anatomiyasini o'lchash.
