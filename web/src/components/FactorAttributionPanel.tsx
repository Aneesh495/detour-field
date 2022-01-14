import React, { useEffect, useState } from "react";
import { fetchExplainFactors } from "../api";
import type { MultiFactorDetourBreakdown, TravelConstraints } from "../types";
import { signedBarGeometry } from "../utils/chartGeometry";

interface FactorAttributionPanelProps {
  originNode: number;
  destNode: number;
  constraints: TravelConstraints;
  triggerKey: string;
}

export const FactorAttributionPanel: React.FC<FactorAttributionPanelProps> = ({
  originNode,
  destNode,
  constraints,
  triggerKey,
}) => {
  const [items, setItems] = useState<MultiFactorDetourBreakdown[]>([]);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    fetchExplainFactors({
      origin_node: originNode,
      dest_node: destNode,
      constraints,
    })
      .then((res) => {
        if (!cancelled) setItems(res);
      })
      .catch(() => {
        if (!cancelled) setItems([]);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [originNode, destNode, constraints, triggerKey]);

  return (
    <section className="card">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h3 style={{ margin: 0 }}>Detour Factor Attribution</h3>
          <div className="muted" style={{ fontSize: 11 }}>
            Quantitative utility decomposition vs next-best corridor
          </div>
        </div>
        {loading && <span className="pill">Computing...</span>}
      </div>

      {items.length === 0 ? (
        <div className="muted" style={{ marginTop: 8, fontSize: 11 }}>
          Need at least two distinct legal alternatives between origin and destination to attribute trade-off deltas.
        </div>
      ) : (
        items.map((item) => {
          const rows = [
            {
              label: "Median Time Delta",
              val: item.mean_time_delta_sec,
              unit: `${item.mean_time_delta_sec >= 0 ? "+" : ""}${Math.round(item.mean_time_delta_sec)}s`,
              maxAbs: 600,
            },
            {
              label: "P90 Tail Delta",
              val: item.p90_tail_delta_sec,
              unit: `${item.p90_tail_delta_sec >= 0 ? "+" : ""}${Math.round(item.p90_tail_delta_sec)}s`,
              maxAbs: 900,
            },
            {
              label: "Toll Utility Cost",
              val: item.toll_utility_delta,
              unit: `${item.toll_delta_cents >= 0 ? "+" : "-"}$${(Math.abs(item.toll_delta_cents) / 100).toFixed(2)}`,
              maxAbs: 400,
            },
            {
              label: "Tail Risk Utility",
              val: item.risk_utility_delta,
              unit: `${item.risk_prob_delta >= 0 ? "+" : ""}${(item.risk_prob_delta * 100).toFixed(1)}% miss`,
              maxAbs: 600,
            },
          ];

          return (
            <div key={item.alternative_id} className="subcard" style={{ marginTop: 8 }}>
              <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
                <strong>
                  {item.chosen_label} vs {item.alternative_label}
                </strong>
                <span className="pill ok">+{item.utility_advantage.toFixed(1)} utility</span>
              </div>
              <p className="muted" style={{ fontSize: 11, margin: "4px 0 8px 0" }}>
                {item.summary_sentence}
              </p>

              <div style={{ display: "grid", gap: 6 }}>
                {rows.map((r) => {
                  const bar = signedBarGeometry(r.val, r.maxAbs, 140);
                  return (
                    <div
                      key={r.label}
                      style={{
                        display: "grid",
                        gridTemplateColumns: "110px 140px 1fr",
                        alignItems: "center",
                        gap: 8,
                        fontSize: 11,
                      }}
                    >
                      <span className="muted">{r.label}</span>
                      <svg width={140} height={14} style={{ background: "#0f1722", borderRadius: 4 }}>
                        <line x1={70} y1={0} x2={70} y2={14} stroke="#334155" strokeWidth={1} />
                        <rect
                          x={bar.x}
                          y={3}
                          width={Math.max(bar.w, 2)}
                          height={8}
                          rx={2}
                          fill={bar.positive ? "#f59e0b" : "#10b981"}
                        />
                      </svg>
                      <span style={{ fontFamily: "var(--mono)", textAlign: "right" }}>
                        {r.unit}
                      </span>
                    </div>
                  );
                })}
              </div>
            </div>
          );
        })
      )}
    </section>
  );
};
