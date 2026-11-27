mod phase1;
mod phase2;
mod phase3;
mod phase4;
mod phase5;
mod phase6;
mod target1_microchess;

use board_core::{perft, Board, Color, Variant};
use proof_core::{
    trim_certificate, verify_certificate, DfpnConfig, DfpnSolver, SolveGoal, SolveStatus,
};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

struct BenchCase {
    id: &'static str,
    variant: Variant,
    regime: &'static str,
    fen: &'static str,
    goal: SolveGoal,
    max_ply: Option<u16>,
    expected: Option<SolveStatus>,
}

fn goal_label(goal: SolveGoal) -> &'static str {
    match goal {
        SolveGoal::ForceWin { attacker: Color::White } => "ForceWin(W)",
        SolveGoal::ForceWin { attacker: Color::Black } => "ForceWin(B)",
        SolveGoal::ForceAtLeastDraw { defender: Color::White } => "ForceDraw(W)",
        SolveGoal::ForceAtLeastDraw { defender: Color::Black } => "ForceDraw(B)",
    }
}

fn status_label(status: SolveStatus) -> &'static str {
    match status {
        SolveStatus::Proven => "Proven",
        SolveStatus::Disproven => "Disproven",
        SolveStatus::UnknownTimeout => "UnknownTimeout",
    }
}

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

fn run_perft_suite() -> Result<(), String> {
    println!("=== Phase 0 Perft Integrity Suite ===");
    let checks: &[(&str, Variant, &str, u32, Option<u64>)] = &[
        ("Standard8x8_Startpos_d4", Variant::Standard8x8, Variant::Standard8x8.config().start_fen, 4, Some(197_281)),
        ("Standard8x8_Kiwipete_d3", Variant::Standard8x8, "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1", 3, Some(97_862)),
        ("Standard8x8_Pos3_d4", Variant::Standard8x8, "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", 4, Some(43_238)),
        ("Gardner5x5_Startpos_d4", Variant::Gardner5x5, Variant::Gardner5x5.config().start_fen, 4, None),
        ("LosAlamos6x6_Startpos_d4", Variant::LosAlamos6x6, Variant::LosAlamos6x6.config().start_fen, 4, None),
        ("Mini4x4_Startpos_d4", Variant::Mini4x4, Variant::Mini4x4.config().start_fen, 4, None),
    ];

    for &(name, variant, fen, depth, expected) in checks {
        let mut board = Board::from_fen(variant, fen)?;
        let t0 = Instant::now();
        let nodes = perft(&mut board, depth);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let nps = if ms > 0.0 {
            (nodes as f64) / (ms / 1000.0)
        } else {
            0.0
        };
        if let Some(exp) = expected {
            if nodes != exp {
                return Err(format!("PERFT MISMATCH on {name}: got {nodes}, expected {exp}"));
            }
        }
        println!(
            "  {name:<26} d={depth} nodes={nodes:>10} time={ms:>7.2} ms ({:.2} MN/s)",
            nps / 1e6
        );
    }
    Ok(())
}

