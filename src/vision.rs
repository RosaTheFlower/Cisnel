// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{io::Write, process::Stdio};
pub fn correct(shape: &Shape, size: Pt, profile: Option<&crate::camera::Profile>) -> Result<Shape> {
    let target = crate::components::root("vision-libs/cv2")
        .context("Componente opcional de calibração da câmera indisponível")?;
    let libs = target.join("vision-libs");
    ensure!(
        libs.join("cv2").exists(),
        "Este recurso usa o OpenCV, que vem no Cisnel.exe completo"
    );
    let bytes = STANDARD.decode(
        shape
            .raster
            .as_ref()
            .context("Selecione uma foto")?
            .as_bytes(),
    )?;
    let mut cmd = crate::components::python()?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .args([include_str!("vision.py")])
        .arg(libs)
        .args(size.map(|n| n.to_string()))
        .arg(serde_json::to_string(&profile)?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let write = child.stdin.take().unwrap().write_all(&bytes);
    let out = child.wait_with_output()?;
    ensure!(
        out.status.success(),
        "Falha na detecção da folha. Marque os quatro cantos manualmente."
    );
    write?;
    let mut result = images::bitmap(&out.stdout, size[0], "Foto retificada")?;
    result.paths[0] = Bounds {
        min: [0.; 2],
        max: size,
    }
    .rect();
    Ok(result)
}

#[test]
fn detect_sheet() -> Result<()> {
    if !std::path::Path::new("target/vision-libs/cv2").exists() {
        return Ok(());
    }
    let photo = image::GrayImage::from_fn(400, 300, |x, y| {
        image::Luma([if (50..350).contains(&x) && (40..260).contains(&y) {
            240
        } else {
            15
        }])
    });
    let mut data = std::io::Cursor::new(vec![]);
    photo.write_to(&mut data, image::ImageFormat::Png)?;
    let shape = images::bitmap(data.get_ref(), 100., "Teste")?;
    let sheet = correct(&shape, [150., 110.], None)?;
    assert_eq!(sheet.bbox().size(), [150., 110.]);
    Ok(())
}
