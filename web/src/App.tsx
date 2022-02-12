import React, { useCallback, useEffect, useState } from "react";
import {
  ApiClientError,
  fetchAlternationDemo,
  fetchHealth,
  fetchRegion,
  ingestFeed,
  probeOffRoute,
  purgePrivacy,
  queryRoutes,
  queryWhatIfSweep,
  runReplay,
  vehiclePreset,
} from "./api";
import { AccessibilityAuditPanel } from "./components/AccessibilityAuditPanel";
import { BridgeClearancePanel } from "./components/BridgeClearancePanel";
import { BrierCalibrationPanel } from "./components/BrierCalibrationPanel";
import { CalibrationAndBaselinesPanel } from "./components/CalibrationAndBaselinesPanel";
import { ComplianceAttestationPanel } from "./components/ComplianceAttestationPanel";
import { ControlsAndPolicyPanel } from "./components/ControlsAndPolicyPanel";
import { CorridorLosPanel } from "./components/CorridorLosPanel";
import { CorridorPresetsModal } from "./components/CorridorPresetsModal";
import { CorridorShockwavePanel } from "./components/CorridorShockwavePanel";
import { DepartureAdvisorBadge } from "./components/DepartureAdvisorBadge";
import { DepartureWhatIfPanel } from "./components/DepartureWhatIfPanel";
import { ElasticityCurvePanel } from "./components/ElasticityCurvePanel";
import { ElevationAndEnergyPanel } from "./components/ElevationAndEnergyPanel";
import { EnvelopeComparePanel } from "./components/EnvelopeComparePanel";
import { EvChargingMissionPanel } from "./components/EvChargingMissionPanel";
import { FactorAttributionPanel } from "./components/FactorAttributionPanel";
import { GraphDiagnosticsPanel } from "./components/GraphDiagnosticsPanel";
import { GuidanceHudOverlay } from "./components/GuidanceHudOverlay";
import { IsochroneOverlayPanel } from "./components/IsochroneOverlayPanel";
import { JunctionSweptPathPanel } from "./components/JunctionSweptPathPanel";
import { ManeuverSheet } from "./components/ManeuverSheet";
import { MapCanvas } from "./components/MapCanvas";
import { OdMatrixExplorerPanel } from "./components/OdMatrixExplorerPanel";
import { OfflineMvtInspector } from "./components/OfflineMvtInspector";
import { OverlayDiffInspector } from "./components/OverlayDiffInspector";
import { PolicyAuditAndPrivacyPanel } from "./components/PolicyAuditAndPrivacyPanel";
import { RecoveryStagingPanel } from "./components/RecoveryStagingPanel";
import { ReplayPanel } from "./components/ReplayPanel";
import { ResilienceMatrixPanel } from "./components/ResilienceMatrixPanel";
import { RouteComparisonPanel } from "./components/RouteComparisonPanel";
import { StormAndTidalPanel } from "./components/StormAndTidalPanel";
import { TariffAndFerryPanel } from "./components/TariffAndFerryPanel";
import { TileAndCacheInspector } from "./components/TileAndCacheInspector";
import { TollFrontierPanel } from "./components/TollFrontierPanel";
import { WaypointPlannerPanel } from "./components/WaypointPlannerPanel";
import { useNavigationTelemetry } from "./hooks/useNavigationTelemetry";
import type {
  BoundaryAlternationDemo,
  CausalReplayReport,
  HealthResponse,
  IsochroneResult,
  LatLon,
  RegionSummary,
  RegionalScenarioPreset,
  RouteQueryResponse,
  TravelConstraints,
  WhatIfPoint,
} from "./types";

const MIN_DEP_EPOCH = 1_768_483_800; // 05:30 PST
const MAX_DEP_EPOCH = 1_768_498_200; // 09:30 PST
const INITIAL_DEP_EPOCH = 1_768_488_000; // 06:40 PST (before 07:00 toll & WZDX boundary)

