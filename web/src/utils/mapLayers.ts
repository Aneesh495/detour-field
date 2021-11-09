import type {
  IsochroneResult,
  LatLon,
  RegionSummary,
  RouteAlternative,
  SnappedOverlay,
} from "../types";
import { projectToCanvas, type ViewportTransform } from "./geoMath";

const LAKE_WASHINGTON_POLY: LatLon[] = [
  { lat: 47.675, lon: -122.275 },
  { lat: 47.655, lon: -122.235 },
  { lat: 47.610, lon: -122.210 },
  { lat: 47.555, lon: -122.220 },
  { lat: 47.560, lon: -122.265 },
  { lat: 47.600, lon: -122.270 },
  { lat: 47.640, lon: -122.285 },
];

const PUGET_SOUND_POLY: LatLon[] = [
  { lat: 47.680, lon: -122.430 },
  { lat: 47.650, lon: -122.380 },
  { lat: 47.610, lon: -122.345 },
  { lat: 47.570, lon: -122.385 },
  { lat: 47.550, lon: -122.430 },
];

export function renderCartographicBase(
  ctx: CanvasRenderingContext2D,
  vp: ViewportTransform,
  offlineMode: boolean
): void {
  ctx.fillStyle = offlineMode ? "#0d131a" : "#090f17";
  ctx.fillRect(0, 0, vp.width, vp.height);

  drawWaterPolygon(ctx, vp, LAKE_WASHINGTON_POLY, "rgba(18, 49, 78, 0.48)", "rgba(56, 189, 248, 0.18)");
  drawWaterPolygon(ctx, vp, PUGET_SOUND_POLY, "rgba(15, 42, 68, 0.52)", "rgba(56, 189, 248, 0.15)");

  ctx.strokeStyle = "rgba(255,255,255,0.035)";
  ctx.lineWidth = 1;
  for (let gx = 0; gx < vp.width; gx += 64) {
    ctx.beginPath();
    ctx.moveTo(gx, 0);
    ctx.lineTo(gx, vp.height);
    ctx.stroke();
  }
  for (let gy = 0; gy < vp.height; gy += 64) {
    ctx.beginPath();
    ctx.moveTo(0, gy);
    ctx.lineTo(vp.width, gy);
    ctx.stroke();
  }
}

