// SPDX-License-Identifier: GPL-3.0-or-later
//! Leitura de arquivos STUDIO3 de uma pasta escolhida em CISNEL_STUDIO3_SAMPLES.
//! Sem a variável, nada roda. Os projetos auxiliares são ignorados.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use import::studio3::{studio, studio_page};
use std::path::Path as FilePath;

fn collect(dir: &FilePath, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            collect(&path, files)?;
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("studio3"))
        {
            files.push(path);
        }
    }
    Ok(())
}
fn samples() -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    if let Some(folder) = std::env::var_os("CISNEL_STUDIO3_SAMPLES") {
        collect(FilePath::new(&folder), &mut files)?;
        ensure!(!files.is_empty(), "Nenhuma amostra STUDIO3 encontrada");
        files.sort();
    }
    Ok(files)
}

// Independent inventory of compact outline blocks. Do not depend on the
// importer's property offsets, grouping, text reconstruction or paint parser.
fn inventory(raw: &[u8]) -> (usize, usize) {
    let length = u64::from_le_bytes(raw[16..24].try_into().unwrap()) as usize;
    let body = &raw[1024..1024 + length];
    let number = |bytes: &[u8]| u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
    let mut paths = 0;
    let mut references = 0;
    'blocks: for (offset, header) in body.windows(9).enumerate() {
        if header.starts_with(b"\x05\x20\0\0\0")
            && body
                .get(offset + 5..offset + 37)
                .is_some_and(|id| id.iter().all(u8::is_ascii_hexdigit))
        {
            references += 1;
        }
        if header[0] != 1 {
            continue;
        }
        let len = 1 + number(&header[1..]);
        let count = number(&header[5..]) + 1;
        if count > len / 9 {
            continue;
        }
        let Some(mut record) = body.get(offset + 9..offset + len) else {
            continue;
        };
        let mut usable = 0;
        for _ in 0..count {
            if record.len() < 9 || record[4] > 1 {
                continue 'blocks;
            }
            let size = number(record);
            let nodes = number(&record[5..]) + 1;
            if size > record.len() || !(9 + 10 * nodes..=9 + 26 * nodes).contains(&size) {
                continue 'blocks;
            }
            usable += usize::from(nodes >= 2);
            record = &record[size..];
        }
        if record.is_empty() {
            paths += usable;
        }
    }
    (paths, references)
}

#[derive(Default, Debug)]
struct Totals {
    saved: usize,
    errors: usize,
    empty: usize,
    missing_paths: usize,
    missing_images: usize,
    shapes: usize,
    paths: usize,
    images: usize,
    texts: usize,
}

fn inspect(path: &FilePath, totals: &mut Totals) -> Result<()> {
    let raw = fs::read(path)?;
    let mut doc = Doc::default();
    let result = import::studio3::studio_layers(&raw, &mut doc.layer_names);
    doc.size = import::studio3::studio_page(&raw).context("Página ausente ou inválida")?;
    let (expected, references) = inventory(&raw);
    doc.shapes = match result {
        Ok(shapes) => shapes,
        Err(e) if e.to_string() == "Sem caminhos STUDIO3 reconhecidos" => Vec::new(),
        Err(e) => return Err(e),
    };
    if doc.shapes.is_empty() {
        totals.empty += 1;
        println!("VAZIO {}", path.display());
    }
    let paths = doc.shapes.iter().map(|s| s.paths.len()).sum::<usize>();
    let images = doc.shapes.iter().filter(|s| s.raster.is_some()).count();
    let texts = doc.shapes.iter().filter(|s| s.text.is_some()).count();
    totals.shapes += doc.shapes.len();
    totals.paths += paths;
    totals.images += images;
    totals.texts += texts;
    if paths < expected || images < references {
        totals.missing_paths += expected.saturating_sub(paths);
        totals.missing_images += references.saturating_sub(images);
        println!(
            "PERDA {} caminhos {paths}/{expected}, imagens {images}/{references}",
            path.display()
        );
    }
    doc.validate()?;
    let saved = output::encode(&doc, output::PROJECT_EXT, 300)?;
    let restored: Doc = serde_json::from_slice(&saved)?;
    restored.validate()?;
    ensure!(restored == doc, "Projeto alterado após persistência");
    totals.saved += 1;
    Ok(())
}

#[test]
fn studio3_folder_loses_nothing() -> Result<()> {
    let files = samples()?;
    let mut totals = Totals::default();
    for path in &files {
        if let Err(error) = inspect(path, &mut totals) {
            totals.errors += 1;
            println!("ERRO {} {error:#}", path.display());
        }
    }
    println!(
        "Arquivos STUDIO3 da pasta de teste: {}, {totals:?}",
        files.len()
    );
    ensure!(
        totals.errors == 0 && totals.missing_paths == 0 && totals.missing_images == 0,
        "Falha na leitura STUDIO3"
    );
    Ok(())
}

