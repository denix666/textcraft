# Large-document performance

## Workload and method

Measured on Linux/X11 with optimized release builds, using
`dummy-10000000-chars-lorem.txt`: 10,000,004 UTF-8 bytes/Unicode scalars,
1,472,000 whitespace-delimited words and one newline. This is predominantly one
very long logical line, rather than a conventional many-line source file.
Filesystem caches were warm in both runs. Results describe this machine and
workload, not a cross-platform benchmark or a comparison with another editor.

Native startup was timed from process creation until document text was visible
in the X11 window. Editing was measured from an injected key press until the
window title reflected the dirty document. Both versions received Ctrl+Home
first, then three insert/undo cycles at the beginning of the long line. Edit
times below are medians. Peak RSS is the process's Linux `VmHWM` value.

| Native release application | Before | After |
| --- | ---: | ---: |
| First visible document | 3,191 ms | 368 ms |
| Insert at the beginning | 2,545 ms | 28.4 ms |
| Peak resident memory | 4,877,772 KiB (4.65 GiB) | 88,160 KiB (86.1 MiB) |

The original file was never saved over. Native correctness checks saved a
separate copy and verified identical SHA-256, plus an unchanged modification
time and checksum for the source file.

## Why the previous editor was slow

- The multiline widget shaped the entire 10-million-character paragraph before
  drawing the first screen, retaining millions of glyphs and a huge galley.
- GUI input copied the complete string, diffed the complete document, rescanned
  statistics, and materialized a JSON report containing the complete text.
- The widget's own undo machinery and full-buffer cursor scans added work even
  when the core already owned the real history.

## Changes

- Ropey provides indexed Unicode scalar/byte/line access and local insert/remove
  operations. Saving keeps a shared rope snapshot and streams buffered chunks
  to the existing atomic-save implementation.
- `edit.replaceRange` records only the changed text. Character/line statistics
  use rope metadata; word counts examine the changed range and its neighbors.
- Local command dispatch returns a change flag instead of building a protocol
  report. The large editor has no complete mirrored edit buffer or widget undo
  snapshots.
- Above 128 KiB, the editor indexes visual rows and shapes only the viewport.
  Unwrapped long lines use horizontal tiles. After an edit, wrapping is
  recomputed until it rejoins an unchanged row, then the remaining index is
  reused. Idle frames do not traverse the document.
- Selection, keyboard navigation, clipboard, IME and search retain global
  character positions. Visual wrapping does not insert newlines into the data.
- Explicit CLI/MCP reports contain a bounded 65,536-character preview. Agents
  can read any further range with `document.inspect {start, limit}`.

## Reproduce the UI benchmark

This benchmark does not create a native window and never writes its input file:

```sh
TEXTCRAFT_BENCH_FILE="/tmp/dummy-10000000-chars-lorem.txt" \
  cargo test --release -p textcraft-ui performance_large_document -- --ignored --nocapture
```

It reports reading/model construction, application setup, first UI frame,
median idle/input frame times and Linux peak RSS. The measured optimized version
reported approximately 89 ms for loading/indexing, 5 ms setup, 87 ms first frame,
0.10 ms idle frames, 1.62 ms input frames and 31 MiB peak RSS in this windowless
test process. Native window/GPU initialization and presentation are outside these
frame measurements; use the native table above for end-to-end observations.

The legacy widget placed its initial caret at EOF; the virtual editor opens at
the beginning. Therefore initial-caret input numbers from this unit harness are
not used for the before/after native typing comparison.

## Validation and remaining costs

Tests compare incremental statistics and row indices with complete recomputation
after Unicode edits, replacements, line breaks and undo/redo. UI tests exercise
viewport-bounded shaping, global selection/copy/cut/paste, search, IME, navigation
and shared history. Native checks cover wrapped/unwrapped editing and exact
save roundtrips on the supplied 10-million-character document.

The whole document remains in memory. Initial loading and building wrap indices
are linear in file size; font/width changes rebuild visual rows. Bulk replacement,
explicit full-text compatibility access and searching can also scan/materialize
the full text. This change removes whole-document work from ordinary rendering
and local typing; it does not claim bounded memory for arbitrarily large files.

## egui/eframe 0.38 upgrade

The 0.37.0 and 0.38.0 builds use the same editor implementation, system fonts,
dark theme, 16 px monospace font, 1100 × 760 viewport and OpenGL renderer.
The comparison fixture contains exactly 10,000,000 ASCII characters in one logical
line, generated as `("word text sample " * 625000)[:10000000]`, without a newline.
Its SHA-256 is `6d0a488033e27b317925d2a5f8918fb20a8e7155957315a200226f46a44a23af`.
All runs use warm filesystem caches and never save the fixture.

Windowless measurements use the ignored `performance_large_document` release
test above, alternating the two compiled test executables for seven runs per
version. Each run measures five idle frames and five insertions at the beginning
of the document with word wrap enabled. The reported aggregate is the median of
the per-run medians; first-frame and loading times are medians across runs.
Peak RSS is the median of the processes' Linux `VmHWM` values.

Native measurements alternate five separate application processes per version on
Linux/X11, reversing the version order on alternate pairs. Startup ends when text pixels are visible in the document area,
sampled approximately every 3 ms. Input latency runs from an injected X11 key
press until the window title reflects the dirty document, with five insert/undo
cycles at the beginning in each wrap mode. Native peak RSS includes the window,
clipboard and graphics driver allocations. These native and windowless timings
measure different work and should not be compared directly.

Measured on an Intel Core i7-10850H with Linux 6.18.63, Rust 1.100.1 and the
workspace release profile (`lto = "thin"`). Values describe this machine and
fixture; they are not timing assertions for CI.

| Windowless release test | 0.37.0 | 0.38.0 |
| --- | ---: | ---: |
| Document loading/indexing | 53.96 ms | 54.64 ms |
| Application setup | 5.01 ms | 5.04 ms |
| First UI frame | 82.06 ms | 82.17 ms |
| Idle frame | 0.099 ms | 0.102 ms |
| Insert at the beginning | 1.905 ms | 1.931 ms |
| Peak RSS | 29.94 MiB | 29.75 MiB |

| Native release application | 0.37.0 | 0.38.0 |
| --- | ---: | ---: |
| First visible document | 254.94 ms | 286.08 ms |
| Insert at the beginning, wrap enabled | 21.46 ms | 22.47 ms |
| Insert at the beginning, wrap disabled | 24.64 ms | 20.63 ms |
| Peak RSS | 181.72 MiB | 182.11 MiB |

Frame processing, local editing and memory use remain close to the 0.37 baseline.
Native startup is approximately 31 ms (12%) slower in this comparison; the
windowless first-frame time is effectively unchanged. Native key-to-title
latencies vary with frame scheduling, so the small differences between wrap
modes do not establish an editing speedup or slowdown.

The upgraded release also passes the workspace tests and native small/large
document Copy/Cut/Paste, external clipboard, Undo and editor-mode transition
checks. English/Russian layouts and dark/light themes were inspected at 640 px
window width. Native validation covers Linux/X11; other window systems and
platforms were not exercised in this comparison.
