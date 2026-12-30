#![cfg(feature = "embedded-graphics")]

extern crate alloc;

use embedded_graphics::pixelcolor::{Gray8, Rgb565, Rgb888};
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics_readback::ReadbackTarget;
use st7789v2::commands;
use st7789v2::{
    ColorMode, ControllerInterface, DisplaySize, Framebuffer, ResetInterface, St7789v2,
    St7789v2Color, framebuffer_size,
};
use std::cell::RefCell;

// ---------------------------------------------------------------------------
// Mock interface that records all commands sent
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Call {
    Command(u8),
    CommandWithData(u8, Vec<u8>),
    Pixels(Vec<u8>),
}

/// Shared call log so we can inspect it after the driver takes ownership.
type CallLog = std::rc::Rc<RefCell<Vec<Call>>>;

struct MockInterface {
    calls: CallLog,
}

impl MockInterface {
    fn new() -> Self {
        Self {
            calls: std::rc::Rc::new(RefCell::new(Vec::new())),
        }
    }

    fn with_log(log: &CallLog) -> Self {
        Self {
            calls: std::rc::Rc::clone(log),
        }
    }
}

impl ControllerInterface for MockInterface {
    type Error = ();

    fn send_command(&mut self, cmd: u8) -> Result<(), ()> {
        self.calls.borrow_mut().push(Call::Command(cmd));
        Ok(())
    }

    fn send_command_with_data(&mut self, cmd: u8, data: &[u8]) -> Result<(), ()> {
        self.calls
            .borrow_mut()
            .push(Call::CommandWithData(cmd, data.to_vec()));
        Ok(())
    }

    fn send_pixels(&mut self, pixels: &[u8]) -> Result<(), ()> {
        self.calls.borrow_mut().push(Call::Pixels(pixels.to_vec()));
        Ok(())
    }
}

struct MockReset;

impl ResetInterface for MockReset {
    type Error = ();

    fn reset(&mut self) -> Result<(), ()> {
        Ok(())
    }
}

struct NoDelay;

impl embedded_hal::delay::DelayNs for NoDelay {
    fn delay_ns(&mut self, _ns: u32) {}
}

// ---------------------------------------------------------------------------
// framebuffer_size
// ---------------------------------------------------------------------------

#[test]
fn framebuffer_size_rgb565() {
    let size = DisplaySize::new(240, 240);
    assert_eq!(framebuffer_size(size, ColorMode::Rgb565), 240 * 240 * 2);
}

#[test]
fn framebuffer_size_rgb666() {
    let size = DisplaySize::new(240, 320);
    assert_eq!(framebuffer_size(size, ColorMode::Rgb666), 240 * 320 * 3);
}

// ---------------------------------------------------------------------------
// ColorMode
// ---------------------------------------------------------------------------

#[test]
fn colmod_params() {
    assert_eq!(ColorMode::Rgb565.colmod_param(), 0x55);
    assert_eq!(ColorMode::Rgb666.colmod_param(), 0x66);
    assert_eq!(ColorMode::Rgb565.bytes_per_pixel(), 2);
    assert_eq!(ColorMode::Rgb666.bytes_per_pixel(), 3);
}

// ---------------------------------------------------------------------------
// Color encoding
// ---------------------------------------------------------------------------

#[test]
fn rgb565_encode() {
    let color = Rgb565::new(0x1F, 0x3F, 0x1F); // white
    let mut buf = [0u8; 2];
    color.encode(&mut buf);
    assert_eq!(buf, [0xFF, 0xFF]);
}

#[test]
fn rgb565_encode_red() {
    let color = Rgb565::new(0x1F, 0, 0);
    let mut buf = [0u8; 2];
    color.encode(&mut buf);
    assert_eq!(buf, [0xF8, 0x00]);
}

#[test]
fn rgb565_encode_black() {
    let color = Rgb565::new(0, 0, 0);
    let mut buf = [0u8; 2];
    color.encode(&mut buf);
    assert_eq!(buf, [0x00, 0x00]);
}

#[test]
fn rgb888_encode() {
    let color = Rgb888::new(0xAA, 0xBB, 0xCC);
    let mut buf = [0u8; 3];
    color.encode(&mut buf);
    assert_eq!(buf, [0xAA, 0xBB, 0xCC]);
}

#[test]
fn gray8_encode() {
    let color = Gray8::new(0x42);
    let mut buf = [0u8; 1];
    color.encode(&mut buf);
    assert_eq!(buf, [0x42]);
}

#[test]
fn rgb565_fill_buf_uniform() {
    let mut buf = [0xFFu8; 10];
    Rgb565::fill_buf(Rgb565::new(0, 0, 0), &mut buf);
    assert!(buf.iter().all(|&b| b == 0x00));
}

#[test]
fn rgb565_fill_buf_non_uniform() {
    let color = Rgb565::new(0x1F, 0, 0); // 0xF800
    let mut buf = [0u8; 6];
    Rgb565::fill_buf(color, &mut buf);
    assert_eq!(buf, [0xF8, 0x00, 0xF8, 0x00, 0xF8, 0x00]);
}

#[test]
fn rgb888_fill_buf_uniform_gray() {
    let mut buf = [0u8; 9];
    Rgb888::fill_buf(Rgb888::new(0x55, 0x55, 0x55), &mut buf);
    assert!(buf.iter().all(|&b| b == 0x55));
}

