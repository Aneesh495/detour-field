import React, { useState } from "react";
import { queryEnergyReserve, queryMultiDayEval } from "../api";
import type { EnergyReserveAudit, MultiDaySweepReport, TravelConstraints } from "../types";
import { formatCurrencyCents, formatDurationMin, formatPercent } from "../utils/formatting";

interface BridgeClearancePanelProps {
  originNode: number;
  destNode: number;
  constraints: TravelConstraints;
}

export const BridgeClearancePanel: React.FC<BridgeClearancePanelProps> = ({
  originNode,
  destNode,
  constraints,
}) => {
  const [tempC, setTempC] = useState(4);
  const [startingKwh, setStartingKwh] = useState(35);
  const [reserveAudit, setReserveAudit] = useState<EnergyReserveAudit | null>(null);
  const [multiDay, setMultiDay] = useState<MultiDaySweepReport | null>(null);

  const runReserve = async () => {
    const res = await queryEnergyReserve({
      origin_node: originNode,
      dest_node: destNode,
      constraints,
      starting_kwh: startingKwh,
      min_reserve_kwh: 10,
      temperature_c: tempC,
    });
    setReserveAudit(res);
  };

  const runMultiDay = async () => {
    const res = await queryMultiDayEval({
      origin_node: originNode,
      dest_node: destNode,
      start_epoch: constraints.departure_epoch,
      days: 7,
    });
    setMultiDay(res);
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
      <div className="card">
        <h3>Cold-Weather Energy &amp; Reserve Audit</h3>
        <div className="grid-2">
          <div>
            <label>Ambient Temp ({tempC} C)</label>
            <input
              type="range"
              min={-10}
              max={35}
              value={tempC}
              onChange={(e) => setTempC(Number(e.target.value))}
            />
          </div>
          <div>
            <label>Starting Battery (kWh)</label>
            <input
              type="number"
              min={5}
              max={120}
              value={startingKwh}
              onChange={(e) => setStartingKwh(Number(e.target.value))}
            />
          </div>
        </div>
        <button className="primary" style={{ marginTop: 8 }} onClick={() => void runReserve()}>
          Audit Energy Reserve
        </button>

        {reserveAudit && (
          <div style={{ marginTop: 8, fontSize: 11 }}>
            <div className="metric-row">
              <span>Net: {reserveAudit.net_energy_kwh.toFixed(2)} kWh</span>
              <span>Regen: {reserveAudit.total_regen_kwh.toFixed(2)} kWh</span>
              <span>HVAC: {reserveAudit.total_hvac_kwh.toFixed(2)} kWh</span>
            </div>
            <div className="metric-row">
              <span>Ending: {reserveAudit.ending_battery_kwh.toFixed(2)} kWh</span>
              <span>CO2: {reserveAudit.total_co2_kg.toFixed(2)} kg</span>
              <span className={`pill ${reserveAudit.reserve_margin_ok ? "ok" : "danger"}`}>
                {reserveAudit.reserve_margin_ok ? "Reserve OK" : "Low Reserve"}
              </span>
            </div>
          </div>
        )}
      </div>

      <div className="card">
        <div className="row" style={{ justifyContent: "space-between", marginBottom: 8 }}>
          <h3 style={{ margin: 0 }}>7-Day Longitudinal Sweep</h3>
          <button className="primary" onClick={() => void runMultiDay()}>
            Run 7-Day Eval
          </button>
        </div>

        {multiDay && (
          <>
            <div className="metric-row" style={{ marginBottom: 6 }}>
              <span>Slots: {multiDay.slots.length}</span>
              <span>Mean P90: {formatDurationMin(multiDay.mean_p90_sec)}</span>
              <span>Mean Toll: {formatCurrencyCents(Math.round(multiDay.mean_toll_cents))}</span>
            </div>
            <div style={{ maxHeight: 160, overflowY: "auto", display: "flex", flexDirection: "column", gap: 3 }}>
              {multiDay.slots.map((s) => (
                <div key={s.day_label} className="metric-row" style={{ fontSize: 10 }}>
                  <span>
                    {s.day_label} ({s.local_hhmm})
                  </span>
                  <span>
                    {s.corridor} | {formatDurationMin(s.p90_sec)} | {formatCurrencyCents(s.toll_cents)} |{" "}
                    {formatPercent(s.missed_arrival_prob)}
                  </span>
                </div>
              ))}
            </div>
          </>
        )}
      </div>
    </div>
  );
};
