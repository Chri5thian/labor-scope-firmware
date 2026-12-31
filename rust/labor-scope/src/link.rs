//! The connection. The firmware's own USB serial port answers an 8 byte request with one of
//! the eight parts of the picture.

use std::{
    f32::consts::TAU,
    io::{self, Read, Write},
    time::{Duration, Instant},
};

use serialport::{SerialPort, SerialPortType};

use crate::trace::{BYTES, CHANNELS, COLUMNS, SAMPLE_RATE, Trace};

const VENDOR: u16 = 0x381A;
const PRODUCT: u16 = 0x1002;
/// Never 1200: that restarts the Scope into its update mode.
const BAUD: u32 = 115_200;
const _: () = assert!(BAUD != 1200);
const TIMEOUT: Duration = Duration::from_millis(500);
const PART: usize = 768;

#[derive(Clone, Copy)]
enum Command {
    First = 1,
    Next = 2,
}

/// Names of the serial ports of all connected Scopes.
pub fn find() -> io::Result<Vec<String>> {
    let ports = serialport::available_ports()?;
    Ok(ports.into_iter().filter(|p| is_scope(&p.port_type)).map(|p| p.port_name).collect())
}

fn is_scope(kind: &SerialPortType) -> bool {
    matches!(kind, SerialPortType::UsbPort(usb) if (usb.vid, usb.pid) == (VENDOR, PRODUCT))
}

/// Where pictures come from.
pub enum Source {
    Usb(Link<Box<dyn SerialPort>>),
    Demo(Demo),
}

impl Source {
    /// Opens the Scope on `port`, or the only one that is connected.
    pub fn open(port: Option<&str>) -> io::Result<Self> {
        let name = match port {
            Some(name) => name.to_owned(),
            None => {
                let mut found = find()?;
                match found.len() {
                    0 => {
                        return Err(io::Error::new(
                            io::ErrorKind::NotFound,
                            "No Labor Scope found. Is it connected with a USB cable and switched on?",
                        ));
                    }
                    1 => found.remove(0),
                    _ => {
                        return Err(io::Error::other(format!(
                            "More than one Labor Scope found. Choose a port: {}",
                            found.join(", ")
                        )));
                    }
                }
            }
        };
        let port = serialport::new(&name, BAUD).timeout(TIMEOUT).open().map_err(|e| {
            io::Error::other(format!(
                "Cannot open {name}. Is another program using the Scope? ({e})"
            ))
        })?;
        Ok(Self::Usb(Link::new(port)))
    }

    pub fn demo() -> Self {
        Self::Demo(Demo(Instant::now()))
    }

    pub fn read(&mut self) -> io::Result<Trace> {
        match self {
            Self::Usb(link) => link.read(),
            Self::Demo(demo) => Ok(demo.read()),
        }
    }
}

pub struct Link<P> {
    port: P,
    /// Bytes of an earlier, broken off transfer may still come in.
    dirty: bool,
}

impl<P: Read + Write> Link<P> {
    pub fn new(port: P) -> Self {
        Self { port, dirty: true }
    }

    pub fn read(&mut self) -> io::Result<Trace> {
        if self.dirty {
            self.drain()?;
        }
        self.dirty = true;
        let mut bytes = [0; BYTES];
        let mut command = Command::First;
        for part in bytes.as_chunks_mut::<PART>().0 {
            self.request(command, part)?;
            command = Command::Next;
        }
        // The Scope does not hold its picture during the transfer. If a part has changed by now, a
        // new one came in between.
        let mut torn = false;
        for (i, part) in bytes.as_chunks::<PART>().0.iter().enumerate() {
            let mut again = [0; PART];
            self.request(if i == 0 { Command::First } else { Command::Next }, &mut again)?;
            if again != *part {
                torn = true;
                break;
            }
        }
        self.dirty = false;
        let mut trace = Trace::from_bytes(&bytes);
        trace.torn = torn;
        Ok(trace)
    }

    fn request(&mut self, command: Command, part: &mut [u8]) -> io::Result<()> {
        self.port.write_all(&[0xEE, 0xFF, 0xC0, 0xA5, 0, 0, command as u8, 0])?;
        self.port.flush()?;
        self.port.read_exact(part).map_err(|e| match e.kind() {
            io::ErrorKind::TimedOut => io::Error::new(e.kind(), "The Scope does not answer."),
            _ => e,
        })
    }

    fn drain(&mut self) -> io::Result<()> {
        let mut rest = [0; PART];
        // At most what the Scope's buffers can hold, so this always ends.
        for _ in 0..32 {
            match self.port.read(&mut rest) {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::TimedOut => break,
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
}

/// Made-up signals, to try the program without a Scope: a sine, a sawtooth and slow noise-free
/// steps, as the Scope would send them with its start settings.
pub struct Demo(Instant);

impl Demo {
    fn read(&mut self) -> Trace {
        let now = self.0.elapsed().as_secs_f32();
        let mut values = Vec::with_capacity(BYTES / 2);
        for channel in 0..CHANNELS {
            let column = |i: usize| {
                let t = (i as f32 - COLUMNS as f32 / 2.0) / SAMPLE_RATE as f32;
                let volts = match channel {
                    0 => 5.0 * (t * 440.0 * TAU).sin() * (0.8 + 0.2 * (now * 2.0).sin()),
                    1 => 8.0 * ((t * 220.0).rem_euclid(1.0) - 0.5),
                    _ => 2.0 + (now * 0.5 * TAU).sin(),
                };
                (volts * 1000.0) as i16
            };
            // One sample per column, so the lowest is also the highest.
            for _ in 0..2 {
                values.extend((0..COLUMNS).flat_map(|i| column(i).to_le_bytes()));
            }
        }
        // The Scope finishes a picture every 11 ms.
        std::thread::sleep(Duration::from_millis(11));
        Trace::from_bytes(values.as_slice().try_into().expect("three channels of 512 pairs"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_scope() {
        let usb = |vid, pid| {
            let (serial_number, manufacturer, product) = (None, None, None);
            let info = serialport::UsbPortInfo { vid, pid, serial_number, manufacturer, product };
            is_scope(&SerialPortType::UsbPort(info))
        };
        assert!(usb(0x381A, 0x1002));
        assert!(!usb(0x381A, 0x1003) && !usb(0x0925, 0x1002));
        assert!(!is_scope(&SerialPortType::Unknown));
    }
}
