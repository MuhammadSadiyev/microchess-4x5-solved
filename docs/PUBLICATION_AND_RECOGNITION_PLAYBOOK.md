# `Microchess 4×5` Yechimini Rasman Ommaga E'lon Qilish va Ilmiy Tan Oldirish Bo'yicha To'liq Qo'llanma

Ushbu hujjat sizda tayyor turgan **`Microchess 4×5`** (`4/4` qoida talqinlari, `8` ta `.dag` isbot, `108` ta `.tb` baza va zero-dependency `microchess-verify`) paketini dunyo kompyuter shaxmati jamoatchiligi va ilmiy jurnallarda **rasman tan oldirish** uchun `1` dan `10` gacha bo'lgan batafsil, hech qanday bo'sh joy qoldirmaydigan qadamlarni o'z ichiga oladi.

---

## 1-qadam: Mualliflik ma'lumotlarini to'ldirish (**BAJARILDI**)

Nashr va DOI sizning nomingizga muhrlanishi uchun quyidagi ma'lumotlar barcha fayllarga kiritib chiqildi:
- **Muallif:** Mukhammad Sadiev (`Independent Researcher`)
- **Email:** `turunju8899@gmail.com`
- **ORCID:** [https://orcid.org/0009-0003-0959-567X](https://orcid.org/0009-0003-0959-567X)
- **GitHub:** [https://github.com/MuhammadSadiyev/microchess-4x5-solved](https://github.com/MuhammadSadiyev/microchess-4x5-solved)

To'ldirilgan fayllar: [LICENSE](file:///c:/Shaxmat%20yechimi/LICENSE), [CITATION.cff](file:///c:/Shaxmat%20yechimi/CITATION.cff), [README.md](file:///c:/Shaxmat%20yechimi/README.md), [paper/microchess_4x5_proof.tex](file:///c:/Shaxmat%20yechimi/paper/microchess_4x5_proof.tex).

---

## 2-qadam: Lokal tekshiruv va LaTeX maqolani PDF ga aylantirish

Hech qanday tashqi foydalanuvchi xato topa olmasligi uchun yuborishdan oldin kompyuteringizda quyidagi `3` tekshiruvni albatta bir marta ko'zdan kechiring:

1. **Testlar va mustaqil verifikator (`40/40` + `100%` `91.19M` holat):**
   ```powershell
   cargo test --workspace
   $dags = (Get-ChildItem data\proofs\*.dag | ForEach-Object { $_.FullName })
   cargo run --release -p microchess-verify -- --full-tb-audit --proofs @dags
   ```
   Yakunida `VERDICT: INDEPENDENTLY_VERIFIED_ALL_VARIANTS_CLOSED (4 variants)` va `5pc exhaustive=88320938` chiqqanini tekshiring (to'liq log: [microchess_4x5_FULL_TB_AUDIT.log](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_FULL_TB_AUDIT.log)).
2. **LaTeX → PDF kompilyatsiya (agar kompyuterda `MiKTeX`/`TeX Live` bo'lmasa):**
   - [Overleaf.com](https://www.overleaf.com) ga kiring (bepul) → **New Project → Upload Project**;
   - `paper/microchess_4x5_proof.tex` faylini yuklang va **Recompile** bosing;
   - Tayyor **PDF** ni yuklab oling (`paper/microchess_4x5_proof.pdf` sifatida ham saqlab qo'yishingiz mumkin).
   - Overleaf sizga bir vaqtda **arXiv uchun tayyor `.tar.gz` / manba paketi**ni ham tekshirib beradi.

---

## 3-qadam: Ochiq GitHub repozitoriyasi va `v1.0.0` relizini chiqarish

Ochiq kod — ilmiy ishonchlilikning birinchi sharti. [`.gitignore`](file:///c:/Shaxmat%20yechimi/.gitignore) allaqachon `data/tb/` (`455 MB`) ni chiqarib tashlaydi, shuning uchun barcha `8` ta `.dag` isbot (`~30 MB` jami) va `paper/` bemalol GitHub'ga yuklanadi.

```powershell
# Papka ichida Git ishga tushirish (agar hali yo'q bo'lsa)
git init
git add .gitignore Cargo.toml Cargo.lock LICENSE CITATION.cff README.md crates paper docs data/experiments.jsonl data/runs data/proofs
git status   # data/tb/ ko'rinmasligini va 8 ta .dag fayl qo'shilganini tekshiring
git commit -m "Release v1.0.0: Certified weak solutions for all 4 rulesets of 4x5 Microchess"
git branch -M main
git remote add origin https://github.com/MuhammadSadiyev/microchess-4x5-solved.git
git push -u origin main
git tag -a v1.0.0 -m "All 4 Microchess 4x5 variants weakly solved & independently verified"
git push origin v1.0.0
```

GitHub veb-interfeysida **Releases → Draft a new release → Tag: `v1.0.0` → Publish release** tugmasini bosing.

---

## 4-qadam: Zenodo (CERN) orqali rasmiy ilmiy DOI va `455 MB` TB arxivini muhrlash

GitHub kodi o'zgarishi mumkin, lekin **Zenodo DOI** (`10.5281/zenodo.xxxxxxx`) o'zgarmas mualliflik guvohnomasi va ilmiy iqtibos manbai beradi:

1. `data/tb/micro4x5/*.tb` (`108` ta fayl) ni bitta arxivga siqing:
   ```powershell
   Compress-Archive -Path data\tb\micro4x5\*.tb -DestinationPath microchess_4x5_tb_108strata.zip
   ```
2. [zenodo.org](https://zenodo.org) ga GitHub hisobingiz bilan kiring → **Account → GitHub** bo'limidan `microchess-4x5-solved` repozitoriyasini yoqing (*Toggle ON*).
3. GitHub'da `v1.0.0` relizini e'lon qilganingizda (yoki yangi `v1.0.1` teg bilan) Zenodo avtomatik ravishda snapshot olib **rasmiy DOI** beradi.
4. Zenodo'dagi o'sha yozuvga (yoki alohida dataset sifatida) `microchess_4x5_tb_108strata.zip` faylini va PDF maqolani ham biriktiring (Zenodo 50 GB gacha bepul saqlaydi).
5. Olingan haqiqiy DOI ni [README.md](file:///c:/Shaxmat%20yechimi/README.md), [CITATION.cff](file:///c:/Shaxmat%20yechimi/CITATION.cff) va [paper/microchess_4x5_proof.tex](file:///c:/Shaxmat%20yechimi/paper/microchess_4x5_proof.tex) ga qo'ying.

---

## 5-qadam: Preprint e'lon qilish (`arXiv` va/yoki `Zenodo/OSF`)

Maqolaning ustuvor sanasini (*priority claim*) dunyoga rasman e'lon qilish:

1. **arXiv (`cs.AI` asosiy, `cs.GT` qo'shimcha kategoriya):**
   - [arxiv.org](https://arxiv.org) da ro'yxatdan o'ting.
   - Eslatma: birinchi marta yuboruvchilardan *endorsement* (kafil olim tasdig'i) so'ralishi mumkin. Kafil topish uchun `cs.AI` / kompyuter shaxmati sohasida yaqinda maqola chiqargan tadqiqotchilarga (masalan, ICGA a'zolari yoki universitet professorlariga) GitHub + Zenodo DOI + PDF havolasini ilova qilib qisqa xat yuborsangiz, ko'pincha `microchess-verify` ishlayotganini ko'rgan tadqiqotchi 1–2 kunda endorsement beradi.
   - Yuklashda `paper/microchess_4x5_proof.tex` manba faylini yuboring (arXiv o'zi PDF quradi).
2. **Tezkor muqobil (bir zumda ochiq preprint):**
   - Endorsement kutmasdan darhol **Zenodo** (Publication → Working Paper / Preprint) va **OSF Preprints** (`osf.io/preprints`) ga PDF ni yuklab ikkita mustaqil DOI olishingiz mumkin — keyin buni arXiv'ga ham ko'chirasiz.

---

## 6-qadam: Nufuzli ilmiy jurnal va konferensiyaga yuborish (`ICGA` / `CG` / `ACG`)

Kombinatorik o'yinlar va shaxmat variantlarining yechilishi rasman tan olinadigan dunyodagi bosh minbarlar:

1. **ICGA Journal** (*International Computer Games Association Journal*, SAGE/IOS Press):
   - Gardner 5×5 (Mhalla & Prost, 2013), Checkers, Fanorona va boshqa o'yinlarning yechimlari aynan shu jurnalda rasmiy maqom olgan.
   - Jurnal talabi: aniq qoidalar ta'rifi, mustaqil qayta tekshirish (`microchess-verify`), murakkablik va endshpil bazasi statistikasi (hammasi `paper/microchess_4x5_proof.tex` da tayyor).
2. **Computers and Games (CG)** yoki **Advances in Computer Games (ACG)** (Springer LNCS):
   - Har yili/ikki yilda o'tadigan xalqaro konferensiya; qisqa va aniq kompyuter-isbot maqolalarini tez qabul qiladi.

### Jurnal muharririga tayyor xat shabloni (*Cover Letter*):
> Dear Editors of the ICGA Journal,
>
> Please consider our manuscript titled *"Independently Machine-Checked Weak Solutions for All Four Rulesets of 4×5 Microchess"* for publication.
>
> We prove that all four published rulesets of Dan Glimne's 4×5 Microchess (both `rbnk` and `knbr` layouts, with and without castling) have exact game-theoretic value **Draw**. Our proofs are backed by a shared 108-stratum <=5-piece retrograde tablebase (91,187,486 legal states, exhaustively Bellman-audited), an exact Castling Monotonicity Lemma, eight SHA-256-sealed strategy-DAG certificates, and a zero-dependency independent Rust verifier (`microchess-verify`) that checks all 91.19M tablebase entries and replays all eight proofs in ~27 seconds (or full audit in one command). All source code and certificates are publicly archived under MIT license at `<GitHub URL>` / `https://doi.org/10.5281/zenodo.24579901`.
>
> All source code and certificates are publicly archived under MIT license at `https://github.com/MuhammadSadiyev/microchess-4x5-solved` / `https://doi.org/10.5281/zenodo.24579901`.
>
> Sincerely, `Mukhammad Sadiev` (`ORCID: 0009-0003-0959-567X`, `turunju8899@gmail.com`)

---

## 7-qadam: Jamoatchilikka mustaqil tekshiruv chaqirig'i (3 ta asosiy maydon)

Ilmiy hamjamiyatning eng tezkor tekshiruvi forumlar orqali bo'ladi. Repozitoriya va DOI tayyor bo'lgach, quyidagi `3` joyda post qo'ying:

1. **TalkChess** (`talkchess.com` — *Programming / Engine Origins* bo'limi) — kompyuter shaxmati mualliflari va TB tadqiqotchilari yig'iladigan bosh forum.
2. **Fairy-Stockfish Discussions** (`github.com/fairy-stockfish/Fairy-Stockfish/discussions`) — chunki `[microchess:gardner]` varianti aynan Fairy-Stockfish da standart sifatida kiritilgan!
3. **ChessVariants.org** — Dan Glimne'ning *Microchess* sahifasi izohi yoki yangilik xabari sifatida.

### Forum uchun tayyor inglizcha e'lon shabloni:
> **Title:** All 4 rulesets of 4x5 Microchess weakly solved as Draw (with 0-dependency independent Rust verifier + SHA-256 proofs)
>
> Hello everyone,
>
> To eliminate ambiguity across the published rulesets of 4x5 Microchess (`rbnk` vs `knbr`, with and without castling), we have weakly solved and independently machine-checked **all four variants**:
> - `rbnk/p3/4/3P/RBNK w - - 0 1` (Fairy-Stockfish / PyChess): **Draw** (`2,991` & `285,143` DAG nodes)
> - `knbr/p3/4/3P/RBNK w - - 0 1` (Green Chess): **Draw** (`5,393` & `199,399` DAG nodes)
> - `knbr/p3/4/3P/RBNK w Qk - 0 1` (1997 castling rules): **Draw** (`42,334` & `241,676` DAG nodes)
> - `rbnk/p3/4/3P/RBNK w Qq - 0 1` (symmetric castling): **Draw** (`3,008` & `366,092` DAG nodes)
>
> You do **not** need to trust our `df-pn` solver or primary engine (`board-core`). We built a standalone zero-dependency Rust verifier (`crates/microchess-verify/src/main.rs`) using an independent 2D board and collision-free 22-byte state keys. To independently check all 8 SHA-256 proof DAGs and tablebases on your own machine:
> ```
> git clone <GitHub URL> && cd microchess-4x5-solved
> cargo run --release -p bench-lab -- exp022   # generates/caches 108 <=5pc .tb strata (0 errors)
> cargo run --release -p microchess-verify -- --proofs data/proofs/*.dag
> ```
> Preprint / Zenodo DOI: `<link>`. Independent verification runs and feedback are very welcome!

---

## 8-qadam: Ensiklopediya va shaxmat bazalarini yangilash (`Wikipedia`, `ChessVariants`, `Green Chess`)

**Muhim qoida:** Wikipedia birlamchi tadqiqot (*Original Research*) ni qabul qilmaydi; unga **arXiv/Zenodo DOI** yoki **ICGA Journal** manbasi chiqqandan keyin tahrir kiritiladi!

1. **Wikipedia** (*Minichess* maqolasi → *Microchess* bo'limi): *"All four 4×5 rulesets (`rbnk`/`knbr`, with/without castling) have been weakly solved as a draw with independently verified proof DAGs"* deb yozib, manba sifatida Zenodo/arXiv/ICGA DOI ni qo'shing.
2. **ChessVariants.org & PyChess / Fairy-Stockfish Wiki:** Yechim maqomini *"Solved: Draw"* ga yangilab, `.dag` sertifikatlar va `microchess-verify` havolasini biriktiring.

---

## 9-qadam: Tanqidchi yoki ekspert berishi mumkin bo'lgan 5 ta savol va tayyor javobingiz

| Ehtimoliy tanqid / savol | Sizning paketdagi aniq yechim (dalil bilan) |
| :--- | :--- |
| *"Siz boshqa Microchess (masalan `knbr` yoki rokirovkali) qoidasini yechgandirsiz?"* | **Yo'q:** Barcha 4 ta talqin (`rbnk`, `knbr`, `Qk`, `Qq`) alohida-alohida yechilgan va alohida `.dag` sertifikati bor. |
| *"O'zingizning shaxmat dvigatelingizda Perft yoki rokirovka xatosi bo'lsa-chi?"* | **Tekshirilgan:** Mutlaqo mustaqil 2D dvigatel (`microchess-verify`) birinchi qadamdayoq barcha 4 talqin Perft ini mustaqil tasdiqlaydi. |
| *"5-donali endshpil bazangiz ichida xato bo'lsa-chi?"* | **100% Audit:** `--full-tb-audit` barcha `108` ta `.tb` fayldagi **`91,187,486` ta** qonuniy holatning bittasini ham qoldirmay Bellman tenglamasi bo'yicha tekshiradi (`0` xato). |
| *"Rokirovkali talqinda rokirovkasiz TB dan foydalanish xato emasmi?"* | **Matematik lemma:** Faqat raqibning rokirovka huquqi `0` bo'lgandagina TB ishlatiladi (*Rokirovka Monotonligi Lemmasi*) — guvohning qo'shimcha huquqi faqat guvoh foydasiga ishlaydi; bu shart `microchess-verify` da qat'iy tekshiriladi. |
| *"64-bit Zobrist xesh kolliziyasi yoki GHI/50-yurish xatosi bo'lishi mumkinmi?"* | **Mumkin emas:** `df-pn` da `CycSlot` + `hmc_limit` ishlatilgan, ustiga-ustak mustaqil `microchess-verify` DAG larni hech qanday xeshsiz **kolliziyasiz `[u8; 22]` aniq holat kaliti** va haqiqiy `hmc` hisoblagichi bilan qayta o'ynab chiqadi. |

---

## 10-qadam: Nashrdan oldingi yakuniy nazorat ro'yxati

- [x] `LICENSE`, `CITATION.cff`, `README.md`, `paper/microchess_4x5_proof.tex` da muallif ismi (`Mukhammad Sadiev`), ORCID (`0009-0003-0959-567X`) va email (`turunju8899@gmail.com`) to'ldirildi
- [x] `--full-tb-audit` logi ([microchess_4x5_FULL_TB_AUDIT.log](file:///c:/Shaxmat%20yechimi/data/proofs/microchess_4x5_FULL_TB_AUDIT.log)) `91,187,486` holatda `0` xato bilan saqlangan
- [x] Reliz arxivlari (`release/microchess_4x5_tb_108strata.zip`, `release/microchess_4x5_arxiv_source.tar.gz`) va shablonlar (`release/SUBMISSION_TEMPLATES.md`) yaratildi
- [x] Lokal Git kommit, `v1.0.0` tegi va GitHub `origin` (`https://github.com/MuhammadSadiyev/microchess-4x5-solved.git`) tayyorlandi
- [ ] GitHub'da bo'sh `microchess-4x5-solved` repozitoriyasini yaratib `git push -u origin main --tags` bajarildi
- [ ] Overleaf da `paper/microchess_4x5_proof.tex` PDF ga yig'ildi
- [x] Zenodo da rasmiy DOI (`10.5281/zenodo.24579901`) band qilindi va fayllarga muhrlandi (`microchess_4x5_tb_108strata.zip` + PDF yuklashga tayyor)
- [ ] arXiv (va/yoki OSF/Zenodo preprint) da maqola e'lon qilindi
- [ ] ICGA Journal (yoki CG/ACG) ga maqola yuborildi
- [ ] TalkChess, Fairy-Stockfish Discussions va ChessVariants.org da mustaqil tekshiruv e'loni joylandi
