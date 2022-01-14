import React, { useEffect, useState } from "react";
import { fetchScenarioPresets } from "../api";
import type { RegionalLandmark, RegionalScenarioPreset } from "../types";
import { formatPacificTime } from "../utils/formatting";

interface CorridorPresetsModalProps {
  landmarks: RegionalLandmark[];
  onApplyPreset: (preset: RegionalScenarioPreset) => void;
}

export const CorridorPresetsModal: React.FC<CorridorPresetsModalProps> = ({
  landmarks,
  onApplyPreset,
}) => {
  const [presets, setPresets] = useState<RegionalScenarioPreset[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);

  useEffect(() => {
    fetchScenarioPresets()
      .then((list) => setPresets(list))
      .catch(() => setPresets([]));
  }, []);

  const landmarkLabel = (id: string) =>
    landmarks.find((l) => l.id === id)?.label ?? id;

  return (
    <section className="card">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h3 style={{ margin: 0 }}>Curated Regional Scenarios</h3>
          <div className="muted" style={{ fontSize: 11 }}>
            One-click Corridor, Disability, Freight & Boundary Presets
          </div>
        </div>
        <span className="pill">{presets.length} presets</span>
      </div>

      <div style={{ display: "grid", gap: 6, marginTop: 8 }}>
        {presets.map((p) => {
          const active = selectedId === p.preset_id;
          return (
            <div
              key={p.preset_id}
              className={`subcard ${active ? "selected" : ""}`}
              style={{
                borderColor: active ? "var(--accent)" : undefined,
                cursor: "pointer",
              }}
              onClick={() => {
                setSelectedId(p.preset_id);
                onApplyPreset(p);
              }}
            >
              <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
                <strong style={{ fontSize: 12 }}>{p.title}</strong>
                <span className="pill">{p.vehicle_kind}</span>
              </div>
              <div className="muted" style={{ fontSize: 11, marginTop: 2 }}>
                {p.summary}
              </div>
              <div className="metric-row muted" style={{ marginTop: 4 }}>
                <span>
                  {landmarkLabel(p.origin_landmark_id)} -&gt; {landmarkLabel(p.dest_landmark_id)}
                </span>
                <span>
                  {formatPacificTime(p.departure_epoch)} | {(p.desired_budget_sec / 60).toFixed(0)}m
                </span>
              </div>
            </div>
          );
        })}
      </div>
    </section>
  );
};
