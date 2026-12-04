# Xbox ANGLE probe

FerroUI ANGLE Probe is a native UWP sample for Xbox Series X|S in Developer Mode. It uses the same linked ANGLE build as the Xbox host and supplies its own D3D11 device, EGL context and DXGI swap chains. It runs in normal app mode and queries the app's current memory limit. Phase A measures the paths a video player needs.

## Run the sample

Download the signed `xbox-angle-probe-msix` artifact from the **Xbox UWP** workflow on `xbox-angle-probe`. Install the MSIX and its certificate in Xbox Device Portal, or use the existing deployment script with the workflow run ID.

```sh
XBOX_HOST=<console-address> FERROUI_RUN_ID=<run-id> scripts/uwp/console/deploy-xbox.sh --app probe
```

The probe starts automatically. The presentation cases show their patterns for about three seconds. The last static pattern indicates that the suite reached its summary. **View** exits. **B** or **Escape** skips the current case at the next dispatcher checkpoint. Capture the display when the log says `SHOWING`. Visual output on SDR does not establish HDR presentation or preservation of values above 1.0.

The workflow uses the optimized `xbox-test` profile (release without LTO, panic = abort) with line tables and PDBs. A manual run can set `apps` to `probe`. Sample-only pushes select the affected apps, and shared changes select all three. Runs with a static Skia archive upload it for 30 days under `skia-binaries-x86_64-pc-windows-msvc-static`.

## Measurements

| Record | What it measures |
| --- | --- |
| `capabilities` | EGL and GLES versions, strings, extensions, EGL config renderability, component widths and type, ES context version, maximum texture size, D3D11 feature level and adapter, Xbox memory limit and DXGI video memory. |
| `memory`, `memory_programs` | Memory before graphics initialization, after D3D11 creation, after EGL initialization, after context and first present, after linking 20 programs, and at the end. Memory deltas are in bytes. DXGI values are process usage and budget for node zero in each memory segment. The probe samples after the swap-chain, external-texture, and upload groups. The linked programs remain live through the upload group. The final cleanup sample follows EGL teardown, decoder release, and D3D11 ClearState, Flush, and Trim. The primary D3D11 device remains live to support the summary screen. |
| `swap_chain`, `swap_chain_4k` | Double-buffered CoreWindow flip-sequential surfaces in BGRA8, RGB10A2 and RGBA16F at the window's physical size, plus a BGRA8 4K attempt. Reports color-space support flags and HRESULTs for G22/P709, PQ/P2020, and linear P709, the containing output's DXGI description when available, EGL config selection, native-precision gradient readback and Present HRESULT. FP16 samples include values greater than 1.0. On SDR, check the GPU readback independently of Present. |
| `display_hdmi`, `display_hdr10_switch` | Current HDMI mode and modes with SMPTE ST 2084 support. `display_hdr: unsupported` means no HDR10 request is made. With a reported HDR10 mode, the probe requests Eotf2084, shows the PQ case, and requests default-mode restoration. It also requests restoration on suspend, exit and panic. |
| `external_texture` | BGRA8, RGBA16F, RGB10A2, NV12 and P010 input at 1080p and 4K. Uses same-device pbuffers, legacy EGL share handles, textures opened on ANGLE's device from legacy and NT handles, and EGLImage, including a direct second-device attempt. Shader verification reads from a 1080p GPU target. Planar images bind both planes and use full-range BT.709 for NV12 and BT.2020 for P010. |
| `texture_upload` | Twenty finish-bounded samples each for RGBA8 `glTexImage2D` and `glTexSubImage2D`, at 1080p and 4K. ES 3 also measures an upload from a preloaded pixel unpack buffer. That rate excludes filling the PBO. MB/s uses decimal megabytes. |

