import React, { useState } from "react";
import { X, Download } from "lucide-react";
import type { ExportFormat, ImageMetadata } from "../types";

interface ExportModalProps {
  isOpen: boolean;
  metadata: ImageMetadata | null;
  onClose: () => void;
  onExport: (format: ExportFormat, quality: number) => Promise<void>;
}

export const ExportModal: React.FC<ExportModalProps> = ({
  isOpen,
  metadata,
  onClose,
  onExport,
}) => {
  const [format, setFormat] = useState<ExportFormat>("jpeg");
  const [quality, setQuality] = useState<number>(92);
  const [exporting, setExporting] = useState(false);

  if (!isOpen || !metadata) return null;

  const handleConfirm = async () => {
    setExporting(true);
    try {
      await onExport(format, quality);
      onClose();
    } finally {
      setExporting(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 backdrop-blur-sm">
      <div className="w-[380px] rounded-xl bg-[#16161A] border border-[#2C2C34] shadow-2xl overflow-hidden">
        <div className="flex items-center justify-between px-4 py-3 border-b border-[#242429]">
          <h2 className="text-sm font-semibold text-zinc-100">Export Full-Resolution Image</h2>
          <button
            onClick={onClose}
            className="p-1 rounded-md text-zinc-400 hover:text-zinc-100 hover:bg-white/5"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-4 space-y-4">
          <div className="rounded-lg bg-[#0D0D0F] border border-[#242429] px-3 py-2.5 text-xs text-zinc-400 flex justify-between">
            <span className="truncate max-w-[200px] text-zinc-200 font-medium">
              {metadata.fileName}
            </span>
            <span className="font-mono text-zinc-400">
              {metadata.width} × {metadata.height} px
            </span>
          </div>

          <div>
            <label className="block text-[11px] font-medium uppercase tracking-wider text-zinc-400 mb-2">
              Format
            </label>
            <div className="grid grid-cols-3 gap-2">
              {(["jpeg", "png", "webp"] as ExportFormat[]).map((fmt) => (
                <button
                  key={fmt}
                  onClick={() => setFormat(fmt)}
                  className={`py-2 rounded-lg text-xs font-medium uppercase border transition-colors ${
                    format === fmt
                      ? "bg-amber-500/15 border-amber-400/70 text-amber-300"
                      : "bg-[#0D0D0F] border-[#242429] text-zinc-400 hover:text-zinc-200"
                  }`}
                >
                  {fmt}
                </button>
              ))}
            </div>
          </div>

          {format === "jpeg" && (
            <div>
              <div className="flex items-center justify-between mb-1.5">
                <label className="text-[11px] font-medium uppercase tracking-wider text-zinc-400">
                  JPEG Quality
                </label>
                <span className="text-xs font-mono text-amber-400">{quality}%</span>
              </div>
              <input
                type="range"
                min={10}
                max={100}
                value={quality}
                onChange={(e) => setQuality(Number(e.target.value))}
                className="w-full accent-amber-400 cursor-pointer"
              />
            </div>
          )}
        </div>

        <div className="flex items-center justify-end gap-2 px-4 py-3 border-t border-[#242429] bg-[#121216]">
          <button
            onClick={onClose}
            disabled={exporting}
            className="px-3 py-1.5 rounded-lg text-xs font-medium text-zinc-400 hover:text-zinc-100 hover:bg-white/5"
          >
            Cancel
          </button>
          <button
            onClick={handleConfirm}
            disabled={exporting}
            className="flex items-center gap-1.5 px-3.5 py-1.5 rounded-lg text-xs font-semibold bg-amber-500 hover:bg-amber-400 text-zinc-950 disabled:opacity-50"
          >
            <Download className="w-3.5 h-3.5" />
            {exporting ? "Rendering..." : "Export..."}
          </button>
        </div>
      </div>
    </div>
  );
};