#[test]
fn gray8_fill_buf() {
    let mut buf = [0u8; 4];
    Gray8::fill_buf(Gray8::new(0xAB), &mut buf);
    assert!(buf.iter().all(|&b| b == 0xAB));
}

// ---------------------------------------------------------------------------
// Unbuffered: default init
// ---------------------------------------------------------------------------

#[test]
fn unbuffered_default_init() {
    let size = DisplaySize::new(4, 4);
    let display = St7789v2::builder(MockInterface::new(), MockReset, size)
        .build(ColorMode::Rgb565, &mut NoDelay);
    assert!(display.is_ok());
}

// ---------------------------------------------------------------------------
// Unbuffered: custom init
// ---------------------------------------------------------------------------

#[test]
fn unbuffered_custom_init() {
    let size = DisplaySize::new(4, 4);
    static INIT: &[(u8, &[u8], u16)] = &[
        (0xB2, &[0x0B, 0x0B, 0x00, 0x33, 0x35], 0),
        (0x11, &[], 120),
        (0x29, &[], 0),
        (0x3A, &[0x55], 5),
    ];

    let display = St7789v2::builder(MockInterface::new(), MockReset, size)
        .with_init_commands(INIT)
        .build(ColorMode::Rgb565, &mut NoDelay);
    assert!(display.is_ok());
}

// ---------------------------------------------------------------------------
// Unbuffered: send_pixels / flush_pixels
// ---------------------------------------------------------------------------

#[test]
fn unbuffered_send_pixels() {
    let size = DisplaySize::new(2, 2);
    let mut display = St7789v2::builder(MockInterface::new(), MockReset, size)
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    let pixels = [0xF8, 0x00, 0xF8, 0x00, 0xF8, 0x00, 0xF8, 0x00];
    display.set_window(0, 0, 1, 1).unwrap();
    display.send_pixels(&pixels).unwrap();
}

#[test]
fn unbuffered_flush_pixels() {
    let size = DisplaySize::new(2, 2);
    let mut display = St7789v2::builder(MockInterface::new(), MockReset, size)
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    let pixels = [0u8; 2 * 2 * 2];
    display.flush_pixels(&pixels).unwrap();
}

#[test]
fn unbuffered_size() {
    let size = DisplaySize::new(240, 320);
    let display = St7789v2::builder(MockInterface::new(), MockReset, size)
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    let s = display.size();
    assert_eq!(s.width, 240);
    assert_eq!(s.height, 320);
}

// ---------------------------------------------------------------------------
// Buffered: build via .buffered()
// ---------------------------------------------------------------------------

#[test]
fn buffered_build() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;

    let display = St7789v2::builder(MockInterface::new(), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay);
    assert!(display.is_ok());
}

#[test]
fn buffered_custom_init() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;

    static INIT: &[(u8, &[u8], u16)] = &[
        (0xB2, &[0x0B, 0x0B, 0x00, 0x33, 0x35], 0),
        (0x11, &[], 10),
        (0x29, &[], 0),
        (0x3A, &[0x55], 0),
    ];

    let display = St7789v2::builder(MockInterface::new(), MockReset, size)
        .with_init_commands(INIT)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay);
    assert!(display.is_ok());
}

// ---------------------------------------------------------------------------
// Buffered: flush
// ---------------------------------------------------------------------------

#[test]
fn buffered_flush() {
    let size = DisplaySize::new(2, 2);
    const FB: usize = 2 * 2 * 2;

    let mut display = St7789v2::builder(MockInterface::new(), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    display.flush().unwrap();
}

/// An 8x6 buffered display and its call log, cleared after init.
fn buffered_8x6() -> (
    St7789v2<MockInterface, MockReset, st7789v2::Buffered<Rgb565>>,
    CallLog,
) {
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));
    let display = St7789v2::builder(
        MockInterface::with_log(&log),
        MockReset,
        DisplaySize::new(8, 6),
    )
    .buffered::<Rgb565>(Framebuffer::heap::<{ 8 * 6 * 2 }>())
    .build(ColorMode::Rgb565, &mut NoDelay)
    .unwrap();
    log.borrow_mut().clear();
    (display, log)
}

/// The window commands for columns `x0..=x1` and rows `y0..=y1`.
fn window(x0: u8, x1: u8, y0: u8, y1: u8) -> [Call; 2] {
    [
        Call::CommandWithData(0x2A, vec![0, x0, 0, x1]),
        Call::CommandWithData(0x2B, vec![0, y0, 0, y1]),
    ]
}

fn red(pixels: usize) -> Call {
    Call::Pixels([0xF8, 0x00].repeat(pixels))
}

#[test]
fn buffered_flush_sends_only_the_changed_columns() {
    let (mut display, log) = buffered_8x6();
    let area = Rectangle::new(Point::new(2, 1), Size::new(4, 2));
    display.fill_solid(&area, Rgb565::RED).unwrap();
    display.flush().unwrap();
    let mut want = window(2, 5, 1, 2).to_vec();
    want.push(red(8));
    assert_eq!(*log.borrow(), want);
}