The `import` subrecord checks whether EGL accepts and binds a fresh resource before the producer writes a frame. A successful import has separate synchronization and readback results. Planar pbuffer routes that return `EGL_BAD_PARAMETER` are recorded as unsupported. Presentation attempts report the EGL surface and context configuration IDs. A color format that returns `EGL_BAD_MATCH` on the base context is retried with a context created from the surface config. The probe explicitly requests float configs when `EGL_EXT_pixel_format_float` is available.

External texture timings use 120 frames per path. The import-and-draw pass uses a fixed input. The producer handoff runs separate `UpdateSubresource` and GPU `CopyResource` passes with alternating frames. The GPU copy source textures are filled before timing starts. Both passes synchronize, re-import and verify pixels to catch stale copies of video planes. A D3D11 EVENT query and Flush order writes for resources without a keyed mutex. Keyed resources move from producer key 0 to consumer key 1 and back. CPU wall times include `glFinish`. GPU timing on the import-and-draw pass uses `GL_EXT_disjoint_timer_query` or D3D11 timestamps, with disjoint samples omitted.

## Read the results

In Xbox Device Portal, open **File Explorer**, **LocalAppData**, and the `FerroUI.AngleProbe_*` package folder. Download `LocalState/angle-probe-results.json` and `LocalState/ferroui-uwp.log`. The probe replaces the JSON after each case so a partial run can still be inspected.

The JSON is an array of records. Each contains `name`, `parameters`, `status`, `detail`, `errors`, and `measurements`. Check `status` before reading measurements. `unsupported` identifies a missing feature or prerequisite. A `failed` record keeps the library error or a verification mismatch. An `interrupted` record indicates that the case was stopped at a checkpoint. Independent DXGI results such as Present and color-space negotiation retain their own HRESULTs in the measurements. Timing summaries include sample count, minimum, median, maximum and unit.

```sh
jq '.[] | select(.name == "external_texture") | [.parameters.format, .parameters.route, .status]' angle-probe-results.json
```

## Results

First complete run: Xbox Series X|S, build 0.1.23 (workflow run 47306975733), SDR display at 1920x1080, 59.94 Hz. ANGLE 2.1.19767 (git hash 7b0bc3d196d4) on Direct3D 11 feature level 11_0, OpenGL ES 3.0, maximum texture size 16384. The app's memory limit is 1 GiB (normal app mode). Summary: 75 ok, 22 unsupported, 10 failed; every failure is the expected direct second-device EGLImage attempt.

That run had another app suspended in the background. A second run with no other app resident (only the system shell) gave the same results: the medians of the 96 texture timings differ by 1.5 % (largest single difference 18 %, one 4K RGBA16F path), upload rates by 0.4 % (one 1080p case 15 % lower), and every memory reading within 4 %, with the same DXGI budget (1210 MiB). A suspended app does not affect these measurements.

### Textures from another device (decoder path)

| Route | BGRA8 | RGBA16F | RGB10A2 | NV12 | P010 |
| --- | --- | --- | --- | --- | --- |
| Same device, pbuffer | ok | ok | ok | unsupported | unsupported |
| Same device, EGLImage | ok | ok | ok | ok | ok |
| Legacy share handle opened on ANGLE's device, pbuffer | ok | ok | ok | unsupported | unsupported |
| Legacy share handle opened on ANGLE's device, EGLImage | ok | ok | ok | ok | ok |
| NT handle + keyed mutex opened on ANGLE's device, pbuffer | ok | ok | ok | unsupported | unsupported |
| NT handle + keyed mutex opened on ANGLE's device, EGLImage | ok | ok | ok | ok | ok |
| `EGL_D3D_TEXTURE_2D_SHARE_HANDLE_ANGLE` | unsupported (extension not exposed) | | | | |
| Second device's texture given directly to `eglCreateImageKHR` | failed, `EGL_BAD_PARAMETER` (expected: the texture must belong to ANGLE's device) | | | | |

Every `ok` route was verified by reading back pixels after the YUV or RGB conversion. Planar formats work only as EGLImages, one per plane (`EGL_ANGLE_image_d3d11_texture`).

