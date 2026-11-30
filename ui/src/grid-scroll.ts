// Shared virtual scroll-height mapping for grids that can exceed browser CSS height limits.
// Web views cap element height around 15 to 33 million pixels; staying well below that cap
// keeps the native scrollbar usable past a million rows while behaving identically below the cap.

export const MAX_SCROLL_HEIGHT = 10_000_000;

export interface ScrollMetrics {
  rowCount: number;
  rowHeight: number;
  viewportHeight: number;
  extraHeight: number;
  scaled: boolean;
  virtualHeight: number;
  domTotalHeight: number;
  maxVirtualScroll: number;
  maxDomScroll: number;
}

export function computeScrollMetrics(
  rowCount: number,
  rowHeight: number,
  viewportHeight: number,
  extraHeight = 0,
  maxHeight = MAX_SCROLL_HEIGHT,
): ScrollMetrics {
  const safeRows = Math.max(0, Math.floor(rowCount));
  const safeRowH = Math.max(1, rowHeight);
  const safeViewH = Math.max(safeRowH, viewportHeight);
  const safeExtra = Math.max(0, extraHeight);
  const virtualHeight = safeRows * safeRowH;
  const naturalTotal = safeExtra + virtualHeight;
  const maxVirtualScroll = Math.max(0, virtualHeight - safeViewH);

  if (naturalTotal <= maxHeight) {
    return {
      rowCount: safeRows,
      rowHeight: safeRowH,
      viewportHeight: safeViewH,
      extraHeight: safeExtra,
      scaled: false,
      virtualHeight,
      domTotalHeight: naturalTotal,
      maxVirtualScroll,
      maxDomScroll: maxVirtualScroll,
    };
  }

  const domBodyHeight = Math.max(safeViewH, maxHeight - safeExtra);
  const maxDomScroll = Math.max(1, domBodyHeight - safeViewH);
  return {
    rowCount: safeRows,
    rowHeight: safeRowH,
    viewportHeight: safeViewH,
    extraHeight: safeExtra,
    scaled: true,
    virtualHeight,
    domTotalHeight: maxHeight,
    maxVirtualScroll,
    maxDomScroll,
  };
}

export function domToVirtualScroll(domScrollTop: number, metrics: ScrollMetrics): number {
  if (metrics.maxVirtualScroll <= 0) return 0;
  const clamped = Math.max(0, Math.min(metrics.maxDomScroll, domScrollTop));
  if (!metrics.scaled) return clamped;
  if (clamped >= metrics.maxDomScroll) return metrics.maxVirtualScroll;
  return (clamped / metrics.maxDomScroll) * metrics.maxVirtualScroll;
}

export function virtualToDomScroll(virtualScrollTop: number, metrics: ScrollMetrics): number {
  if (metrics.maxDomScroll <= 0 || metrics.maxVirtualScroll <= 0) return 0;
  const clamped = Math.max(0, Math.min(metrics.maxVirtualScroll, virtualScrollTop));
  if (!metrics.scaled) return clamped;
  if (clamped >= metrics.maxVirtualScroll) return metrics.maxDomScroll;
  return (clamped / metrics.maxVirtualScroll) * metrics.maxDomScroll;
}

export function firstRowAtScroll(virtualScrollTop: number, metrics: ScrollMetrics): number {
  if (metrics.rowCount <= 0) return 0;
  const clamped = Math.max(0, Math.min(metrics.maxVirtualScroll, virtualScrollTop));
  return Math.min(metrics.rowCount - 1, Math.floor(clamped / metrics.rowHeight));
}

export function scrollForRow(row: number, metrics: ScrollMetrics): number {
  if (metrics.rowCount <= 0) return 0;
  const clampedRow = Math.max(0, Math.min(metrics.rowCount - 1, Math.floor(row)));
  return Math.min(metrics.maxVirtualScroll, clampedRow * metrics.rowHeight);
}

export function scrollToRevealRow(
  row: number,
  currentVirtualTop: number,
  metrics: ScrollMetrics,
): number {
  if (metrics.rowCount <= 0) return 0;
  const clampedRow = Math.max(0, Math.min(metrics.rowCount - 1, Math.floor(row)));
  const rowTop = clampedRow * metrics.rowHeight;
  const rowBottom = rowTop + metrics.rowHeight;
  let next = Math.max(0, Math.min(metrics.maxVirtualScroll, currentVirtualTop));
  if (rowTop < next) {
    next = rowTop;
  } else if (rowBottom > next + metrics.viewportHeight) {
    next = rowBottom - metrics.viewportHeight;
  }
  return Math.max(0, Math.min(metrics.maxVirtualScroll, next));
}

