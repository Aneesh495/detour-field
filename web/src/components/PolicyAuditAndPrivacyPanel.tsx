import React, { useEffect, useState } from "react";
import { fetchAuditAndPrivacy, purgePrivacy } from "../api";
import type { AuditAndPrivacyResponse } from "../types";
import { shortHash } from "../utils/formatting";

export const PolicyAuditAndPrivacyPanel: React.FC = () => {
  const [data, setData] = useState<AuditAndPrivacyResponse | null>(null);
  const [status, setStatus] = useState<string | null>(null);

  const refresh = async () => {
    const res = await fetchAuditAndPrivacy();
    setData(res);
  };

  useEffect(() => {
    void refresh();
  }, []);

  const handlePurge = async () => {
    const res = await purgePrivacy();
    setStatus(`Purged ${res.purged_timeline_entries} timeline items; GPS ring=${res.gps_ring_len_after}`);
    await refresh();
  };

  return (
    <div className="card">
      <div className="row" style={{ justifyContent: "space-between", marginBottom: 8 }}>
        <h3 style={{ margin: 0 }}>Policy Audit &amp; Privacy</h3>
        <div className="row">
          <button onClick={() => void refresh()}>Refresh</button>
          <button className="danger" onClick={() => void handlePurge()}>
            Purge Local
          </button>
        </div>
      </div>

      {status && (
        <div className="pill ok" style={{ display: "block", marginBottom: 8 }}>
          {status}
        </div>
      )}

      {data && (
        <>
          <div className="metric-row">
            <span>Chain Valid: {String(data.audit_chain_valid)}</span>
            <span className="mono">Head: {shortHash(data.audit_head_sha256, 12)}</span>
          </div>
          <div className="metric-row muted">
            <span>
              GPS Ring: {data.privacy_compliance.gps_ring_len}/{data.privacy_compliance.gps_ring_capacity}
            </span>
            <span>Evicted: {data.privacy_compliance.gps_samples_evicted}</span>
            <span>Local-Only: {String(data.privacy_compliance.timeline_persistence_disabled)}</span>
          </div>

          <div style={{ marginTop: 8, maxHeight: 190, overflowY: "auto", display: "flex", flexDirection: "column", gap: 4 }}>
            {data.audit_entries
              .slice()
              .reverse()
              .slice(0, 12)
              .map((entry) => (
                <div
                  key={entry.sequence}
                  style={{
                    fontSize: 11,
                    padding: 5,
                    background: "#0e151f",
                    borderRadius: 4,
                    border: "1px solid #253447",
                  }}
                >
                  <div className="row" style={{ justifyContent: "space-between" }}>
                    <span className="mono">
                      #{entry.sequence} [{entry.category}] {entry.subject_id}
                    </span>
                    <span
                      className={`pill ${entry.verdict === "accepted" ? "ok" : "danger"}`}
                      style={{ padding: "1px 6px", fontSize: 10 }}
                    >
                      {entry.verdict}
                    </span>
                  </div>
                  <div className="muted">{entry.reason}</div>
                </div>
              ))}
          </div>
        </>
      )}
    </div>
  );
};
