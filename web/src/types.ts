export interface LatLon {
  lat: number;
  lon: number;
}

export interface BoundingBox {
  min_lat: number;
  min_lon: number;
  max_lat: number;
  max_lon: number;
}

export interface RegionalLandmark {
  id: string;
  label: string;
  node_id: number;
  lat: number;
  lon: number;
  category: string;
}

export interface RoadNode {
  id: number;
  osm_node_id: number;
  pos: LatLon;
  elevation_m: number;
  safe_waiting_allowed: boolean;
  is_signalized: boolean;
}

export interface RoadEdge {
  id: number;
  osm_way_id: number;
  name: string;
  class: string;
  from_node: number;
  to_node: number;
  geometry: LatLon[];
  length_m: number;
  base_speed_mps: number;
  free_flow_sec: number;
  lanes: number;
  is_bridge: boolean;
  is_tunnel: boolean;
  toll_facility_id: string | null;
  ferry_route_id: string | null;
}

export interface RegionSummary {
  region_name: string;
  attribution: string;
  license: string;
  bbox: BoundingBox;
  clip_sha256: string;
  graph_revision_sha256: string;
  landmarks: RegionalLandmark[];
  nodes: RoadNode[];
  edges: RoadEdge[];
}

export interface ArrivalDistribution {
  sample_count: number;
  mean_sec: number;
  std_dev_sec: number;
  p10_sec: number;
  p25_sec: number;
  p50_sec: number;
  p75_sec: number;
  p90_sec: number;
  p95_sec: number;
  cvar_90_sec: number;
  missed_arrival_prob: number;
}

export interface TollChargeItem {
  edge_id: number;
  facility_id: string;
  facility_name: string;
  amount_cents: number;
  charged_at_epoch: number;
  source_reference: string;
}

export interface RouteIncidentNote {
  event_id: string;
  edge_id: number;
  edge_name: string;
  title: string;
  description: string;
  publisher: string;
  confidence: number;
  extra_delay_mean_sec: number;
}

export interface RouteAlternative {
  route_id: string;
  label: string;
  edge_ids: number[];
  node_ids: number[];
  polyline: LatLon[];
  distance_m: number;
  distribution: ArrivalDistribution;
  total_toll_cents: number;
  toll_breakdown: TollChargeItem[];
  total_energy_wh: number;
  total_wait_sec: number;
  incidents: RouteIncidentNote[];
  utility_score: number;
  road_summary: string[];
  explanation: string;
}

export interface SnappedOverlay {
  event_id: string;
  edge_id: number;
  edge_name: string;
  kind: string;
  title: string;
  description: string;
  start_epoch: number;
  valid_until_epoch: number;
  known_at_epoch: number;
  confidence: number;
  snap_distance_m: number;
  publisher: string;
  license: string;
  effect: {
    is_closed: boolean;
    speed_multiplier: number;
    extra_delay_mean_sec: number;
  };
}

export interface OverlayRevision {
  eval_epoch: number;
  active_overlays: SnappedOverlay[];
  dropped_expired_count: number;
  deduplicated_merged_count: number;
  rejected_policy_count: number;
  degraded_mode: string;
  overlay_revision_sha256: string;
}

export interface RoutePlanResult {
  graph_revision_sha256: string;
  overlay_revision_sha256: string;
  origin_node: number;
  dest_node: number;
  departure_epoch: number;
  alternatives: RouteAlternative[];
  point_estimate_baseline: RouteAlternative | null;
  toll_only_baseline: RouteAlternative | null;
  expansions_used: number;
}

export interface NavCue {
  step_index: number;
  road_name: string;
  maneuver: string;
  distance_m: number;
  expected_sec: number;
  toll_cents: number;
  advisory_flag: boolean;
}

export interface NavCueBundle {
  route_id: string;
  high_speed_hud_mode: boolean;
  offline_fallback_active: boolean;
  primary_cue_text: string;
  cues: NavCue[];
}