function drawWaterPolygon(
  ctx: CanvasRenderingContext2D,
  vp: ViewportTransform,
  coords: LatLon[],
  fill: string,
  stroke: string
): void {
  ctx.beginPath();
  coords.forEach((pt, idx) => {
    const [x, y] = projectToCanvas(pt, vp);
    if (idx === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  });
  ctx.closePath();
  ctx.fillStyle = fill;
  ctx.fill();
  ctx.strokeStyle = stroke;
  ctx.lineWidth = 1;
  ctx.stroke();
}

export function renderRoadNetworkLayer(
  ctx: CanvasRenderingContext2D,
  vp: ViewportTransform,
  region: RegionSummary,
  overlayByEdge: Map<number, SnappedOverlay>,
  showTollBadges: boolean
): void {
  for (const edge of region.edges) {
    if (edge.geometry.length < 2) continue;
    ctx.beginPath();
    edge.geometry.forEach((pt, idx) => {
      const [x, y] = projectToCanvas(pt, vp);
      if (idx === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    });
    const ov = overlayByEdge.get(edge.id);
    if (ov?.effect.is_closed) {
      ctx.strokeStyle = "#f43f5e";
      ctx.lineWidth = 4;
      ctx.setLineDash([6, 4]);
    } else if (edge.class === "ferry") {
      ctx.strokeStyle = "rgba(56, 189, 248, 0.45)";
      ctx.lineWidth = 2;
      ctx.setLineDash([4, 4]);
    } else if (edge.class === "motorway" || edge.class === "motorway_link") {
      ctx.strokeStyle = edge.toll_facility_id ? "#785c27" : "#324860";
      ctx.lineWidth = 3.2;
      ctx.setLineDash([]);
    } else {
      ctx.strokeStyle = "#223142";
      ctx.lineWidth = 2;
      ctx.setLineDash([]);
    }
    ctx.stroke();
    ctx.setLineDash([]);

    if (showTollBadges && edge.toll_facility_id && edge.is_bridge) {
      const mid = edge.geometry[Math.floor(edge.geometry.length / 2)];
      const [mx, my] = projectToCanvas(mid, vp);
      ctx.fillStyle = "rgba(120, 92, 39, 0.9)";
      ctx.fillRect(mx - 18, my - 18, 36, 14);
      ctx.fillStyle = "#fde68a";
      ctx.font = "600 9px ui-monospace, monospace";
      ctx.fillText("TOLL", mx - 12, my - 8);
    }
  }
}

export function renderRouteAlternativesLayer(
  ctx: CanvasRenderingContext2D,
  vp: ViewportTransform,
  alternatives: RouteAlternative[],
  selectedRouteId: string | null
): void {
  const ordered = [...alternatives].sort((a, b) =>
    a.route_id === selectedRouteId ? 1 : b.route_id === selectedRouteId ? -1 : 0
  );

  ordered.forEach((alt) => {
    const isSelected =
      alt.route_id === selectedRouteId || (!selectedRouteId && alt === alternatives[0]);
    if (alt.polyline.length < 2) return;

    const spreadRatio = Math.min(1.0, (alt.distribution.p90_sec - alt.distribution.p50_sec) / 400);
    if (isSelected) {
      ctx.beginPath();
      alt.polyline.forEach((pt, i) => {
        const [x, y] = projectToCanvas(pt, vp);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      });
      ctx.strokeStyle = `rgba(56, 189, 248, ${0.16 + spreadRatio * 0.14})`;
      ctx.lineWidth = 14 + spreadRatio * 8;
      ctx.lineCap = "round";
      ctx.lineJoin = "round";
      ctx.stroke();
    }

    ctx.beginPath();
    alt.polyline.forEach((pt, i) => {
      const [x, y] = projectToCanvas(pt, vp);
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    });
    ctx.strokeStyle = isSelected ? "#38bdf8" : "rgba(148, 163, 184, 0.5)";
    ctx.lineWidth = isSelected ? 5 : 3;
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    ctx.stroke();
  });
}

export function renderIncidentsAndLandmarksLayer(
  ctx: CanvasRenderingContext2D,
  vp: ViewportTransform,
  region: RegionSummary,
  activeOverlays: SnappedOverlay[],
  originNode: number,
  destNode: number,
  waypointNodes: number[],
  replayPos: LatLon | null
): void {
  activeOverlays.forEach((ov) => {
    const edge = region.edges.find((e) => e.id === ov.edge_id);
    if (!edge || edge.geometry.length === 0) return;
    const mid = edge.geometry[Math.floor(edge.geometry.length / 2)];
    const [x, y] = projectToCanvas(mid, vp);
    ctx.beginPath();
    ctx.arc(x, y, 8, 0, Math.PI * 2);
    ctx.fillStyle = ov.effect.is_closed ? "#f43f5e" : "#f59e0b";
    ctx.fill();
    ctx.strokeStyle = "#090e14";
    ctx.lineWidth = 2;
    ctx.stroke();

    ctx.fillStyle = "#fef3c7";
    ctx.font = "600 10px ui-monospace, monospace";
    ctx.fillText(ov.effect.is_closed ? "CLOSED" : "WZDX", x + 11, y + 3);
  });

  region.landmarks.forEach((lm) => {
    const [x, y] = projectToCanvas({ lat: lm.lat, lon: lm.lon }, vp);
    const isOrig = lm.node_id === originNode;
    const isDest = lm.node_id === destNode;
    const isWp = waypointNodes.includes(lm.node_id);
    ctx.beginPath();
    ctx.arc(x, y, isOrig || isDest || isWp ? 7 : 4.5, 0, Math.PI * 2);
    ctx.fillStyle = isOrig ? "#10b981" : isDest ? "#f43f5e" : isWp ? "#a855f7" : "#94a3b8";
    ctx.fill();
    ctx.strokeStyle = "#090e14";
    ctx.lineWidth = 1.5;
    ctx.stroke();

    ctx.fillStyle = isOrig || isDest || isWp ? "#f8fafc" : "#cbd5e1";
    ctx.font = isOrig || isDest ? "700 11px sans-serif" : "10px sans-serif";
    ctx.fillText(lm.label, x + 9, y + 3);
  });

  if (replayPos) {
    const [vx, vy] = projectToCanvas(replayPos, vp);
    ctx.beginPath();
    ctx.arc(vx, vy, 8, 0, Math.PI * 2);
    ctx.fillStyle = "#fbbf24";
    ctx.fill();
    ctx.strokeStyle = "#ffffff";
    ctx.lineWidth = 2;
    ctx.stroke();
  }
}

export function renderIsochroneLayer(
  ctx: CanvasRenderingContext2D,
  vp: ViewportTransform,
  isochrone: IsochroneResult | null
): void {
  if (!isochrone) return;
  const bandPalette = [
    "rgba(16, 185, 129, 0.72)",
    "rgba(56, 189, 248, 0.68)",
    "rgba(245, 158, 11, 0.65)",
    "rgba(244, 63, 94, 0.62)",
  ];
  for (const contour of isochrone.reachable_edges) {
    if (contour.geometry.length < 2) continue;
    ctx.beginPath();
    contour.geometry.forEach((pt, idx) => {
      const [x, y] = projectToCanvas(pt, vp);
      if (idx === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    });
    ctx.strokeStyle = bandPalette[Math.min(bandPalette.length - 1, contour.band_index)];
    ctx.lineWidth = 5;
    ctx.lineCap = "round";
    ctx.stroke();
  }
}
