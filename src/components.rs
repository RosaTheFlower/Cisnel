// SPDX-License-Identifier: GPL-3.0-or-later
//! Optional converters and Python modules are independent from the native editor.
//! Never look for programs in the document's working directory.
use crate::data_dir::{ANTERIORES, ATUAL};
use std::path::{Path, PathBuf};

pub(crate) fn portable() -> bool {
    payload().is_some()
}

#[cfg(not(windows))]
fn payload() -> Option<&'static [u8]> {
    None
}

#[cfg(windows)]
fn payload() -> Option<&'static [u8]> {
    use windows_sys::Win32::System::LibraryLoader::{
        FindResourceW, LoadResource, LockResource, SizeofResource,
    };
    // SAFETY: numeric resource IDs 101 and RT_RCDATA (10) in the main module.
    // The returned mapping stays valid until process exit. Never unload or mutate it.
    unsafe {
        let module = std::ptr::null_mut();
        let entry = FindResourceW(module, 101usize as *const u16, 10usize as *const u16);
        if entry.is_null() {
            return None;
        }
        let size = SizeofResource(module, entry);
        let handle = LoadResource(module, entry);
        if handle.is_null() || size == 0 {
            return Some(&[]);
        }
        let bytes = LockResource(handle).cast::<u8>();
        if bytes.is_null() {
            return Some(&[]);
        }
        Some(std::slice::from_raw_parts(bytes, size as usize))
    }
}

/// Se o pacote traz a pasta `family`, sem extrair nada.
pub(crate) fn has(family: &str) -> bool {
    let Some(data) = payload() else {
        return false;
    };
    let folder = format!("{family}/");
    zip::ZipArchive::new(std::io::Cursor::new(data))
        .is_ok_and(|zip| zip.file_names().any(|n| n.starts_with(&folder)))
}
/// Texto guardado no pacote, sem extrair nada para o disco.
pub(crate) fn text(name: &str) -> Option<String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(payload()?)).ok()?;
    let mut data = Vec::new();
    std::io::Read::read_to_end(&mut zip.by_name(name).ok()?, &mut data).ok()?;
    Some(String::from_utf8_lossy(&data).into_owned())
}

static TOOLS: std::sync::Mutex<Vec<(&'static str, tempfile::TempDir)>> =
    std::sync::Mutex::new(Vec::new());

pub(crate) struct Session;
impl Drop for Session {
    fn drop(&mut self) {
        if let Ok(mut dirs) = TOOLS.lock() {
            dirs.clear();
        }
    }
}

fn extract(data: &[u8], family: &str) -> anyhow::Result<tempfile::TempDir> {
    let dir = tempfile::Builder::new().prefix("Cisnel-").tempdir()?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(data))?;
    for i in 0..zip.len() {
        let mut file = zip.by_index(i)?;
        let top = file.name().split('/').next().unwrap_or_default();
        let selected = if family == "python" {
            matches!(
                top,
                "python" | "vision-libs" | "plotter-libs" | "embroidery-libs"
            ) || top.starts_with("inkscape-silhouette-")
        } else {
            family == top
        };
        if !selected || file.is_dir() {
            continue;
        }
        let relative = file
            .enclosed_name()
            .ok_or_else(|| anyhow::anyhow!("Caminho inválido no pacote"))?;
        let path = dir.path().join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = std::fs::File::create_new(path)?;
        anyhow::ensure!(
            std::io::copy(&mut file, &mut out)? == file.size(),
            "Componente incompleto"
        );
    }
    Ok(dir)
}

fn unpack(data: &[u8], component: &str) -> anyhow::Result<PathBuf> {
    let family = match component.split('/').next() {
        Some("inkscape") => "inkscape",
        Some("ghostscript") => "ghostscript",
        _ => "python",
    };
    let mut dirs = TOOLS
        .lock()
        .map_err(|_| anyhow::anyhow!("Erro ao carregar componentes"))?;
    if let Some((_, dir)) = dirs.iter().find(|(name, _)| *name == family) {
        anyhow::ensure!(
            dir.path().join(component).exists(),
            "Ausente no pacote: {component}"
        );
        return Ok(dir.path().to_owned());
    }
    let dir = extract(data, family)?;
    let path = dir.path().to_owned();
    anyhow::ensure!(
        path.join(component).exists(),
        "Ausente no pacote: {component}"
    );
    dirs.push((family, dir));
    Ok(path)
}

