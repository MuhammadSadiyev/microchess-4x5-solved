use anatomy::{build_reachable_graph, solve_retrograde, PawnlessSig, SolvedTable};
use board_core::{Board, Color, PieceKind, Variant};
use proof_core::SolveGoal;
use retro::{build_dense_wdl_pawnless, compress_wdl_bdd, compress_wdl_tt_retro, synthesize_strategy};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::process::Command;

fn get_git_commit() -> String {
    Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .and_then(|o| {
            if o.status.success() {
                Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
            } else {
                None
            }
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "uncommitted".to_string())
}

fn append_jsonl(line: &str) -> Result<(), String> {
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open("data/experiments.jsonl")
        .map_err(|e| e.to_string())?;
    writeln!(f, "{line}").map_err(|e| e.to_string())
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

pub fn run_exp011() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-011_tn_retro_compression");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let csv_path = out_dir.join("results.csv");
    let mut csv = File::create(&csv_path).map_err(|e| e.to_string())?;
    writeln!(
        csv,
        "id,variant,signature,legal_states,win_states,draw_states,loss_states,raw_2bit_bytes,shannon_h0_bits,shannon_h0_bytes,rle_bytes,bdd_nodes,bdd_bytes,bdd_ratio,bdd_eval_ns,bdd_errors,tt_best_rank,tt_core_bytes,tt_exceptions,tt_exc_rate,tt_total_bytes,tt_ratio,tt_errors,tt_build_ms"
    )
    .map_err(|e| e.to_string())?;

    println!("\n=== EXP-011: TN-Retro (ROBDD + TT-SVD + Exception Hash) Lossless Compression (G7, A6, M6) ===");
    println!(
        "{:<20} {:>8} {:>9} {:>8} {:>8} {:>9} {:>7} {:>8} {:>7} {:>6}",
        "ID", "Legal", "Raw2bit", "H0_B", "BDD_B", "BDD_x", "TT_Rank", "TT_TotB", "TT_x", "Errs"
    );

    let cases: &[(&str, Variant, &[PieceKind], &[PieceKind])] = &[
        ("T1_3x3_KRvsK", Variant::Micro3x3, &[PieceKind::Rook], &[]),
        ("T2_3x3_KQvsK", Variant::Micro3x3, &[PieceKind::Queen], &[]),
        (
            "T3_3x3_KQRvsK",
            Variant::Micro3x3,
            &[PieceKind::Queen, PieceKind::Rook],
            &[],
        ),
        ("T4_4x4_KRvsK", Variant::Mini4x4, &[PieceKind::Rook], &[]),
        ("T5_4x4_KQvsK", Variant::Mini4x4, &[PieceKind::Queen], &[]),
        (
            "T6_4x4_KRRvsK",
            Variant::Mini4x4,
            &[PieceKind::Rook, PieceKind::Rook],
            &[],
        ),
        ("T7_4x5_KRvsK", Variant::Mini4x5, &[PieceKind::Rook], &[]),
        ("T8_5x5_KRvsK", Variant::Gardner5x5, &[PieceKind::Rook], &[]),
        ("T9_6x6_KRvsK", Variant::LosAlamos6x6, &[PieceKind::Rook], &[]),
        ("T10_8x8_KRvsK", Variant::Standard8x8, &[PieceKind::Rook], &[]),
    ];

    let ranks = [2usize, 4, 8, 12, 16, 24, 32];
    let mut caches: HashMap<&'static str, HashMap<PawnlessSig, SolvedTable>> = HashMap::new();

    let mut total_lossless_errors = 0usize;
    let mut max_bdd_ratio = 0.0f64;
    let mut max_tt_ratio = 0.0f64;
    let mut bdd_wins_over_raw = 0usize;
    let mut tt_wins_over_raw = 0usize;
    let mut std_bdd_bytes = 0usize;
    let mut std_tt_bytes = 0usize;
    let mut std_raw_bytes = 0usize;

    for &(id, variant, w_extra, b_extra) in cases {
        let vname = variant.config().name;
        let cache = caches.entry(vname).or_default();
        let dense = build_dense_wdl_pawnless(variant, w_extra, b_extra, cache);

        let (_bdd, bdd_rep) = compress_wdl_bdd(dense.bdd_num_bits, &dense.bdd_dense);
        let tt_rep = compress_wdl_tt_retro(&dense, &ranks);

        let err_sum = bdd_rep.lossless_errors + tt_rep.best.lossless_errors;
        total_lossless_errors += err_sum;

        let bdd_ratio = dense.raw_2bit_bytes as f64 / bdd_rep.serialized_bytes.max(1) as f64;
        let tt_ratio = dense.raw_2bit_bytes as f64 / tt_rep.best.total_bytes.max(1) as f64;
        if bdd_ratio > max_bdd_ratio {
            max_bdd_ratio = bdd_ratio;
        }
        if tt_ratio > max_tt_ratio {
            max_tt_ratio = tt_ratio;
        }
        if bdd_rep.serialized_bytes < dense.raw_2bit_bytes {
            bdd_wins_over_raw += 1;
        }
        if tt_rep.best.total_bytes < dense.raw_2bit_bytes {
            tt_wins_over_raw += 1;
        }
        if id == "T10_8x8_KRvsK" {
            std_bdd_bytes = bdd_rep.serialized_bytes;
            std_tt_bytes = tt_rep.best.total_bytes;
            std_raw_bytes = dense.raw_2bit_bytes;
        }

        println!(
            "{:<20} {:>8} {:>9} {:>8} {:>8} {:>8.2}x {:>7} {:>8} {:>6.2}x {:>6}",
            id,
            dense.legal_states,
            dense.raw_2bit_bytes,
            dense.shannon_h0_bytes,
            bdd_rep.serialized_bytes,
            bdd_ratio,
            tt_rep.best.rank,
            tt_rep.best.total_bytes,
            tt_ratio,
            err_sum
        );

        writeln!(
            csv,
            "{},{},{},{},{},{},{},{},{:.4},{},{},{},{},{:.4},{:.2},{},{},{},{},{:.6},{},{:.4},{},{:.2}",
            id,
            vname,
            dense.signature,
            dense.legal_states,
            dense.n_win,
            dense.n_draw,
            dense.n_loss,
            dense.raw_2bit_bytes,
            dense.shannon_h0_bits,
            dense.shannon_h0_bytes,
            dense.rle_bytes,
            bdd_rep.node_count,
            bdd_rep.serialized_bytes,
            bdd_ratio,
            bdd_rep.eval_ns_per_state,
            bdd_rep.lossless_errors,
            tt_rep.best.rank,
            tt_rep.best.tt_core_bytes,
            tt_rep.best.exception_count,
            tt_rep.best.exception_rate,
            tt_rep.best.total_bytes,
            tt_ratio,
            tt_rep.best.lossless_errors,
            tt_rep.best.build_ms,
        )
        .map_err(|e| e.to_string())?;
    }

    if total_lossless_errors > 0 {
        return Err(format!(
            "EXP-011 lossless verification failed with {total_lossless_errors} errors!"
        ));
    }

    let verdict = if total_lossless_errors == 0 && max_bdd_ratio >= 2.0 && bdd_wins_over_raw > tt_wins_over_raw {
        "REGIME_SPECIFIC"
    } else if total_lossless_errors == 0 && tt_wins_over_raw >= 5 {
        "STRONG_PASS"
    } else {
        "REGIME_SPECIFIC"
    };

    let commit = get_git_commit();
    let json = format!(
        r#"{{"exp_id":"EXP-011","phase":4,"hypotheses":["G7","A6","M6"],"verdict":"{verdict}","cases":{},"bdd_wins_over_raw":{bdd_wins_over_raw},"tt_wins_over_raw":{tt_wins_over_raw},"max_bdd_ratio":{max_bdd_ratio:.3},"max_tt_ratio":{max_tt_ratio:.3},"std_raw_bytes":{std_raw_bytes},"std_bdd_bytes":{std_bdd_bytes},"std_tt_bytes":{std_tt_bytes},"lossless_errors":{total_lossless_errors},"git":"{commit}"}}"#,
        cases.len()
    );
    append_jsonl(&json)?;

    println!(
        "\nEXP-011 Verdict: {verdict} | bdd_wins={bdd_wins_over_raw}/{} (max {max_bdd_ratio:.2}x) | tt_wins={tt_wins_over_raw}/{} (max {max_tt_ratio:.2}x) | 8x8 KRK raw={std_raw_bytes}B bdd={std_bdd_bytes}B tt={std_tt_bytes}B | lossless_errors={total_lossless_errors}",
        cases.len(),
        cases.len()
    );
    Ok(())
}

pub fn run_exp012() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-012_sygus_synthesis");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let csv_path = out_dir.join("results.csv");
    let mut csv = File::create(&csv_path).map_err(|e| e.to_string())?;
    writeln!(
        csv,
        "id,variant,goal,oracle_states,raw_2bit_bytes,num_rules,prog_bytes,kolmogorov_ratio,cegis_rounds,weak_solved,counterexamples_left,strong_acc,strong_sample_n,dag_nodes,verifier_ok,build_ms,dsl_program"
    )
    .map_err(|e| e.to_string())?;

    println!("\n=== EXP-012: SyGuS Kolmogorov Strategy Synthesis & M8 Verification (G4, M9) ===");
    println!(
        "{:<22} {:>8} {:>8} {:>6} {:>9} {:>5} {:>6} {:>8} {:>7} {:>5}",
        "ID", "OracleN", "Raw2b_B", "ProgB", "Kolm_x", "Rnd", "Weak?", "StrAcc", "DAG_N", "M8"
    );

    let cases: &[(&str, Variant, &str, SolveGoal, usize)] = &[
        (
            "S1_3x3_KRvsK",
            Variant::Micro3x3,
            "2k/3/R1K w - - 0 1",
            SolveGoal::ForceWin {
                attacker: Color::White,
            },
            15_000,
        ),
        (
            "S2_3x4_KRvsK",
            Variant::Micro3x4,
            "2k/3/3/R1K w - - 0 1",
            SolveGoal::ForceWin {
                attacker: Color::White,
            },
            25_000,
        ),
        (
            "S3_4x4_KRvsK",
            Variant::Mini4x4,
            "3k/4/R3/K3 w - - 0 1",
            SolveGoal::ForceWin {
                attacker: Color::White,
            },
            40_000,
        ),
        (
            "S4_4x5_KRvsK",
            Variant::Mini4x5,
            "3k/4/4/R3/K3 w - - 0 1",
            SolveGoal::ForceWin {
                attacker: Color::White,
            },
            80_000,
        ),
        (
            "S5_5x5_KRvsK",
            Variant::Gardner5x5,
            "4k/5/5/R4/K4 w - - 0 1",
            SolveGoal::ForceWin {
                attacker: Color::White,
            },
            100_000,
        ),
        (
            "S6_6x6_KRvsK",
            Variant::LosAlamos6x6,
            "5k/6/6/6/R5/K5 w - - 0 1",
            SolveGoal::ForceWin {
                attacker: Color::White,
            },
            150_000,
        ),
        (
            "S7_8x8_KRvsK",
            Variant::Standard8x8,
            "4k3/8/8/8/8/8/R7/4K3 w - - 0 1",
            SolveGoal::ForceWin {
                attacker: Color::White,
            },
            450_000,
        ),
        (
            "S8_4x4_KQvsK",
            Variant::Mini4x4,
            "3k/4/Q3/K3 w - - 0 1",
            SolveGoal::ForceWin {
                attacker: Color::White,
            },
            40_000,
        ),
        (
            "S9_4x4_KPK_Draw",
            Variant::Mini4x4,
            "1k2/4/1P2/1K2 b - - 0 1",
            SolveGoal::ForceAtLeastDraw {
                defender: Color::Black,
            },
            40_000,
        ),
    ];

    let mut weak_solved_cnt = 0usize;
    let mut soundness_bugs = 0usize;
    let mut max_kolmogorov = 0.0f64;
    let mut sum_strong_acc = 0.0f64;

    for &(id, variant, fen, goal, max_states) in cases {
        let root = Board::from_fen(variant, fen)?;
        let graph = build_reachable_graph(&root, max_states)?;
        let outcomes = solve_retrograde(&graph);
        let mut oracle = HashMap::with_capacity(graph.states.len());
        for (idx, &k) in graph.keys.iter().enumerate() {
            oracle.insert(k, outcomes[idx]);
        }

        let res = synthesize_strategy(id, &root, goal, &oracle, &graph.states, 8, 12);
        let (dag_nodes, verifier_ok) = match &res.verified_report {
            Some(vr) => {
                if !vr.ok {
                    soundness_bugs += 1;
                    eprintln!("EXP-012 SOUNDNESS BUG on {id}: {:?}", vr.error);
                }
                (vr.dag_nodes, if vr.ok { "OK" } else { "BUG" })
            }
            None => (0, "NONE"),
        };

        if res.weak_solved {
            weak_solved_cnt += 1;
            if res.kolmogorov_ratio > max_kolmogorov {
                max_kolmogorov = res.kolmogorov_ratio;
            }
        }
        sum_strong_acc += res.strong_acc;

        let goal_str = match goal {
            SolveGoal::ForceWin { .. } => "Win",
            SolveGoal::ForceAtLeastDraw { .. } => "Draw",
        };

        println!(
            "{:<22} {:>8} {:>8} {:>6} {:>8.1}x {:>5} {:>6} {:>7.2}% {:>7} {:>5}",
            id,
            res.oracle_states,
            res.raw_2bit_bytes,
            res.prog_bytes,
            res.kolmogorov_ratio,
            res.cegis_rounds,
            if res.weak_solved { "YES" } else { "NO" },
            res.strong_acc * 100.0,
            dag_nodes,
            verifier_ok
        );

        writeln!(
            csv,
            "{},{},{},{},{},{},{},{:.2},{},{},{},{:.4},{},{},{},{:.2},\"{}\"",
            id,
            variant.config().name,
            goal_str,
            res.oracle_states,
            res.raw_2bit_bytes,
            res.program.rules.len(),
            res.prog_bytes,
            res.kolmogorov_ratio,
            res.cegis_rounds,
            res.weak_solved,
            res.counterexamples_left,
            res.strong_acc,
            res.strong_sample_n,
            dag_nodes,
            verifier_ok,
            res.build_ms,
            json_escape(&res.dsl_text)
        )
        .map_err(|e| e.to_string())?;
    }

    if soundness_bugs > 0 {
        return Err(format!("EXP-012 aborted: {soundness_bugs} soundness bugs!"));
    }

    let mean_strong_acc = sum_strong_acc / cases.len() as f64;
    let verdict = if weak_solved_cnt == cases.len() && max_kolmogorov >= 100.0 {
        "BREAKTHROUGH"
    } else if weak_solved_cnt >= 6 {
        "STRONG_PASS"
    } else {
        "REGIME_SPECIFIC"
    };

    let commit = get_git_commit();
    let json = format!(
        r#"{{"exp_id":"EXP-012","phase":4,"hypotheses":["G4","M9"],"verdict":"{verdict}","cases":{},"weak_solved":{weak_solved_cnt},"mean_strong_acc":{mean_strong_acc:.4},"max_kolmogorov_ratio":{max_kolmogorov:.2},"soundness_bugs":{soundness_bugs},"git":"{commit}"}}"#,
        cases.len()
    );
    append_jsonl(&json)?;

    println!(
        "\nEXP-012 Verdict: {verdict} | weak_solved={weak_solved_cnt}/{} | mean_strong_acc={:.2}% | max_kolmogorov={max_kolmogorov:.1}x | soundness_bugs={soundness_bugs}",
        cases.len(),
        mean_strong_acc * 100.0
    );
    Ok(())
}
