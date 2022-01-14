import React, { useEffect, useState } from "react";
import { fetchCorridorLos } from "../api";
import type { CorridorTelemetryMetrics } from "../types";
import { losBadgeColor } from "../utils/chartGeometry";

export const CorridorLosPanel: React.FC = () => {
  const [rows, setRows] = useState<CorridorTelemetryMetrics[]>([]);
  const [loading, setLoading] = useState(false);

  const load = async () => {
    setLoading(true);
    try {
      const res = await fetchCorridorLos();
      setRows(res);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load();
  }, []);

  return (
    <section className="card">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h3 style={{ margin: 0 }}>Corridor Level-of-Service & Bottlenecks</h3>
          <div className="muted" style={{ fontSize: 11 }}>
            Directional capacity, lane drops, and signal density across compiled ways
          </div>
        </div>
        <button className="btn-secondary" type="button" onClick={() => void load()}>
          {loading ? "..." : "Refresh"}
        </button>
      </div>

      <div className="table-wrap" style={{ marginTop: 8 }}>
        <table className="data-table">
          <thead>
            <tr>
              <th>Corridor</th>
              <th>LOS</th>
              <th>Len (km)</th>
              <th>Lanes</th>
              <th>Drops</th>
              <th>Sig/km</th>
            </tr>
          </thead>
          <tbody>
            {rows.slice(0, 12).map((row) => {
              const badge = losBadgeColor(row.estimated_peak_los);
              return (
                <tr key={row.corridor_name}>
                  <td style={{ fontWeight: 600 }}>{row.corridor_name}</td>
                  <td>
                    <span
                      className="pill"
                      style={{ background: badge.bg, color: badge.fg, borderColor: badge.fg }}
                    >
                      {row.estimated_peak_los}
                    </span>
                  </td>
                  <td>{row.total_length_km.toFixed(2)}</td>
                  <td>
                    {row.min_lanes === row.max_lanes
                      ? row.min_lanes
                      : `${row.min_lanes}-${row.max_lanes}`}
                  </td>
                  <td>{row.lane_drop_bottlenecks}</td>
                  <td>{row.signal_density_per_km.toFixed(1)}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </section>
  );
};
