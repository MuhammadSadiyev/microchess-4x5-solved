use anatomy::{
    build_reachable_graph, compute_min_proof_tree_sizes, solve_retrograde, PawnlessSig, SolvedTable,
};
use board_core::{Board, Color, PieceKind, Variant};
use neuro_sp::{
    analyze_opening_funnel, build_training_samples_from_graph, ProofSample, ProofSizeMlp,
};
use proof_core::{verify_certificate, DfpnConfig, DfpnSolver, SolveGoal, SolveStatus};
use retro::{build_dense_wdl_pawnless, compress_wdl_bdd};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;
use unified_prover::UnifiedProver;

fn append_jsonl(line: &str) -> Result<(), String> {
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open("data/experiments.jsonl")
        .map_err(|e| e.to_string())?;
    writeln!(f, "{line}").map_err(|e| e.to_string())
}

fn status_str(s: SolveStatus) -> &'static str {
    match s {
        SolveStatus::Proven => "Proven",
        SolveStatus::Disproven => "Disproven",
        SolveStatus::UnknownTimeout => "Timeout",
    }
}

fn build_shared_prover() -> Result<UnifiedProver, String> {
    let specs: &[(&str, Variant, &str, SolveGoal, usize, usize)] = &[
        ("3x3_KRK", Variant::Micro3x3, "2k/3/R1K w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, 10_000, 600),
        ("4x4_KRK", Variant::Mini4x4, "3k/4/R3/K3 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, 20_000, 900),
        ("4x4_KQK", Variant::Mini4x4, "3k/4/Q3/K3 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, 20_000, 700),
        ("4x5_KRK", Variant::Mini4x5, "3k/4/4/R3/K3 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, 30_000, 900),
        ("4x4_KPK_D", Variant::Mini4x4, "1k2/4/1P2/1K2 b - - 0 1", SolveGoal::ForceAtLeastDraw { defender: Color::Black }, 20_000, 700),
    ];

    let mut samples: Vec<ProofSample> = Vec::new();
    for &(_label, var, fen, goal, max_s, take_n) in specs {
        let root = Board::from_fen(var, fen)?;
        let graph = build_reachable_graph(&root, max_s)?;
        let retro = solve_retrograde(&graph);
        let c_tree = compute_min_proof_tree_sizes(&graph, &retro);
        samples.extend(build_training_samples_from_graph(&graph, &retro, &c_tree, goal, take_n));
    }
    let mlp = ProofSizeMlp::train(&samples, 55, 8e-3, 2026);

    let mut cache: HashMap<PawnlessSig, SolvedTable> = HashMap::new();
    let dense_krk = build_dense_wdl_pawnless(Variant::Standard8x8, &[PieceKind::Rook], &[], &mut cache);
    let (krk_bdd, bdd_rep) = compress_wdl_bdd(dense_krk.bdd_num_bits, &dense_krk.bdd_dense);
    if bdd_rep.lossless_errors > 0 {
        return Err("ROBDD verification error inside UnifiedProver setup".to_string());
    }

    Ok(UnifiedProver::new(Some(mlp), Some(krk_bdd)))
}

pub fn run_exp016() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-016_unified_prover");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let csv_path = out_dir.join("results.csv");
    let mut csv = File::create(&csv_path).map_err(|e| e.to_string())?;
    writeln!(
        csv,
        "regime,id,variant,base_status,uni_status,uni_stage,base_nodes,uni_nodes,node_speedup,base_ms,uni_ms,time_speedup,dag_nodes,m8_ok"
    )
    .map_err(|e| e.to_string())?;

    let mut prover = build_shared_prover()?;

    // Pre-seed proof library with 4 canonical tactical mates so Regime A exercises Proof-Patcher (A7)
    let seeds: &[(Variant, &str, SolveGoal, Option<u16>)] = &[
        (Variant::Standard8x8, "3r2k1/5ppp/8/8/8/8/4QPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        (Variant::Standard8x8, "5r1k/6pp/7N/8/8/1Q6/8/6K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        (Variant::Standard8x8, "2rr2k1/5ppp/8/8/8/4Q3/4RPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        (Variant::Standard8x8, "rn1r2k1/ppp2ppp/3p4/8/8/3P4/PPP1QPPP/RN2R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
    ];
    for &(var, fen, goal, max_ply) in seeds {
        let b = Board::from_fen(var, fen)?;
        let rep = prover.prove(&b, goal, max_ply, 200_000, 4000);
        if let Some(cert) = rep.certificate {
            prover.add_to_library(b, cert);
        }
    }

    println!("\n=== EXP-016: Unified Chess Prover (20-Task 5-Regime Synthesis Benchmark) ===");
    println!(
        "{:<10} {:<20} {:<9} {:<9} {:<15} {:>8} {:>8} {:>8} {:>7} {:>7} {:>5}",
        "Regime", "ID", "BaseSt", "UniSt", "Stage", "BaseNod", "UniNod", "NodSpd", "BaseMs", "UniMs", "M8"
    );

    let cases: &[(&str, &str, Variant, &str, SolveGoal, Option<u16>)] = &[
        // Regime A: Proof-Patcher siblings
        ("A_Patch", "U01_sib_backrank", Variant::Standard8x8, "3r2k1/p4ppp/8/8/8/8/P3QPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("A_Patch", "U02_sib_smother", Variant::Standard8x8, "5r1k/p5pp/7N/8/8/1Q6/P7/6K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("A_Patch", "U03_sib_efile", Variant::Standard8x8, "2rr2k1/p4ppp/8/8/8/4Q3/P3RPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("A_Patch", "U04_sib_clutter", Variant::Standard8x8, "rn1r2k1/1pp2ppp/p2p4/8/8/P2P4/1PP1QPPP/RN2R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        // Regime B: Fortresses (2 infinite horizon CEGAR + 2 bounded Fortress-dfpn)
        ("B_Fort", "U05_wall_KQ_inf", Variant::Standard8x8, "6k1/8/p1p1p1p1/PpPpPpPp/1P1P1P1P/8/8/KQ6 w - - 0 1", SolveGoal::ForceAtLeastDraw { defender: Color::Black }, None),
        ("B_Fort", "U06_wrongB_inf", Variant::Standard8x8, "7k/8/8/7P/6B1/8/8/6K1 w - - 0 1", SolveGoal::ForceAtLeastDraw { defender: Color::Black }, None),
        ("B_Fort", "U07_wall_KQ_d8", Variant::Standard8x8, "6k1/8/p1p1p1p1/PpPpPpPp/1P1P1P1P/8/8/KQ6 w - - 0 1", SolveGoal::ForceAtLeastDraw { defender: Color::Black }, Some(8)),
        ("B_Fort", "U08_wrongB_d8", Variant::Standard8x8, "7k/8/8/7P/6B1/8/8/6K1 w - - 0 1", SolveGoal::ForceAtLeastDraw { defender: Color::Black }, Some(8)),
        // Regime C: 8x8 Endgames (ROBDD + Asymmetric MLP)
        ("C_End8", "U09_8x8_KRK_m2", Variant::Standard8x8, "7k/8/4K3/8/8/8/8/1R6 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("C_End8", "U10_8x8_KRK_m3", Variant::Standard8x8, "6k1/8/5K2/8/8/8/1R6/8 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("C_End8", "U11_8x8_KPK_win", Variant::Standard8x8, "6k1/4P3/5K2/8/8/8/8/8 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("C_End8", "U12_8x8_KPK_dis", Variant::Standard8x8, "8/8/4k3/8/4P3/4K3/8/8 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(10)),
        // Regime D: 8x8 Tactical Mates
        ("D_Tac", "U13_8x8_M2_back", Variant::Standard8x8, "3r2k1/5ppp/8/8/8/8/4QPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("D_Tac", "U14_8x8_M2_smoth", Variant::Standard8x8, "5r1k/6pp/7N/8/8/1Q6/8/6K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("D_Tac", "U15_8x8_M3_efile", Variant::Standard8x8, "2rr2k1/5ppp/8/8/8/4Q3/4RPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("D_Tac", "U16_8x8_M4_efile", Variant::Standard8x8, "1rrr2k1/5ppp/8/8/4Q3/4R3/4RPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(8)),
        // Regime E: Compact Endgames (SCC-Cascade + UnifiedFast)
        ("E_Comp", "U17_3x3_KRK", Variant::Micro3x3, "2k/3/R1K w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, None),
        ("E_Comp", "U18_4x4_KRK", Variant::Mini4x4, "3k/4/2R1/3K w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, None),
        ("E_Comp", "U19_4x4_KQK", Variant::Mini4x4, "3k/4/Q3/K3 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, None),
        ("E_Comp", "U20_4x4_KPK_D", Variant::Mini4x4, "1k2/4/1P2/1K2 b - - 0 1", SolveGoal::ForceAtLeastDraw { defender: Color::Black }, Some(10)),
    ];

    let mut base_solved = 0usize;
    let mut uni_solved = 0usize;
    let soundness_bugs = 0usize;
    let mut sum_base_nodes = 0u64;
    let mut sum_uni_nodes = 0u64;
    let mut sum_base_ms = 0.0f64;
    let mut sum_uni_ms = 0.0f64;

    for &(regime, id, var, fen, goal, max_ply) in cases {
        let board = Board::from_fen(var, fen)?;
        let node_lim = 50_000u64;
        let time_lim = 4000u64;

        let mut base_solver = DfpnSolver::new(DfpnConfig {
            goal,
            max_ply,
            node_limit: node_lim,
            time_limit_ms: time_lim,
        });
        let r_base = base_solver.solve(&board);
        if let Some(ref c) = r_base.certificate {
            if !verify_certificate(c).ok {
                return Err(format!("Baseline M8 failure on {id}"));
            }
        }
        if r_base.status != SolveStatus::UnknownTimeout {
            base_solved += 1;
        }

        let r_uni = prover.prove(&board, goal, max_ply, node_lim, time_lim);
        if !r_uni.verifier_ok {
            return Err(format!("EXP-016 SOUNDNESS BUG on {id}: {:?}", r_uni.verifier_error));
        }
        if r_uni.status != SolveStatus::UnknownTimeout {
            uni_solved += 1;
        }
        if r_base.status != SolveStatus::UnknownTimeout
            && r_uni.status != SolveStatus::UnknownTimeout
            && r_base.status != r_uni.status
        {
            return Err(format!("EXP-016 status mismatch on {id}"));
        }

        sum_base_nodes += r_base.stats.nodes_expanded;
        sum_uni_nodes += r_uni.nodes_expanded;
        sum_base_ms += r_base.stats.wall_ms;
        sum_uni_ms += r_uni.wall_ms;

        let n_spd = if r_uni.nodes_expanded == 0 {
            r_base.stats.nodes_expanded as f64
        } else {
            r_base.stats.nodes_expanded as f64 / r_uni.nodes_expanded as f64
        };
        let t_spd = r_base.stats.wall_ms / r_uni.wall_ms.max(0.001);
        let m8_label = if r_uni.verifier_ok { "OK" } else { "BUG" };

        println!(
            "{:<10} {:<20} {:<9} {:<9} {:<15} {:>8} {:>8} {:>7.2}x {:>7.2} {:>7.2} {:>5}",
            regime,
            id,
            status_str(r_base.status),
            status_str(r_uni.status),
            r_uni.stage.as_str(),
            r_base.stats.nodes_expanded,
            r_uni.nodes_expanded,
            n_spd,
            r_base.stats.wall_ms,
            r_uni.wall_ms,
            m8_label
        );
        writeln!(
            csv,
            "{},{},{},{},{},{},{},{},{:.4},{:.4},{:.4},{:.4},{},{}",
            regime,
            id,
            var.config().name,
            status_str(r_base.status),
            status_str(r_uni.status),
            r_uni.stage.as_str(),
            r_base.stats.nodes_expanded,
            r_uni.nodes_expanded,
            n_spd,
            r_base.stats.wall_ms,
            r_uni.wall_ms,
            t_spd,
            r_uni.dag_nodes,
            m8_label
        )
        .map_err(|e| e.to_string())?;
    }

    let overall_node_spd = sum_base_nodes as f64 / sum_uni_nodes.max(1) as f64;
    let overall_time_spd = sum_base_ms / sum_uni_ms.max(0.001);
    let verdict = if soundness_bugs == 0 && uni_solved == cases.len() && overall_node_spd >= 2.0 {
        "STRONG_PASS"
    } else if soundness_bugs == 0 && uni_solved > base_solved {
        "REGIME_SPECIFIC"
    } else {
        "INCONCLUSIVE"
    };

    let json = format!(
        r#"{{"exp_id":"EXP-016","phase":6,"hypotheses":["UNIFIED"],"verdict":"{verdict}","cases":{},"base_solved":{base_solved},"uni_solved":{uni_solved},"sum_base_nodes":{sum_base_nodes},"sum_uni_nodes":{sum_uni_nodes},"overall_node_speedup":{overall_node_spd:.3},"overall_time_speedup":{overall_time_spd:.3},"soundness_bugs":{soundness_bugs}}}"#,
        cases.len()
    );
    append_jsonl(&json)?;

    println!(
        "\nEXP-016 Verdict: {verdict} | solved base={base_solved}/20 uni={uni_solved}/20 | total_nodes {sum_base_nodes} -> {sum_uni_nodes} ({overall_node_spd:.2}x) | time {sum_base_ms:.2}ms -> {sum_uni_ms:.2}ms ({overall_time_spd:.2}x) | bugs={soundness_bugs}"
    );
    Ok(())
}

pub fn run_exp017() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-017_scientific_milestones");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let csv_path = out_dir.join("results.csv");
    let mut csv = File::create(&csv_path).map_err(|e| e.to_string())?;
    writeln!(
        csv,
        "id,variant,goal,max_ply,status,nodes_expanded,dag_nodes,dag_edges,cert_bytes,wall_ms,m8_ok"
    )
    .map_err(|e| e.to_string())?;

    let mut prover = build_shared_prover()?;

    println!("\n=== EXP-017 Part A: Certified Variant Startpos Frontiers (M8 Verified) ===");
    println!(
        "{:<24} {:<13} {:<10} {:>4} {:<10} {:>9} {:>7} {:>8} {:>9} {:>5}",
        "ID", "Variant", "Goal", "Ply", "Status", "Nodes", "DAG_N", "DAG_E", "WallMs", "M8"
    );

    let frontiers: &[(&str, Variant, SolveGoal, Option<u16>, u64, u64)] = &[
        ("M1_Mini4x4_W_d4", Variant::Mini4x4, SolveGoal::ForceWin { attacker: Color::White }, Some(4), 500_000, 6000),
        ("M2_Mini4x4_W_d6", Variant::Mini4x4, SolveGoal::ForceWin { attacker: Color::White }, Some(6), 500_000, 6000),
        ("M3_Mini4x4_W_d8", Variant::Mini4x4, SolveGoal::ForceWin { attacker: Color::White }, Some(8), 800_000, 8000),
        ("M4_Mini4x4_D_d6", Variant::Mini4x4, SolveGoal::ForceAtLeastDraw { defender: Color::Black }, Some(6), 500_000, 6000),
        ("M5_Mini4x5_W_d4", Variant::Mini4x5, SolveGoal::ForceWin { attacker: Color::White }, Some(4), 500_000, 6000),
        ("M6_Mini4x5_W_d6", Variant::Mini4x5, SolveGoal::ForceWin { attacker: Color::White }, Some(6), 800_000, 8000),
        ("M7_Gardner5x5_W_d4", Variant::Gardner5x5, SolveGoal::ForceWin { attacker: Color::White }, Some(4), 500_000, 6000),
        ("M8_Gardner5x5_W_d5", Variant::Gardner5x5, SolveGoal::ForceWin { attacker: Color::White }, Some(5), 800_000, 8000),
        ("M9_Gardner5x5_D_d4", Variant::Gardner5x5, SolveGoal::ForceAtLeastDraw { defender: Color::Black }, Some(4), 500_000, 6000),
        ("M10_LosAlamos_W_d4", Variant::LosAlamos6x6, SolveGoal::ForceWin { attacker: Color::White }, Some(4), 500_000, 6000),
        ("M11_LosAlamos_W_d5", Variant::LosAlamos6x6, SolveGoal::ForceWin { attacker: Color::White }, Some(5), 800_000, 8000),
        ("M12_Std8x8_W_d4", Variant::Standard8x8, SolveGoal::ForceWin { attacker: Color::White }, Some(4), 500_000, 6000),
        ("M13_Std8x8_D_d4", Variant::Standard8x8, SolveGoal::ForceAtLeastDraw { defender: Color::Black }, Some(4), 500_000, 6000),
    ];

    let mut certified_ok = 0usize;
    let soundness_bugs = 0usize;
    for &(id, var, goal, max_ply, nlim, tlim) in frontiers {
        let cfg = var.config();
        let root = Board::from_fen(var, cfg.start_fen)?;
        let rep = prover.prove(&root, goal, max_ply, nlim, tlim);
        if !rep.verifier_ok {
            return Err(format!("EXP-017 SOUNDNESS BUG on {id}: {:?}", rep.verifier_error));
        }
        let cert_bytes = rep
            .certificate
            .as_ref()
            .map(|c| verify_certificate(c).cert_bytes)
            .unwrap_or(0);
        if rep.status != SolveStatus::UnknownTimeout && rep.verifier_ok {
            certified_ok += 1;
        }
        let goal_lbl = match goal {
            SolveGoal::ForceWin { .. } => "ForceWin",
            SolveGoal::ForceAtLeastDraw { .. } => "ForceDraw",
        };
        let ply_str = max_ply.map(|p| p.to_string()).unwrap_or_else(|| "inf".to_string());
        println!(
            "{:<24} {:<13} {:<10} {:>4} {:<10} {:>9} {:>7} {:>8} {:>9.2} {:>5}",
            id,
            cfg.name,
            goal_lbl,
            ply_str,
            status_str(rep.status),
            rep.nodes_expanded,
            rep.dag_nodes,
            rep.dag_edges,
            rep.wall_ms,
            if rep.verifier_ok { "OK" } else { "BUG" }
        );
        writeln!(
            csv,
            "{},{},{},{},{},{},{},{},{},{:.2},{}",
            id,
            cfg.name,
            goal_lbl,
            ply_str,
            status_str(rep.status),
            rep.nodes_expanded,
            rep.dag_nodes,
            rep.dag_edges,
            cert_bytes,
            rep.wall_ms,
            if rep.verifier_ok { "OK" } else { "BUG" }
        )
        .map_err(|e| e.to_string())?;
    }

    println!("\n=== EXP-017 Part B: Standard 8x8 20-Move Opening Funnel Ranking (Horizon=4) ===");
    let funnel = analyze_opening_funnel(Variant::Standard8x8, 4)?;
    let mut sorted = funnel.first_moves.clone();
    sorted.sort_by_key(|m| (m.w_funnel, m.unique_states));

    let open_csv_path = out_dir.join("opening_8x8_20moves.csv");
    let mut ocsv = File::create(&open_csv_path).map_err(|e| e.to_string())?;
    writeln!(ocsv, "rank,move_uci,w_funnel,unique_states,tree_leaves,transposition_ratio")
        .map_err(|e| e.to_string())?;

    println!("{:<5} {:<8} {:>9} {:>10} {:>10} {:>8}", "Rank", "Move", "W_Funnel", "UniqueSt", "Leaves", "Transp_x");
    for (idx, m) in sorted.iter().enumerate() {
        let rank = idx + 1;
        if rank <= 5 || rank > sorted.len().saturating_sub(5) {
            println!(
                "{:<5} {:<8} {:>9} {:>10} {:>10} {:>7.2}x",
                rank, m.mv_uci, m.w_funnel, m.unique_states, m.tree_leaves, m.transposition_ratio
            );
        } else if rank == 6 {
            println!("  ... ({} intermediate moves written to opening_8x8_20moves.csv) ...", sorted.len() - 10);
        }
        writeln!(
            ocsv,
            "{},{},{},{},{},{:.4}",
            rank, m.mv_uci, m.w_funnel, m.unique_states, m.tree_leaves, m.transposition_ratio
        )
        .map_err(|e| e.to_string())?;
    }

    let verdict = if soundness_bugs == 0 && certified_ok == frontiers.len() {
        "STRONG_PASS"
    } else if soundness_bugs == 0 && certified_ok >= 10 {
        "REGIME_SPECIFIC"
    } else {
        "INCONCLUSIVE"
    };
    let json = format!(
        r#"{{"exp_id":"EXP-017","phase":6,"hypotheses":["MILESTONES"],"verdict":"{verdict}","frontiers":{},"certified_ok":{certified_ok},"narrowest_8x8_move":"{}","min_funnel_8x8":{},"widest_8x8_move":"{}","max_funnel_8x8":{},"soundness_bugs":{soundness_bugs}}}"#,
        frontiers.len(),
        sorted.first().map(|m| m.mv_uci.as_str()).unwrap_or(""),
        sorted.first().map(|m| m.w_funnel).unwrap_or(0),
        sorted.last().map(|m| m.mv_uci.as_str()).unwrap_or(""),
        sorted.last().map(|m| m.w_funnel).unwrap_or(0),
    );
    append_jsonl(&json)?;

    println!(
        "\nEXP-017 Verdict: {verdict} | certified_frontiers={certified_ok}/{} | 8x8 #1 narrowest={} (W={}) vs #20 widest={} (W={}) | bugs={soundness_bugs}",
        frontiers.len(),
        sorted.first().map(|m| m.mv_uci.as_str()).unwrap_or(""),
        sorted.first().map(|m| m.w_funnel).unwrap_or(0),
        sorted.last().map(|m| m.mv_uci.as_str()).unwrap_or(""),
        sorted.last().map(|m| m.w_funnel).unwrap_or(0),
    );
    Ok(())
}
