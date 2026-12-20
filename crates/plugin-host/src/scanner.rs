//! Safe VST2/VST3 filesystem scanner with PE64 export table pre-check.

use crate::types::{PluginDescriptor, PluginFormat};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub fn default_scan_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for p in [
        r"C:\Program Files\Common Files\VST3",
        r"C:\Program Files\VstPlugins",
        r"C:\Program Files\Steinberg\VstPlugins",
    ] {
        let pb = PathBuf::from(p);
        if pb.is_dir() {
            dirs.push(pb);
        }
    }
    dirs
}

/// Checks if a file is a PE32+ (64-bit) Windows DLL exporting `VSTPluginMain` or `main`
/// without loading it into memory.
pub fn is_vst2_pe64_dll(path: &Path) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    pe64_exports_vst2(&bytes)
}

fn read_u16(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(off..off + 2)?.try_into().ok()?))
}

fn read_u32(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

fn rva_to_offset(bytes: &[u8], sec_table_off: usize, num_sections: usize, rva: u32) -> Option<usize> {
    for i in 0..num_sections {
        let sh = sec_table_off + i * 40;
        let virt_size = read_u32(bytes, sh + 8)?;
        let virt_addr = read_u32(bytes, sh + 12)?;
        let raw_size = read_u32(bytes, sh + 16)?;
        let raw_ptr = read_u32(bytes, sh + 20)?;
        let span = virt_size.max(raw_size);
        if rva >= virt_addr && rva < virt_addr.saturating_add(span) {
            let delta = rva - virt_addr;
            if delta < raw_size {
                return Some((raw_ptr + delta) as usize);
            }
        }
    }
    None
}

pub fn pe64_exports_vst2(bytes: &[u8]) -> bool {
    // DOS header "MZ"
    if bytes.get(0..2) != Some(b"MZ") {
        return false;
    }
    let Some(pe_off) = read_u32(bytes, 0x3C).map(|v| v as usize) else {
        return false;
    };
    if bytes.get(pe_off..pe_off + 4) != Some(b"PE\0\0") {
        return false;
    }
    let coff_off = pe_off + 4;
    let Some(num_sections) = read_u16(bytes, coff_off + 2).map(|v| v as usize) else {
        return false;
    };
    let Some(opt_size) = read_u16(bytes, coff_off + 16).map(|v| v as usize) else {
        return false;
    };
    let opt_off = coff_off + 20;
    // PE32+ magic = 0x020B (64-bit)
    if read_u16(bytes, opt_off) != Some(0x020B) {
        return false;
    }
    let Some(num_rvas) = read_u32(bytes, opt_off + 108) else {
        return false;
    };
    if num_rvas < 1 {
        return false;
    }
    let Some(export_rva) = read_u32(bytes, opt_off + 112) else {
        return false;
    };
    if export_rva == 0 {
        return false;
    }
    let sec_table_off = opt_off + opt_size;
    let Some(exp_off) = rva_to_offset(bytes, sec_table_off, num_sections, export_rva) else {
        return false;
    };
    let Some(num_names) = read_u32(bytes, exp_off + 24).map(|v| v as usize) else {
        return false;
    };
    let Some(names_rva) = read_u32(bytes, exp_off + 32) else {
        return false;
    };
    let Some(names_off) = rva_to_offset(bytes, sec_table_off, num_sections, names_rva) else {
        return false;
    };

    for i in 0..num_names.min(4096) {
        let Some(name_rva) = read_u32(bytes, names_off + i * 4) else {
            break;
        };
        let Some(name_off) = rva_to_offset(bytes, sec_table_off, num_sections, name_rva) else {
            continue;
        };
        let slice = &bytes[name_off..bytes.len().min(name_off + 64)];
        let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        if let Ok(sym) = std::str::from_utf8(&slice[..end]) {
            if sym == "VSTPluginMain" || sym == "main" {
                return true;
            }
        }
    }
    false
}

fn resolve_vst3_binary(bundle_path: &Path) -> Option<PathBuf> {
    if bundle_path.is_file() {
        return Some(bundle_path.to_path_buf());
    }
    let x64_dir = bundle_path.join("Contents").join("x86_64-win");
    if x64_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&x64_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("vst3"))
                {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn walk_dir(dir: &Path, seen: &mut HashSet<String>, out: &mut Vec<PluginDescriptor>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());

        if ext.as_deref() == Some("vst3") {
            if let Some(bin) = resolve_vst3_binary(&path) {
                let key = bin.to_string_lossy().to_ascii_lowercase();
                if seen.insert(key) {
                    let name = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("VST3 Plugin")
                        .to_string();
                    out.push(PluginDescriptor {
                        id: format!("vst3:{}", bin.to_string_lossy()),
                        name,
                        vendor: "VST3".to_string(),
                        format: PluginFormat::Vst3,
                        path: bin.to_string_lossy().to_string(),
                    });
                }
            }
            // Don't recurse inside a .vst3 bundle directory.
            continue;
        }

        if path.is_dir() {
            walk_dir(&path, seen, out);
            continue;
        }

        if ext.as_deref() == Some("dll") && is_vst2_pe64_dll(&path) {
            let key = path.to_string_lossy().to_ascii_lowercase();
            if seen.insert(key) {
                let name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("VST2 Plugin")
                    .to_string();
                out.push(PluginDescriptor {
                    id: format!("vst2:{}", path.to_string_lossy()),
                    name,
                    vendor: "VST2".to_string(),
                    format: PluginFormat::Vst2,
                    path: path.to_string_lossy().to_string(),
                });
            }
        }
    }
}

pub fn scan_plugins(custom_dirs: &[String]) -> Vec<PluginDescriptor> {
    let mut dirs = default_scan_dirs();
    for d in custom_dirs {
        let pb = PathBuf::from(d.trim());
        if pb.is_dir() && !dirs.iter().any(|existing| existing.eq_ignore_ascii_case(&pb)) {
            dirs.push(pb);
        }
    }

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for dir in dirs {
        walk_dir(&dir, &mut seen, &mut out);
    }
    out.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    out
}

trait PathEqIgnoreCase {
    fn eq_ignore_ascii_case(&self, other: &Path) -> bool;
}

impl PathEqIgnoreCase for PathBuf {
    fn eq_ignore_ascii_case(&self, other: &Path) -> bool {
        self.to_string_lossy()
            .eq_ignore_ascii_case(&other.to_string_lossy())
    }
}
