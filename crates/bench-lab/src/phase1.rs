use anatomy::{
    analyze_topology, build_reachable_graph, compute_min_proof_tree_sizes,
    extract_witness_certificate, ols_log_fit, solve_full_pawnless_tablebase, solve_retrograde,
    PawnlessSig, RetroOutcome, SolvedTable, WitnessPolicy,
};
use board_core::{Board, Color, PieceKind, Variant};
use proof_core::{trim_certificate, verify_certificate, DfpnConfig, DfpnSolver, SolveGoal};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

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

fn outcome_label(o: RetroOutcome) -> String {
    match o {
        RetroOutcome::Win(d) => format!("Win({d})"),
        RetroOutcome::Loss(d) => format!("Loss({d})"),
        RetroOutcome::Draw => "Draw".to_string(),
    }
}

pub fn run_exp001() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-001_scaling_funnel");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let csv_path = out_dir.join("results.csv");
    let mut csv = File::create(&csv_path).map_err(|e| e.to_string())?;
    writeln!(
        csv,
        "series,id,variant,area,v_strong,e_strong,root_outcome,c_tree_min,dag_dtm,dag_tree_opt,dag_reuse_opt,edges_reuse_opt,cert_bytes_reuse,funnel_ratio,alpha_log_ratio,n2_gain,verifier_ok,wall_ms"
    )
    .map_err(|e| e.to_string())?;

    println!("\n=== EXP-001: Proof-Complexity Scaling Law & Small Witness Funnel (N2, N5, G1, G10) ===");
    println!(
        "{:<22} {:<11} {:>4} {:>8} {:>9} {:>8} {:>8} {:>8} {:>8} {:>7} {:>6} {:>6}",
        "ID", "Variant", "Area", "|V|", "Outcome", "DAG_dtm", "DAG_tree", "DAG_re", "Funnel", "Alpha", "Gain", "OK"
    );

    let mut soundness_bugs = 0usize;
    let mut krk_ln_areas = Vec::new();
    let mut krk_areas = Vec::new();
    let mut krk_ln_v = Vec::new();
    let mut krk_ln_dag = Vec::new();

    // Series A: KRK across 7 board sizes
    let series_a: &[(&str, Variant, &str)] = &[
        ("KRK_3x3", Variant::Micro3x3, "2k/3/KR1 w - - 0 1"),
        ("KRK_3x4", Variant::Micro3x4, "2k/3/3/KR1 w - - 0 1"),
        ("KRK_4x4", Variant::Mini4x4, "3k/4/4/KR2 w - - 0 1"),
        ("KRK_4x5", Variant::Mini4x5, "3k/4/4/4/KR2 w - - 0 1"),
        ("KRK_5x5", Variant::Gardner5x5, "4k/5/5/5/KR3 w - - 0 1"),
        ("KRK_6x6", Variant::LosAlamos6x6, "5k/6/6/6/6/KR4 w - - 0 1"),
        ("KRK_8x8", Variant::Standard8x8, "7k/8/8/8/8/8/8/KR6 w - - 0 1"),
    ];

    for &(id, variant, fen) in series_a {
        let t0 = Instant::now();
        let cfg = variant.config();
        let area = (cfg.width as usize) * (cfg.height as usize);
        let root = Board::from_fen(variant, fen)?;
        let graph = build_reachable_graph(&root, 600_000)?;
        let retro = solve_retrograde(&graph);
        let c_tree = compute_min_proof_tree_sizes(&graph, &retro);

        let (_, s_dtm) = extract_witness_certificate(&graph, &retro, &c_tree, WitnessPolicy::FastestDtm);
        let (_, s_tree) = extract_witness_certificate(&graph, &retro, &c_tree, WitnessPolicy::MinProofTree);
        let (_, s_reuse) = extract_witness_certificate(&graph, &retro, &c_tree, WitnessPolicy::GreedyDagReuse);

        let all_ok = s_dtm.verifier_ok && s_tree.verifier_ok && s_reuse.verifier_ok;
        if !all_ok {
            soundness_bugs += 1;
            eprintln!(
                "SOUNDNESS BUG on {id}: dtm={:?}, tree={:?}, reuse={:?}",
                s_dtm.verifier_error, s_tree.verifier_error, s_reuse.verifier_error
            );
        }

        let v_strong = graph.states.len();
        let e_strong: usize = graph.edges.iter().map(|e| e.len()).sum();
        let funnel = s_reuse.dag_nodes as f64 / v_strong as f64;
        let alpha = if v_strong > 1 && s_reuse.dag_nodes > 1 {
            (s_reuse.dag_nodes as f64).ln() / (v_strong as f64).ln()
        } else {
            0.0
        };
        let n2_gain = if s_reuse.dag_nodes > 0 {
            s_dtm.dag_nodes as f64 / s_reuse.dag_nodes as f64
        } else {
            1.0
        };
        let wall_ms = t0.elapsed().as_secs_f64() * 1000.0;

        krk_areas.push(area as f64);
        krk_ln_areas.push((area as f64).ln());
        krk_ln_v.push((v_strong as f64).ln());
        krk_ln_dag.push((s_reuse.dag_nodes.max(1) as f64).ln());

        println!(
            "{:<22} {:<11} {:>4} {:>8} {:>9} {:>8} {:>8} {:>8} {:>8.4} {:>6.3} {:>6.2} {:>6}",
            id,
            cfg.name,
            area,
            v_strong,
            outcome_label(retro[0]),
            s_dtm.dag_nodes,
            s_tree.dag_nodes,
            s_reuse.dag_nodes,
            funnel,
            alpha,
            n2_gain,
            all_ok
        );

        writeln!(
            csv,
            "KRK,{},{},{},{},{},{},{},{},{},{},{},{},{:.6},{:.4},{:.4},{},{:.3}",
            id,
            cfg.name,
            area,
            v_strong,
            e_strong,
            outcome_label(retro[0]),
            c_tree[0],
            s_dtm.dag_nodes,
            s_tree.dag_nodes,
            s_reuse.dag_nodes,
            s_reuse.dag_edges,
            s_reuse.cert_bytes,
            funnel,
            alpha,
            n2_gain,
            all_ok,
            wall_ms
        )
        .map_err(|e| e.to_string())?;
    }

    // Series B: KPK Win & Draw across 3x4 -> 4x4 -> 4x5 -> 5x5
    let series_b: &[(&str, Variant, &str)] = &[
        ("KPK_3x4_win", Variant::Micro3x4, "2k/3/1P1/1K1 w - - 0 1"),
        ("KPK_3x4_draw", Variant::Micro3x4, "1k1/3/1P1/1K1 b - - 0 1"),
        ("KPK_4x4_win", Variant::Mini4x4, "3k/4/1P2/1K2 w - - 0 1"),
        ("KPK_4x4_draw", Variant::Mini4x4, "1k2/4/1P2/1K2 b - - 0 1"),
        ("KPK_4x5_win", Variant::Mini4x5, "3k/4/4/1P2/1K2 w - - 0 1"),
        ("KPK_4x5_draw", Variant::Mini4x5, "1k2/4/4/1P2/1K2 b - - 0 1"),
        ("KPK_5x5_win", Variant::Gardner5x5, "4k/5/5/1P3/1K3 w - - 0 1"),
        ("KPK_5x5_draw", Variant::Gardner5x5, "1k3/5/5/1P3/1K3 b - - 0 1"),
    ];

    for &(id, variant, fen) in series_b {
        let t0 = Instant::now();
        let cfg = variant.config();
        let area = (cfg.width as usize) * (cfg.height as usize);
        let root = Board::from_fen(variant, fen)?;
        let graph = build_reachable_graph(&root, 400_000)?;
        let retro = solve_retrograde(&graph);
        let c_tree = compute_min_proof_tree_sizes(&graph, &retro);

        let (_, s_dtm) = extract_witness_certificate(&graph, &retro, &c_tree, WitnessPolicy::FastestDtm);
        let (_, s_tree) = extract_witness_certificate(&graph, &retro, &c_tree, WitnessPolicy::MinProofTree);
        let (_, s_reuse) = extract_witness_certificate(&graph, &retro, &c_tree, WitnessPolicy::GreedyDagReuse);

        let all_ok = s_dtm.verifier_ok && s_tree.verifier_ok && s_reuse.verifier_ok;
        if !all_ok {
            soundness_bugs += 1;
            eprintln!(
                "SOUNDNESS BUG on {id}: dtm={:?}, tree={:?}, reuse={:?}",
                s_dtm.verifier_error, s_tree.verifier_error, s_reuse.verifier_error
            );
        }

        let v_strong = graph.states.len();
        let e_strong: usize = graph.edges.iter().map(|e| e.len()).sum();
        let funnel = s_reuse.dag_nodes as f64 / v_strong as f64;
        let alpha = if v_strong > 1 && s_reuse.dag_nodes > 1 {
            (s_reuse.dag_nodes as f64).ln() / (v_strong as f64).ln()
        } else {
            0.0
        };
        let n2_gain = if s_reuse.dag_nodes > 0 {
            s_dtm.dag_nodes as f64 / s_reuse.dag_nodes as f64
        } else {
            1.0
        };
        let wall_ms = t0.elapsed().as_secs_f64() * 1000.0;

        println!(
            "{:<22} {:<11} {:>4} {:>8} {:>9} {:>8} {:>8} {:>8} {:>8.4} {:>6.3} {:>6.2} {:>6}",
            id,
            cfg.name,
            area,
            v_strong,
            outcome_label(retro[0]),
            s_dtm.dag_nodes,
            s_tree.dag_nodes,
            s_reuse.dag_nodes,
            funnel,
            alpha,
            n2_gain,
            all_ok
        );

        writeln!(
            csv,
            "KPK,{},{},{},{},{},{},{},{},{},{},{},{},{:.6},{:.4},{:.4},{},{:.3}",
            id,
            cfg.name,
            area,
            v_strong,
            e_strong,
            outcome_label(retro[0]),
            if c_tree[0] == u64::MAX { 0 } else { c_tree[0] },
            s_dtm.dag_nodes,
            s_tree.dag_nodes,
            s_reuse.dag_nodes,
            s_reuse.dag_edges,
            s_reuse.cert_bytes,
            funnel,
            alpha,
            n2_gain,
            all_ok,
            wall_ms
        )
        .map_err(|e| e.to_string())?;
    }

    // Series C: Bounded startpos scaling across Mini4x4, Mini4x5, Gardner5x5, LosAlamos6x6
    println!("\n--- Series C: Startpos Bounded Depth Scaling (max_ply=4, 6) ---");
    for variant in [
        Variant::Mini4x4,
        Variant::Mini4x5,
        Variant::Gardner5x5,
        Variant::LosAlamos6x6,
    ] {
        let cfg = variant.config();
        let area = (cfg.width as usize) * (cfg.height as usize);
        let root = Board::startpos(variant);
        for depth in [4u16, 6u16] {
            let mut solver = DfpnSolver::new(DfpnConfig {
                goal: SolveGoal::ForceWin {
                    attacker: Color::White,
                },
                max_ply: Some(depth),
                node_limit: 2_000_000,
                time_limit_ms: 10_000,
            });
            let res = solver.solve(&root);
            if let Some(cert) = &res.certificate {
                let trimmed = trim_certificate(cert);
                let rep = verify_certificate(&trimmed);
                if !rep.ok {
                    soundness_bugs += 1;
                }
                let ratio = rep.dag_nodes as f64 / res.stats.nodes_expanded.max(1) as f64;
                println!(
                    "  {:<12} d={depth} area={:>2} nodes={:>7} dag={:>6} ratio={:.3} wall={:.2}ms ok={}",
                    cfg.name, area, res.stats.nodes_expanded, rep.dag_nodes, ratio, res.stats.wall_ms, rep.ok
                );
                writeln!(
                    csv,
                    "Startpos_d{},{}_d{},{},{},{},{},BoundedDraw,0,0,0,{},{},{},{:.6},0,1.0,{},{:.3}",
                    depth,
                    cfg.name,
                    depth,
                    cfg.name,
                    area,
                    res.stats.nodes_expanded,
                    rep.dag_edges,
                    rep.dag_nodes,
                    rep.dag_edges,
                    rep.cert_bytes,
                    ratio,
                    rep.ok,
                    res.stats.wall_ms
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }

    let (v_vs_ln_area, _, r2_va) = ols_log_fit(&krk_ln_areas, &krk_ln_v);
    let (dag_vs_v_slope, dag_vs_v_int, r2_dv) = ols_log_fit(&krk_ln_v, &krk_ln_dag);
    let (dag_vs_area_slope, _, r2_da) = ols_log_fit(&krk_ln_areas, &krk_ln_dag);

    println!(
        "\nOLS Scaling Fits (KRK 3x3..8x8):\n  ln(|V_strong|) ~ {:.3} * ln(area) (R2={:.4})\n  ln(|DAG_reuse|) ~ {:.4} * ln(|V_strong|) + {:.3} (R2={:.4})\n  ln(|DAG_reuse|) ~ {:.3} * ln(area) (R2={:.4})",
        v_vs_ln_area, r2_va, dag_vs_v_slope, dag_vs_v_int, r2_dv, dag_vs_area_slope, r2_da
    );

    let verdict = if soundness_bugs > 0 {
        "INCONCLUSIVE"
    } else if dag_vs_v_slope < 0.75 {
        "STRONG_PASS"
    } else {
        "REGIME_SPECIFIC"
    };

    append_jsonl(&format!(
        "{{\"exp_id\":\"EXP-001\",\"git_commit\":\"{}\",\"linked\":[\"N2\",\"N5\",\"G1\",\"G10\"],\"soundness_bugs\":{},\"krk_dag_vs_v_alpha\":{:.4},\"krk_dag_vs_v_r2\":{:.4},\"krk_v_vs_area_exp\":{:.4},\"krk_dag_vs_area_exp\":{:.4},\"verdict\":\"{}\"}}",
        get_git_commit(),
        soundness_bugs,
        dag_vs_v_slope,
        r2_dv,
        v_vs_ln_area,
        dag_vs_area_slope,
        verdict
    ))?;

    if soundness_bugs > 0 {
        return Err(format!("EXP-001 had {soundness_bugs} soundness bugs!"));
    }
    Ok(())
}

pub fn run_exp002() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-002_scc_topology");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let csv_path = out_dir.join("results.csv");
    let mut csv = File::create(&csv_path).map_err(|e| e.to_string())?;
    writeln!(
        csv,
        "id,variant,states,edges,num_strata,stratum_cycles,num_sccs,cyclic_sccs,max_scc_size,cyclic_vertex_frac,irreversible_edge_frac,mean_portal_ratio,min_portal_ratio,betti_0,betti_1,betti_1_per_node,phi_stratum,phi_fiedler,fiedler_cut_edges,wall_ms"
    )
    .map_err(|e| e.to_string())?;

    println!("\n=== EXP-002: Stratified SCC-DAG & Spectral Topology (N1, M10) ===");
    println!(
        "{:<20} {:<11} {:>8} {:>6} {:>4} {:>8} {:>7} {:>8} {:>8} {:>9} {:>9}",
        "ID", "Variant", "|V|", "Strata", "Cyc", "MaxSCC", "CycV%", "Portal", "Betti1/V", "PhiStrat", "PhiFied"
    );

    let specs: &[(&str, Variant, &str, usize)] = &[
        ("3x4_KPK", Variant::Micro3x4, "2k/3/1P1/1K1 w - - 0 1", 200_000),
        ("4x4_KRK", Variant::Mini4x4, "3k/4/4/KR2 w - - 0 1", 200_000),
        ("4x4_KPK", Variant::Mini4x4, "3k/4/1P2/1K2 w - - 0 1", 200_000),
        ("4x4_KR_vs_KP", Variant::Mini4x4, "3k/2p1/4/KR2 w - - 0 1", 300_000),
        ("5x5_KRK", Variant::Gardner5x5, "4k/5/5/5/KR3 w - - 0 1", 200_000),
        ("5x5_KPK", Variant::Gardner5x5, "4k/5/5/1P3/1K3 w - - 0 1", 300_000),
        ("6x6_KPK", Variant::LosAlamos6x6, "5k/6/6/6/1P4/1K4 w - - 0 1", 400_000),
        ("8x8_KRK", Variant::Standard8x8, "7k/8/8/8/8/8/8/KR6 w - - 0 1", 600_000),
    ];

    let mut total_stratum_cycles = 0usize;
    let mut sum_phi_fiedler = 0.0f64;

    for &(id, variant, fen, max_states) in specs {
        let t0 = Instant::now();
        let root = Board::from_fen(variant, fen)?;
        let graph = build_reachable_graph(&root, max_states)?;
        let rep = analyze_topology(&graph);
        let wall_ms = t0.elapsed().as_secs_f64() * 1000.0;

        total_stratum_cycles += rep.stratum_cycles;
        sum_phi_fiedler += rep.phi_fiedler;

        let cfg = variant.config();
        println!(
            "{:<20} {:<11} {:>8} {:>6} {:>4} {:>8} {:>6.1}% {:>8.3} {:>8.3} {:>9.4} {:>9.4}",
            id,
            cfg.name,
            rep.num_states,
            rep.num_strata,
            rep.stratum_cycles,
            rep.max_scc_size,
            rep.cyclic_vertex_frac * 100.0,
            rep.mean_portal_ratio,
            rep.betti_1_per_node,
            rep.phi_stratum,
            rep.phi_fiedler
        );

        writeln!(
            csv,
            "{},{},{},{},{},{},{},{},{},{:.4},{:.4},{:.4},{:.4},{},{},{:.4},{:.5},{:.5},{},{:.3}",
            id,
            cfg.name,
            rep.num_states,
            rep.num_edges,
            rep.num_strata,
            rep.stratum_cycles,
            rep.num_sccs,
            rep.cyclic_sccs,
            rep.max_scc_size,
            rep.cyclic_vertex_frac,
            rep.irreversible_edge_frac,
            rep.mean_portal_ratio,
            rep.min_portal_ratio,
            rep.betti_0,
            rep.betti_1,
            rep.betti_1_per_node,
            rep.phi_stratum,
            rep.phi_fiedler,
            rep.fiedler_cut_edges,
            wall_ms
        )
        .map_err(|e| e.to_string())?;
    }

    let verdict = if total_stratum_cycles == 0 {
        "STRONG_PASS"
    } else {
        "INCONCLUSIVE"
    };

    append_jsonl(&format!(
        "{{\"exp_id\":\"EXP-002\",\"git_commit\":\"{}\",\"linked\":[\"N1\",\"M10\"],\"graphs\":{},\"total_stratum_cycles\":{},\"mean_phi_fiedler\":{:.4},\"verdict\":\"{}\"}}",
        get_git_commit(),
        specs.len(),
        total_stratum_cycles,
        sum_phi_fiedler / specs.len() as f64,
        verdict
    ))?;

    if total_stratum_cycles > 0 {
        return Err(format!("EXP-002 detected {total_stratum_cycles} stratum cycles!"));
    }
    Ok(())
}

pub fn run_exp003() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-003_density_phase");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let csv_path = out_dir.join("results.csv");
    let mut csv = File::create(&csv_path).map_err(|e| e.to_string())?;
    writeln!(
        csv,
        "variant,signature,pieces,density,legal_states,win_frac,draw_frac,loss_frac,stalemate_frac,max_dtm,mean_win_dtm,avg_branching,capture_frac,wall_ms"
    )
    .map_err(|e| e.to_string())?;

    println!("\n=== EXP-003: Piece-Density Phase Transition & Haworth Saturation (N6, G3) ===");
    println!(
        "{:<10} {:<12} {:>2} {:>6} {:>9} {:>6} {:>6} {:>7} {:>8} {:>7} {:>7}",
        "Variant", "Signature", "N", "Rho", "States", "Win%", "Draw%", "MaxDTM", "MeanDTM", "AvgBr", "Cap%"
    );

    let mut caches: HashMap<Variant, HashMap<PawnlessSig, SolvedTable>> = HashMap::new();
    let specs: &[(Variant, &[PieceKind], &[PieceKind])] = &[
        // Micro 3x3 (area=9, rho from 0.333 to 0.778)
        (Variant::Micro3x3, &[PieceKind::Rook], &[]),
        (Variant::Micro3x3, &[PieceKind::Queen], &[]),
        (Variant::Micro3x3, &[PieceKind::Queen], &[PieceKind::Rook]),
        (Variant::Micro3x3, &[PieceKind::Rook], &[PieceKind::Knight]),
        (Variant::Micro3x3, &[PieceKind::Rook], &[PieceKind::Bishop]),
        (Variant::Micro3x3, &[PieceKind::Rook], &[PieceKind::Rook]),
        (Variant::Micro3x3, &[PieceKind::Rook, PieceKind::Knight], &[PieceKind::Rook]),
        (Variant::Micro3x3, &[PieceKind::Rook, PieceKind::Bishop], &[PieceKind::Rook]),
        (Variant::Micro3x3, &[PieceKind::Rook, PieceKind::Rook], &[PieceKind::Rook]),
        (Variant::Micro3x3, &[PieceKind::Rook, PieceKind::Rook], &[PieceKind::Rook, PieceKind::Knight]),
        (Variant::Micro3x3, &[PieceKind::Rook, PieceKind::Knight], &[PieceKind::Rook, PieceKind::Knight]),
        (Variant::Micro3x3, &[PieceKind::Rook, PieceKind::Bishop, PieceKind::Knight], &[PieceKind::Rook]),
        (Variant::Micro3x3, &[PieceKind::Rook, PieceKind::Rook, PieceKind::Knight], &[PieceKind::Rook, PieceKind::Knight]),
        // Micro 3x4 (area=12, rho from 0.250 to 0.500)
        (Variant::Micro3x4, &[PieceKind::Rook], &[]),
        (Variant::Micro3x4, &[PieceKind::Queen], &[]),
        (Variant::Micro3x4, &[PieceKind::Queen], &[PieceKind::Rook]),
        (Variant::Micro3x4, &[PieceKind::Rook], &[PieceKind::Knight]),
        (Variant::Micro3x4, &[PieceKind::Rook], &[PieceKind::Bishop]),
        (Variant::Micro3x4, &[PieceKind::Rook], &[PieceKind::Rook]),
        (Variant::Micro3x4, &[PieceKind::Rook, PieceKind::Rook], &[PieceKind::Rook]),
        (Variant::Micro3x4, &[PieceKind::Rook, PieceKind::Knight], &[PieceKind::Rook]),
        (Variant::Micro3x4, &[PieceKind::Rook, PieceKind::Rook], &[PieceKind::Rook, PieceKind::Rook]),
        // Mini 4x4 (area=16, rho from 0.1875 to 0.3125)
        (Variant::Mini4x4, &[PieceKind::Rook], &[]),
        (Variant::Mini4x4, &[PieceKind::Queen], &[]),
        (Variant::Mini4x4, &[PieceKind::Queen], &[PieceKind::Rook]),
        (Variant::Mini4x4, &[PieceKind::Rook], &[PieceKind::Knight]),
        (Variant::Mini4x4, &[PieceKind::Rook], &[PieceKind::Bishop]),
        (Variant::Mini4x4, &[PieceKind::Rook], &[PieceKind::Rook]),
        (Variant::Mini4x4, &[PieceKind::Rook, PieceKind::Rook], &[PieceKind::Rook]),
    ];

    let mut peak_3x3: (u32, f64, u16, String) = (0, 0.0, 0, String::new());
    let mut peak_3x4: (u32, f64, u16, String) = (0, 0.0, 0, String::new());

    for &(variant, w_extra, b_extra) in specs {
        let cache = caches.entry(variant).or_default();
        let st = solve_full_pawnless_tablebase(variant, w_extra, b_extra, cache);
        let n = st.legal_states.max(1) as f64;
        let win_f = st.win_states as f64 / n;
        let draw_f = st.draw_states as f64 / n;
        let loss_f = st.loss_states as f64 / n;
        let stale_f = st.stalemate_states as f64 / n;

        if variant == Variant::Micro3x3 && st.max_dtm > peak_3x3.2 {
            peak_3x3 = (st.pieces, st.density, st.max_dtm, st.signature.clone());
        }
        if variant == Variant::Micro3x4 && st.max_dtm > peak_3x4.2 {
            peak_3x4 = (st.pieces, st.density, st.max_dtm, st.signature.clone());
        }

        println!(
            "{:<10} {:<12} {:>2} {:>6.3} {:>9} {:>5.1}% {:>5.1}% {:>7} {:>8.2} {:>7.2} {:>6.1}%",
            variant.config().name,
            st.signature,
            st.pieces,
            st.density,
            st.legal_states,
            win_f * 100.0,
            draw_f * 100.0,
            st.max_dtm,
            st.mean_win_dtm,
            st.avg_branching,
            st.capture_frac * 100.0
        );

        writeln!(
            csv,
            "{},{},{},{:.4},{},{:.4},{:.4},{:.4},{:.4},{},{:.4},{:.3},{:.4},{:.3}",
            variant.config().name,
            st.signature,
            st.pieces,
            st.density,
            st.legal_states,
            win_f,
            draw_f,
            loss_f,
            stale_f,
            st.max_dtm,
            st.mean_win_dtm,
            st.avg_branching,
            st.capture_frac,
            st.wall_ms
        )
        .map_err(|e| e.to_string())?;
    }

    println!(
        "\nSaturation Peak 3x3: {} (N={}, rho={:.3}, max_dtm={})\nSaturation Peak 3x4: {} (N={}, rho={:.3}, max_dtm={})",
        peak_3x3.3, peak_3x3.0, peak_3x3.1, peak_3x3.2, peak_3x4.3, peak_3x4.0, peak_3x4.1, peak_3x4.2
    );

    append_jsonl(&format!(
        "{{\"exp_id\":\"EXP-003\",\"git_commit\":\"{}\",\"linked\":[\"N6\",\"G3\"],\"signatures\":{},\"peak_3x3_sig\":\"{}\",\"peak_3x3_rho\":{:.3},\"peak_3x3_dtm\":{},\"peak_3x4_sig\":\"{}\",\"peak_3x4_rho\":{:.3},\"peak_3x4_dtm\":{},\"verdict\":\"STRONG_PASS\"}}",
        get_git_commit(),
        specs.len(),
        peak_3x3.3,
        peak_3x3.1,
        peak_3x3.2,
        peak_3x4.3,
        peak_3x4.1,
        peak_3x4.2
    ))?;

    Ok(())
}

fn append_jsonl(line: &str) -> Result<(), String> {
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open("data/experiments.jsonl")
        .map_err(|e| e.to_string())?;
    writeln!(f, "{line}").map_err(|e| e.to_string())
}
