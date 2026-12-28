// SPDX-License-Identifier: GPL-3.0-or-later
//! Projetos `.cisnel` no Windows: ícone próprio nas pastas e abertura com dois cliques.
//! Vale para a cópia portátil e para a instalada, só para a pessoa que usa, sem administrador.
use anyhow::Result;
use std::path::{Path, PathBuf};

/// Pedidos do instalador, atendidos sem abrir a janela.
pub(crate) const BIND: &str = "--associar";
pub(crate) const UNBIND: &str = "--desassociar";
/// Nome do tipo de arquivo no registro.
const KIND: &str = "Cisnel.Projeto";
const CLASSES: &str = r"Software\Classes";
/// O desenho muda de nome quando muda, porque o Windows guarda o antigo.
const ICON: &str = "projeto-1.ico";
/// Chave que o instalador cria. O número é o AppId de `instalador/cisnel.iss`.
const SETUP: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{7C1E5B0A-93D4-4F6B-A2C8-5D0E9B6F31CA}_is1";

/// Um valor de texto no registro: chave, nome e conteúdo.
type Entry = (String, &'static str, String);

fn command(exe: &Path) -> String {
    format!("\"{}\" \"%1\"", exe.display())
}
/// O programa no começo de uma linha de comando entre aspas.
fn program(command: &str) -> Option<PathBuf> {
    let (exe, _) = command.strip_prefix('"')?.split_once('"')?;
    Some(exe.into())
}
fn extensions() -> impl Iterator<Item = &'static str> {
    [crate::output::PROJECT_EXT]
        .into_iter()
        .chain(crate::output::OLD_PROJECT_EXTS)
}
/// Tudo o que precisa estar no registro para este programa abrir os projetos.
fn entries(exe: &Path, icon: &Path) -> Vec<Entry> {
    let icon = icon.display().to_string();
    let file = exe.file_name().unwrap_or_default().to_string_lossy();
    let app = format!(r"{CLASSES}\Applications\{file}");
    let kind = format!(r"{CLASSES}\{KIND}");
    let mut out = vec![
        (kind.clone(), "", "Projeto do Cisnel".to_owned()),
        (format!(r"{kind}\DefaultIcon"), "", icon.clone()),
        (format!(r"{kind}\shell\open\command"), "", command(exe)),
        // Para quem escolheu o programa em “Abrir com”.
        (app.clone(), "FriendlyAppName", "Cisnel".to_owned()),
        (format!(r"{app}\DefaultIcon"), "", icon),
        (format!(r"{app}\shell\open\command"), "", command(exe)),
    ];
    for ext in extensions() {
        out.push((format!(r"{CLASSES}\.{ext}"), "", KIND.to_owned()));
        out.push((
            format!(r"{CLASSES}\.{ext}\OpenWithProgids"),
            KIND,
            String::new(),
        ));
    }
    out
}

/// O que se lê e se grava, separado do Windows para os testes.
trait Registry {
    fn read(&self, key: &str, name: &str) -> Option<String>;
    fn write(&mut self, key: &str, name: &str, text: &str) -> Result<()>;
    /// Apaga a chave e o que há dentro. Uma chave que não existe não é erro.
    fn remove(&mut self, key: &str) -> Result<()>;
}
fn owner(reg: &impl Registry) -> Option<PathBuf> {
    program(&reg.read(&format!(r"{CLASSES}\{KIND}\shell\open\command"), "")?)
}
/// Pasta da cópia instalada, se há uma.
fn installed(reg: &impl Registry) -> Option<PathBuf> {
    let folder = reg.read(SETUP, "InstallLocation")?;
    Some(folder.trim_end_matches('\\').into())
}
fn inside(folder: Option<&Path>, exe: &Path) -> bool {
    let lower = |p: &Path| p.to_string_lossy().to_lowercase();
    folder.is_some_and(|f| exe.parent().is_some_and(|p| lower(p) == lower(f)))
}
/// Vale a última cópia aberta. A exceção é a instalada, que uma portátil não substitui sozinha.
fn yields(reg: &impl Registry, exe: &Path, there: impl Fn(&Path) -> bool) -> bool {
    let home = installed(reg);
    owner(reg).is_some_and(|other| other != exe && there(&other) && inside(home.as_deref(), &other))
}
/// Grava o que falta. Devolve se algo mudou.
fn bind(reg: &mut impl Registry, exe: &Path, icon: &Path) -> Result<bool> {
    let mut changed = false;
    for (key, name, text) in entries(exe, icon) {
        if reg.read(&key, name).as_ref() != Some(&text) {
            reg.write(&key, name, &text)?;
            changed = true;
        }
    }
    Ok(changed)
}
/// Desfaz a associação. O que outro programa pôs no lugar fica.
fn unbind(reg: &mut impl Registry, exe: &Path) -> Result<()> {
    for ext in extensions() {
        let key = format!(r"{CLASSES}\.{ext}");
        if reg.read(&key, "").as_deref() == Some(KIND) {
            reg.remove(&key)?;
        }
    }
    reg.remove(&format!(r"{CLASSES}\{KIND}"))?;
    let file = exe.file_name().unwrap_or_default().to_string_lossy();
    reg.remove(&format!(r"{CLASSES}\Applications\{file}"))
}
/// Depois de uma atualização, a lista de programas do Windows mostra a versão nova.
fn refresh_version(reg: &mut impl Registry, exe: &Path) -> Result<()> {
    let now = env!("CARGO_PKG_VERSION");
    if inside(installed(reg).as_deref(), exe)
        && reg.read(SETUP, "DisplayVersion").as_deref() != Some(now)
    {
        reg.write(SETUP, "DisplayVersion", now)?;
    }
    Ok(())
}
fn icon_file(folder: &Path) -> Result<PathBuf> {
    let path = folder.join(ICON);
    if !path.exists() {
        std::fs::create_dir_all(folder)?;
        crate::write_atomic(&path, &crate::window_icon::project_ico()?)?;
    }
    Ok(path)
}

