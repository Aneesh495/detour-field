import React from "react";
import type { RouteAlternative, RouteSimilarityMatrix } from "../types";
import { formatDistanceKm, formatDurationMin } from "../utils/formatting";

interface EnvelopeComparePanelProps {
  alternatives: RouteAlternative[];
  diversity: RouteSimilarityMatrix | null;
}

export const EnvelopeComparePanel: React.FC<EnvelopeComparePanelProps> = ({
  alternatives,
  diversity,
}) => {
  if (alternatives.length === 0) {
    return null;
  }

  return (
    <section className="card">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h3 style={{ margin: 0 }}>Stochastic Quantile Envelope Spread</h3>
          <div className="muted" style={{ fontSize: 11 }}>
            P10 / P50 / P90 / CVaR_90 comparison & pairwise Jaccard similarity
          </div>
        </div>
        <span className="pill">{alternatives.length} routes</span>
      </div>

      <div className="table-wrap" style={{ marginTop: 8 }}>
        <table className="data-table">
          <thead>
            <tr>
              <th>Corridor</th>
              <th>Dist</th>
              <th>P10</th>
              <th>P50</th>
              <th>P90</th>
              <th>CVaR90</th>
            </tr>
          </thead>
          <tbody>
            {alternatives.map((alt) => (
              <tr key={alt.route_id}>
                <td style={{ fontWeight: 600 }}>{alt.label}</td>
                <td>{formatDistanceKm(alt.distance_m)}</td>
                <td>{formatDurationMin(alt.distribution.p10_sec)}</td>
                <td>{formatDurationMin(alt.distribution.p50_sec)}</td>
                <td>{formatDurationMin(alt.distribution.p90_sec)}</td>
                <td>{formatDurationMin(alt.distribution.cvar_90_sec)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      {diversity && diversity.pairs.length > 0 && (
        <div style={{ marginTop: 8, display: "grid", gap: 4 }}>
          {diversity.pairs.map((p) => (
            <div key={`${p.route_a_id}-${p.route_b_id}`} className="metric-row muted">
              <span>{p.route_a_id} &lt;-&gt; {p.route_b_id}</span>
              <span>
                Edge Jaccard {(p.edge_jaccard * 100).toFixed(0)}% | Hausdorff {Math.round(p.symmetric_hausdorff_m)}m
              </span>
            </div>
          ))}
        </div>
      )}
    </section>
  );
};
