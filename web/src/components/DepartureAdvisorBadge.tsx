import React, { useState } from "react";
import { adviseDepartureWindow } from "../api";
import type { DepartureAdvisorReport, TravelConstraints } from "../types";
import { formatCurrencyCents, formatDurationMin, formatPercent } from "../utils/formatting";

interface DepartureAdvisorBadgeProps {
  originNode: number;
  destNode: number;
  constraints: TravelConstraints;
}

export const DepartureAdvisorBadge: React.FC<DepartureAdvisorBadgeProps> = ({
  originNode,
  destNode,
  constraints,
}) => {
  const [report, setReport] = useState<DepartureAdvisorReport | null>(null);
  const [loading, setLoading] = useState(false);

  const runAdvisor = async () => {
    setLoading(true);
    try {
      const res = await adviseDepartureWindow({
        origin_node: originNode,
        dest_node: destNode,
        constraints,
        window_start_epoch: constraints.departure_epoch - 1800,
        window_end_epoch: constraints.departure_epoch + 1800,
        step_sec: 600,
        sla_max_miss_prob: 0.15,
      });
      setReport(res);
    } finally {
      setLoading(false);
    }
  };

  return (
    <section className="card">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h3 style={{ margin: 0 }}>Optimal Departure Window Advisor</h3>
          <div className="muted" style={{ fontSize: 11 }}>
            Pinpoints departure slot minimizing utility while holding miss risk &lt;= 15%
          </div>
        </div>
        <button
          className="btn-secondary"
          type="button"
          disabled={loading}
          onClick={() => void runAdvisor()}
        >
          {loading ? "Scanning..." : "Advise Window"}
        </button>
      </div>

      {report && (
        <div style={{ marginTop: 8 }}>
          <div className="subcard" style={{ borderColor: "#10b981" }}>
            <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
              <strong>Leave at {report.recommended_hhmm} PST</strong>
              <span className="pill ok">
                Toll delta {report.toll_saved_cents >= 0 ? "-" : "+"}$
                {(Math.abs(report.toll_saved_cents) / 100).toFixed(2)}
              </span>
            </div>
            <div className="muted" style={{ fontSize: 11, marginTop: 4 }}>
              {report.recommendation_reason}
            </div>
          </div>

          <div className="table-wrap" style={{ marginTop: 6 }}>
            <table className="data-table">
              <thead>
                <tr>
                  <th>Time</th>
                  <th>Corridor</th>
                  <th>P90</th>
                  <th>Toll</th>
                  <th>Miss Risk</th>
                </tr>
              </thead>
              <tbody>
                {report.candidates.map((c) => (
                  <tr key={c.departure_epoch}>
                    <td>{c.local_hhmm}</td>
                    <td>{c.chosen_label}</td>
                    <td>{formatDurationMin(c.p90_sec)}</td>
                    <td>{formatCurrencyCents(c.toll_cents)}</td>
                    <td>{formatPercent(c.missed_arrival_prob)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}
    </section>
  );
};
