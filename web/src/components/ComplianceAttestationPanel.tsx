import React from "react";
import type { GovernanceComplianceAttestation, RouteSimilarityMatrix } from "../types";
import { shortHash } from "../utils/formatting";

interface ComplianceAttestationPanelProps {
  attestation: GovernanceComplianceAttestation | null;
  diversity: RouteSimilarityMatrix | null;
  refreshing: boolean;
  onRefresh: () => void;
}

export const ComplianceAttestationPanel: React.FC<ComplianceAttestationPanelProps> = ({
  attestation,
  diversity,
  refreshing,
  onRefresh,
}) => {
  return (
    <section className="card">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h3 style={{ margin: 0 }}>Sealed Compliance & Route Diversity</h3>
          <div className="muted" style={{ fontSize: 11 }}>
            Hash-chained enforcement rejections & topological corridor uniqueness
          </div>
        </div>
        <button
          className="btn-secondary"
          type="button"
          disabled={refreshing}
          onClick={onRefresh}
        >
          {refreshing ? "Syncing..." : "Verify Chain"}
        </button>
      </div>

      {attestation && (
        <div style={{ marginTop: 8 }}>
          <div className="kpi-grid">
            <div className="kpi-box">
              <div className="kpi-label">Audit Hash Chain</div>
              <div className="kpi-val">
                {attestation.audit_chain_intact ? "INTACT" : "COMPROMISED"} ({attestation.total_audit_entries})
              </div>
            </div>
            <div className="kpi-box">
              <div className="kpi-label">Enforcement Rejected</div>
              <div className="kpi-val">{attestation.rejected_enforcement_count}</div>
            </div>
          </div>
          <div className="muted mono" style={{ fontSize: 10, marginTop: 6 }}>
            Attestation SHA-256: {shortHash(attestation.attestation_sha256, 18)}
          </div>
          <div className="muted" style={{ fontSize: 10, marginTop: 4 }}>
            {attestation.data_attributions.join(" | ")}
          </div>
        </div>
      )}

      {diversity && diversity.pairs.length > 0 && (
        <div className="subcard" style={{ marginTop: 8 }}>
          <div className="row" style={{ justifyContent: "space-between", fontSize: 11 }}>
            <strong>Corridor Diversity Index</strong>
            <span className="pill ok">
              {(diversity.min_pairwise_diversity * 100).toFixed(0)}% min structural spread
            </span>
          </div>
          <div className="muted" style={{ fontSize: 11, marginTop: 4 }}>
            Mean Edge Jaccard: {(diversity.mean_edge_jaccard * 100).toFixed(1)}% across {diversity.route_count} alternatives
          </div>
        </div>
      )}
    </section>
  );
};