export interface RouteQueryResponse {
  cache_hit: boolean;
  degraded_mode: string;
  overlay_revision: OverlayRevision;
  plan: RoutePlanResult;
  nav_cues: NavCueBundle;
}

export interface WhatIfPoint {
  departure_epoch: number;
  local_hhmm: string;
  chosen_route_id: string;
  primary_corridor: string;
  p50_sec: number;
  p90_sec: number;
  toll_cents: number;
  energy_wh: number;
  missed_arrival_prob: number;
  explanation: string;
}

export interface BoundaryAlternationDemo {
  before_departure_epoch: number;
  after_departure_epoch: number;
  before_chosen_route_id: string;
  after_chosen_route_id: string;
  before_corridor: string[];
  after_corridor: string[];
  before_plan: RoutePlanResult;
  after_plan: RoutePlanResult;
  closure_never_traversed: boolean;
  blocked_all_crossings_error_code: string | null;
}

export interface ReplayTick {
  tick_index: number;
  epoch_sec: number;
  current_node: number;
  position: LatLon;
  speed_mps: number;
  active_overlay_count: number;
  decision: {
    switch_route: boolean;
    mandatory_legal_reroute: boolean;
    active_route_id: string;
    reason: string;
  };
  cumulative_elapsed_sec: number;
  cumulative_toll_cents: number;
}

export interface CausalReplayReport {
  trip_id: string;
  ticks: ReplayTick[];
  realized_duration_sec: number;
  predicted_p10_sec: number;
  predicted_p50_sec: number;
  predicted_p90_sec: number;
  realized_toll_cents: number;
  missed_deadline: boolean;
  reroute_count: number;
  point_baseline_duration_sec: number | null;
}

export interface HealthResponse {
  status: string;
  region_name: string;
  clip_sha256: string;
  graph_revision_sha256: string;
  offline_mode: boolean;
  degraded_mode: string;
  cache_entries: number;
  cache_hits: number;
  cache_misses: number;
  gps_ring_len: number;
  gps_ring_capacity: number;
  gps_evicted: number;
  timeline_entries: number;
}

export interface VehicleProfile {
  id: string;
  class: string;
  drivetrain: string;
  height_m: number;
  width_m: number;
  weight_tons: number;
  mass_kg: number;
  drag_area_m2: number;
  rolling_coeff: number;
  powertrain_efficiency: number;
  regen_efficiency: number;
  has_toll_transponder: boolean;
  has_hov_eligibility: boolean;
  carries_hazmat: boolean;
  wheelchair_accessible_required: boolean;
  max_grade_percent: number;
}

export interface TravelConstraints {
  departure_epoch: number;
  desired_arrival_epoch: number | null;
  max_toll_cents: number | null;
  avoid_ferries: boolean;
  avoid_unpaved: boolean;
  time_weight: number;
  toll_weight: number;
  risk_weight: number;
  energy_weight: number;
  risk_quantile: number;
  max_missed_arrival_prob: number | null;
  vehicle: VehicleProfile;
}

export interface EnrichedManeuver {
  step_index: number;
  edge_id: number;
  instruction: string;
  cardinal: string;
  distance_m: number;
  grade_percent: number;
  is_bridge: boolean;
  is_tunnel: boolean;
  toll_cents: number;
}

export interface EdgeVarianceContribution {
  edge_id: number;
  edge_name: string;
  mean_sec: number;
  std_dev_sec: number;
  covariance_share: number;
}

export interface RouteDiffSummary {
  primary_route_id: string;
  alternative_route_id: string;
  delta_p50_sec: number;
  delta_p90_sec: number;
  delta_toll_cents: number;
  delta_energy_wh: number;
  delta_risk_prob: number;
  diverging_roads: string[];
  narrative: string;
}

