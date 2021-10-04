import React, { useState } from "react";
import { simulateStorm } from "../api";

interface StormAndTidalPanelProps {
  departureEpoch: number;
  onOverlaysUpdated: () => void;
}

export const StormAndTidalPanel: React.FC<StormAndTidalPanelProps> = ({
  departureEpoch,
  onOverlaysUpdated,
}) => {
  const [windMph, setWindMph] = useState(42);
  const [rainMmHr, setRainMmHr] = useState(14);
  const [resultMsg, setResultMsg] = useState<string | null>(null);

  const runStorm = async () => {
    const res = await simulateStorm({
      scenario_id: "puget-storm-ui",
      wind_gust_mph: windMph,
      rainfall_mm_hr: rainMmHr,
      start_epoch: departureEpoch - 60,
      duration_sec: 7200,
    });
    setResultMsg(
      `Injected ${res.injected_events} weather advisories (active overlays: ${res.active_overlays}).`
    );
    onOverlaysUpdated();
  };

  return (
    <div className="card">
      <h3>Weather Hazard &amp; Tidal Control</h3>
      <label>Bridge Wind Gust ({windMph} mph; closes floating bridge &ge; 55 mph)</label>
      <input
        type="range"
        min={15}
        max={75}
        step={1}
        value={windMph}
        onChange={(e) => setWindMph(Number(e.target.value))}
      />

      <label style={{ marginTop: 6 }}>Valley Rainfall ({rainMmHr} mm/hr; triggers flood &ge; 20 mm/hr)</label>
      <input
        type="range"
        min={0}
        max={45}
        step={1}
        value={rainMmHr}
        onChange={(e) => setRainMmHr(Number(e.target.value))}
      />

      <div className="row" style={{ marginTop: 8, justifyContent: "space-between" }}>
        <button className="primary" onClick={() => void runStorm()}>
          Apply Weather Overlay
        </button>
        <span className="muted" style={{ fontSize: 11 }}>
          I-5 Express NB: 11:15-23:00
        </span>
      </div>

      {resultMsg && (
        <div className="pill warn" style={{ marginTop: 8, display: "block" }}>
          {resultMsg}
        </div>
      )}
    </div>
  );
};
