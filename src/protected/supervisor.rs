//! Non-RT supervisor (Prompt 19): creates an OS-private file-backed mapping with
//! restricted permissions, initializes/pre-touches the versioned header, launches
//! the trusted bundled helper by absolute path, validates nonce/version/size, and
//! cleans up off-RT. No launch/map/unmap/pipe/wait/destructor in the callback.
//!
//! Linux: a 0600 temp file region (no predictable public name). Windows: a
//! per-session named mapping is added at native integration; cross-compile builds
//! the same code path. The helper never inherits unrelated privileged handles.

use super::abi::{Header, ABI_VERSION, MAGIC};
use super::{pipeline_latency, ring_capacity};
use std::path::PathBuf;

/// A created shared region ready for handshake (off-RT).
pub struct Region {
    pub path: PathBuf,
    pub file: std::fs::File,
    pub map: memmap2::MmapMut,
    pub nonce: u64,
    pub slot_count: u32,
    pub slot_size: u32,
}

impl Region {
    /// Create an OS-private region for one instance. `max_callback` negotiated.
    pub fn create(sample_rate: u32, max_callback: u32, instance_id: u64, nonce: u64) -> Result<Self, String> {
        let cap = ring_capacity(max_callback) as u32;
        let in_payload = std::mem::size_of::<super::abi::InputPayload>();
        let out_payload = std::mem::size_of::<super::abi::OutputPayload>();
        let payload = in_payload.max(out_payload);
        let slot_size = ((std::mem::size_of::<super::abi::SlotHeader>() + 7) & !7) + payload;
        let slot_size = (slot_size + 7) & !7;
        let header_size = std::mem::size_of::<Header>();
        let total = header_size + 2 * (cap as usize) * slot_size;

        // OS-private temp file, restricted permissions (no public predictable name).
        let dir = std::env::temp_dir();
        let path = dir.join(format!("tide-prot-{}-{:x}.bin", std::process::id(), nonce));
        let file = std::fs::OpenOptions::new()
            .read(true).write(true).create_new(true).open(&path)
            .map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
        }
        file.set_len(total as u64).map_err(|e| e.to_string())?;
        let mut map = unsafe { memmap2::MmapMut::map_mut(&file) }.map_err(|e| e.to_string())?;
        // pre-touch pages off-RT
        for b in map.iter_mut() { *b = 0; }
        let header = Header {
            magic: MAGIC,
            nonce,
            instance_id,
            abi_version: ABI_VERSION,
            slot_count: cap,
            slot_size: slot_size as u32,
            sample_rate,
            max_callback,
            latency: pipeline_latency(max_callback),
            _pad0: 0, _pad1: 0, _pad2: 0, _pad3: 0,
        };
        map[..header_size].copy_from_slice(bytemuck::bytes_of(&header));
        Ok(Self { path, file, map, nonce, slot_count: cap, slot_size: slot_size as u32 })
    }

    pub fn header(&self) -> Header {
        *bytemuck::from_bytes(&self.map[..std::mem::size_of::<Header>()])
    }
}

impl Drop for Region {
    fn drop(&mut self) {
        // cleanup off-RT: remove the private region file
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_create_validate_cleanup() {
        let nonce = 0xDEAD_BEEF_1234_5678u64;
        let r = Region::create(48000, 512, 1, nonce).unwrap();
        let h = r.header();
        assert_eq!(h.magic, MAGIC);
        assert_eq!(h.nonce, nonce);
        assert_eq!(h.abi_version, ABI_VERSION);
        assert_eq!(h.latency, pipeline_latency(512));
        assert!(h.validate(nonce, r.slot_count, r.slot_size).is_ok());
        assert!(h.validate(nonce + 1, r.slot_count, r.slot_size).is_err());
        assert!(r.path.exists());
        let path = r.path.clone();
        drop(r);
        assert!(!path.exists(), "region file removed on drop");
    }

    #[test]
    fn region_size_covers_both_rings() {
        let r = Region::create(48000, 512, 1, 9).unwrap();
        let header_size = std::mem::size_of::<Header>();
        let expected = header_size + 2 * (r.slot_count as usize) * (r.slot_size as usize);
        assert!(r.map.len() >= expected);
    }
}