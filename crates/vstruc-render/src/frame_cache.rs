//! Opt-in post-FX RGBA cache. Only static compiled layers qualify: the base
//! pixels then fully capture fonts, images and every rasterized dependency.
use crate::compositor::CompiledSceneBank;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use vstruc_core::ResolvedTimeline;

pub struct FrameCache {
    keys: Vec<Option<PathBuf>>,
}
impl FrameCache {
    pub fn new(
        dir: &Path,
        r: &ResolvedTimeline,
        bank: &CompiledSceneBank,
        draft: bool,
        stable: bool,
    ) -> anyhow::Result<Self> {
        fs::create_dir_all(dir)?;
        let mut root = Sha256::new();
        std::io::copy(&mut File::open(std::env::current_exe()?)?, &mut root)?;
        root.update(serde_json::to_vec(&(
            &r.timeline.spec,
            &r.timeline.global_fx,
            draft,
            stable,
        ))?);
        let mut keys = vec![];
        for cc in &bank.clips {
            if !cc.dynamic_layers.is_empty() {
                keys.push(None);
                continue;
            }
            let mut h = root.clone();
            let c = &cc.resolved;
            h.update(serde_json::to_vec(&(
                &c.clip.id,
                c.start_frame,
                c.frame_count,
                &c.clip.camera,
                &c.clip.clip_fx,
                cc.virt_width,
                cc.virt_height,
            ))?);
            h.update(cc.static_base.as_slice());
            keys.push(Some(dir.join(format!("{:x}", h.finalize()))));
        }
        Ok(Self { keys })
    }
    pub fn entry(&self, idx: usize, frame: u32) -> Option<PathBuf> {
        Some(self.keys[idx].as_ref()?.join(format!("{frame}.rgba")))
    }
}
fn digest(path: &Path, data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(path.as_os_str().as_encoded_bytes());
    h.update(data);
    h.finalize().into()
}
pub fn load(path: &Path, data: &mut [u8]) -> std::io::Result<bool> {
    let mut f = File::open(path)?;
    if f.metadata()?.len() != data.len() as u64 + 32 {
        return Ok(false);
    }
    let mut sum = [0; 32];
    f.read_exact(&mut sum)?;
    f.read_exact(data)?;
    Ok(sum == digest(path, data))
}
pub fn store(path: &Path, data: &[u8]) -> std::io::Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension(format!("{}.part", std::process::id()));
    let mut f = File::create_new(&tmp)?;
    let result = (|| {
        f.write_all(&digest(path, data))?;
        f.write_all(data)?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