pub(crate) fn python() -> anyhow::Result<std::process::Command> {
    use std::process::Command;
    let mut cmd = if let Some(data) = payload() {
        let dir = unpack(data, "python/python.exe")?;
        Command::new(dir.join("python/python.exe"))
    } else {
        let mut c = Command::new("py");
        c.arg("-3.13");
        c
    };
    cmd.args(["-I", "-B", "-X", "utf8", "-c"]);
    Ok(cmd)
}

#[test]
fn resource_isolation() -> anyhow::Result<()> {
    use std::io::{Cursor, Write};
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for name in [
        "python/python.exe",
        "vision-libs/cv2/test",
        "inkscape/bin/test",
        "ghostscript/../../escape",
    ] {
        z.start_file(name, zip::write::SimpleFileOptions::default())?;
        z.write_all(b"test")?;
    }
    let data = z.finish()?.into_inner();
    let dir = extract(&data, "python")?;
    assert!(dir.path().join("python/python.exe").is_file());
    assert!(dir.path().join("vision-libs/cv2/test").is_file());
    assert!(!dir.path().join("inkscape").exists());
    assert!(extract(&data, "ghostscript").is_err());
    Ok(())
}

fn resolve(exe: &Path, local: Option<&Path>, component: &str) -> Option<PathBuf> {
    let mut roots = Vec::new();
    if let Some(dir) = exe.parent() {
        for name in [ATUAL].into_iter().chain(ANTERIORES) {
            roots.push(dir.join(format!("{name}.components")));
        }
        if let Some(build) = dir
            .ancestors()
            .find(|p| p.file_name().is_some_and(|name| name == "target"))
        {
            roots.push(build.to_owned());
        }
    }
    // Os componentes são grandes e não se copiam: valem também onde a versão anterior os deixou.
    let apps = [ATUAL].into_iter().chain(ANTERIORES);
    for app in apps.filter_map(|name| Some(local?.join(name))) {
        roots.push(app.join("components"));
        if let Ok(data) = std::fs::read_to_string(app.join("components-v1.txt")) {
            let folder = PathBuf::from(data.trim());
            if folder.is_absolute() {
                roots.push(folder);
            }
        }
    }
    roots.into_iter().find(|path| path.join(component).exists())
}

pub(crate) fn root(component: &str) -> Option<PathBuf> {
    if let Some(data) = payload() {
        return unpack(data, component).ok();
    }
    let exe = std::env::current_exe().ok()?;
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    resolve(&exe, local.as_deref(), component)
}

#[test]
fn standalone_uses_configured_components_outside_target() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let exe = temp.path().join("Programas/Editor.exe");
    let app = temp.path().join(ATUAL);
    let libs = temp.path().join("local");
    std::fs::create_dir_all(&app)?;
    std::fs::create_dir_all(libs.join("plotter-libs/usb"))?;
    let config = app.join("components-v1.txt");
    std::fs::write(&config, "target")?;
    assert!(resolve(&exe, Some(temp.path()), "plotter-libs/usb").is_none());
    std::fs::write(config, libs.to_string_lossy().as_bytes())?;
    assert_eq!(
        resolve(&exe, Some(temp.path()), "plotter-libs/usb"),
        Some(libs)
    );
    assert!(resolve(&exe, Some(temp.path()), "vision-libs/cv2").is_none());
    // A pasta grande de componentes não é copiada: continua valendo onde está.
    let old = temp.path().join(ANTERIORES[1]).join("components");
    std::fs::create_dir_all(old.join("vision-libs/cv2"))?;
    assert_eq!(
        resolve(&exe, Some(temp.path()), "vision-libs/cv2"),
        Some(old)
    );
    // Ao lado do EXE valem todos os nomes, com o mais novo na frente.
    for name in [ANTERIORES[1], ANTERIORES[0], ATUAL] {
        let near = exe.with_file_name(format!("{name}.components"));
        std::fs::create_dir_all(near.join("vision-libs/cv2"))?;
        assert_eq!(
            resolve(&exe, Some(temp.path()), "vision-libs/cv2"),
            Some(near)
        );
    }
    Ok(())
}