#[test]
fn buffered_flush_widens_rows_to_whole_words() {
    let (mut display, log) = buffered_8x6();
    let area = Rectangle::new(Point::new(3, 1), Size::new(2, 1));
    display.fill_solid(&area, Rgb565::RED).unwrap();
    display.flush().unwrap();
    let black = [0u8, 0];
    let mut want = window(2, 5, 1, 1).to_vec();
    want.push(Call::Pixels(
        [&black[..], &[0xF8, 0, 0xF8, 0], &black].concat(),
    ));
    assert_eq!(*log.borrow(), want);
}

/// A buffered display `width` wide and `height` tall, and its call log.
fn buffered<const FB: usize>(
    width: u16,
    height: u16,
) -> (
    St7789v2<MockInterface, MockReset, st7789v2::Buffered<Rgb565>>,
    CallLog,
) {
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));
    let size = DisplaySize::new(width, height);
    let display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();
    log.borrow_mut().clear();
    (display, log)
}

#[test]
fn buffered_flush_widens_three_byte_rows_to_whole_words() {
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));
    let size = DisplaySize::new(8, 2);
    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb888>(Framebuffer::heap::<{ 8 * 2 * 3 }>())
        .build(ColorMode::Rgb666, &mut NoDelay)
        .unwrap();
    display
        .draw_iter([Pixel(Point::new(5, 1), Rgb888::RED)])
        .unwrap();
    log.borrow_mut().clear();
    display.flush().unwrap();
    // Four pixels are three words.
    let mut want = window(4, 7, 1, 1).to_vec();
    want.push(Call::Pixels(vec![0, 0, 0, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0]));
    assert_eq!(*log.borrow(), want);
}

#[test]
fn buffered_flush_gathers_rows_into_few_sends() {
    // 120-byte rows: 17 fit the driver's 2048-byte stage.
    let (mut display, log) = buffered::<{ 64 * 40 * 2 }>(64, 40);
    let area = Rectangle::new(Point::new(2, 0), Size::new(60, 40));
    display.fill_solid(&area, Rgb565::RED).unwrap();
    display.flush().unwrap();
    let mut want = vec![
        Call::CommandWithData(0x2A, vec![0, 2, 0, 61]),
        Call::CommandWithData(0x2B, vec![0, 0, 0, 39]),
    ];
    want.extend([red(17 * 60), red(17 * 60), red(6 * 60)]);
    assert_eq!(*log.borrow(), want);
}

#[test]
fn buffered_flush_sends_rows_wider_than_the_stage_alone() {
    // 2196-byte rows: wider than the driver's 2048-byte stage.
    let (mut display, log) = buffered::<{ 1100 * 2 * 2 }>(1100, 2);
    let area = Rectangle::new(Point::new(2, 0), Size::new(1098, 2));
    display.fill_solid(&area, Rgb565::RED).unwrap();
    display.flush().unwrap();
    let calls = log.borrow();
    assert_eq!(calls.len(), 4);
    assert_eq!(calls[2..], [red(1098), red(1098)]);
}

#[test]
fn buffered_flush_sends_whole_rows_as_one_slice() {
    let (mut display, log) = buffered_8x6();
    let area = Rectangle::new(Point::new(-2, 2), Size::new(12, 2));
    display.fill_solid(&area, Rgb565::RED).unwrap();
    display.flush().unwrap();
    let mut want = window(0, 7, 2, 3).to_vec();
    want.push(red(16));
    assert_eq!(*log.borrow(), want);
}

#[test]
fn buffered_flush_bounds_every_draw() {
    let (mut display, log) = buffered_8x6();
    // Two pixels, a clipped fill and a contiguous fill, partly off screen.
    display
        .draw_iter([
            Pixel(Point::new(5, 3), Rgb565::RED),
            Pixel(Point::new(9, 0), Rgb565::RED),
        ])
        .unwrap();
    let area = Rectangle::new(Point::new(3, -1), Size::new(1, 2));
    display.fill_solid(&area, Rgb565::RED).unwrap();
    let area = Rectangle::new(Point::new(2, 4), Size::new(2, 1));
    display.fill_contiguous(&area, [Rgb565::RED; 2]).unwrap();
    display.flush().unwrap();
    let calls = log.borrow();
    assert_eq!(calls[..2], window(2, 5, 0, 4));
    assert_eq!(calls.len(), 3);
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 5 * 4 * 2));
}

#[test]
fn buffered_draw_iter_bounds_pixels_in_any_order() {
    let (mut display, log) = buffered_8x6();
    let at = |x, y| Pixel(Point::new(x, y), Rgb565::RED);
    display
        .draw_iter([at(5, 2), at(2, 4), at(4, 1), at(3, 3)])
        .unwrap();
    display.flush().unwrap();
    let calls = log.borrow();
    assert_eq!(calls[..2], window(2, 5, 1, 4));
    assert_eq!(calls.len(), 3);
}