export interface MultiLegRoutePlan {
  legs: RoutePlanResult[];
  total_mean_sec: number;
  total_p90_sec: number;
  total_toll_cents: number;
  total_energy_wh: number;
  total_distance_m: number;
  merged_polyline: LatLon[];
}

export interface MultiStopResponse {
  multi_leg: MultiLegRoutePlan;
  primary_maneuvers: EnrichedManeuver[];
  variance_attribution: EdgeVarianceContribution[];
  route_diffs: RouteDiffSummary[];
}

export interface CalibrationSummary {
  observations: number;
  coverage_80_pct: number;
  mean_p10_p90_width_sec: number;
  mean_crps_sec: number;
  mean_pinball_p90_sec: number;
  pit_bins_10: number[];
}

export interface PolicyComparisonRow {
  policy_name: string;
  mean_duration_sec: number;
  p90_duration_sec: number;
  deadline_miss_rate: number;
  mean_toll_cents: number;
  mean_energy_wh: number;
}

export interface ComparativeAnalysisReport {
  region_name: string;
  total_scenarios_evaluated: number;
  detour_field_calibration: CalibrationSummary;
  policies: PolicyComparisonRow[];
}

export interface PolicyAuditEntry {
  sequence: number;
  epoch_sec: number;
  category: string;
  subject_id: string;
  verdict: string;
  reason: string;
  entry_sha256: string;
}

export interface PrivacyComplianceSnapshot {
  evaluated_at_epoch: number;
  gps_ring_len: number;
  gps_ring_capacity: number;
  gps_samples_evicted: number;
  timeline_entries_local_only: number;
  timeline_persistence_disabled: boolean;
  purge_count: number;
  compliant: boolean;
}

export interface AuditAndPrivacyResponse {
  audit_chain_valid: boolean;
  audit_head_sha256: string;
  audit_entries: PolicyAuditEntry[];
  privacy_compliance: PrivacyComplianceSnapshot;
}

export interface TariffReconciliationCase {
  case_id: string;
  facility_id: string;
  epoch_sec: number;
  expected_cents: number;
  written_source_quote: string;
}

export interface TariffCalcResponse {
  facility_id: string;
  toll_cents: number;
  local_hhmm: string;
  is_weekend_or_holiday: boolean;
  reconciliation_passed: boolean;
  written_cases: TariffReconciliationCase[];
}

export interface ReachableEdgeContour {
  edge_id: number;
  edge_name: string;
  p50_arrival_sec: number;
  p90_arrival_sec: number;
  toll_cents_to_reach: number;
  band_index: number;
  geometry: LatLon[];
}

export interface IsochroneResult {
  origin_node: number;
  max_budget_sec: number;
  band_step_sec: number;
  reachable_edges: ReachableEdgeContour[];
}

export interface ElasticityPoint {
  toll_weight: number;
  chosen_route_id: string;
  primary_corridor: string;
  p50_sec: number;
  p90_sec: number;
  toll_cents: number;
  energy_wh: number;
  missed_arrival_prob: number;
}

export interface ElasticitySweepReport {
  origin_node: number;
  dest_node: number;
  points: ElasticityPoint[];
  inflection_toll_weight: number | null;
}

export interface GraphDiagnosticsReport {
  node_count: number;
  edge_count: number;
  turn_arc_count: number;
  scc_count: number;
  largest_scc_nodes: number;
  dead_end_nodes: number;
  isolated_nodes: number;
  conditional_turn_arcs: number;
  tolled_edges: number;
  ferry_edges: number;
  reversible_edges: number;
}

export interface StructureOperationalProfile {
  structure_id: string;
  display_name: string;
  is_floating_bridge: boolean;
  is_tunnel: boolean;
  vertical_clearance_m: number;
  max_gross_weight_tons: number;
  wind_closure_threshold_mph: number | null;
  hazmat_permitted: boolean;
  tolled_facility_id: string | null;
}

