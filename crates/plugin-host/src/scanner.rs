//! Safe VST2/VST3 filesystem scanner supporting Windows x64 (PE32+), Windows x86 (PE32), and Linux x64 (ELF64).

use crate::types::{PluginDescriptor, PluginFormat};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub fn default_scan_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    #[cfg(all(windows, target_pointer_width = "64"))]
    let candidates: &[&str] = &[
        r"C:\Program Files\Common Files\VST3",
        r"C:\Program Files\VstPlugins",
        r"C:\Program Files\Steinberg\VstPlugins",
    ];
    #[cfg(all(windows, target_pointer_width = "32"))]
    let candidates: &[&str] = &[
        r"C:\Program Files (x86)\Common Files\VST3",
        r"C:\Program Files (x86)\VstPlugins",
        r"C:\Program Files (x86)\Steinberg\VstPlugins",
        r"C:\Program Files\Common Files\VST3",
        r"C:\Program Files\VstPlugins",
    ];
    #[cfg(windows)]
    for p in candidates {
        let pb = PathBuf::from(p);
        if pb.is_dir() && !dirs.iter().any(|d: &PathBuf| d.eq_ignore_ascii_case(&pb)) {
            dirs.push(pb);
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            for rel in [".vst3", ".vst"] {
                let p = home.join(rel);
                if p.is_dir() {
                    dirs.push(p);
                }
            }
        }
        for p in [
            "/usr/lib/vst3",
            "/usr/local/lib/vst3",
            "/usr/lib/vst",
            "/usr/local/lib/vst",
        ] {
            let pb = PathBuf::from(p);
            if pb.is_dir() {
                dirs.push(pb);
            }
        }
    }
    dirs
}

/// Checks if a file is a native-architecture VST2 DLL matching the host pointer width.
pub fn is_vst2_pe64_dll(path: &Path) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    #[cfg(target_pointer_width = "64")]
    {
        pe64_exports_vst2(&bytes)
    }
    #[cfg(target_pointer_width = "32")]
    {
        pe32_exports_vst2(&bytes)
    }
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

fn pe_exports_vst2(bytes: &[u8], expected_magic: u16, num_rvas_off: usize, export_rva_off: usize) -> bool {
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
    if read_u16(bytes, opt_off) != Some(expected_magic) {
        return false;
    }
    let Some(num_rvas) = read_u32(bytes, opt_off + num_rvas_off) else {
        return false;
    };
    if num_rvas < 1 {
        return false;
    }
    let Some(export_rva) = read_u32(bytes, opt_off + export_rva_off) else {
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

/// Checks PE32+ (64-bit Windows) export table for `VSTPluginMain` or `main`.
pub fn pe64_exports_vst2(bytes: &[u8]) -> bool {
    pe_exports_vst2(bytes, 0x020B, 108, 112)
}

/// Checks PE32 (32-bit Windows) export table for `VSTPluginMain` or `main`.
pub fn pe32_exports_vst2(bytes: &[u8]) -> bool {
    pe_exports_vst2(bytes, 0x010B, 92, 96)
}

#[cfg(target_os = "linux")]
fn is_elf64_so(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let mut hdr = [0u8; 20];
    if f.read_exact(&mut hdr).is_err() {
        return false;
    }
    // ELF magic, 64-bit class (2), little-endian (1), shared object (3)
    hdr[0..4] == [0x7F, b'E', b'L', b'F'] && hdr[4] == 2 && hdr[5] == 1 && hdr[16] == 3
}

fn resolve_vst3_binary(bundle_path: &Path) -> Option<PathBuf> {
    if bundle_path.is_file() {
        return Some(bundle_path.to_path_buf());
    }
    #[cfg(all(windows, target_pointer_width = "64"))]
    let (arch_dir, bin_ext) = ("x86_64-win", "vst3");
    #[cfg(all(windows, target_pointer_width = "32"))]
    let (arch_dir, bin_ext) = ("x86-win", "vst3");
    #[cfg(target_os = "linux")]
    let (arch_dir, bin_ext) = ("x86_64-linux", "so");
    #[cfg(not(any(windows, target_os = "linux")))]
    let (arch_dir, bin_ext) = ("x86_64-win", "vst3");

    let target_dir = bundle_path.join("Contents").join(arch_dir);
    if target_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&target_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case(bin_ext))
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
            continue;
        }

        if path.is_dir() {
            walk_dir(&path, seen, out);
            continue;
        }

        #[cfg(windows)]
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

        #[cfg(target_os = "linux")]
        if ext.as_deref() == Some("so") && is_elf64_so(&path) {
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
