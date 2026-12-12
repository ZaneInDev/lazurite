use anyhow::{anyhow, Result};
use std::io::{Read, Write};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncryptionType {
    None,
    SimplePassphrase,
    KeyPair,
}

impl EncryptionType {
    pub fn name(&self) -> &'static str {
        match self {
            EncryptionType::None => "NONE",
            EncryptionType::SimplePassphrase => "SIMPLE_PASSPHRASE",
            EncryptionType::KeyPair => "KEY_PAIR",
        }
    }

    pub fn read<R: Read>(r: &mut R) -> Result<Self> {
        let mut buf = [0u8; 4];
        r.read_exact(&mut buf)?;
        buf.reverse();
        let code = std::str::from_utf8(&buf)?;
        match code {
            "NONE" => Ok(EncryptionType::None),
            "SMPL" => Ok(EncryptionType::SimplePassphrase),
            "KYPR" => Ok(EncryptionType::KeyPair),
            _ => Err(anyhow!("Unknown encryption type: {}", code)),
        }
    }

    pub fn write<W: Write>(&self, w: &mut W) -> Result<()> {
        let mut bytes = match self {
            EncryptionType::None => *b"NONE",
            EncryptionType::SimplePassphrase => *b"SMPL",
            EncryptionType::KeyPair => *b"KYPR",
        };
        bytes.reverse();
        w.write_all(&bytes)?;
        Ok(())
    }
}
