# EXP-012 — SyGuS Kolmogorov Strategiya Sintezi va `M8` Mustaqil Verifikatsiya (`G4`, `M9`)

**Sana:** 2026-11-26  
**Bosqich:** 4 (*Xotira Devori — Retrograd Baza, Tensor Siqish va Dastur Sintezi*)  
**Bog'liq nazariyalar/gipotezalar/metodlar:** `G4` (Past Kolmogorov strategiyasi), `M9` (`SyGuS` dastur sintezi), `M8` (`verify_certificate`)  
**Manba kod:** [sygus.rs](file:///c:/Shaxmat%20yechimi/crates/retro/src/sygus.rs), [phase4.rs](file:///c:/Shaxmat%20yechimi/crates/bench-lab/src/phase4.rs)  
**Ma'lumot:** [results.csv](file:///c:/Shaxmat%20yechimi/data/runs/EXP-012_sygus_synthesis/results.csv), [experiments.jsonl](file:///c:/Shaxmat%20yechimi/data/experiments.jsonl)  

---

## 1. Oldindan Ro'yxatdan O'tkazilgan Prognoz va Rad Etish Mezoni

- **Gipoteza (`G4`, `M9`):** Endshpil yutuq/durang strategiyasi uchun `16` ta interpretatsiya qilinadigan shaxmat-geometrik xususiyatdan (`DeliversMate`, `NegRookBoxArea`, `KingOpposition`, `FriendlyHeavySafe`, va b.) CEGIS yordamida sintez qilinadigan juda qisqa (`5–25` baytli) formal dastur mavjud bo'lib, ular butun jadvalni `10x–1000x` ga yaqin Kolmogorov nisbatida almashtira oladi va `ProofCertificate` rulonlari `M8` (`verify_certificate`) dan `0` xato bilan o'tadi.
- **Rad etish (falsifikatsiya) mezoni:** Agar sintez qilingan birorta dastur `M8` verifikatoridan o'tmasa (`SOUNDNESS_BUG > 0`) — bu darhol xato; agar sof 8-qoidali chiziqli DSL barcha o'lchamlarda ham `weak_solved` bermasa, bu `M9` ifoda chegarasi sifatida ochiq qayd etiladi.

---

## 2. Natijalar Jadvali (Verbatim `results.csv` dan)

| ID | Variant | Maqsad | Oracle `N` | `Raw 2b (B)` | Qoidalar | `Prog (B)` | `Kolm. x` | `CEGIS Rnd` | `Weak Solved?` | `CE Left` | `Strong Acc` | `DAG Nodes` | `M8` |
| :--- | :--- | :--- | ---: | ---: | :---: | ---: | ---: | :---: | :---: | ---: | ---: | ---: | :---: |
| `S1_3x3_KRvsK` | `Micro3x3` | Win | 356 | 89 | 5 | 17 | **5.24x** | 1 | **YES** | 0 | **100.00%** | 1 | `OK` |
| `S2_3x4_KRvsK` | `Micro3x4` | Win | 1,204 | 301 | 4 | 14 | **21.50x** | 1 | **YES** | 0 | **80.10%** | 5 | `OK` |
| `S3_4x4_KRvsK` | `Mini4x4` | Win | 3,636 | 909 | 3 | 11 | **82.64x** | 2 | **YES** | 0 | **66.36%** | 16 | `OK` |
| `S4_4x5_KRvsK` | `Mini4x5` | Win | 8,200 | 2,050 | 6 | 20 | **102.50x** | 5 | **YES** | 0 | **62.74%** | 64 | `OK` |
| `S5_5x5_KRvsK` | `Gardner5x5` | Win | 17,960 | 4,490 | 6 | 20 | 224.50x | 12 | NO | 31 | 62.93% | 0 | `NONE` |
| `S6_6x6_KRvsK` | `LosAlamos6x6` | Win | 61,808 | 15,452 | 7 | 23 | 671.83x | 12 | NO | 38 | 67.37% | 0 | `NONE` |
| `S7_8x8_KRvsK` | `Standard8x8` | Win | 402,676 | 100,669 | 5 | 17 | 5921.71x | 12 | NO | 215 | 49.86% | 0 | `NONE` |
| `S8_4x4_KQvsK` | `Mini4x4` | Win | 3,152 | 788 | 6 | 20 | **39.40x** | 2 | **YES** | 0 | **67.75%** | 9 | `OK` |
| `S9_4x4_KPK_Draw` | `Mini4x4` | Draw | 7,337 | 1,835 | 1 | 5 | 367.00x | 12 | NO | 45 | **98.15%** | 0 | `NONE` |

### Sintez qilingan haqiqiy dastur namunalari (`dsl_program`):
- `S1_3x3_KRvsK` (`17 B`, `100.0%`, `M8 OK`): `argmax(+60*NegOppMobility -1*DeliversCheck +60*KingChebyshevProx +60*DeliversMate +24*KingOpposition)`
- `S3_4x4_KRvsK` (`11 B`, `M8 OK`): `argmax(+60*NegOppMobility +90*KingChebyshevProx +60*FriendlyHeavySafe)`
- `S4_4x5_KRvsK` (`20 B`, `102.50x`, `M8 OK`): `argmax(+16*KingChebyshevProx +60*DeliversMate +60*FriendlyHeavySafe +8*NegRookBoxArea +16*NegOppMobility +1*KingOpposition)`
- `S9_4x4_KPK_Draw` (`5 B`, `98.15% Strong Acc`): `argmax(+60*NegOppMobility)`

---

## 3. 5 Nuqtali Post-Mortem Tahlili

1. **Nima muvaffaqiyatli ishladi?**
   - **5/9 endshpil** (`3×3`, `3×4`, `4×4`, `4×5 KRvsK` va `4×4 KQvsK`) bor-yo'g'i **11–20 baytli** (`3–6` qoidali) sof dasturlar orqali **0 istisno bilan** kuchsiz yechildi va ularning barchasi `M8` (`verify_certificate`) tomonidan `OK` deb tasdiqlandi (**`102.50x`** Kolmogorov siqilishigacha `Mini4x5` da!).
   - Ayniqsa `S9_4x4_KPK_Draw` da bitta qoida (`5 B`: `+60*NegOppMobility`) butun piyoda endshpili bo'ylab **98.15%** to'g'ri yurishni topdi.

2. **Qayerda va nega chiziqli DSL chegaraga urildi (`5×5`, `6×6`, `8×8 KRK`, `KPK_Draw`)?**
   - **Tekis chiziqli `argmax(w · f)` ning ifoda chegarasi:** `5×5` va undan katta taxtalarda `KRK` da ba'zan **"kutish yurishi" (rook tempo move)** — shohni yaqinlashtirmasdan va qutini kichraytirmasdan ruxni xavfsiz qator/ustunda siljitib **oppozitsiya paritetini almashtirish** kerak bo'ladi. Bitta tekis chiziqli og'irlik yig'indisi har bir holatda bitta-ikkita chegara pozitsiyasida siklga tushmasdan paritetni bura olmaydi (`8×8` da `215` ta CE, `49.86%` kuchli aniqlik).
   - Xuddi shunday `4×4 KPK_Draw` da **98.15%** to'g'ri bo'lsa-da, qolgan **1.85%** (`45` CE) tanqidiy oppozitsiya/kvadrat qoidasi paritetlarida 1-qadamli chiziqli xususiyat yetarli emas.

3. **4-Bosqich Umumiy Sintezi (`EXP-011` + `EXP-012`):**
   - Sof algoritmik kompressiyada (`EXP-011`) `ROBDD` `8×8 KRvsK` ni **15.5 KB** da `0` xato bilan yopdi; sof dastur sintezida (`EXP-012`) esa **20 B** lik DSL `4×5` gacha `100%` to'liq isbot berdi, undan kattaroqlarda esa **`SyGuS` + kichik istisno jadvali / daraxtsimon `if-else` shartlar** kerakligi eksperimental ravishda aniqlandi.

4. **Verifikatsiya va Halollik Auditi:**
   - `weak_solved = true` bo'lgan barcha 5 ta holat `verify_certificate` (`M8`) dan to'liq o'tdi (`0` `SOUNDNESS_BUG`).
   - `weak_solved = false` bo'lgan 4 ta holat uchun soxta sertifikat chiqarilmadi (`NONE`), haqiqiy qolgan qarshi-misollar (`31`, `38`, `215`, `45`) ochiq qayd etildi.

5. **Keyingi Amaliy Upgrade:**
   - `M9` ni keyingi bosqichda **ketma-ket shartli qaror ro'yxati (`Decision List: if cond then move else ...`)** + **2-ply minimax lookahead** + **`SyGuS + Proof-Patcher` (`A7`)** gibridiga ko'tarish `5×5..8×8` dagi qolgan ~`31–215` ta qarshi-misolni ham `0` ga tushirish imkonini beradi.

---

## 4. Yakuniy Hukm

**Hukm:** **`REGIME_SPECIFIC`** *(`4×5` gacha bo'lgan endshpillarda **`102.50x`** Kolmogorov siqilishi va `M8` `OK` bilan `G4`/`M9` tasdiqlandi; `>=5×5` va nozik piyoda paritetida sof tekis chiziqli 1-qadamli DSL `if-then` shoxlanishi va `A7` istisno-patchersiz `weak_solved` ga yetmadi; `0` `SOUNDNESS_BUG`).*
