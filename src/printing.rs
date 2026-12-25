// SPDX-License-Identifier: GPL-3.0-or-later
//! Impressão e Configuração de Impressão de Página, pelas janelas do Windows.
use super::*;
use base64::Engine;
use serde::{Deserialize, Serialize};

/// Escolha feita em Configuração de Impressão de Página, usada na próxima impressão.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrintSetup {
    pub printer: String,
    pub paper: String,
    pub source: String,
    pub landscape: bool,
    /// Folha já girada, em milímetros.
    pub size: Pt,
}
impl PrintSetup {
    fn parse(answer: &str) -> Result<Option<Self>> {
        if answer.trim().is_empty() {
            return Ok(None);
        }
        let bytes = base64::engine::general_purpose::STANDARD.decode(answer.trim())?;
        let setup: Self = serde_json::from_slice(&bytes)?;
        ensure!(
            setup.size.iter().all(|v| v.is_finite() && *v > 0.),
            "A impressora não informou o tamanho do papel"
        );
        Ok(Some(setup))
    }
    fn holds(&self, page: Pt) -> bool {
        // Mesma folga da impressão, de um centésimo de polegada.
        (0..2).all(|k| page[k] <= self.size[k] + 0.254)
    }
    fn describe(&self) -> String {
        let way = if self.landscape {
            "paisagem"
        } else {
            "retrato"
        };
        format!("{} • {} • {way}", self.printer, self.paper)
    }
}

fn script(
    doc: &Doc,
    saved: Option<&PrintSetup>,
    mode: &str,
    png: Option<&std::path::Path>,
    check: bool,
) -> Result<String> {
    let mut cmd = std::process::Command::new("powershell.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let saved = saved.map(serde_json::to_string).transpose()?;
    let result = cmd
        .args(["-NoProfile", "-STA", "-Command", include_str!("print.ps1")])
        .env("SR_MODE", mode)
        .env("SR_PNG", png.map(|p| p.as_os_str()).unwrap_or_default())
        .env("SR_SETUP", saved.unwrap_or_default())
        .env("SR_WIDTH", doc.size[0].to_string())
        .env("SR_HEIGHT", doc.size[1].to_string())
        .env("SR_CHECK", if check { "yes" } else { "no" })
        .output()?;
    ensure!(
        result.status.success(),
        "Falha de impressão: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(String::from_utf8_lossy(&result.stdout).trim().to_owned())
}
pub fn print_page(doc: &Doc, dpi: u32, saved: Option<&PrintSetup>, check: bool) -> Result<bool> {
    use std::io::Write;
    let bytes = output::encode(&doc.for_print(), "png", dpi)?;
    let mut file = tempfile::Builder::new().suffix(".png").tempfile()?;
    file.write_all(&bytes)?;
    let path = file.into_temp_path();
    let answer = script(doc, saved, "print", Some(&path), check)?;
    Ok(answer == if check { "ready" } else { "printed" })
}

impl App {
    pub(crate) fn print_sheet(&mut self) -> Result<()> {
        if self.ask_board(board_map::Ask::Print) {
            return Ok(());
        }
        let saved = self.settings.print_setup.as_ref();
        let printed = print_page(&self.doc, self.dpi, saved, false)?;
        self.message = if printed {
            "Página enviada para impressão."
        } else {
            "Impressão cancelada."
        }
        .into();
        Ok(())
    }
    pub(crate) fn print_setup(&mut self) -> Result<()> {
        let saved = self.settings.print_setup.as_ref();
        let answer = script(&self.doc, saved, "setup", None, false)?;
        self.keep_print_setup(&answer)
    }
    fn keep_print_setup(&mut self, answer: &str) -> Result<()> {
        let Some(setup) = PrintSetup::parse(answer)? else {
            return Ok(());
        };
        self.message = if setup.holds(self.doc.size) {
            format!("Impressão: {}", setup.describe())
        } else {
            format!(
                "Impressão: {}. A folha é menor que a página do projeto.",
                setup.describe()
            )
        };
        self.settings.print_setup = Some(setup);
        Ok(())
    }
}

#[test]
fn print_setup_is_kept_and_checked_against_the_page() -> Result<()> {
    let mut app = App::default();
    let answer = |size: Pt| {
        let json = serde_json::json!({"printer":"Impressão São José","paper":"A4","source":"","landscape":false,"size":size});
        base64::engine::general_purpose::STANDARD.encode(json.to_string())
    };
    app.doc.size = [210., 297.];
    app.keep_print_setup("")?;
    assert!(app.settings.print_setup.is_none());
    app.keep_print_setup(&format!("{}\r\n", answer([210.06, 296.93])))?;
    let kept = app.settings.print_setup.clone().unwrap();
    assert_eq!(kept.printer, "Impressão São José");
    assert!(!app.message.contains("menor"), "{}", app.message);
    app.keep_print_setup(&answer([148., 210.]))?;
    assert!(app.message.contains("menor"));
    // Resposta estranha não apaga a escolha anterior.
    assert!(app.keep_print_setup("@@").is_err() && app.keep_print_setup(&answer([0.; 2])).is_err());
    assert_eq!(
        app.settings.print_setup.as_ref().unwrap().size,
        [148., 210.]
    );
    #[cfg(windows)]
    assert_eq!(script(&app.doc, Some(&kept), "setup", None, true)?, "ready");
    Ok(())
}
