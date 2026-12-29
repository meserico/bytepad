use std::io::{self, Read, Seek, SeekFrom};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Machine {
    X86,
    X64,
    Arm64,
    Other(u16),
}

impl Machine {
    pub const HOST: Machine = if cfg!(target_arch = "x86_64") {
        Machine::X64
    } else if cfg!(target_arch = "aarch64") {
        Machine::Arm64
    } else if cfg!(target_arch = "x86") {
        Machine::X86
    } else {
        Machine::Other(0)
    };

    pub fn code(self) -> u16 {
        match self {
            Machine::X86 => 0x014c,
            Machine::X64 => 0x8664,
            Machine::Arm64 => 0xaa64,
            Machine::Other(code) => code,
        }
    }

    pub fn from_code(code: u16) -> Self {
        match code {
            0x014c => Machine::X86,
            0x8664 => Machine::X64,
            0xaa64 => Machine::Arm64,
            other => Machine::Other(other),
        }
    }
}

pub fn read_machine(source: &mut (impl Read + Seek)) -> io::Result<Option<Machine>> {
    match probe(source) {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(None),
        other => other,
    }
}

fn probe(source: &mut (impl Read + Seek)) -> io::Result<Option<Machine>> {
    let mut header = [0u8; 64];
    source.read_exact(&mut header)?;
    if &header[..2] != b"MZ" {
        return Ok(None);
    }
    let offset = u32::from_le_bytes([header[60], header[61], header[62], header[63]]);
    source.seek(SeekFrom::Start(u64::from(offset)))?;
    let mut signature = [0u8; 6];
    source.read_exact(&mut signature)?;
    if &signature[..4] != b"PE\0\0" {
        return Ok(None);
    }
    Ok(Some(Machine::from_code(u16::from_le_bytes([
        signature[4],
        signature[5],
    ]))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn image(code: u16) -> Vec<u8> {
        let mut bytes = vec![0u8; 70];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[60] = 64;
        bytes[64..68].copy_from_slice(b"PE\0\0");
        bytes[68..70].copy_from_slice(&code.to_le_bytes());
        bytes
    }

    #[test]
    fn detects_machine_types() {
        for machine in [Machine::X86, Machine::X64, Machine::Arm64] {
            let found = read_machine(&mut Cursor::new(image(machine.code()))).unwrap();
            assert_eq!(found, Some(machine));
        }
    }

    #[test]
    fn rejects_other_files() {
        assert_eq!(read_machine(&mut Cursor::new(b"text")).unwrap(), None);
        let mut bytes = image(0x8664);
        bytes[60] = 0xff;
        assert_eq!(read_machine(&mut Cursor::new(bytes)).unwrap(), None);
    }
}
