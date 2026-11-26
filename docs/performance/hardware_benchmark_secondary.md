# Hardware Validation Benchmark Run (SECONDARY)

- **Timestamp:** 2026-11-26T09:45:37.7471253+07:00
- **Classification:** **SECONDARY**
- **CPU:** `12th Gen Intel(R) Core(TM) i9-12900`
- **RAM:** `63.76 GB`
- **GPU:** `NVIDIA GeForce RTX 3060, 12288 MiB, 610.88`
- **Flutter Micro-Benchmark (`baseline_perf_test.dart`):** PASS in `2583 ms` (`trial_p50=1.11ms`, `trial_p95=3.97ms`, `ClipEditController` 25 rapid edits -> 1 PUT in `10ms`)
- **Visual Quality Matrix (`visual_quality_test`):** PASS in `8795 ms` (detail di [visual_quality_report.md](visual_quality_report.md))
- **Media Matrix 720p/1080p/4K + Portrait/Landscape + HEVC/60fps (`media_matrix_tests`):** PASS in `8613 ms`

> Peringatan PRD: Hasil perangkat SECONDARY tidak boleh digunakan sebagai bukti performa perangkat PRIMARY (`i5-10300H + GTX 1650 Ti 4 GB`).
