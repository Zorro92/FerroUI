# Xbox ANGLE probe

FerroUI ANGLE Probe is a native UWP sample for Xbox Series X|S in Developer Mode. It uses the same linked ANGLE build as the Xbox host and supplies its own D3D11 device, EGL context and DXGI swap chains. It runs in normal app mode and queries the app's current memory limit. Phase A measures the paths a video player needs.

## Run the sample

Download the signed `xbox-angle-probe-msix` artifact from the **Xbox UWP** workflow on `xbox-angle-probe`. Install the MSIX and its certificate in Xbox Device Portal, or use the existing deployment script with the workflow run ID.

```sh
XBOX_HOST=<console-address> FERROUI_RUN_ID=<run-id> scripts/uwp/console/deploy-xbox.sh --app probe
```

The probe starts automatically. The presentation cases show their patterns for about three seconds. The last static pattern indicates that the suite reached its summary. **View** exits. **B** or **Escape** skips the current case at the next dispatcher checkpoint. Capture the display when the log says `SHOWING`. Visual output on SDR does not establish HDR presentation or preservation of values above 1.0.

The workflow uses the optimized `fast-release` profile with line tables and PDBs. A manual run can set `apps` to `probe`. Sample-only pushes select the affected apps, and shared changes select all three. Runs with a static Skia archive upload it for 30 days under `skia-binaries-x86_64-pc-windows-msvc-static`.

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

Pending the first console run.
