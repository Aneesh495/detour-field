import React, { useState } from "react";
import { fetchOdTable } from "../api";
import type { OdTravelTimeRow } from "../types";

interface OdMatrixExplorerPanelProps {
  departureEpoch: number;
}

export const OdMatrixExplorerPanel: React.FC<OdMatrixExplorerPanelProps> = ({
  departureEpoch,
}) => {
  const [rows, setRows] = useState<OdTravelTimeRow[]>([]);
  const [loading, setLoading] = useState(false);

  const loadMatrix = async () => {
    setLoading(true);
    try {
      const res = await fetchOdTable({ departure_epoch: departureEpoch });
      setRows(res);
    } finally {
      setLoading(false);
    }
  };

  return (
    <section className="card">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h3 style={{ margin: 0 }}>Regional Landmark OD Reliability Table</h3>
          <div className="muted" style={{ fontSize: 11 }}>
            Pairwise P10/P50/P90/CVaR distributions across Puget Sound anchors
          </div>
        </div>
        <button
          className="btn-secondary"
          type="button"
          disabled={loading}
          onClick={() => void loadMatrix()}
        >
          {loading ? "Evaluating..." : "Compute OD Matrix"}
        </button>
      </div>

      {rows.length > 0 && (
        <div className="table-wrap" style={{ marginTop: 8, maxHeight: 240, overflowY: "auto" }}>
          <table className="data-table">
            <thead>
              <tr>
                <th>Origin</th>
                <th>Destination</th>
                <th>Corridor</th>
                <th>P50</th>
                <th>P90</th>
                <th>Toll</th>
              </tr>
            </thead>
            <tbody>
              {rows.slice(0, 14).map((r) => (
                <tr key={`${r.origin_id}-${r.dest_id}`}>
                  <td>{r.origin_id}</td>
                  <td>{r.dest_id}</td>
                  <td style={{ fontSize: 10 }}>{r.primary_corridor}</td>
                  <td>{r.p50_min.toFixed(1)}m</td>
                  <td>{r.p90_min.toFixed(1)}m</td>
                  <td>${r.toll_usd.toFixed(2)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
};
