import type {
  AuditAndPrivacyResponse,
  BoundaryAlternationDemo,
  BrierAndRocReport,
  BudgetCapFrontierPoint,
  CausalReplayReport,
  ComparativeAnalysisReport,
  CorridorTelemetryMetrics,
  CtmSimulationSummary,
  DepartureAdvisorReport,
  DiversionStagingPlan,
  EdgeVarianceContribution,
  ElasticitySweepReport,
  EnergyReserveAudit,
  GovernanceComplianceAttestation,
  GraphDiagnosticsReport,
  GuidanceStepSnapshot,
  HealthResponse,
  IsochroneResult,
  MultiDaySweepReport,
  MultiFactorDetourBreakdown,
  MultiStopResponse,
  NetworkJunctionSummary,
  NetworkResilienceMatrix,
  OdTravelTimeRow,
  OfflineVectorTile,
  OverlayRevisionDiff,
  RegionSummary,
  RegionalScenarioPreset,
  RouteAccessibilityAudit,
  RouteQueryResponse,
  RouteSimilarityMatrix,
  RoutingBenchmarkReport,
  StructureOperationalProfile,
  TariffCalcResponse,
  TravelConstraints,
  VehicleProfile,
  WhatIfPoint,
} from "./types";

export class ApiClientError extends Error {
  code: string;
  hint?: string;
  constructor(message: string, code = "unknown_error", hint?: string) {
    super(message);
    this.code = code;
    this.hint = hint;
  }
}

async function requestJson<T>(url: string, init?: RequestInit): Promise<T> {
  const res = await fetch(url, {
    headers: { "Content-Type": "application/json" },
    ...init,
  });
  const text = await res.text();
  const data = text ? JSON.parse(text) : {};
  if (!res.ok) {
    throw new ApiClientError(
      data.message || `HTTP ${res.status}`,
      data.code || "http_error",
      data.hint
    );
  }
  return data as T;
}

export function fetchHealth(): Promise<HealthResponse> {
  return requestJson("/api/v1/health");
}

export function fetchRegion(): Promise<RegionSummary> {
  return requestJson("/api/v1/region");
}

