import React from "react";
import type { HealthResponse, OverlayRevision, RegionSummary } from "../types";
import { latLonToTileCoords } from "../utils/geoMath";
import { shortHash } from "../utils/formatting";

interface TileAndCacheInspectorProps {
  region: RegionSummary | null;
  health: HealthResponse | null;
  overlayRevision: OverlayRevision | null;
  offlineMode: boolean;
}

export const TileAndCacheInspector: React.FC<TileAndCacheInspectorProps> = ({
  region,
  health,
  overlayRevision,
  offlineMode,
}) => {
  const center = region
    ? {
        lat: (region.bbox.min_lat + region.bbox.max_lat) / 2,
        lon: (region.bbox.min_lon + region.bbox.max_lon) / 2,
      }
    : { lat: 47.615, lon: -122.28 };

  const tiles = [11, 12, 13, 14].map((z) => latLonToTileCoords(center, z));

  return (
    <div className="card">
      <h3>Revision Lineage &amp; Offline Tiles</h3>
      {region && (
        <div style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 11 }}>
          <div className="metric-row">
            <span className="muted">Spatial Clip SHA:</span>
            <span className="mono">{shortHash(region.clip_sha256, 16)}</span>
          </div>
          <div className="metric-row">
            <span className="muted">Road Graph SHA:</span>
            <span className="mono">{shortHash(region.graph_revision_sha256, 16)}</span>
          </div>
          <div className="metric-row">
            <span className="muted">Overlay Rev SHA:</span>
            <span className="mono">
              {shortHash(overlayRevision?.overlay_revision_sha256 ?? "", 16)}
            </span>
          </div>
        </div>
      )}

      {health && (
        <div className="metric-row muted" style={{ marginTop: 8 }}>
          <span>Cache Entries: {health.cache_entries}</span>
          <span>Hits/Misses: {health.cache_hits}/{health.cache_misses}</span>
        </div>
      )}

      <div style={{ marginTop: 8 }}>
        <div className="muted" style={{ fontSize: 11, marginBottom: 4 }}>
          Offline Vector Tile Pyramid ({offlineMode ? "ACTIVE FALLBACK" : "STANDBY"})
        </div>
        <div className="grid-2">
          {tiles.map((t) => (
            <div key={t.z} className="pill mono" style={{ textAlign: "center" }}>
              z{t.z}/{t.x}/{t.y}
            </div>
          ))}
        </div>
      </div>
    </div>
  );
};