#[test]
fn buffered_draw_iter_bounds_match_the_pixels() {
    let mut seed = 1u32;
    let mut next = |n: i32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as i32 % n
    };
    for _ in 0..2000 {
        let (mut display, log) = buffered_8x6();
        let pixels: Vec<_> = (0..1 + next(8))
            .map(|_| Point::new(next(12) - 2, next(10) - 2))
            .collect();
        display
            .draw_iter(pixels.iter().map(|&p| Pixel(p, Rgb565::RED)))
            .unwrap();
        display.flush().unwrap();
        let on: Vec<_> = pixels
            .iter()
            .filter(|p| (0..8).contains(&p.x) && (0..6).contains(&p.y))
            .collect();
        let calls = log.borrow();
        if on.is_empty() {
            assert!(calls.is_empty(), "{pixels:?}");
            continue;
        }
        let x0 = on.iter().map(|p| p.x).min().unwrap() as u8 & !1;
        let x1 = on.iter().map(|p| p.x).max().unwrap() as u8 | 1;
        let y0 = on.iter().map(|p| p.y).min().unwrap() as u8;
        let y1 = on.iter().map(|p| p.y).max().unwrap() as u8;
        // Rows are sent as drawn.
        assert_eq!(calls[..2], window(x0, x1, y0, y1), "{pixels:?}");
    }
}

#[test]
fn buffered_marked_rows_flush_whole() {
    let (mut display, log) = buffered_8x6();
    display.mark_dirty(4, 5);
    display.flush().unwrap();
    let calls = log.borrow();
    assert_eq!(calls[..2], window(0, 7, 4, 5));
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 2 * 8 * 2));
    assert_eq!(calls.len(), 3);
}

// ---------------------------------------------------------------------------
// Buffered: hard_reset
// ---------------------------------------------------------------------------

#[test]
fn buffered_hard_reset() {
    let size = DisplaySize::new(2, 2);
    const FB: usize = 2 * 2 * 2;

    let mut display = St7789v2::builder(MockInterface::new(), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    display.hard_reset().unwrap();
}

// ---------------------------------------------------------------------------
// Buffered: set_window
// ---------------------------------------------------------------------------

#[test]
fn buffered_set_window() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;

    let mut display = St7789v2::builder(MockInterface::new(), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    display.set_window(0, 0, 3, 3).unwrap();
}

// ---------------------------------------------------------------------------
// Command constants
// ---------------------------------------------------------------------------

#[test]
fn standard_command_values() {
    assert_eq!(commands::SLPIN, 0x10);
    assert_eq!(commands::SLPOUT, 0x11);
    assert_eq!(commands::INVON, 0x21);
    assert_eq!(commands::DISPOFF, 0x28);
    assert_eq!(commands::DISPON, 0x29);
    assert_eq!(commands::CASET, 0x2A);
    assert_eq!(commands::RASET, 0x2B);
    assert_eq!(commands::RAMWR, 0x2C);
    assert_eq!(commands::RAMWRC, 0x3C);
    assert_eq!(commands::MADCTL, 0x36);
    assert_eq!(commands::COLMOD, 0x3A);
}

#[test]
fn mcs_command_values() {
    assert_eq!(commands::PORCTRL, 0xB2);
    assert_eq!(commands::GCTRL, 0xB7);
    assert_eq!(commands::VCOMS, 0xBB);
    assert_eq!(commands::PVGAMCTRL, 0xE0);
    assert_eq!(commands::NVGAMCTRL, 0xE1);
    assert_eq!(commands::PWCTRL1, 0xD0);
    assert_eq!(commands::CMD2EN, 0xDF);
    assert_eq!(commands::FRCTRL2, 0xC6);
    assert_eq!(commands::VDVVRHEN, 0xC2);
    assert_eq!(commands::VRHS, 0xC3);
    assert_eq!(commands::VDVS, 0xC4);
    assert_eq!(commands::GATECTRL, 0xE4);
}

// ---------------------------------------------------------------------------
// Unbuffered DrawTarget (.unbuffered::<COLOR>())
// ---------------------------------------------------------------------------

#[test]
fn unbuffered_draw_target_build() {
    let size = DisplaySize::new(4, 4);
    let display = St7789v2::builder(MockInterface::new(), MockReset, size)
        .unbuffered::<Rgb565>()
        .build(ColorMode::Rgb565, &mut NoDelay);
    assert!(display.is_ok());
}

#[test]
fn unbuffered_draw_target_fill_solid() {
    let size = DisplaySize::new(4, 4);
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .unbuffered::<Rgb565>()
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();

    let area = Rectangle::new(Point::new(1, 1), Size::new(2, 2));
    display.fill_solid(&area, Rgb565::RED).unwrap();

    let calls = log.borrow();

    assert!(
        calls.len() >= 3,
        "expected at least 3 calls, got {}",
        calls.len()
    );

    assert!(matches!(&calls[0], Call::CommandWithData(0x2A, _)));
    assert!(matches!(&calls[1], Call::CommandWithData(0x2B, _)));

    // 2 rows of pixels (2 pixels x 2 bytes = 4 bytes each)
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 4));
    assert!(matches!(&calls[3], Call::Pixels(p) if p.len() == 4));

    // Verify pixel data is red (0xF800 big-endian)
    if let Call::Pixels(ref data) = calls[2] {
        assert_eq!(data, &[0xF8, 0x00, 0xF8, 0x00]);
    }
}

#[test]
fn unbuffered_draw_target_clear() {
    let size = DisplaySize::new(2, 2);
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .unbuffered::<Rgb565>()
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();
    display.clear(Rgb565::BLACK).unwrap();

    let calls = log.borrow();
    assert_eq!(calls.len(), 4);
    if let Call::Pixels(ref data) = calls[2] {
        assert_eq!(data, &[0x00, 0x00, 0x00, 0x00]);
    }
}

