import React, { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import {
  ChevronDown,
  ChevronRight,
  Columns2,
  Download,
  Eye,
  FolderOpen,
  Maximize2,
  Redo2,
  RotateCcw,
  Sliders,
  Sparkles,
  Sun,
  Palette,
  Undo2,
} from "lucide-react";

import { Histogram } from "./components/Histogram";
import { TactileSlider } from "./components/TactileSlider";
import { ExportModal } from "./components/ExportModal";
import {
  DEFAULT_ADJUSTMENTS,
  type AdjustmentGroup,
  type Adjustments,
  type CompareMode,
  type ExportFormat,
  type HistogramData,
  type HistoryState,
  type ImageMetadata,
  type ViewTransform,
  type ViewportBounds,
} from "./types";

interface OpenImageResponse {
  metadata: ImageMetadata;
  history: HistoryState;
  histogram: HistogramData;
}

interface StateUpdateResponse {
  history: HistoryState;
  histogram: HistogramData;
}

interface SectionProps {
  title: string;
  icon: React.ReactNode;
  open: boolean;
  onToggle: () => void;
  onReset: () => void;
  hasEdits: boolean;
  disabled: boolean;
  children: React.ReactNode;
}

const InspectorSection: React.FC<SectionProps> = ({
  title,
  icon,
  open,
  onToggle,
  onReset,
  hasEdits,
  disabled,
  children,
}) => (
  <div className="border-b border-[#242429]">
    <div className="flex items-center justify-between px-3.5 py-2.5 hover:bg-white/[0.02] transition-colors">
      <button
        onClick={onToggle}
        className="flex items-center gap-2 text-left flex-1 text-xs font-semibold tracking-wide text-zinc-200"
      >
        {open ? (
          <ChevronDown className="w-3.5 h-3.5 text-zinc-500" />
        ) : (
          <ChevronRight className="w-3.5 h-3.5 text-zinc-500" />
        )}
        <span className="text-amber-400/90">{icon}</span>
        <span>{title}</span>
      </button>
      {hasEdits && !disabled && (
        <button
          onClick={onReset}
          title={`Reset ${title}`}
          className="p-1 rounded text-zinc-500 hover:text-zinc-200 hover:bg-white/5 transition-colors"
        >
          <RotateCcw className="w-3 h-3" />
        </button>
      )}
    </div>
    {open && <div className="px-3.5 pb-3 pt-0.5 space-y-0.5">{children}</div>}
  </div>
);

export function App() {
  const [metadata, setMetadata] = useState<ImageMetadata | null>(null);
  const [adjustments, setAdjustments] = useState<Adjustments>(DEFAULT_ADJUSTMENTS);
  const [histogram, setHistogram] = useState<HistogramData | null>(null);
  const [canUndo, setCanUndo] = useState(false);
  const [canRedo, setCanRedo] = useState(false);

  const [transform, setTransform] = useState<ViewTransform>({
    zoom: 1,
    panX: 0,
    panY: 0,
    compareMode: "edited",
    splitPos: 0.5,
  });

  const [sectionsOpen, setSectionsOpen] = useState({
    light: true,
    color: true,
    detail: true,
    effects: true,
  });

  const [exportOpen, setExportOpen] = useState(false);
  const [spacePressed, setSpacePressed] = useState(false);
  const [isPanning, setIsPanning] = useState(false);
  const [toast, setToast] = useState<string | null>(null);

  const viewportRef = useRef<HTMLDivElement | null>(null);
  const dragSnapshotRef = useRef<Adjustments>(DEFAULT_ADJUSTMENTS);
  const prevCompareRef = useRef<CompareMode>("edited");
  const panStartRef = useRef<{ x: number; y: number; panX: number; panY: number }>({
    x: 0,
    y: 0,
    panX: 0,
    panY: 0,
  });
  const previewPendingRef = useRef<number | null>(null);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    window.setTimeout(() => setToast((cur) => (cur === msg ? null : cur)), 3200);
  }, []);

  const applyHistoryResponse = useCallback((res: StateUpdateResponse) => {
    setAdjustments(res.history.adjustments);
    setCanUndo(res.history.canUndo);
    setCanRedo(res.history.canRedo);
    setHistogram(res.histogram);
  }, []);

  // Sync HTML viewport cutout bounds (physical pixels) with wgpu surface
  const syncViewportBounds = useCallback(() => {
    const el = viewportRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    const bounds: ViewportBounds = {
      x: Math.round(rect.left * dpr),
      y: Math.round(rect.top * dpr),
      width: Math.max(1, Math.round(rect.width * dpr)),
      height: Math.max(1, Math.round(rect.height * dpr)),
      windowWidth: Math.max(1, Math.round(window.innerWidth * dpr)),
      windowHeight: Math.max(1, Math.round(window.innerHeight * dpr)),
      scaleFactor: dpr,
    };
    invoke("set_viewport_bounds", { bounds }).catch(() => {});
  }, []);

  useEffect(() => {
    const el = viewportRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => syncViewportBounds());
    ro.observe(el);
    window.addEventListener("resize", syncViewportBounds);
    syncViewportBounds();
    return () => {
      ro.disconnect();
      window.removeEventListener("resize", syncViewportBounds);
    };
  }, [syncViewportBounds]);

  const updateTransform = useCallback(
    (updater: (prev: ViewTransform) => ViewTransform) => {
      setTransform((prev) => {
        const next = updater(prev);
        invoke("set_view_transform", { transform: next }).catch(() => {});
        return next;
      });
    },
    []
  );

  const handleOpenImage = useCallback(async () => {
    try {
      const selected = await openDialog({
        multiple: false,
        filters: [
          {
            name: "Images",
            extensions: ["png", "jpg", "jpeg", "webp", "tif", "tiff"],
          },
        ],
      });
      if (!selected || typeof selected !== "string") return;
      const res = await invoke<OpenImageResponse>("open_image", { path: selected });
      setMetadata(res.metadata);
      setAdjustments(res.history.adjustments);
      setCanUndo(res.history.canUndo);
      setCanRedo(res.history.canRedo);
      setHistogram(res.histogram);
      setTransform({
        zoom: 1,
        panX: 0,
        panY: 0,
        compareMode: "edited",
        splitPos: 0.5,
      });
      syncViewportBounds();
    } catch (err) {
      showToast(`Failed to open image: ${String(err)}`);
    }
  }, [showToast, syncViewportBounds]);

  const handleUndo = useCallback(async () => {
    if (!canUndo) return;
    try {
      const res = await invoke<StateUpdateResponse>("undo");
      applyHistoryResponse(res);
    } catch (err) {
      showToast(String(err));
    }
  }, [applyHistoryResponse, canUndo, showToast]);

  const handleRedo = useCallback(async () => {
    if (!canRedo) return;
    try {
      const res = await invoke<StateUpdateResponse>("redo");
      applyHistoryResponse(res);
    } catch (err) {
      showToast(String(err));
    }
  }, [applyHistoryResponse, canRedo, showToast]);

  const handleResetGroup = useCallback(
    async (group: AdjustmentGroup) => {
      try {
        const res = await invoke<StateUpdateResponse>("reset_group", { group });
        applyHistoryResponse(res);
      } catch (err) {
        showToast(String(err));
      }
    },
    [applyHistoryResponse, showToast]
  );

  const handleExport = useCallback(
    async (format: ExportFormat, quality: number) => {
      if (!metadata) return;
      const ext = format === "jpeg" ? "jpg" : format;
      const baseName = metadata.fileName.replace(/\.[^.]+$/, "");
      const dest = await saveDialog({
        defaultPath: `${baseName}_edited.${ext}`,
        filters: [{ name: format.toUpperCase(), extensions: [ext] }],
      });
      if (!dest) return;
      await invoke("export_image", {
        options: { path: dest, format, quality },
      });
      showToast(`Exported ${format.toUpperCase()} at ${metadata.width}×${metadata.height}`);
    },
    [metadata, showToast]
  );

  // Global keyboard shortcuts
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.code === "Space" && !e.repeat) {
        setSpacePressed(true);
      }
      if (e.key === "\\" && !e.repeat && metadata) {
        prevCompareRef.current = transform.compareMode;
        updateTransform((p) => ({ ...p, compareMode: "original" }));
      }
      const ctrl = e.ctrlKey || e.metaKey;
      if (ctrl && e.key.toLowerCase() === "o") {
        e.preventDefault();
        handleOpenImage();
      } else if (ctrl && e.shiftKey && e.key.toLowerCase() === "e") {
        e.preventDefault();
        if (metadata) setExportOpen(true);
      } else if (ctrl && e.shiftKey && e.key.toLowerCase() === "z") {
        e.preventDefault();
        handleRedo();
      } else if (ctrl && e.key.toLowerCase() === "y") {
        e.preventDefault();
        handleRedo();
      } else if (ctrl && e.key.toLowerCase() === "z") {
        e.preventDefault();
        handleUndo();
      }
    };
    const onKeyUp = (e: KeyboardEvent) => {
      if (e.code === "Space") {
        setSpacePressed(false);
      }
      if (e.key === "\\" && metadata) {
        const restore =
          prevCompareRef.current === "original" ? "edited" : prevCompareRef.current;
        updateTransform((p) => ({ ...p, compareMode: restore }));
      }
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
    };
  }, [handleOpenImage, handleRedo, handleUndo, metadata, transform.compareMode, updateTransform]);

  // Slider callbacks (60fps RAF-throttled preview + clean commit on release)
  const startSliderDrag = useCallback(() => {
    dragSnapshotRef.current = adjustments;
  }, [adjustments]);

  const previewSlider = useCallback((key: keyof Adjustments, val: number) => {
    setAdjustments((prev) => {
      const next = { ...prev, [key]: val };
      if (previewPendingRef.current !== null) {
        cancelAnimationFrame(previewPendingRef.current);
      }
      previewPendingRef.current = requestAnimationFrame(() => {
        invoke<HistogramData>("preview_adjustments", { adjustments: next })
          .then((hist) => setHistogram(hist))
          .catch(() => {});
      });
      return next;
    });
  }, []);

  const commitSlider = useCallback(
    (key: keyof Adjustments, val: number) => {
      if (previewPendingRef.current !== null) {
        cancelAnimationFrame(previewPendingRef.current);
        previewPendingRef.current = null;
      }
      const before = dragSnapshotRef.current;
      const after = { ...adjustments, [key]: val };
      setAdjustments(after);
      invoke<StateUpdateResponse>("commit_adjustments", { before, after })
        .then(applyHistoryResponse)
        .catch(() => {});
    },
    [adjustments, applyHistoryResponse]
  );

  // Viewport zoom & pan
  const handleWheel = (e: React.WheelEvent<HTMLDivElement>) => {
    if (!metadata) return;
    e.preventDefault();
    const el = viewportRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    // Cursor offset from viewport center in physical pixels
    const cx = (e.clientX - rect.left - rect.width / 2) * dpr;
    const cy = (e.clientY - rect.top - rect.height / 2) * dpr;

    const factor = e.deltaY < 0 ? 1.12 : 1 / 1.12;
    updateTransform((prev) => {
      const nextZoom = Math.max(0.2, Math.min(16.0, prev.zoom * factor));
      const scaleRatio = nextZoom / prev.zoom;
      return {
        ...prev,
        zoom: nextZoom,
        panX: cx - (cx - prev.panX) * scaleRatio,
        panY: cy - (cy - prev.panY) * scaleRatio,
      };
    });
  };

  const handleViewportPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!metadata) return;
    if (e.button === 1 || (e.button === 0 && spacePressed)) {
      e.currentTarget.setPointerCapture(e.pointerId);
      setIsPanning(true);
      panStartRef.current = {
        x: e.clientX,
        y: e.clientY,
        panX: transform.panX,
        panY: transform.panY,
      };
    }
  };

  const handleViewportPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!isPanning) return;
    const dpr = window.devicePixelRatio || 1;
    const dx = (e.clientX - panStartRef.current.x) * dpr;
    const dy = (e.clientY - panStartRef.current.y) * dpr;
    updateTransform((prev) => ({
      ...prev,
      panX: panStartRef.current.panX + dx,
      panY: panStartRef.current.panY + dy,
    }));
  };

  const handleViewportPointerUp = () => {
    setIsPanning(false);
  };

  const fitToScreen = () => {
    updateTransform((prev) => ({ ...prev, zoom: 1, panX: 0, panY: 0 }));
  };

  const zoom100 = () => {
    if (!metadata || !viewportRef.current) return;
    const rect = viewportRef.current.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    const vpW = rect.width * dpr;
    const vpH = rect.height * dpr;
    const fitScale = Math.min(vpW / metadata.width, vpH / metadata.height);
    const exact100 = Math.max(0.2, Math.min(16.0, 1.0 / Math.max(fitScale, 0.01)));
    updateTransform((prev) => ({ ...prev, zoom: exact100, panX: 0, panY: 0 }));
  };

  const hasLightEdits =
    adjustments.exposure !== 0 ||
    adjustments.brilliance !== 0 ||
    adjustments.highlights !== 0 ||
    adjustments.shadows !== 0 ||
    adjustments.contrast !== 0 ||
    adjustments.brightness !== 0 ||
    adjustments.blackPoint !== 0;

  const hasColorEdits =
    adjustments.saturation !== 0 ||
    adjustments.vibrance !== 0 ||
    adjustments.warmth !== 0 ||
    adjustments.tint !== 0;

  const hasDetailEdits = adjustments.sharpness !== 0;
  const hasEffectEdits =
    adjustments.vignetteIntensity !== 0 || adjustments.vignetteRadius !== 50;
  const hasAnyEdits = hasLightEdits || hasColorEdits || hasDetailEdits || hasEffectEdits;

  return (
    <div className="flex flex-col w-screen h-screen bg-transparent text-zinc-100 overflow-hidden">
      {/* Top Studio Bar */}
      <header className="h-12 shrink-0 bg-[#16161A] border-b border-[#242429] px-3 flex items-center justify-between">
        <div className="flex items-center gap-2.5">
          <div className="flex items-center gap-2 pr-2 border-r border-[#242429]">
            <div className="w-6 h-6 rounded-md bg-gradient-to-br from-amber-400 to-orange-500 flex items-center justify-center text-zinc-950 font-bold text-xs shadow">
              A
            </div>
            <span className="text-xs font-semibold tracking-wide text-zinc-100">
              Aperture
            </span>
          </div>

          <button
            onClick={handleOpenImage}
            title="Open Image (Ctrl+O)"
            className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-md text-xs font-medium bg-[#1F1F26] hover:bg-[#282830] border border-[#2C2C34] text-zinc-200 transition-colors"
          >
            <FolderOpen className="w-3.5 h-3.5 text-amber-400" />
            <span>Open</span>
          </button>

          {metadata && (
            <div className="hidden sm:flex items-center gap-2 px-2.5 py-1 rounded-md bg-[#0D0D0F] border border-[#242429] text-[11px] text-zinc-400">
              <span className="text-zinc-200 font-medium truncate max-w-[180px]">
                {metadata.fileName}
              </span>
              <span className="text-zinc-600">•</span>
              <span className="font-mono">
                {metadata.width}×{metadata.height}
              </span>
              <span className="text-zinc-600">•</span>
              <span className="font-mono text-amber-400/90">{metadata.format}</span>
            </div>
          )}
        </div>

        {/* Center Controls: Undo/Redo + Before/After + Zoom */}
        <div className="flex items-center gap-1.5">
          <div className="flex items-center bg-[#0D0D0F] border border-[#242429] rounded-md p-0.5">
            <button
              onClick={handleUndo}
              disabled={!canUndo}
              title="Undo (Ctrl+Z)"
              className="p-1.5 rounded text-zinc-300 hover:bg-white/5 disabled:opacity-30 disabled:pointer-events-none"
            >
              <Undo2 className="w-3.5 h-3.5" />
            </button>
            <button
              onClick={handleRedo}
              disabled={!canRedo}
              title="Redo (Ctrl+Shift+Z)"
              className="p-1.5 rounded text-zinc-300 hover:bg-white/5 disabled:opacity-30 disabled:pointer-events-none"
            >
              <Redo2 className="w-3.5 h-3.5" />
            </button>
          </div>

          <div className="flex items-center bg-[#0D0D0F] border border-[#242429] rounded-md p-0.5">
            <button
              disabled={!metadata}
              onPointerDown={() => {
                prevCompareRef.current = transform.compareMode;
                updateTransform((p) => ({ ...p, compareMode: "original" }));
              }}
              onPointerUp={() => {
                const restore =
                  prevCompareRef.current === "original" ? "edited" : prevCompareRef.current;
                updateTransform((p) => ({ ...p, compareMode: restore }));
              }}
              onPointerLeave={() => {
                if (transform.compareMode === "original") {
                  updateTransform((p) => ({ ...p, compareMode: "edited" }));
                }
              }}
              title="Hold to view Original (\)"
              className={`flex items-center gap-1 px-2 py-1 rounded text-[11px] font-medium transition-colors disabled:opacity-30 ${
                transform.compareMode === "original"
                  ? "bg-amber-500/20 text-amber-300"
                  : "text-zinc-300 hover:bg-white/5"
              }`}
            >
              <Eye className="w-3.5 h-3.5" />
              <span>Original</span>
            </button>

            <button
              disabled={!metadata}
              onClick={() =>
                updateTransform((p) => ({
                  ...p,
                  compareMode: p.compareMode === "split" ? "edited" : "split",
                }))
              }
              title="Split-Screen Comparison"
              className={`flex items-center gap-1 px-2 py-1 rounded text-[11px] font-medium transition-colors disabled:opacity-30 ${
                transform.compareMode === "split"
                  ? "bg-amber-500/20 text-amber-300"
                  : "text-zinc-300 hover:bg-white/5"
              }`}
            >
              <Columns2 className="w-3.5 h-3.5" />
              <span>Split</span>
            </button>
          </div>

          <div className="flex items-center bg-[#0D0D0F] border border-[#242429] rounded-md p-0.5 text-[11px]">
            <button
              disabled={!metadata}
              onClick={fitToScreen}
              className="px-2 py-1 rounded text-zinc-300 hover:bg-white/5 disabled:opacity-30"
            >
              Fit
            </button>
            <button
              disabled={!metadata}
              onClick={zoom100}
              className="px-2 py-1 rounded text-zinc-300 hover:bg-white/5 disabled:opacity-30"
            >
              100%
            </button>
            <span className="px-2 font-mono text-zinc-400">
              {Math.round(transform.zoom * 100)}%
            </span>
          </div>
        </div>

        {/* Right: Export */}
        <div className="flex items-center gap-2">
          <button
            onClick={() => setExportOpen(true)}
            disabled={!metadata}
            title="Export Image (Ctrl+Shift+E)"
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-semibold bg-amber-500 hover:bg-amber-400 text-zinc-950 disabled:opacity-35 disabled:pointer-events-none transition-colors"
          >
            <Download className="w-3.5 h-3.5" />
            <span>Export</span>
          </button>
        </div>
      </header>

      {/* Main Workspace: Transparent Center Cutout + Right Inspector */}
      <div className="flex flex-1 min-h-0">
        {/* Transparent Viewport Cutout (wgpu renders directly behind this area) */}
        <main
          ref={viewportRef}
          onWheel={handleWheel}
          onDoubleClick={fitToScreen}
          onPointerDown={handleViewportPointerDown}
          onPointerMove={handleViewportPointerMove}
          onPointerUp={handleViewportPointerUp}
          className={`relative flex-1 bg-transparent overflow-hidden ${
            isPanning ? "cursor-grabbing" : spacePressed ? "cursor-grab" : "cursor-default"
          }`}
        >
          {!metadata && (
            <div className="absolute inset-0 flex flex-col items-center justify-center bg-[#0D0D0F] text-center p-6">
              <div className="w-14 h-14 rounded-2xl bg-[#16161A] border border-[#242429] flex items-center justify-center mb-4 shadow-lg">
                <Maximize2 className="w-6 h-6 text-amber-400" />
              </div>
              <h1 className="text-base font-semibold text-zinc-100 mb-1">
                Open a photo to begin editing
              </h1>
              <p className="text-xs text-zinc-500 max-w-xs mb-5">
                100% local, GPU-accelerated linear &amp; Oklab color pipeline. Zero cloud, zero
                telemetry.
              </p>
              <button
                onClick={handleOpenImage}
                className="flex items-center gap-2 px-4 py-2 rounded-lg text-xs font-semibold bg-amber-500 hover:bg-amber-400 text-zinc-950 transition-colors"
              >
                <FolderOpen className="w-4 h-4" />
                <span>Open Image (Ctrl+O)</span>
              </button>
            </div>
          )}

          {/* Split-Screen Draggable Handle */}
          {metadata && transform.compareMode === "split" && (
            <div
              onPointerDown={(e) => {
                e.stopPropagation();
                e.currentTarget.setPointerCapture(e.pointerId);
              }}
              onPointerMove={(e) => {
                if (e.buttons !== 1 || !viewportRef.current) return;
                const rect = viewportRef.current.getBoundingClientRect();
                const pos = Math.max(
                  0.02,
                  Math.min(0.98, (e.clientX - rect.left) / Math.max(rect.width, 1))
                );
                updateTransform((p) => ({ ...p, splitPos: pos }));
              }}
              style={{ left: `${transform.splitPos * 100}%` }}
              className="absolute top-0 bottom-0 -translate-x-1/2 w-5 cursor-ew-resize flex items-center justify-center z-20"
            >
              <div className="w-6 h-6 rounded-full bg-[#16161A] border border-zinc-300 shadow-lg flex items-center justify-center text-[10px] font-bold text-zinc-200">
                ↔
              </div>
            </div>
          )}

          {/* Subtle Toast */}
          {toast && (
            <div className="absolute bottom-4 left-1/2 -translate-x-1/2 px-3.5 py-2 rounded-lg bg-[#16161A]/95 border border-[#2C2C34] text-xs text-zinc-100 shadow-xl z-30">
              {toast}
            </div>
          )}
        </main>

        {/* Right Inspector Panel */}
        <aside className="w-80 shrink-0 bg-[#16161A] border-l border-[#242429] flex flex-col min-h-0">
          <Histogram data={histogram} hasImage={Boolean(metadata)} />

          <div className="flex-1 overflow-y-auto">
            <InspectorSection
              title="Light"
              icon={<Sun className="w-3.5 h-3.5" />}
              open={sectionsOpen.light}
              onToggle={() => setSectionsOpen((s) => ({ ...s, light: !s.light }))}
              onReset={() => handleResetGroup("light")}
              hasEdits={hasLightEdits}
              disabled={!metadata}
            >
              <TactileSlider
                label="Exposure"
                value={adjustments.exposure}
                min={-5}
                max={5}
                step={0.05}
                decimals={2}
                unit=" EV"
                disabled={!metadata}
                onStartDrag={startSliderDrag}
                onChange={(v) => previewSlider("exposure", v)}
                onCommit={(v) => commitSlider("exposure", v)}
              />
              <TactileSlider
                label="Brilliance"
                value={adjustments.brilliance}
                min={-100}
                max={100}
                disabled={!metadata}
                onStartDrag={startSliderDrag}
                onChange={(v) => previewSlider("brilliance", v)}
                onCommit={(v) => commitSlider("brilliance", v)}
              />
              <TactileSlider
                label="Highlights"
                value={adjustments.highlights}
                min={-100}
                max={100}
                disabled={!metadata}
                onStartDrag={startSliderDrag}
                onChange={(v) => previewSlider("highlights", v)}
                onCommit={(v) => commitSlider("highlights", v)}
              />
              <TactileSlider
                label="Shadows"
                value={adjustments.shadows}
                min={-100}
                max={100}
                disabled={!metadata}
                onStartDrag={startSliderDrag}
                onChange={(v) => previewSlider("shadows", v)}
                onCommit={(v) => commitSlider("shadows", v)}
              />
              <TactileSlider
                label="Contrast"
                value={adjustments.contrast}
                min={-100}
                max={100}
                disabled={!metadata}
                onStartDrag={startSliderDrag}
                onChange={(v) => previewSlider("contrast", v)}
                onCommit={(v) => commitSlider("contrast", v)}
              />
              <TactileSlider
                label="Brightness"
                value={adjustments.brightness}
                min={-100}
                max={100}
                disabled={!metadata}
                onStartDrag={startSliderDrag}
                onChange={(v) => previewSlider("brightness", v)}
                onCommit={(v) => commitSlider("brightness", v)}
              />
              <TactileSlider
                label="Black Point"
                value={adjustments.blackPoint}
                min={-100}
                max={100}
                disabled={!metadata}
                onStartDrag={startSliderDrag}
                onChange={(v) => previewSlider("blackPoint", v)}
                onCommit={(v) => commitSlider("blackPoint", v)}
              />
            </InspectorSection>

            <InspectorSection
              title="Color"
              icon={<Palette className="w-3.5 h-3.5" />}
              open={sectionsOpen.color}
              onToggle={() => setSectionsOpen((s) => ({ ...s, color: !s.color }))}
              onReset={() => handleResetGroup("color")}
              hasEdits={hasColorEdits}
              disabled={!metadata}
            >
              <TactileSlider
                label="Saturation"
                value={adjustments.saturation}
                min={-100}
                max={100}
                disabled={!metadata}
                onStartDrag={startSliderDrag}
                onChange={(v) => previewSlider("saturation", v)}
                onCommit={(v) => commitSlider("saturation", v)}
              />
              <TactileSlider
                label="Vibrance"
                value={adjustments.vibrance}
                min={-100}
                max={100}
                disabled={!metadata}
                onStartDrag={startSliderDrag}
                onChange={(v) => previewSlider("vibrance", v)}
                onCommit={(v) => commitSlider("vibrance", v)}
              />
              <TactileSlider
                label="Warmth"
                value={adjustments.warmth}
                min={-100}
                max={100}
                disabled={!metadata}
                accentGradient="linear-gradient(to right, #3b82f6, #52525b, #f59e0b)"
                onStartDrag={startSliderDrag}
                onChange={(v) => previewSlider("warmth", v)}
                onCommit={(v) => commitSlider("warmth", v)}
              />
              <TactileSlider
                label="Tint"
                value={adjustments.tint}
                min={-100}
                max={100}
                disabled={!metadata}
                accentGradient="linear-gradient(to right, #22c55e, #52525b, #ec4899)"
                onStartDrag={startSliderDrag}
                onChange={(v) => previewSlider("tint", v)}
                onCommit={(v) => commitSlider("tint", v)}
              />
            </InspectorSection>

            <InspectorSection
              title="Detail"
              icon={<Sliders className="w-3.5 h-3.5" />}
              open={sectionsOpen.detail}
              onToggle={() => setSectionsOpen((s) => ({ ...s, detail: !s.detail }))}
              onReset={() => handleResetGroup("detail")}
              hasEdits={hasDetailEdits}
              disabled={!metadata}
            >
              <TactileSlider
                label="Sharpness"
                value={adjustments.sharpness}
                min={0}
                max={100}
                disabled={!metadata}
                onStartDrag={startSliderDrag}
                onChange={(v) => previewSlider("sharpness", v)}
                onCommit={(v) => commitSlider("sharpness", v)}
              />
            </InspectorSection>

            <InspectorSection
              title="Effects"
              icon={<Sparkles className="w-3.5 h-3.5" />}
              open={sectionsOpen.effects}
              onToggle={() => setSectionsOpen((s) => ({ ...s, effects: !s.effects }))}
              onReset={() => handleResetGroup("effects")}
              hasEdits={hasEffectEdits}
              disabled={!metadata}
            >
              <TactileSlider
                label="Vignette"
                value={adjustments.vignetteIntensity}
                min={-100}
                max={100}
                disabled={!metadata}
                onStartDrag={startSliderDrag}
                onChange={(v) => previewSlider("vignetteIntensity", v)}
                onCommit={(v) => commitSlider("vignetteIntensity", v)}
              />
              <TactileSlider
                label="Vignette Radius"
                value={adjustments.vignetteRadius}
                min={0}
                max={100}
                defaultValue={50}
                disabled={!metadata}
                onStartDrag={startSliderDrag}
                onChange={(v) => previewSlider("vignetteRadius", v)}
                onCommit={(v) => commitSlider("vignetteRadius", v)}
              />
            </InspectorSection>
          </div>

          {/* Bottom Reset All Footer */}
          <div className="p-3 border-t border-[#242429] bg-[#121216]">
            <button
              onClick={() => handleResetGroup("all")}
              disabled={!metadata || !hasAnyEdits}
              className="w-full py-1.5 rounded-md text-xs font-medium border border-[#2C2C34] bg-[#1A1A20] hover:bg-[#24242C] text-zinc-300 disabled:opacity-35 disabled:pointer-events-none transition-colors"
            >
              Reset All Adjustments
            </button>
          </div>
        </aside>
      </div>

      <ExportModal
        isOpen={exportOpen}
        metadata={metadata}
        onClose={() => setExportOpen(false)}
        onExport={handleExport}
      />
    </div>
  );
}

export default App;