#[cfg(windows)]
mod system {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW,
    };
    use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};

    /// O registro de quem está usando o computador.
    pub(super) struct User;
    fn wide(text: &str) -> Vec<u16> {
        std::ffi::OsStr::new(text)
            .encode_wide()
            .chain([0])
            .collect()
    }
    impl Registry for User {
        fn read(&self, key: &str, name: &str) -> Option<String> {
            let (key, name) = (wide(key), wide(name));
            let mut text = vec![0u16; 2048];
            let mut size = (text.len() * 2) as u32;
            // SAFETY: os textos terminam em zero e `size` é a medida de `text` em bytes.
            let code = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    RRF_RT_REG_SZ,
                    null_mut(),
                    text.as_mut_ptr().cast(),
                    &mut size,
                )
            };
            (code == ERROR_SUCCESS).then(|| {
                let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
                String::from_utf16_lossy(&text[..end])
            })
        }
        fn write(&mut self, key: &str, name: &str, text: &str) -> Result<()> {
            let (key, name, text) = (wide(key), wide(name), wide(text));
            // SAFETY: os textos terminam em zero e a medida conta esse zero.
            let code = unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    REG_SZ,
                    text.as_ptr().cast(),
                    (text.len() * 2) as u32,
                )
            };
            finish(code)
        }
        fn remove(&mut self, key: &str) -> Result<()> {
            let key = wide(key);
            // SAFETY: o texto termina em zero.
            match unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) } {
                ERROR_FILE_NOT_FOUND => Ok(()),
                code => finish(code),
            }
        }
    }
    fn finish(code: u32) -> Result<()> {
        anyhow::ensure!(
            code == ERROR_SUCCESS,
            "O Windows recusou a mudança: {}",
            std::io::Error::from_raw_os_error(code as i32)
        );
        Ok(())
    }
    /// Faz as pastas abertas mostrarem o ícone novo.
    pub(super) fn redraw() {
        // SAFETY: este aviso não leva dados.
        unsafe {
            SHChangeNotify(
                SHCNE_ASSOCCHANGED as i32,
                SHCNF_IDLIST,
                null_mut(),
                null_mut(),
            )
        }
    }
}

/// Liga os projetos a este programa. Sem `force`, a cópia instalada continua dona deles.
#[cfg(windows)]
pub(crate) fn associate(force: bool) -> Result<bool> {
    let mut reg = system::User;
    let exe = std::env::current_exe()?;
    refresh_version(&mut reg, &exe)?;
    if !force && yields(&reg, &exe, Path::exists) {
        return Ok(false);
    }
    let icon = icon_file(&crate::data_dir::dir()?)?;
    let changed = bind(&mut reg, &exe, &icon)?;
    if changed {
        system::redraw();
    }
    Ok(changed)
}
#[cfg(windows)]
pub(crate) fn dissociate() -> Result<()> {
    unbind(&mut system::User, &std::env::current_exe()?)?;
    let _ = std::fs::remove_file(crate::data_dir::dir()?.join(ICON));
    system::redraw();
    Ok(())
}
#[cfg(not(windows))]
pub(crate) fn associate(_force: bool) -> Result<bool> {
    Ok(false)
}
#[cfg(not(windows))]
pub(crate) fn dissociate() -> Result<()> {
    Ok(())
}

/// Atende um pedido do instalador. `None` quando é uma abertura comum.
pub(crate) fn asked(arg: Option<&std::ffi::OsStr>) -> Option<i32> {
    let done = match arg?.to_str()? {
        BIND => associate(true).map(|_| ()),
        UNBIND => dissociate(),
        _ => return None,
    };
    Some(i32::from(done.is_err()))
}

