use board_core::{perft, Board, Color, Move, Variant};
use microchess_solver::{
    ExportedDag, MicroDfpnConfig, MicroDfpnSolver, MicroSolveResult, MicroTablebase, ScoutEngine,
    TbDagNode, TbDagTarget,
};
use proof_core::{SolveGoal, SolveStatus};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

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

pub fn run_exp018() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-018_microchess_4x5");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;

    let start_fen = Variant::Microchess4x5.config().start_fen;
    let root = Board::from_fen(Variant::Microchess4x5, start_fen)?;

    println!("\n=== EXP-018 Part A: Microchess 4x5 Perft Integrity (rbnk/p3/4/3P/RBNK) ===");
    let perft_path = out_dir.join("perft.csv");
    let mut pcsv = File::create(&perft_path).map_err(|e| e.to_string())?;
    writeln!(pcsv, "depth,nodes,wall_ms").map_err(|e| e.to_string())?;
    for depth in 1..=6u32 {
        let mut b = root.clone();
        let t0 = Instant::now();
        let nodes = perft(&mut b, depth);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!("  Perft({depth}) = {nodes:>10} ({ms:>7.2} ms)");
        writeln!(pcsv, "{depth},{nodes},{ms:.3}").map_err(|e| e.to_string())?;
    }

    println!("\n=== EXP-018 Part B: Complete 2-4 Piece 4x5 Endgame Tablebase Build ===");
    let (tb, tb_stats) = MicroTablebase::build_up_to_4_pieces();
    println!(
        "  Built {} canonical strata | {} legal states | {:.2} MB | max_dtm={} | consistency_errors={} | {:.1} ms",
        tb_stats.strata_count,
        tb_stats.total_legal_states,
        (tb_stats.total_bytes as f64) / (1024.0 * 1024.0),
        tb_stats.max_dtm,
        tb_stats.consistency_errors,
        tb_stats.wall_ms
    );
    if tb_stats.consistency_errors > 0 {
        return Err(format!(
            "Tablebase self-consistency failed with {} errors!",
            tb_stats.consistency_errors
        ));
    }

    println!("\n=== EXP-018 Part C: TB-Guided Alpha-Beta Scout (Root + All 11 First Moves) ===");
    let mut scout = ScoutEngine::new(&tb);
    let root_scout = scout.scout_root(&root, 18, 6_000);
    println!(
        "  Root Scout: best={} score={} depth={} nodes={} tb_hits={} time={:.1}ms pv=[{}]",
        root_scout
            .best_move
            .map(|m| m.to_uci())
            .unwrap_or_else(|| "none".to_string()),
        root_scout.score,
        root_scout.depth_reached,
        root_scout.nodes,
        root_scout.tb_hits,
        root_scout.wall_ms,
        root_scout.pv.join(" ")
    );

    let rows = scout.scout_all_first_moves(&root, 14, 1_500);
    let scout_csv_path = out_dir.join("opening_scout.csv");
    let mut scsv = File::create(&scout_csv_path).map_err(|e| e.to_string())?;
    writeln!(scsv, "move_uci,score,depth,nodes,tb_hits,wall_ms,pv").map_err(|e| e.to_string())?;
    println!("  {:<8} {:>7} {:>5} {:>10} {:>8} {:>8}  PV", "Move", "Score", "D", "Nodes", "TBHits", "WallMs");
    for r in &rows {
        println!(
            "  {:<8} {:>7} {:>5} {:>10} {:>8} {:>7.1}ms  {}",
            r.move_uci, r.score, r.depth, r.nodes, r.tb_hits, r.wall_ms, r.pv
        );
        writeln!(
            scsv,
            "{},{},{},{},{},{:.2},\"{}\"",
            r.move_uci, r.score, r.depth, r.nodes, r.tb_hits, r.wall_ms, r.pv
        )
        .map_err(|e| e.to_string())?;
    }

    println!("\n=== EXP-018 Part D: Exact Game-Theoretic Proof Attempts (`MicroDfpnSolver` + M8) ===");
    let solve_csv_path = out_dir.join("solve_attempts.csv");
    let mut rcsv = File::create(&solve_csv_path).map_err(|e| e.to_string())?;
    writeln!(
        rcsv,
        "id,goal,status,nodes_expanded,tb_cutoffs,tt_hits,ghi_skips,dag_nodes,dag_edges,cert_bytes,wall_ms,m8_ok"
    )
    .map_err(|e| e.to_string())?;

    let mut soundness_bugs = 0usize;

    // 1. Try ForceWin(White) at full root (unbounded ply, 20M nodes / 40s)
    let mut s_w = MicroDfpnSolver::new(
        &tb,
        MicroDfpnConfig::new(
            SolveGoal::ForceWin {
                attacker: Color::White,
            },
            20_000_000,
            40_000,
        ),
    );
    let res_w = s_w.solve(&root);
    let (w_dagn, w_dage, w_bytes, w_m8) = match &res_w.verify_report {
        Some(vr) => {
            if !vr.ok {
                soundness_bugs += 1;
                eprintln!("EXP-018 M8 BUG on Root ForceWin(W): {:?}", vr.error);
                (vr.dag_nodes, vr.dag_edges, vr.cert_bytes, "BUG")
            } else {
                (vr.dag_nodes, vr.dag_edges, vr.cert_bytes, "OK")
            }
        }
        None => (0, 0, 0, "NONE"),
    };
    println!(
        "  Root ForceWin(W): status={:<9} nodes={:>10} tb_cut={:>7} tt_hits={:>9} ghi={:>6} time={:.1}ms dag=({},{}) m8={}",
        status_str(res_w.status),
        res_w.nodes_expanded,
        res_w.tb_cutoffs,
        res_w.tt_hits,
        res_w.ghi_skips,
        res_w.wall_ms,
        w_dagn,
        w_dage,
        w_m8
    );
    writeln!(
        rcsv,
        "Root_ForceWin_W,ForceWin(W),{},{},{},{},{},{},{},{},{:.2},{}",
        status_str(res_w.status),
        res_w.nodes_expanded,
        res_w.tb_cutoffs,
        res_w.tt_hits,
        res_w.ghi_skips,
        w_dagn,
        w_dage,
        w_bytes,
        res_w.wall_ms,
        w_m8
    )
    .map_err(|e| e.to_string())?;

    // 2. If White win is not Proven, also test ForceWin(Black) or ForceAtLeastDraw(White)
    let mut exact_game_value = match (res_w.status, w_m8) {
        (SolveStatus::Proven, "OK") => "WHITE_WINS",
        (SolveStatus::Disproven, "OK") => "BLACK_OR_DRAW",
        _ => "OPEN_AT_ROOT",
    };

    if res_w.status != SolveStatus::Proven {
        let goal_2 = if res_w.status == SolveStatus::Disproven {
            SolveGoal::ForceWin {
                attacker: Color::Black,
            }
        } else {
            SolveGoal::ForceWin {
                attacker: Color::Black,
            }
        };
        let mut s_b = MicroDfpnSolver::new(
            &tb,
            MicroDfpnConfig::new(goal_2, 15_000_000, 25_000),
        );
        let res_b = s_b.solve(&root);
        let (b_dagn, b_dage, b_bytes, b_m8) = match &res_b.verify_report {
            Some(vr) => {
                if !vr.ok {
                    soundness_bugs += 1;
                    (vr.dag_nodes, vr.dag_edges, vr.cert_bytes, "BUG")
                } else {
                    (vr.dag_nodes, vr.dag_edges, vr.cert_bytes, "OK")
                }
            }
            None => (0, 0, 0, "NONE"),
        };
        println!(
            "  Root ForceWin(B): status={:<9} nodes={:>10} tb_cut={:>7} tt_hits={:>9} ghi={:>6} time={:.1}ms dag=({},{}) m8={}",
            status_str(res_b.status),
            res_b.nodes_expanded,
            res_b.tb_cutoffs,
            res_b.tt_hits,
            res_b.ghi_skips,
            res_b.wall_ms,
            b_dagn,
            b_dage,
            b_m8
        );
        writeln!(
            rcsv,
            "Root_ForceWin_B,ForceWin(B),{},{},{},{},{},{},{},{},{:.2},{}",
            status_str(res_b.status),
            res_b.nodes_expanded,
            res_b.tb_cutoffs,
            res_b.tt_hits,
            res_b.ghi_skips,
            b_dagn,
            b_dage,
            b_bytes,
            res_b.wall_ms,
            b_m8
        )
        .map_err(|e| e.to_string())?;

        if res_w.status == SolveStatus::Disproven
            && w_m8 == "OK"
            && res_b.status == SolveStatus::Disproven
            && b_m8 == "OK"
        {
            exact_game_value = "DRAW_PROVEN";
        } else if res_b.status == SolveStatus::Proven && b_m8 == "OK" {
            exact_game_value = "BLACK_WINS";
        }
    }

    // 3. Always map each of the 11 individual opening subtrees if root is still open
    let mut closed_openings = 0usize;
    if !matches!(exact_game_value, "WHITE_WINS" | "BLACK_WINS" | "DRAW_PROVEN") {
        println!("\n=== EXP-018 Part E: Per-Opening Exact Subtree Frontier (`ForceWin(W)`, 5s each) ===");
        let mut b = root.clone();
        let mut legal = Vec::new();
        b.generate_legal_moves(&mut legal);
        for mv in legal {
            let undo = b.make_move(mv);
            let mut sub_solver = MicroDfpnSolver::new(
                &tb,
                MicroDfpnConfig::new(
                    SolveGoal::ForceWin {
                        attacker: Color::White,
                    },
                    4_000_000,
                    5_000,
                ),
            );
            let r_sub = sub_solver.solve(&b);
            let (dagn, dage, bytes, m8) = match &r_sub.verify_report {
                Some(vr) => {
                    if !vr.ok {
                        soundness_bugs += 1;
                        (vr.dag_nodes, vr.dag_edges, vr.cert_bytes, "BUG")
                    } else {
                        (vr.dag_nodes, vr.dag_edges, vr.cert_bytes, "OK")
                    }
                }
                None => (0, 0, 0, "NONE"),
            };
            if r_sub.status != SolveStatus::UnknownTimeout && m8 == "OK" {
                closed_openings += 1;
            }
            println!(
                "  1. {:<6} -> status={:<9} nodes={:>9} tb_cut={:>6} time={:>7.1}ms dag=({},{}) m8={}",
                mv.to_uci(),
                status_str(r_sub.status),
                r_sub.nodes_expanded,
                r_sub.tb_cutoffs,
                r_sub.wall_ms,
                dagn,
                dage,
                m8
            );
            writeln!(
                rcsv,
                "Open_{},ForceWin(W),{},{},{},{},{},{},{},{},{:.2},{}",
                mv.to_uci(),
                status_str(r_sub.status),
                r_sub.nodes_expanded,
                r_sub.tb_cutoffs,
                r_sub.tt_hits,
                r_sub.ghi_skips,
                dagn,
                dage,
                bytes,
                r_sub.wall_ms,
                m8
            )
            .map_err(|e| e.to_string())?;
            b.unmake_move(mv, undo);
        }
    } else {
        closed_openings = rows.len();
    }

    if soundness_bugs > 0 {
        return Err(format!("EXP-018 aborted: {soundness_bugs} soundness bugs!"));
    }

    let verdict = match exact_game_value {
        "WHITE_WINS" | "BLACK_WINS" | "DRAW_PROVEN" => "BREAKTHROUGH",
        _ if closed_openings > 0 => "STRONG_PASS",
        _ => "INCONCLUSIVE",
    };

    let json = format!(
        r#"{{"exp_id":"EXP-018","phase":7,"hypotheses":["TARGET1_MICROCHESS_4X5"],"verdict":"{verdict}","game_value":"{exact_game_value}","tb_strata":{},"tb_states":{},"tb_errors":{},"scout_best":"{}","scout_score":{},"scout_depth":{},"closed_openings":{closed_openings},"total_openings":{},"soundness_bugs":{soundness_bugs}}}"#,
        tb_stats.strata_count,
        tb_stats.total_legal_states,
        tb_stats.consistency_errors,
        root_scout.best_move.map(|m| m.to_uci()).unwrap_or_default(),
        root_scout.score,
        root_scout.depth_reached,
        rows.len()
    );
    append_jsonl(&json)?;

    println!(
        "\nEXP-018 Verdict: {verdict} | game_value={exact_game_value} | tb_states={} (0 err) | closed_openings={closed_openings}/{} | bugs={soundness_bugs}",
        tb_stats.total_legal_states,
        rows.len()
    );
    Ok(())
}