#[test]
fn unbuffered_draw_target_draw_iter_single_pixel() {
    let size = DisplaySize::new(4, 4);
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .unbuffered::<Rgb565>()
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();

    let pixel = Pixel(Point::new(2, 3), Rgb565::BLUE);
    display.draw_iter([pixel]).unwrap();

    let calls = log.borrow();
    assert_eq!(calls.len(), 3);

    if let Call::CommandWithData(0x2A, ref data) = calls[0] {
        assert_eq!(data, &[0x00, 0x02, 0x00, 0x02]);
    } else {
        panic!("expected CASET");
    }

    if let Call::CommandWithData(0x2B, ref data) = calls[1] {
        assert_eq!(data, &[0x00, 0x03, 0x00, 0x03]);
    } else {
        panic!("expected RASET");
    }

    if let Call::Pixels(ref data) = calls[2] {
        assert_eq!(data, &[0x00, 0x1F]);
    }
}

#[test]
fn unbuffered_draw_target_skips_out_of_bounds() {
    let size = DisplaySize::new(4, 4);
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .unbuffered::<Rgb565>()
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();

    let pixel = Pixel(Point::new(10, 10), Rgb565::RED);
    display.draw_iter([pixel]).unwrap();

    assert!(
        log.borrow().is_empty(),
        "out-of-bounds pixel should not send anything"
    );
}

#[test]
fn unbuffered_draw_target_fill_contiguous() {
    let size = DisplaySize::new(4, 4);
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .unbuffered::<Rgb565>()
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();

    let area = Rectangle::new(Point::new(0, 0), Size::new(2, 2));
    let colors = [Rgb565::RED, Rgb565::GREEN, Rgb565::BLUE, Rgb565::WHITE];
    display.fill_contiguous(&area, colors).unwrap();

    let calls = log.borrow();
    assert_eq!(calls.len(), 4);

    if let Call::Pixels(ref data) = calls[2] {
        assert_eq!(data.len(), 4);
        assert_eq!(data[0..2], [0xF8, 0x00]);
        assert_eq!(data[2..4], [0x07, 0xE0]);
    }

    if let Call::Pixels(ref data) = calls[3] {
        assert_eq!(data[0..2], [0x00, 0x1F]);
        assert_eq!(data[2..4], [0xFF, 0xFF]);
    }
}

#[test]
fn unbuffered_draw_target_embedded_graphics_rect() {
    let size = DisplaySize::new(8, 8);
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .unbuffered::<Rgb565>()
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();

    Rectangle::new(Point::new(2, 2), Size::new(3, 3))
        .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
        .draw(&mut display)
        .unwrap();

    let calls = log.borrow();
    assert!(calls.len() >= 3);
    assert!(matches!(&calls[0], Call::CommandWithData(0x2A, _)));
    assert!(matches!(&calls[1], Call::CommandWithData(0x2B, _)));
}

// ---------------------------------------------------------------------------
// Dirty region tracking
// ---------------------------------------------------------------------------

#[test]
fn flush_skips_when_clean() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();
    display.flush().unwrap();

    assert!(
        log.borrow().is_empty(),
        "flush on clean display should be a no-op"
    );
}

#[test]
fn flush_sends_only_the_dirty_rectangle() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    let area = Rectangle::new(Point::new(2, 1), Size::new(2, 2));
    display.fill_solid(&area, Rgb565::RED).unwrap();

    log.borrow_mut().clear();
    display.flush().unwrap();

    let calls = log.borrow();
    assert!(matches!(&calls[0], Call::CommandWithData(0x2A, d) if d == &[0, 2, 0, 3]));
    assert!(matches!(&calls[1], Call::CommandWithData(0x2B, d) if d == &[0, 1, 0, 2]));
    assert_eq!(calls.len(), 3);
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 2 * 2 * 2));
}

#[test]
fn flush_resets_dirty_after_flush() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    display
        .fill_solid(
            &Rectangle::new(Point::new(0, 0), Size::new(2, 2)),
            Rgb565::RED,
        )
        .unwrap();
    display.flush().unwrap();

    log.borrow_mut().clear();
    display.flush().unwrap();
    assert!(
        log.borrow().is_empty(),
        "second flush should be a no-op after reset"
    );
}

#[test]
fn clear_marks_entire_display_dirty() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    display.clear(Rgb565::BLACK).unwrap();

    log.borrow_mut().clear();
    display.flush().unwrap();

    let calls = log.borrow();
    assert!(matches!(&calls[0], Call::CommandWithData(0x2A, d) if d == &[0, 0, 0, 3]));
    assert!(matches!(&calls[1], Call::CommandWithData(0x2B, d) if d == &[0, 0, 0, 3]));
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 32));
}

#[test]
fn draw_iter_tracks_the_dirty_rectangle() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    display
        .draw_iter([
            Pixel(Point::new(0, 1), Rgb565::RED),
            Pixel(Point::new(0, 3), Rgb565::BLUE),
        ])
        .unwrap();

    log.borrow_mut().clear();
    display.flush().unwrap();

    let calls = log.borrow();
    // Column 0, widened to a whole word
    assert!(matches!(&calls[0], Call::CommandWithData(0x2A, d) if d == &[0, 0, 0, 1]));
    assert!(matches!(&calls[1], Call::CommandWithData(0x2B, d) if d == &[0, 1, 0, 3]));
    assert_eq!(calls.len(), 3);
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 3 * 2 * 2));
}

