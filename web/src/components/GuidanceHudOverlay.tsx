import React, { useState } from "react";
import { postGuidanceStep } from "../api";
import type { GuidanceStepSnapshot, LatLon, TravelConstraints } from "../types";

interface GuidanceHudOverlayProps {
  originNode: number;
  destNode: number;
  constraints: TravelConstraints;
  currentPos: LatLon | null;
  speedMps: number;
}

export const GuidanceHudOverlay: React.FC<GuidanceHudOverlayProps> = ({
  originNode,
  destNode,
  constraints,
  currentPos,
  speedMps,
}) => {
  const [snap, setSnap] = useState<GuidanceStepSnapshot | null>(null);
  const [probeLat, setProbeLat] = useState<number>(currentPos?.lat ?? 47.6205);
  const [probeLon, setProbeLon] = useState<number>(currentPos?.lon ?? -122.3301);
  const [simSpeed, setSimSpeed] = useState<number>(speedMps);
  const [loading, setLoading] = useState(false);

  const runStep = async () => {
    setLoading(true);
    try {
      const res = await postGuidanceStep({
        origin_node: originNode,
        dest_node: destNode,
        constraints,
        lat: currentPos?.lat ?? probeLat,
        lon: currentPos?.lon ?? probeLon,
        speed_mps: simSpeed,
      });
      setSnap(res);
    } finally {
      setLoading(false);
    }
  };

  return (
    <section className="card">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h3 style={{ margin: 0 }}>Guidance Session & High-Speed HUD</h3>
          <div className="muted" style={{ fontSize: 11 }}>
            Progressive maneuver tiers & automatic simplified HUD above 24 m/s (54 mph)
          </div>
        </div>
        <button
          className="btn-secondary"
          type="button"
          disabled={loading}
          onClick={() => void runStep()}
        >
          {loading ? "Stepping..." : "Evaluate Ping"}
        </button>
      </div>

      <div className="grid-2" style={{ marginTop: 8 }}>
        <label className="muted" style={{ fontSize: 11 }}>
          Speed (m/s): {(simSpeed * 2.23694).toFixed(0)} mph
          <input
            type="range"
            min={5}
            max={34}
            step={1}
            value={simSpeed}
            onChange={(e) => setSimSpeed(Number(e.target.value))}
          />
        </label>
        <div className="row" style={{ gap: 6 }}>
          <input
            type="number"
            step="0.001"
            value={probeLat}
            onChange={(e) => setProbeLat(Number(e.target.value))}
            aria-label="Probe latitude"
            style={{ width: "50%" }}
          />
          <input
            type="number"
            step="0.001"
            value={probeLon}
            onChange={(e) => setProbeLon(Number(e.target.value))}
            aria-label="Probe longitude"
            style={{ width: "50%" }}
          />
        </div>
      </div>

      {snap && (
        <div
          className="subcard"
          style={{
            marginTop: 8,
            borderColor: snap.high_speed_hud_active ? "#f59e0b" : "var(--accent)",
            background: snap.high_speed_hud_active ? "#1c1917" : "#111b28",
          }}
        >
          <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
            <span className={`pill ${snap.high_speed_hud_active ? "warn" : "ok"}`}>
              {snap.high_speed_hud_active ? "HIGH-SPEED SIMPLIFIED HUD" : `Tier: ${snap.tier}`}
            </span>
            <span className="mono" style={{ fontSize: 11 }}>
              {Math.round(snap.distance_to_next_turn_m)}m to next maneuver
            </span>
          </div>
          <div style={{ fontSize: 14, fontWeight: 700, marginTop: 6 }}>
            {snap.primary_instruction}
          </div>
          <div className="muted" style={{ fontSize: 11, marginTop: 4 }}>
            Route legal: {snap.current_route_still_legal ? "Yes" : "Reroute Required"} | Edge cursor: #{snap.active_edge_idx} | Off-route debounce: {snap.off_route_debounce_count}
          </div>
        </div>
      )}
    </section>
  );
};
