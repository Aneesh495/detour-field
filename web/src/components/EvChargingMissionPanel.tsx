import React, { useState } from "react";
import { queryEnergyReserve } from "../api";
import type { EnergyReserveAudit, RouteAlternative, TravelConstraints } from "../types";

interface EvChargingMissionPanelProps {
  originNode: number;
  destNode: number;
  constraints: TravelConstraints;
  selectedRoute: RouteAlternative | null;
}

export const EvChargingMissionPanel: React.FC<EvChargingMissionPanelProps> = ({
  originNode,
  destNode,
  constraints,
  selectedRoute,
}) => {
  const [startKwh, setStartKwh] = useState(52);
  const [minReserveKwh, setMinReserveKwh] = useState(12);
  const [ambientC, setAmbientC] = useState(4);
  const [audit, setAudit] = useState<EnergyReserveAudit | null>(null);
  const [loading, setLoading] = useState(false);

  const runMission = async () => {
    setLoading(true);
    try {
      const res = await queryEnergyReserve({
        origin_node: originNode,
        dest_node: destNode,
        constraints,
        starting_kwh: startKwh,
        min_reserve_kwh: minReserveKwh,
        temperature_c: ambientC,
      });
      setAudit(res);
    } finally {
      setLoading(false);
    }
  };

  return (
    <section className="card">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h3 style={{ margin: 0 }}>EV Thermal & SoC Reserve Planner</h3>
          <div className="muted" style={{ fontSize: 11 }}>
            Ambient HVAC load, hill regeneration & destination battery reserve check
          </div>
        </div>
        <button
          className="btn-secondary"
          type="button"
          disabled={loading}
          onClick={() => void runMission()}
        >
          {loading ? "Simulating..." : "Check Reserve"}
        </button>
      </div>

      <div className="grid-2" style={{ marginTop: 8 }}>
        <label className="muted" style={{ fontSize: 11 }}>
          Start Battery: {startKwh} kWh
          <input
            type="range"
            min={14}
            max={95}
            step={1}
            value={startKwh}
            onChange={(e) => setStartKwh(Number(e.target.value))}
          />
        </label>
        <label className="muted" style={{ fontSize: 11 }}>
          Ambient Temp: {ambientC} C
          <input
            type="range"
            min={-12}
            max={34}
            step={1}
            value={ambientC}
            onChange={(e) => setAmbientC(Number(e.target.value))}
          />
        </label>
      </div>

      <label className="muted" style={{ fontSize: 11, display: "block", marginTop: 4 }}>
        Min Reserve Floor: {minReserveKwh} kWh
        <input
          type="range"
          min={5}
          max={25}
          step={1}
          value={minReserveKwh}
          onChange={(e) => setMinReserveKwh(Number(e.target.value))}
        />
      </label>

      {audit ? (
        <div style={{ marginTop: 8 }}>
          <div className="row" style={{ justifyContent: "space-between", marginBottom: 6 }}>
            <span className="mono" style={{ fontSize: 11 }}>{audit.route_id}</span>
            <span className={`pill ${audit.reserve_margin_ok ? "ok" : "warn"}`}>
              {audit.reserve_margin_ok ? "Reserve Safe" : "Charging Required"}
            </span>
          </div>
          <div className="kpi-grid">
            <div className="kpi-box">
              <div className="kpi-label">Net Draw / Regen</div>
              <div className="kpi-val">
                {audit.net_energy_kwh.toFixed(2)} / -{audit.total_regen_kwh.toFixed(2)} kWh
              </div>
            </div>
            <div className="kpi-box">
              <div className="kpi-label">Ending Reserve</div>
              <div className="kpi-val">
                {audit.ending_battery_kwh.toFixed(2)} kWh ({audit.total_hvac_kwh.toFixed(2)} HVAC)
              </div>
            </div>
          </div>
        </div>
      ) : (
        selectedRoute && (
          <div className="muted" style={{ fontSize: 11, marginTop: 6 }}>
            Selected corridor baseline draw: {(selectedRoute.total_energy_wh / 1000).toFixed(2)} kWh before cold-weather HVAC adjustment.
          </div>
        )
      )}
    </section>
  );
};