#[test]
fn multiple_draws_expand_the_dirty_rectangle() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    display
        .fill_solid(
            &Rectangle::new(Point::new(0, 0), Size::new(1, 1)),
            Rgb565::RED,
        )
        .unwrap();
    display
        .fill_solid(
            &Rectangle::new(Point::new(0, 3), Size::new(1, 1)),
            Rgb565::BLUE,
        )
        .unwrap();

    log.borrow_mut().clear();
    display.flush().unwrap();

    let calls = log.borrow();
    // Column 0, widened to a whole word
    assert!(matches!(&calls[0], Call::CommandWithData(0x2A, d) if d == &[0, 0, 0, 1]));
    assert!(matches!(&calls[1], Call::CommandWithData(0x2B, d) if d == &[0, 0, 0, 3]));
    assert_eq!(calls.len(), 3);
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 4 * 2 * 2));
}

#[test]
fn full_flush_sends_everything() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    display
        .fill_solid(
            &Rectangle::new(Point::new(0, 2), Size::new(1, 1)),
            Rgb565::RED,
        )
        .unwrap();

    log.borrow_mut().clear();
    display.full_flush().unwrap();

    let calls = log.borrow();
    assert!(matches!(&calls[0], Call::CommandWithData(0x2A, d) if d == &[0, 0, 0, 3]));
    assert!(matches!(&calls[1], Call::CommandWithData(0x2B, d) if d == &[0, 0, 0, 3]));
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 32));
}

#[test]
fn partial_flush_sends_rows_directly() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();
    display.partial_flush(1, 2, 1, 2).unwrap();

    let calls = log.borrow();
    assert_eq!(calls.len(), 4);
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 4));
    assert!(matches!(&calls[3], Call::Pixels(p) if p.len() == 4));
}

#[test]
fn mark_dirty_for_direct_framebuffer_writes() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    let fb = display.framebuffer_mut();
    fb[0] = 0xFF;
    display.mark_dirty(2, 3);

    log.borrow_mut().clear();
    display.flush().unwrap();

    let calls = log.borrow();
    assert!(matches!(&calls[1], Call::CommandWithData(0x2B, d) if d == &[0, 2, 0, 3]));
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 16));
}

#[test]
fn is_clean_reflects_state() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;

    let mut display = St7789v2::builder(MockInterface::new(), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    assert!(display.is_clean());

    display
        .fill_solid(
            &Rectangle::new(Point::new(0, 0), Size::new(1, 1)),
            Rgb565::RED,
        )
        .unwrap();
    assert!(!display.is_clean());

    display.flush().unwrap();
    assert!(display.is_clean());
}

// ---------------------------------------------------------------------------
// Double-buffered
// ---------------------------------------------------------------------------

#[test]
fn double_buffered_build() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;

    let display = St7789v2::builder(MockInterface::new(), MockReset, size)
        .double_buffered::<Rgb565>(Framebuffer::heap::<FB>(), Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay);
    assert!(display.is_ok());
}

#[test]
fn double_buffered_swap_and_flush() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .double_buffered::<Rgb565>(Framebuffer::heap::<FB>(), Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    // Draw to back buffer
    display.clear(Rgb565::RED).unwrap();

    // Swap and flush front
    display.swap_buffers();
    log.borrow_mut().clear();
    display.flush_front().unwrap();

    let calls = log.borrow();
    assert!(matches!(&calls[0], Call::CommandWithData(0x2A, _)));
    assert!(matches!(&calls[1], Call::CommandWithData(0x2B, _)));
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 32));
}

// ---------------------------------------------------------------------------
// Read-back
// ---------------------------------------------------------------------------

#[test]
fn decode_inverts_encode() {
    let mut buf = [0u8; 3];
    for c in [
        Rgb565::RED,
        Rgb565::new(5, 37, 19),
        Rgb565::WHITE,
        Rgb565::BLACK,
    ] {
        c.encode(&mut buf[..2]);
        assert_eq!(Rgb565::decode(&buf[..2]), c);
    }
    for c in [Rgb888::new(1, 2, 3), Rgb888::WHITE] {
        c.encode(&mut buf);
        assert_eq!(Rgb888::decode(&buf), c);
    }
    Gray8::new(77).encode(&mut buf[..1]);
    assert_eq!(Gray8::decode(&buf[..1]), Gray8::new(77));
}

#[test]
fn buffered_reads_back_what_was_drawn() {
    let (mut display, _log) = buffered_8x6();
    let area = Rectangle::new(Point::new(2, 1), Size::new(4, 2));
    display.fill_solid(&area, Rgb565::RED).unwrap();
    Pixel(Point::new(7, 5), Rgb565::GREEN)
        .draw(&mut display)
        .unwrap();

    assert_eq!(display.read_pixel(Point::new(2, 1)), Some(Rgb565::RED));
    assert_eq!(display.read_pixel(Point::new(7, 5)), Some(Rgb565::GREEN));
    assert_eq!(display.read_pixel(Point::new(0, 0)), Some(Rgb565::BLACK));
    assert_eq!(display.read_pixel(Point::new(8, 0)), None);

    let mut out = [Rgb565::BLUE; 4];
    let n = display.read_area(&Rectangle::new(Point::new(5, 2), Size::new(4, 1)), &mut out);
    assert_eq!(n, 3);
    assert_eq!(
        out,
        [Rgb565::RED, Rgb565::BLACK, Rgb565::BLACK, Rgb565::BLUE]
    );
}

