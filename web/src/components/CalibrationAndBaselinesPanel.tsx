import React, { useState } from "react";
import { queryCalibration, querySensitivity } from "../api";
import type { ComparativeAnalysisReport, EdgeVarianceContribution, RouteAlternative } from "../types";
import { formatCurrencyCents, formatDurationMin, formatEnergyKwh, formatPercent } from "../utils/formatting";

interface CalibrationAndBaselinesPanelProps {
  originNode: number;
  destNode: number;
  departureEpoch: number;
  selectedRoute: RouteAlternative | null;
}

export const CalibrationAndBaselinesPanel: React.FC<CalibrationAndBaselinesPanelProps> = ({
  originNode,
  destNode,
  departureEpoch,
  selectedRoute,
}) => {
  const [report, setReport] = useState<ComparativeAnalysisReport | null>(null);
  const [variance, setVariance] = useState<EdgeVarianceContribution[]>([]);
  const [loading, setLoading] = useState(false);

  const runAnalysis = async () => {
    setLoading(true);
    try {
      const rep = await queryCalibration({
        origin_node: originNode,
        dest_node: destNode,
        departure_epoch: departureEpoch,
      });
      setReport(rep);
      if (selectedRoute && selectedRoute.edge_ids.length > 0) {
        const sens = await querySensitivity({
          edge_ids: selectedRoute.edge_ids,
          eval_epoch: departureEpoch,
        });
        setVariance(sens.contributions);
      }
    } finally {
      setLoading(false);
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
      <div className="card">
        <div className="row" style={{ justifyContent: "space-between", marginBottom: 8 }}>
          <h3 style={{ margin: 0 }}>Baselines &amp; Calibration</h3>
          <button className="primary" onClick={() => void runAnalysis()} disabled={loading}>
            {loading ? "Running..." : "Compare Policies"}
          </button>
        </div>

        {report ? (
          <div>
            <div className="metric-row">
              <span>Scenarios: {report.total_scenarios_evaluated}</span>
              <span>80% Coverage: {formatPercent(report.detour_field_calibration.coverage_80_pct)}</span>
              <span>CRPS: {report.detour_field_calibration.mean_crps_sec.toFixed(1)}s</span>
            </div>

            <div style={{ marginTop: 10, display: "flex", flexDirection: "column", gap: 6 }}>
              {report.policies.map((p) => (
                <div key={p.policy_name} style={{ padding: 6, background: "#0e151f", borderRadius: 6, border: "1px solid #253447" }}>
                  <div style={{ fontWeight: 600, fontSize: 11 }}>{p.policy_name}</div>
                  <div className="metric-row muted">
                    <span>Mean {formatDurationMin(p.mean_duration_sec)}</span>
                    <span>P90 {formatDurationMin(p.p90_duration_sec)}</span>
                    <span>Miss {formatPercent(p.deadline_miss_rate)}</span>
                  </div>
                  <div className="metric-row muted">
                    <span>Toll {formatCurrencyCents(Math.round(p.mean_toll_cents))}</span>
                    <span>Energy {formatEnergyKwh(p.mean_energy_wh)}</span>
                  </div>
                </div>
              ))}
            </div>

            <div style={{ marginTop: 10 }}>
              <div className="muted" style={{ fontSize: 11, marginBottom: 4 }}>
                PIT Calibration Histogram (10 deciles)
              </div>
              <div style={{ display: "flex", alignItems: "flex-end", gap: 4, height: 42, padding: 4, background: "#0b1017", borderRadius: 4 }}>
                {report.detour_field_calibration.pit_bins_10.map((cnt, idx) => {
                  const maxBin = Math.max(1, ...report.detour_field_calibration.pit_bins_10);
                  const hPct = Math.max(8, (cnt / maxBin) * 100);
                  return (
                    <div
                      key={idx}
                      title={`Decile ${idx + 1}: ${cnt}`}
                      style={{
                        flex: 1,
                        height: `${hPct}%`,
                        background: "#38bdf8",
                        borderRadius: 2,
                      }}
                    />
                  );
                })}
              </div>
            </div>
          </div>
        ) : (
          <div className="muted">
            Click Compare Policies to evaluate Detour Field against point-estimate and toll-only baselines on identical known_at inputs.
          </div>
        )}
      </div>

      {variance.length > 0 && (
        <div className="card">
          <h3>Route Tail-Variance Attribution</h3>
          {variance.slice(0, 6).map((v) => (
            <div key={v.edge_id} style={{ marginBottom: 6 }}>
              <div className="metric-row">
                <span>{v.edge_name}</span>
                <span className="mono">{Math.round(v.covariance_share * 100)}%</span>
              </div>
              <div className="range-bar">
                <div
                  className="range-fill"
                  style={{ left: "0%", width: `${Math.min(100, v.covariance_share * 100)}%` }}
                />
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
};