impl crate::App {
    /// Ao abrir: o ícone e os dois cliques acompanham a cópia em uso, mesmo que ela mude de pasta.
    pub(crate) fn greet_projects(&mut self) {
        if std::env::var_os("CISNEL_PREVIEW").is_some() || !self.settings.opens_projects() {
            return;
        }
        match associate(false) {
            Ok(true) if self.settings.open_projects.is_none() => {
                self.settings.open_projects = Some(true);
                self.message =
                    "Os arquivos .cisnel agora abrem com dois cliques. Mude em Preferências → Geral."
                        .into();
            }
            // Sem permissão para o registro, o programa funciona igual.
            _ => {}
        }
    }
    /// Escolha nas Preferências.
    pub(crate) fn project_settings(&mut self, ui: &mut eframe::egui::Ui) {
        use crate::ui::Check;
        crate::shell::edit_sections::title(ui, "Arquivos do Cisnel");
        let mut on = self.settings.opens_projects();
        let tip = "O Windows mostra o ícone do Cisnel nos projetos e abre com dois cliques";
        if !ui
            .check(&mut on, "Abrir arquivos .cisnel com este programa")
            .on_hover_text(tip)
            .changed()
        {
            return;
        }
        self.settings.open_projects = Some(on);
        let done = if on {
            associate(true).map(|_| ())
        } else {
            dissociate()
        };
        if let Err(e) = done {
            self.error = Some(crate::plain::explain(&e));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Fake(BTreeMap<(String, String), String>);
    impl Registry for Fake {
        fn read(&self, key: &str, name: &str) -> Option<String> {
            self.0.get(&(key.into(), name.into())).cloned()
        }
        fn write(&mut self, key: &str, name: &str, text: &str) -> Result<()> {
            self.0.insert((key.into(), name.into()), text.into());
            Ok(())
        }
        fn remove(&mut self, key: &str) -> Result<()> {
            let below = format!(r"{key}\");
            self.0
                .retain(|(k, _), _| k != key && !k.starts_with(&below));
            Ok(())
        }
    }
    const ICO: &str = r"C:\Dados\projeto-1.ico";

    #[test]
    fn projects_follow_the_copy_in_use() -> Result<()> {
        let mut reg = Fake::default();
        let old = Path::new("/v15/Cisnel.exe");
        let new = Path::new("/v 16/Cisnel.exe");
        assert!(bind(&mut reg, old, Path::new(ICO))?);
        assert!(!bind(&mut reg, old, Path::new(ICO))?, "nada a refazer");
        assert_eq!(owner(&reg).as_deref(), Some(old));
        // Uma portátil mais nova toma o lugar da outra, com espaço no caminho e tudo.
        assert!(!yields(&reg, new, |_| true));
        assert!(bind(&mut reg, new, Path::new(ICO))?);
        assert_eq!(owner(&reg).as_deref(), Some(new));
        for ext in ["cisnel", "rustcut", "srust"] {
            assert_eq!(
                reg.read(&format!(r"{CLASSES}\.{ext}"), "").as_deref(),
                Some(KIND)
            );
        }
        let icon = reg.read(&format!(r"{CLASSES}\{KIND}\DefaultIcon"), "");
        assert_eq!(icon.as_deref(), Some(ICO));
        Ok(())
    }
    #[test]
    fn the_installed_copy_keeps_the_projects_while_it_exists() -> Result<()> {
        let mut reg = Fake::default();
        let home = Path::new("/Programas/Cisnel/Cisnel.exe");
        let loose = Path::new("/Downloads/Cisnel.exe");
        reg.write(SETUP, "InstallLocation", "/programas/cisnel\\")?;
        reg.write(SETUP, "DisplayVersion", "0.0.1")?;
        bind(&mut reg, home, Path::new(ICO))?;
        assert!(yields(&reg, loose, |_| true));
        assert!(!yields(&reg, loose, |_| false), "a instalada sumiu");
        assert!(!yields(&reg, home, |_| true), "ela mesma");
        // A portátil não mexe na versão da lista de programas, e a instalada atualiza.
        refresh_version(&mut reg, loose)?;
        assert_eq!(reg.read(SETUP, "DisplayVersion").as_deref(), Some("0.0.1"));
        refresh_version(&mut reg, home)?;
        let now = reg.read(SETUP, "DisplayVersion");
        assert_eq!(now.as_deref(), Some(env!("CARGO_PKG_VERSION")));
        Ok(())
    }
    #[test]
    fn leaving_removes_only_what_is_ours() -> Result<()> {
        let mut reg = Fake::default();
        let exe = Path::new("/a/Cisnel.exe");
        reg.write(r"Software\Classes\.svg", "", "Outro")?;
        bind(&mut reg, exe, Path::new(ICO))?;
        reg.write(r"Software\Classes\.srust", "", "Outro")?;
        unbind(&mut reg, exe)?;
        let left: Vec<_> = reg.0.keys().map(|(k, _)| k.as_str()).collect();
        assert!(
            left.iter()
                .all(|k| k.ends_with(".svg") || k.contains(".srust")),
            "{left:?}"
        );
        assert!(left.contains(&r"Software\Classes\.svg"));
        Ok(())
    }
    #[test]
    fn the_installer_speaks_the_same_language() {
        let script = include_str!("../instalador/cisnel.iss");
        let id = SETUP.rsplit('\\').next().unwrap().trim_end_matches("_is1");
        assert!(script.contains(&format!("AppId={{{id}")));
        assert!(script.contains(BIND) && script.contains(UNBIND));
        assert_eq!(asked(None), None);
        assert_eq!(asked(Some("projeto.cisnel".as_ref())), None);
    }
}
