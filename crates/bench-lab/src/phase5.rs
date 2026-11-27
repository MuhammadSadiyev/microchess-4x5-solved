use anatomy::{build_reachable_graph, compute_min_proof_tree_sizes, solve_retrograde};
use board_core::{Board, Color, Variant};
use neuro_sp::{
    analyze_opening_funnel, benchmark_mlp_ns_per_call, build_training_samples_from_graph,
    evaluate_mlp, run_tropical_sp, FunnelSolver, LocalSpPrior, MlpProofPrior, ProofSample,
    ProofSizeMlp,
};
use proof_core::{verify_certificate, DfpnConfig, DfpnSolver, SolveGoal, SolveStatus};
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

fn status_str(s: SolveStatus) -> &'static str {
    match s {
        SolveStatus::Proven => "Proven",
        SolveStatus::Disproven => "Disproven",
        SolveStatus::UnknownTimeout => "Timeout",
    }
}

fn train_shared_ps_mlp() -> Result<(ProofSizeMlp, f32, f32, f32, f32, f64), String> {
    let specs: &[(&str, Variant, &str, SolveGoal, usize, usize)] = &[
        ("3x3_KRK", Variant::Micro3x3, "2k/3/R1K w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, 10_000, 600),
        ("4x4_KRK", Variant::Mini4x4, "3k/4/R3/K3 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, 20_000, 900),
        ("4x4_KQK", Variant::Mini4x4, "3k/4/Q3/K3 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, 20_000, 700),
        ("4x5_KRK", Variant::Mini4x5, "3k/4/4/R3/K3 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, 30_000, 900),
        ("4x4_KPK_D", Variant::Mini4x4, "1k2/4/1P2/1K2 b - - 0 1", SolveGoal::ForceAtLeastDraw { defender: Color::Black }, 20_000, 700),
    ];

    let mut all_samples: Vec<ProofSample> = Vec::new();
    for &(_label, var, fen, goal, max_s, take_n) in specs {
        let root = Board::from_fen(var, fen)?;
        let graph = build_reachable_graph(&root, max_s)?;
        let retro = solve_retrograde(&graph);
        let c_tree = compute_min_proof_tree_sizes(&graph, &retro);
        all_samples.extend(build_training_samples_from_graph(&graph, &retro, &c_tree, goal, take_n));
    }

    let mut train_samples = Vec::new();
    let mut val_samples = Vec::new();
    for (i, s) in all_samples.into_iter().enumerate() {
        if i % 5 == 0 {
            val_samples.push(s);
        } else {
            train_samples.push(s);
        }
    }

    let mlp = ProofSizeMlp::train(&train_samples, 55, 8e-3, 2026);
    let val_m = evaluate_mlp(&mlp, &val_samples);

    // Zero-shot OOD evaluation on Gardner5x5 KRK
    let ood_root = Board::from_fen(Variant::Gardner5x5, "4k/5/5/R4/K4 w - - 0 1")?;
    let ood_graph = build_reachable_graph(&ood_root, 30_000)?;
    let ood_retro = solve_retrograde(&ood_graph);
    let ood_ctree = compute_min_proof_tree_sizes(&ood_graph, &ood_retro);
    let ood_goal = SolveGoal::ForceWin { attacker: Color::White };
    let ood_samples = build_training_samples_from_graph(&ood_graph, &ood_retro, &ood_ctree, ood_goal, 1200);
    let ood_m = evaluate_mlp(&mlp, &ood_samples);
    let ns_per_call = benchmark_mlp_ns_per_call(&mlp, &ood_root, ood_goal, 20_000);

    Ok((mlp, val_m.mse, val_m.r2_pn, ood_m.mse, ood_m.r2_pn, ns_per_call))
}

pub fn run_exp013() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-013_ps_dfpn");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let csv_path = out_dir.join("results.csv");
    let mut csv = File::create(&csv_path).map_err(|e| e.to_string())?;
    writeln!(
        csv,
        "id,variant,base_status,ps_status,base_nodes,ps_nodes,node_speedup,base_ms,ps_ms,time_speedup,m8_ok"
    )
    .map_err(|e| e.to_string())?;

    let (mlp, val_mse, val_r2, ood_mse, ood_r2, ns_per_call) = train_shared_ps_mlp()?;
    println!("\n=== EXP-013: PS-dfpn Neural Proof-Size Prior (G6, A3) ===");
    println!(
        "  MLP Eval: val_MSE={val_mse:.3} (R2_pn={val_r2:.3}) | OOD 5x5_KRK MSE={ood_mse:.3} (R2_pn={ood_r2:.3}) | Latency={ns_per_call:.1} ns/call"
    );
    println!(
        "{:<22} {:<9} {:<9} {:>9} {:>9} {:>8} {:>8} {:>8} {:>7} {:>5}",
        "ID", "BaseSt", "PS_St", "BaseNod", "PS_Nod", "NodSpd", "BaseMs", "PS_Ms", "TmSpd", "M8"
    );

    let cases: &[(&str, Variant, &str, SolveGoal, Option<u16>)] = &[
        ("P01_8x8_M2_backrank", Variant::Standard8x8, "3r2k1/5ppp/8/8/8/8/4QPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P02_8x8_M2_smother", Variant::Standard8x8, "5r1k/6pp/7N/8/8/1Q6/8/6K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P03_8x8_M3_efile", Variant::Standard8x8, "2rr2k1/5ppp/8/8/8/4Q3/4RPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("P04_8x8_M4_efile", Variant::Standard8x8, "1rrr2k1/5ppp/8/8/4Q3/4R3/4RPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(8)),
        ("P05_8x8_KQK_m2", Variant::Standard8x8, "7k/8/5K2/8/8/8/8/Q7 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P06_8x8_KRK_m2", Variant::Standard8x8, "7k/8/4K3/8/8/8/8/1R6 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P07_8x8_KPK_win", Variant::Standard8x8, "6k1/4P3/5K2/8/8/8/8/8 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("P08_8x8_KPK_draw_dis", Variant::Standard8x8, "8/8/4k3/8/4P3/4K3/8/8 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(10)),
        ("P09_8x8_KPK_draw_def", Variant::Standard8x8, "8/8/4k3/8/4P3/4K3/8/8 w - - 0 1", SolveGoal::ForceAtLeastDraw { defender: Color::Black }, Some(10)),
        ("P10_4x4_KRK_exact", Variant::Mini4x4, "3k/4/2R1/3K w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, None),
        ("P11_4x5_KRK_m8", Variant::Mini4x5, "3k/4/4/R3/K3 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(12)),
        ("P12_5x5_KRK_m8", Variant::Gardner5x5, "4k/5/5/R4/K4 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(10)),
    ];

    let prior = MlpProofPrior::new(mlp, 16, None);
    let mut sum_base_nodes = 0u64;
    let mut sum_ps_nodes = 0u64;
    let mut sum_base_ms = 0.0f64;
    let mut sum_ps_ms = 0.0f64;
    let mut soundness_bugs = 0usize;
    let mut both_solved = 0usize;
    let mut ps_wins = 0usize;

    for &(id, var, fen, goal, max_ply) in cases {
        let board = Board::from_fen(var, fen)?;
        let cfg = DfpnConfig {
            goal,
            max_ply,
            node_limit: 500_000,
            time_limit_ms: 4000,
        };
        let mut s_base = DfpnSolver::new(cfg);
        let r_base = s_base.solve(&board);
        if let Some(ref c) = r_base.certificate {
            if !verify_certificate(c).ok {
                soundness_bugs += 1;
            }
        }

        let mut s_ps = DfpnSolver::new(cfg);
        let r_ps = s_ps.solve_with_prior(&board, &prior);
        let mut m8_ok = "NONE";
        if let Some(ref c) = r_ps.certificate {
            let vr = verify_certificate(c);
            if !vr.ok {
                soundness_bugs += 1;
                m8_ok = "BUG";
                eprintln!("EXP-013 SOUNDNESS BUG on {id}: {:?}", vr.error);
            } else {
                m8_ok = "OK";
            }
        }

        if r_base.status != SolveStatus::UnknownTimeout && r_ps.status != SolveStatus::UnknownTimeout {
            both_solved += 1;
            if r_base.status != r_ps.status {
                return Err(format!("EXP-013 status mismatch on {id}: {:?} vs {:?}", r_base.status, r_ps.status));
            }
            if r_ps.stats.nodes_expanded < r_base.stats.nodes_expanded {
                ps_wins += 1;
            }
        }

        sum_base_nodes += r_base.stats.nodes_expanded;
        sum_ps_nodes += r_ps.stats.nodes_expanded;
        sum_base_ms += r_base.stats.wall_ms;
        sum_ps_ms += r_ps.stats.wall_ms;

        let n_spd = r_base.stats.nodes_expanded as f64 / r_ps.stats.nodes_expanded.max(1) as f64;
        let t_spd = r_base.stats.wall_ms / r_ps.stats.wall_ms.max(0.001);

        println!(
            "{:<22} {:<9} {:<9} {:>9} {:>9} {:>7.2}x {:>8.2} {:>8.2} {:>6.2}x {:>5}",
            id,
            status_str(r_base.status),
            status_str(r_ps.status),
            r_base.stats.nodes_expanded,
            r_ps.stats.nodes_expanded,
            n_spd,
            r_base.stats.wall_ms,
            r_ps.stats.wall_ms,
            t_spd,
            m8_ok
        );

        writeln!(
            csv,
            "{},{},{},{},{},{},{:.4},{:.4},{:.4},{:.4},{}",
            id,
            var.config().name,
            status_str(r_base.status),
            status_str(r_ps.status),
            r_base.stats.nodes_expanded,
            r_ps.stats.nodes_expanded,
            n_spd,
            r_base.stats.wall_ms,
            r_ps.stats.wall_ms,
            t_spd,
            m8_ok
        )
        .map_err(|e| e.to_string())?;
    }

    if soundness_bugs > 0 {
        return Err(format!("EXP-013 aborted: {soundness_bugs} soundness bugs!"));
    }

    let overall_node_spd = sum_base_nodes as f64 / sum_ps_nodes.max(1) as f64;
    let overall_time_spd = sum_base_ms / sum_ps_ms.max(0.001);
    let verdict = if overall_node_spd >= 2.0 && overall_time_spd >= 1.5 {
        "STRONG_PASS"
    } else if overall_node_spd >= 1.5 && overall_time_spd < 1.0 {
        "ALGO_PASS_IMPL_SLOW"
    } else if overall_node_spd >= 1.05 || ps_wins >= 4 {
        "REGIME_SPECIFIC"
    } else {
        "REFUTED_USEFUL"
    };

    let commit = get_git_commit();
    let json = format!(
        r#"{{"exp_id":"EXP-013","phase":5,"hypotheses":["G6","A3"],"verdict":"{verdict}","cases":{},"both_solved":{both_solved},"ps_node_wins":{ps_wins},"val_mse":{val_mse:.4},"val_r2_pn":{val_r2:.4},"ood_mse":{ood_mse:.4},"ood_r2_pn":{ood_r2:.4},"mlp_ns_per_call":{ns_per_call:.2},"overall_node_speedup":{overall_node_spd:.3},"overall_time_speedup":{overall_time_spd:.3},"soundness_bugs":{soundness_bugs},"git":"{commit}"}}"#,
        cases.len()
    );
    append_jsonl(&json)?;

    println!(
        "\nEXP-013 Verdict: {verdict} | node_speedup={overall_node_spd:.2}x | time_speedup={overall_time_spd:.2}x | ps_wins={ps_wins}/{both_solved} | bugs={soundness_bugs}"
    );
    Ok(())
}

pub fn run_exp014() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-014_funnel_solver");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let csv_path = out_dir.join("results.csv");
    let mut csv = File::create(&csv_path).map_err(|e| e.to_string())?;
    writeln!(
        csv,
        "part,id,variant,metric_a,metric_b,metric_c,base_nodes,funnel_nodes,node_speedup,base_ms,funnel_ms,m8_ok"
    )
    .map_err(|e| e.to_string())?;

    println!("\n=== EXP-014 Part A: Opening Bottleneck Quantification Across Variants (G9) ===");
    println!(
        "{:<18} {:>4} {:>5} {:>8} {:>9} {:>8} {:>9} {:>9} {:>9} {:>7}",
        "Variant", "Ply", "Mvs", "MinMove", "MinFun", "MaxMove", "MaxFun", "BtRatio", "Mean/Min", "WallMs"
    );

    let variants: &[(&str, Variant, u8)] = &[
        ("F1_Mini4x4", Variant::Mini4x4, 5),
        ("F2_Mini4x5", Variant::Mini4x5, 4),
        ("F3_Gardner5x5", Variant::Gardner5x5, 4),
        ("F4_LosAlamos6x6", Variant::LosAlamos6x6, 4),
        ("F5_Standard8x8", Variant::Standard8x8, 4),
    ];

    let mut max_bottleneck_ratio = 0.0f64;
    let mut std_bottleneck_ratio = 0.0f64;
    for &(id, var, ply) in variants {
        let rep = analyze_opening_funnel(var, ply)?;
        if rep.bottleneck_ratio > max_bottleneck_ratio {
            max_bottleneck_ratio = rep.bottleneck_ratio;
        }
        if var == Variant::Standard8x8 {
            std_bottleneck_ratio = rep.bottleneck_ratio;
        }
        println!(
            "{:<18} {:>4} {:>5} {:>8} {:>9} {:>8} {:>9} {:>8.2}x {:>8.2}x {:>7.2}",
            id,
            rep.horizon_ply,
            rep.first_moves.len(),
            rep.narrowest_move,
            rep.min_funnel,
            rep.widest_move,
            rep.max_funnel,
            rep.bottleneck_ratio,
            rep.mean_to_min_ratio,
            rep.wall_ms
        );
        writeln!(
            csv,
            "A_FUNNEL,{},{},{},{},{},{},{},{:.4},{:.4},{:.4},OK",
            id,
            var.config().name,
            rep.narrowest_move,
            rep.min_funnel,
            rep.max_funnel,
            rep.total_unique_states,
            rep.first_moves.len(),
            rep.bottleneck_ratio,
            rep.mean_to_min_ratio,
            rep.wall_ms
        )
        .map_err(|e| e.to_string())?;
    }

    println!("\n=== EXP-014 Part B: FUNNEL-Solver vs Baseline df-pn (A4, M8) ===");
    println!(
        "{:<22} {:<9} {:<9} {:>9} {:>9} {:>8} {:>8} {:>8} {:>5}",
        "ID", "BaseSt", "Fun_St", "BaseNod", "Fun_Nod", "NodSpd", "BaseMs", "Fun_Ms", "M8"
    );

    let (mlp, _, _, _, _, _) = train_shared_ps_mlp()?;
    let inner_prior = MlpProofPrior::new(mlp, 12, None);

    let cases: &[(&str, Variant, &str, SolveGoal, Option<u16>)] = &[
        ("B1_Mini4x4_start_d4", Variant::Mini4x4, Variant::Mini4x4.config().start_fen, SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("B2_Mini4x4_start_d6", Variant::Mini4x4, Variant::Mini4x4.config().start_fen, SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("B3_Gardner5x5_d4", Variant::Gardner5x5, Variant::Gardner5x5.config().start_fen, SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("B4_LosAlamos_d4", Variant::LosAlamos6x6, Variant::LosAlamos6x6.config().start_fen, SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("B5_Std8x8_start_d4", Variant::Standard8x8, Variant::Standard8x8.config().start_fen, SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("B6_Kiwipete_d3", Variant::Standard8x8, "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(3)),
        ("B7_8x8_M2_smother", Variant::Standard8x8, "5r1k/6pp/7N/8/8/1Q6/8/6K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("B8_8x8_M3_efile", Variant::Standard8x8, "2rr2k1/5ppp/8/8/8/4Q3/4RPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("B9_8x8_M4_efile", Variant::Standard8x8, "1rrr2k1/5ppp/8/8/4Q3/4R3/4RPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(8)),
        ("B10_4x4_KRK_exact", Variant::Mini4x4, "3k/4/2R1/3K w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, None),
    ];

    let mut sum_base = 0u64;
    let mut sum_fun = 0u64;
    let mut sum_base_ms = 0.0f64;
    let mut sum_fun_ms = 0.0f64;
    let mut soundness_bugs = 0usize;
    let mut fun_wins = 0usize;

    for &(id, var, fen, goal, max_ply) in cases {
        let board = Board::from_fen(var, fen)?;
        let cfg = DfpnConfig {
            goal,
            max_ply,
            node_limit: 500_000,
            time_limit_ms: 5000,
        };
        let mut s_base = DfpnSolver::new(cfg);
        let r_base = s_base.solve(&board);
        let r_fun = FunnelSolver::solve(&board, cfg, &inner_prior, 2);

        let mut m8_ok = "NONE";
        if let Some(ref c) = r_fun.certificate {
            let vr = verify_certificate(c);
            if !vr.ok {
                soundness_bugs += 1;
                m8_ok = "BUG";
                eprintln!("EXP-014 SOUNDNESS BUG on {id}: {:?}", vr.error);
            } else {
                m8_ok = "OK";
            }
        }
        if r_base.status != SolveStatus::UnknownTimeout && r_fun.status != SolveStatus::UnknownTimeout {
            if r_base.status != r_fun.status {
                return Err(format!("EXP-014 mismatch on {id}"));
            }
            if r_fun.stats.nodes_expanded < r_base.stats.nodes_expanded {
                fun_wins += 1;
            }
        }

        sum_base += r_base.stats.nodes_expanded;
        sum_fun += r_fun.stats.nodes_expanded;
        sum_base_ms += r_base.stats.wall_ms;
        sum_fun_ms += r_fun.stats.wall_ms;

        let n_spd = r_base.stats.nodes_expanded as f64 / r_fun.stats.nodes_expanded.max(1) as f64;
        println!(
            "{:<22} {:<9} {:<9} {:>9} {:>9} {:>7.2}x {:>8.2} {:>8.2} {:>5}",
            id,
            status_str(r_base.status),
            status_str(r_fun.status),
            r_base.stats.nodes_expanded,
            r_fun.stats.nodes_expanded,
            n_spd,
            r_base.stats.wall_ms,
            r_fun.stats.wall_ms,
            m8_ok
        );
        writeln!(
            csv,
            "B_SOLVER,{},{},{},{},{},{},{},{:.4},{:.4},{:.4},{}",
            id,
            var.config().name,
            status_str(r_base.status),
            status_str(r_fun.status),
            "top2",
            r_base.stats.nodes_expanded,
            r_fun.stats.nodes_expanded,
            n_spd,
            r_base.stats.wall_ms,
            r_fun.stats.wall_ms,
            m8_ok
        )
        .map_err(|e| e.to_string())?;
    }

    if soundness_bugs > 0 {
        return Err(format!("EXP-014 aborted: {soundness_bugs} soundness bugs!"));
    }

    let overall_node_spd = sum_base as f64 / sum_fun.max(1) as f64;
    let overall_time_spd = sum_base_ms / sum_fun_ms.max(0.001);
    let verdict = if max_bottleneck_ratio >= 2.0 && overall_node_spd >= 1.5 {
        "STRONG_PASS"
    } else if max_bottleneck_ratio >= 2.0 || overall_node_spd >= 1.15 {
        "REGIME_SPECIFIC"
    } else {
        "REFUTED_USEFUL"
    };

    let commit = get_git_commit();
    let json = format!(
        r#"{{"exp_id":"EXP-014","phase":5,"hypotheses":["G9","A4"],"verdict":"{verdict}","part_a_variants":5,"max_bottleneck_ratio":{max_bottleneck_ratio:.3},"std8x8_bottleneck_ratio":{std_bottleneck_ratio:.3},"part_b_cases":{},"fun_node_wins":{fun_wins},"overall_node_speedup":{overall_node_spd:.3},"overall_time_speedup":{overall_time_spd:.3},"soundness_bugs":{soundness_bugs},"git":"{commit}"}}"#,
        cases.len()
    );
    append_jsonl(&json)?;

    println!(
        "\nEXP-014 Verdict: {verdict} | max_bottleneck={max_bottleneck_ratio:.2}x (8x8={std_bottleneck_ratio:.2}x) | solver_node_spd={overall_node_spd:.2}x | bugs={soundness_bugs}"
    );
    Ok(())
}

pub fn run_exp015() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-015_tropical_sp");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let csv_path = out_dir.join("results.csv");
    let mut csv = File::create(&csv_path).map_err(|e| e.to_string())?;
    writeln!(
        csv,
        "part,id,variant,states,iters_or_base_nodes,converged_or_sp_nodes,wdl_acc_or_spd,joker_frac,frozen_nodes,frozen_prec,wall_ms,m8_ok"
    )
    .map_err(|e| e.to_string())?;

    println!("\n=== EXP-015 Part A: Tropical-SP Survey Propagation Phase Diagram & Frozen Precision (A8, M7) ===");
    println!(
        "{:<22} {:>8} {:>5} {:>5} {:>8} {:>8} {:>8} {:>9} {:>8}",
        "ID", "States", "Iter", "Conv", "WDL_Acc", "Joker%", "FrozenN", "FrzPrec", "WallMs"
    );

    let graphs: &[(&str, Variant, &str, SolveGoal, usize)] = &[
        ("SP1_3x3_KRK", Variant::Micro3x3, "2k/3/R1K w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, 15_000),
        ("SP2_3x4_KRK", Variant::Micro3x4, "2k/3/3/R1K w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, 25_000),
        ("SP3_4x4_KRK", Variant::Mini4x4, "3k/4/R3/K3 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, 40_000),
        ("SP4_4x4_KQK", Variant::Mini4x4, "3k/4/Q3/K3 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, 40_000),
        ("SP5_4x5_KRK", Variant::Mini4x5, "3k/4/4/R3/K3 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, 80_000),
        ("SP6_5x5_KRK", Variant::Gardner5x5, "4k/5/5/R4/K4 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, 100_000),
        ("SP7_4x4_KPK_Win", Variant::Mini4x4, "1k2/4/1P2/1K2 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, 40_000),
        ("SP8_4x4_KPK_Draw", Variant::Mini4x4, "1k2/4/1P2/1K2 b - - 0 1", SolveGoal::ForceAtLeastDraw { defender: Color::Black }, 40_000),
    ];

    let mut sum_acc = 0.0f64;
    let mut tot_frozen = 0usize;
    let mut tot_frozen_correct = 0usize;

    for &(id, var, fen, goal, max_s) in graphs {
        let root = Board::from_fen(var, fen)?;
        let g = build_reachable_graph(&root, max_s)?;
        let rep = run_tropical_sp(&g, goal, 120, 0.20);
        sum_acc += rep.wdl_acc;
        tot_frozen += rep.frozen_nodes;
        tot_frozen_correct += rep.frozen_correct;

        println!(
            "{:<22} {:>8} {:>5} {:>5} {:>7.2}% {:>7.2}% {:>8} {:>8.2}% {:>8.2}",
            id,
            rep.total_states,
            rep.iters,
            if rep.converged { "YES" } else { "NO" },
            rep.wdl_acc * 100.0,
            rep.joker_frac * 100.0,
            rep.frozen_nodes,
            rep.frozen_precision * 100.0,
            rep.wall_ms
        );
        writeln!(
            csv,
            "A_GRAPH,{},{},{},{},{},{:.4},{:.4},{},{:.4},{:.2},N/A",
            id,
            var.config().name,
            rep.total_states,
            rep.iters,
            rep.converged,
            rep.wdl_acc,
            rep.joker_frac,
            rep.frozen_nodes,
            rep.frozen_precision,
            rep.wall_ms
        )
        .map_err(|e| e.to_string())?;
    }

    println!("\n=== EXP-015 Part B: Online LocalSpPrior df-pn vs Baseline (A8, M8) ===");
    println!(
        "{:<22} {:<9} {:<9} {:>9} {:>9} {:>8} {:>8} {:>8} {:>5}",
        "ID", "BaseSt", "SP_St", "BaseNod", "SP_Nod", "NodSpd", "BaseMs", "SP_Ms", "M8"
    );

    let sp_prior = LocalSpPrior {
        max_sp_ply: 3,
        max_local_nodes: 48,
        local_depth: 2,
    };
    let live_cases: &[(&str, Variant, &str, SolveGoal, Option<u16>)] = &[
        ("L1_8x8_M2_backrank", Variant::Standard8x8, "3r2k1/5ppp/8/8/8/8/4QPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("L2_8x8_M2_smother", Variant::Standard8x8, "5r1k/6pp/7N/8/8/1Q6/8/6K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("L3_8x8_M3_efile", Variant::Standard8x8, "2rr2k1/5ppp/8/8/8/4Q3/4RPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("L4_8x8_M4_efile", Variant::Standard8x8, "1rrr2k1/5ppp/8/8/4Q3/4R3/4RPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(8)),
        ("L5_8x8_KQK_m2", Variant::Standard8x8, "7k/8/5K2/8/8/8/8/Q7 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("L6_8x8_KRK_m2", Variant::Standard8x8, "7k/8/4K3/8/8/8/8/1R6 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("L7_8x8_KPK_win", Variant::Standard8x8, "6k1/4P3/5K2/8/8/8/8/8 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("L8_4x4_KRK_exact", Variant::Mini4x4, "3k/4/2R1/3K w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, None),
    ];

    let mut sum_base = 0u64;
    let mut sum_sp = 0u64;
    let mut sum_base_ms = 0.0f64;
    let mut sum_sp_ms = 0.0f64;
    let mut soundness_bugs = 0usize;

    for &(id, var, fen, goal, max_ply) in live_cases {
        let board = Board::from_fen(var, fen)?;
        let cfg = DfpnConfig {
            goal,
            max_ply,
            node_limit: 500_000,
            time_limit_ms: 5000,
        };
        let mut s_base = DfpnSolver::new(cfg);
        let r_base = s_base.solve(&board);

        let mut s_sp = DfpnSolver::new(cfg);
        let r_sp = s_sp.solve_with_prior(&board, &sp_prior);

        let mut m8_ok = "NONE";
        if let Some(ref c) = r_sp.certificate {
            let vr = verify_certificate(c);
            if !vr.ok {
                soundness_bugs += 1;
                m8_ok = "BUG";
                eprintln!("EXP-015 SOUNDNESS BUG on {id}: {:?}", vr.error);
            } else {
                m8_ok = "OK";
            }
        }
        if r_base.status != SolveStatus::UnknownTimeout && r_sp.status != SolveStatus::UnknownTimeout {
            if r_base.status != r_sp.status {
                return Err(format!("EXP-015 mismatch on {id}"));
            }
        }

        sum_base += r_base.stats.nodes_expanded;
        sum_sp += r_sp.stats.nodes_expanded;
        sum_base_ms += r_base.stats.wall_ms;
        sum_sp_ms += r_sp.stats.wall_ms;

        let n_spd = r_base.stats.nodes_expanded as f64 / r_sp.stats.nodes_expanded.max(1) as f64;
        println!(
            "{:<22} {:<9} {:<9} {:>9} {:>9} {:>7.2}x {:>8.2} {:>8.2} {:>5}",
            id,
            status_str(r_base.status),
            status_str(r_sp.status),
            r_base.stats.nodes_expanded,
            r_sp.stats.nodes_expanded,
            n_spd,
            r_base.stats.wall_ms,
            r_sp.stats.wall_ms,
            m8_ok
        );
        writeln!(
            csv,
            "B_LIVE,{},{},0,{},{},{:.4},0.0,0,1.0,{:.2},{}",
            id,
            var.config().name,
            r_base.stats.nodes_expanded,
            r_sp.stats.nodes_expanded,
            n_spd,
            r_sp.stats.wall_ms,
            m8_ok
        )
        .map_err(|e| e.to_string())?;
    }

    if soundness_bugs > 0 {
        return Err(format!("EXP-015 aborted: {soundness_bugs} soundness bugs!"));
    }

    let mean_wdl_acc = sum_acc / graphs.len() as f64;
    let overall_frozen_prec = if tot_frozen > 0 {
        tot_frozen_correct as f64 / tot_frozen as f64
    } else {
        1.0
    };
    let live_node_spd = sum_base as f64 / sum_sp.max(1) as f64;
    let live_time_spd = sum_base_ms / sum_sp_ms.max(0.001);

    let verdict = if mean_wdl_acc >= 0.90 && overall_frozen_prec >= 0.95 && live_node_spd >= 1.5 && live_time_spd >= 1.2 {
        "STRONG_PASS"
    } else if mean_wdl_acc >= 0.90 && overall_frozen_prec >= 0.95 {
        "REGIME_SPECIFIC"
    } else {
        "REFUTED_USEFUL"
    };

    let commit = get_git_commit();
    let json = format!(
        r#"{{"exp_id":"EXP-015","phase":5,"hypotheses":["A8","M7"],"verdict":"{verdict}","graphs":{},"mean_wdl_acc":{mean_wdl_acc:.4},"frozen_nodes":{tot_frozen},"frozen_correct":{tot_frozen_correct},"frozen_precision":{overall_frozen_prec:.4},"live_node_speedup":{live_node_spd:.3},"live_time_speedup":{live_time_spd:.3},"soundness_bugs":{soundness_bugs},"git":"{commit}"}}"#,
        graphs.len()
    );
    append_jsonl(&json)?;

    println!(
        "\nEXP-015 Verdict: {verdict} | mean_wdl_acc={:.2}% | frozen_prec={:.2}% ({tot_frozen_correct}/{tot_frozen}) | live_node_spd={live_node_spd:.2}x | live_time_spd={live_time_spd:.2}x | bugs={soundness_bugs}",
        mean_wdl_acc * 100.0,
        overall_frozen_prec * 100.0
    );
    Ok(())
}