export function wheelDeltaToVirtualPx(
  deltaY: number,
  deltaMode: number,
  metrics: ScrollMetrics,
): number {
  if (deltaMode === 1) return deltaY * metrics.rowHeight;
  if (deltaMode === 2) return deltaY * metrics.viewportHeight;
  return deltaY;
}

export function rowBlockOffsetInSpacer(
  firstRow: number,
  virtualScrollTop: number,
  domScrollTop: number,
  metrics: ScrollMetrics,
): number {
  if (!metrics.scaled) return firstRow * metrics.rowHeight;
  return domScrollTop + (firstRow * metrics.rowHeight - virtualScrollTop);
}

export interface VirtualScrollController {
  readonly virtualTop: number;
  syncFromDom(domScrollTop: number, metrics: ScrollMetrics): boolean;
  setVirtualTop(nextVirtualTop: number, viewport: HTMLElement, metrics: ScrollMetrics): number;
  revealRow(row: number, viewport: HTMLElement, metrics: ScrollMetrics): number;
  applyWheel(ev: WheelEvent, viewport: HTMLElement, metrics: ScrollMetrics): boolean;
  clamp(viewport: HTMLElement, metrics: ScrollMetrics): void;
}

export function createVirtualScrollController(): VirtualScrollController {
  let virtualTop = 0;
  let lastSyncedDomTop = 0;

  const setVirtualTop = (
    nextVirtualTop: number,
    viewport: HTMLElement,
    metrics: ScrollMetrics,
  ): number => {
    virtualTop = Math.max(0, Math.min(metrics.maxVirtualScroll, nextVirtualTop));
    const targetDom = virtualToDomScroll(virtualTop, metrics);
    if (Math.abs(viewport.scrollTop - targetDom) > 0.5) {
      viewport.scrollTop = targetDom;
    }
    lastSyncedDomTop = viewport.scrollTop;
    return virtualTop;
  };

  return {
    get virtualTop(): number {
      return virtualTop;
    },
    syncFromDom(domScrollTop: number, metrics: ScrollMetrics): boolean {
      if (!metrics.scaled) {
        const next = Math.max(0, Math.min(metrics.maxVirtualScroll, domScrollTop));
        const changed = next !== virtualTop;
        virtualTop = next;
        lastSyncedDomTop = domScrollTop;
        return changed;
      }
      // Ignore echoes of our own programmatic scrollTop writes and horizontal-only scrolls.
      if (Math.abs(domScrollTop - lastSyncedDomTop) <= 0.5) {
        return false;
      }
      lastSyncedDomTop = domScrollTop;
      const next = domToVirtualScroll(domScrollTop, metrics);
      const changed = next !== virtualTop;
      virtualTop = next;
      return changed;
    },
    setVirtualTop,
    revealRow(row: number, viewport: HTMLElement, metrics: ScrollMetrics): number {
      return setVirtualTop(scrollToRevealRow(row, virtualTop, metrics), viewport, metrics);
    },
    applyWheel(ev: WheelEvent, viewport: HTMLElement, metrics: ScrollMetrics): boolean {
      if (!metrics.scaled || ev.ctrlKey || ev.deltaY === 0) return false;
      const deltaPx = wheelDeltaToVirtualPx(ev.deltaY, ev.deltaMode, metrics);
      const next = Math.max(0, Math.min(metrics.maxVirtualScroll, virtualTop + deltaPx));
      // At an end the wheel is left alone, so whatever surrounds the grid can still scroll.
      if (next === virtualTop) return false;
      ev.preventDefault();
      if (ev.deltaX !== 0) {
        viewport.scrollLeft += ev.deltaX;
      }
      setVirtualTop(next, viewport, metrics);
      return true;
    },
    clamp(viewport: HTMLElement, metrics: ScrollMetrics): void {
      if (virtualTop > metrics.maxVirtualScroll) {
        setVirtualTop(metrics.maxVirtualScroll, viewport, metrics);
      } else if (metrics.scaled) {
        const targetDom = virtualToDomScroll(virtualTop, metrics);
        if (Math.abs(viewport.scrollTop - targetDom) > 1) {
          viewport.scrollTop = targetDom;
          lastSyncedDomTop = viewport.scrollTop;
        }
      }
    },
  };
}