#[test]
fn double_buffered_reads_back_the_frame_being_drawn() {
    const FB: usize = 4 * 4 * 2;
    let mut display = St7789v2::builder(MockInterface::new(), MockReset, DisplaySize::new(4, 4))
        .double_buffered::<Rgb565>(Framebuffer::heap::<FB>(), Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();
    display.clear(Rgb565::RED).unwrap();
    assert_eq!(display.read_pixel(Point::new(3, 3)), Some(Rgb565::RED));
}

// ---------------------------------------------------------------------------
// Power management
// ---------------------------------------------------------------------------

#[test]
fn sleep_in_out() {
    let size = DisplaySize::new(4, 4);
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();
    display.sleep_in(&mut NoDelay).unwrap();
    display.sleep_out(&mut NoDelay).unwrap();

    let calls = log.borrow();
    assert!(matches!(&calls[0], Call::Command(0x10))); // SLPIN
    assert!(matches!(&calls[1], Call::Command(0x11))); // SLPOUT
}

#[test]
fn display_on_off() {
    let size = DisplaySize::new(4, 4);
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();
    display.display_off().unwrap();
    display.display_on().unwrap();

    let calls = log.borrow();
    assert!(matches!(&calls[0], Call::Command(0x28))); // DISPOFF
    assert!(matches!(&calls[1], Call::Command(0x29))); // DISPON
}

#[test]
fn set_madctl() {
    let size = DisplaySize::new(4, 4);
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();
    display.set_madctl(0x78).unwrap(); // Horizontal + BGR

    let calls = log.borrow();
    assert!(matches!(&calls[0], Call::CommandWithData(0x36, d) if d == &[0x78]));
}

#[test]
fn set_brightness() {
    let size = DisplaySize::new(4, 4);
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();
    display.set_brightness(0xFF).unwrap();

    let calls = log.borrow();
    assert!(matches!(&calls[0], Call::CommandWithData(0x51, d) if d == &[0xFF]));
}

// ---------------------------------------------------------------------------
// Drawing past the left and top edges
// ---------------------------------------------------------------------------

/// 5x5 areas with nothing on an 8x6 display, one past each edge, and an
/// empty one on it.
fn invisible_areas() -> [Rectangle; 5] {
    let size = Size::new(5, 5);
    [
        Rectangle::new(Point::new(-10, 1), size),
        Rectangle::new(Point::new(1, -10), size),
        Rectangle::new(Point::new(10, 1), size),
        Rectangle::new(Point::new(1, 10), size),
        Rectangle::new(Point::zero(), Size::zero()),
    ]
}

fn double_buffered_8x6() -> St7789v2<MockInterface, MockReset, st7789v2::DoubleBuffered<Rgb565>> {
    St7789v2::builder(MockInterface::new(), MockReset, DisplaySize::new(8, 6))
        .double_buffered::<Rgb565>(
            Framebuffer::heap::<{ 8 * 6 * 2 }>(),
            Framebuffer::heap::<{ 8 * 6 * 2 }>(),
        )
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap()
}

#[test]
fn buffered_fill_solid_ignores_invisible_areas() {
    for area in invisible_areas() {
        let (mut display, _) = buffered_8x6();
        display.fill_solid(&area, Rgb565::RED).unwrap();
        assert!(display.is_clean(), "{area:?}");
        assert!(display.framebuffer().iter().all(|&b| b == 0), "{area:?}");
    }
}

#[test]
fn double_buffered_fill_solid_ignores_invisible_areas() {
    for area in invisible_areas() {
        let mut display = double_buffered_8x6();
        display.fill_solid(&area, Rgb565::RED).unwrap();
        assert!(
            display.back_buffer_mut().iter().all(|&b| b == 0),
            "{area:?}"
        );
    }
}

#[test]
fn unbuffered_fill_solid_ignores_invisible_areas() {
    for area in invisible_areas() {
        let log = CallLog::default();
        let mut display = St7789v2::builder(
            MockInterface::with_log(&log),
            MockReset,
            DisplaySize::new(8, 6),
        )
        .unbuffered::<Rgb565>()
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();
        log.borrow_mut().clear();
        display.fill_solid(&area, Rgb565::RED).unwrap();
        assert!(log.borrow().is_empty(), "{area:?}");
    }
}

#[test]
fn double_buffered_fill_contiguous_ignores_invisible_areas() {
    for area in invisible_areas() {
        let mut display = double_buffered_8x6();
        display.fill_contiguous(&area, [Rgb565::RED; 25]).unwrap();
        assert!(
            display.back_buffer_mut().iter().all(|&b| b == 0),
            "{area:?}"
        );
    }
}

#[test]
fn double_buffered_fill_contiguous_clips_to_the_display() {
    // Hangs over each corner in turn; every source pixel is distinct.
    for top_left in [
        Point::new(-2, -3),
        Point::new(5, -3),
        Point::new(-2, 3),
        Point::new(5, 3),
    ] {
        let area = Rectangle::new(top_left, Size::new(5, 5));
        let color = |i: usize| Rgb565::new(i as u8 + 1, 0, 0);
        let mut want = [0u8; 8 * 6 * 2];
        for (i, p) in area.points().enumerate() {
            if (0..8).contains(&p.x) && (0..6).contains(&p.y) {
                let at = (p.y * 8 + p.x) as usize * 2;
                color(i).encode(&mut want[at..at + 2]);
            }
        }
        let mut display = double_buffered_8x6();
        display.fill_contiguous(&area, (0..25).map(color)).unwrap();
        assert_eq!(display.back_buffer_mut(), want, "{area:?}");
    }
}

// ---------------------------------------------------------------------------
// Configurations build() must reject
// ---------------------------------------------------------------------------

/// Asserts that a build fails as misconfigured, before touching the panel.
macro_rules! assert_rejected {
    ($mode:expr, $($buffering:tt)*) => {{
        let log = CallLog::default();
        let result = St7789v2::builder(
            MockInterface::with_log(&log),
            MockReset,
            DisplaySize::new(8, 6),
        )
        .$($buffering)*
        .build($mode, &mut NoDelay);
        assert!(matches!(
            result,
            Err(st7789v2::DriverError::InvalidConfiguration(_))
        ));
        assert!(log.borrow().is_empty());
    }};
}

#[test]
fn build_rejects_a_color_the_color_mode_does_not_match() {
    // Big enough for any format, so only the color can be at fault.
    const FB: usize = 8 * 6 * 3;
    macro_rules! every_buffering {
        ($color:ty, $mode:expr) => {
            assert_rejected!($mode, unbuffered::<$color>());
            assert_rejected!($mode, buffered::<$color>(Framebuffer::heap::<FB>()));
            assert_rejected!(
                $mode,
                double_buffered::<$color>(Framebuffer::heap::<FB>(), Framebuffer::heap::<FB>())
            );
        };
    }
    // The controller has no one-byte pixel format.
    every_buffering!(Gray8, ColorMode::Rgb565);
    every_buffering!(Gray8, ColorMode::Rgb666);
    every_buffering!(Rgb888, ColorMode::Rgb565);
    every_buffering!(Rgb565, ColorMode::Rgb666);
}

#[test]
fn build_rejects_a_framebuffer_smaller_than_the_display() {
    const FB: usize = 8 * 6 * 2;
    const SHORT: usize = FB - 1;
    let mode = || ColorMode::Rgb565;
    assert_rejected!(mode(), buffered::<Rgb565>(Framebuffer::heap::<SHORT>()));
    assert_rejected!(
        mode(),
        double_buffered::<Rgb565>(Framebuffer::heap::<SHORT>(), Framebuffer::heap::<FB>())
    );
    assert_rejected!(
        mode(),
        double_buffered::<Rgb565>(Framebuffer::heap::<FB>(), Framebuffer::heap::<SHORT>())
    );
}

// ---------------------------------------------------------------------------
// Rows and framebuffers past the display
// ---------------------------------------------------------------------------

#[test]
fn mark_dirty_ignores_rows_past_the_display() {
    let (mut display, log) = buffered_8x6();
    display.mark_dirty(6, 9);
    display.mark_dirty(500, 600);
    assert!(display.is_clean());
    display.flush().unwrap();
    assert!(log.borrow().is_empty());
}

#[test]
fn mark_dirty_clips_to_the_last_row() {
    let (mut display, log) = buffered_8x6();
    display.mark_dirty(4, u16::MAX);
    display.flush().unwrap();
    let calls = log.borrow();
    assert_eq!(calls[..2], window(0, 7, 4, 5));
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 2 * 8 * 2));
}