#[test]
fn import_studio3_folder() -> Result<()> {
    let files = samples()?;
    let mut counts = [files.len(), 0, 0];
    for path in &files {
        let raw = fs::read(path)?;
        assert!(images::studio_preview(&raw, 90.)?.raster.is_some());
        if let Ok(shapes) = studio(&raw) {
            counts[1] += 1;
            counts[2] += shapes.len();
            Doc {
                shapes,
                ..Default::default()
            }
            .validate()?;
        }
    }
    println!("Arquivos, lidos e peças: {counts:?}");
    assert!(files.is_empty() || counts[1] > 0);
    Ok(())
}

/// O que só um arquivo de fora prova: textos, carimbos de imagem e estilos que o
/// gravador daqui não escreve. Cada arquivo é conferido se estiver na pasta.
#[test]
fn known_samples_keep_their_details() -> Result<()> {
    let files = samples()?;
    let open = |name: &str| -> Result<Option<Vec<u8>>> {
        let path = files
            .iter()
            .find(|p| p.file_stem().is_some_and(|n| n == name));
        Ok(path.map(fs::read).transpose()?)
    };
    if let Some(raw) = open("test_cut2")? {
        let paths = studio(&raw)?;
        assert_eq!(paths.len(), 2);
        assert_eq!(paths[0].paths[0].len(), 5);
        assert_eq!(paths[1].paths[0].len(), 4);
        assert!((paths[0].bbox().size()[0] - 10.).abs() < 0.001);
        assert!((paths[1].bbox().center()[0] - 6.5).abs() < 0.001);
        for i in [0, 13, 24, 1024, 4000] {
            assert!(studio(&raw[..i]).is_err())
        }
    }
    if let Some(raw) = open("crosshairs")? {
        assert_eq!(studio_page(&raw), Some([210., 297.]));
        let items = studio(&raw)?;
        assert!(
            items
                .iter()
                .any(|s| s.paths.len() == 4 && s.name == "Polygon")
        );
        assert!(items[0].fill && !items[1].fill);
        assert_eq!(items[0].color, [255, 0, 0]);
        assert_eq!(items[0].curves.len(), 4);
        let nodes = &items[0].curves[0].nodes;
        assert!(nodes.iter().any(|n| n.outgoing.is_some()));
    }
    if let Some(raw) = open("sticker_sheet")? {
        let shapes = studio(&raw)?;
        let prints: Vec<_> = shapes.iter().filter(|s| s.raster.is_some()).collect();
        assert_eq!(prints.len(), 11);
        for s in &prints {
            assert_eq!(s.action, Action::Print);
            assert!((s.bbox().size()[0] - 55.82).abs() < 0.1);
            assert!(Arc::ptr_eq(
                s.raster.as_ref().unwrap(),
                prints[0].raster.as_ref().unwrap()
            ));
        }
        assert!(shapes.iter().filter(|s| s.action == Action::Cut).count() >= 11);
        Doc {
            shapes,
            ..Default::default()
        }
        .validate()?;
    }
    for (file, content, font) in [
        ("Vinyl_Sticker_Text", "Sticker Text Here", "Arial"),
        ("Heat_Transfer_T-Shirt_Text", "Custom Text", "Arial Black"),
        ("Gift_Tag", "Name", "Times New Roman"),
        ("sketched_message", "thank you", "Lacquer"),
    ] {
        let Some(raw) = open(file)? else {
            continue;
        };
        let shapes = studio(&raw)?;
        if file == "Vinyl_Sticker_Text" {
            assert_eq!(shapes.len(), 1);
            assert_eq!(shapes[0].appearance.width, 0.);
        }
        let shape = shapes
            .iter()
            .find(|s| s.text.as_ref().is_some_and(|t| t.content == content))
            .with_context(|| format!("Sem texto em {file} ({} objetos)", shapes.len()))?;
        assert_eq!(shape.text.as_ref().unwrap().font, font);
        assert!(shape.curves.len() >= content.chars().filter(|c| !c.is_whitespace()).count());
        assert_eq!(shape.paths.len(), shape.curves.len());
        let json = serde_json::to_vec(shape)?;
        assert_eq!(&serde_json::from_slice::<Shape>(&json)?, shape);
    }
    for (format, x) in [("A4", 5.733), ("Letter", 8.683)] {
        let Some(raw) = open(&format!("Font Template ({format})"))? else {
            continue;
        };
        let mut layers = Default::default();
        let shapes = import::studio3::studio_layers(&raw, &mut layers)?;
        assert_eq!(layers.get(&1).map(String::as_str), Some("Layer 1"));
        assert_eq!(layers.get(&2).map(String::as_str), Some("Layer 2"));
        let item = shapes
            .iter()
            .find(|s| s.raster.is_some())
            .context("PNG original ausente")?;
        let png = STANDARD.decode(item.raster.as_ref().unwrap().as_bytes())?;
        let img = image::load_from_memory(&png)?;
        assert_eq!((img.width(), img.height()), (110, 344));
        assert_eq!(item.action, Action::Print);
        assert_ne!(item.group, 0);
        assert!(shapes.iter().filter(|s| s.group == item.group).count() > 100);
        assert!((item.bbox().min[0] - x).abs() < 0.001);
        assert!((item.bbox().size()[1] - 43.039).abs() < 0.001);
        Doc {
            shapes: vec![item.clone()],
            ..Default::default()
        }
        .validate()?;
    }
    Ok(())
}

