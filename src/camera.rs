// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use serde::{Deserialize, Serialize};
use std::{io::Write, process::Stdio};

#[derive(Serialize, Deserialize)]
pub struct Profile {
    size: [u32; 2],
    error: f64,
    matrix: [[f64; 3]; 3],
    distortion: [f64; 5],
    views: usize,
}
fn target_pdf() -> Result<Vec<u8>> {
    let mut doc = Doc {
        size: [297., 210.],
        ..Default::default()
    };
    for row in 0..7 {
        for col in 0..10 {
            if (col + row) % 2 == 0 {
                let min = [23.5 + 25. * col as f64, 17.5 + 25. * row as f64];
                let mut block = Shape::new(
                    "Calibração",
                    vec![
                        Bounds {
                            min,
                            max: min.map(|x| x + 25.),
                        }
                        .rect(),
                    ],
                    [0; 3],
                );
                block.fill = true;
                block.action = Action::Print;
                doc.shapes.push(block);
            }
        }
    }
    output::encode(&doc, "pdf", 300)
}
fn calibrate(files: &[PathBuf]) -> Result<Profile> {
    ensure!(
        (3..=25).contains(&files.len()),
        "Selecione entre 3 e 25 fotos do padrão."
    );
    let target = crate::components::root("vision-libs/cv2")
        .context("Componente opcional de calibração da câmera indisponível")?;
    let libs = target.join("vision-libs");
    ensure!(
        libs.join("cv2").exists(),
        "Este recurso usa o OpenCV, que vem no Cisnel.exe completo"
    );
    let mut cmd = crate::components::python()?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .args([include_str!("camera.py")])
        .arg(libs)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let written = child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(files)?);
    let result = child.wait_with_output()?;
    ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
            .lines()
            .last()
            .unwrap_or("Erro de calibração")
    );
    written?;
    Ok(serde_json::from_slice(&result.stdout)?)
}
fn scan() -> Result<Option<Shape>> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("scan.png");
    let mut cmd = std::process::Command::new("powershell.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let status = cmd
        .args([
            "-NoProfile",
            "-STA",
            "-Command",
            r#"
 $ErrorActionPreference='Stop'
 $dialog=New-Object -ComObject WIA.CommonDialog
 $scan=$dialog.ShowAcquireImage(1,0,0,'{B96B3CAF-0728-11D3-9D7B-0000F81EF32E}',$true,$true,$false)
 if ($scan) { $scan.SaveFile($env:SR_SCAN_PATH) }
 "#,
        ])
        .env("SR_SCAN_PATH", &file)
        .status()?;
    ensure!(
        status.success(),
        "Confira se o scanner está disponível pelo Windows WIA."
    );
    if !file.exists() {
        return Ok(None);
    }
    Ok(Some(images::bitmap(
        &fs::read(file)?,
        180.,
        "Digitalização",
    )?))
}
impl App {
    pub(crate) fn import_scan(&mut self) -> Result<()> {
        if let Some(scan) = scan()? {
            self.desktop.home = false;
            self.workspace.library = false;
            self.add(vec![scan], false);
        }
        Ok(())
    }
    pub fn camera_panel(&mut self, ui: &mut egui::Ui) {
        if crate::shell::edit_sections::act(ui, "Importar do scanner…").clicked() {
            self.run(App::import_scan)
        }
        ui.collapsing("Calibração de câmera",|ui|{
 ui.label("Imprima o padrão em A4 a 100%. Fotografe a folha inteira em ângulos diferentes com o mesmo zoom.");
 if crate::shell::edit_sections::act(ui, "Salvar padrão em PDF").clicked()&&let Some(path)=rfd::FileDialog::new().set_file_name("calibracao.pdf").save_file(){
 self.run(|_|write_atomic(&path,&target_pdf()?))
 }
 ui.add(egui::TextEdit::singleline(&mut self.images.camera_name).hint_text("Nome do perfil"));
 if crate::shell::edit_sections::act(ui, "Criar perfil com fotos…").clicked(){
 self.run(|a|{
 let name=a.images.camera_name.trim().to_owned();
 ensure!(!name.is_empty()&&!a.settings.profiles.contains_key(&name),"Escolha um nome novo.");
 if let Some(paths)=rfd::FileDialog::new().add_filter("Fotos",&["jpg","jpeg","png","bmp","tif","tiff"]).pick_files(){
 let profile=calibrate(&paths)?;
 a.settings.profiles.insert(name.clone(),profile);
 a.settings.active_camera=name;
 a.save_preferences()?;
 }
 Ok(())
 })
 }
 let selected=&mut self.settings.active_camera;
 egui::ComboBox::from_label("Perfil").selected_text(if selected.is_empty(){"Desativado"}else{selected.as_str()}).show_ui(ui,|ui|{
 ui.selectable_value(selected,String::new(),"Desativado");
 for name in self.settings.profiles.keys(){ui.selectable_value(selected,name.clone(),name);}
 });
 if let Some(profile)=self.settings.profiles.get(selected){
 ui.label(format!("{} fotos • erro médio {:.2} px",profile.views,profile.error));
 if crate::shell::edit_sections::act(ui, "Excluir perfil").clicked(){self.settings.profiles.remove(selected);selected.clear();}
 }
 });
    }
}
