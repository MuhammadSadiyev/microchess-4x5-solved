use board_core::{Board, Color, Variant};
use proof_core::{
    trim_certificate, verify_certificate, DfpnConfig, DfpnSolver, SolveGoal, SolveStatus,
};
use solvers::{
    bisimulation_distance, certificate_rz_mask, measure_position_commutativity, patch_proof,
    solve_assume_guarantee, PorDfpnSolver, RzCdllSolver,
};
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
        SolveStatus::UnknownTimeout => "UnknownTimeout",
    }
}

fn pearson_r(xs: &[f64], ys: &[f64]) -> f64 {
    let n = xs.len().min(ys.len());
    if n < 2 {
        return 0.0;
    }
    let mx = xs[..n].iter().sum::<f64>() / n as f64;
    let my = ys[..n].iter().sum::<f64>() / n as f64;
    let mut num = 0.0;
    let mut sx = 0.0;
    let mut sy = 0.0;
    for i in 0..n {
        let dx = xs[i] - mx;
        let dy = ys[i] - my;
        num += dx * dy;
        sx += dx * dx;
        sy += dy * dy;
    }
    let denom = (sx * sy).sqrt();
    if denom <= 1e-12 {
        0.0
    } else {
        num / denom
    }
}

pub fn run_exp004() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-004_rz_cdll");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let csv_path = out_dir.join("results.csv");
    let mut csv = File::create(&csv_path).map_err(|e| e.to_string())?;
    writeln!(
        csv,
        "id,regime,variant,status,base_nodes,rz_nodes,node_speedup,base_ms,rz_ms,wall_speedup,base_dag,rz_dag,lemmas_learned,lemma_hits,rz_sib_prunes,irrel_frac,replay_nodes,verifier_ok"
    )
    .map_err(|e| e.to_string())?;

    println!("\n=== EXP-004: RZ-CDLL + df-pn vs Baseline df-pn (A1, M2, G5) ===");
    println!(
        "{:<22} {:<13} {:>9} {:>9} {:>8} {:>8} {:>8} {:>6} {:>6} {:>6}",
        "ID", "Regime", "BaseNod", "RZ_Nod", "Spd(N)", "BaseMs", "RZ_Ms", "LemH", "SibPr", "OK"
    );

    let cases: &[(&str, &str, Variant, &str, SolveGoal, Option<u16>)] = &[
        ("C01_clut_M2_queen", "cluttered_mate", Variant::Standard8x8, "rn1r2k1/ppp2ppp/3p4/8/8/3P4/PPP1QPPP/RN2R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("C02_clut_M2_quiet", "cluttered_mate", Variant::Standard8x8, "3r2k1/ppp2ppp/8/8/8/1Q6/PPP2PPP/R3R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("C03_clut_M2_bfile", "cluttered_mate", Variant::Standard8x8, "r1b3k1/pp3ppp/2n5/3p4/8/2P2Q2/PP3PPP/RN2R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("C04_clut_M3_efile", "cluttered_mate", Variant::Standard8x8, "1nrr2k1/pp3ppp/8/8/4Q3/4R3/PP2RPPP/1N2R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("C05_clut_M2_disp", "cluttered_mate", Variant::Standard8x8, "rn1q1rk1/ppp2ppp/3p4/8/8/3P1Q2/PPP2PPP/RN2R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("T02_M2_backrank", "tactical_mate", Variant::Standard8x8, "3r2k1/5ppp/8/8/8/8/4QPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("T04_M3_efile", "tactical_mate", Variant::Standard8x8, "2rr2k1/5ppp/8/8/8/4Q3/4RPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("T05_M4_efile", "tactical_mate", Variant::Standard8x8, "1rrr2k1/5ppp/8/8/4Q3/4R3/4RPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(8)),
        ("E04_KPK_opp_disp", "endgame_exact", Variant::Standard8x8, "8/8/4k3/8/4P3/4K3/8/8 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(12)),
        ("E05_KPK_opp_draw", "endgame_exact", Variant::Standard8x8, "8/8/4k3/8/4P3/4K3/8/8 w - - 0 1", SolveGoal::ForceAtLeastDraw { defender: Color::Black }, Some(12)),
        ("M_4x4_start_d6", "miniboard", Variant::Mini4x4, Variant::Mini4x4.config().start_fen, SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("M_4x5_start_d6", "miniboard", Variant::Mini4x5, Variant::Mini4x5.config().start_fen, SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("M_5x5_start_d5", "miniboard", Variant::Gardner5x5, Variant::Gardner5x5.config().start_fen, SolveGoal::ForceWin { attacker: Color::White }, Some(5)),
        ("M_5x5_start_d6", "miniboard", Variant::Gardner5x5, Variant::Gardner5x5.config().start_fen, SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("M_6x6_start_d4", "miniboard", Variant::LosAlamos6x6, Variant::LosAlamos6x6.config().start_fen, SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("M_6x6_start_d5", "miniboard", Variant::LosAlamos6x6, Variant::LosAlamos6x6.config().start_fen, SolveGoal::ForceWin { attacker: Color::White }, Some(5)),
    ];

    let mut soundness_bugs = 0usize;
    let mut sum_base_nodes = 0u64;
    let mut sum_rz_nodes = 0u64;
    let mut sum_base_ms = 0.0f64;
    let mut sum_rz_ms = 0.0f64;
    let mut sum_sib_prunes = 0u64;
    let mut sum_lemma_hits = 0u64;

    for &(id, regime, variant, fen, goal, max_ply) in cases {
        let board = Board::from_fen(variant, fen)?;
        let cfg = DfpnConfig {
            goal,
            max_ply,
            node_limit: 2_000_000,
            time_limit_ms: 15_000,
        };

        let mut base = DfpnSolver::new(cfg);
        let b_res = base.solve(&board);
        let b_dag = b_res
            .certificate
            .as_ref()
            .map(|c| trim_certificate(c).nodes.len())
            .unwrap_or(0);

        let mut rz = RzCdllSolver::new(goal, max_ply, 2_000_000, 15_000);
        let (r_res, r_st) = rz.solve(&board);

        let ver_ok = if let Some(ref c) = r_res.certificate {
            let trimmed = trim_certificate(c);
            let rep = verify_certificate(&trimmed);
            if !rep.ok {
                soundness_bugs += 1;
                eprintln!("EXP-004 SOUNDNESS BUG on {id}: {:?}", rep.error);
            }
            rep.ok && r_res.status == b_res.status
        } else {
            false
        };
        let r_dag = r_res
            .certificate
            .as_ref()
            .map(|c| trim_certificate(c).nodes.len())
            .unwrap_or(0);

        let n_spd = b_res.stats.nodes_expanded as f64 / r_st.nodes_expanded.max(1) as f64;
        let w_spd = b_res.stats.wall_ms / r_st.wall_ms.max(0.001);

        sum_base_nodes += b_res.stats.nodes_expanded;
        sum_rz_nodes += r_st.nodes_expanded;
        sum_base_ms += b_res.stats.wall_ms;
        sum_rz_ms += r_st.wall_ms;
        sum_sib_prunes += r_st.rz_sibling_prunes;
        sum_lemma_hits += r_st.lemma_hits;

        println!(
            "{:<22} {:<13} {:>9} {:>9} {:>7.2}x {:>8.2} {:>8.2} {:>6} {:>6} {:>6}",
            id,
            regime,
            b_res.stats.nodes_expanded,
            r_st.nodes_expanded,
            n_spd,
            b_res.stats.wall_ms,
            r_st.wall_ms,
            r_st.lemma_hits,
            r_st.rz_sibling_prunes,
            ver_ok
        );

        writeln!(
            csv,
            "{},{},{},{},{},{},{:.4},{:.4},{:.4},{:.4},{},{},{},{},{},{:.4},{},{}",
            id,
            regime,
            variant.config().name,
            status_str(r_res.status),
            b_res.stats.nodes_expanded,
            r_st.nodes_expanded,
            n_spd,
            b_res.stats.wall_ms,
            r_st.wall_ms,
            w_spd,
            b_dag,
            r_dag,
            r_st.lemmas_learned,
            r_st.lemma_hits,
            r_st.rz_sibling_prunes,
            r_st.irrelevant_frac(),
            r_st.replay_nodes,
            ver_ok
        )
        .map_err(|e| e.to_string())?;
    }

    let overall_node_spd = sum_base_nodes as f64 / sum_rz_nodes.max(1) as f64;
    let overall_wall_spd = sum_base_ms / sum_rz_ms.max(0.001);
    let verdict = if soundness_bugs > 0 {
        "INCONCLUSIVE"
    } else if overall_node_spd >= 2.0 && overall_wall_spd >= 1.2 {
        "STRONG_PASS"
    } else if overall_node_spd >= 1.3 {
        "REGIME_SPECIFIC"
    } else {
        "REFUTED_USEFUL"
    };

    println!(
        "\nEXP-004 Summary: base_nodes={}, rz_nodes={} ({:.2}x), base_ms={:.2}, rz_ms={:.2} ({:.2}x), sib_prunes={}, lemma_hits={}, soundness_bugs={}, verdict={}",
        sum_base_nodes, sum_rz_nodes, overall_node_spd, sum_base_ms, sum_rz_ms, overall_wall_spd, sum_sib_prunes, sum_lemma_hits, soundness_bugs, verdict
    );

    append_jsonl(&format!(
        "{{\"exp_id\":\"EXP-004\",\"git_commit\":\"{}\",\"linked\":[\"A1\",\"M2\",\"G5\"],\"cases\":{},\"soundness_bugs\":{},\"base_nodes\":{},\"rz_nodes\":{},\"node_speedup\":{:.4},\"wall_speedup\":{:.4},\"sib_prunes\":{},\"lemma_hits\":{},\"verdict\":\"{}\"}}",
        get_git_commit(),
        cases.len(),
        soundness_bugs,
        sum_base_nodes,
        sum_rz_nodes,
        overall_node_spd,
        overall_wall_spd,
        sum_sib_prunes,
        sum_lemma_hits,
        verdict
    ))?;

    if soundness_bugs > 0 {
        return Err(format!("EXP-004 failed with {soundness_bugs} soundness bugs!"));
    }
    Ok(())
}

pub fn run_exp005() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-005_por");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let csv_path = out_dir.join("results.csv");
    let mut csv = File::create(&csv_path).map_err(|e| e.to_string())?;
    writeln!(
        csv,
        "id,regime,variant,status,comm_frac,indep_frac,base_nodes,por_nodes,node_speedup,base_ms,por_ms,wall_speedup,killer_inj,killer_hits,comm_tt_hits,verifier_ok"
    )
    .map_err(|e| e.to_string())?;

    println!("\n=== EXP-005: Partial Order Reduction (M3) Commutativity & Sleep-Set df-pn ===");
    println!(
        "{:<22} {:<13} {:>6} {:>6} {:>8} {:>8} {:>7} {:>7} {:>7} {:>6}",
        "ID", "Regime", "Comm%", "Indp%", "BaseNod", "POR_Nod", "Spd(N)", "KillHit", "CommTT", "OK"
    );

    let cases: &[(&str, &str, Variant, &str, SolveGoal, Option<u16>)] = &[
        ("P01_disjoint_pawns", "disjoint_wing", Variant::Standard8x8, "6k1/ppp2ppp/8/8/8/8/PPP2PPP/6K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P02_disjoint_knights", "disjoint_wing", Variant::Standard8x8, "1n4k1/pp3ppp/8/8/8/8/PP3PPP/1N4K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P03_closed_center", "closed_pos", Variant::Standard8x8, "6k1/pp1p1ppp/2p1p3/3pP3/3P4/2P5/PP3PPP/6K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("T02_M2_backrank", "tactical_mate", Variant::Standard8x8, "3r2k1/5ppp/8/8/8/8/4QPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("T04_M3_efile", "tactical_mate", Variant::Standard8x8, "2rr2k1/5ppp/8/8/8/4Q3/4RPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("T05_M4_efile", "tactical_mate", Variant::Standard8x8, "1rrr2k1/5ppp/8/8/4Q3/4R3/4RPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(8)),
        ("M_4x4_start_d6", "miniboard", Variant::Mini4x4, Variant::Mini4x4.config().start_fen, SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("M_4x5_start_d6", "miniboard", Variant::Mini4x5, Variant::Mini4x5.config().start_fen, SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("M_5x5_start_d6", "miniboard", Variant::Gardner5x5, Variant::Gardner5x5.config().start_fen, SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("M_6x6_start_d5", "miniboard", Variant::LosAlamos6x6, Variant::LosAlamos6x6.config().start_fen, SolveGoal::ForceWin { attacker: Color::White }, Some(5)),
    ];

    let mut soundness_bugs = 0usize;
    let mut sum_base_nodes = 0u64;
    let mut sum_por_nodes = 0u64;
    let mut sum_base_ms = 0.0f64;
    let mut sum_por_ms = 0.0f64;
    let mut sum_comm_tt = 0u64;

    for &(id, regime, variant, fen, goal, max_ply) in cases {
        let mut board = Board::from_fen(variant, fen)?;
        let comm = measure_position_commutativity(&mut board, 15_000);

        let cfg = DfpnConfig {
            goal,
            max_ply,
            node_limit: 2_000_000,
            time_limit_ms: 15_000,
        };
        let mut base = DfpnSolver::new(cfg);
        let b_res = base.solve(&board);

        let mut por = PorDfpnSolver::new(goal, max_ply, 2_000_000, 15_000);
        let (p_res, p_st) = por.solve(&board);

        let ver_ok = if let Some(ref c) = p_res.certificate {
            let trimmed = trim_certificate(c);
            let rep = verify_certificate(&trimmed);
            if !rep.ok {
                soundness_bugs += 1;
                eprintln!("EXP-005 SOUNDNESS BUG on {id}: {:?}", rep.error);
            }
            rep.ok && p_res.status == b_res.status
        } else {
            false
        };

        let n_spd = b_res.stats.nodes_expanded as f64 / p_st.nodes_expanded.max(1) as f64;
        let w_spd = b_res.stats.wall_ms / p_st.wall_ms.max(0.001);

        sum_base_nodes += b_res.stats.nodes_expanded;
        sum_por_nodes += p_st.nodes_expanded;
        sum_base_ms += b_res.stats.wall_ms;
        sum_por_ms += p_st.wall_ms;
        sum_comm_tt += p_st.por_commuted_tt_hits;

        println!(
            "{:<22} {:<13} {:>5.1}% {:>5.1}% {:>8} {:>8} {:>6.2}x {:>7} {:>7} {:>6}",
            id,
            regime,
            comm.commuting_frac() * 100.0,
            comm.independent_frac() * 100.0,
            b_res.stats.nodes_expanded,
            p_st.nodes_expanded,
            n_spd,
            p_st.por_killer_hits,
            p_st.por_commuted_tt_hits,
            ver_ok
        );

        writeln!(
            csv,
            "{},{},{},{},{:.4},{:.4},{},{},{:.4},{:.4},{:.4},{:.4},{},{},{},{}",
            id,
            regime,
            variant.config().name,
            status_str(p_res.status),
            comm.commuting_frac(),
            comm.independent_frac(),
            b_res.stats.nodes_expanded,
            p_st.nodes_expanded,
            n_spd,
            b_res.stats.wall_ms,
            p_st.wall_ms,
            w_spd,
            p_st.por_killer_injections,
            p_st.por_killer_hits,
            p_st.por_commuted_tt_hits,
            ver_ok
        )
        .map_err(|e| e.to_string())?;
    }

    let overall_node_spd = sum_base_nodes as f64 / sum_por_nodes.max(1) as f64;
    let overall_wall_spd = sum_base_ms / sum_por_ms.max(0.001);
    let verdict = if soundness_bugs > 0 {
        "INCONCLUSIVE"
    } else if overall_node_spd >= 1.5 && overall_wall_spd >= 1.15 {
        "STRONG_PASS"
    } else if overall_node_spd >= 1.15 {
        "REGIME_SPECIFIC"
    } else {
        "REFUTED_USEFUL"
    };

    println!(
        "\nEXP-005 Summary: base_nodes={}, por_nodes={} ({:.2}x), base_ms={:.2}, por_ms={:.2} ({:.2}x), comm_tt_hits={}, verdict={}",
        sum_base_nodes, sum_por_nodes, overall_node_spd, sum_base_ms, sum_por_ms, overall_wall_spd, sum_comm_tt, verdict
    );

    append_jsonl(&format!(
        "{{\"exp_id\":\"EXP-005\",\"git_commit\":\"{}\",\"linked\":[\"M3\"],\"cases\":{},\"soundness_bugs\":{},\"base_nodes\":{},\"por_nodes\":{},\"node_speedup\":{:.4},\"wall_speedup\":{:.4},\"comm_tt_hits\":{},\"verdict\":\"{}\"}}",
        get_git_commit(),
        cases.len(),
        soundness_bugs,
        sum_base_nodes,
        sum_por_nodes,
        overall_node_spd,
        overall_wall_spd,
        sum_comm_tt,
        verdict
    ))?;

    if soundness_bugs > 0 {
        return Err(format!("EXP-005 failed with {soundness_bugs} soundness bugs!"));
    }
    Ok(())
}

pub fn run_exp006() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-006_proof_patcher");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let csv_path = out_dir.join("results.csv");
    let mut csv = File::create(&csv_path).map_err(|e| e.to_string())?;
    writeln!(
        csv,
        "id,bucket,variant,hamming,in_rz,out_rz,atk_div,d_b,preserved,base_nodes,patch_nodes,node_save_ratio,reused_nodes,patched_subtrees,full_fallback,base_ms,patch_ms,verifier_ok"
    )
    .map_err(|e| e.to_string())?;

    println!("\n=== EXP-006: Proof-Patcher (A7, G8) & Quantitative Bisimulation d_B (N8) ===");
    println!(
        "{:<22} {:<10} {:>5} {:>5} {:>5} {:>8} {:>8} {:>7} {:>5} {:>6}",
        "ID", "Bucket", "d_B", "InRZ", "Pres", "BaseNod", "PtchNod", "SaveR", "Fallb", "OK"
    );

    // Pairs: (id, bucket, variant, s1_fen, s2_fen, goal, max_ply)
    let pairs: &[(&str, &str, Variant, &str, &str, SolveGoal, Option<u16>)] = &[
        // Outside RZ (6 pairs)
        ("P01_out_pawn_b3", "outside_RZ", Variant::Standard8x8, "3r2k1/1pp2ppp/8/8/8/8/1PP1QPPP/4R1K1 w - - 0 1", "3r2k1/1pp2ppp/8/8/8/1P6/2P1QPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P02_out_pawn_a6", "outside_RZ", Variant::Standard8x8, "3r2k1/ppp2ppp/8/8/8/8/PPP1QPPP/4R1K1 w - - 0 1", "3r2k1/1pp2ppp/p7/8/8/8/PPP1QPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P03_out_add_Nc6", "outside_RZ", Variant::Standard8x8, "3r2k1/1pp2ppp/8/8/8/8/1PP1QPPP/4R1K1 w - - 0 1", "3r2k1/1pp2ppp/2n5/8/8/8/1PP1QPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P04_out_efile_a3", "outside_RZ", Variant::Standard8x8, "2rr2k1/1pp2ppp/8/8/8/4Q3/1PP1RPPP/4R1K1 w - - 0 1", "2rr2k1/1pp2ppp/8/8/8/P3Q3/1PP1RPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("P05_out_add_Ra8", "outside_RZ", Variant::Standard8x8, "5r1k/1pp3pp/7N/8/8/1Q6/1PP5/6K1 w - - 0 1", "r4r1k/1pp3pp/7N/8/8/1Q6/1PP5/6K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P06_out_draw_KPK", "outside_RZ", Variant::Standard8x8, "8/8/4k3/8/4P3/4K3/8/8 w - - 0 1", "8/8/4k3/8/4P3/4K3/8/8 w - - 0 1", SolveGoal::ForceAtLeastDraw { defender: Color::Black }, Some(10)),
        // Boundary RZ (6 pairs)
        ("P07_bnd_h6_pawn", "boundary_RZ", Variant::Standard8x8, "3r2k1/1pp2ppp/8/8/8/8/1PP1QPPP/4R1K1 w - - 0 1", "3r2k1/1pp2pp1/7p/8/8/8/1PP1QPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P08_bnd_c7_to_c6", "boundary_RZ", Variant::Standard8x8, "3r2k1/1pp2ppp/8/8/8/8/1PP1QPPP/4R1K1 w - - 0 1", "3r2k1/1p3ppp/2p5/8/8/8/1PP1QPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P09_bnd_Qe2_to_c4", "boundary_RZ", Variant::Standard8x8, "3r2k1/1pp2ppp/8/8/8/8/1PP1QPPP/4R1K1 w - - 0 1", "3r2k1/1pp2ppp/8/8/2Q5/8/1PP2PPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P10_bnd_Re1_to_e2", "boundary_RZ", Variant::Standard8x8, "5rk1/5ppp/8/8/8/8/4QPPP/4R1K1 w - - 0 1", "3r2k1/5ppp/8/8/8/4Q3/4RPPP/6K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P11_bnd_smoth_Qa2", "boundary_RZ", Variant::Standard8x8, "5r1k/6pp/7N/8/8/1Q6/8/6K1 w - - 0 1", "5r1k/6pp/7N/8/8/8/Q7/6K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P12_bnd_mini_4x4", "boundary_RZ", Variant::Mini4x4, "rqkr/pppp/PPPP/RQKR w - - 0 1", "rqkr/pppp/PPPP/1QKR w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        // Inside RZ (6 pairs)
        ("P13_in_f7_to_f6", "inside_RZ", Variant::Standard8x8, "3r2k1/1pp2ppp/8/8/8/8/1PP1QPPP/4R1K1 w - - 0 1", "3r2k1/1pp3pp/5p2/8/8/8/1PP1QPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P14_in_add_Bf8", "inside_RZ", Variant::Standard8x8, "3r2k1/5ppp/8/8/8/8/4QPPP/4R1K1 w - - 0 1", "3r1bk1/5ppp/8/8/8/8/4QPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P15_in_remove_Re1", "inside_RZ", Variant::Standard8x8, "3r2k1/5ppp/8/8/8/8/4QPPP/4R1K1 w - - 0 1", "3r2k1/5ppp/8/8/8/8/4QPPP/6K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P16_in_block_e5", "inside_RZ", Variant::Standard8x8, "2rr2k1/5ppp/8/8/8/4Q3/4RPPP/4R1K1 w - - 0 1", "2rr2k1/5ppp/8/4p3/8/4Q3/4RPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
        ("P17_in_smoth_noN", "inside_RZ", Variant::Standard8x8, "5r1k/6pp/7N/8/8/1Q6/8/6K1 w - - 0 1", "5r1k/6pp/8/8/8/1Q6/8/6K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("P18_in_KPK_shift", "inside_RZ", Variant::Standard8x8, "8/8/4k3/8/4P3/4K3/8/8 w - - 0 1", "4k3/8/4K3/4P3/8/8/8/8 w - - 0 1", SolveGoal::ForceAtLeastDraw { defender: Color::Black }, Some(10)),
    ];

    let mut soundness_bugs = 0usize;
    let mut db_vec = Vec::new();
    let mut log_patch_vec = Vec::new();
    let mut out_zero_count = 0usize;
    let mut sum_base_out = 0u64;
    let mut sum_patch_out = 0u64;

    for &(id, bucket, variant, f1, f2, goal, max_ply) in pairs {
        let s1 = Board::from_fen(variant, f1)?;
        let s2 = Board::from_fen(variant, f2)?;
        let cfg = DfpnConfig {
            goal,
            max_ply,
            node_limit: 2_000_000,
            time_limit_ms: 15_000,
        };

        let mut base1 = DfpnSolver::new(cfg);
        let res1 = base1.solve(&s1);
        let cert1 = trim_certificate(res1.certificate.as_ref().expect("s1 must solve"));
        let rz_mask = certificate_rz_mask(&cert1, &s1);
        let dist = bisimulation_distance(&s1, &s2, rz_mask);

        // Fresh baseline solve on s2
        let mut base2 = DfpnSolver::new(cfg);
        let res2 = base2.solve(&s2);

        // Proof-Patcher from cert1 -> s2
        let patch = patch_proof(&cert1, &s2, cfg);
        if !patch.verifier_ok {
            soundness_bugs += 1;
            eprintln!("EXP-006 SOUNDNESS BUG on {id}: {:?}", patch.verifier_error);
        }

        if bucket == "outside_RZ" {
            if patch.patch_search_nodes == 0 {
                out_zero_count += 1;
            }
            sum_base_out += res2.stats.nodes_expanded;
            sum_patch_out += patch.patch_search_nodes;
        }

        let save_ratio = res2.stats.nodes_expanded as f64 / patch.patch_search_nodes.max(1) as f64;
        db_vec.push(dist.d_b);
        log_patch_vec.push((patch.patch_search_nodes as f64 + 1.0).ln());

        println!(
            "{:<22} {:<10} {:>5.2} {:>5} {:>5} {:>8} {:>8} {:>6.1}x {:>5} {:>6}",
            id,
            bucket,
            dist.d_b,
            dist.inside_rz_diff,
            patch.outcome_preserved,
            res2.stats.nodes_expanded,
            patch.patch_search_nodes,
            save_ratio,
            patch.full_fallback,
            patch.verifier_ok
        );

        writeln!(
            csv,
            "{},{},{},{},{},{},{},{:.2},{},{},{},{:.4},{},{},{},{:.4},{:.4},{}",
            id,
            bucket,
            variant.config().name,
            dist.hamming_squares,
            dist.inside_rz_diff,
            dist.outside_rz_diff,
            dist.attack_divergence,
            dist.d_b,
            patch.outcome_preserved,
            res2.stats.nodes_expanded,
            patch.patch_search_nodes,
            save_ratio,
            patch.reused_nodes,
            patch.patched_subtrees,
            patch.full_fallback,
            res2.stats.wall_ms,
            patch.wall_ms,
            patch.verifier_ok
        )
        .map_err(|e| e.to_string())?;
    }

    let corr = pearson_r(&db_vec, &log_patch_vec);
    let verdict = if soundness_bugs > 0 {
        "INCONCLUSIVE"
    } else if out_zero_count >= 4 && corr > 0.3 {
        "STRONG_PASS"
    } else {
        "REGIME_SPECIFIC"
    };

    println!(
        "\nEXP-006 Summary: outside_RZ zero_search={}/6 (base_nodes={} -> patch_nodes={}), Pearson r(d_B, log_patch)={:.4}, soundness_bugs={}, verdict={}",
        out_zero_count, sum_base_out, sum_patch_out, corr, soundness_bugs, verdict
    );

    append_jsonl(&format!(
        "{{\"exp_id\":\"EXP-006\",\"git_commit\":\"{}\",\"linked\":[\"A7\",\"N8\",\"G8\"],\"pairs\":{},\"soundness_bugs\":{},\"outside_rz_zero_search\":{},\"pearson_db_log_patch\":{:.4},\"verdict\":\"{}\"}}",
        get_git_commit(),
        pairs.len(),
        soundness_bugs,
        out_zero_count,
        corr,
        verdict
    ))?;

    if soundness_bugs > 0 {
        return Err(format!("EXP-006 failed with {soundness_bugs} soundness bugs!"));
    }
    Ok(())
}

pub fn run_exp007() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-007_assume_guarantee");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let csv_path = out_dir.join("results.csv");
    let mut csv = File::create(&csv_path).map_err(|e| e.to_string())?;
    writeln!(
        csv,
        "id,expected_coupled,contract_held,active_pieces,external_pieces,status,base_nodes,ag_local_nodes,ag_lift_nodes,ag_total_nodes,node_speedup,base_ms,ag_ms,wall_speedup,verifier_ok"
    )
    .map_err(|e| e.to_string())?;

    println!("\n=== EXP-007: Assume-Guarantee Causal Cone Decomposition (N4) ===");
    println!(
        "{:<22} {:>7} {:>7} {:>6} {:>8} {:>8} {:>7} {:>7} {:>7} {:>6}",
        "ID", "ExpCpl", "Held", "Act/Ex", "BaseNod", "AG_Tot", "Spd(N)", "BaseMs", "AG_Ms", "OK"
    );

    let cases: &[(&str, bool, &str, SolveGoal, Option<u16>)] = &[
        // Decoupled cases (expected_coupled = false -> contract should hold)
        ("AG01_dec_M2_pawns", false, "5rk1/pp3ppp/8/8/8/5Q2/PP3PPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("AG02_dec_M2_qside_N", false, "5rk1/pp3ppp/2p5/8/8/1P3Q2/P1P2PPP/1N2R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("AG03_dec_M2_backrank", false, "3r2k1/pp3ppp/2p5/8/8/1P6/P1P1QPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("AG04_dec_M2_smoth", false, "5r1k/pp4pp/2p4N/8/8/1P3Q2/P1P5/6K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("AG05_dec_M2_clut_b", false, "b4rk1/1p3ppp/p7/8/8/1P3Q2/P1P2PPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("AG06_dec_M2_disp", false, "3r2k1/pp3ppp/2p5/8/8/1P6/P1P1QPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(2)),
        ("AG07_dec_M2_doubleP", false, "3r2k1/pp3ppp/p1p5/8/8/PP6/2P1QPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        // Coupled negative cases (expected_coupled = true -> contract MUST detect coupling!)
        ("AG08_cpl_Ra8_behind", true, "r1b3k1/pp3ppp/8/8/8/5Q2/PP3PPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("AG09_cpl_Nd6_hop", true, "5rk1/pp3ppp/3n4/8/8/5Q2/PP3PPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(4)),
        ("AG10_cpl_M3_long", true, "2rr2k1/pp3ppp/8/8/8/4Q3/PP2RPPP/4R1K1 w - - 0 1", SolveGoal::ForceWin { attacker: Color::White }, Some(6)),
    ];

    let mut soundness_bugs = 0usize;
    let mut contract_correct = 0usize;
    let mut sum_base_dec = 0u64;
    let mut sum_ag_dec = 0u64;

    for &(id, exp_coupled, fen, goal, max_ply) in cases {
        let board = Board::from_fen(Variant::Standard8x8, fen)?;
        let cfg = DfpnConfig {
            goal,
            max_ply,
            node_limit: 2_000_000,
            time_limit_ms: 15_000,
        };

        let mut base = DfpnSolver::new(cfg);
        let b_res = base.solve(&board);

        let ag = solve_assume_guarantee(&board, cfg);
        if !ag.verifier_ok || ag.status != b_res.status {
            soundness_bugs += 1;
            eprintln!("EXP-007 SOUNDNESS/STATUS BUG on {id}: {:?}", ag.verifier_error);
        }

        if ag.cone.contract_held == !exp_coupled {
            contract_correct += 1;
        }
        if !exp_coupled {
            sum_base_dec += b_res.stats.nodes_expanded;
            sum_ag_dec += ag.total_nodes;
        }

        let n_spd = b_res.stats.nodes_expanded as f64 / ag.total_nodes.max(1) as f64;
        let w_spd = b_res.stats.wall_ms / ag.wall_ms.max(0.001);

        println!(
            "{:<22} {:>7} {:>7} {:>2}/{:<3} {:>8} {:>8} {:>6.2}x {:>7.2} {:>7.2} {:>6}",
            id,
            exp_coupled,
            ag.cone.contract_held,
            ag.cone.active_pieces,
            ag.cone.external_pieces,
            b_res.stats.nodes_expanded,
            ag.total_nodes,
            n_spd,
            b_res.stats.wall_ms,
            ag.wall_ms,
            ag.verifier_ok
        );

        writeln!(
            csv,
            "{},{},{},{},{},{},{},{},{},{},{:.4},{:.4},{:.4},{:.4},{}",
            id,
            exp_coupled,
            ag.cone.contract_held,
            ag.cone.active_pieces,
            ag.cone.external_pieces,
            status_str(ag.status),
            b_res.stats.nodes_expanded,
            ag.local_nodes,
            ag.lift_patch_nodes,
            ag.total_nodes,
            n_spd,
            b_res.stats.wall_ms,
            ag.wall_ms,
            w_spd,
            ag.verifier_ok
        )
        .map_err(|e| e.to_string())?;
    }

    let dec_spd = sum_base_dec as f64 / sum_ag_dec.max(1) as f64;
    let verdict = if soundness_bugs > 0 {
        "INCONCLUSIVE"
    } else if contract_correct == cases.len() && dec_spd >= 1.5 {
        "STRONG_PASS"
    } else {
        "REGIME_SPECIFIC"
    };

    println!(
        "\nEXP-007 Summary: contract_accuracy={}/{}, decoupled_node_speedup={:.2}x (base={} -> ag={}), soundness_bugs={}, verdict={}",
        contract_correct, cases.len(), dec_spd, sum_base_dec, sum_ag_dec, soundness_bugs, verdict
    );

    append_jsonl(&format!(
        "{{\"exp_id\":\"EXP-007\",\"git_commit\":\"{}\",\"linked\":[\"N4\"],\"cases\":{},\"soundness_bugs\":{},\"contract_accuracy\":{},\"decoupled_node_speedup\":{:.4},\"verdict\":\"{}\"}}",
        get_git_commit(),
        cases.len(),
        soundness_bugs,
        contract_correct,
        dec_spd,
        verdict
    ))?;

    if soundness_bugs > 0 {
        return Err(format!("EXP-007 failed with {soundness_bugs} soundness bugs!"));
    }
    Ok(())
}
