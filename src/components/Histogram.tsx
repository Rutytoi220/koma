import React, { useEffect, useRef } from "react";
import type { HistogramData } from "../types";

interface HistogramProps {
  data: HistogramData | null;
  hasImage: boolean;
}

export const Histogram: React.FC<HistogramProps> = ({ data, hasImage }) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const dpr = window.devicePixelRatio || 1;
    const w = canvas.clientWidth;
    const h = canvas.clientHeight;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
    }

    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    // Subtle quarter-grid lines
    ctx.strokeStyle = "rgba(255, 255, 255, 0.05)";
    ctx.lineWidth = 1;
    for (let i = 1; i < 4; i++) {
      const gx = (w * i) / 4;
      ctx.beginPath();
      ctx.moveTo(gx, 0);
      ctx.lineTo(gx, h);
      ctx.stroke();
    }

    if (!hasImage || !data || data.maxCount === 0) return;

    // Use a gentle log/sqrt compression so shadows & peaks are both readable
    const scaleY = (count: number) => {
      const norm = Math.sqrt(count / Math.max(data.maxCount, 1));
      return h - Math.min(1, norm) * (h - 6);
    };

    const drawChannel = (bins: number[], fillStyle: string, strokeStyle: string) => {
      ctx.beginPath();
      ctx.moveTo(0, h);
      for (let i = 0; i < 256; i++) {
        const x = (i / 255) * w;
        const y = scaleY(bins[i] ?? 0);
        ctx.lineTo(x, y);
      }
      ctx.lineTo(w, h);
      ctx.closePath();
      ctx.fillStyle = fillStyle;
      ctx.fill();

      ctx.beginPath();
      for (let i = 0; i < 256; i++) {
        const x = (i / 255) * w;
        const y = scaleY(bins[i] ?? 0);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.strokeStyle = strokeStyle;
      ctx.lineWidth = 1;
      ctx.stroke();
    };

    ctx.globalCompositeOperation = "screen";
    drawChannel(data.r, "rgba(239, 68, 68, 0.30)", "rgba(248, 113, 113, 0.8)");
    drawChannel(data.g, "rgba(34, 197, 94, 0.30)", "rgba(74, 222, 128, 0.8)");
    drawChannel(data.b, "rgba(59, 130, 246, 0.30)", "rgba(96, 165, 250, 0.8)");
    ctx.globalCompositeOperation = "source-over";
    drawChannel(data.luma, "rgba(244, 244, 245, 0.14)", "rgba(244, 244, 245, 0.65)");
  }, [data, hasImage]);

  return (
    <div className="px-3.5 pt-3 pb-2.5 border-b border-[#242429]">
      <div className="flex items-center justify-between mb-1.5">
        <span className="text-[11px] font-medium uppercase tracking-wider text-zinc-400">
          Histogram
        </span>
        <span className="text-[10px] font-mono text-zinc-500">RGB / Luma</span>
      </div>
      <div className="relative h-24 w-full rounded-md bg-[#0D0D0F] border border-[#242429] overflow-hidden">
        <canvas ref={canvasRef} className="w-full h-full block" />
        {!hasImage && (
          <div className="absolute inset-0 flex items-center justify-center text-[11px] text-zinc-600">
            No image loaded
          </div>
        )}
      </div>
    </div>
  );
};
