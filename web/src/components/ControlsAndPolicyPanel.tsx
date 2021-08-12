import React, { useState } from "react";
import type { RegionalLandmark, TravelConstraints } from "../types";

interface ControlsAndPolicyPanelProps {
  landmarks: RegionalLandmark[];
  originNode: number;
  destNode: number;
  onChangeOrigin: (nodeId: number) => void;
  onChangeDest: (nodeId: number) => void;
  constraints: TravelConstraints;
  onChangeConstraints: (next: TravelConstraints) => void;
  vehiclePresetKey: "ev" | "wheelchair" | "truck";
  onChangeVehiclePreset: (key: "ev" | "wheelchair" | "truck") => void;
  offlineMode: boolean;
  onToggleOffline: (val: boolean) => void;
  speedMps: number;
  onChangeSpeedMps: (val: number) => void;
  onInjectFeed: (wzdxJson: unknown) => Promise<void>;
  onPurgePrivacy: () => Promise<void>;
}

export const ControlsAndPolicyPanel: React.FC<ControlsAndPolicyPanelProps> = ({
  landmarks,
  originNode,
  destNode,
  onChangeOrigin,
  onChangeDest,
  constraints,
  onChangeConstraints,
  vehiclePresetKey,
  onChangeVehiclePreset,
  offlineMode,
  onToggleOffline,
  speedMps,
  onChangeSpeedMps,
  onInjectFeed,
  onPurgePrivacy,
}) => {
  const [feedText, setFeedText] = useState("");
  const budgetMin = constraints.desired_arrival_epoch
    ? Math.round((constraints.desired_arrival_epoch - constraints.departure_epoch) / 60)
    : 20;

  const sampleEnforcementTest = () => {
    const bad = {
      road_event_feed_info: { publisher: "AdHoc", update_date: "2026-01-15T15:00:00Z", version: "4.2" },
      features: [
        {
          id: "illegal-trap-1",
          type: "Feature",
          geometry: { type: "Point", coordinates: [-122.256, 47.641] },
          properties: { speed_trap: true, core_details: { road_names: ["SR 520"] } },
        },
      ],
    };
    setFeedText(JSON.stringify(bad, null, 2));
    void onInjectFeed(bad);
  };

  const sampleClosureTest = () => {
    const good = {
      road_event_feed_info: {
        publisher: "Washington State DOT IT",
        update_date: "2026-01-15T14:55:00Z",
        version: "4.2",
      },
      features: [
        {
          id: "wsdot-sr520-emergency-close",
          type: "Feature",
          geometry: { type: "Point", coordinates: [-122.256, 47.641] },
          properties: {
            core_details: {
              event_type: "work-zone",
              road_names: ["SR 520 Bridge"],
              direction: "eastbound",
              description: "Official full bridge closure for drawspan maintenance",
            },
            vehicle_impact: "all-lanes-closed",
            start_date: "2026-01-15T14:00:00Z",
            end_date: "2026-01-15T23:00:00Z",
          },
        },
      ],
    };
    setFeedText(JSON.stringify(good, null, 2));
    void onInjectFeed(good);
  };

  return (
    <>
      <div className="card">
        <h3>Endpoints &amp; Arrival Target</h3>
        <label>Origin</label>
        <select value={originNode} onChange={(e) => onChangeOrigin(Number(e.target.value))}>
          {landmarks.map((lm) => (
            <option key={lm.id} value={lm.node_id}>
              {lm.label}
            </option>
          ))}
        </select>

        <label style={{ marginTop: 8 }}>Destination</label>
        <select value={destNode} onChange={(e) => onChangeDest(Number(e.target.value))}>
          {landmarks.map((lm) => (
            <option key={lm.id} value={lm.node_id}>
              {lm.label}
            </option>
          ))}
        </select>

        <div className="grid-2" style={{ marginTop: 8 }}>
          <div>
            <label>Arrival Budget (min)</label>
            <input
              type="number"
              min={5}
              max={120}
              value={budgetMin}
              onChange={(e) =>
                onChangeConstraints({
                  ...constraints,
                  desired_arrival_epoch: constraints.departure_epoch + Number(e.target.value) * 60,
                })
              }
            />
          </div>
          <div>
            <label>Max Toll Cap ($)</label>
            <input
              type="number"
              min={0}
              step={0.5}
              value={constraints.max_toll_cents === null ? "" : constraints.max_toll_cents / 100}
              placeholder="No cap"
              onChange={(e) =>
                onChangeConstraints({
                  ...constraints,
                  max_toll_cents:
                    e.target.value === "" ? null : Math.round(Number(e.target.value) * 100),
                })
              }
            />
          </div>
        </div>
      </div>

      <div className="card">
        <h3>Vehicle, Accessibility &amp; Cost Weights</h3>
        <label>Vehicle Profile</label>
        <select
          value={vehiclePresetKey}
          onChange={(e) => onChangeVehiclePreset(e.target.value as "ev" | "wheelchair" | "truck")}
        >
          <option value="ev">Passenger EV (2-axle, 1.55m)</option>
          <option value="wheelchair">Wheelchair Accessible Van (max grade 8.5%)</option>
          <option value="truck">Freight 3-Axle Box Truck (3.85m, 14.5t)</option>
        </select>

        <div className="row" style={{ marginTop: 8, justifyContent: "space-between" }}>
          <label style={{ display: "flex", gap: 6, alignItems: "center", margin: 0 }}>
            <input
              type="checkbox"
              checked={constraints.vehicle.has_toll_transponder}
              onChange={(e) =>
                onChangeConstraints({
                  ...constraints,
                  vehicle: { ...constraints.vehicle, has_toll_transponder: e.target.checked },
                })
              }
            />
            Toll Transponder
          </label>
          <label style={{ display: "flex", gap: 6, alignItems: "center", margin: 0 }}>
            <input
              type="checkbox"
              checked={constraints.avoid_ferries}
              onChange={(e) =>
                onChangeConstraints({ ...constraints, avoid_ferries: e.target.checked })
              }
            />
            Avoid Ferries
          </label>
        </div>

        <label style={{ marginTop: 8 }}>
          Toll Sensitivity ({constraints.toll_weight.toFixed(2)})
        </label>
        <input
          type="range"
          min={0}
          max={2}
          step={0.05}
          value={constraints.toll_weight}
          onChange={(e) =>
            onChangeConstraints({ ...constraints, toll_weight: Number(e.target.value) })
          }
        />

        <label>Missed-Arrival Risk Weight ({constraints.risk_weight.toFixed(2)})</label>
        <input
          type="range"
          min={0}
          max={3}
          step={0.1}
          value={constraints.risk_weight}
          onChange={(e) =>
            onChangeConstraints({ ...constraints, risk_weight: Number(e.target.value) })
          }
        />
      </div>

      <div className="card">
        <h3>Safety, Offline &amp; Privacy Controls</h3>
        <div className="row" style={{ justifyContent: "space-between", marginBottom: 6 }}>
          <label style={{ display: "flex", gap: 6, alignItems: "center", margin: 0 }}>
            <input
              type="checkbox"
              checked={offlineMode}
              onChange={(e) => onToggleOffline(e.target.checked)}
            />
            Offline Tile &amp; Cue Fallback
          </label>
          <span className="mono">{Math.round(speedMps * 2.237)} mph</span>
        </div>
        <label>Simulated Speed (triggers High-Speed HUD &ge; 54 mph)</label>
        <input
          type="range"
          min={5}
          max={32}
          step={1}
          value={speedMps}
          onChange={(e) => onChangeSpeedMps(Number(e.target.value))}
        />

        <div className="row" style={{ marginTop: 8 }}>
          <button className="danger" onClick={() => void onPurgePrivacy()}>
            Purge Local GPS &amp; Timeline
          </button>
        </div>
      </div>

      <div className="card">
        <h3>Lawful Feed Policy Tester</h3>
        <div className="row" style={{ marginBottom: 6 }}>
          <button onClick={sampleClosureTest}>Inject WZDX Closure</button>
          <button className="danger" onClick={sampleEnforcementTest}>
            Test Enforcement Reject
          </button>
        </div>
        {feedText && (
          <textarea
            rows={4}
            value={feedText}
            onChange={(e) => setFeedText(e.target.value)}
            className="mono"
            style={{ fontSize: 10 }}
          />
        )}
      </div>
    </>
  );
};
