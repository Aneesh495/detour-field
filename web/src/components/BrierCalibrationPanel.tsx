import React, { useEffect, useState } from "react";
import { fetchBrierDiagnostics } from "../api";
import type { BrierAndRocReport } from "../types";
import { buildAreaUnderCurve, buildPolylinePath, defaultChartViewport } from "../utils/chartGeometry";

export const BrierCalibrationPanel: React.FC = () => {
  const [report, setReport] = useState<BrierAndRocReport | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = async () => {
    setError(null);
    try {
      const res = await fetchBrierDiagnostics();
      setReport(res.report);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  useEffect(() => {
    void load();
  }, []);

  const vp = defaultChartViewport(320, 150);
  const rocPath = report
    ? buildPolylinePath(report.roc_points, [0, 1], [0, 1], vp)
    : "";
  const areaPath = report
    ? buildAreaUnderCurve(report.roc_points, [0, 1], [0, 1], vp)
    : "";
  const diagPath = buildPolylinePath(
    [
      [0, 0],
      [1, 1],
    ],
    [0, 1],
    [0, 1],
    vp
  );

  return (
    <section className="card">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h3 style={{ margin: 0 }}>Brier & Missed-Arrival ROC</h3>
          <div className="muted" style={{ fontSize: 11 }}>
            Empirical calibration & discrimination of deadline-miss forecasts
          </div>
        </div>
        <button className="btn-secondary" type="button" onClick={() => void load()}>
          Refresh ROC
        </button>
      </div>

      {error && <div className="error-banner">{error}</div>}

      {report && (
        <div style={{ marginTop: 8 }}>
          <div className="kpi-grid">
            <div className="kpi-box">
              <div className="kpi-label">Brier Score</div>
              <div className="kpi-val">{report.brier_score.toFixed(4)}</div>
            </div>
            <div className="kpi-box">
              <div className="kpi-label">ROC AUC</div>
              <div className="kpi-val">{report.roc_auc.toFixed(3)}</div>
            </div>
            <div className="kpi-box">
              <div className="kpi-label">Base Miss Rate</div>
              <div className="kpi-val">{(report.base_rate * 100).toFixed(1)}%</div>
            </div>
            <div className="kpi-box">
              <div className="kpi-label">Samples</div>
              <div className="kpi-val">{report.count}</div>
            </div>
          </div>

          <svg
            viewBox={`0 0 ${vp.width} ${vp.height}`}
            style={{
              width: "100%",
              height: 150,
              marginTop: 8,
              background: "#0d1520",
              borderRadius: 6,
              border: "1px solid var(--border)",
            }}
          >
            <path d={diagPath} stroke="#475569" strokeDasharray="3 3" fill="none" strokeWidth={1} />
            <path d={areaPath} fill="rgba(56, 189, 248, 0.16)" />
            <path d={rocPath} stroke="#38bdf8" fill="none" strokeWidth={2} />
            <text x={42} y={24} fill="#8ea3bc" fontSize="10">
              TPR vs FPR (AUC {report.roc_auc.toFixed(3)})
            </text>
          </svg>
        </div>
      )}
    </section>
  );
};
