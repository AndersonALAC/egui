# TrackPaint patch to epaint 0.36.1

`text/fonts.rs`: retain the existing `Arc<FontData>` behind the parser Blob instead of cloning
`Cow::Owned` system-font bytes. Public APIs, font contents, parsing and rendering stay unchanged.
Unit tests verify allocation identity, survival of a remaining reader, release after the last
reader, and static-font bytes. The shell regression covers Chinese and toolbar glyphs.

Upstream package licenses are retained. Recheck this adapter when upgrading epaint.
