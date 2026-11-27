use anatomy::{build_reachable_graph, RetroOutcome};
use board_core::{Board, Color, Variant};
use invariants::{
    prove_fortress_cegar, solve_scc_cascade, synthesize_dcbf, FortressDfpnSolver, FortressStatus,
};
use proof_core::{DfpnConfig, DfpnSolver, SolveGoal};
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

fn fortress_status_str(s: FortressStatus) -> &'static str {
    match s {
        FortressStatus::ProvenInfinite => "ProvenInfinite",
        FortressStatus::RefutedWithCti => "RefutedWithCti",
        FortressStatus::InconclusiveCap => "InconclusiveCap",
    }
}

fn retro_str(o: RetroOutcome) -> String {
    match o {
        RetroOutcome::Win(d) => format!("Win({d})"),
        RetroOutcome::Loss(d) => format!("Loss({d})"),
        RetroOutcome::Draw => "Draw".to_string(),
    }
}

pub fn run_exp008() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-008_cegar_fortress");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let csv_path = out_dir.join("results.csv");
    let mut csv = File::create(&csv_path).map_err(|e| e.to_string())?;
    writeln!(
        csv,
        "part,id,expected,status,strategy,graph_states,safe_states,pdr_iters,ctis,dag_nodes,base_nodes,oracle_nodes,node_speedup,fortress_cutoffs,verifier_ok,wall_ms"
    )
    .map_err(|e| e.to_string())?;

    println!("\n=== EXP-008 Part A: CEGAR-Fortress Infinite-Horizon IC3/PDR (N3, M1, A2) ===");
    println!(
        "{:<22} {:<15} {:<15} {:<16} {:>7} {:>7} {:>6} {:>7} {:>6}",
        "ID", "Expected", "Actual", "Strategy", "States", "Safe", "DAG_N", "WallMs", "OK"
    );

    let part_a: &[(&str, Variant, &str, Color, FortressStatus)] = &[
        ("F1_wall_KQ", Variant::Standard8x8, "6k1/8/p1p1p1p1/PpPpPpPp/1P1P1P1P/8/8/KQ6 w - - 0 1", Color::Black, FortressStatus::ProvenInfinite),
        ("F2_wall_KQR", Variant::Standard8x8, "6k1/8/p1p1p1p1/PpPpPpPp/1P1P1P1P/8/8/KQR5 w - - 0 1", Color::Black, FortressStatus::ProvenInfinite),
        ("F3_wrong_B_hP", Variant::Standard8x8, "7k/8/8/7P/6B1/8/8/6K1 w - - 0 1", Color::Black, FortressStatus::ProvenInfinite),
        ("F4_wrong_B_aP", Variant::Standard8x8, "k7/8/8/P7/1B6/8/8/1K6 w - - 0 1", Color::Black, FortressStatus::ProvenInfinite),
        ("F5_rook_pawn", Variant::Standard8x8, "7k/8/8/7P/8/8/8/6K1 w - - 0 1", Color::Black, FortressStatus::ProvenInfinite),
        ("F6_kpk_opp_4x4", Variant::Mini4x4, "1k2/4/1P2/1K2 b - - 0 1", Color::Black, FortressStatus::ProvenInfinite),
        ("F7_broken_wall_NEG", Variant::Standard8x8, "6k1/8/p1p1p1p1/PpPpPpP1/1P1P1P2/8/8/KQ6 w - - 0 1", Color::Black, FortressStatus::RefutedWithCti),
        ("F8_right_B_hP_NEG", Variant::Standard8x8, "7k/8/8/7P/5B2/8/8/6K1 w - - 0 1", Color::Black, FortressStatus::RefutedWithCti),
    ];

    let mut accuracy = 0usize;
    let mut soundness_bugs = 0usize;

    for &(id, variant, fen, defender, exp) in part_a {
        let board = Board::from_fen(variant, fen)?;
        let rep = prove_fortress_cegar(&board, defender, 120_000);
        if !rep.verifier_ok {
            soundness_bugs += 1;
            eprintln!("EXP-008 SOUNDNESS BUG on {id}: {:?}", rep.verifier_error);
        }
        if rep.status == exp {
            accuracy += 1;
        }
        println!(
            "{:<22} {:<15} {:<15} {:<16} {:>7} {:>7} {:>6} {:>7.2} {:>6}",
            id,
            fortress_status_str(exp),
            fortress_status_str(rep.status),
            rep.strategy,
            rep.graph_states,
            rep.safe_invariant_states,
            rep.dag_nodes,
            rep.wall_ms,
            rep.verifier_ok
        );
        writeln!(
            csv,
            "PartA,{},{},{},{},{},{},{},{},{},0,0,1.0,0,{},{:.3}",
            id,
            fortress_status_str(exp),
            fortress_status_str(rep.status),
            rep.strategy,
            rep.graph_states,
            rep.safe_invariant_states,
            rep.pdr_iterations,
            rep.ctis_eliminated,
            rep.dag_nodes,
            rep.verifier_ok,
            rep.wall_ms
        )
        .map_err(|e| e.to_string())?;
    }

    println!("\n=== EXP-008 Part B: G2 Fortress-Oracle df-pn vs Baseline df-pn ===");
    println!(
        "{:<22} {:>9} {:>9} {:>8} {:>8} {:>8} {:>7}",
        "ID", "BaseNod", "ForNod", "Spd(N)", "BaseMs", "ForMs", "Cutoffs"
    );

    let part_b: &[(&str, &str, SolveGoal, Option<u16>)] = &[
        ("O1_F1_wall_KQ_d8", "6k1/8/p1p1p1p1/PpPpPpPp/1P1P1P1P/8/8/KQ6 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(8)),
        ("O2_F3_wrong_B_d8", "7k/8/8/7P/6B1/8/8/6K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(8)),
        ("O3_F4_wrong_B_aP_d8", "k7/8/8/P7/1B6/8/8/1K6 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(8)),
        ("O4_F5_rook_pawn_d10", "7k/8/8/7P/8/8/8/6K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(10)),
        ("O5_F3_pre_entry_d8", "6k1/8/8/7P/6B1/8/8/6K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(8)),
        ("O6_F1_draw_goal_d8", "6k1/8/p1p1p1p1/PpPpPpPp/1P1P1P1P/8/8/KQ6 w - - 0 1", SolveGoal::ForceAtLeastDraw { defender: Color::Black }, Some(8)),
    ];

    let mut sum_base = 0u64;
    let mut sum_oracle = 0u64;
    let mut sum_cutoffs = 0u64;

    for &(id, fen, goal, max_ply) in part_b {
        let board = Board::from_fen(Variant::Standard8x8, fen)?;
        let mut base = DfpnSolver::new(DfpnConfig {
            goal,
            max_ply,
            node_limit: 2_000_000,
            time_limit_ms: 15_000,
        });
        let b_res = base.solve(&board);

        let mut for_solver = FortressDfpnSolver::new(goal, max_ply, 2_000_000, 15_000);
        let (f_res, f_st) = for_solver.solve(&board);

        if b_res.status != f_res.status {
            soundness_bugs += 1;
            eprintln!("EXP-008 Part B STATUS MISMATCH on {id}: base={:?}, oracle={:?}", b_res.status, f_res.status);
        }

        let spd = b_res.stats.nodes_expanded as f64 / f_st.nodes_expanded.max(1) as f64;
        sum_base += b_res.stats.nodes_expanded;
        sum_oracle += f_st.nodes_expanded;
        sum_cutoffs += f_st.fortress_cutoffs;

        println!(
            "{:<22} {:>9} {:>9} {:>7.1}x {:>8.2} {:>8.2} {:>7}",
            id,
            b_res.stats.nodes_expanded,
            f_st.nodes_expanded,
            spd,
            b_res.stats.wall_ms,
            f_st.wall_ms,
            f_st.fortress_cutoffs
        );

        writeln!(
            csv,
            "PartB,{},Match,Match,FortressOracle,0,0,0,0,0,{},{},{:.4},{},true,{:.3}",
            id,
            b_res.stats.nodes_expanded,
            f_st.nodes_expanded,
            spd,
            f_st.fortress_cutoffs,
            f_st.wall_ms
        )
        .map_err(|e| e.to_string())?;
    }

    let oracle_spd = sum_base as f64 / sum_oracle.max(1) as f64;
    let verdict = if soundness_bugs > 0 {
        "INCONCLUSIVE"
    } else if accuracy == part_a.len() && oracle_spd >= 10.0 {
        "BREAKTHROUGH"
    } else if accuracy == part_a.len() {
        "STRONG_PASS"
    } else {
        "REGIME_SPECIFIC"
    };

    println!(
        "\nEXP-008 Summary: PartA accuracy={}/{}, PartB oracle_speedup={:.2}x (base={} -> oracle={}), cutoffs={}, soundness_bugs={}, verdict={}",
        accuracy, part_a.len(), oracle_spd, sum_base, sum_oracle, sum_cutoffs, soundness_bugs, verdict
    );

    append_jsonl(&format!(
        "{{\"exp_id\":\"EXP-008\",\"git_commit\":\"{}\",\"linked\":[\"N3\",\"M1\",\"A2\",\"G2\"],\"part_a_acc\":{},\"part_a_total\":{},\"oracle_speedup\":{:.4},\"fortress_cutoffs\":{},\"soundness_bugs\":{},\"verdict\":\"{}\"}}",
        get_git_commit(),
        accuracy,
        part_a.len(),
        oracle_spd,
        sum_cutoffs,
        soundness_bugs,
        verdict
    ))?;

    if soundness_bugs > 0 {
        return Err(format!("EXP-008 failed with {soundness_bugs} soundness bugs!"));
    }
    Ok(())
}

pub fn run_exp009() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-009_dcbf");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let csv_path = out_dir.join("results.csv");
    let mut csv = File::create(&csv_path).map_err(|e| e.to_string())?;
    writeln!(
        csv,
        "id,variant,total_states,true_safe_states,init_viols,final_viols_zero,certified_safe,best_tau,coverage,root_certified,dag_nodes,verifier_ok,wall_ms"
    )
    .map_err(|e| e.to_string())?;

    println!("\n=== EXP-009: Automated CEGIS DCBF Synthesis (M4) ===");
    println!(
        "{:<20} {:<11} {:>7} {:>7} {:>6} {:>6} {:>7} {:>7} {:>6} {:>6}",
        "ID", "Variant", "|V|", "TrueSf", "InitV", "FinV0", "CertSf", "Cov%", "Root", "OK"
    );

    let specs: &[(&str, Variant, &str, Color)] = &[
        ("D1_3x4_KPK_draw", Variant::Micro3x4, "1k1/3/1P1/1K1 b - - 0 1", Color::Black),
        ("D2_4x4_KPK_draw", Variant::Mini4x4, "1k2/4/1P2/1K2 b - - 0 1", Color::Black),
        ("D3_4x5_KPK_draw", Variant::Mini4x5, "1k2/4/4/1P2/1K2 b - - 0 1", Color::Black),
        ("D4_5x5_KPK_draw", Variant::Gardner5x5, "1k3/5/5/1P3/1K3 b - - 0 1", Color::Black),
        ("D5_4x4_KR_vs_KR", Variant::Mini4x4, "1k2/4/r3/1R1K w - - 0 1", Color::Black),
        ("D6_4x4_KRK_win", Variant::Mini4x4, "3k/4/4/KR2 w - - 0 1", Color::White),
    ];

    let mut soundness_bugs = 0usize;
    let mut sum_cov = 0.0f64;
    let mut root_certs = 0usize;

    for &(id, variant, fen, defender) in specs {
        let board = Board::from_fen(variant, fen)?;
        let graph = build_reachable_graph(&board, 100_000)?;
        let rep = synthesize_dcbf(&graph, defender, 45);
        if !rep.verifier_ok {
            soundness_bugs += 1;
            eprintln!("EXP-009 SOUNDNESS BUG on {id}: {:?}", rep.verifier_error);
        }
        if rep.root_certified {
            root_certs += 1;
        }
        sum_cov += rep.coverage;

        println!(
            "{:<20} {:<11} {:>7} {:>7} {:>6} {:>6} {:>7} {:>6.1}% {:>6} {:>6}",
            id,
            variant.config().name,
            rep.total_states,
            rep.true_safe_states,
            rep.initial_violations,
            rep.final_violations_at_zero,
            rep.certified_safe_states,
            rep.coverage * 100.0,
            rep.root_certified,
            rep.verifier_ok
        );

        writeln!(
            csv,
            "{},{},{},{},{},{},{},{:.4},{:.4},{},{},{},{:.3}",
            id,
            variant.config().name,
            rep.total_states,
            rep.true_safe_states,
            rep.initial_violations,
            rep.final_violations_at_zero,
            rep.certified_safe_states,
            rep.best_tau,
            rep.coverage,
            rep.root_certified,
            rep.dag_nodes,
            rep.verifier_ok,
            rep.wall_ms
        )
        .map_err(|e| e.to_string())?;
    }

    let mean_cov = sum_cov / specs.len() as f64;
    let verdict = if soundness_bugs > 0 {
        "INCONCLUSIVE"
    } else if root_certs >= 4 && mean_cov >= 0.40 {
        "STRONG_PASS"
    } else {
        "REGIME_SPECIFIC"
    };

    println!(
        "\nEXP-009 Summary: mean_coverage={:.1}%, root_certified={}/{}, soundness_bugs={}, verdict={}",
        mean_cov * 100.0, root_certs, specs.len(), soundness_bugs, verdict
    );

    append_jsonl(&format!(
        "{{\"exp_id\":\"EXP-009\",\"git_commit\":\"{}\",\"linked\":[\"M4\"],\"graphs\":{},\"mean_coverage\":{:.4},\"root_certified\":{},\"soundness_bugs\":{},\"verdict\":\"{}\"}}",
        get_git_commit(),
        specs.len(),
        mean_cov,
        root_certs,
        soundness_bugs,
        verdict
    ))?;

    if soundness_bugs > 0 {
        return Err(format!("EXP-009 failed with {soundness_bugs} soundness bugs!"));
    }
    Ok(())
}

pub fn run_exp010() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-010_scc_cascade");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let csv_path = out_dir.join("results.csv");
    let mut csv = File::create(&csv_path).map_err(|e| e.to_string())?;
    writeln!(
        csv,
        "id,variant,total_states,num_strata,peak_stratum_states,mem_red,discrepancies,ghi_skips,root_outcome,tropical_cost,dag_nodes,dag_edges,verifier_ok,wall_ms"
    )
    .map_err(|e| e.to_string())?;

    println!("\n=== EXP-010: SCC-Cascade + Tropical Semiring + Parity Solver (N7, M5, A5) ===");
    println!(
        "{:<18} {:<11} {:>8} {:>6} {:>8} {:>6} {:>5} {:>4} {:>9} {:>7} {:>6}",
        "ID", "Variant", "|V|", "Strata", "PeakSt", "MemR", "Disc", "GHI", "Outcome", "DAG_N", "OK"
    );

    let specs: &[(&str, Variant, &str, usize)] = &[
        ("3x4_KPK_win", Variant::Micro3x4, "2k/3/1P1/1K1 w - - 0 1", 100_000),
        ("4x4_KPK_win", Variant::Mini4x4, "3k/4/1P2/1K2 w - - 0 1", 100_000),
        ("4x4_KPK_draw", Variant::Mini4x4, "1k2/4/1P2/1K2 b - - 0 1", 100_000),
        ("4x5_KPK_win", Variant::Mini4x5, "3k/4/4/1P2/1K2 w - - 0 1", 100_000),
        ("5x5_KPK_win", Variant::Gardner5x5, "4k/5/5/1P3/1K3 w - - 0 1", 200_000),
        ("6x6_KPK_win", Variant::LosAlamos6x6, "5k/6/6/6/1P4/1K4 w - - 0 1", 300_000),
        ("4x4_KR_vs_KP", Variant::Mini4x4, "3k/2p1/4/KR2 w - - 0 1", 300_000),
    ];

    let mut total_disc = 0usize;
    let mut total_ghi = 0u64;
    let mut soundness_bugs = 0usize;
    let mut sum_mem_red = 0.0f64;

    for &(id, variant, fen, max_states) in specs {
        let board = Board::from_fen(variant, fen)?;
        let graph = build_reachable_graph(&board, max_states)?;
        let rep = solve_scc_cascade(&graph);
        total_disc += rep.discrepancies_vs_retro;
        total_ghi += rep.ghi_skips;
        sum_mem_red += rep.memory_reduction_factor;
        if !rep.verifier_ok {
            soundness_bugs += 1;
            eprintln!("EXP-010 SOUNDNESS BUG on {id}: {:?}", rep.verifier_error);
        }

        println!(
            "{:<18} {:<11} {:>8} {:>6} {:>8} {:>5.2}x {:>5} {:>4} {:>9} {:>7} {:>6}",
            id,
            variant.config().name,
            rep.total_states,
            rep.num_strata,
            rep.peak_stratum_states,
            rep.memory_reduction_factor,
            rep.discrepancies_vs_retro,
            rep.ghi_skips,
            retro_str(rep.root_outcome),
            rep.dag_nodes,
            rep.verifier_ok
        );

        writeln!(
            csv,
            "{},{},{},{},{},{:.4},{},{},{},{},{},{},{},{:.3}",
            id,
            variant.config().name,
            rep.total_states,
            rep.num_strata,
            rep.peak_stratum_states,
            rep.memory_reduction_factor,
            rep.discrepancies_vs_retro,
            rep.ghi_skips,
            retro_str(rep.root_outcome),
            rep.root_proof_cost,
            rep.dag_nodes,
            rep.dag_edges,
            rep.verifier_ok,
            rep.wall_ms
        )
        .map_err(|e| e.to_string())?;
    }

    let mean_mem_red = sum_mem_red / specs.len() as f64;
    let verdict = if soundness_bugs > 0 || total_disc > 0 {
        "INCONCLUSIVE"
    } else {
        "STRONG_PASS"
    };

    println!(
        "\nEXP-010 Summary: discrepancies={}, ghi_skips={}, mean_mem_reduction={:.2}x, soundness_bugs={}, verdict={}",
        total_disc, total_ghi, mean_mem_red, soundness_bugs, verdict
    );

    append_jsonl(&format!(
        "{{\"exp_id\":\"EXP-010\",\"git_commit\":\"{}\",\"linked\":[\"N7\",\"M5\",\"A5\"],\"graphs\":{},\"discrepancies\":{},\"ghi_skips\":{},\"mean_mem_reduction\":{:.4},\"soundness_bugs\":{},\"verdict\":\"{}\"}}",
        get_git_commit(),
        specs.len(),
        total_disc,
        total_ghi,
        mean_mem_red,
        soundness_bugs,
        verdict
    ))?;

    if soundness_bugs > 0 || total_disc > 0 {
        return Err(format!("EXP-010 failed (disc={total_disc}, bugs={soundness_bugs})"));
    }
    Ok(())
}