#[test]
fn mark_dirty_ignores_an_empty_band() {
    let (mut display, log) = buffered_8x6();
    display.mark_dirty(3, 2);
    assert!(display.is_clean());
    // Nor does it stretch what is already marked.
    display.mark_dirty(4, 5);
    display.mark_dirty(1, 0);
    display.flush().unwrap();
    assert_eq!(log.borrow()[..2], window(0, 7, 4, 5));
}

#[test]
fn whole_frame_flushes_send_one_frame_of_a_larger_framebuffer() {
    const FRAME: usize = 8 * 6 * 2;
    const BIG: usize = FRAME + 32;
    let size = DisplaySize::new(8, 6);
    let sent = |log: &CallLog| -> usize {
        let calls = log.take();
        calls
            .iter()
            .map(|c| if let Call::Pixels(p) = c { p.len() } else { 0 })
            .sum()
    };

    let log = CallLog::default();
    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<BIG>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();
    display.full_flush().unwrap();
    assert_eq!(sent(&log), FRAME);

    let log = CallLog::default();
    let mut display = St7789v2::builder(MockInterface::with_log(&log), MockReset, size)
        .double_buffered::<Rgb565>(Framebuffer::heap::<BIG>(), Framebuffer::heap::<BIG>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();
    display.flush().unwrap();
    assert_eq!(sent(&log), FRAME);
    display.flush_front().unwrap();
    assert_eq!(sent(&log), FRAME);
}