export interface EnergyReserveAudit {
  route_id: string;
  drivetrain: string;
  net_energy_kwh: number;
  total_regen_kwh: number;
  total_hvac_kwh: number;
  total_co2_kg: number;
  starting_battery_kwh: number;
  ending_battery_kwh: number;
  reserve_margin_ok: boolean;
}

export interface MultiDaySlotResult {
  day_label: string;
  departure_epoch: number;
  local_hhmm: string;
  chosen_route_id: string;
  corridor: string;
  p50_sec: number;
  p90_sec: number;
  toll_cents: number;
  missed_arrival_prob: number;
}

export interface MultiDaySweepReport {
  slots: MultiDaySlotResult[];
  distinct_routes_chosen: number;
  mean_p90_sec: number;
  mean_toll_cents: number;
}

export interface RegionalScenarioPreset {
  preset_id: string;
  title: string;
  summary: string;
  origin_landmark_id: string;
  dest_landmark_id: string;
  departure_epoch: number;
  desired_budget_sec: number;
  vehicle_kind: string;
  inject_peak_wzdx: boolean;
}

export interface ContingencyScenarioRow {
  scenario_name: string;
  disabled_keyword: string;
  legal_route_found: boolean;
  primary_route_label: string;
  p50_sec: number;
  p90_sec: number;
  total_toll_cents: number;
  utility_delta_vs_nominal: number;
  alternatives_count: number;
}

export interface NetworkResilienceMatrix {
  origin_node: number;
  dest_node: number;
  nominal_route_label: string;
  nominal_p50_sec: number;
  scenarios: ContingencyScenarioRow[];
  all_single_failures_survivable: boolean;
}

export interface AccessibilityFinding {
  edge_id: number;
  edge_name: string;
  severity: string;
  category: string;
  detail: string;
}

export interface RouteAccessibilityAudit {
  route_id: string;
  compliant_for_vehicle: boolean;
  max_grade_percent: number;
  steepest_edge_name: string;
  bridge_crossings_checked: number;
  safe_wait_nodes_verified: number;
  hazard_count: number;
  clearance_warnings: number;
  findings: AccessibilityFinding[];
}

export interface MultiFactorDetourBreakdown {
  chosen_id: string;
  chosen_label: string;
  alternative_id: string;
  alternative_label: string;
  utility_advantage: number;
  mean_time_delta_sec: number;
  p90_tail_delta_sec: number;
  incident_delay_delta_sec: number;
  toll_delta_cents: number;
  toll_utility_delta: number;
  risk_prob_delta: number;
  risk_utility_delta: number;
  energy_wh_delta: number;
  wait_sec_delta: number;
  primary_driver: string;
  summary_sentence: string;
}

export interface BrierAndRocReport {
  count: number;
  base_rate: number;
  brier_score: number;
  reliability_term: number;
  resolution_term: number;
  roc_auc: number;
  roc_points: [number, number][];
}

export interface CorridorTelemetryMetrics {
  corridor_name: string;
  directed_edge_count: number;
  total_length_km: number;
  min_lanes: number;
  max_lanes: number;
  lane_drop_bottlenecks: number;
  bridge_segments: number;
  tolled_segments: number;
  signal_density_per_km: number;
  estimated_peak_los: string;
}

export interface BudgetCapFrontierPoint {
  max_toll_cents: number;
  feasible: boolean;
  best_route_id: string | null;
  best_route_label: string | null;
  p50_sec: number;
  p90_sec: number;
  toll_cents: number;
  missed_arrival_prob: number;
  marginal_time_saved_sec_per_dollar: number;
}

export interface RoutingBenchmarkReport {
  iterations: number;
  cold_p50_ms: number;
  cold_p95_ms: number;
  cold_p99_ms: number;
  warm_cache_p50_ms: number;
  warm_cache_speedup: number;
  cache_hits: number;
  cache_misses: number;
}

export interface GuidanceStepSnapshot {
  epoch_sec: number;
  tier: string;
  active_edge_idx: number;
  distance_to_next_turn_m: number;
  primary_instruction: string;
  off_route_debounce_count: number;
  current_route_still_legal: boolean;
  high_speed_hud_active: boolean;
}

