# Ilmiy Eksperiment Protokoli (`EXP-XXX` Standarti)

`PASS / PARTIAL / FAIL` yorlig'i yakuniy ilmiy xulosa chiqarish uchun yetarli emas: qaysi g'oya **nima uchun**, **qaysi pozitsiya rejimida**, **qanday xotira/vaqt narxida** ishlaganini va qanday yangi savollar tug'dirganini aniq saqlash shart. Har bir tajriba ham **Markdown hisobot** (`docs/experiments/EXP-XXX_<slug>.md`), ham **mashina-o'qiladigan log** (`data/experiments.jsonl` va `data/runs/EXP-XXX/positions.csv`) ko'rinishida yoziladi.

---

## 1. Reproduksion Sarlavha (Metadata Header)
Har bir eksperiment hujjatining boshida quyidagilar bo'lishi shart:
- `exp_id`: masalan, `EXP-000`
- `date`: ISO-8601 vaqt
- `git_commit`: joriy commit hash (yoki `uncommitted` bo'lsa izoh)
- `linked_ids`: bog'langan nazariya/gipoteza/algoritm/metod IDlari (`N#`, `G#`, `A#`, `M#`)
- `cli_command`: qayta ishga tushirish uchun aniq buyruq
- `rule_profile`: masalan, `FIDE-3fold-50move` / `Bounded-MaxPly`
- `hardware`: CPU / RAM / GPU qisqa ma'lumoti

## 2. Oldindan Ro'yxatdan O'tkazilgan Bashorat va Rad Etish Mezoni
Kod ishga tushishidan **oldin** yoziladi:
- **Gipoteza / bashorat:** nimani va qancha yaxshilanishni kutyapmiz (masalan, tugunlar soni `>= 2x` kamayishi, `wall_ms` oshmasligi)?
- **Rad etish mezoni (Falsification):** qanday aniq natija chiqsa gipoteza noto'g'ri yoki samarasiz deb topiladi?

## 3. Benchmark To'plami va Rejim Yorliqlari
Har bir pozitsiya alohida rejim teglari bilan belgilanadi:
- `variant`: `Mini4x4` | `Gardner5x5` | `LosAlamos6x6` | `Standard8x8`
- `regime`: `tactical_mate` | `endgame_exact` | `miniboard` | `fortress` | `cyclic_ghi`
- `piece_count`, `board_density`, `goal` (`ForceWin` / `ForceAtLeastDraw`), `max_ply`

## 4. Majburiy Miqdoriy Telemetriya (`positions.csv` va `experiments.jsonl`)
Har bir pozitsiya va umumiy yig'indi uchun yoziladigan maydonlar:
- **Qidiruv hajmi:** `nodes_expanded`, `leaves`, `tt_probes`, `tt_hits`, `tt_hit_rate`, `prune_hits`, `ghi_skips`, `max_depth_reached`
- **Vaqt va unumdorlik:** `wall_ms`, `nodes_per_sec`, `ns_per_node`
- **Xotira va Isbot hajmi (`N2`):** `proof_dag_nodes`, `proof_dag_edges`, `proof_max_depth`, `cert_bytes`, `compression_ratio` (`nodes_expanded / proof_dag_nodes`)
- **Xatosizlik (`M8`):** `verifier_status` (`VERIFIED_OK` | `SOUNDNESS_BUG` | `TIMEOUT` | `NOT_APPLICABLE`)
- **Etalon bilan taqqoslash (EXP-001+ dan boshlab):** `node_speedup` (`baseline_nodes / test_nodes`), `wall_speedup` (`baseline_ms / test_ms`), `dag_shrink` (`baseline_dag_nodes / test_dag_nodes`)

## 5. Chuqur Sifatli Diagnostika (Qualitative Post-Mortem)
Har bir hisobot quyidagi 5 savolga javob beradi:
1. **Qayerda zo'r ishladi?** (Qaysi rejimlarda eng katta yutuq berdi?)
2. **Qayerda yutqazdi va nega?** (Kesish foydasi vs hisoblash/xotira ustama xarajati — *pruning vs overhead tradeoff*)
3. **Eng qiyin va anomal pozitsiyalar (Top-3):** Nima uchun aynan shu pozitsiyalar eng ko'p tugun yoki GHI cheklovini chaqirdi?
4. **Boshqa metodlar bilan sinergiya:** Bu natija qaysi boshqa `A#/M#` metod bilan birlashsa zaif tomonini yopadi?
5. **Tug'ilgan yangi gipotezalar:** Eksperiment kutilmaganda qanday yangi qonuniyat ko'rsatdi?

## 6. Boyitilgan Xulosa Tasnifi (Enriched Verdict Taxonomy)
Oddiy `PASS/FAIL` o'rniga quyidagi 6 ta ilmiy hukmdan biri qo'yiladi:
- `BREAKTHROUGH` — Barcha asosiy rejimlarda `>= 10x` tugun va/yoki vaqt yutug'i, `0` soundness xatosi.
- `STRONG_PASS` — Etalondan aniq ustun (`>= 2x` tugun yoki DAG qisqarishi) va amaliy tezlikda ham foydali.
- `ALGO_PASS_IMPL_SLOW` — Tugunlar sonini keskin kamaytiradi, lekin har bir tugunga ketadigan vaqt (`ns_per_node`) hozircha ko'p (optimizatsiya yoki GPU kerak).
- `REGIME_SPECIFIC` — Faqat ayrim rejimlarda (masalan, yopiq qal'alarda yoki taktika) kuchli, umumiy o'yinda neytral/zaif.
- `INCONCLUSIVE` — Benchmark yetarli emas yoki vaqt/xotira chegarasi tufayli xulosa chiqarib bo'lmadi.
- `REFUTED_USEFUL` — Gipoteza rad etildi, lekin bu rad etish qaysi yo'ldan bormaslik kerakligini va yangi yo'nalishni aniq ko'rsatdi.
