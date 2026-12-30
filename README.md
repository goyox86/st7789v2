# st7789v2

A `no_std` driver for the Sitronix ST7789V2 display controller (up to 240x320,
262K colors).

## Features

- Works over any bus, through `ControllerInterface`, and any reset line, through
  `ResetInterface`.
- `embedded-graphics` `DrawTarget`, with or without a framebuffer.
- Sends only the rectangle that changed.
- Framebuffer read-back through `ReadbackTarget`.
- `Rgb565` with `ColorMode::Rgb565`, `Rgb888` with `ColorMode::Rgb666`.
- Your panel's own init sequence, with `with_init_commands()`.
- Constants for the datasheet's commands, in `commands`.

It needs `alloc`.

## Usage

```toml
[dependencies]
st7789v2 = "0.2"
```

```rust,ignore
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, PrimitiveStyle};
use st7789v2::{ColorMode, DisplaySize, Framebuffer, St7789v2, framebuffer_size};

const SIZE: DisplaySize = DisplaySize::new(240, 320);
const FB_SIZE: usize = framebuffer_size(SIZE, ColorMode::Rgb565);

let mut display = St7789v2::builder(interface, reset, SIZE)
    .with_init_commands(PANEL_INIT)
    .buffered::<Rgb565>(Framebuffer::heap::<FB_SIZE>())
    .build(ColorMode::Rgb565, &mut delay)?;

Circle::new(Point::new(100, 100), 50)
    .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
    .draw(&mut display)
    .unwrap(); // cannot fail

display.flush()?;
```

`PANEL_INIT` is a list of `(command, parameters, delay_ms)`. It replaces the
default sequence, so it must also set COLMOD, leave sleep and turn the display on.

The default sequence turns color inversion on, as IPS panels usually need. If
yours does not, send `commands::INVOFF` after `build()`.

### Modes

| Builder call         | Framebuffers | To show a frame                        |
| -------------------- | ------------ | -------------------------------------- |
| `.buffered()`        | 1            | `flush()`, sends what changed          |
| `.double_buffered()` | 2            | `swap_buffers()`, then `flush_front()` |
| `.unbuffered()`      | none         | nothing, each draw goes to the panel   |
| none                 | none         | `set_window()`, then `send_pixels()`   |

The last one is not a `DrawTarget`, and the only one without the default
`embedded-graphics` feature.

In the buffered mode, call `mark_dirty()` after writing to `framebuffer_mut()`,
or `full_flush()` to send everything.

### Implementing `ControllerInterface` for SPI

```rust,ignore
use embedded_hal::{digital::OutputPin, spi::SpiDevice};
use st7789v2::{ControllerInterface, commands};

struct SpiInterface<SPI, DC> {
    spi: SPI,
    dc: DC, // low for commands, high for data
    writing: bool,
}

impl<SPI: SpiDevice, DC: OutputPin> ControllerInterface for SpiInterface<SPI, DC> {
    type Error = SPI::Error;

    fn send_command(&mut self, cmd: u8) -> Result<(), Self::Error> {
        self.writing = false;
        let _ = self.dc.set_low();
        self.spi.write(&[cmd])?;
        let _ = self.dc.set_high();
        Ok(())
    }

    fn send_command_with_data(&mut self, cmd: u8, data: &[u8]) -> Result<(), Self::Error> {
        self.send_command(cmd)?;
        self.spi.write(data)
    }

    fn send_pixels(&mut self, pixels: &[u8]) -> Result<(), Self::Error> {
        if !self.writing {
            self.send_command(commands::RAMWR)?;
            self.writing = true;
        }
        self.spi.write(pixels)
    }
}
```

`send_pixels()` may be called several times per window. Send RAMWR (`0x2C`) only
for the first pixels after a command, and continue from there in later calls.

`ResetInterface::reset()` must hold the line low for at least 10 µs, then wait
120 ms.

## Datasheet

[ST7789V2 V1.0](https://files.waveshare.com/wiki/common/ST7789V2.pdf)

## Acknowledgements

Based on the design of
[sh8601-rs](https://github.com/theembeddedrustacean/sh8601-rs).

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
