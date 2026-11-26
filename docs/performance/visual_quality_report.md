# Visual Quality Validation Report (Phase D)

- **Device GPU:** `NVIDIA GeForce RTX 3060` (VRAM detected: `12288 MB`, RAM: `65291 MB`, CPU threads: `24`)
- **Input Reference:** Lossless `ffv1` 1080x1920 @ 30fps (90 frames, 3.0s) + PCM 48kHz stereo
- **Encoder Profile:** ClipForge `production_video_quality_args` (`yuv420p`, `aac 320k 48kHz`, `+faststart`, defaults unchanged)

| Encoder | Status | Encode (ms) | Size (KB) | SSIM (All) | PSNR (Avg dB) | Frames | A/V Dur Delta (s) | Res / FPS |
|---|---|---:|---:|---:|---:|---:|---:|---|
| `h264_nvenc` | PASSED | 598 | 7439.5 | 0.98642 | 31.93 | 90 | 0.0000 | 1080x1920 @ 30/1 |
| `h264_qsv` | PASSED | 1046 | 4107.4 | 0.98572 | 31.93 | 90 | 0.0000 | 1080x1920 @ 30/1 |
| `h264_amf` | NOT AVAILABLE on this host (smoke test failed/unsupported) | - | - | - | - | - | - | - |
| `libx264` | PASSED | 521 | 4880.3 | 0.98589 | 31.90 | 90 | 0.0000 | 1080x1920 @ 30/1 |

> Note: Default encoder fallback chain (`NVENC -> QSV -> AMF -> libx264`) was intentionally NOT changed.