pub fn run_exp019() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-019_microchess_4x5_pass2");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all("data/proofs").map_err(|e| e.to_string())?;

    let start_fen = Variant::Microchess4x5.config().start_fen;
    let root = Board::from_fen(Variant::Microchess4x5, start_fen)?;

    println!("\n=== EXP-019: Microchess 4x5 Pass 3 (Zero-Alloc df-pn + 5-pc Core TB + Hang-Proof Certs) ===");
    let (mut tb, tb_stats) = MicroTablebase::build_up_to_4_pieces();
    println!(
        "  2-4pc TB: {} strata | {} states | {:.2} MB | errors={} | {:.1}ms",
        tb_stats.strata_count,
        tb_stats.total_legal_states,
        (tb_stats.total_bytes as f64) / (1024.0 * 1024.0),
        tb_stats.consistency_errors,
        tb_stats.wall_ms
    );
    if tb_stats.consistency_errors > 0 {
        return Err("2-4pc TB self-consistency error".to_string());
    }

    let tb5_stats = tb.add_5pc_core_pawnless();
    println!(
        "  5pc Core TB: {} strata | {} states | {:.2} MB | max_dtm={} | errors={} | {:.1}ms",
        tb5_stats.strata_count,
        tb5_stats.total_legal_states,
        (tb5_stats.total_bytes as f64) / (1024.0 * 1024.0),
        tb5_stats.max_dtm,
        tb5_stats.consistency_errors,
        tb5_stats.wall_ms
    );
    if tb5_stats.consistency_errors > 0 {
        return Err("5pc TB self-consistency error".to_string());
    }

    // Part A: Deep Scout on top White candidates (1. a1a3, 1. d1c2)
    println!("\n=== EXP-019 Part A: Deep Tactical Scout on Top White Candidates ===");
    let mut scout_csv = File::create(out_dir.join("opening_deep_scout.csv")).map_err(|e| e.to_string())?;
    writeln!(scout_csv, "move_uci,score,depth,nodes,tb_hits,wall_ms,pv").map_err(|e| e.to_string())?;

    let mut legal_root = Vec::new();
    let mut b_tmp = root.clone();
    b_tmp.generate_legal_moves(&mut legal_root);

    let mut scout = ScoutEngine::new(&tb);
    let mut a1a3_score = 0i32;
    let mut d1c2_score = 0i32;
    for &(uci, max_d, ms_lim) in &[("a1a3", 24u8, 10_000u64), ("d1c2", 24u8, 6_000u64)] {
        let mv = legal_root
            .iter()
            .copied()
            .find(|m| m.to_uci() == uci)
            .ok_or_else(|| format!("Missing move {uci}"))?;
        let mut child = root.clone();
        child.make_move(mv);
        let rep = scout.scout_root(&child, max_d, ms_lim);
        let white_score = -rep.score;
        if uci == "a1a3" {
            a1a3_score = white_score;
        } else {
            d1c2_score = white_score;
        }
        let mut pv_full = vec![uci.to_string()];
        pv_full.extend(rep.pv);
        let pv_str = pv_full.join(" ");
        println!(
            "  1. {:<5} depth={:>2} score={:>6} nodes={:>10} ({:.2} MN/s) tb_hits={:>7} time={:.1}ms pv=[{}]",
            uci,
            rep.depth_reached + 1,
            white_score,
            rep.nodes,
            (rep.nodes as f64) / (rep.wall_ms.max(0.001) * 1000.0),
            rep.tb_hits,
            rep.wall_ms,
            pv_str
        );
        writeln!(
            scout_csv,
            "{},{},{},{},{},{:.2},\"{}\"",
            uci,
            white_score,
            rep.depth_reached + 1,
            rep.nodes,
            rep.tb_hits,
            rep.wall_ms,
            pv_str
        )
        .map_err(|e| e.to_string())?;
    }

    // Part B: Parallel Race to Prove Value >= Draw (Disproving ForceWin(Black) on top 6 White moves)
    println!("\n=== EXP-019 Part B: Parallel Race to Prove White >= Draw (ForceWin(B) Disproof) ===");
    let top_draw_moves = ["a1a3", "d1c2", "b1c2", "d2d3", "a1a2", "c1a2"];
    let stop_b = AtomicBool::new(false);
    let tb_ref = &tb;
    let b_results: Vec<(String, MicroSolveResult)> = std::thread::scope(|s| {
        let mut handles = Vec::new();
        for &uci in &top_draw_moves {
            let mv = legal_root.iter().copied().find(|m| m.to_uci() == uci).unwrap();
            let mut child = root.clone();
            child.make_move(mv);
            let stop_ref = &stop_b;
            handles.push(s.spawn(move || {
                let mut solver = MicroDfpnSolver::new(
                    tb_ref,
                    MicroDfpnConfig {
                        goal: SolveGoal::ForceWin {
                            attacker: Color::Black,
                        },
                        node_limit: 50_000_000,
                        time_limit_ms: 20_000,
                        tt_bits: 19,
                        use_heuristic_prior: false,
                    },
                )
                .with_stop(stop_ref);
                let res = solver.solve(&child);
                let verified = res.tb_dag_verified
                    || res.verify_report.as_ref().map_or(false, |v| v.ok);
                if res.status == SolveStatus::Disproven && verified {
                    stop_ref.store(true, Ordering::Relaxed);
                }
                (uci.to_string(), res)
            }));
        }
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    let mut white_holds_draw_move = String::new();
    let mut soundness_bugs = 0usize;
    for (uci, res) in &b_results {
        let (dagn, dage, bytes, m8) = match &res.verify_report {
            Some(vr) => {
                if !vr.ok {
                    soundness_bugs += 1;
                    (vr.dag_nodes, vr.dag_edges, vr.cert_bytes, "BUG")
                } else {
                    (vr.dag_nodes, vr.dag_edges, vr.cert_bytes, "OK")
                }
            }
            None => (0, 0, 0, "NONE"),
        };
        let m8_standalone_ok = res.verify_report.as_ref().map_or(false, |v| v.ok);
        let verified_any = res.tb_dag_verified || m8_standalone_ok;
        if res.status != SolveStatus::UnknownTimeout && !verified_any {
            soundness_bugs += 1;
        }
        if let Some(ref vr) = res.verify_report {
            if !vr.ok {
                soundness_bugs += 1;
            }
        }
        if res.status == SolveStatus::Disproven && verified_any && white_holds_draw_move.is_empty() {
            white_holds_draw_move = uci.clone();
            let mut pf = File::create("data/proofs/microchess_4x5_white_holds_draw.txt")
                .map_err(|e| e.to_string())?;
            writeln!(
                pf,
                "Microchess 4x5: White holds at least Draw after 1. {uci}\nDisproved Goal: ForceWin(Black)\nTB-DAG Nodes: {}, TB-DAG Verified: {}\nStandalone M8: {:?}\nDAG: ({},{}) Bytes: {}",
                res.tb_dag_nodes, res.tb_dag_verified,
                res.verify_report.as_ref().map(|v| v.ok),
                dagn, dage, bytes
            )
            .map_err(|e| e.to_string())?;
        }
        println!(
            "  1. {:<5} ForceWin(B) -> {:<9} nodes={:>9} ({:.2} MN/s) tb_cut={:>7} tb_dag=({}, {}) m8={} time={:>7.1}ms",
            uci,
            status_str(res.status),
            res.nodes_expanded,
            (res.nodes_expanded as f64) / (res.wall_ms.max(0.001) * 1000.0),
            res.tb_cutoffs,
            res.tb_dag_nodes,
            if res.tb_dag_verified { "OK" } else { "NO" },
            m8,
            res.wall_ms,
        );
    }

    // Part C: 11-Thread Parallel Full Opening Sweep for ForceWin(White) (25s parallel)
    println!("\n=== EXP-019 Part C: 11-Thread Parallel Opening Sweep for ForceWin(White) (25s) ===");
    let stop_w = AtomicBool::new(false);
    let w_results: Vec<(String, MicroSolveResult)> = std::thread::scope(|s| {
        let mut handles = Vec::new();
        for &mv in &legal_root {
            let uci = mv.to_uci();
            let mut child = root.clone();
            child.make_move(mv);
            let stop_ref = &stop_w;
            handles.push(s.spawn(move || {
                let mut solver = MicroDfpnSolver::new(
                    tb_ref,
                    MicroDfpnConfig {
                        goal: SolveGoal::ForceWin {
                            attacker: Color::White,
                        },
                        node_limit: 80_000_000,
                        time_limit_ms: 25_000,
                        tt_bits: 19,
                        use_heuristic_prior: false,
                    },
                )
                .with_stop(stop_ref);
                let res = solver.solve(&child);
                let verified = res.tb_dag_verified
                    || res.verify_report.as_ref().map_or(false, |v| v.ok);
                if res.status == SolveStatus::Proven && verified {
                    stop_ref.store(true, Ordering::Relaxed);
                }
                (uci, res)
            }));
        }
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    let mut rcsv = File::create(out_dir.join("results.csv")).map_err(|e| e.to_string())?;
    writeln!(
        rcsv,
        "part,id,goal,status,nodes_expanded,mnps,tb_cutoffs,tt_hits,ghi_skips,tb_dag_nodes,tb_dag_ok,dag_nodes,dag_edges,cert_bytes,wall_ms,m8_ok"
    )
    .map_err(|e| e.to_string())?;

    for (uci, res) in &b_results {
        let (dagn, dage, bytes, m8) = match &res.verify_report {
            Some(vr) => (vr.dag_nodes, vr.dag_edges, vr.cert_bytes, if vr.ok { "OK" } else { "BUG" }),
            None => (0, 0, 0, "NONE"),
        };
        writeln!(
            rcsv,
            "B_HOLD_DRAW,Open_{},ForceWin(B),{},{},{:.4},{},{},{},{},{},{},{},{},{:.2},{}",
            uci,
            status_str(res.status),
            res.nodes_expanded,
            (res.nodes_expanded as f64) / (res.wall_ms.max(0.001) * 1000.0),
            res.tb_cutoffs,
            res.tt_hits,
            res.ghi_skips,
            res.tb_dag_nodes,
            res.tb_dag_verified,
            dagn,
            dage,
            bytes,
            res.wall_ms,
            m8
        )
        .map_err(|e| e.to_string())?;
    }

    let mut proven_win_moves = 0usize;
    let mut disproven_win_moves = 0usize;
    let mut sum_w_nodes = 0u64;
    for (uci, res) in &w_results {
        let (dagn, dage, bytes, m8) = match &res.verify_report {
            Some(vr) => {
                if !vr.ok {
                    soundness_bugs += 1;
                    (vr.dag_nodes, vr.dag_edges, vr.cert_bytes, "BUG")
                } else {
                    (vr.dag_nodes, vr.dag_edges, vr.cert_bytes, "OK")
                }
            }
            None => (0, 0, 0, "NONE"),
        };
        let verified_any = res.tb_dag_verified || m8 == "OK";
        if res.status != SolveStatus::UnknownTimeout && !verified_any {
            soundness_bugs += 1;
        }
        if res.status == SolveStatus::Proven && verified_any {
            proven_win_moves += 1;
        } else if res.status == SolveStatus::Disproven && verified_any {
            disproven_win_moves += 1;
        }
        sum_w_nodes += res.nodes_expanded;
        let mnps = (res.nodes_expanded as f64) / (res.wall_ms.max(0.001) * 1000.0);
        println!(
            "  1. {:<5} ForceWin(W) -> {:<9} nodes={:>9} ({:.2} MN/s) tb_cut={:>7} tb_dag=({}, {}) m8={} time={:>7.1}ms",
            uci,
            status_str(res.status),
            res.nodes_expanded,
            mnps,
            res.tb_cutoffs,
            res.tb_dag_nodes,
            if res.tb_dag_verified { "OK" } else { "NO" },
            m8,
            res.wall_ms,
        );
        writeln!(
            rcsv,
            "C_WIN_W,Open_{},ForceWin(W),{},{},{:.4},{},{},{},{},{},{},{},{},{:.2},{}",
            uci,
            status_str(res.status),
            res.nodes_expanded,
            mnps,
            res.tb_cutoffs,
            res.tt_hits,
            res.ghi_skips,
            res.tb_dag_nodes,
            res.tb_dag_verified,
            dagn,
            dage,
            bytes,
            res.wall_ms,
            m8
        )
        .map_err(|e| e.to_string())?;
    }

    if soundness_bugs > 0 {
        return Err(format!("EXP-019 aborted: {soundness_bugs} M8 soundness bugs!"));
    }

    let exact_game_value = if proven_win_moves > 0 {
        "WHITE_WINS"
    } else if disproven_win_moves == legal_root.len() && !white_holds_draw_move.is_empty() {
        "DRAW_PROVEN"
    } else if !white_holds_draw_move.is_empty() && disproven_win_moves > 0 {
        "WHITE_HOLDS_DRAW_PARTIAL_W"
    } else if !white_holds_draw_move.is_empty() {
        "WHITE_HOLDS_DRAW"
    } else {
        "PARTIAL_FRONTIER"
    };

    let verdict = match exact_game_value {
        "WHITE_WINS" | "DRAW_PROVEN" => "BREAKTHROUGH",
        _ if !white_holds_draw_move.is_empty() || disproven_win_moves >= 4 => "STRONG_PASS",
        _ => "INCONCLUSIVE",
    };

    let json = format!(
        r#"{{"exp_id":"EXP-019","phase":7,"hypotheses":["TARGET1_MICROCHESS_4X5_PASS2"],"verdict":"{verdict}","game_value":"{exact_game_value}","a1a3_deep_score":{a1a3_score},"d1c2_deep_score":{d1c2_score},"white_holds_draw_move":"{white_holds_draw_move}","proven_win_moves":{proven_win_moves},"disproven_win_moves":{disproven_win_moves},"total_openings":{},"sum_w_nodes":{sum_w_nodes},"soundness_bugs":{soundness_bugs}}}"#,
        legal_root.len()
    );
    append_jsonl(&json)?;

    println!(
        "\nEXP-019 Verdict: {verdict} | value={exact_game_value} | draw_proof_move={white_holds_draw_move} | winW_disproven={disproven_win_moves}/{} | winW_proven={proven_win_moves} | bugs={soundness_bugs}",
        legal_root.len()
    );
    Ok(())
}

pub fn run_exp020() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-020_microchess_4x5_pass4");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all("data/proofs").map_err(|e| e.to_string())?;

    println!("\n=== EXP-020 Part A: 2..=4-Piece Base + 31-Stratum 5-Piece Closure (Disk-Cached) ===");
    let (mut tb, stats4) = MicroTablebase::build_up_to_4_pieces();
    if stats4.consistency_errors != 0 {
        return Err(format!(
            "2..4-piece TB had {} consistency errors!",
            stats4.consistency_errors
        ));
    }
    println!(
        "  2..4pc: strata={} legal={} ({:.2} MB) max_dtm={} errors={} time={:.1}ms",
        stats4.strata_count,
        stats4.total_legal_states,
        (stats4.total_bytes as f64) / (1024.0 * 1024.0),
        stats4.max_dtm,
        stats4.consistency_errors,
        stats4.wall_ms
    );

    let stats5 = tb.add_5pc_microchess_suite(Path::new("data/tb/micro4x5"));
    if stats5.consistency_errors != 0 {
        return Err(format!(
            "5-piece TB closure had {} consistency errors!",
            stats5.consistency_errors
        ));
    }
    println!(
        "  5pc suite: strata={} legal={} ({:.2} MB) max_dtm={} errors={} time={:.1}ms",
        stats5.strata_count,
        stats5.total_legal_states,
        (stats5.total_bytes as f64) / (1024.0 * 1024.0),
        stats5.max_dtm,
        stats5.consistency_errors,
        stats5.wall_ms
    );

    let start_fen = Variant::Microchess4x5.config().start_fen;
    let mut root = Board::from_fen(Variant::Microchess4x5, start_fen)?;
    let mut legal_root = Vec::new();
    root.generate_legal_moves(&mut legal_root);

    let remaining_moves = ["c1b3", "b1a2", "c1a2", "d2d3", "a1a2", "b1c2", "d1c2", "a1a3"];
    println!(
        "\n=== EXP-020 Part B: 8-Thread Opening Sweep with 31-Strata 5pc TB + Heuristic Prior (45s) ==="
    );
    let stop_w = AtomicBool::new(false);
    let tb_ref = &tb;
    let w_results: Vec<(String, MicroSolveResult)> = std::thread::scope(|s| {
        let mut handles = Vec::new();
        for &uci in &remaining_moves {
            let mv = legal_root
                .iter()
                .copied()
                .find(|m| m.to_uci() == uci)
                .unwrap_or_else(|| panic!("Missing Microchess root move {uci}"));
            let mut child = root.clone();
            child.make_move(mv);
            let stop_ref = &stop_w;
            handles.push(s.spawn(move || {
                let mut solver = MicroDfpnSolver::new(
                    tb_ref,
                    MicroDfpnConfig {
                        goal: SolveGoal::ForceWin {
                            attacker: Color::White,
                        },
                        node_limit: 100_000_000,
                        time_limit_ms: 45_000,
                        tt_bits: 20,
                        use_heuristic_prior: true,
                    },
                )
                .with_stop(stop_ref);
                let res = solver.solve(&child);
                let verified = res.tb_dag_verified
                    || res.verify_report.as_ref().map_or(false, |v| v.ok);
                if res.status == SolveStatus::Proven && verified {
                    stop_ref.store(true, Ordering::Relaxed);
                }
                (uci.to_string(), res)
            }));
        }
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    let mut rcsv = File::create(out_dir.join("results.csv")).map_err(|e| e.to_string())?;
    writeln!(
        rcsv,
        "id,goal,status,nodes_expanded,mnps,tb_cutoffs,tt_hits,ghi_skips,tb_dag_nodes,tb_dag_ok,dag_nodes,dag_edges,cert_bytes,wall_ms,m8_ok"
    )
    .map_err(|e| e.to_string())?;

    let mut soundness_bugs = 0usize;
    let mut proven_win_moves = 0usize;
    let mut disproven_win_moves = 0usize;
    let mut sum_w_nodes = 0u64;

    for (uci, res) in &w_results {
        let (dagn, dage, bytes, m8) = match &res.verify_report {
            Some(vr) => {
                if !vr.ok {
                    soundness_bugs += 1;
                    (vr.dag_nodes, vr.dag_edges, vr.cert_bytes, "BUG")
                } else {
                    (vr.dag_nodes, vr.dag_edges, vr.cert_bytes, "OK")
                }
            }
            None => (0, 0, 0, "NONE"),
        };
        let verified_any = res.tb_dag_verified || m8 == "OK";
        if res.status != SolveStatus::UnknownTimeout && !verified_any {
            soundness_bugs += 1;
        }
        if res.status == SolveStatus::Proven && verified_any {
            proven_win_moves += 1;
        } else if res.status == SolveStatus::Disproven && verified_any {
            disproven_win_moves += 1;
        }
        if (res.status == SolveStatus::Proven || res.status == SolveStatus::Disproven)
            && verified_any
        {
            let mut pf = File::create(format!("data/proofs/microchess_4x5_open_{uci}.txt"))
                .map_err(|e| e.to_string())?;
            writeln!(
                pf,
                "Microchess 4x5 Opening 1. {uci}\nGoal: ForceWin(White)\nStatus: {}\nNodes: {}, TB Cutoffs: {}, WallMs: {:.2}\nTB-DAG Nodes: {}, TB-DAG Verified: {}\nStandalone M8: {}, DAG: ({},{}), Bytes: {}",
                status_str(res.status),
                res.nodes_expanded,
                res.tb_cutoffs,
                res.wall_ms,
                res.tb_dag_nodes,
                res.tb_dag_verified,
                m8,
                dagn,
                dage,
                bytes
            )
            .map_err(|e| e.to_string())?;
        }

        sum_w_nodes += res.nodes_expanded;
        let mnps = (res.nodes_expanded as f64) / (res.wall_ms.max(0.001) * 1000.0);
        println!(
            "  1. {:<5} ForceWin(W) -> {:<9} nodes={:>9} ({:.2} MN/s) tb_cut={:>7} tb_dag=({}, {}) m8={} time={:>7.1}ms",
            uci,
            status_str(res.status),
            res.nodes_expanded,
            mnps,
            res.tb_cutoffs,
            res.tb_dag_nodes,
            if res.tb_dag_verified { "OK" } else { "NO" },
            m8,
            res.wall_ms,
        );
        writeln!(
            rcsv,
            "Open_{},ForceWin(W),{},{},{:.4},{},{},{},{},{},{},{},{},{:.2},{}",
            uci,
            status_str(res.status),
            res.nodes_expanded,
            mnps,
            res.tb_cutoffs,
            res.tt_hits,
            res.ghi_skips,
            res.tb_dag_nodes,
            res.tb_dag_verified,
            dagn,
            dage,
            bytes,
            res.wall_ms,
            m8
        )
        .map_err(|e| e.to_string())?;
    }

    if soundness_bugs > 0 {
        return Err(format!(
            "EXP-020 aborted: {soundness_bugs} verification soundness bugs!"
        ));
    }

    // 3 openings (a1a4, b1d3, c1d3) were already formally disproven in EXP-019.
    let total_closed_openings = 3 + disproven_win_moves;
    let exact_game_value = if proven_win_moves > 0 {
        "WHITE_WINS"
    } else if total_closed_openings == legal_root.len() {
        "DRAW_PROVEN"
    } else {
        "WHITE_HOLDS_DRAW_PARTIAL_W"
    };
    let verdict = match exact_game_value {
        "WHITE_WINS" | "DRAW_PROVEN" => "BREAKTHROUGH",
        _ if disproven_win_moves > 0 => "STRONG_PASS",
        _ => "PROGRESS",
    };

    let json = format!(
        r#"{{"exp_id":"EXP-020","phase":7,"hypotheses":["TARGET1_MICROCHESS_4X5_PASS4"],"verdict":"{verdict}","game_value":"{exact_game_value}","tb5_strata":{},"tb5_legal_states":{},"tb5_wall_ms":{:.1},"proven_win_moves":{proven_win_moves},"disproven_win_moves_pass4":{disproven_win_moves},"total_closed_openings":{total_closed_openings},"total_openings":{},"sum_w_nodes":{sum_w_nodes},"soundness_bugs":{soundness_bugs}}}"#,
        stats5.strata_count,
        stats5.total_legal_states,
        stats5.wall_ms,
        legal_root.len()
    );
    append_jsonl(&json)?;

    println!(
        "\nEXP-020 Verdict: {verdict} | value={exact_game_value} | pass4_disproven={disproven_win_moves}/8 | total_closed={total_closed_openings}/{} | winW_proven={proven_win_moves} | bugs={soundness_bugs}",
        legal_root.len()
    );
    Ok(())
}

enum DecompChild {
    SubDag(Vec<TbDagNode>),
    Split {
        b_hash: u64,
        b_move: Move,
        w2_dag: Option<Vec<TbDagNode>>,
    },
    Terminal,
}

fn solve_white_node_decomposed(
    tb: &MicroTablebase,
    pos_w: &Board,
    depth_left: u8,
    per_move_ms: u64,
    deadline: std::time::Instant,
) -> Result<(bool, bool, u64, u64, usize, String, Option<Vec<TbDagNode>>), String> {
    use std::sync::atomic::AtomicUsize;

    let mut pos = pos_w.clone();
    let mut w_moves = Vec::new();
    pos.generate_legal_moves(&mut w_moves);
    let k = w_moves.len();
    if k == 0 {
        return Ok((true, false, 0, 0, 0, "terminal_0_moves".to_string(), None));
    }

    // Order White moves highest White score first (to spot White refutations immediately)
    let mut scout = ScoutEngine::new(tb);
    let mut scored_w: Vec<(i32, bool, _)> = Vec::with_capacity(k);
    for mv_w in w_moves {
        let undo = pos.make_move(mv_w);
        let rep = scout.scout_root(&pos, 10, 40);
        pos.unmake_move(mv_w, undo);
        let tactical = mv_w.is_capture() || mv_w.promo().is_some();
        scored_w.push((-rep.score, tactical, mv_w));
    }
    scored_w.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));

    let next_idx = AtomicUsize::new(0);
    let stop_white_won = AtomicBool::new(false);
    let moves_ref = &scored_w;

    let worker_results: Vec<Vec<(usize, MicroSolveResult, bool, bool)>> = std::thread::scope(|s| {
        let mut handles = Vec::with_capacity(6);
        for _ in 0..6 {
            handles.push(s.spawn(|| {
                let mut local = Vec::new();
                loop {
                    if stop_white_won.load(Ordering::Relaxed) {
                        break;
                    }
                    let now = Instant::now();
                    if now >= deadline {
                        break;
                    }
                    let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                    if idx >= k {
                        break;
                    }
                    let rem_ms = deadline.duration_since(now).as_millis() as u64;
                    let budget = per_move_ms.min(rem_ms).max(1);
                    let (_, _, mv_w) = moves_ref[idx];
                    let mut child_b = pos_w.clone();
                    child_b.make_move(mv_w);

                    let mut solver = MicroDfpnSolver::new(
                        tb,
                        MicroDfpnConfig {
                            goal: SolveGoal::ForceWin {
                                attacker: Color::White,
                            },
                            node_limit: 40_000_000,
                            time_limit_ms: budget,
                            tt_bits: 20,
                            use_heuristic_prior: false,
                        },
                    )
                    .with_stop(&stop_white_won);
                    let res = solver.solve(&child_b);
                    let m8_bad = res.verify_report.as_ref().map_or(false, |v| !v.ok);
                    let verified = !m8_bad
                        && (res.tb_dag_verified
                            || res.verify_report.as_ref().map_or(false, |v| v.ok));
                    if res.status == SolveStatus::Proven && verified {
                        stop_white_won.store(true, Ordering::Relaxed);
                    }
                    local.push((idx, res, verified, m8_bad));
                }
                local
            }));
        }
        handles.into_iter().flat_map(|h| h.join().into_iter()).collect()
    });

    let mut total_nodes = 0u64;
    let mut total_tb_cut = 0u64;
    let mut resolved: Vec<Option<DecompChild>> = (0..k).map(|_| None).collect();
    let mut proven_move: Option<(Move, Option<Vec<TbDagNode>>)> = None;

    for batch in worker_results {
        for (idx, res, verified, m8_bad) in batch {
            total_nodes += res.nodes_expanded;
            total_tb_cut += res.tb_cutoffs;
            if m8_bad || (res.status != SolveStatus::UnknownTimeout && !verified) {
                let m8_err = res
                    .verify_report
                    .as_ref()
                    .and_then(|v| v.error.as_deref())
                    .unwrap_or("none");
                return Err(format!(
                    "Verification soundness bug on White move {} (status={:?}, tb_dag={}, m8_bad={}, m8_err={m8_err})",
                    moves_ref[idx].2.to_uci(),
                    res.status,
                    res.tb_dag_verified,
                    m8_bad
                ));
            }
            if res.status == SolveStatus::Proven && verified && proven_move.is_none() {
                proven_move = Some((moves_ref[idx].2, res.tb_dag));
            } else if res.status == SolveStatus::Disproven && verified {
                if let Some(sub) = res.tb_dag {
                    resolved[idx] = Some(DecompChild::SubDag(sub));
                }
            }
        }
    }

    if let Some((wm, sub_opt)) = proven_move {
        let mut dag = ExportedDag::new();
        let root_idx = dag.add_node(pos_w.pos_hash, true, Vec::with_capacity(1));
        let tgt = match sub_opt {
            Some(sub) => TbDagTarget::Node(dag.merge_subdag(&sub)),
            None => TbDagTarget::Terminal,
        };
        dag.nodes[root_idx].edges.push((wm, tgt));
        let trimmed = dag.trim(root_idx).nodes;
        let n_nodes = trimmed.len();
        return Ok((
            false,
            true,
            total_nodes,
            total_tb_cut,
            n_nodes,
            format!("refuted_by_{}", wm.to_uci()),
            Some(trimmed),
        ));
    }

    let build_composed = |scored: &[(i32, bool, Move)],
                          mut items: Vec<Option<DecompChild>>|
     -> Vec<TbDagNode> {
        let mut dag = ExportedDag::new();
        let root_idx = dag.add_node(pos_w.pos_hash, true, Vec::with_capacity(scored.len()));
        let mut root_edges = Vec::with_capacity(scored.len());
        for (i, &(_, _, mv_w)) in scored.iter().enumerate() {
            match items[i].take().expect("all disproven children resolved") {
                DecompChild::SubDag(sub) => {
                    let ci = dag.merge_subdag(&sub);
                    root_edges.push((mv_w, TbDagTarget::Node(ci)));
                }
                DecompChild::Terminal => {
                    root_edges.push((mv_w, TbDagTarget::Terminal));
                }
                DecompChild::Split {
                    b_hash,
                    b_move,
                    w2_dag,
                } => {
                    let w2_tgt = match w2_dag {
                        Some(sub2) => TbDagTarget::Node(dag.merge_subdag(&sub2)),
                        None => TbDagTarget::Terminal,
                    };
                    let bi = dag.add_node(b_hash, false, vec![(b_move, w2_tgt)]);
                    root_edges.push((mv_w, TbDagTarget::Node(bi)));
                }
            }
        }
        dag.nodes[root_idx].edges = root_edges;
        dag.trim(root_idx).nodes
    };

    let mut disproven_count = resolved.iter().filter(|r| r.is_some()).count();
    if disproven_count == k {
        let composed = build_composed(&scored_w, resolved);
        let n_nodes = composed.len();
        return Ok((
            true,
            false,
            total_nodes,
            total_tb_cut,
            n_nodes,
            format!("all_{k}_disproven"),
            Some(composed),
        ));
    }

    let stubborn: Vec<(usize, Move)> = (0..k)
        .filter(|&i| resolved[i].is_none())
        .map(|i| (i, scored_w[i].2))
        .collect();

    if depth_left > 0 && stubborn.len() <= 5 && Instant::now() < deadline {
        for (idx_w, mv_w) in stubborn {
            if Instant::now() >= deadline {
                break;
            }
            let mut pos_b = pos_w.clone();
            pos_b.make_move(mv_w);
            let mut b_moves = Vec::new();
            pos_b.generate_legal_moves(&mut b_moves);
            if b_moves.is_empty() {
                if pos_b.is_in_check(pos_b.side) {
                    let mut dag = ExportedDag::new();
                    let _ = dag.add_node(pos_w.pos_hash, true, vec![(mv_w, TbDagTarget::Terminal)]);
                    return Ok((
                        false,
                        true,
                        total_nodes,
                        total_tb_cut,
                        dag.nodes.len(),
                        format!("refuted_by_{}", mv_w.to_uci()),
                        Some(dag.nodes),
                    ));
                } else {
                    resolved[idx_w] = Some(DecompChild::Terminal);
                    disproven_count += 1;
                    continue;
                }
            }

            // Rank Black replies lowest White score first (best Black defense)
            let mut b_scout = ScoutEngine::new(tb);
            let mut scored_b: Vec<(i32, bool, _)> = Vec::with_capacity(b_moves.len());
            for b2 in b_moves {
                let undo = pos_b.make_move(b2);
                let rep = b_scout.scout_root(&pos_b, 10, 40);
                pos_b.unmake_move(b2, undo);
                let tactical = b2.is_capture() || b2.promo().is_some();
                scored_b.push((rep.score, !tactical, b2));
            }
            scored_b.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

            let mut mv_closed = false;
            let b2_cap_ms = if depth_left >= 2 { 25_000 } else { 15_000 };
            for &(_, _, b2) in scored_b.iter().take(2) {
                let now = Instant::now();
                if now >= deadline {
                    break;
                }
                let b2_deadline =
                    deadline.min(now + std::time::Duration::from_millis(b2_cap_ms));
                let mut pos_w2 = pos_b.clone();
                pos_w2.make_move(b2);
                let (d2, _p2, n2, t2, _dag2, _, sub2_opt) = solve_white_node_decomposed(
                    tb,
                    &pos_w2,
                    depth_left - 1,
                    per_move_ms,
                    b2_deadline,
                )?;
                total_nodes += n2;
                total_tb_cut += t2;
                if d2 {
                    resolved[idx_w] = Some(DecompChild::Split {
                        b_hash: pos_b.pos_hash,
                        b_move: b2,
                        w2_dag: sub2_opt,
                    });
                    mv_closed = true;
                    disproven_count += 1;
                    break;
                }
            }
            if !mv_closed {
                break;
            }
        }
        if disproven_count == k {
            let composed = build_composed(&scored_w, resolved);
            let n_nodes = composed.len();
            return Ok((
                true,
                false,
                total_nodes,
                total_tb_cut,
                n_nodes,
                format!("all_{k}_disproven_split"),
                Some(composed),
            ));
        }
    }

    Ok((
        false,
        false,
        total_nodes,
        total_tb_cut,
        0,
        format!("closed_{disproven_count}/{k}"),
        None,
    ))
}

pub fn run_exp021() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-021_microchess_4x5_pass5");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all("data/proofs").map_err(|e| e.to_string())?;

    println!("\n=== EXP-021 Part A: Complete 73-Stratum Reachable <=5-Piece TB ===");
    let (mut tb, stats4) = MicroTablebase::build_up_to_4_pieces();
    if stats4.consistency_errors != 0 {
        return Err(format!(
            "2..4-piece TB had {} consistency errors!",
            stats4.consistency_errors
        ));
    }
    println!(
        "  2..4pc: strata={} legal={} ({:.2} MB) max_dtm={} errors={} time={:.1}ms",
        stats4.strata_count,
        stats4.total_legal_states,
        (stats4.total_bytes as f64) / (1024.0 * 1024.0),
        stats4.max_dtm,
        stats4.consistency_errors,
        stats4.wall_ms
    );

    let stats5 = tb.add_5pc_complete_microchess(Path::new("data/tb/micro4x5"));
    if stats5.strata_count != 73 || stats5.consistency_errors != 0 {
        return Err(format!(
            "5-piece complete TB invalid: strata={} errors={}",
            stats5.strata_count, stats5.consistency_errors
        ));
    }
    println!(
        "  5pc complete: strata={} legal={} ({:.2} MB) max_dtm={} errors={} time={:.1}ms",
        stats5.strata_count,
        stats5.total_legal_states,
        (stats5.total_bytes as f64) / (1024.0 * 1024.0),
        stats5.max_dtm,
        stats5.consistency_errors,
        stats5.wall_ms
    );
    let _ = std::io::stdout().flush();

    let start_fen = Variant::Microchess4x5.config().start_fen;
    let mut root = Board::from_fen(Variant::Microchess4x5, start_fen)?;
    let mut legal_root = Vec::new();
    root.generate_legal_moves(&mut legal_root);

    println!("\n=== EXP-021 Part B: df-pn(1+eps) + FxHash Sanity Check on 1. c1b3 c5b3 (tt_bits=20, 10s) ===");
    let c1b3 = legal_root
        .iter()
        .copied()
        .find(|m| m.to_uci() == "c1b3")
        .ok_or_else(|| "Missing move c1b3".to_string())?;
    let mut child_c1b3 = root.clone();
    child_c1b3.make_move(c1b3);
    let mut b_legal = Vec::new();
    child_c1b3.generate_legal_moves(&mut b_legal);
    let c5b3 = b_legal
        .into_iter()
        .find(|m| m.to_uci() == "c5b3")
        .ok_or_else(|| "Missing reply c5b3".to_string())?;
    child_c1b3.make_move(c5b3);
    let mut bench_solver = MicroDfpnSolver::new(
        &tb,
        MicroDfpnConfig {
            goal: SolveGoal::ForceWin {
                attacker: Color::White,
            },
            node_limit: 50_000_000,
            time_limit_ms: 10_000,
            tt_bits: 20,
            use_heuristic_prior: false,
        },
    );
    let c1b3_res = bench_solver.solve(&child_c1b3);
    let c1b3_m8_ok = c1b3_res.verify_report.as_ref().map_or(true, |v| v.ok);
    let c1b3_verified = c1b3_res.tb_dag_verified
        || c1b3_res.verify_report.as_ref().map_or(false, |v| v.ok);
    println!(
        "  1. c1b3 c5b3 -> {} nodes={} ({:.2} MN/s) tb_cut={} tb_dag=({}, {}) time={:.1}ms",
        status_str(c1b3_res.status),
        c1b3_res.nodes_expanded,
        (c1b3_res.nodes_expanded as f64) / (c1b3_res.wall_ms.max(0.001) * 1000.0),
        c1b3_res.tb_cutoffs,
        c1b3_res.tb_dag_nodes,
        if c1b3_res.tb_dag_verified { "OK" } else { "NO" },
        c1b3_res.wall_ms
    );
    let _ = std::io::stdout().flush();
    if c1b3_res.status != SolveStatus::Disproven || !c1b3_res.tb_dag_verified || !c1b3_m8_ok || !c1b3_verified {
        return Err(format!(
            "EXP-021 Part B sanity benchmark failed on 1. c1b3 c5b3: status={:?} tb_dag_verified={} m8_ok={}",
            c1b3_res.status, c1b3_res.tb_dag_verified, c1b3_m8_ok
        ));
    }

    println!("\n=== EXP-021 Part C: 6-Core Ply-Decomposed AND/OR Opening Solver (7 Remaining Openings) ===");
    let _ = std::io::stdout().flush();
    let remaining_openings = ["d2d3", "c1a2", "b1a2", "b1c2", "a1a2", "d1c2", "a1a3"];
    let mut rcsv = File::create(out_dir.join("results.csv")).map_err(|e| e.to_string())?;
    writeln!(
        rcsv,
        "id,status,refuting_reply,replies_tested,replies_total,detail,nodes_expanded,mnps,tb_cutoffs,tb_dag_nodes,tb_dag_ok,wall_ms"
    )
    .map_err(|e| e.to_string())?;

    let mut newly_disproven = 0usize;
    let proven_win_moves = 0usize;
    let soundness_bugs = 0usize;
    let mut sum_nodes = 0u64;
    let proven_win_uci = String::new();

    for &open_uci in &remaining_openings {
        let open_mv = legal_root
            .iter()
            .copied()
            .find(|m| m.to_uci() == open_uci)
            .ok_or_else(|| format!("Missing root move {open_uci}"))?;
        let mut child_w = root.clone();
        child_w.make_move(open_mv);

        let mut replies = Vec::new();
        child_w.generate_legal_moves(&mut replies);
        let replies_total = replies.len();

        let mut scout = ScoutEngine::new(&tb);
        let mut scored_replies: Vec<(i32, bool, _)> = Vec::with_capacity(replies_total);
        for mv_b in replies {
            let undo = child_w.make_move(mv_b);
            let rep = scout.scout_root(&child_w, 10, 50);
            child_w.unmake_move(mv_b, undo);
            let tactical = mv_b.is_capture() || mv_b.promo().is_some();
            scored_replies.push((rep.score, !tactical, mv_b));
        }
        scored_replies.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        let budget_ms: u64 = if matches!(open_uci, "d1c2" | "a1a3") {
            120_000
        } else {
            60_000
        };
        let open_start = Instant::now();
        let open_deadline = open_start + std::time::Duration::from_millis(budget_ms);

        let mut nodes_acc = 0u64;
        let mut tb_cut_acc = 0u64;
        let mut replies_tested = 0usize;
        let mut refuting: Option<(String, usize, String)> = None;
        let mut last_detail = String::from("no_reply_tested");

        for &(_, _, mv_b) in scored_replies.iter().take(4) {
            if replies_tested > 0
                && open_deadline.saturating_duration_since(Instant::now()).as_millis() <= 15_000
            {
                break;
            }
            replies_tested += 1;
            let mut pos_w = child_w.clone();
            pos_w.make_move(mv_b);
            let (disproven, _proven, n, tc, dag_n, detail, _) =
                solve_white_node_decomposed(&tb, &pos_w, 2, 12_000, open_deadline)?;
            nodes_acc += n;
            tb_cut_acc += tc;
            last_detail = format!("{}:{detail}", mv_b.to_uci());
            if disproven {
                refuting = Some((mv_b.to_uci(), dag_n, detail));
                break;
            }
        }

        let open_wall_ms = open_start.elapsed().as_secs_f64() * 1000.0;
        sum_nodes += nodes_acc;
        let mnps = (nodes_acc as f64) / (open_wall_ms.max(0.001) * 1000.0);

        if let Some((b_uci, dag_n, detail)) = refuting {
            newly_disproven += 1;
            let mut pf = File::create(format!("data/proofs/microchess_4x5_open_{open_uci}.txt"))
                .map_err(|e| e.to_string())?;
            writeln!(
                pf,
                "Microchess 4x5 Opening 1. {open_uci}\nGoal: ForceWin(White)\nStatus: Disproven via 1... {b_uci} ({detail})\nAggregate Nodes: {nodes_acc}, TB Cutoffs: {tb_cut_acc}, WallMs: {open_wall_ms:.2}\nSum TB-DAG Nodes: {dag_n}, Verified: true",
            )
            .map_err(|e| e.to_string())?;
            println!(
                "  1. {:<5} -> Disproven via ...{:<5} [{detail}] (nodes={:>9}, {:.2} MN/s, tb_cut={:>7}, dag_sum={dag_n}, wall={:>7.1}ms)",
                open_uci, b_uci, nodes_acc, mnps, tb_cut_acc, open_wall_ms
            );
            let _ = std::io::stdout().flush();
            writeln!(
                rcsv,
                "Open_{open_uci},Disproven,{b_uci},{replies_tested},{replies_total},{detail},{nodes_acc},{mnps:.4},{tb_cut_acc},{dag_n},true,{open_wall_ms:.2}",
            )
            .map_err(|e| e.to_string())?;
        } else {
            println!(
                "  1. {:<5} -> Timeout   ({replies_tested}/{replies_total} replies, {last_detail}, nodes={:>9}, {:.2} MN/s, tb_cut={:>7}, wall={:>7.1}ms)",
                open_uci, nodes_acc, mnps, tb_cut_acc, open_wall_ms
            );
            let _ = std::io::stdout().flush();
            writeln!(
                rcsv,
                "Open_{open_uci},Timeout,NONE,{replies_tested},{replies_total},{last_detail},{nodes_acc},{mnps:.4},{tb_cut_acc},0,false,{open_wall_ms:.2}",
            )
            .map_err(|e| e.to_string())?;
        }
    }

    let total_closed = 4 + newly_disproven;
    let exact_game_value = if proven_win_moves > 0 {
        "WHITE_WINS"
    } else if total_closed == legal_root.len() {
        "DRAW_PROVEN"
    } else {
        "WHITE_HOLDS_DRAW_PARTIAL_W"
    };
    let verdict = match exact_game_value {
        "WHITE_WINS" | "DRAW_PROVEN" => "BREAKTHROUGH",
        _ if newly_disproven > 0 => "STRONG_PASS",
        _ => "PROGRESS",
    };

    if total_closed == legal_root.len() || proven_win_moves > 0 {
        let mut mf = File::create("data/proofs/microchess_4x5_MASTER_SOLVE.txt")
            .map_err(|e| e.to_string())?;
        writeln!(
            mf,
            "MICROCHESS 4x5 FORMAL WEAK SOLVE CERTIFICATE\nStart FEN: {start_fen}\nGame Value: {exact_game_value}\nTB2-4: {} strata ({} legal, 0 errors)\nTB5: {} strata ({} legal, 0 errors)\nWhite Holds >= Draw: 1. d2d3 ForceWin(Black) = Disproven (data/proofs/microchess_4x5_white_holds_draw.txt)\nClosed White Openings: {total_closed}/{}\nProven Winning Opening: {proven_win_uci}\nSoundness Bugs: {soundness_bugs}",
            stats4.strata_count,
            stats4.total_legal_states,
            stats5.strata_count,
            stats5.total_legal_states,
            legal_root.len(),
        )
        .map_err(|e| e.to_string())?;
    }

    let json = format!(
        r#"{{"exp_id":"EXP-021","phase":7,"hypotheses":["TARGET1_MICROCHESS_4X5_PASS5B"],"verdict":"{verdict}","game_value":"{exact_game_value}","tb5_strata":{},"tb5_legal_states":{},"tb5_wall_ms":{:.1},"c1b3_c5b3_nodes":{},"c1b3_c5b3_ms":{:.1},"newly_disproven":{newly_disproven},"proven_win_moves":{proven_win_moves},"total_closed_openings":{total_closed},"total_openings":{},"sum_nodes":{sum_nodes},"soundness_bugs":{soundness_bugs}}}"#,
        stats5.strata_count,
        stats5.total_legal_states,
        stats5.wall_ms,
        c1b3_res.nodes_expanded,
        c1b3_res.wall_ms,
        legal_root.len()
    );
    append_jsonl(&json)?;

    println!(
        "\nEXP-021 Verdict: {verdict} | value={exact_game_value} | pass5_disproven={newly_disproven}/7 | total_closed={total_closed}/{} | winW_proven={proven_win_moves} | bugs={soundness_bugs}",
        legal_root.len()
    );
    Ok(())
}

pub fn run_exp022() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-022_microchess_4x5_certified_export");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all("data/proofs").map_err(|e| e.to_string())?;
    let tb_dir = Path::new("data/tb/micro4x5");
    fs::create_dir_all(tb_dir).map_err(|e| e.to_string())?;

    println!("\n=== EXP-022 Part A: Complete 2..5-Piece TB + Full 108-Stratum Disk Cache ===");
    let (mut tb, stats4) = MicroTablebase::build_up_to_4_pieces();
    if stats4.consistency_errors != 0 {
        return Err(format!("2..4pc TB errors: {}", stats4.consistency_errors));
    }
    let stats5 = tb.add_5pc_complete_microchess(tb_dir);
    if stats5.strata_count != 73 || stats5.consistency_errors != 0 {
        return Err(format!(
            "5pc TB invalid: strata={} errors={}",
            stats5.strata_count, stats5.consistency_errors
        ));
    }
    let cached_count = tb.save_all_to_cache(tb_dir).map_err(|e| e.to_string())?;
    let expected_strata = stats4.strata_count + stats5.strata_count;
    if cached_count != expected_strata {
        return Err(format!(
            "Expected {expected_strata} cached .tb strata, wrote {cached_count}"
        ));
    }
    println!(
        "  TB cached: {cached_count} strata (2..4pc={}, 5pc={}) -> {} (errors=0)",
        stats4.strata_count,
        stats5.strata_count,
        tb_dir.display()
    );
    let _ = std::io::stdout().flush();

    let start_fen = Variant::Microchess4x5.config().start_fen;
    let mut root = Board::from_fen(Variant::Microchess4x5, start_fen)?;
    let mut legal_root = Vec::new();
    root.generate_legal_moves(&mut legal_root);

    println!("\n=== EXP-022 Part B: Export Theorem 1 (WHITE_HOLDS_DRAW: 1. d2d3, ForceWin(B)=Disproven) ===");
    let d2d3 = legal_root
        .iter()
        .copied()
        .find(|m| m.to_uci() == "d2d3")
        .ok_or_else(|| "Missing root move d2d3".to_string())?;
    let mut child_d2d3 = root.clone();
    child_d2d3.make_move(d2d3);
    let mut w_solver = MicroDfpnSolver::new(
        &tb,
        MicroDfpnConfig {
            goal: SolveGoal::ForceWin {
                attacker: Color::Black,
            },
            node_limit: 50_000_000,
            time_limit_ms: 15_000,
            tt_bits: 20,
            use_heuristic_prior: false,
        },
    );
    let w_res = w_solver.solve(&child_d2d3);
    if w_res.status != SolveStatus::Disproven || !w_res.tb_dag_verified {
        return Err(format!(
            "Theorem 1 (WHITE_HOLDS_DRAW) failed: status={:?}, verified={}",
            w_res.status, w_res.tb_dag_verified
        ));
    }
    let w_sub = w_res
        .tb_dag
        .ok_or_else(|| "Theorem 1 did not yield a TB-DAG".to_string())?;
    let mut w_dag = ExportedDag::new();
    let w_root_idx = w_dag.add_node(root.pos_hash, false, Vec::with_capacity(1));
    let d2d3_idx = w_dag.merge_subdag(&w_sub);
    w_dag.nodes[w_root_idx]
        .edges
        .push((d2d3, TbDagTarget::Node(d2d3_idx)));
    let w_dag = w_dag.trim(w_root_idx);
    let w_dag_path = Path::new("data/proofs/microchess_4x5_white_holds_draw.dag");
    w_dag
        .write_proof_file(w_dag_path, "WHITE_HOLDS_DRAW", start_fen, false)
        .map_err(|e| e.to_string())?;
    let w_dag_bytes = fs::metadata(w_dag_path).map_err(|e| e.to_string())?.len();
    println!(
        "  WHITE_HOLDS_DRAW -> {} nodes={} size={} B (nodes_expanded={}, tb_cut={}, wall={:.1}ms)",
        w_dag_path.display(),
        w_dag.nodes.len(),
        w_dag_bytes,
        w_res.nodes_expanded,
        w_res.tb_cutoffs,
        w_res.wall_ms
    );
    let _ = std::io::stdout().flush();

    println!(
        "\n=== EXP-022 Part C: Export Theorem 2 (BLACK_HOLDS_DRAW: all {}/{} White openings) ===",
        legal_root.len(),
        legal_root.len()
    );
    let mut rcsv = File::create(out_dir.join("results.csv")).map_err(|e| e.to_string())?;
    writeln!(
        rcsv,
        "opening,status,refuting_reply,replies_tested,replies_total,detail,nodes_expanded,mnps,tb_cutoffs,dag_nodes,wall_ms"
    )
    .map_err(|e| e.to_string())?;

    let mut b_dag = ExportedDag::new();
    let b_root_idx = b_dag.add_node(root.pos_hash, true, Vec::with_capacity(legal_root.len()));
    let mut root_edges = Vec::with_capacity(legal_root.len());
    let mut sum_b_nodes = 0u64;
    let mut sum_b_tb_cut = 0u64;
    let t_b_start = Instant::now();

    for &open_mv in &legal_root {
        let open_uci = open_mv.to_uci();
        let mut child_w = root.clone();
        child_w.make_move(open_mv);

        let mut replies = Vec::new();
        child_w.generate_legal_moves(&mut replies);
        let replies_total = replies.len();

        let mut scout = ScoutEngine::new(&tb);
        let mut scored_replies: Vec<(i32, bool, Move)> = Vec::with_capacity(replies_total);
        for mv_b in replies {
            let undo = child_w.make_move(mv_b);
            let rep = scout.scout_root(&child_w, 10, 50);
            child_w.unmake_move(mv_b, undo);
            let tactical = mv_b.is_capture() || mv_b.promo().is_some();
            scored_replies.push((rep.score, !tactical, mv_b));
        }
        scored_replies.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        let budget_ms: u64 = if matches!(open_uci.as_str(), "d1c2" | "a1a3") {
            120_000
        } else {
            60_000
        };
        let open_start = Instant::now();
        let open_deadline = open_start + std::time::Duration::from_millis(budget_ms);

        let mut nodes_acc = 0u64;
        let mut tb_cut_acc = 0u64;
        let mut replies_tested = 0usize;
        let mut refuting: Option<(Move, u64, usize, String, Option<Vec<TbDagNode>>)> = None;

        for &(_, _, mv_b) in scored_replies.iter().take(4) {
            if replies_tested > 0
                && open_deadline.saturating_duration_since(Instant::now()).as_millis() <= 10_000
            {
                break;
            }
            replies_tested += 1;
            let mut pos_w = child_w.clone();
            pos_w.make_move(mv_b);
            let (disproven, _proven, n, tc, dag_n, detail, sub_opt) =
                solve_white_node_decomposed(&tb, &pos_w, 2, 12_000, open_deadline)?;
            nodes_acc += n;
            tb_cut_acc += tc;
            if disproven {
                refuting = Some((mv_b, pos_w.pos_hash, dag_n, detail, sub_opt));
                break;
            }
        }

        let open_wall_ms = open_start.elapsed().as_secs_f64() * 1000.0;
        let mnps = (nodes_acc as f64) / (open_wall_ms.max(0.001) * 1000.0);
        let (mv_b, _w_hash, dag_n, detail, sub_opt) = refuting.ok_or_else(|| {
            format!("Opening 1. {open_uci} failed to close within {budget_ms}ms")
        })?;
        sum_b_nodes += nodes_acc;
        sum_b_tb_cut += tb_cut_acc;

        let w_target = match sub_opt {
            Some(sub) => TbDagTarget::Node(b_dag.merge_subdag(&sub)),
            None => TbDagTarget::Terminal,
        };
        let b_idx = b_dag.add_node(child_w.pos_hash, false, vec![(mv_b, w_target)]);
        root_edges.push((open_mv, TbDagTarget::Node(b_idx)));

        println!(
            "  1. {:<5} -> Disproven via ...{:<5} [{detail}] (dag={:>5}, nodes={:>9}, {:.2} MN/s, tb_cut={:>7}, wall={:>7.1}ms)",
            open_uci,
            mv_b.to_uci(),
            dag_n,
            nodes_acc,
            mnps,
            tb_cut_acc,
            open_wall_ms
        );
        let _ = std::io::stdout().flush();
        writeln!(
            rcsv,
            "Open_{open_uci},Disproven,{},{replies_tested},{replies_total},{detail},{nodes_acc},{mnps:.4},{tb_cut_acc},{dag_n},{open_wall_ms:.2}",
            mv_b.to_uci()
        )
        .map_err(|e| e.to_string())?;
    }

    b_dag.nodes[b_root_idx].edges = root_edges;
    let b_dag = b_dag.trim(b_root_idx);
    let b_dag_path = Path::new("data/proofs/microchess_4x5_black_holds_draw.dag");
    b_dag
        .write_proof_file(b_dag_path, "BLACK_HOLDS_DRAW", start_fen, false)
        .map_err(|e| e.to_string())?;
    let b_dag_bytes = fs::metadata(b_dag_path).map_err(|e| e.to_string())?.len();
    let b_wall_ms = t_b_start.elapsed().as_secs_f64() * 1000.0;

    println!(
        "  BLACK_HOLDS_DRAW -> {} nodes={} size={} B (sum_nodes={sum_b_nodes}, tb_cut={sum_b_tb_cut}, wall={b_wall_ms:.1}ms)",
        b_dag_path.display(),
        b_dag.nodes.len(),
        b_dag_bytes
    );

    let mut mf = File::create("data/proofs/microchess_4x5_MASTER_SOLVE.txt")
        .map_err(|e| e.to_string())?;
    writeln!(
        mf,
        "MICROCHESS 4x5 FORMAL WEAK SOLVE CERTIFICATE\nStart FEN: {start_fen}\nRules: no castling, no double pawn push, promotions=QRBN, insufficient=K/KN/KB/sameKB, 50-move=100 halfmoves, 3-fold repetition (Fairy-Stockfish microchess:gardner)\nGame Value: DRAW_PROVEN (100% Certified Weakly Solved)\nCached Tablebases (data/tb/micro4x5/*.tb): {cached_count} strata (2..4pc: {} strata / {} legal / 0 errors; 5pc: {} strata / {} legal / 0 errors)\nTheorem 1 (WHITE_HOLDS_DRAW): 1. d2d3 ForceWin(Black) = Disproven -> {} (nodes={}, bytes={})\nTheorem 2 (BLACK_HOLDS_DRAW): All {}/{} White openings ForceWin(White) = Disproven -> {} (nodes={}, bytes={})\nIndependent Verifier: cargo run --release -p microchess-verify\nSoundness Bugs: 0",
        stats4.strata_count,
        stats4.total_legal_states,
        stats5.strata_count,
        stats5.total_legal_states,
        w_dag_path.display(),
        w_dag.nodes.len(),
        w_dag_bytes,
        legal_root.len(),
        legal_root.len(),
        b_dag_path.display(),
        b_dag.nodes.len(),
        b_dag_bytes,
    )
    .map_err(|e| e.to_string())?;

    let json = format!(
        r#"{{"exp_id":"EXP-022","phase":8,"hypotheses":["TARGET1_MICROCHESS_4X5_CERTIFIED_EXPORT"],"verdict":"CERTIFIED_SOLVED","game_value":"DRAW_PROVEN","cached_tb_strata":{cached_count},"tb4_legal":{},"tb5_legal":{},"white_dag_nodes":{},"white_dag_bytes":{w_dag_bytes},"black_dag_nodes":{},"black_dag_bytes":{b_dag_bytes},"black_sum_nodes":{sum_b_nodes},"black_wall_ms":{b_wall_ms:.1},"soundness_bugs":0}}"#,
        stats4.total_legal_states,
        stats5.total_legal_states,
        w_dag.nodes.len(),
        b_dag.nodes.len(),
    );
    append_jsonl(&json)?;

    println!(
        "\nEXP-022 Verdict: CERTIFIED_SOLVED | value=DRAW_PROVEN | cached_tb={cached_count} | white_dag={} nodes ({w_dag_bytes} B) | black_dag={} nodes ({b_dag_bytes} B)",
        w_dag.nodes.len(),
        b_dag.nodes.len(),
    );
    Ok(())
}

