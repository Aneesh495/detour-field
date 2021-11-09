import React, { useEffect, useState } from "react";
import { fetchGraphDiagnostics } from "../api";
import type { GraphDiagnosticsReport, StructureOperationalProfile } from "../types";

export const GraphDiagnosticsPanel: React.FC = () => {
  const [diag, setDiag] = useState<GraphDiagnosticsReport | null>(null);
  const [structures, setStructures] = useState<StructureOperationalProfile[]>([]);

  useEffect(() => {
    (async () => {
      try {
        const res = await fetchGraphDiagnostics();
        setDiag(res.diagnostics);
        setStructures(res.structures);
      } catch {
        // optional panel
      }
    })();
  }, []);

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
      {diag && (
        <div className="card">
          <h3>Road Graph &amp; SCC Diagnostics</h3>
          <div className="grid-2" style={{ fontSize: 11 }}>
            <div className="metric-row">
              <span className="muted">Nodes:</span>
              <span>{diag.node_count}</span>
            </div>
            <div className="metric-row">
              <span className="muted">Directed Edges:</span>
              <span>{diag.edge_count}</span>
            </div>
            <div className="metric-row">
              <span className="muted">Turn Arcs:</span>
              <span>{diag.turn_arc_count}</span>
            </div>
            <div className="metric-row">
              <span className="muted">Tarjan SCCs:</span>
              <span>{diag.scc_count}</span>
            </div>
            <div className="metric-row">
              <span className="muted">Largest SCC:</span>
              <span>{diag.largest_scc_nodes}</span>
            </div>
            <div className="metric-row">
              <span className="muted">Conditional Turns:</span>
              <span>{diag.conditional_turn_arcs}</span>
            </div>
            <div className="metric-row">
              <span className="muted">Tolled Edges:</span>
              <span>{diag.tolled_edges}</span>
            </div>
            <div className="metric-row">
              <span className="muted">Reversible Lanes:</span>
              <span>{diag.reversible_edges}</span>
            </div>
          </div>
        </div>
      )}

      {structures.length > 0 && (
        <div className="card">
          <h3>Bridge &amp; Tunnel Clearance Catalog</h3>
          <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
            {structures.map((s) => (
              <div
                key={s.structure_id}
                style={{ padding: 6, background: "#0e151f", borderRadius: 4, fontSize: 11 }}
              >
                <strong>{s.display_name}</strong>
                <div className="metric-row muted">
                  <span>Clearance {s.vertical_clearance_m.toFixed(2)}m</span>
                  <span>Max {s.max_gross_weight_tons.toFixed(0)}t</span>
                  <span>Hazmat: {s.hazmat_permitted ? "Yes" : "No"}</span>
                </div>
                {s.wind_closure_threshold_mph !== null && (
                  <div className="muted">
                    Floating bridge wind closure threshold: {s.wind_closure_threshold_mph} mph
                  </div>
                )}
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
};
