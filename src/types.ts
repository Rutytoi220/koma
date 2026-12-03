export interface Adjustments {
  exposure: number;
  brilliance: number;
  highlights: number;
  shadows: number;
  contrast: number;
  brightness: number;
  blackPoint: number;
  saturation: number;
  vibrance: number;
  warmth: number;
  tint: number;
  sharpness: number;
  vignetteIntensity: number;
  vignetteRadius: number;
}

export const DEFAULT_ADJUSTMENTS: Adjustments = {
  exposure: 0,
  brilliance: 0,
  highlights: 0,
  shadows: 0,
  contrast: 0,
  brightness: 0,
  blackPoint: 0,
  saturation: 0,
  vibrance: 0,
  warmth: 0,
  tint: 0,
  sharpness: 0,
  vignetteIntensity: 0,
  vignetteRadius: 50,
};

export type AdjustmentGroup = "light" | "color" | "detail" | "effects" | "all";

export type CompareMode = "edited" | "original" | "split";

export interface ViewportBounds {
  x: number;
  y: number;
  width: number;
  height: number;
  windowWidth: number;
  windowHeight: number;
  scaleFactor: number;
}

export interface ViewTransform {
  zoom: number;
  panX: number;
  panY: number;
  compareMode: CompareMode;
  splitPos: number;
}

export interface HistogramData {
  r: number[];
  g: number[];
  b: number[];
  luma: number[];
  maxCount: number;
}

export interface ImageMetadata {
  path: string;
  fileName: string;
  width: number;
  height: number;
  format: string;
}

export interface HistoryState {
  adjustments: Adjustments;
  canUndo: boolean;
  canRedo: boolean;
  undoCount: number;
  redoCount: number;
}

export type ExportFormat = "png" | "jpeg" | "webp";

export interface ExportOptions {
  path: string;
  format: ExportFormat;
  quality: number;
}