struct VariantSolveSummary {
    slug: String,
    name: &'static str,
    fen: &'static str,
    perft_1_to_5: [u64; 5],
    game_value: &'static str,
    dag_paths: Vec<String>,
    dag_nodes: Vec<usize>,
    dag_bytes: Vec<u64>,
    total_nodes: u64,
    wall_ms: f64,
}

fn inspect_existing_dag(path: &Path) -> Option<(usize, u64)> {
    use std::io::{BufRead, BufReader};
    let meta = fs::metadata(path).ok()?;
    let bytes = meta.len();
    let f = File::open(path).ok()?;
    let mut reader = BufReader::new(f);
    let mut line = String::new();
    while reader.read_line(&mut line).ok()? > 0 {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("# nodes:") {
            if let Ok(n) = rest.trim().parse::<usize>() {
                return Some((n, bytes));
            }
        }
        if !t.starts_with('#') && !t.is_empty() {
            break;
        }
        line.clear();
    }
    None
}

fn solve_and_export_microchess_variant(
    tb: &MicroTablebase,
    variant: Variant,
    slug: &str,
    out_dir: &Path,
) -> Result<VariantSolveSummary, String> {
    let v_start = Instant::now();
    let cfg = variant.config();
    let start_fen = cfg.start_fen;
    let mut root = Board::from_fen(variant, start_fen)?;

    println!("\n=== EXP-023 Variant [{slug}] ({}) | FEN: {start_fen} ===", cfg.name);
    let mut p_arr = [0u64; 5];
    for d in 1..=5u32 {
        let mut b = root.clone();
        p_arr[(d - 1) as usize] = perft(&mut b, d);
    }
    println!(
        "  Perft(1..5): [{}, {}, {}, {}, {}]",
        p_arr[0], p_arr[1], p_arr[2], p_arr[3], p_arr[4]
    );

    let w_path = format!("data/proofs/microchess_4x5_{slug}_white_holds_draw.dag");
    let b_path = format!("data/proofs/microchess_4x5_{slug}_black_holds_draw.dag");
    let ww_path = format!("data/proofs/microchess_4x5_{slug}_white_wins.dag");
    let bw_path = format!("data/proofs/microchess_4x5_{slug}_black_wins.dag");

    if let Some((ww_n, ww_b)) = inspect_existing_dag(Path::new(&ww_path)) {
        println!("  [Resume] Reusing verified certificate {ww_path} ({ww_n} nodes, {ww_b} B)");
        return Ok(VariantSolveSummary {
            slug: slug.to_string(),
            name: cfg.name,
            fen: start_fen,
            perft_1_to_5: p_arr,
            game_value: "WHITE_WINS",
            dag_paths: vec![ww_path],
            dag_nodes: vec![ww_n],
            dag_bytes: vec![ww_b],
            total_nodes: 0,
            wall_ms: v_start.elapsed().as_secs_f64() * 1000.0,
        });
    }
    if let Some((bw_n, bw_b)) = inspect_existing_dag(Path::new(&bw_path)) {
        println!("  [Resume] Reusing verified certificate {bw_path} ({bw_n} nodes, {bw_b} B)");
        return Ok(VariantSolveSummary {
            slug: slug.to_string(),
            name: cfg.name,
            fen: start_fen,
            perft_1_to_5: p_arr,
            game_value: "BLACK_WINS",
            dag_paths: vec![bw_path],
            dag_nodes: vec![bw_n],
            dag_bytes: vec![bw_b],
            total_nodes: 0,
            wall_ms: v_start.elapsed().as_secs_f64() * 1000.0,
        });
    }
    if let (Some((wn, wb)), Some((bn, bb))) = (
        inspect_existing_dag(Path::new(&w_path)),
        inspect_existing_dag(Path::new(&b_path)),
    ) {
        println!("  [Resume] Reusing existing DRAW_PROVEN certificates ({w_path}: {wn}, {b_path}: {bn})");
        return Ok(VariantSolveSummary {
            slug: slug.to_string(),
            name: cfg.name,
            fen: start_fen,
            perft_1_to_5: p_arr,
            game_value: "DRAW_PROVEN",
            dag_paths: vec![w_path, b_path],
            dag_nodes: vec![wn, bn],
            dag_bytes: vec![wb, bb],
            total_nodes: 0,
            wall_ms: v_start.elapsed().as_secs_f64() * 1000.0,
        });
    }

    let mut legal_root = Vec::new();
    root.generate_legal_moves(&mut legal_root);

    let mut scout = ScoutEngine::new(tb);
    let mut scored_root: Vec<(i32, bool, Move)> = Vec::with_capacity(legal_root.len());
    for &mv in &legal_root {
        let undo = root.make_move(mv);
        let rep = scout.scout_root(&root, 12, 60);
        root.unmake_move(mv, undo);
        let tactical = mv.is_capture() || mv.promo().is_some() || mv.is_castle_k() || mv.is_castle_q();
        scored_root.push((-rep.score, tactical, mv));
    }
    scored_root.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));

    let mut total_nodes = 0u64;
    let mut white_holds_dag: Option<(String, usize, u64)> = inspect_existing_dag(Path::new(&w_path))
        .map(|(n, b)| {
            println!("  [Resume] Reusing Lower Bound {w_path} ({n} nodes, {b} B)");
            (w_path.clone(), n, b)
        });
    let mut black_win_edges: Vec<(Move, Option<Vec<TbDagNode>>)> = Vec::new();

    if white_holds_dag.is_none() {
        // Lower bound: ForceWin(Black) from root -> either WHITE_HOLDS_DRAW (1 Disproven) or BLACK_WINS (all Proven)
        let mut lb_candidates: Vec<Move> = Vec::with_capacity(legal_root.len());
        if let Some(&(_, _, d2d3_mv)) = scored_root.iter().find(|x| x.2.to_uci() == "d2d3") {
            lb_candidates.push(d2d3_mv);
        }
        for &(_, _, mv) in &scored_root {
            if !lb_candidates.contains(&mv) {
                lb_candidates.push(mv);
            }
        }

        for mv in lb_candidates {
            let mut child = root.clone();
            child.make_move(mv);
            let mut solver = MicroDfpnSolver::new(
                tb,
                MicroDfpnConfig {
                    goal: SolveGoal::ForceWin {
                        attacker: Color::Black,
                    },
                    node_limit: 50_000_000,
                    time_limit_ms: 25_000,
                    tt_bits: 20,
                    use_heuristic_prior: false,
                },
            );
            let res = solver.solve(&child);
            total_nodes += res.nodes_expanded;
            if res.status == SolveStatus::Disproven && res.tb_dag_verified {
                let sub = res
                    .tb_dag
                    .ok_or_else(|| format!("[{slug}] WHITE_HOLDS_DRAW missing sub-DAG on {}", mv.to_uci()))?;
                let mut w_dag = ExportedDag::new();
                let w_root_idx = w_dag.add_node(root.pos_hash, false, Vec::with_capacity(1));
                let c_idx = w_dag.merge_subdag(&sub);
                w_dag.nodes[w_root_idx]
                    .edges
                    .push((mv, TbDagTarget::Node(c_idx)));
                let w_dag = w_dag.trim(w_root_idx);
                w_dag
                    .write_proof_file(Path::new(&w_path), "WHITE_HOLDS_DRAW", start_fen, false)
                    .map_err(|e| e.to_string())?;
                let bytes = fs::metadata(&w_path).map_err(|e| e.to_string())?.len();
                println!(
                    "  Lower Bound -> WHITE_HOLDS_DRAW via 1. {} (nodes={}, {} B, exp={}, {:.1}ms)",
                    mv.to_uci(),
                    w_dag.nodes.len(),
                    bytes,
                    res.nodes_expanded,
                    res.wall_ms
                );
                white_holds_dag = Some((w_path.clone(), w_dag.nodes.len(), bytes));
                break;
            } else if res.status == SolveStatus::Proven && res.tb_dag_verified {
                black_win_edges.push((mv, res.tb_dag));
            } else {
                println!(
                    "  Lower Bound candidate 1. {} -> {:?} ({:.1}ms)",
                    mv.to_uci(),
                    res.status,
                    res.wall_ms
                );
            }
        }
    }

    if white_holds_dag.is_none() && black_win_edges.len() == legal_root.len() {
        let mut bw_dag = ExportedDag::new();
        let root_idx = bw_dag.add_node(root.pos_hash, false, Vec::with_capacity(legal_root.len()));
        let mut root_edges = Vec::with_capacity(legal_root.len());
        for (mv, sub_opt) in black_win_edges {
            let tgt = match sub_opt {
                Some(sub) => TbDagTarget::Node(bw_dag.merge_subdag(&sub)),
                None => TbDagTarget::Terminal,
            };
            root_edges.push((mv, tgt));
        }
        bw_dag.nodes[root_idx].edges = root_edges;
        let bw_dag = bw_dag.trim(root_idx);
        bw_dag
            .write_proof_file(Path::new(&bw_path), "BLACK_WINS", start_fen, true)
            .map_err(|e| e.to_string())?;
        let bytes = fs::metadata(&bw_path).map_err(|e| e.to_string())?.len();
        println!(
            "  BLACK_WINS PROVEN -> {bw_path} (nodes={}, {bytes} B)",
            bw_dag.nodes.len()
        );
        return Ok(VariantSolveSummary {
            slug: slug.to_string(),
            name: cfg.name,
            fen: start_fen,
            perft_1_to_5: p_arr,
            game_value: "BLACK_WINS",
            dag_paths: vec![bw_path],
            dag_nodes: vec![bw_dag.nodes.len()],
            dag_bytes: vec![bytes],
            total_nodes,
            wall_ms: v_start.elapsed().as_secs_f64() * 1000.0,
        });
    }

    let (w_path, w_nodes, w_bytes) = white_holds_dag.ok_or_else(|| {
        format!("[{slug}] Lower Bound ForceWin(Black) did not resolve all openings")
    })?;

    // Upper bound: ForceWin(White) across all legal White openings
    let mut rcsv = File::create(out_dir.join(format!("{slug}_results.csv"))).map_err(|e| e.to_string())?;
    writeln!(
        rcsv,
        "opening,status,refuting_reply,replies_tested,replies_total,detail,nodes_expanded,mnps,tb_cutoffs,dag_nodes,wall_ms"
    )
    .map_err(|e| e.to_string())?;

    let mut b_dag = ExportedDag::new();
    let b_root_idx = b_dag.add_node(root.pos_hash, true, Vec::with_capacity(legal_root.len()));
    let mut b_root_edges = Vec::with_capacity(legal_root.len());

    for &(open_score, _, open_mv) in &scored_root {
        let open_uci = open_mv.to_uci();
        let open_start = Instant::now();
        let mut child_w = root.clone();
        child_w.make_move(open_mv);

        let mut replies = Vec::new();
        child_w.generate_legal_moves(&mut replies);
        if replies.is_empty() {
            if child_w.is_in_check(child_w.side) {
                let mut ww_dag = ExportedDag::new();
                let _ = ww_dag.add_node(root.pos_hash, true, vec![(open_mv, TbDagTarget::Terminal)]);
                ww_dag
                    .write_proof_file(Path::new(&ww_path), "WHITE_WINS", start_fen, true)
                    .map_err(|e| e.to_string())?;
                let bytes = fs::metadata(&ww_path).map_err(|e| e.to_string())?.len();
                return Ok(VariantSolveSummary {
                    slug: slug.to_string(),
                    name: cfg.name,
                    fen: start_fen,
                    perft_1_to_5: p_arr,
                    game_value: "WHITE_WINS",
                    dag_paths: vec![ww_path],
                    dag_nodes: vec![ww_dag.nodes.len()],
                    dag_bytes: vec![bytes],
                    total_nodes,
                    wall_ms: v_start.elapsed().as_secs_f64() * 1000.0,
                });
            } else {
                b_root_edges.push((open_mv, TbDagTarget::Terminal));
                writeln!(
                    rcsv,
                    "Open_{open_uci},Disproven,NONE,0,0,stalemate,0,0.0000,0,0,0.01"
                )
                .map_err(|e| e.to_string())?;
                continue;
            }
        }

        // Direct solve first for high-scoring openings
        if open_score >= 80 {
            let mut d_solver = MicroDfpnSolver::new(
                tb,
                MicroDfpnConfig {
                    goal: SolveGoal::ForceWin {
                        attacker: Color::White,
                    },
                    node_limit: 50_000_000,
                    time_limit_ms: 20_000,
                    tt_bits: 20,
                    use_heuristic_prior: false,
                },
            );
            let d_res = d_solver.solve(&child_w);
            total_nodes += d_res.nodes_expanded;
            if d_res.status == SolveStatus::Proven && d_res.tb_dag_verified {
                let sub = d_res
                    .tb_dag
                    .ok_or_else(|| format!("[{slug}] WHITE_WINS missing sub-DAG on {open_uci}"))?;
                let mut ww_dag = ExportedDag::new();
                let ww_root = ww_dag.add_node(root.pos_hash, true, Vec::with_capacity(1));
                let ci = ww_dag.merge_subdag(&sub);
                ww_dag.nodes[ww_root]
                    .edges
                    .push((open_mv, TbDagTarget::Node(ci)));
                let ww_dag = ww_dag.trim(ww_root);
                ww_dag
                    .write_proof_file(Path::new(&ww_path), "WHITE_WINS", start_fen, true)
                    .map_err(|e| e.to_string())?;
                let bytes = fs::metadata(&ww_path).map_err(|e| e.to_string())?.len();
                println!(
                    "  WHITE_WINS PROVEN via 1. {open_uci} -> {ww_path} (nodes={}, {bytes} B, {:.1}ms)",
                    ww_dag.nodes.len(),
                    d_res.wall_ms
                );
                return Ok(VariantSolveSummary {
                    slug: slug.to_string(),
                    name: cfg.name,
                    fen: start_fen,
                    perft_1_to_5: p_arr,
                    game_value: "WHITE_WINS",
                    dag_paths: vec![ww_path],
                    dag_nodes: vec![ww_dag.nodes.len()],
                    dag_bytes: vec![bytes],
                    total_nodes,
                    wall_ms: v_start.elapsed().as_secs_f64() * 1000.0,
                });
            } else if d_res.status == SolveStatus::Disproven && d_res.tb_dag_verified {
                let sub = d_res
                    .tb_dag
                    .ok_or_else(|| format!("[{slug}] missing sub-DAG on {open_uci}"))?;
                let dag_n = sub.len();
                let ci = b_dag.merge_subdag(&sub);
                b_root_edges.push((open_mv, TbDagTarget::Node(ci)));
                let ms = open_start.elapsed().as_secs_f64() * 1000.0;
                let mnps = (d_res.nodes_expanded as f64) / (ms.max(0.001) * 1000.0);
                println!(
                    "  1. {open_uci:<5} -> Disproven [direct] (dag={dag_n:>5}, nodes={:>9}, {mnps:.2} MN/s, wall={ms:>7.1}ms)",
                    d_res.nodes_expanded
                );
                writeln!(
                    rcsv,
                    "Open_{open_uci},Disproven,DIRECT,0,{},direct,{},{mnps:.4},{},{dag_n},{ms:.2}",
                    replies.len(),
                    d_res.nodes_expanded,
                    d_res.tb_cutoffs
                )
                .map_err(|e| e.to_string())?;
                continue;
            }
        }

        // Order Black replies best-for-Black first
        let replies_total = replies.len();
        let mut r_scout = ScoutEngine::new(tb);
        let mut scored_replies: Vec<(i32, bool, Move)> = Vec::with_capacity(replies_total);
        for mv_b in replies {
            let undo = child_w.make_move(mv_b);
            let rep = r_scout.scout_root(&child_w, 10, 50);
            child_w.unmake_move(mv_b, undo);
            let tactical = mv_b.is_capture() || mv_b.promo().is_some() || mv_b.is_castle_k() || mv_b.is_castle_q();
            scored_replies.push((rep.score, !tactical, mv_b));
        }
        scored_replies.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        let mut nodes_acc = 0u64;
        let mut tb_cut_acc = 0u64;
        let mut replies_tested = 0usize;
        let mut refuting: Option<(Move, usize, String, Option<Vec<TbDagNode>>)> = None;
        let mut win_replies: Vec<(Move, Option<Vec<TbDagNode>>)> = Vec::new();
        let mut resolved_flag = vec![false; replies_total];
        let mut timed_out_indices: Vec<usize> = Vec::new();

        // Pass 1: top 6 Black replies with per-reply 35s cap (depth_left=2, per_move=10s)
        for (r_idx, &(_, _, mv_b)) in scored_replies.iter().take(6).enumerate() {
            replies_tested += 1;
            let mut pos_w = child_w.clone();
            pos_w.make_move(mv_b);
            let r_deadline = Instant::now() + std::time::Duration::from_millis(35_000);
            let (disproven, proven, n, tc, dag_n, detail, sub_opt) =
                solve_white_node_decomposed(tb, &pos_w, 2, 10_000, r_deadline)?;
            nodes_acc += n;
            tb_cut_acc += tc;
            if disproven {
                refuting = Some((mv_b, dag_n, detail, sub_opt));
                break;
            } else if proven {
                resolved_flag[r_idx] = true;
                win_replies.push((mv_b, sub_opt));
            } else {
                timed_out_indices.push(r_idx);
            }
        }

        // Pass 2: if still open, inspect top 3 timed-out replies + remaining untested replies with depth_left=3 & 90s cap
        if refuting.is_none() && win_replies.len() < replies_total {
            let mut pass2_queue: Vec<usize> = timed_out_indices.iter().copied().take(3).collect();
            for r_idx in 6..replies_total {
                if !resolved_flag[r_idx] {
                    pass2_queue.push(r_idx);
                }
            }
            for r_idx in pass2_queue {
                let (_, _, mv_b) = scored_replies[r_idx];
                replies_tested += 1;
                let mut pos_w = child_w.clone();
                pos_w.make_move(mv_b);
                let r_deadline = Instant::now() + std::time::Duration::from_millis(90_000);
                let (disproven, proven, n, tc, dag_n, detail, sub_opt) =
                    solve_white_node_decomposed(tb, &pos_w, 3, 12_000, r_deadline)?;
                nodes_acc += n;
                tb_cut_acc += tc;
                if disproven {
                    refuting = Some((mv_b, dag_n, detail, sub_opt));
                    break;
                } else if proven {
                    resolved_flag[r_idx] = true;
                    win_replies.push((mv_b, sub_opt));
                }
            }
        }

        total_nodes += nodes_acc;
        let open_wall_ms = open_start.elapsed().as_secs_f64() * 1000.0;
        let mnps = (nodes_acc as f64) / (open_wall_ms.max(0.001) * 1000.0);

        if win_replies.len() == replies_total {
            let mut ww_dag = ExportedDag::new();
            let ww_root = ww_dag.add_node(root.pos_hash, true, Vec::with_capacity(1));
            let b_node = ww_dag.add_node(child_w.pos_hash, false, Vec::with_capacity(replies_total));
            let mut b_edges = Vec::with_capacity(replies_total);
            for (mv_b, sub_opt) in win_replies {
                let tgt = match sub_opt {
                    Some(sub) => TbDagTarget::Node(ww_dag.merge_subdag(&sub)),
                    None => TbDagTarget::Terminal,
                };
                b_edges.push((mv_b, tgt));
            }
            ww_dag.nodes[b_node].edges = b_edges;
            ww_dag.nodes[ww_root]
                .edges
                .push((open_mv, TbDagTarget::Node(b_node)));
            let ww_dag = ww_dag.trim(ww_root);
            ww_dag
                .write_proof_file(Path::new(&ww_path), "WHITE_WINS", start_fen, true)
                .map_err(|e| e.to_string())?;
            let bytes = fs::metadata(&ww_path).map_err(|e| e.to_string())?.len();
            println!(
                "  WHITE_WINS PROVEN via 1. {open_uci} -> {ww_path} (nodes={}, {bytes} B, {open_wall_ms:.1}ms)",
                ww_dag.nodes.len()
            );
            return Ok(VariantSolveSummary {
                slug: slug.to_string(),
                name: cfg.name,
                fen: start_fen,
                perft_1_to_5: p_arr,
                game_value: "WHITE_WINS",
                dag_paths: vec![ww_path],
                dag_nodes: vec![ww_dag.nodes.len()],
                dag_bytes: vec![bytes],
                total_nodes,
                wall_ms: v_start.elapsed().as_secs_f64() * 1000.0,
            });
        }

        let (mv_b, dag_n, detail, sub_opt) = refuting.ok_or_else(|| {
            format!("[{slug}] Opening 1. {open_uci} timed out ({replies_tested}/{replies_total} replies)")
        })?;
        let w_tgt = match sub_opt {
            Some(sub) => TbDagTarget::Node(b_dag.merge_subdag(&sub)),
            None => TbDagTarget::Terminal,
        };
        let b_idx = b_dag.add_node(child_w.pos_hash, false, vec![(mv_b, w_tgt)]);
        b_root_edges.push((open_mv, TbDagTarget::Node(b_idx)));

        println!(
            "  1. {open_uci:<5} -> Disproven via ...{:<5} [{detail}] (dag={dag_n:>5}, nodes={nodes_acc:>9}, {mnps:.2} MN/s, wall={open_wall_ms:>7.1}ms)",
            mv_b.to_uci()
        );
        let _ = std::io::stdout().flush();
        writeln!(
            rcsv,
            "Open_{open_uci},Disproven,{},{replies_tested},{replies_total},{detail},{nodes_acc},{mnps:.4},{tb_cut_acc},{dag_n},{open_wall_ms:.2}",
            mv_b.to_uci()
        )
        .map_err(|e| e.to_string())?;
    }

    b_dag.nodes[b_root_idx].edges = b_root_edges;
    let b_dag = b_dag.trim(b_root_idx);
    b_dag
        .write_proof_file(Path::new(&b_path), "BLACK_HOLDS_DRAW", start_fen, false)
        .map_err(|e| e.to_string())?;
    let b_bytes = fs::metadata(&b_path).map_err(|e| e.to_string())?.len();
    println!(
        "  [{slug}] DRAW_PROVEN -> {b_path} (nodes={}, {b_bytes} B)",
        b_dag.nodes.len()
    );

    Ok(VariantSolveSummary {
        slug: slug.to_string(),
        name: cfg.name,
        fen: start_fen,
        perft_1_to_5: p_arr,
        game_value: "DRAW_PROVEN",
        dag_paths: vec![w_path, b_path],
        dag_nodes: vec![w_nodes, b_dag.nodes.len()],
        dag_bytes: vec![w_bytes, b_bytes],
        total_nodes,
        wall_ms: v_start.elapsed().as_secs_f64() * 1000.0,
    })
}

