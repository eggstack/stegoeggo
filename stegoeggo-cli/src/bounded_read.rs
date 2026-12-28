use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use stegoeggo::{resource_limits::ResourceLimits, Error};

fn read_bounded(mut reader: impl Read, limit: usize) -> Result<Vec<u8>, Error> {
    let mut output = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let remaining = limit.saturating_sub(output.len());
        let read_len = remaining.saturating_add(1).min(buf.len());
        let count = match reader.read(&mut buf[..read_len]) {
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        };
        if count == 0 {
            return Ok(output);
        }
        if count > remaining {
            return Err(Error::InputTooLarge {
                size: limit.saturating_add(1),
                limit,
            });
        }
        output.extend_from_slice(&buf[..count]);
    }
}

pub(crate) fn read_image(path: &Path, limits: &ResourceLimits) -> Result<Vec<u8>, Error> {
    read_bounded(File::open(path)?, limits.max_input_bytes())
}

#[cfg(feature = "signatures")]
pub(crate) fn read_manifest(path: &Path, limits: &ResourceLimits) -> Result<Vec<u8>, Error> {
    let limit = limits.max_detached_manifest_bytes();
    match read_bounded(File::open(path)?, limit) {
        Err(Error::InputTooLarge { size, .. }) => Err(Error::Config(format!(
            "Manifest parsing failed: Configuration error: Manifest size {size} exceeds maximum {limit}"
        ))),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn bounds_consumption_and_accepts_exact_length() {
        for (bytes, limit, ok, consumed) in [
            (b"".as_slice(), 0, true, 0),
            (b"a".as_slice(), 0, false, 1),
            (b"abc".as_slice(), 4, true, 3),
            (b"abc".as_slice(), 3, true, 3),
            (b"abcdef".as_slice(), 3, false, 4),
        ] {
            let mut reader = Cursor::new(bytes);
            let result = read_bounded(&mut reader, limit);
            assert_eq!(result.is_ok(), ok);
            assert_eq!(reader.position(), consumed);
        }
    }

    #[test]
    fn unbounded_stream_stops_after_limit_sentinel() {
        struct Endless(usize);
        impl Read for Endless {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                buffer.fill(1);
                self.0 += buffer.len();
                Ok(buffer.len())
            }
        }
        let mut reader = Endless(0);
        assert!(matches!(
            read_bounded(&mut reader, 13),
            Err(Error::InputTooLarge { .. })
        ));
        assert_eq!(reader.0, 14);
    }

    struct InterruptedThenShort {
        data: Cursor<Vec<u8>>,
        interrupted: bool,
    }
    impl Read for InterruptedThenShort {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if !self.interrupted {
                self.interrupted = true;
                return Err(io::ErrorKind::Interrupted.into());
            }
            let len = buffer.len().min(1);
            self.data.read(&mut buffer[..len])
        }
    }

    #[test]
    fn retries_interrupted_and_handles_short_reads() {
        let reader = InterruptedThenShort {
            data: Cursor::new(b"abc".to_vec()),
            interrupted: false,
        };
        assert_eq!(read_bounded(reader, 3).unwrap(), b"abc");
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("failed"))
            }
        }
        let error = read_bounded(Broken, 3).unwrap_err();
        assert!(matches!(error, Error::Io(_)));
    }
}
