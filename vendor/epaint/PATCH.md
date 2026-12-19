# Nabi View Unicode layout extension

[epaint 0.38.1](https://crates.io/crates/epaint/0.38.1) was published on 2026-12-15.
The archive identifies [the upstream commit](https://github.com/emilk/egui/tree/4c9460b644b27168d16fdadf646f4390aab2250f/crates/epaint).
Its SHA-256 digest, verified against the crates.io index on 2026-12-17, is
`7e3c896059bf64a121101c8f6c2f45d067f95a8856e197f31a1b362c3e7380ba`.
Original MIT/Apache-2.0 licenses and upstream source notices are retained.

The upstream HarfRust shaping, font fallback, TTC/variation handling, rasterizers,
and color glyph support remain in use. This patch adds Unicode bidirectional run
segmentation and visual line placement while preserving source strings and one
logical glyph slot per Unicode scalar for cursor and selection indexing.

Shaping runs also respect script and embedding-direction boundaries. Shaped
clusters retain their visual glyph parts in a cached RGBA atlas composition, then
share the advance across their logical characters. Line wrapping and elision do
not divide these clusters. RTL caret hit testing follows visual positions;
backgrounds and decorations follow visual runs. Atlas compositions are discarded
with the atlas cache and use the existing glyph-size limit.

The patch adds unicode-bidi 0.3.18 and unicode-script 0.5.9 (both MIT/Apache-2.0).
It passes the run direction to HarfRust's reusable shaping buffer and updates
harfrust to 0.16.2, skrifa to 0.50.0, vello_cpu to 0.5.0 and parking_lot to 0.13.0.
No font data is redistributed by this patch. See the generated distribution
notices for complete dependency license texts.

Reentrant-lock panic tests require debug assertions because release locks
intentionally do not detect deadlocks.
