# labor-scope

Shows, measures and records the three channels of a
[Labor Scope](https://www.ericasynths.lv/edu-diy-labor-scope-3236/) on the computer, and changes its settings. That is
the oscilloscope add-on for the Erica Synths x Moritz Klein EDU DIY Labor. This is unofficial.

It has a window, a live view for the terminal, a command line, and an MCP server for AI assistants. It also works
without a Scope, with made-up signals.

![The window with three channels, their values and the knobs](https://raw.githubusercontent.com/Chri5thian/labor-scope-firmware/main/window.png)

## The program

    cargo install --locked labor-scope
    labor-scope --demo          # the window, with made-up signals
    labor-scope watch --demo    # the live view in the terminal
    labor-scope --help

Before the final 2.0 it is not on crates.io: then add `--git https://github.com/Chri5thian/labor-scope-firmware`, also below.

This builds the program on your own computer, which takes some minutes. On Linux and macOS the window
needs [a few things](https://github.com/Chri5thian/labor-scope-firmware/blob/main/docs/install.md#build-it-yourself) for that. Without the window it does not:

    cargo install --locked labor-scope --no-default-features

There are also [installers](https://github.com/Chri5thian/labor-scope-firmware/blob/main/docs/install.md) for Windows, macOS and Linux, and
[instructions](https://github.com/Chri5thian/labor-scope-firmware#what-is-included) for each part.

## In your own program

    cargo add labor-scope --no-default-features

```rust
use labor_scope::{link::Source, trace::{Measured, Setup}};

fn main() -> std::io::Result<()> {
    let mut scope = Source::demo(); // or Source::open(None)? for the only Scope that is connected
    let picture = scope.read()?;
    let setup = Setup::default().fitted(&picture);
    for channel in 0..3 {
        println!("{:?}", Measured::new(&picture, channel, &setup));
    }
    Ok(())
}
```

With version 2 of the firmware you also get every sample, 48048 a second, for your own signal processing. `meters` calculates
spectrum, note, mean, RMS and Lissajous figure from them.
[The Rust packages](https://github.com/Chri5thian/labor-scope-firmware/blob/main/docs/rust.md) explains all of this, with a
filter as an example.

There are more programs to start from in
[examples](https://github.com/Chri5thian/labor-scope-firmware/tree/main/rust/labor-scope/examples), and
[docs.rs](https://docs.rs/labor-scope) has all functions.

## Which firmware

The picture and its measurements work with every firmware. New pictures only come while the Scope has its scope screen open
and runs. Changing settings, recording every sample and the other screens
need [version 2](https://github.com/Chri5thian/labor-scope-firmware#two-lines-of-firmware), which you build yourself.

## License

MIT