Median GPU time of import plus a full-screen draw into a 1080p target, per frame:

| Source | Same device | Opened shared handle | NT handle + keyed mutex |
| --- | --- | --- | --- |
| 1080p BGRA8 / RGB10A2 | 0.27 ms | 0.27 ms | 0.72–0.82 ms |
| 1080p NV12 / P010 | 0.25 ms | 0.25 ms | 0.79–0.80 ms |
| 4K BGRA8 / RGB10A2 | 0.57–0.58 ms | 0.57–0.58 ms | 1.11–1.20 ms |
| 4K NV12 | 0.30 ms | 0.29 ms | 0.86 ms |
| 4K P010 | 0.41 ms | 0.42 ms | 0.99 ms |
| 4K RGBA16F | 1.01–1.17 ms | 1.00–1.17 ms | 1.60–1.63 ms |

The decode-to-display path with a GPU-side producer write (`CopyResource` on the second device, then synchronisation, import, draw and `glFinish`) takes a median of 1.0–2.1 ms of CPU wall time per 1080p frame and 1.9–3.6 ms per 4K NV12/P010 frame. The variant with a full-frame CPU `UpdateSubresource` (not what a hardware decoder does) takes 3.6–10 ms at 1080p and 9–33 ms at 4K and is dominated by that CPU write.

### HDR and 10-bit presentation

| Swap chain | Colour spaces accepted by `SetColorSpace1` | EGL config | Readback |
| --- | --- | --- | --- |
| BGRA8 1080p | G22/P709, G2084/P2020 | 8-bit | matches |
| RGB10A2 1080p | G22/P709, G2084/P2020 (PQ) | 10-bit (101) with a context from the same config | matches |
| RGBA16F 1080p | G10/P709 (scRGB linear) | float (76) with a context from the same config | matches, values 1.25 and 1.875 preserved |
| BGRA8 3840x2160 | G22/P709, G2084/P2020 | 8-bit | matches |

The 10-bit and float configs fail `eglMakeCurrent` with `EGL_BAD_MATCH` on the base context and work with a context created from the surface's config. The display reports no HDR10 mode (SDR), so no HDMI mode switch was made and real HDR output is not verified. DXGI reports the output as 270 cd/m² peak.

### Memory

| Stage | App memory | DXGI local |
| --- | --- | --- |
| Process start | 5 MiB | 0 MiB |
| After D3D11 device | 12 MiB | 2 MiB |
| After EGL initialisation | 12 MiB | 2 MiB |
| After context and first present (includes 2 swap-chain buffers) | 42 MiB | 20 MiB |
| After linking 20 programs | 26 MiB | 3 MiB |
| After the swap-chain tests | 25 MiB | 4 MiB |
| After the external-texture tests | 185 MiB | 37 MiB |
| After the upload tests | 297 MiB | 167 MiB |
| After EGL teardown, ClearState, Flush and Trim | 96 MiB | 82 MiB |

ANGLE's own cost is small (under 10 MiB to initialise). The growth during the texture and upload groups is the test resources themselves (up to 4K RGBA16F, two devices); not all of it returns after cleanup and Trim, which is worth a follow-up if a long-running app shows the same pattern.

### Texture upload (RGBA8, median of 20)

| Size | `glTexImage2D` from client memory | `glTexSubImage2D` from client memory | From a preloaded pixel unpack buffer |
| --- | --- | --- | --- |
| 1920x1080 | 2684 MB/s | 2550 MB/s | 3695–3715 MB/s |
| 3840x2160 | 2799 MB/s | 2806 MB/s | 3968–3985 MB/s |

### Other findings

- `EGL_ANDROID_blob_cache` is exposed, so a persistent program cache (Phase B) is possible.
- `EGL_ANGLE_stream_producer_d3d_texture`, `EGL_KHR_stream` and `GL_OES_EGL_image_external` are exposed; `EGL_EXT_gl_colorspace_bt2020_pq` is not (the colour space is set on the DXGI swap chain instead).