fn build_exp000_cases() -> Vec<BenchCase> {
    vec![
        // Regime 1: 8x8 Tactical Mate
        BenchCase {
            id: "T01_M1_backrank",
            variant: Variant::Standard8x8,
            regime: "tactical_mate",
            fen: "6k1/5ppp/8/8/8/8/5PPP/4Q1K1 w - - 0 1",
            goal: SolveGoal::ForceWin { attacker: Color::White },
            max_ply: Some(2),
            expected: Some(SolveStatus::Proven),
        },
        BenchCase {
            id: "T02_M2_backrank",
            variant: Variant::Standard8x8,
            regime: "tactical_mate",
            fen: "3r2k1/5ppp/8/8/8/8/4QPPP/4R1K1 w - - 0 1",
            goal: SolveGoal::ForceWin { attacker: Color::White },
            max_ply: Some(4),
            expected: Some(SolveStatus::Proven),
        },
        BenchCase {
            id: "T03_M2_smothered",
            variant: Variant::Standard8x8,
            regime: "tactical_mate",
            fen: "5r1k/6pp/7N/8/8/1Q6/8/6K1 w - - 0 1",
            goal: SolveGoal::ForceWin { attacker: Color::White },
            max_ply: Some(4),
            expected: Some(SolveStatus::Proven),
        },
        BenchCase {
            id: "T04_M3_efile",
            variant: Variant::Standard8x8,
            regime: "tactical_mate",
            fen: "2rr2k1/5ppp/8/8/8/4Q3/4RPPP/4R1K1 w - - 0 1",
            goal: SolveGoal::ForceWin { attacker: Color::White },
            max_ply: Some(6),
            expected: Some(SolveStatus::Proven),
        },
        BenchCase {
            id: "T05_M4_efile",
            variant: Variant::Standard8x8,
            regime: "tactical_mate",
            fen: "1rrr2k1/5ppp/8/8/4Q3/4R3/4RPPP/4R1K1 w - - 0 1",
            goal: SolveGoal::ForceWin { attacker: Color::White },
            max_ply: Some(8),
            expected: Some(SolveStatus::Proven),
        },
        BenchCase {
            id: "T06_M2_not_m1_fail",
            variant: Variant::Standard8x8,
            regime: "tactical_mate",
            fen: "3r2k1/5ppp/8/8/8/8/4QPPP/4R1K1 w - - 0 1",
            goal: SolveGoal::ForceWin { attacker: Color::White },
            max_ply: Some(2),
            expected: Some(SolveStatus::Disproven),
        },
        // Regime 2: 8x8 Endgame Exact (Win vs Draw / Stalemate)
        BenchCase {
            id: "E01_KQK_m2",
            variant: Variant::Standard8x8,
            regime: "endgame_exact",
            fen: "7k/8/5K2/8/8/8/8/Q7 w - - 0 1",
            goal: SolveGoal::ForceWin { attacker: Color::White },
            max_ply: Some(4),
            expected: Some(SolveStatus::Proven),
        },
        BenchCase {
            id: "E02_KRK_m2",
            variant: Variant::Standard8x8,
            regime: "endgame_exact",
            fen: "7k/8/4K3/8/8/8/8/1R6 w - - 0 1",
            goal: SolveGoal::ForceWin { attacker: Color::White },
            max_ply: Some(4),
            expected: Some(SolveStatus::Proven),
        },
        BenchCase {
            id: "E03_KPK_win_6th",
            variant: Variant::Standard8x8,
            regime: "endgame_exact",
            fen: "6k1/4P3/5K2/8/8/8/8/8 w - - 0 1",
            goal: SolveGoal::ForceWin { attacker: Color::White },
            max_ply: Some(6),
            expected: Some(SolveStatus::Proven),
        },
        BenchCase {
            id: "E04_KPK_opp_disproof",
            variant: Variant::Standard8x8,
            regime: "endgame_exact",
            fen: "8/8/4k3/8/4P3/4K3/8/8 w - - 0 1",
            goal: SolveGoal::ForceWin { attacker: Color::White },
            max_ply: Some(12),
            expected: Some(SolveStatus::Disproven),
        },
        BenchCase {
            id: "E05_KPK_opp_draw",
            variant: Variant::Standard8x8,
            regime: "endgame_exact",
            fen: "8/8/4k3/8/4P3/4K3/8/8 w - - 0 1",
            goal: SolveGoal::ForceAtLeastDraw { defender: Color::Black },
            max_ply: Some(12),
            expected: Some(SolveStatus::Proven),
        },
        BenchCase {
            id: "E06_stalemate_leaf",
            variant: Variant::Standard8x8,
            regime: "endgame_exact",
            fen: "7k/5Q2/6K1/8/8/8/8/8 b - - 0 1",
            goal: SolveGoal::ForceAtLeastDraw { defender: Color::Black },
            max_ply: None,
            expected: Some(SolveStatus::Proven),
        },
        // Regime 3: Cyclic / Repetition GHI stress
        BenchCase {
            id: "C01_perpetual_check_draw",
            variant: Variant::Standard8x8,
            regime: "cyclic_ghi",
            fen: "Q7/5ppk/7p/8/4q3/8/PP5P/7K b - - 0 1",
            goal: SolveGoal::ForceAtLeastDraw { defender: Color::Black },
            max_ply: Some(8),
            expected: Some(SolveStatus::Proven),
        },
        BenchCase {
            id: "C02_krk_d6_unbounded_draw_check",
            variant: Variant::Standard8x8,
            regime: "cyclic_ghi",
            fen: "8/8/4k3/8/4P3/4K3/8/8 w - - 0 1",
            goal: SolveGoal::ForceAtLeastDraw { defender: Color::Black },
            max_ply: Some(10),
            expected: Some(SolveStatus::Proven),
        },
        // Regime 4: Miniboards (Mini4x4, Gardner5x5, LosAlamos6x6)
        BenchCase {
            id: "M01_Mini4x4_KRK_exact",
            variant: Variant::Mini4x4,
            regime: "miniboard",
            fen: "3k/4/2R1/3K w - - 0 1",
            goal: SolveGoal::ForceWin { attacker: Color::White },
            max_ply: None,
            expected: Some(SolveStatus::Proven),
        },
        BenchCase {
            id: "M02_Mini4x4_start_d4",
            variant: Variant::Mini4x4,
            regime: "miniboard",
            fen: "rqkr/pppp/PPPP/RQKR w - - 0 1",
            goal: SolveGoal::ForceWin { attacker: Color::White },
            max_ply: Some(4),
            expected: Some(SolveStatus::Disproven),
        },
        BenchCase {
            id: "M03_Mini4x4_start_d6",
            variant: Variant::Mini4x4,
            regime: "miniboard",
            fen: "rqkr/pppp/PPPP/RQKR w - - 0 1",
            goal: SolveGoal::ForceWin { attacker: Color::White },
            max_ply: Some(6),
            expected: Some(SolveStatus::Disproven),
        },
        BenchCase {
            id: "M04_Gardner5x5_mate2",
            variant: Variant::Gardner5x5,
            regime: "miniboard",
            fen: "4k/4p/3K1/5/Q4 w - - 0 1",
            goal: SolveGoal::ForceWin { attacker: Color::White },
            max_ply: Some(4),
            expected: Some(SolveStatus::Proven),
        },
        BenchCase {
            id: "M05_Gardner5x5_start_d4",
            variant: Variant::Gardner5x5,
            regime: "miniboard",
            fen: "rnbqk/ppppp/5/PPPPP/RNBQK w - - 0 1",
            goal: SolveGoal::ForceWin { attacker: Color::White },
            max_ply: Some(4),
            expected: Some(SolveStatus::Disproven),
        },
        BenchCase {
            id: "M06_Gardner5x5_start_d5",
            variant: Variant::Gardner5x5,
            regime: "miniboard",
            fen: "rnbqk/ppppp/5/PPPPP/RNBQK w - - 0 1",
            goal: SolveGoal::ForceWin { attacker: Color::White },
            max_ply: Some(5),
            expected: Some(SolveStatus::Disproven),
        },
        BenchCase {
            id: "M07_LosAlamos6x6_start_d4",
            variant: Variant::LosAlamos6x6,
            regime: "miniboard",
            fen: "rnqknr/pppppp/6/6/PPPPPP/RNQKNR w - - 0 1",
            goal: SolveGoal::ForceWin { attacker: Color::White },
            max_ply: Some(4),
            expected: Some(SolveStatus::Disproven),
        },
    ]
}