/// Página lida ao lado da prévia que o arquivo traz, para conferir com os olhos.
/// Só roda com uma pasta de saída em CISNEL_STUDIO3_RENDER.
#[test]
fn draw_samples_beside_their_previews() -> Result<()> {
    let Some(out) = std::env::var_os("CISNEL_STUDIO3_RENDER") else {
        return Ok(());
    };
    fs::create_dir_all(&out)?;
    for path in samples()? {
        let raw = fs::read(&path)?;
        let Ok(mut shapes) = studio(&raw) else {
            continue;
        };
        // Só a arte, como na prévia, e a linha de corte visível.
        let Some(b) = model::bounds(&shapes) else {
            continue;
        };
        let [w, h] = b.size();
        let thin = (w.max(h) / 500.) as f32;
        for s in &mut shapes {
            s.translate([thin as f64 * 2. - b.min[0], thin as f64 * 2. - b.min[1]]);
            s.appearance.width = s.appearance.width.max(thin);
        }
        let doc = Doc {
            size: [w, h].map(|v| v + thin as f64 * 4.),
            shapes,
            ..Default::default()
        };
        let preview = images::studio_preview(&raw, 100.)?;
        let png = STANDARD.decode(preview.raster.as_ref().unwrap().as_bytes())?;
        let name = path.file_stem().unwrap().to_string_lossy();
        let out = FilePath::new(&out);
        fs::write(out.join(format!("{name}-previa.png")), png)?;
        let dpi = (900. / doc.size[0].max(doc.size[1]) * 25.4) as u32;
        fs::write(
            out.join(format!("{name}-lido.png")),
            output::encode(&doc, "png", dpi)?,
        )?;
    }
    Ok(())
}

/// Regrava cada amostra e lê de novo: a peça tem de voltar igual.
/// Com CISNEL_STUDIO3_WRITE, os arquivos ficam na pasta para outro leitor conferir.
#[test]
fn samples_survive_being_written_again() -> Result<()> {
    let out = std::env::var_os("CISNEL_STUDIO3_WRITE");
    for path in samples()? {
        let raw = fs::read(&path)?;
        let mut doc = Doc {
            size: studio_page(&raw).context("Sem página")?,
            ..Default::default()
        };
        let Ok(shapes) = import::studio3::studio_layers(&raw, &mut doc.layer_names) else {
            continue;
        };
        doc.shapes = shapes;
        let name = path.file_name().unwrap().to_string_lossy();
        let bytes = import::studio3::encode(&doc).with_context(|| name.to_string())?;
        let mut names = Default::default();
        let back = import::studio3::studio_layers(&bytes, &mut names)?;
        ensure!(back.len() == doc.shapes.len(), "Peças de {name}");
        ensure!(studio_page(&bytes) == Some(doc.size), "Página de {name}");
        for (a, b) in doc.shapes.iter().zip(&back) {
            let look = |s: &Shape| {
                let picture = s.raster.is_some();
                let ink = (!picture).then(|| (s.color, s.fill, s.appearance.clone()));
                (s.paths.len(), s.action, s.layer, ink)
            };
            ensure!(
                look(a) == look(b) && a.raster == b.raster,
                "Estilo de {} em {name}: {:?} {:?}, imagem igual: {}",
                a.name,
                look(a),
                look(b),
                a.raster == b.raster
            );
            let far = a.paths.iter().flatten().zip(b.paths.iter().flatten());
            for (p, q) in far {
                ensure!(distance(*p, *q) < 0.01, "Ponto de {} em {name}", a.name);
            }
        }
        if let Some(out) = &out {
            fs::create_dir_all(out)?;
            fs::write(FilePath::new(out).join(&*name), bytes)?;
        }
    }
    Ok(())
}
