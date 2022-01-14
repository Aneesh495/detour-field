import React, { useState } from "react";
import { fetchResilienceMatrix } from "../api";
import type { NetworkResilienceMatrix } from "../types";
import { formatCurrencyCents, formatDurationMin } from "../utils/formatting";

interface ResilienceMatrixPanelProps {
  originNode: number;
  destNode: number;
  departureEpoch: number;
}

export const ResilienceMatrixPanel: React.FC<ResilienceMatrixPanelProps> = ({
  originNode,
  destNode,
  departureEpoch,
}) => {
  const [matrix, setMatrix] = useState<NetworkResilienceMatrix | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleRunMatrix = async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await fetchResilienceMatrix({
        origin_node: originNode,
        dest_node: destNode,
        eval_epoch: departureEpoch,
      });
      setMatrix(res);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  return (
    <section className="card">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h3 style={{ margin: 0 }}>N-1 Corridor Resilience Matrix</h3>
          <div className="muted" style={{ fontSize: 11 }}>
            Single & dual Lake Washington crossing outage stress tests
          </div>
        </div>
        <button
          className="btn-secondary"
          type="button"
          disabled={loading}
          onClick={() => void handleRunMatrix()}
        >
          {loading ? "Probing..." : "Run N-1 Matrix"}
        </button>
      </div>

      {error && <div className="error-banner" style={{ marginTop: 8 }}>{error}</div>}

      {matrix ? (
        <div style={{ marginTop: 10 }}>
          <div className="row" style={{ gap: 8, marginBottom: 8 }}>
            <span className="pill">
              Nominal: {matrix.nominal_route_label} ({formatDurationMin(matrix.nominal_p50_sec)})
            </span>
            <span className={`pill ${matrix.all_single_failures_survivable ? "ok" : "warn"}`}>
              {matrix.all_single_failures_survivable
                ? "N-1 Survivable"
                : "Single-Failure Exposure"}
            </span>
          </div>

          <div className="table-wrap">
            <table className="data-table">
              <thead>
                <tr>
                  <th>Outage Scenario</th>
                  <th>Status</th>
                  <th>Fallback Route</th>
                  <th>P50</th>
                  <th>P90</th>
                  <th>Toll</th>
                </tr>
              </thead>
              <tbody>
                {matrix.scenarios.map((row) => (
                  <tr key={row.scenario_name}>
                    <td>
                      <div style={{ fontWeight: 600 }}>{row.scenario_name}</div>
                      <div className="muted" style={{ fontSize: 10 }}>
                        Disabled: {row.disabled_keyword}
                      </div>
                    </td>
                    <td>
                      <span className={`pill ${row.legal_route_found ? "ok" : "warn"}`}>
                        {row.legal_route_found ? "Legal" : "NoLegalRoute"}
                      </span>
                    </td>
                    <td>{row.primary_route_label}</td>
                    <td>
                      {Number.isFinite(row.p50_sec) ? formatDurationMin(row.p50_sec) : "Blocked"}
                    </td>
                    <td>
                      {Number.isFinite(row.p90_sec) ? formatDurationMin(row.p90_sec) : "Blocked"}
                    </td>
                    <td>
                      {row.legal_route_found ? formatCurrencyCents(row.total_toll_cents) : "-"}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      ) : (
        <div className="muted" style={{ marginTop: 8, fontSize: 11 }}>
          Run the N-1 matrix to test single and dual bridge outage survivability and confirm no illegal bridge traversal ever occurs.
        </div>
      )}
    </section>
  );
};
