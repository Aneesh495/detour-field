import React, { useState } from "react";
import { fetchTollBudgetSweep } from "../api";
import type { BudgetCapFrontierPoint, TravelConstraints } from "../types";
import { formatCurrencyCents, formatDurationMin, formatPercent } from "../utils/formatting";

interface TollFrontierPanelProps {
  originNode: number;
  destNode: number;
  constraints: TravelConstraints;
}

export const TollFrontierPanel: React.FC<TollFrontierPanelProps> = ({
  originNode,
  destNode,
  constraints,
}) => {
  const [frontier, setFrontier] = useState<BudgetCapFrontierPoint[] | null>(null);
  const [loading, setLoading] = useState(false);

  const runSweep = async () => {
    setLoading(true);
    try {
      const res = await fetchTollBudgetSweep({
        origin_node: originNode,
        dest_node: destNode,
        constraints,
        caps_cents: [0, 250, 500, 1000, 1500],
      });
      setFrontier(res);
    } finally {
      setLoading(false);
    }
  };

  return (
    <section className="card">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h3 style={{ margin: 0 }}>Toll-Budget Pareto Frontier</h3>
          <div className="muted" style={{ fontSize: 11 }}>
            Feasible median/P90 reliability across strict toll budget caps
          </div>
        </div>
        <button
          className="btn-secondary"
          type="button"
          disabled={loading}
          onClick={() => void runSweep()}
        >
          {loading ? "Sweeping..." : "Sweep Caps"}
        </button>
      </div>

      {frontier && (
        <div className="table-wrap" style={{ marginTop: 8 }}>
          <table className="data-table">
            <thead>
              <tr>
                <th>Budget Cap</th>
                <th>Best Corridor</th>
                <th>P50</th>
                <th>P90</th>
                <th>Actual Toll</th>
                <th>Miss Prob</th>
              </tr>
            </thead>
            <tbody>
              {frontier.map((pt) => (
                <tr key={pt.max_toll_cents}>
                  <td>{formatCurrencyCents(pt.max_toll_cents)}</td>
                  <td>
                    {pt.feasible ? (
                      pt.best_route_label
                    ) : (
                      <span className="pill warn">TollCapExceeded</span>
                    )}
                  </td>
                  <td>{pt.feasible ? formatDurationMin(pt.p50_sec) : "-"}</td>
                  <td>{pt.feasible ? formatDurationMin(pt.p90_sec) : "-"}</td>
                  <td>{pt.feasible ? formatCurrencyCents(pt.toll_cents) : "-"}</td>
                  <td>{pt.feasible ? formatPercent(pt.missed_arrival_prob) : "100%"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
};
