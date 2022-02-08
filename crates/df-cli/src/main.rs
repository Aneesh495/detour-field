mod commands;
mod export_cmds;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use df_core::{
    CoordFrame, DfError, DfResult, EngineConfig, TravelConstraints, TypedErrorPayload,
    atomic_write_json,
};
use df_overlay::OverlayRevision;
use df_policy::{FeedPolicyRegistry, PolicyAuditLog};
use df_search::search_routes;
use df_sim::{
    RegionPack, build_seattle_region_pack, run_boundary_alternation_demo, run_causal_trip_replay,
};
use df_uncertainty::ScenarioEnsemble;
use df_verify::{
    AcceptanceBundle, require_verified, run_full_acceptance_campaign, run_gate_01,
    run_semantic_negative_controls, verify_acceptance_bundle, write_release_evidence,
};

#[derive(Parser)]
#[command(
    name = "detour",
    version,
    about = "Detour Field lawful navigation engine CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Materializes the licensed Seattle regional pack and offline vector tiles.
    Bootstrap {
        #[arg(long, default_value = "data/seattle-pack")]
        out_dir: PathBuf,
        #[arg(long)]
        osm_json: Option<PathBuf>,
        #[arg(long)]
        wzdx_json: Option<PathBuf>,
    },
    /// Runs the two-route boundary alternation demo and writes captured evidence.
    Demo {
        #[arg(long, default_value = "first-demo")]
        run_id: String,
        #[arg(long, default_value = "evidence/first-demo")]
        out_dir: PathBuf,
        #[arg(long, default_value = "data/seattle-pack/region_pack.json")]
        pack: PathBuf,
    },
    /// Computes risk-aware route alternatives between two nodes in a region pack.
    Route {
        #[arg(long, default_value = "data/seattle-pack/region_pack.json")]
        pack: PathBuf,
        #[arg(long, default_value_t = 0)]
        origin: u32,
        #[arg(long, default_value_t = 6)]
        dest: u32,
        #[arg(long, default_value_t = 1_768_489_500)]
        departure_epoch: i64,
        #[arg(long)]
        max_toll_cents: Option<u32>,
    },
    /// Runs causal known_at trip replay on a regional pack.
    Replay {
        #[arg(long, default_value = "data/seattle-pack/region_pack.json")]
        pack: PathBuf,
        #[arg(long, default_value_t = 0)]
        origin: u32,
        #[arg(long, default_value_t = 6)]
        dest: u32,
        #[arg(long, default_value_t = 1_768_489_500)]
        departure_epoch: i64,
        #[arg(long, default_value = "evidence/replay_report.json")]
        out: PathBuf,
    },
    /// Runs Gate G01 small-graph exhaustive oracle comparisons.
    TestOracle {
        #[arg(long, default_value_t = 50_000)]
        requests: usize,
    },
    /// Runs the complete G01..G06 acceptance campaign and writes acceptance_bundle.json.
    Acceptance {
        #[arg(long, default_value = "data/seattle-pack/region_pack.json")]
        pack: PathBuf,
        #[arg(long, default_value = "evidence/acceptance")]
        out_dir: PathBuf,
        #[arg(long, default_value = "local-dev")]
        source_revision: String,
    },
    /// Independently audits an evidence bundle, checking hashes, invariants, and recomputed outcomes.
    Verify {
        #[arg(long, default_value = "evidence/acceptance")]
        bundle: PathBuf,
        #[arg(long, default_value = "data/seattle-pack/region_pack.json")]
        pack: PathBuf,
        #[arg(long, default_value = "evidence/acceptance/verification_report.json")]
        out: PathBuf,
    },
    /// Runs semantic negative controls that mutate meaningful evidence and recompute hashes.
    NegControls {
        #[arg(long, default_value = "evidence/acceptance")]
        bundle: PathBuf,
        #[arg(long, default_value = "data/seattle-pack/region_pack.json")]
        pack: PathBuf,
        #[arg(long, default_value = "evidence/acceptance/negative_controls.json")]
        out: PathBuf,
    },
    /// Runs full acceptance, verification, negative controls, and stages release evidence.
    Release {
        #[arg(long)]
        tag: String,
        #[arg(long, default_value = "dist_pkg/release")]
        out_dir: PathBuf,
        #[arg(long, default_value = "HEAD")]
        source_revision: String,
    },
    /// Starts the Detour Field HTTP API and Map UI server.
    Serve {
        #[arg(long, default_value = "data/seattle-pack/region_pack.json")]
        pack: PathBuf,
        #[arg(long, default_value = "web/dist")]
        web_dist: PathBuf,
        #[arg(long, default_value_t = 8790)]
        port: u16,
    },
    /// Runs comparative calibration and baseline analysis.
    Research {
        #[arg(long, default_value = "data/seattle-pack/region_pack.json")]
        pack: PathBuf,
        #[arg(long, default_value = "evidence/research")]
        out_dir: PathBuf,
    },
    /// Compiles and summarizes a raw Overpass OSM + WZDx extract.
    CheckMetro {
        #[arg(long, default_value = "data/seattle-pack/raw/seattle_overpass.json")]
        osm_json: PathBuf,
        #[arg(long, default_value = "data/seattle-pack/raw/wsdot_wzdx_live.json")]
        wzdx_json: PathBuf,
        #[arg(long, default_value = "evidence/metro_summary.json")]
        out: PathBuf,
    },
    /// Reconciles toll schedules against written tariff cases.
    Tariffs {
        #[arg(long, default_value = "data/seattle-pack/region_pack.json")]
        pack: PathBuf,
    },
    /// Runs domain invariants and stress recovery suite.
    Invariants {
        #[arg(long, default_value = "data/seattle-pack/region_pack.json")]
        pack: PathBuf,
        #[arg(long, default_value = "evidence/invariants_report.json")]
        out: PathBuf,
    },
    /// Runs N-1 crossing resilience matrix and corridor level-of-service analysis.
    Resilience {
        #[arg(long, default_value = "data/seattle-pack/region_pack.json")]
        pack: PathBuf,
        #[arg(long, default_value = "evidence/resilience_matrix.json")]
        out: PathBuf,
    },
    /// Runs rolling out-of-sample temporal cross-validation and adversarial feed checks.
    CrossValidate {
        #[arg(long, default_value = "data/seattle-pack/region_pack.json")]
        pack: PathBuf,
        #[arg(long, default_value = "evidence/cv_report.json")]
        out: PathBuf,
    },
    /// Runs routing latency & revision-cache speedup benchmark.
    Benchmark {
        #[arg(long, default_value = "data/seattle-pack/region_pack.json")]
        pack: PathBuf,
        #[arg(long, default_value = "evidence/benchmark.json")]
        out: PathBuf,
    },
    /// Exports privacy-quantized GeoJSON, GPX track, landmark OD CSV, and SLA bundle.
    ExportArtifacts {
        #[arg(long, default_value = "data/seattle-pack/region_pack.json")]
        pack: PathBuf,
        #[arg(long, default_value_t = 0)]
        origin: u32,
        #[arg(long, default_value_t = 6)]
        dest: u32,
        #[arg(long, default_value_t = 1_768_488_900)]
        departure_epoch: i64,
        #[arg(long, default_value = "evidence/export")]
        out_dir: PathBuf,
    },
}

