export interface SvgViewport {
  width: number;
  height: number;
  padLeft: number;
  padRight: number;
  padTop: number;
  padBottom: number;
}

export function defaultChartViewport(width = 320, height = 148): SvgViewport {
  return {
    width,
    height,
    padLeft: 38,
    padRight: 14,
    padTop: 14,
    padBottom: 24,
  };
}

export function scaleLinear(
  value: number,
  domainMin: number,
  domainMax: number,
  rangeMin: number,
  rangeMax: number
): number {
  const span = domainMax - domainMin;
  if (!Number.isFinite(span) || Math.abs(span) < 1e-9) {
    return 0.5 * (rangeMin + rangeMax);
  }
  const t = (value - domainMin) / span;
  return rangeMin + t * (rangeMax - rangeMin);
}

export function buildPolylinePath(
  points: [number, number][],
  domainX: [number, number],
  domainY: [number, number],
  vp: SvgViewport
): string {
  if (points.length === 0) return "";
  const innerRight = vp.width - vp.padRight;
  const innerBottom = vp.height - vp.padBottom;

  return points
    .map(([x, y], idx) => {
      const px = scaleLinear(x, domainX[0], domainX[1], vp.padLeft, innerRight);
      const py = scaleLinear(y, domainY[0], domainY[1], innerBottom, vp.padTop);
      return `${idx === 0 ? "M" : "L"}${px.toFixed(1)},${py.toFixed(1)}`;
    })
    .join(" ");
}

export function buildAreaUnderCurve(
  points: [number, number][],
  domainX: [number, number],
  domainY: [number, number],
  vp: SvgViewport
): string {
  if (points.length === 0) return "";
  const line = buildPolylinePath(points, domainX, domainY, vp);
  const innerRight = vp.width - vp.padRight;
  const innerBottom = vp.height - vp.padBottom;
  const lastX = scaleLinear(points[points.length - 1][0], domainX[0], domainX[1], vp.padLeft, innerRight);
  const firstX = scaleLinear(points[0][0], domainX[0], domainX[1], vp.padLeft, innerRight);
  return `${line} L${lastX.toFixed(1)},${innerBottom.toFixed(1)} L${firstX.toFixed(1)},${innerBottom.toFixed(1)} Z`;
}

export function losBadgeColor(los: string): { bg: string; fg: string } {
  switch (los.toUpperCase()) {
    case "A":
    case "B":
      return { bg: "rgba(16, 185, 129, 0.16)", fg: "#6ee7b7" };
    case "C":
    case "D":
      return { bg: "rgba(245, 158, 11, 0.16)", fg: "#fcd34d" };
    default:
      return { bg: "rgba(244, 63, 94, 0.16)", fg: "#fda4af" };
  }
}

export function signedBarGeometry(
  value: number,
  maxAbs: number,
  width: number
): { x: number; w: number; positive: boolean } {
  const half = width * 0.5;
  const norm = maxAbs > 1e-6 ? Math.min(Math.abs(value) / maxAbs, 1) : 0;
  const barW = norm * half;
  if (value >= 0) {
    return { x: half, w: barW, positive: true };
  }
  return { x: half - barW, w: barW, positive: false };
}
