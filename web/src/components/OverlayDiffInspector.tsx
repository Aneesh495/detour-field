import React, { useState } from "react";
import { exportRoutesGeoJson, fetchOverlayDiff, fetchRoutingBenchmark } from "../api";
import type { OverlayRevisionDiff, RoutingBenchmarkReport, TravelConstraints } from "../types";

interface OverlayDiffInspectorProps {
  originNode: number;
  destNode: number;
  constraints: TravelConstraints;
}

export const OverlayDiffInspector: React.FC<OverlayDiffInspectorProps> = ({
  originNode,
  destNode,
  constraints,
}) => {
  const [diff, setDiff] = useState<OverlayRevisionDiff | null>(null);
  const [bench, setBench] = useState<RoutingBenchmarkReport | null>(null);
  const [exportStatus, setExportStatus] = useState<string | null>(null);

  const runDiff = async () => {
    const res = await fetchOverlayDiff({
      from_epoch: 1_768_487_400, // 06:30 PST
      to_epoch: 1_768_489_500,   // 07:05 PST
    });
    setDiff(res);
  };

  const runBench = async () => {
    const res = await fetchRoutingBenchmark();
    setBench(res);
  };

  const handleExportGeoJson = async () => {
    const gj = await exportRoutesGeoJson({
      origin_node: originNode,
      dest_node: destNode,
      constraints,
      quantize_m: 25,
    });
    const featCount = Array.isArray((gj as { features?: unknown[] }).features)
      ? ((gj as { features: unknown[] }).features).length
      : 0;
    setExportStatus(`Prepared privacy-quantized RFC-7946 GeoJSON with ${featCount} route feature(s).`);
  };

  return (
    <section className="card">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h3 style={{ margin: 0 }}>Overlay Revision Diff & Diagnostics</h3>
          <div className="muted" style={{ fontSize: 11 }}>
            Inspect causal 06:30 -&gt; 07:05 PST incident delta, cache latency & GeoJSON export
          </div>
        </div>
      </div>

      <div className="row" style={{ gap: 6, marginTop: 8, flexWrap: "wrap" }}>
        <button className="btn-secondary" type="button" onClick={() => void runDiff()}>
          Diff 06:30 -&gt; 07:05 PST
        </button>
        <button className="btn-secondary" type="button" onClick={() => void runBench()}>
          Benchmark Cache Speedup
        </button>
        <button className="btn-secondary" type="button" onClick={() => void handleExportGeoJson()}>
          Export Quantized GeoJSON
        </button>
      </div>

      {exportStatus && (
        <div className="subcard" style={{ marginTop: 8, borderColor: "#10b981", color: "#6ee7b7" }}>
          {exportStatus}
        </div>
      )}

      {bench && (
        <div className="kpi-grid" style={{ marginTop: 8 }}>
          <div className="kpi-box">
            <div className="kpi-label">Cold Search P50</div>
            <div className="kpi-val">{bench.cold_p50_ms.toFixed(2)} ms</div>
          </div>
          <div className="kpi-box">
            <div className="kpi-label">Cold P95</div>
            <div className="kpi-val">{bench.cold_p95_ms.toFixed(2)} ms</div>
          </div>
          <div className="kpi-box">
            <div className="kpi-label">Warm Cache P50</div>
            <div className="kpi-val">{bench.warm_cache_p50_ms.toFixed(3)} ms</div>
          </div>
          <div className="kpi-box">
            <div className="kpi-label">Cache Speedup</div>
            <div className="kpi-val">{bench.warm_cache_speedup.toFixed(0)}x</div>
          </div>
        </div>
      )}

      {diff && (
        <div style={{ marginTop: 8 }}>
          <div className="muted mono" style={{ fontSize: 10 }}>
            {diff.from_revision_sha256.slice(0, 10)} -&gt; {diff.to_revision_sha256.slice(0, 10)} ({diff.changes.length} changes)
          </div>
          {diff.changes.slice(0, 5).map((c) => (
            <div key={`${c.event_id}-${c.edge_id}`} className="subcard" style={{ marginTop: 4 }}>
              <strong>[{c.change_kind}]</strong> {c.edge_name}: {c.detail}
            </div>
          ))}
        </div>
      )}
    </section>
  );
};
