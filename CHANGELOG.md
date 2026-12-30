# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `Buffered` and `DoubleBuffered` implement `ReadbackTarget` from
  `embedded-graphics-readback`, reading pixels back from the framebuffer.
- License texts.

### Changed

- **Breaking:** `St7789v2Color` has a new required method, `decode`, the inverse
  of `encode`.
- **Breaking:** `flush()` sends only the changed rectangle, not whole rows,
  and may call `send_pixels` several times for one window. A
  `ControllerInterface` must send RAMWR only for the first pixels after a
  command, and continue from there in later calls.
- `Rgb565` fills write two pixels per store.
- **Breaking:** `build()` returns `InvalidConfiguration` when the color type does not match
  the `ColorMode`, or a framebuffer is smaller than the display. `Gray8`
  matches no mode, as the controller has no one-byte pixel format.

### Fixed

- `fill_solid` past the left or top edge no longer panics (buffered modes) or
  sends a bogus window (unbuffered).
- Double-buffered `fill_contiguous` from a negative position no longer panics.
- `Framebuffer::heap` no longer passes the buffer through the stack, which
  overflowed it in debug builds.
- `mark_dirty` ignores rows past the display, which made `flush` panic.
- `full_flush`, `flush_front` and the double-buffered `flush` send one frame
  of a framebuffer larger than the display, not all of it.

## [0.1.0] - 2026-03-30

### Added

- Initial release.
- Core driver: `ControllerInterface`, `ResetInterface` traits, builder pattern,
  `set_window`, `send_pixels`, sleep, MADCTL, brightness.
- Full ST7789V2 command set from the datasheet (V1.0, Sitronix, 2016/11),
  including Command Table 2 (manufacturer registers).
- `embedded-graphics` cargo feature (on by default) with:
  - Three buffering modes: unbuffered `DrawTarget`, single-buffered with dirty
    band tracking, double-buffered.
  - `DrawTarget` implementations for all buffered modes.
  - `St7789v2Color` trait with optimized impls for Rgb565, Rgb888, Gray8.
- `Framebuffer` type supporting static and heap allocation.
- `DriverResult<T, IFACE, RST>` type alias for cleaner function signatures.
- Comprehensive test suite (47 tests).
