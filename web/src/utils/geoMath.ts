import type { BoundingBox, LatLon, RoadEdge, RoadNode } from "../types";

const EARTH_RADIUS_M = 6_371_008.8;

export function haversineMeters(a: LatLon, b: LatLon): number {
  const toRad = (d: number) => (d * Math.PI) / 180;
  const lat1 = toRad(a.lat);
  const lat2 = toRad(b.lat);
  const dlat = toRad(b.lat - a.lat);
  const dlon = toRad(b.lon - a.lon);
  const h =
    Math.sin(dlat / 2) * Math.sin(dlat / 2) +
    Math.cos(lat1) * Math.cos(lat2) * Math.sin(dlon / 2) * Math.sin(dlon / 2);
  return 2 * EARTH_RADIUS_M * Math.atan2(Math.sqrt(h), Math.sqrt(Math.max(0, 1 - h)));
}

export function latLonToTileCoords(pt: LatLon, zoom: number): { z: number; x: number; y: number } {
  const n = Math.pow(2, zoom);
  const x = Math.max(0, Math.min(n - 1, Math.floor(((pt.lon + 180) / 360) * n)));
  const rad = (pt.lat * Math.PI) / 180;
  const yNorm = (1 - Math.log(Math.tan(rad) + 1 / Math.cos(rad)) / Math.PI) / 2;
  const y = Math.max(0, Math.min(n - 1, Math.floor(yNorm * n)));
  return { z: zoom, x, y };
}

export interface ViewportTransform {
  width: number;
  height: number;
  zoom: number;
  panX: number;
  panY: number;
  bbox: BoundingBox;
}

export function projectToCanvas(pt: LatLon, vp: ViewportTransform): [number, number] {
  const pad = 42;
  const lonSpan = Math.max(0.01, vp.bbox.max_lon - vp.bbox.min_lon);
  const latSpan = Math.max(0.01, vp.bbox.max_lat - vp.bbox.min_lat);
  const nx = (pt.lon - vp.bbox.min_lon) / lonSpan;
  const ny = 1 - (pt.lat - vp.bbox.min_lat) / latSpan;
  const baseX = pad + nx * (vp.width - 2 * pad);
  const baseY = pad + ny * (vp.height - 2 * pad);
  const cx = vp.width / 2;
  const cy = vp.height / 2;
  return [(baseX - cx) * vp.zoom + cx + vp.panX, (baseY - cy) * vp.zoom + cy + vp.panY];
}

export function unprojectFromCanvas(px: number, py: number, vp: ViewportTransform): LatLon {
  const pad = 42;
  const cx = vp.width / 2;
  const cy = vp.height / 2;
  const baseX = (px - cx - vp.panX) / vp.zoom + cx;
  const baseY = (py - cy - vp.panY) / vp.zoom + cy;
  const nx = (baseX - pad) / (vp.width - 2 * pad);
  const ny = (baseY - pad) / (vp.height - 2 * pad);
  return {
    lon: vp.bbox.min_lon + nx * (vp.bbox.max_lon - vp.bbox.min_lon),
    lat: vp.bbox.max_lat - ny * (vp.bbox.max_lat - vp.bbox.min_lat),
  };
}

export interface ElevationSample {
  distanceKm: number;
  elevationM: number;
  gradePercent: number;
  roadName: string;
}

export function extractElevationProfile(
  edgeIds: number[],
  edges: RoadEdge[],
  nodes: RoadNode[]
): ElevationSample[] {
  const edgeMap = new Map<number, RoadEdge>();
  edges.forEach((e) => edgeMap.set(e.id, e));
  const nodeMap = new Map<number, RoadNode>();
  nodes.forEach((n) => nodeMap.set(n.id, n));

  const samples: ElevationSample[] = [];
  let cumDistM = 0;

  edgeIds.forEach((eid, idx) => {
    const edge = edgeMap.get(eid);
    if (!edge) return;
    const fromN = nodeMap.get(edge.from_node);
    const toN = nodeMap.get(edge.to_node);
    if (idx === 0 && fromN) {
      samples.push({
        distanceKm: 0,
        elevationM: fromN.elevation_m,
        gradePercent: 0,
        roadName: edge.name,
      });
    }
    cumDistM += edge.length_m;
    const startElev = fromN?.elevation_m ?? 15;
    const endElev = toN?.elevation_m ?? 15;
    const grade = edge.length_m > 1 ? ((endElev - startElev) / edge.length_m) * 100 : 0;
    samples.push({
      distanceKm: cumDistM / 1000,
      elevationM: endElev,
      gradePercent: grade,
      roadName: edge.name,
    });
  });

  return samples;
}
