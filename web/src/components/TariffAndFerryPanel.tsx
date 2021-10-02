import React, { useEffect, useState } from "react";
import { calculateTariff } from "../api";
import type { TariffCalcResponse, VehicleProfile } from "../types";
import { formatCurrencyCents, formatPacificDateTime } from "../utils/formatting";

interface TariffAndFerryPanelProps {
  departureEpoch: number;
  vehicle: VehicleProfile;
}

export const TariffAndFerryPanel: React.FC<TariffAndFerryPanelProps> = ({
  departureEpoch,
  vehicle,
}) => {
  const [res, setRes] = useState<TariffCalcResponse | null>(null);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    (async () => {
      try {
        setErr(null);
        const data = await calculateTariff({
          facility_id: "wsdot-sr520-bridge",
          epoch_sec: departureEpoch,
          vehicle,
        });
        setRes(data);
      } catch (e) {
        setErr(e instanceof Error ? e.message : String(e));
      }
    })();
  }, [departureEpoch, vehicle]);

  return (
    <div className="card">
      <h3>Tariff Schedule &amp; Source Reconciliation</h3>
      {err && <div className="error-banner">{err}</div>}
      {res && (
        <>
          <div className="metric-row">
            <span>SR 520 Bridge ({res.local_hhmm})</span>
            <strong className="mono">{formatCurrencyCents(res.toll_cents)}</strong>
          </div>
          <div className="metric-row muted">
            <span>Vehicle Class: {vehicle.class}</span>
            <span>{res.is_weekend_or_holiday ? "Weekend/Holiday Band" : "Weekday Band"}</span>
          </div>
          <div style={{ marginTop: 8 }}>
            <span className={`pill ${res.reconciliation_passed ? "ok" : "danger"}`}>
              Written Tariff Checks: {res.reconciliation_passed ? "Reconciled" : "Mismatch"}
            </span>
          </div>
          <div style={{ marginTop: 8, display: "flex", flexDirection: "column", gap: 6 }}>
            {res.written_cases.map((c) => (
              <div key={c.case_id} style={{ fontSize: 11, padding: 6, background: "#0e151f", borderRadius: 6 }}>
                <div className="row" style={{ justifyContent: "space-between" }}>
                  <span className="mono">{c.case_id}</span>
                  <strong>{formatCurrencyCents(c.expected_cents)}</strong>
                </div>
                <div className="muted">
                  {c.written_source_quote} ({formatPacificDateTime(c.epoch_sec)})
                </div>
              </div>
            ))}
          </div>
        </>
      )}
    </div>
  );
};