export function queryRoutes(payload: {
  origin_node: number;
  dest_node: number;
  constraints: TravelConstraints;
  current_speed_mps: number;
  offline_mode: boolean;
}): Promise<RouteQueryResponse> {
  return requestJson("/api/v1/route", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function queryWhatIfSweep(payload: {
  origin_node: number;
  dest_node: number;
  base_constraints: TravelConstraints;
  start_epoch: number;
  end_epoch: number;
  step_sec: number;
}): Promise<{ points: WhatIfPoint[] }> {
  return requestJson("/api/v1/whatif", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function fetchAlternationDemo(): Promise<BoundaryAlternationDemo> {
  return requestJson("/api/v1/demo/alternation");
}

export function runReplay(payload: {
  origin_node: number;
  dest_node: number;
  constraints: TravelConstraints;
  scenario_idx: number;
}): Promise<CausalReplayReport> {
  return requestJson("/api/v1/replay", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function ingestFeed(payload: {
  source_id: string;
  eval_epoch: number;
  wzdx_geojson: unknown;
}): Promise<{ accepted_events: number; overlay_revision: unknown }> {
  return requestJson("/api/v1/overlays/ingest", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function probeOffRoute(payload: {
  origin_node: number;
  dest_node: number;
  lat: number;
  lon: number;
  constraints: TravelConstraints;
}): Promise<{
  status: {
    off_route_detected: boolean;
    deviation_meters: number;
    recovery_origin_node: number | null;
  };
}> {
  return requestJson("/api/v1/offroute", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function purgePrivacy(): Promise<{
  purged_timeline_entries: number;
  gps_ring_len_after: number;
  total_purges: number;
}> {
  return requestJson("/api/v1/privacy/purge", { method: "POST" });
}

export function queryWaypoints(payload: {
  stops: number[];
  constraints: TravelConstraints;
}): Promise<MultiStopResponse> {
  return requestJson("/api/v1/waypoints", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function queryCalibration(payload: {
  origin_node: number;
  dest_node: number;
  departure_epoch: number;
}): Promise<ComparativeAnalysisReport> {
  return requestJson("/api/v1/calibration", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function simulateStorm(payload: {
  scenario_id: string;
  wind_gust_mph: number;
  rainfall_mm_hr: number;
  start_epoch: number;
  duration_sec: number;
}): Promise<{
  injected_events: number;
  active_overlays: number;
  overlay_revision_sha256: string;
}> {
  return requestJson("/api/v1/storms/simulate", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function querySensitivity(payload: {
  edge_ids: number[];
  eval_epoch: number;
}): Promise<{ contributions: EdgeVarianceContribution[] }> {
  return requestJson("/api/v1/sensitivity", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function fetchAuditAndPrivacy(): Promise<AuditAndPrivacyResponse> {
  return requestJson("/api/v1/audit");
}

export function calculateTariff(payload: {
  facility_id: string;
  epoch_sec: number;
  vehicle: VehicleProfile;
}): Promise<TariffCalcResponse> {
  return requestJson("/api/v1/tariffs/calculate", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function queryIsochrone(payload: {
  origin_node: number;
  max_budget_sec: number;
  band_step_sec: number;
  constraints: TravelConstraints;
}): Promise<IsochroneResult> {
  return requestJson("/api/v1/isochrone", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function queryElasticity(payload: {
  origin_node: number;
  dest_node: number;
  base_constraints: TravelConstraints;
}): Promise<ElasticitySweepReport> {
  return requestJson("/api/v1/elasticity", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function fetchGraphDiagnostics(): Promise<{
  diagnostics: GraphDiagnosticsReport;
  structures: StructureOperationalProfile[];
}> {
  return requestJson("/api/v1/graph/diagnostics");
}

export function queryEnergyReserve(payload: {
  origin_node: number;
  dest_node: number;
  constraints: TravelConstraints;
  starting_kwh: number;
  min_reserve_kwh: number;
  temperature_c: number;
}): Promise<EnergyReserveAudit> {
  return requestJson("/api/v1/energy/reserve", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function queryMultiDayEval(payload: {
  origin_node: number;
  dest_node: number;
  start_epoch: number;
  days: number;
}): Promise<MultiDaySweepReport> {
  return requestJson("/api/v1/multiday", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function fetchScenarioPresets(): Promise<RegionalScenarioPreset[]> {
  return requestJson("/api/v1/presets");
}

export function fetchResilienceMatrix(payload: {
  origin_node: number;
  dest_node: number;
  eval_epoch: number;
}): Promise<NetworkResilienceMatrix> {
  return requestJson("/api/v1/resilience/matrix", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function fetchAccessibilityAudit(payload: {
  origin_node: number;
  dest_node: number;
  constraints: TravelConstraints;
}): Promise<RouteAccessibilityAudit[]> {
  return requestJson("/api/v1/accessibility/audit", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function fetchExplainFactors(payload: {
  origin_node: number;
  dest_node: number;
  constraints: TravelConstraints;
}): Promise<MultiFactorDetourBreakdown[]> {
  return requestJson("/api/v1/explain/factors", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function fetchBrierDiagnostics(): Promise<{ report: BrierAndRocReport }> {
  return requestJson("/api/v1/diagnostics/brier");
}

export function fetchCorridorLos(): Promise<CorridorTelemetryMetrics[]> {
  return requestJson("/api/v1/corridors/los");
}

export function fetchTollBudgetSweep(payload: {
  origin_node: number;
  dest_node: number;
  constraints: TravelConstraints;
  caps_cents: number[];
}): Promise<BudgetCapFrontierPoint[]> {
  return requestJson("/api/v1/toll/budget-sweep", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function fetchRoutingBenchmark(): Promise<RoutingBenchmarkReport> {
  return requestJson("/api/v1/diagnostics/benchmark");
}

export function postGuidanceStep(payload: {
  origin_node: number;
  dest_node: number;
  constraints: TravelConstraints;
  lat: number;
  lon: number;
  speed_mps: number;
}): Promise<GuidanceStepSnapshot> {
  return requestJson("/api/v1/guidance/step", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function fetchOverlayDiff(payload: {
  from_epoch: number;
  to_epoch: number;
}): Promise<OverlayRevisionDiff> {
  return requestJson("/api/v1/overlays/diff", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function exportRoutesGeoJson(payload: {
  origin_node: number;
  dest_node: number;
  constraints: TravelConstraints;
  quantize_m?: number;
}): Promise<Record<string, unknown>> {
  return requestJson("/api/v1/export/geojson", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function fetchOdTable(payload: {
  departure_epoch: number;
}): Promise<OdTravelTimeRow[]> {
  return requestJson("/api/v1/od-table", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function runCtmSimulation(payload: {
  inflow_demand_vph: number;
  incident_capacity_factor: number;
  incident_steps?: number;
}): Promise<CtmSimulationSummary> {
  return requestJson("/api/v1/sim/ctm", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function fetchJunctionAudit(payload: {
  heavy_vehicle?: boolean;
}): Promise<NetworkJunctionSummary> {
  return requestJson("/api/v1/graph/junctions", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function fetchRouteDiversity(payload: {
  origin_node: number;
  dest_node: number;
  constraints: TravelConstraints;
}): Promise<RouteSimilarityMatrix> {
  return requestJson("/api/v1/route/diversity", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function fetchComplianceAttestation(): Promise<GovernanceComplianceAttestation> {
  return requestJson("/api/v1/audit/attestation");
}

export function fetchRecoveryStaging(payload: {
  lat: number;
  lon: number;
  dest_node: number;
  constraints: TravelConstraints;
  max_refuges?: number;
}): Promise<DiversionStagingPlan> {
  return requestJson("/api/v1/recovery/staging", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function fetchTile(z: number, x: number, y: number): Promise<OfflineVectorTile> {
  return requestJson(`/api/v1/tiles/${z}/${x}/${y}`);
}

export function adviseDepartureWindow(payload: {
  origin_node: number;
  dest_node: number;
  constraints: TravelConstraints;
  window_start_epoch: number;
  window_end_epoch: number;
  step_sec?: number;
  sla_max_miss_prob?: number;
}): Promise<DepartureAdvisorReport> {
  return requestJson("/api/v1/advise/departure", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function vehiclePreset(key: "ev" | "wheelchair" | "truck"): VehicleProfile {
  if (key === "wheelchair") {
    return {
      id: "wheelchair-accessible-van",
      class: "wheelchair_accessible_van",
      drivetrain: "hybrid",
      height_m: 2.45,
      width_m: 2.15,
      weight_tons: 3.1,
      mass_kg: 2800,
      drag_area_m2: 0.98,
      rolling_coeff: 0.013,
      powertrain_efficiency: 0.48,
      regen_efficiency: 0.35,
      has_toll_transponder: true,
      has_hov_eligibility: false,
      carries_hazmat: false,
      wheelchair_accessible_required: true,
      max_grade_percent: 8.5,
    };
  }
  if (key === "truck") {
    return {
      id: "freight-3axle",
      class: "light_truck3_axle",
      drivetrain: "ice_gasoline",
      height_m: 3.85,
      width_m: 2.5,
      weight_tons: 14.5,
      mass_kg: 13150,
      drag_area_m2: 3.4,
      rolling_coeff: 0.015,
      powertrain_efficiency: 0.34,
      regen_efficiency: 0.0,
      has_toll_transponder: true,
      has_hov_eligibility: false,
      carries_hazmat: false,
      wheelchair_accessible_required: false,
      max_grade_percent: 10.0,
    };
  }
  return {
    id: "passenger-ev-default",
    class: "passenger2_axle",
    drivetrain: "battery_ev",
    height_m: 1.55,
    width_m: 1.9,
    weight_tons: 2.1,
    mass_kg: 1950,
    drag_area_m2: 0.68,
    rolling_coeff: 0.011,
    powertrain_efficiency: 0.88,
    regen_efficiency: 0.62,
    has_toll_transponder: true,
    has_hov_eligibility: false,
    carries_hazmat: false,
    wheelchair_accessible_required: false,
    max_grade_percent: 20.0,
  };
}