export const App: React.FC = () => {
  const [region, setRegion] = useState<RegionSummary | null>(null);
  const [health, setHealth] = useState<HealthResponse | null>(null);
  const [originNode, setOriginNode] = useState<number>(0);
  const [destNode, setDestNode] = useState<number>(6);
  const [waypointNodes, setWaypointNodes] = useState<number[]>([]);
  const [isochrone, setIsochrone] = useState<IsochroneResult | null>(null);
  const [rightTab, setRightTab] = useState<"routes" | "waypoints" | "calibration" | "tariffs" | "audit" | "network">("routes");
  const [vehicleKey, setVehicleKey] = useState<"ev" | "wheelchair" | "truck">("ev");
  const [constraints, setConstraints] = useState<TravelConstraints>(() => ({
    departure_epoch: INITIAL_DEP_EPOCH,
    desired_arrival_epoch: INITIAL_DEP_EPOCH + 1100,
    max_toll_cents: null,
    avoid_ferries: false,
    avoid_unpaved: true,
    time_weight: 1.0,
    toll_weight: 0.35,
    risk_weight: 1.8,
    energy_weight: 0.08,
    risk_quantile: 0.9,
    max_missed_arrival_prob: null,
    vehicle: vehiclePreset("ev"),
  }));
  const [offlineMode, setOfflineMode] = useState(false);
  const [speedMps, setSpeedMps] = useState(16);
  const [routeRes, setRouteRes] = useState<RouteQueryResponse | null>(null);
  const [selectedRouteId, setSelectedRouteId] = useState<string | null>(null);
  const [sweepPoints, setSweepPoints] = useState<WhatIfPoint[]>([]);
  const [demo, setDemo] = useState<BoundaryAlternationDemo | null>(null);
  const [replay, setReplay] = useState<CausalReplayReport | null>(null);
  const [replayPos, setReplayPos] = useState<LatLon | null>(null);
  const [statusBanner, setStatusBanner] = useState<string | null>(null);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);
  const telemetry = useNavigationTelemetry(
    originNode,
    destNode,
    constraints,
    routeRes?.overlay_revision.overlay_revision_sha256 ?? "init"
  );

  const refreshHealth = useCallback(async () => {
    try {
      const h = await fetchHealth();
      setHealth(h);
    } catch {
      // ignore background health error
    }
  }, []);

  useEffect(() => {
    (async () => {
      try {
        const reg = await fetchRegion();
        setRegion(reg);
        const orig = reg.landmarks.find((l) => l.id === "downtown-seattle")?.node_id ?? 0;
        const dst = reg.landmarks.find((l) => l.id === "bellevue-dt")?.node_id ?? 6;
        setOriginNode(orig);
        setDestNode(dst);
        await refreshHealth();
      } catch (err) {
        setErrorBanner(err instanceof Error ? err.message : String(err));
      }
    })();
  }, [refreshHealth]);

  const executeRouteQuery = useCallback(async () => {
    if (!region || originNode === destNode) return;
    try {
      setErrorBanner(null);
      const res = await queryRoutes({
        origin_node: originNode,
        dest_node: destNode,
        constraints,
        current_speed_mps: speedMps,
        offline_mode: offlineMode,
      });
      setRouteRes(res);
      setSelectedRouteId(res.plan.alternatives[0]?.route_id ?? null);
      await refreshHealth();
    } catch (err) {
      if (err instanceof ApiClientError) {
        setErrorBanner(`[${err.code}] ${err.message}${err.hint ? ` (${err.hint})` : ""}`);
      } else {
        setErrorBanner(err instanceof Error ? err.message : String(err));
      }
    }
  }, [region, originNode, destNode, constraints, speedMps, offlineMode, refreshHealth]);

  useEffect(() => {
    void executeRouteQuery();
  }, [executeRouteQuery]);

  useEffect(() => {
    if (!region || originNode === destNode) return;
    (async () => {
      try {
        const sw = await queryWhatIfSweep({
          origin_node: originNode,
          dest_node: destNode,
          base_constraints: constraints,
          start_epoch: MIN_DEP_EPOCH,
          end_epoch: MAX_DEP_EPOCH,
          step_sec: 900,
        });
        setSweepPoints(sw.points);
      } catch {
        // sweep optional
      }
    })();
  }, [region, originNode, destNode, constraints.toll_weight, constraints.risk_weight, constraints.max_toll_cents, constraints.vehicle]);

  const handleChangeDeparture = (nextDep: number) => {
    const budget = constraints.desired_arrival_epoch
      ? Math.max(300, constraints.desired_arrival_epoch - constraints.departure_epoch)
      : 1100;
    setConstraints((prev) => ({
      ...prev,
      departure_epoch: nextDep,
      desired_arrival_epoch: nextDep + budget,
    }));
  };

  const handleVehiclePreset = (key: "ev" | "wheelchair" | "truck") => {
    setVehicleKey(key);
    setConstraints((prev) => ({ ...prev, vehicle: vehiclePreset(key) }));
  };

  const handleRunBoundaryDemo = async () => {
    try {
      setErrorBanner(null);
      const d = await fetchAlternationDemo();
      setDemo(d);
      setStatusBanner(
        `Boundary alternation verified: ${d.before_chosen_route_id} -> ${d.after_chosen_route_id} (closure safe: ${d.closure_never_traversed})`
      );
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    }
  };

  const handleStartReplay = async () => {
    try {
      setErrorBanner(null);
      const rep = await runReplay({
        origin_node: originNode,
        dest_node: destNode,
        constraints,
        scenario_idx: 0,
      });
      setReplay(rep);
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    }
  };

  const handleInjectFeed = async (wzdxJson: unknown) => {
    try {
      setErrorBanner(null);
      const res = await ingestFeed({
        source_id: "ui-feed-test",
        eval_epoch: constraints.departure_epoch,
        wzdx_geojson: wzdxJson,
      });
      setStatusBanner(`Accepted ${res.accepted_events} lawful overlay event(s).`);
      await executeRouteQuery();
    } catch (err) {
      if (err instanceof ApiClientError) {
        setErrorBanner(`Policy rejected feed [${err.code}]: ${err.message}`);
      } else {
        setErrorBanner(err instanceof Error ? err.message : String(err));
      }
    }
  };

  const handlePurgePrivacy = async () => {
    const res = await purgePrivacy();
    setStatusBanner(
      `Purged ${res.purged_timeline_entries} timeline record(s); GPS buffer length ${res.gps_ring_len_after}.`
    );
    await refreshHealth();
  };

  const handleProbeOffRoute = async (pos: LatLon) => {
    try {
      const res = await probeOffRoute({
        origin_node: originNode,
        dest_node: destNode,
        lat: pos.lat,
        lon: pos.lon,
        constraints,
      });
      setStatusBanner(
        res.status.off_route_detected
          ? `Off-route (${Math.round(res.status.deviation_meters)}m) snapped to recovery node ${res.status.recovery_origin_node}`
          : `Vehicle within corridor (${Math.round(res.status.deviation_meters)}m)`
      );
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div className="app-shell">
      <header className="topbar">
        <div className="brand">
          <span className="brand-dot" />
          <span>Detour Field</span>
          <span className="muted" style={{ fontWeight: 400, fontSize: 12 }}>
            {region?.region_name ?? "Loading regional pack..."}
          </span>
        </div>
        <div className="status-strip">
          {routeRes && (
            <span className={`pill ${routeRes.cache_hit ? "ok" : ""}`}>
              {routeRes.cache_hit ? "Cache Hit" : "Fresh Search"} ({routeRes.plan.expansions_used} exp)
            </span>
          )}
          <span className={`pill ${offlineMode ? "warn" : "ok"}`}>
            {routeRes?.degraded_mode ?? health?.degraded_mode ?? "Nominal"}
          </span>
          {health && (
            <span className="pill">
              GPS Ring: {health.gps_ring_len}/{health.gps_ring_capacity} | Timeline: {health.timeline_entries}
            </span>
          )}
          <span className="pill muted">ODbL + WZDx CC0</span>
        </div>
      </header>

      <div className="workspace-grid">
        <aside className="sidebar">
          {errorBanner && <div className="error-banner">{errorBanner}</div>}
          {statusBanner && (
            <div className="card" style={{ borderColor: "#10b981", color: "#6ee7b7" }}>
              {statusBanner}
            </div>
          )}
          <ControlsAndPolicyPanel
            landmarks={region?.landmarks ?? []}
            originNode={originNode}
            destNode={destNode}
            onChangeOrigin={setOriginNode}
            onChangeDest={setDestNode}
            constraints={constraints}
            onChangeConstraints={setConstraints}
            vehiclePresetKey={vehicleKey}
            onChangeVehiclePreset={handleVehiclePreset}
            offlineMode={offlineMode}
            onToggleOffline={setOfflineMode}
            speedMps={speedMps}
            onChangeSpeedMps={setSpeedMps}
            onInjectFeed={handleInjectFeed}
            onPurgePrivacy={handlePurgePrivacy}
          />
          <ReplayPanel
            replay={replay}
            onStartReplay={() => void handleStartReplay()}
            onTickPosition={setReplayPos}
          />
        </aside>

        <main className="center-stage">
          <MapCanvas
            region={region}
            alternatives={routeRes?.plan.alternatives ?? []}
            selectedRouteId={selectedRouteId}
            activeOverlays={routeRes?.overlay_revision.active_overlays ?? []}
            originNode={originNode}
            destNode={destNode}
            waypointNodes={waypointNodes}
            isochrone={isochrone}
            replayPos={replayPos}
            navCues={routeRes?.nav_cues ?? null}
            offlineMode={offlineMode}
            onSelectLandmarkNode={(nid, role) =>
              role === "origin" ? setOriginNode(nid) : setDestNode(nid)
            }
            onProbeOffRoute={(pos) => void handleProbeOffRoute(pos)}
          />
          <section className="bottom-deck">
            <DepartureWhatIfPanel
              departureEpoch={constraints.departure_epoch}
              minEpoch={MIN_DEP_EPOCH}
              maxEpoch={MAX_DEP_EPOCH}
              onChangeDeparture={handleChangeDeparture}
              sweepPoints={sweepPoints}
              demo={demo}
              onRunBoundaryDemo={() => void handleRunBoundaryDemo()}
            />
          </section>
        </main>

        <aside className="right-panel">
          <div className="row" style={{ flexWrap: "wrap", gap: 4 }}>
            {(
              [
                ["routes", "Routes"],
                ["waypoints", "Waypoints"],
                ["calibration", "Baselines"],
                ["tariffs", "Tariffs"],
                ["network", "Isochrone"],
                ["audit", "Audit & Tiles"],
              ] as const
            ).map(([key, label]) => (
              <button
                key={key}
                className={rightTab === key ? "primary" : ""}
                onClick={() => setRightTab(key)}
                style={{ padding: "4px 8px", fontSize: 11 }}
              >
                {label}
              </button>
            ))}
          </div>

          {rightTab === "routes" && (
            <>
              <RouteComparisonPanel
                alternatives={routeRes?.plan.alternatives ?? []}
                baseline={routeRes?.plan.point_estimate_baseline ?? null}
                selectedRouteId={selectedRouteId}
                onSelectRoute={setSelectedRouteId}
                navCues={routeRes?.nav_cues ?? null}
              />
              <FactorAttributionPanel
                originNode={originNode}
                destNode={destNode}
                constraints={constraints}
                triggerKey={routeRes?.overlay_revision.overlay_revision_sha256 ?? "init"}
              />
              <DepartureAdvisorBadge
                originNode={originNode}
                destNode={destNode}
                constraints={constraints}
              />
              <ElevationAndEnergyPanel
                region={region}
                selectedRoute={
                  routeRes?.plan.alternatives.find((a) => a.route_id === selectedRouteId) ??
                  routeRes?.plan.alternatives[0] ??
                  null
                }
                vehicle={constraints.vehicle}
              />
              <EnvelopeComparePanel
                alternatives={routeRes?.plan.alternatives ?? []}
                diversity={telemetry.diversity}
              />
              <EvChargingMissionPanel
                originNode={originNode}
                destNode={destNode}
                constraints={constraints}
                selectedRoute={
                  routeRes?.plan.alternatives.find((a) => a.route_id === selectedRouteId) ??
                  routeRes?.plan.alternatives[0] ??
                  null
                }
              />
              <CorridorPresetsModal
                landmarks={region?.landmarks ?? []}
                onApplyPreset={(p: RegionalScenarioPreset) => {
                  const o = region?.landmarks.find((l) => l.id === p.origin_landmark_id)?.node_id;
                  const d = region?.landmarks.find((l) => l.id === p.dest_landmark_id)?.node_id;
                  if (o !== undefined) setOriginNode(o);
                  if (d !== undefined) setDestNode(d);
                  const vk = p.vehicle_kind === "wheelchair" || p.vehicle_kind === "truck" ? p.vehicle_kind : "ev";
                  setVehicleKey(vk);
                  setConstraints((prev) => ({
                    ...prev,
                    departure_epoch: p.departure_epoch,
                    desired_arrival_epoch: p.departure_epoch + p.desired_budget_sec,
                    vehicle: vehiclePreset(vk),
                  }));
                  setStatusBanner(`Applied scenario preset: ${p.title}`);
                }}
              />
            </>
          )}

          {rightTab === "waypoints" && (
            <>
              <WaypointPlannerPanel
                landmarks={region?.landmarks ?? []}
                originNode={originNode}
                destNode={destNode}
                constraints={constraints}
                onWaypointsChange={setWaypointNodes}
              />
              <GuidanceHudOverlay
                originNode={originNode}
                destNode={destNode}
                constraints={constraints}
                currentPos={replayPos}
                speedMps={speedMps}
              />
              <RecoveryStagingPanel
                destNode={destNode}
                constraints={constraints}
                currentPos={replayPos}
              />
              <ManeuverSheet
                alternatives={routeRes?.plan.alternatives ?? []}
                selectedRoute={
                  routeRes?.plan.alternatives.find((a) => a.route_id === selectedRouteId) ??
                  routeRes?.plan.alternatives[0] ??
                  null
                }
                navCues={routeRes?.nav_cues ?? null}
              />
            </>
          )}

          {rightTab === "calibration" && (
            <>
              <CalibrationAndBaselinesPanel
                originNode={originNode}
                destNode={destNode}
                departureEpoch={constraints.departure_epoch}
                selectedRoute={
                  routeRes?.plan.alternatives.find((a) => a.route_id === selectedRouteId) ??
                  routeRes?.plan.alternatives[0] ??
                  null
                }
              />
              <BrierCalibrationPanel />
              <ElasticityCurvePanel
                originNode={originNode}
                destNode={destNode}
                constraints={constraints}
              />
              <StormAndTidalPanel
                departureEpoch={constraints.departure_epoch}
                onOverlaysUpdated={() => void executeRouteQuery()}
              />
              <CorridorShockwavePanel />
            </>
          )}

          {rightTab === "tariffs" && (
            <>
              <TariffAndFerryPanel
                departureEpoch={constraints.departure_epoch}
                vehicle={constraints.vehicle}
              />
              <TollFrontierPanel
                originNode={originNode}
                destNode={destNode}
                constraints={constraints}
              />
              <BridgeClearancePanel
                originNode={originNode}
                destNode={destNode}
                constraints={constraints}
              />
              <AccessibilityAuditPanel
                originNode={originNode}
                destNode={destNode}
                constraints={constraints}
              />
            </>
          )}

          {rightTab === "network" && (
            <>
              <IsochroneOverlayPanel
                originNode={originNode}
                constraints={constraints}
                onIsochroneComputed={setIsochrone}
              />
              <ResilienceMatrixPanel
                originNode={originNode}
                destNode={destNode}
                departureEpoch={constraints.departure_epoch}
              />
              <CorridorLosPanel />
              <OdMatrixExplorerPanel departureEpoch={constraints.departure_epoch} />
              <JunctionSweptPathPanel />
              <GraphDiagnosticsPanel />
            </>
          )}

          {rightTab === "audit" && (
            <>
              <ComplianceAttestationPanel
                attestation={telemetry.attestation}
                diversity={telemetry.diversity}
                refreshing={telemetry.refreshing}
                onRefresh={() => void telemetry.refreshAll()}
              />
              <PolicyAuditAndPrivacyPanel />
              <OverlayDiffInspector
                originNode={originNode}
                destNode={destNode}
                constraints={constraints}
              />
              <TileAndCacheInspector
                region={region}
                health={health}
                overlayRevision={routeRes?.overlay_revision ?? null}
                offlineMode={offlineMode}
              />
              <OfflineMvtInspector region={region} />
            </>
          )}
        </aside>
      </div>
    </div>
  );
};