fn load_or_build_pack(path: &std::path::Path) -> DfResult<RegionPack> {
    if path.exists() {
        RegionPack::load_from_file(path)
    } else {
        build_seattle_region_pack(None, None, 1_768_488_900)
    }
}

async fn run(cli: Cli) -> DfResult<()> {
    let config = EngineConfig::default();
    config.validate()?;

    match cli.command {
        Commands::Bootstrap {
            out_dir,
            osm_json,
            wzdx_json,
        } => {
            let osm_bytes = match osm_json {
                Some(ref p) => Some(std::fs::read(p)?),
                None => None,
            };
            let wzdx_bytes = match wzdx_json {
                Some(ref p) => Some(std::fs::read(p)?),
                None => None,
            };
            let pack = build_seattle_region_pack(
                osm_bytes.as_deref(),
                wzdx_bytes.as_deref(),
                1_768_488_900,
            )?;
            let out_path = out_dir.join("region_pack.json");
            pack.save_to_file(&out_path)?;
            println!(
                "Bootstrapped region pack '{}' -> {} (nodes={}, edges={}, tiles={}, graph_sha={})",
                pack.region_name,
                out_path.display(),
                pack.graph.nodes.len(),
                pack.graph.edges.len(),
                pack.offline_tiles.tiles.len(),
                pack.graph.graph_revision_sha256
            );
        }
        Commands::Demo {
            run_id,
            out_dir,
            pack: pack_path,
        } => {
            let pack = load_or_build_pack(&pack_path)?;
            let origin = pack
                .landmarks
                .iter()
                .find(|l| l.id == "downtown-seattle")
                .map(|l| l.node_id)
                .unwrap_or(0);
            let dest = pack
                .landmarks
                .iter()
                .find(|l| l.id == "bellevue-dt")
                .map(|l| l.node_id)
                .unwrap_or(6);
            let demo = run_boundary_alternation_demo(
                &pack.graph,
                origin,
                dest,
                df_core::LatLon::new(47.6410, -122.2560)?,
                df_core::LatLon::new(47.5865, -122.2385)?,
                &config,
            )?;
            atomic_write_json(&out_dir.join("g03_boundary_demo.json"), &demo)?;
            // Also produce a full quick-bundle if run via make demo + make verify.
            let bundle = run_full_acceptance_campaign(&pack, format!("demo-{run_id}"), &config)?;
            atomic_write_json(&out_dir.join("acceptance_bundle.json"), &bundle)?;
            println!(
                "Demo {}: before={} ({}) -> after={} ({}), closure_never_traversed={}, blocked={:?}",
                run_id,
                demo.before_chosen_route_id,
                demo.before_corridor.join(" -> "),
                demo.after_chosen_route_id,
                demo.after_corridor.join(" -> "),
                demo.closure_never_traversed,
                demo.blocked_all_crossings_error_code
            );
        }
        Commands::Route {
            pack: pack_path,
            origin,
            dest,
            departure_epoch,
            max_toll_cents,
        } => {
            let pack = load_or_build_pack(&pack_path)?;
            let registry = FeedPolicyRegistry::default_public_registry();
            let mut audit = PolicyAuditLog::new();
            let rev = OverlayRevision::compile(
                &pack.graph,
                &registry,
                &pack.snapshot_overlays,
                departure_epoch,
                CoordFrame::Wgs84,
                250.0,
                &mut audit,
            )?;
            let ens = ScenarioEnsemble::generate(
                &pack.graph,
                &rev,
                departure_epoch,
                config.max_scenario_samples,
                77,
            )?;
            let constraints = TravelConstraints {
                departure_epoch,
                desired_arrival_epoch: Some(departure_epoch + 1100),
                max_toll_cents,
                toll_weight: 0.35,
                risk_weight: 1.8,
                ..Default::default()
            };
            let plan = search_routes(&pack.graph, &rev, &ens, origin, dest, &constraints, &config)?;
            println!("{}", serde_json::to_string_pretty(&plan)?);
        }
        Commands::Replay {
            pack: pack_path,
            origin,
            dest,
            departure_epoch,
            out,
        } => {
            let pack = load_or_build_pack(&pack_path)?;
            let mut audit = PolicyAuditLog::new();
            let constraints = TravelConstraints {
                departure_epoch,
                desired_arrival_epoch: Some(departure_epoch + 1100),
                toll_weight: 0.35,
                risk_weight: 1.8,
                ..Default::default()
            };
            let report = run_causal_trip_replay(
                "cli-replay",
                &pack.graph,
                &pack.snapshot_overlays,
                origin,
                dest,
                &constraints,
                &config,
                0,
                &mut audit,
            )?;
            atomic_write_json(&out, &report)?;
            println!(
                "Replay complete: duration={:.1}s (P50={:.1}s, P90={:.1}s), toll=${:.2}, ticks={}",
                report.realized_duration_sec,
                report.predicted_p50_sec,
                report.predicted_p90_sec,
                report.realized_toll_cents as f64 / 100.0,
                report.ticks.len()
            );
        }
        Commands::TestOracle { requests } => {
            let g01 = run_gate_01(requests, &config)?;
            println!("{}", serde_json::to_string_pretty(&g01)?);
            if g01.exact_matches != g01.total_requests {
                return Err(DfError::verification("oracle comparison mismatch"));
            }
        }
        Commands::Acceptance {
            pack: pack_path,
            out_dir,
            source_revision,
        } => {
            let pack = load_or_build_pack(&pack_path)?;
            let bundle = run_full_acceptance_campaign(&pack, source_revision, &config)?;
            atomic_write_json(&out_dir.join("acceptance_bundle.json"), &bundle)?;
            let ver = verify_acceptance_bundle(&bundle, &pack, &config)?;
            atomic_write_json(&out_dir.join("verification_report.json"), &ver)?;
            require_verified(&ver)?;
            let nc = run_semantic_negative_controls(&bundle, &pack, &config)?;
            atomic_write_json(&out_dir.join("negative_controls.json"), &nc)?;
            println!(
                "Acceptance campaign passed: G01={} ({}/{}), G02={} ({} trips), G03={}, G04={}, G05={}, G06={}, NegControls={}/{}",
                bundle.g01.passed,
                bundle.g01.exact_matches,
                bundle.g01.total_requests,
                bundle.g02.passed,
                bundle.g02.total_trips,
                bundle.g03.passed,
                bundle.g04.passed,
                bundle.g05.passed,
                bundle.g06.passed,
                nc.controls_count,
                nc.controls_count,
            );
        }
        Commands::Verify {
            bundle: bundle_dir,
            pack: pack_path,
            out,
        } => {
            let pack = load_or_build_pack(&pack_path)?;
            let bundle_path = if bundle_dir.is_dir() {
                bundle_dir.join("acceptance_bundle.json")
            } else {
                bundle_dir
            };
            let bytes = std::fs::read(&bundle_path)?;
            let bundle: AcceptanceBundle = serde_json::from_slice(&bytes)?;
            let report = verify_acceptance_bundle(&bundle, &pack, &config)?;
            atomic_write_json(&out, &report)?;
            require_verified(&report)?;
            println!(
                "Verification PASSED: {} checks, report_sha256={}",
                report.checks.len(),
                report.report_sha256
            );
        }
        Commands::NegControls {
            bundle: bundle_dir,
            pack: pack_path,
            out,
        } => {
            let pack = load_or_build_pack(&pack_path)?;
            let bundle_path = if bundle_dir.is_dir() {
                bundle_dir.join("acceptance_bundle.json")
            } else {
                bundle_dir
            };
            let bytes = std::fs::read(&bundle_path)?;
            let bundle: AcceptanceBundle = serde_json::from_slice(&bytes)?;
            let report = run_semantic_negative_controls(&bundle, &pack, &config)?;
            atomic_write_json(&out, &report)?;
            println!(
                "Semantic negative controls PASSED: {}/{} rejected by verifier",
                report.controls_count, report.controls_count
            );
        }
        Commands::Release {
            tag,
            out_dir,
            source_revision,
        } => {
            let pack = build_seattle_region_pack(None, None, 1_768_488_900)?;
            let bundle = run_full_acceptance_campaign(&pack, source_revision, &config)?;
            let ver = verify_acceptance_bundle(&bundle, &pack, &config)?;
            require_verified(&ver)?;
            let nc = run_semantic_negative_controls(&bundle, &pack, &config)?;
            write_release_evidence(&out_dir, &tag, &pack, &bundle, &ver, &nc, &config)?;
            println!("Staged release evidence for {tag} at {}", out_dir.display());
        }
        Commands::Serve {
            pack: pack_path,
            web_dist,
            port,
        } => {
            let pack = load_or_build_pack(&pack_path)?;
            df_server::serve_region_pack(pack, config, Some(web_dist), port).await?;
        }
        Commands::Research {
            pack: pack_path,
            out_dir,
        } => {
            let pack = load_or_build_pack(&pack_path)?;
            commands::cmd_research(&pack, &out_dir, &config)?;
        }
        Commands::CheckMetro {
            osm_json,
            wzdx_json,
            out,
        } => {
            commands::cmd_check_metro(&osm_json, &wzdx_json, &out)?;
        }
        Commands::Tariffs { pack: pack_path } => {
            let pack = load_or_build_pack(&pack_path)?;
            commands::cmd_tariffs(&pack)?;
        }
        Commands::Invariants {
            pack: pack_path,
            out,
        } => {
            let pack = load_or_build_pack(&pack_path)?;
            commands::cmd_invariants(&pack, &config, &out)?;
        }
        Commands::Resilience {
            pack: pack_path,
            out,
        } => {
            let pack = load_or_build_pack(&pack_path)?;
            commands::cmd_resilience(&pack, &config, &out)?;
        }
        Commands::CrossValidate {
            pack: pack_path,
            out,
        } => {
            let pack = load_or_build_pack(&pack_path)?;
            commands::cmd_cross_validate(&pack, &config, &out)?;
        }
        Commands::Benchmark {
            pack: pack_path,
            out,
        } => {
            let pack = load_or_build_pack(&pack_path)?;
            commands::cmd_benchmark(&pack, &config, &out)?;
        }
        Commands::ExportArtifacts {
            pack: pack_path,
            origin,
            dest,
            departure_epoch,
            out_dir,
        } => {
            let pack = load_or_build_pack(&pack_path)?;
            export_cmds::cmd_export_corridor_artifacts(
                &pack,
                origin,
                dest,
                departure_epoch,
                &out_dir,
                &config,
            )?;
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    let cli = Cli::parse();
    match run(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            let payload = TypedErrorPayload::from(&err);
            eprintln!(
                "{}",
                serde_json::to_string_pretty(&payload).unwrap_or_else(|_| err.to_string())
            );
            ExitCode::FAILURE
        }
    }
}