export interface OverlayDiffItem {
  edge_id: number;
  edge_name: string;
  change_kind: string;
  event_id: string;
  detail: string;
}

export interface OverlayRevisionDiff {
  from_revision_sha256: string;
  to_revision_sha256: string;
  changes: OverlayDiffItem[];
}

export interface OdTravelTimeRow {
  origin_id: string;
  dest_id: string;
  departure_epoch: number;
  primary_corridor: string;
  distance_km: number;
  p10_min: number;
  p50_min: number;
  p90_min: number;
  cvar_90_min: number;
  toll_usd: number;
  energy_kwh: number;
}

export interface CtmSimulationSummary {
  ticks_simulated: number;
  dt_sec: number;
  peak_total_queue_vehicles: number;
  peak_density_vpkm: number;
  corridor_traversal_sec_t0: number;
  corridor_traversal_sec_peak: number;
  final_spillback_cells: number;
  step_travel_times_sec: number[];
}

export interface JunctionGeometryReport {
  node_id: number;
  pos: LatLon;
  incoming_degree: number;
  outgoing_degree: number;
  min_curb_radius_m: number;
  sharp_turn_pairs: number;
  truck_swept_path_ok: boolean;
  accessible_crossing_ready: boolean;
  signalized: boolean;
}

export interface NetworkJunctionSummary {
  evaluated_junctions: number;
  signalized_junctions: number;
  sharp_geometry_warnings: number;
  ada_ready_junctions: number;
  mean_curb_radius_m: number;
  junctions: JunctionGeometryReport[];
}

export interface PairwiseRouteOverlap {
  route_a_id: string;
  route_b_id: string;
  edge_jaccard: number;
  node_jaccard: number;
  symmetric_hausdorff_m: number;
}

export interface RouteSimilarityMatrix {
  route_count: number;
  min_pairwise_diversity: number;
  mean_edge_jaccard: number;
  pairs: PairwiseRouteOverlap[];
}

export interface GovernanceComplianceAttestation {
  generated_epoch: number;
  audit_chain_intact: boolean;
  total_audit_entries: number;
  rejected_enforcement_count: number;
  accepted_overlay_count: number;
  gps_ring_capacity: number;
  gps_ring_occupied: number;
  gps_quantize_meters: number;
  retained_personal_timeline_entries: number;
  data_attributions: string[];
  attestation_sha256: string;
}

export interface RefugeStagingOption {
  staging_node_id: number;
  position: LatLon;
  distance_from_driver_m: number;
  legal_recovery_found: boolean;
  recovery_route: RouteAlternative | null;
}

export interface DiversionStagingPlan {
  driver_position: LatLon;
  dest_node: number;
  refuge_options_evaluated: number;
  best_recovery: RefugeStagingOption | null;
  options: RefugeStagingOption[];
}

export interface OfflineTileRoad {
  edge_id: number;
  name: string;
  class: string;
  is_tolled: boolean;
  is_bridge: boolean;
  coords: [number, number][];
}

export interface OfflineVectorTile {
  z: number;
  x: number;
  y: number;
  roads: OfflineTileRoad[];
}

export interface DepartureWindowCandidate {
  departure_epoch: number;
  local_hhmm: string;
  chosen_route_id: string;
  chosen_label: string;
  p50_sec: number;
  p90_sec: number;
  toll_cents: number;
  missed_arrival_prob: number;
  composite_utility: number;
  meets_sla: boolean;
}

export interface DepartureAdvisorReport {
  nominal_departure_epoch: number;
  recommended_departure_epoch: number;
  recommended_hhmm: string;
  toll_saved_cents: number;
  p90_time_saved_sec: number;
  sla_threshold_prob: number;
  recommendation_reason: string;
  candidates: DepartureWindowCandidate[];
}
