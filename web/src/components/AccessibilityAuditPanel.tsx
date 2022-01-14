import React, { useState } from "react";
import { fetchAccessibilityAudit } from "../api";
import type { RouteAccessibilityAudit, TravelConstraints } from "../types";

interface AccessibilityAuditPanelProps {
  originNode: number;
  destNode: number;
  constraints: TravelConstraints;
}

export const AccessibilityAuditPanel: React.FC<AccessibilityAuditPanelProps> = ({
  originNode,
  destNode,
  constraints,
}) => {
  const [audits, setAudits] = useState<RouteAccessibilityAudit[] | null>(null);
  const [loading, setLoading] = useState(false);

  const runAudit = async () => {
    setLoading(true);
    try {
      const res = await fetchAccessibilityAudit({
        origin_node: originNode,
        dest_node: destNode,
        constraints,
      });
      setAudits(res);
    } finally {
      setLoading(false);
    }
  };

  return (
    <section className="card">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h3 style={{ margin: 0 }}>Accessibility & Envelope Audit</h3>
          <div className="muted" style={{ fontSize: 11 }}>
            ADA wheelchair ramp grades, bridge vertical/weight clearances & staging refuges
          </div>
        </div>
        <button
          className="btn-secondary"
          type="button"
          disabled={loading}
          onClick={() => void runAudit()}
        >
          {loading ? "Checking..." : "Audit Alternatives"}
        </button>
      </div>

      {audits && (
        <div style={{ marginTop: 10, display: "grid", gap: 8 }}>
          {audits.map((a) => (
            <div key={a.route_id} className="subcard">
              <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
                <span style={{ fontFamily: "var(--mono)", fontSize: 11 }}>{a.route_id}</span>
                <span className={`pill ${a.compliant_for_vehicle ? "ok" : "warn"}`}>
                  {a.compliant_for_vehicle ? "Envelope Compliant" : `${a.clearance_warnings} Warning(s)`}
                </span>
              </div>
              <div className="muted" style={{ fontSize: 11, marginTop: 4 }}>
                Max grade: {a.max_grade_percent.toFixed(1)}% ({a.steepest_edge_name}) | Bridges/tunnels checked: {a.bridge_crossings_checked} | Safe staging nodes: {a.safe_wait_nodes_verified}
              </div>
              {a.findings.length > 0 && (
                <ul style={{ margin: "6px 0 0 16px", padding: 0, fontSize: 11 }}>
                  {a.findings.map((f, idx) => (
                    <li key={`${f.edge_id}-${idx}`}>
                      <strong>[{f.severity}]</strong> {f.edge_name}: {f.detail}
                    </li>
                  ))}
                </ul>
              )}
            </div>
          ))}
        </div>
      )}
    </section>
  );
};