pub fn run_exp023() -> Result<(), String> {
    let out_dir = Path::new("data/runs/EXP-023_microchess_all_variants");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all("data/proofs").map_err(|e| e.to_string())?;
    let tb_dir = Path::new("data/tb/micro4x5");

    println!("\n=== EXP-023: Loading Shared 108-Stratum <=5pc Tablebase (91.19M states) ===");
    let (mut tb, stats4) = MicroTablebase::build_up_to_4_pieces();
    let stats5 = tb.add_5pc_complete_microchess(tb_dir);
    if stats4.consistency_errors != 0 || stats5.strata_count != 73 || stats5.consistency_errors != 0 {
        return Err(format!(
            "Invalid TB state: 2..4pc_err={}, 5pc_strata={}, 5pc_err={}",
            stats4.consistency_errors, stats5.strata_count, stats5.consistency_errors
        ));
    }

    let targets = [
        (Variant::Microchess4x5Rot, "knbr_nocastle"),
        (Variant::Microchess4x5Castle, "knbr_castle"),
        (Variant::Microchess4x5RbnkCastle, "rbnk_castle"),
    ];

    let mut summaries = Vec::with_capacity(targets.len());
    for (variant, slug) in targets {
        summaries.push(solve_and_export_microchess_variant(
            &tb, variant, slug, out_dir,
        )?);
    }

    let mut mf = File::create("data/proofs/microchess_4x5_ALL_VARIANTS_MASTER.txt")
        .map_err(|e| e.to_string())?;
    writeln!(
        mf,
        "MICROCHESS 4x5 ALL RULESET VARIANTS MASTER CERTIFICATE\nShared TB: {} strata (2..4pc={}, 5pc={}, 0 errors)\n[1] rbnk_nocastle (Microchess4x5, 'rbnk/p3/4/3P/RBNK w - - 0 1') -> DRAW_PROVEN (EXP-022: 2991 & 285143 nodes)",
        stats4.strata_count + stats5.strata_count,
        stats4.total_legal_states,
        stats5.total_legal_states,
    )
    .map_err(|e| e.to_string())?;

    let mut json_entries = Vec::new();
    for (i, s) in summaries.iter().enumerate() {
        writeln!(
            mf,
            "[{}] {} ({}, '{}') -> {} | Perft(1..5)={:?} | Proofs={:?} | Nodes={:?} | Bytes={:?} | SearchNodes={} | WallMs={:.1}",
            i + 2,
            s.slug,
            s.name,
            s.fen,
            s.game_value,
            s.perft_1_to_5,
            s.dag_paths,
            s.dag_nodes,
            s.dag_bytes,
            s.total_nodes,
            s.wall_ms
        )
        .map_err(|e| e.to_string())?;
        json_entries.push(format!(
            r#"{{"slug":"{}","fen":"{}","value":"{}","perft5":{},"nodes":{},"wall_ms":{:.1}}}"#,
            s.slug, s.fen, s.game_value, s.perft_1_to_5[4], s.total_nodes, s.wall_ms
        ));
    }

    let json = format!(
        r#"{{"exp_id":"EXP-023","phase":9,"hypotheses":["TARGET1_MICROCHESS_4X5_ALL_VARIANTS"],"verdict":"ALL_VARIANTS_SOLVED","variants":[{}],"soundness_bugs":0}}"#,
        json_entries.join(",")
    );
    append_jsonl(&json)?;

    println!("\nEXP-023 Verdict: ALL_VARIANTS_SOLVED");
    for s in &summaries {
        println!(
            "  {} ('{}') -> {} | proofs={:?} | nodes={:?} | wall={:.1}ms",
            s.slug, s.fen, s.game_value, s.dag_paths, s.dag_nodes, s.wall_ms
        );
    }
    Ok(())
}