fn run_exp000() -> Result<(), String> {
    run_perft_suite()?;

    let out_dir = Path::new("data/runs/EXP-000_phase0_baseline");
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let csv_path = out_dir.join("positions.csv");
    let mut csv_file = File::create(&csv_path).map_err(|e| e.to_string())?;
    writeln!(
        csv_file,
        "id,variant,regime,pieces,density,goal,max_ply,status,nodes_expanded,leaves,tt_probes,tt_hits,tt_hit_rate,ghi_skips,max_depth_reached,wall_ms,nodes_per_sec,ns_per_node,proof_dag_nodes,proof_dag_edges,proof_max_depth,cert_bytes,compression_ratio,verifier_status"
    )
    .map_err(|e| e.to_string())?;

    println!("\n=== EXP-000 Baseline df-pn + Independent Proof Verifier (M8) ===");
    println!(
        "{:<26} {:<12} {:<10} {:>8} {:>9} {:>7} {:>8} {:>8} {:>12}",
        "ID", "Variant", "Status", "Nodes", "Wall(ms)", "Hit%", "DAG_N", "CompR", "Verifier"
    );

    let cases = build_exp000_cases();
    let mut total_nodes = 0u64;
    let mut total_wall_ms = 0.0f64;
    let mut total_dag_nodes = 0usize;
    let mut total_ghi_skips = 0u64;
    let mut verified_ok = 0usize;
    let mut soundness_bugs = 0usize;
    let mut timeouts = 0usize;

    for case in &cases {
        let board = Board::from_fen(case.variant, case.fen)?;
        let cfg = case.variant.config();
        let pieces = board.total_pieces();
        let density = (pieces as f64) / ((cfg.width as f64) * (cfg.height as f64));

        let mut solver = DfpnSolver::new(DfpnConfig {
            goal: case.goal,
            max_ply: case.max_ply,
            node_limit: 5_000_000,
            time_limit_ms: 20_000,
        });

        let res = solver.solve(&board);
        if let Some(exp) = case.expected {
            if res.status != exp {
                return Err(format!(
                    "Unexpected status on {}: got {:?}, expected {:?}",
                    case.id, res.status, exp
                ));
            }
        }

        let (dag_nodes, dag_edges, proof_max_depth, cert_bytes, comp_ratio, ver_status) =
            if let Some(cert) = &res.certificate {
                let trimmed = trim_certificate(cert);
                let report = verify_certificate(&trimmed);
                let v_str = if report.ok {
                    verified_ok += 1;
                    "VERIFIED_OK"
                } else {
                    soundness_bugs += 1;
                    eprintln!("SOUNDNESS BUG on {}: {:?}", case.id, report.error);
                    "SOUNDNESS_BUG"
                };
                let comp = if report.dag_nodes > 0 {
                    res.stats.nodes_expanded as f64 / report.dag_nodes as f64
                } else {
                    res.stats.nodes_expanded as f64
                };
                (
                    report.dag_nodes,
                    report.dag_edges,
                    report.max_depth,
                    report.cert_bytes,
                    comp,
                    v_str,
                )
            } else {
                timeouts += 1;
                (0, 0, 0, 0, 0.0, "TIMEOUT")
            };

        total_nodes += res.stats.nodes_expanded;
        total_wall_ms += res.stats.wall_ms;
        total_dag_nodes += dag_nodes;
        total_ghi_skips += res.stats.ghi_skips;

        let max_ply_str = case
            .max_ply
            .map(|m| m.to_string())
            .unwrap_or_else(|| "None".to_string());

        println!(
            "{:<26} {:<12} {:<10} {:>8} {:>9.3} {:>6.1}% {:>8} {:>8.2} {:>12}",
            case.id,
            cfg.name,
            status_label(res.status),
            res.stats.nodes_expanded,
            res.stats.wall_ms,
            res.stats.tt_hit_rate() * 100.0,
            dag_nodes,
            comp_ratio,
            ver_status
        );

        writeln!(
            csv_file,
            "{},{},{},{},{:.4},{},{},{},{},{},{},{},{:.4},{},{},{:.4},{:.2},{:.2},{},{},{},{},{:.4},{}",
            case.id,
            cfg.name,
            case.regime,
            pieces,
            density,
            goal_label(case.goal),
            max_ply_str,
            status_label(res.status),
            res.stats.nodes_expanded,
            res.stats.leaves,
            res.stats.tt_probes,
            res.stats.tt_hits,
            res.stats.tt_hit_rate(),
            res.stats.ghi_skips,
            res.stats.max_depth_reached,
            res.stats.wall_ms,
            res.stats.nodes_per_sec(),
            res.stats.ns_per_node(),
            dag_nodes,
            dag_edges,
            proof_max_depth,
            cert_bytes,
            comp_ratio,
            ver_status
        )
        .map_err(|e| e.to_string())?;
    }

    let git_commit = get_git_commit();
    let jsonl_path = Path::new("data/experiments.jsonl");
    let mut jsonl_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(jsonl_path)
        .map_err(|e| e.to_string())?;

    let verdict = if soundness_bugs > 0 || timeouts > 0 {
        "INCONCLUSIVE"
    } else {
        "STRONG_PASS"
    };

    writeln!(
        jsonl_file,
        "{{\"exp_id\":\"EXP-000\",\"git_commit\":\"{}\",\"cases\":{},\"verified_ok\":{},\"soundness_bugs\":{},\"timeouts\":{},\"total_nodes\":{},\"total_wall_ms\":{:.3},\"total_dag_nodes\":{},\"total_ghi_skips\":{},\"verdict\":\"{}\"}}",
        git_commit,
        cases.len(),
        verified_ok,
        soundness_bugs,
        timeouts,
        total_nodes,
        total_wall_ms,
        total_dag_nodes,
        total_ghi_skips,
        verdict
    )
    .map_err(|e| e.to_string())?;

    println!(
        "\nSummary: cases={}, verified_ok={}, soundness_bugs={}, timeouts={}, total_nodes={}, total_wall_ms={:.2} ms, total_dag_nodes={}, ghi_skips={}, verdict={}",
        cases.len(),
        verified_ok,
        soundness_bugs,
        timeouts,
        total_nodes,
        total_wall_ms,
        total_dag_nodes,
        total_ghi_skips,
        verdict
    );

    if soundness_bugs > 0 {
        return Err(format!("EXP-000 failed with {soundness_bugs} soundness bugs!"));
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("exp000");
    let res = match cmd {
        "exp000" => run_exp000(),
        "exp001" => phase1::run_exp001(),
        "exp002" => phase1::run_exp002(),
        "exp003" => phase1::run_exp003(),
        "phase1" => phase1::run_exp001()
            .and_then(|_| phase1::run_exp002())
            .and_then(|_| phase1::run_exp003()),
        "exp004" => phase2::run_exp004(),
        "exp005" => phase2::run_exp005(),
        "exp006" => phase2::run_exp006(),
        "exp007" => phase2::run_exp007(),
        "phase2" => phase2::run_exp004()
            .and_then(|_| phase2::run_exp005())
            .and_then(|_| phase2::run_exp006())
            .and_then(|_| phase2::run_exp007()),
        "exp008" => phase3::run_exp008(),
        "exp009" => phase3::run_exp009(),
        "exp010" => phase3::run_exp010(),
        "exp011" => phase4::run_exp011(),
        "exp012" => phase4::run_exp012(),
        "exp013" => phase5::run_exp013(),
        "exp014" => phase5::run_exp014(),
        "exp015" => phase5::run_exp015(),
        "exp016" => phase6::run_exp016(),
        "exp017" => phase6::run_exp017(),
        "exp018" | "target1" => target1_microchess::run_exp018(),
        "exp019" | "target1_pass2" => target1_microchess::run_exp019(),
        "exp020" | "target1_pass4" => target1_microchess::run_exp020(),
        "exp021" | "target1_pass5" => target1_microchess::run_exp021(),
        "exp022" | "microchess_export" => target1_microchess::run_exp022(),
        "exp023" | "microchess_all_variants" => target1_microchess::run_exp023(),
        "phase3" => phase3::run_exp008()
            .and_then(|_| phase3::run_exp009())
            .and_then(|_| phase3::run_exp010()),
        "phase4" => phase4::run_exp011().and_then(|_| phase4::run_exp012()),
        "phase5" => phase5::run_exp013()
            .and_then(|_| phase5::run_exp014())
            .and_then(|_| phase5::run_exp015()),
        "phase6" => phase6::run_exp016().and_then(|_| phase6::run_exp017()),
        other => Err(format!(
            "Unknown command '{other}'. Available: exp000..exp021, phase1..phase6"
        )),
    };
    if let Err(e) = res {
        eprintln!("ERROR: {e}");
        std::process::exit(1);
    }
}
